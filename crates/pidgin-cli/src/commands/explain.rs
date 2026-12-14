use std::path::PathBuf;

use pidgin_protocol::ast::{Directive, FieldValue};
use pidgin_protocol::cas::sha256_hex;
use pidgin_protocol::context::build_context_plan;
use pidgin_protocol::logging::has_valid_approval_for_packet;
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::registry::compute_policy_hash;
use pidgin_protocol::resolver::{ResolutionStatus, ResolverContext, resolve_all};
use pidgin_protocol::safety::{SafetyRuleId, check_resolved_refs_safety, check_safety};
use pidgin_protocol::state::verify_capability_attenuation;
use pidgin_protocol::validator::schema::validate_schema;
use pidgin_protocol::validator::syntax::validate_syntax;

use super::{canonicalize_host, get_required_inputs, load_pipeline_configs, read_packet_input};

struct ExplainFinding {
    code: String,
    reason: String,
    minimal_fix: String,
}

pub fn run(file: PathBuf, host: PathBuf, json: bool) {
    let cfg = load_pipeline_configs(&host);
    let host_root = canonicalize_host(&host);
    let policy_sha256 = compute_policy_hash(&host_root);

    let content = read_packet_input(&file).unwrap_or_else(|e| {
        eprintln!("{}: Error reading file: {}", file.display(), e);
        std::process::exit(1);
    });
    let packet = parse_packet(&content).unwrap_or_else(|e| {
        eprintln!("{}: Parse error: {}", file.display(), e);
        std::process::exit(1);
    });

    let mut findings: Vec<ExplainFinding> = Vec::new();

    for err in validate_syntax(&packet) {
        findings.push(ExplainFinding {
            code: err.code.clone(),
            reason: err.message.clone(),
            minimal_fix: format!("Fix syntax issue ({}) in {}", err.message, file.display()),
        });
    }

    for err in validate_schema(&packet, &cfg.workflows) {
        let fix = if err.code == "PGN_E002" {
            let known: Vec<&str> = cfg.workflows.workflows.keys().map(|s| s.as_str()).collect();
            format!("Set wf=<workflow> to one of: {}", known.join(", "))
        } else {
            err.message.clone()
        };
        findings.push(ExplainFinding {
            code: err.code,
            reason: err.message,
            minimal_fix: fix,
        });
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

    let mut safety = check_safety(&packet, &cfg.actions, &cfg.safety_rules, &cfg.workflows);
    if packet.directive == Directive::Run
        && safety.effective_risk == "crit"
        && !has_valid_approval_for_packet(&host_root, &packet.run_id, &packet_sha256, min_approvals)
    {
        safety.fired_rules.push(SafetyRuleId::Sg9);
    }

    for rule in &safety.fired_rules {
        let (reason, minimal_fix) = match rule {
            SafetyRuleId::Sg1 => (
                "Same action appears in both `do` and `deny`".to_string(),
                "Remove the conflicting action from `do=[...]` (deny always wins)".to_string(),
            ),
            SafetyRuleId::Sg2 => (
                "Human-gated action requested without `human=yes`".to_string(),
                "Add `human=yes` or remove human-gated actions from `do=[...]`".to_string(),
            ),
            SafetyRuleId::Sg3 => (
                "High/critical risk (or tainted input) with `human=no` or missing `human=yes`"
                    .to_string(),
                "Set `human=yes` on the packet".to_string(),
            ),
            SafetyRuleId::Sg4 => (
                "Reference matches a protected private path pattern".to_string(),
                "Remove private paths (.env, .ssh/, *.pem, secrets) from `in` / `out`".to_string(),
            ),
            SafetyRuleId::Sg5 => (
                "Unknown workflow identifier".to_string(),
                "Set `wf=` to a workflow registered in `.pidgin/WORKFLOW_REGISTRY.yaml`"
                    .to_string(),
            ),
            SafetyRuleId::Sg6 => (
                "Execution mode not allowed for this workflow".to_string(),
                "Change `mode=` to an allowed mode for the selected workflow".to_string(),
            ),
            SafetyRuleId::Sg7 => (
                "Note field isolation violation".to_string(),
                "Move structured fields out of `note=`".to_string(),
            ),
            SafetyRuleId::Sg8 => (
                "Required input reference failed to resolve".to_string(),
                "Ensure all required `in=[...]` files or aliases exist".to_string(),
            ),
            SafetyRuleId::Sg9 => (
                "Critical-risk `@run` lacks valid bound `@approval`".to_string(),
                format!(
                    "Create an `@approval {}` packet with `status=ok`, `human=yes`, `packet_hash={}` and run `pgn approve`",
                    packet.run_id, packet_sha256
                ),
            ),
        };
        findings.push(ExplainFinding {
            code: rule.to_string(),
            reason,
            minimal_fix,
        });
    }

    if let Err(e) = verify_capability_attenuation(&host_root, &packet) {
        findings.push(ExplainFinding {
            code: "ATTENUATION".to_string(),
            reason: e.to_string(),
            minimal_fix: "Restrict `do=[...]` to a subset of the parent packet's `do` actions"
                .to_string(),
        });
    }

    let required_inputs = get_required_inputs(&packet, &cfg.workflows);
    let ctx = ResolverContext {
        host_root: host_root.clone(),
        aliases: cfg.aliases,
        required_inputs,
    };
    let resolved = resolve_all(&packet, &ctx);
    for rule in check_resolved_refs_safety(&resolved, &cfg.safety_rules.private_paths) {
        findings.push(ExplainFinding {
            code: rule.to_string(),
            reason: "Resolved path matched private path rule".to_string(),
            minimal_fix: "Remove the private reference or alias target".to_string(),
        });
    }
    for r in &resolved {
        if r.required
            && matches!(
                r.status,
                ResolutionStatus::Unresolved | ResolutionStatus::Forbidden | ResolutionStatus::Missing
            )
        {
            findings.push(ExplainFinding {
                code: format!("{:?}", r.status).to_uppercase(),
                reason: format!("Required reference `{}` could not be resolved", r.original),
                minimal_fix: format!(
                    "Create the target file/blob or define `{}` in `.pidgin/REFERENCE_ALIASES.yaml`",
                    r.original
                ),
            });
        }
    }

    let ctx_plan = build_context_plan(&packet, &resolved);
    if ctx_plan.budget_exceeded {
        for err in ctx_plan.budget_errors {
            findings.push(ExplainFinding {
                code: "BUDGET".to_string(),
                reason: err,
                minimal_fix: "Use `#Lstart-end` / `@bytes=` ranges, `blob:sha256:...`, or raise `budget=[...]`".to_string(),
            });
        }
    }

    if json {
        let json_findings: Vec<serde_json::Value> = findings
            .iter()
            .map(|f| {
                serde_json::json!({
                    "code": f.code,
                    "reason": f.reason,
                    "minimal_fix": f.minimal_fix,
                })
            })
            .collect();
        let out = serde_json::json!({
            "file": file.display().to_string(),
            "run_id": packet.run_id,
            "policy_sha256": policy_sha256,
            "would_pass": findings.is_empty(),
            "findings": json_findings,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else if findings.is_empty() {
        println!(
            "{}: PASS (policy_sha256={})",
            file.display(),
            policy_sha256
        );
    } else {
        println!(
            "{}: BLOCKED ({} issue(s), policy_sha256={})",
            file.display(),
            findings.len(),
            policy_sha256
        );
        for f in &findings {
            println!("  [{}] {}", f.code, f.reason);
            println!("     -> fix: {}", f.minimal_fix);
        }
    }

    if !findings.is_empty() {
        std::process::exit(2);
    }
}
