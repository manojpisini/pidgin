use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ast::{FieldValue, PgnPacket};
use crate::logging::iso8601_utc_now;
use crate::registry::WorkflowRegistry;
use crate::safety::SafetyResult;

#[derive(Debug, Serialize)]
pub struct RouteDecision {
    pub recommended_executor: String,
    pub fallback_executor: String,
    pub reason: String,
    pub human_required: bool,
}

pub fn route(
    packet: &PgnPacket,
    registry: &WorkflowRegistry,
    safety: &SafetyResult,
) -> RouteDecision {
    let wf_name = packet
        .fields
        .get("wf")
        .and_then(|v| match v {
            FieldValue::Scalar(s) => Some(s.as_str()),
            _ => None,
        })
        .unwrap_or("unknown");

    let explicit_route = packet.fields.get("route").and_then(|v| match v {
        FieldValue::Scalar(s) => Some(s.clone()),
        _ => None,
    });

    let (recommended, fallback) = if let Some(route_val) = &explicit_route {
        (
            route_val.clone(),
            registry
                .workflows
                .get(wf_name)
                .map(|w| w.fallback_executor.clone())
                .unwrap_or_else(|| "unknown".to_string()),
        )
    } else if let Some(entry) = registry.workflows.get(wf_name) {
        (
            entry.recommended_executor.clone(),
            entry.fallback_executor.clone(),
        )
    } else {
        ("unknown".to_string(), "unknown".to_string())
    };

    RouteDecision {
        recommended_executor: recommended,
        fallback_executor: fallback,
        reason: if explicit_route.is_some() {
            "explicit_route".to_string()
        } else {
            format!("workflow_{}", wf_name)
        },
        human_required: safety.human_required,
    }
}

pub fn explain_route(decision: &RouteDecision) -> String {
    format!(
        "Route: {} (fallback: {}), human_required: {}, reason: {}",
        decision.recommended_executor,
        decision.fallback_executor,
        decision.human_required,
        decision.reason
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutorOutcome {
    pub ts_utc: String,
    pub run_id: String,
    pub workflow: String,
    pub executor: String,
    pub success: bool,
    pub latency_ms: u64,
    pub cost_tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ExecutorStats {
    pub runs: u64,
    pub successes: u64,
    pub avg_latency_ms: u64,
    pub success_rate: f64,
}

pub fn record_outcome(host_root: &Path, outcome: &ExecutorOutcome) -> std::io::Result<()> {
    let path = host_root.join(".pidgin").join("logs").join("outcomes.jsonl");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let ts = if outcome.ts_utc.is_empty() {
        iso8601_utc_now()
    } else {
        outcome.ts_utc.clone()
    };
    let line = format!(
        "{{\"ts_utc\":\"{}\",\"run_id\":\"{}\",\"workflow\":\"{}\",\"executor\":\"{}\",\"success\":{},\"latency_ms\":{},\"cost_tokens\":{}}}",
        ts.replace('"', "'"),
        outcome.run_id.replace('"', "'"),
        outcome.workflow.replace('"', "'"),
        outcome.executor.replace('"', "'"),
        outcome.success,
        outcome.latency_ms,
        outcome.cost_tokens
    );
    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(file, "{}", line)?;
    file.flush()?;
    Ok(())
}

pub fn compute_executor_stats(
    host_root: &Path,
    workflow: &str,
) -> BTreeMap<String, ExecutorStats> {
    let path = host_root.join(".pidgin").join("logs").join("outcomes.jsonl");
    let Ok(content) = std::fs::read_to_string(&path) else {
        return BTreeMap::new();
    };
    let mut totals: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    for line in content.lines().filter(|l| !l.trim().is_empty()) {
        if let Ok(entry) = serde_yaml::from_str::<ExecutorOutcome>(line)
            && entry.workflow == workflow
        {
            let e = totals.entry(entry.executor).or_insert((0, 0, 0));
            e.0 += 1;
            if entry.success {
                e.1 += 1;
            }
            e.2 += entry.latency_ms;
        }
    }
    totals
        .into_iter()
        .map(|(exec, (runs, succ, lat))| {
            let stats = ExecutorStats {
                runs,
                successes: succ,
                avg_latency_ms: lat.checked_div(runs).unwrap_or(0),
                success_rate: if runs > 0 {
                    succ as f64 / runs as f64
                } else {
                    0.0
                },
            };
            (exec, stats)
        })
        .collect()
}

/// Deterministic outcome-aware routing: promotes `fallback_executor` if primary
/// has >= 3 recorded runs with < 50% success rate and fallback has a higher rate.
pub fn route_with_outcomes(
    packet: &PgnPacket,
    registry: &WorkflowRegistry,
    safety: &SafetyResult,
    host_root: &Path,
) -> RouteDecision {
    let mut decision = route(packet, registry, safety);
    if decision.reason == "explicit_route" {
        return decision;
    }
    let wf_name = packet
        .fields
        .get("wf")
        .and_then(|v| match v {
            FieldValue::Scalar(s) => Some(s.as_str()),
            _ => None,
        })
        .unwrap_or("unknown");

    let stats = compute_executor_stats(host_root, wf_name);
    if let Some(primary) = stats.get(&decision.recommended_executor)
        && primary.runs >= 3
        && primary.success_rate < 0.5
        && let Some(fallback) = stats.get(&decision.fallback_executor)
        && fallback.success_rate > primary.success_rate
    {
        std::mem::swap(
            &mut decision.recommended_executor,
            &mut decision.fallback_executor,
        );
        decision.reason = format!(
            "fallback_promoted_by_outcomes(primary_rate={:.2},fallback_rate={:.2})",
            primary.success_rate, fallback.success_rate
        );
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_packet;


    #[test]
    fn outcome_aware_router_promotes_fallback() {
        let dir = std::env::temp_dir().join(format!("pidgin_router_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let workflows: WorkflowRegistry = serde_yaml::from_str(
            "workflows:\n  generic_review:\n    description: Review\n    risk_default: med\n    allowed_modes: [draft, review, approval]\n    required_inputs: [primary_subject, source_refs]\n    expected_outputs: [review_notes]\n    recommended_executor: claude-code\n    fallback_executor: opencode\n",
        )
        .unwrap();
        let pkt = parse_packet("@run test.rt\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]").unwrap();
        let safety = SafetyResult {
            allowed: true,
            blocked: false,
            fired_rules: vec![],
            human_required: false,
            effective_risk: "low".into(),
        };

        for i in 0..3 {
            record_outcome(
                &dir,
                &ExecutorOutcome {
                    ts_utc: String::new(),
                    run_id: format!("r.{}", i),
                    workflow: "generic_review".into(),
                    executor: "claude-code".into(),
                    success: false,
                    latency_ms: 100,
                    cost_tokens: 50,
                },
            )
            .unwrap();
        }
        record_outcome(
            &dir,
            &ExecutorOutcome {
                ts_utc: String::new(),
                run_id: "r.ok".into(),
                workflow: "generic_review".into(),
                executor: "opencode".into(),
                success: true,
                latency_ms: 80,
                cost_tokens: 40,
            },
        )
        .unwrap();

        let dec = route_with_outcomes(&pkt, &workflows, &safety, &dir);
        assert_eq!(dec.recommended_executor, "opencode");
        assert!(dec.reason.starts_with("fallback_promoted_by_outcomes"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
