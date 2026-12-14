use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

use pidgin_protocol::cas::sha256_hex;
use pidgin_protocol::expander::expand_to_run_packet;
use pidgin_protocol::logging::iso8601_utc_now;
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::resolver::{ResolutionStatus, ResolverContext, resolve_all};
use pidgin_protocol::router::{ExecutorOutcome, record_outcome, route_with_outcomes};
use pidgin_protocol::safety::{check_resolved_refs_safety, check_safety};
use pidgin_protocol::state::{RunState, advance_run_state};
use pidgin_protocol::validator::schema::validate_schema;
use pidgin_protocol::validator::syntax::validate_syntax;

use super::{canonicalize_host, get_required_inputs, load_pipeline_configs};

pub fn run(file: PathBuf, host: PathBuf, exec_override: Option<String>, dry_run: bool) {
    let cfg = load_pipeline_configs(&host);
    let host_root = canonicalize_host(&host);
    let content = fs::read_to_string(&file).unwrap_or_else(|e| {
        eprintln!("Error reading {}: {}", file.display(), e);
        std::process::exit(1);
    });
    let packet = parse_packet(&content).unwrap_or_else(|e| {
        eprintln!("Parse error: {}", e);
        std::process::exit(1);
    });

    let syn = validate_syntax(&packet);
    let sch = validate_schema(&packet, &cfg.workflows);
    if !syn.is_empty() || !sch.is_empty() {
        eprintln!("Validation failed");
        std::process::exit(1);
    }
    let safety = check_safety(&packet, &cfg.actions, &cfg.safety_rules, &cfg.workflows);
    if safety.blocked {
        eprintln!("Blocked by safety: {:?}", safety.fired_rules);
        std::process::exit(2);
    }

    let req = get_required_inputs(&packet, &cfg.workflows);
    let ctx = ResolverContext {
        host_root: host_root.clone(),
        aliases: cfg.aliases,
        required_inputs: req,
    };
    let resolved = resolve_all(&packet, &ctx);
    if !check_resolved_refs_safety(&resolved, &cfg.safety_rules.private_paths).is_empty() {
        eprintln!("Blocked by post-resolution safety");
        std::process::exit(2);
    }
    if resolved.iter().any(|r| {
        r.required
            && matches!(
                r.status,
                ResolutionStatus::Unresolved | ResolutionStatus::Forbidden | ResolutionStatus::Missing
            )
    }) {
        eprintln!("Unresolved required reference");
        std::process::exit(3);
    }

    let packet_sha = sha256_hex(content.as_bytes());
    if let Err(e) = advance_run_state(&host_root, &packet, &packet_sha, RunState::Checked) {
        eprintln!("State error: {}", e);
        std::process::exit(2);
    }
    if let Err(e) = advance_run_state(&host_root, &packet, &packet_sha, RunState::Dispatched) {
        eprintln!("State error: {}", e);
        std::process::exit(2);
    }

    let decision = route_with_outcomes(&packet, &cfg.workflows, &safety, &host_root);
    let expanded = expand_to_run_packet(&packet, &resolved, &safety, &cfg.workflows);
    let yaml = serde_yaml::to_string(&expanded).unwrap();
    let executor_cmd = exec_override.unwrap_or_else(|| decision.recommended_executor.clone());

    if dry_run {
        println!(
            "DRY-RUN dispatch -> executor={} run_id={} trace_id={}",
            executor_cmd, expanded.run_id, expanded.trace_id
        );
        return;
    }

    let start = Instant::now();
    let mut child = Command::new(&executor_cmd)
        .env("PIDGIN_RUN_ID", &expanded.run_id)
        .env("PIDGIN_TRACE_ID", &expanded.trace_id)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| {
            let _ = record_outcome(
                &host_root,
                &ExecutorOutcome {
                    ts_utc: iso8601_utc_now(),
                    run_id: expanded.run_id.clone(),
                    workflow: expanded.workflow.clone(),
                    executor: executor_cmd.clone(),
                    success: false,
                    latency_ms: start.elapsed().as_millis() as u64,
                    cost_tokens: 0,
                },
            );
            eprintln!("Failed to spawn executor '{}': {}", executor_cmd, e);
            std::process::exit(5);
        });

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(yaml.as_bytes());
    }
    let status = child.wait().unwrap_or_else(|e| {
        eprintln!("Error waiting for executor: {}", e);
        std::process::exit(5);
    });
    let ok = status.success();
    let _ = record_outcome(
        &host_root,
        &ExecutorOutcome {
            ts_utc: iso8601_utc_now(),
            run_id: expanded.run_id.clone(),
            workflow: expanded.workflow.clone(),
            executor: executor_cmd,
            success: ok,
            latency_ms: start.elapsed().as_millis() as u64,
            cost_tokens: 0,
        },
    );
    let _ = advance_run_state(
        &host_root,
        &packet,
        &packet_sha,
        if ok {
            RunState::Result
        } else {
            RunState::Rejected
        },
    );
    if !ok {
        std::process::exit(5);
    }
}
