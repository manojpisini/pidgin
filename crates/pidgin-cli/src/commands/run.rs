use std::fs;
use std::path::PathBuf;

use pidgin_protocol::ast::{Directive, FieldValue};
use pidgin_protocol::cas::sha256_hex;
use pidgin_protocol::context::build_context_plan;
use pidgin_protocol::expander::expand_to_run_packet;
use pidgin_protocol::logging::{
    LedgerEntry, LogEvent, append_ledger_entry, has_valid_approval_for_packet, iso8601_utc_now,
    log_event,
};
use pidgin_protocol::memory::{MemoryTier, check_memory_write_gate, put_memory};
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::receipt::issue_receipt;
use pidgin_protocol::resolver::{ResolutionStatus, ResolverContext, resolve_all};
use pidgin_protocol::router::{explain_route, route_with_outcomes};
use pidgin_protocol::safety::{SafetyRuleId, check_resolved_refs_safety, check_safety};
use pidgin_protocol::state::{RunState, advance_run_state};
use pidgin_protocol::validator::schema::validate_schema;
use pidgin_protocol::validator::syntax::validate_syntax;

use super::{canonicalize_host, get_required_inputs, load_pipeline_configs, read_packet_input};

pub fn run(file: PathBuf, host: PathBuf, out: Option<PathBuf>, receipt_out: Option<PathBuf>) {
    let cfg = load_pipeline_configs(&host);
    let host_root = canonicalize_host(&host);
    let run_id;

    let content = read_packet_input(&file).unwrap_or_else(|e| {
        eprintln!("{}: Error reading file: {}", file.display(), e);
        std::process::exit(1);
    });
    let packet = match parse_packet(&content) {
        Ok(mut p) => {
            if let Some(FieldValue::Scalar(parent_id)) = p.fields.get("delta_from").cloned() {
                let parent_pgn = host_root
                    .join(".pidgin")
                    .join("state")
                    .join(format!("{}.pgn", parent_id));
                if let Ok(parent_raw) = fs::read_to_string(&parent_pgn)
                    && let Ok(parent_pkt) = parse_packet(&parent_raw)
                {
                    p.hydrate_from(&parent_pkt);
                }
            }
            run_id = p.run_id.clone();
            p
        }
        Err(e) => {
            eprintln!("{}: Parse error: {}", file.display(), e);
            let _ = log_event(
                &host
                    .join(".pidgin")
                    .join("logs")
                    .join("PIDGIN_RUNTIME_RUNS.csv"),
                &LogEvent::Parse {
                    run_id: file.display().to_string(),
                    ok: false,
                },
            );
            std::process::exit(1);
        }
    };
    let _ = log_event(
        &host
            .join(".pidgin")
            .join("logs")
            .join("PIDGIN_RUNTIME_RUNS.csv"),
        &LogEvent::Parse {
            run_id: run_id.clone(),
            ok: true,
        },
    );

    let syntax_errors = validate_syntax(&packet);
    let schema_errors = validate_schema(&packet, &cfg.workflows);
    if !syntax_errors.is_empty() || !schema_errors.is_empty() {
        eprintln!("{}: Validation errors", file.display());
        for err in &syntax_errors {
            eprintln!("  [{}] {}", err.code, err.message);
        }
        for err in &schema_errors {
            eprintln!("  [{}] {}", err.code, err.message);
        }
        let _ = log_event(
            &host
                .join(".pidgin")
                .join("logs")
                .join("PIDGIN_RUNTIME_RUNS.csv"),
            &LogEvent::Validate {
                run_id: run_id.clone(),
                ok: false,
            },
        );
        std::process::exit(1);
    }
    let _ = log_event(
        &host
            .join(".pidgin")
            .join("logs")
            .join("PIDGIN_RUNTIME_RUNS.csv"),
        &LogEvent::Validate {
            run_id: run_id.clone(),
            ok: true,
        },
    );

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
        && !has_valid_approval_for_packet(&host_root, &run_id, &packet_sha256, min_approvals)
    {
        safety.fired_rules.push(SafetyRuleId::Sg9);
        safety.blocked = true;
        safety.allowed = false;
    }
    let rules_str = safety
        .fired_rules
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let _ = log_event(
        &host
            .join(".pidgin")
            .join("logs")
            .join("PIDGIN_RUNTIME_RUNS.csv"),
        &LogEvent::SafetyGate {
            run_id: run_id.clone(),
            blocked: safety.blocked,
            rules: rules_str,
        },
    );
    if safety.blocked {
        eprintln!("{}: Blocked by safety", file.display());
        for rule in &safety.fired_rules {
            eprintln!("  [{}]", rule);
        }
        std::process::exit(2);
    }
    if let Err(e) = check_memory_write_gate(&packet, &safety.effective_risk) {
        eprintln!("{}: {}", file.display(), e);
        std::process::exit(2);
    }

    let required_inputs = get_required_inputs(&packet, &cfg.workflows);
    let ctx = ResolverContext {
        host_root: host_root.clone(),
        aliases: cfg.aliases,
        required_inputs,
    };
    let resolved = resolve_all(&packet, &ctx);

    let resolved_fired = check_resolved_refs_safety(&resolved, &cfg.safety_rules.private_paths);
    if !resolved_fired.is_empty() {
        for rule in &resolved_fired {
            eprintln!(
                "{}: Blocked by safety after resolution: {}",
                file.display(),
                rule
            );
        }
        std::process::exit(2);
    }

    let unresolved = resolved
        .iter()
        .filter(|r| {
            matches!(
                r.status,
                ResolutionStatus::Unresolved | ResolutionStatus::Forbidden
            )
        })
        .count();
    let _ = log_event(
        &host
            .join(".pidgin")
            .join("logs")
            .join("PIDGIN_RUNTIME_RUNS.csv"),
        &LogEvent::Resolve {
            run_id: run_id.clone(),
            refs_total: resolved.len(),
            refs_unresolved: unresolved,
        },
    );
    for r in &resolved {
        if r.status == ResolutionStatus::Forbidden {
            eprintln!(
                "{}: Forbidden reference (path traversal / unsafe Windows path blocked): {}",
                file.display(),
                r.original
            );
            std::process::exit(2);
        }
        if r.required && r.status == ResolutionStatus::Unresolved {
            eprintln!(
                "{}: Required reference unresolved: {}",
                file.display(),
                r.original
            );
            std::process::exit(3);
        }
    }

    let ctx_plan = build_context_plan(&packet, &resolved);
    if ctx_plan.budget_exceeded {
        for err in &ctx_plan.budget_errors {
            eprintln!("{}: Budget exceeded: {}", file.display(), err);
        }
        std::process::exit(2);
    }

    if let Err(e) = advance_run_state(&host_root, &packet, &packet_sha256, RunState::Checked) {
        eprintln!("{}: State/lineage error: {}", file.display(), e);
        std::process::exit(2);
    }
    if let Err(e) = advance_run_state(&host_root, &packet, &packet_sha256, RunState::Dispatched) {
        eprintln!("{}: State transition error: {}", file.display(), e);
        std::process::exit(2);
    }

    let decision = route_with_outcomes(&packet, &cfg.workflows, &safety, &host_root);
    let expanded = expand_to_run_packet(&packet, &resolved, &safety, &cfg.workflows);
    let yaml = serde_yaml::to_string(&expanded).unwrap_or_else(|e| {
        eprintln!("Error serializing: {}", e);
        std::process::exit(5);
    });
    let _ = log_event(
        &host
            .join(".pidgin")
            .join("logs")
            .join("PIDGIN_RUNTIME_RUNS.csv"),
        &LogEvent::Expand {
            run_id: run_id.clone(),
            packet_type: "run".to_string(),
        },
    );

    match out {
        Some(path) => {
            fs::write(&path, &yaml).unwrap_or_else(|e| {
                eprintln!("Error writing output: {}", e);
                std::process::exit(5);
            });
            println!(
                "{}: expanded -> {} (dry-run)",
                file.display(),
                path.display()
            );
        }
        None => {
            println!("---");
            println!("{}", yaml.trim());
            println!("---");
            println!("Route: {}", explain_route(&decision));
        }
    }

    if let Some(rcpt_path) = receipt_out {
        let rcpt = issue_receipt(&content, &packet, &resolved, &safety, &host_root);
        let rcpt_json = serde_json::to_string_pretty(&rcpt).unwrap_or_else(|e| {
            eprintln!("Error serializing receipt: {}", e);
            std::process::exit(5);
        });
        fs::write(&rcpt_path, rcpt_json).unwrap_or_else(|e| {
            eprintln!("Error writing receipt {}: {}", rcpt_path.display(), e);
            std::process::exit(5);
        });
    }

    // Persist canonical packet for delta_from= hydration and auto-capture episodic memory for @result
    let state_pgn = host_root
        .join(".pidgin")
        .join("state")
        .join(format!("{}.pgn", run_id));
    if let Some(parent) = state_pgn.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&state_pgn, packet.canonicalize());
    if packet.directive == Directive::Result {
        let summary = format!("wf={} risk={}", expanded.workflow, safety.effective_risk);
        let _ = put_memory(
            &host_root,
            &format!("episodic.{}", run_id),
            MemoryTier::Episodic,
            &summary,
            &run_id,
            1.0,
            Some("7d"),
        );
    }

    let _ = append_ledger_entry(
        &host_root,
        &LedgerEntry {
            ts_utc: iso8601_utc_now(),
            stage: "RUN".to_string(),
            run_id: run_id.clone(),
            packet_sha256: sha256_hex(content.as_bytes()),
            ok: true,
            details: format!("risk={} route={}", safety.effective_risk, decision.recommended_executor),
        },
    );

    let _ = log_event(
        &host
            .join(".pidgin")
            .join("logs")
            .join("PIDGIN_RUNTIME_RUNS.csv"),
        &LogEvent::Run {
            run_id: run_id.clone(),
            status: "dry_run_ok".to_string(),
        },
    );
}
