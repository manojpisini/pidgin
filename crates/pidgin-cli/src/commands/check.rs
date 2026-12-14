use std::fs;
use std::path::PathBuf;

use pidgin_protocol::ast::{Directive, FieldValue};
use pidgin_protocol::cas::sha256_hex;
use pidgin_protocol::context::build_context_plan;
use pidgin_protocol::logging::{
    LedgerEntry, append_ledger_entry, has_valid_approval_for_packet, iso8601_utc_now,
};
use pidgin_protocol::memory::check_memory_write_gate;
use pidgin_protocol::registry::{compute_policy_hash, evaluate_custom_policies, load_custom_policies};
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::receipt::issue_receipt;
use pidgin_protocol::resolver::{ResolutionStatus, ResolverContext, resolve_all};
use pidgin_protocol::safety::{SafetyRuleId, check_resolved_refs_safety, check_safety};
use pidgin_protocol::state::verify_capability_attenuation;
use pidgin_protocol::validator::schema::validate_schema;
use pidgin_protocol::validator::syntax::validate_syntax;

use super::{canonicalize_host, get_required_inputs, load_pipeline_configs, read_packet_input};

pub fn run(file: PathBuf, host: PathBuf, json: bool, receipt_out: Option<PathBuf>) {
    let cfg = load_pipeline_configs(&host);
    let host_root = canonicalize_host(&host);
    let content = match read_packet_input(&file) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}: FAIL (read error: {})", file.display(), e);
            std::process::exit(1);
        }
    };
    let packet = match parse_packet(&content) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}: FAIL (parse error: {})", file.display(), e);
            std::process::exit(1);
        }
    };

    let syntax_errors = validate_syntax(&packet);
    let schema_errors = validate_schema(&packet, &cfg.workflows);
    let mut all_errors: Vec<String> = Vec::new();
    for err in &syntax_errors {
        all_errors.push(format!("[{}] {}", err.code, err.message));
    }
    for err in &schema_errors {
        all_errors.push(format!("[{}] {}", err.code, err.message));
    }

    let packet_sha256 = sha256_hex(content.as_bytes());
    let min_approvals = packet
        .fields
        .get("approvals_required")
        .and_then(|v| match v {
            FieldValue::Scalar(s) => s.parse::<usize>().ok(),
            _ => None,
        })
        .unwrap_or(1);

    let mut safety_result = check_safety(&packet, &cfg.actions, &cfg.safety_rules, &cfg.workflows);
    // SG-9: critical risk @run requires valid, unexpired, hash-bound @approval packet(s)
    if packet.directive == Directive::Run
        && safety_result.effective_risk == "crit"
        && !has_valid_approval_for_packet(&host_root, &packet.run_id, &packet_sha256, min_approvals)
    {
        safety_result.fired_rules.push(SafetyRuleId::Sg9);
        safety_result.blocked = true;
        safety_result.allowed = false;
    }
    if let Err(e) = verify_capability_attenuation(&host_root, &packet) {
        all_errors.push(format!("[ATTENUATION] {}", e));
    }
    if let Err(e) = check_memory_write_gate(&packet, &safety_result.effective_risk) {
        all_errors.push(format!("[MEMORY_GATE] {}", e));
    }
    let custom_policies = load_custom_policies(&host_root);
    for (pid, desc) in evaluate_custom_policies(&packet, &custom_policies) {
        all_errors.push(format!("[{}] {}", pid, desc));
    }
    let _policy_sha256 = compute_policy_hash(&host_root);
    for rule in &safety_result.fired_rules {
        all_errors.push(format!("[{}] (safety)", rule));
    }

    let required_inputs = get_required_inputs(&packet, &cfg.workflows);

    let ctx = ResolverContext {
        host_root: host_root.clone(),
        aliases: cfg.aliases,
        required_inputs,
    };
    let resolved = resolve_all(&packet, &ctx);
    let resolved_fired = check_resolved_refs_safety(&resolved, &cfg.safety_rules.private_paths);
    for rule in &resolved_fired {
        all_errors.push(format!("[{}] (safety after resolution)", rule));
    }
    for r in &resolved {
        if r.status == ResolutionStatus::Forbidden {
            all_errors.push(format!("[FORBIDDEN] {} (unsafe path)", r.original));
        } else if r.required && r.status == ResolutionStatus::Unresolved {
            all_errors.push(format!("[UNRESOLVED] {} (required)", r.original));
        }
    }

    let ctx_plan = build_context_plan(&packet, &resolved);
    if ctx_plan.budget_exceeded {
        for err in &ctx_plan.budget_errors {
            all_errors.push(format!("[BUDGET] {}", err));
        }
    }

    let issued_receipt = if all_errors.is_empty() {
        let r = issue_receipt(&content, &packet, &resolved, &safety_result, &host_root);
        if let Some(ref rcpt_path) = receipt_out
            && let Ok(rcpt_json) = serde_json::to_string_pretty(&r)
        {
            let _ = fs::write(rcpt_path, rcpt_json);
        }
        Some(r)
    } else {
        None
    };

    let _ = append_ledger_entry(
        &host_root,
        &LedgerEntry {
            ts_utc: iso8601_utc_now(),
            stage: "CHECK".to_string(),
            run_id: packet.run_id.clone(),
            packet_sha256,
            ok: all_errors.is_empty(),
            details: if all_errors.is_empty() {
                format!("risk={}", safety_result.effective_risk)
            } else {
                all_errors.join("; ")
            },
        },
    );

    if json {
        let exit_code = if all_errors.is_empty() {
            0
        } else if !syntax_errors.is_empty() || !schema_errors.is_empty() {
            1
        } else {
            2
        };
        let stage = if !syntax_errors.is_empty() {
            "syntax"
        } else if !schema_errors.is_empty() {
            "schema"
        } else if !safety_result.fired_rules.is_empty() {
            "safety"
        } else if !all_errors.is_empty() {
            "resolve"
        } else {
            "ok"
        };
        let rule = safety_result
            .fired_rules
            .first()
            .map(|r| r.to_string());
        let output = serde_json::json!({
            "schema": 1,
            "ok": all_errors.is_empty(),
            "exit": exit_code,
            "stage": stage,
            "rule": rule,
            "file": file.display().to_string(),
            "valid": all_errors.is_empty(),
            "errors": all_errors,
            "safety": {
                "allowed": safety_result.allowed,
                "blocked": safety_result.blocked,
                "fired_rules": safety_result.fired_rules.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
                "human_required": safety_result.human_required,
                "effective_risk": safety_result.effective_risk,
            },
            "receipt": issued_receipt,
        });
        println!("{}", serde_json::to_string_pretty(&output).unwrap());
    } else {
        if all_errors.is_empty() {
            println!("{}: PASS", file.display());
        } else {
            println!("{}: FAIL", file.display());
            for err in &all_errors {
                eprintln!(" {}", err);
            }
        }
    }

    if !all_errors.is_empty() {
        let has_validation = !syntax_errors.is_empty() || !schema_errors.is_empty();
        std::process::exit(if has_validation { 1 } else { 2 });
    }
}
