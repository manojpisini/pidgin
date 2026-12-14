use std::fs;
use std::path::PathBuf;

use pidgin_protocol::ast::{Directive, FieldValue};
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::resolver::{ResolutionStatus, ResolverContext, resolve_all};
use pidgin_protocol::safety::check_safety;
use pidgin_protocol::validator::schema::validate_schema;
use pidgin_protocol::validator::syntax::validate_syntax;

use super::{canonicalize_host, get_required_inputs, load_pipeline_configs};

pub fn run(file: PathBuf, host: PathBuf, json: bool) {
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
    if packet.directive != Directive::Batch {
        eprintln!("{}: Expected @batch directive", file.display());
        std::process::exit(1);
    }

    let tasks = match packet.fields.get("tasks") {
        Some(FieldValue::List(items)) => items.clone(),
        _ => {
            eprintln!("{}: @batch requires tasks=[...]", file.display());
            std::process::exit(1);
        }
    };

    let mut results = Vec::new();
    let mut all_ok = true;
    for task_ref in &tasks {
        let task_path = if PathBuf::from(task_ref).is_absolute() {
            PathBuf::from(task_ref)
        } else {
            host_root.join(task_ref)
        };
        let task_ok = match fs::read_to_string(&task_path).and_then(|raw| {
            parse_packet(&raw).map_err(std::io::Error::other)
        }) {
            Ok(tp) => {
                let syn = validate_syntax(&tp);
                let sch = validate_schema(&tp, &cfg.workflows);
                let saf = check_safety(&tp, &cfg.actions, &cfg.safety_rules, &cfg.workflows);
                let req = get_required_inputs(&tp, &cfg.workflows);
                let ctx = ResolverContext {
                    host_root: host_root.clone(),
                    aliases: cfg.aliases.clone(),
                    required_inputs: req,
                };
                let res = resolve_all(&tp, &ctx);
                let missing_req = res.iter().any(|r| {
                    r.required
                        && matches!(
                            r.status,
                            ResolutionStatus::Unresolved
                                | ResolutionStatus::Forbidden
                                | ResolutionStatus::Missing
                        )
                });
                syn.is_empty() && sch.is_empty() && saf.allowed && !missing_req
            }
            Err(_) => false,
        };
        if !task_ok {
            all_ok = false;
        }
        results.push(serde_json::json!({ "task": task_ref, "ok": task_ok }));
    }

    if json {
        let out = serde_json::json!({
            "batch_run_id": packet.run_id,
            "all_ok": all_ok,
            "tasks": results,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else {
        println!(
            "@result {}.fan_in\nstatus={}\ncount={}",
            packet.run_id,
            if all_ok { "ok" } else { "failed" },
            tasks.len()
        );
    }

    if !all_ok {
        std::process::exit(2);
    }
}
