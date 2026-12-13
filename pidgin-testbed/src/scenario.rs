//! Declarative scenario runner with actors, virtual clock, and fault injection.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::harness::{CliTarget, Outcome, Target};
use crate::invariants::check_trace_invariants;
use crate::world::{MaterializedWorld, WorldSpec};

#[derive(Debug, Clone, Deserialize)]
pub struct ScenarioSpec {
    pub id: String,
    #[serde(default)]
    pub covers: Vec<String>,
    #[serde(default)]
    pub world: WorldSpec,
    #[serde(default)]
    pub steps: Vec<ScenarioStep>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScenarioStep {
    pub cmd: Option<String>,
    pub send: Option<String>,
    pub send_again: Option<String>,
    pub fault: Option<String>,
    pub advance_clock_s: Option<u64>,
    pub expect: Option<StepExpect>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StepExpect {
    pub exit: Option<i32>,
    pub exit_in: Option<Vec<i32>>,
    pub rule: Option<String>,
    pub expanded_risk: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ScenarioResult {
    pub id: String,
    pub covers: Vec<String>,
    pub passed: bool,
    pub details: Vec<String>,
    pub elapsed_ms: u128,
}

pub fn run_scenario_file(path: &Path, pgn_bin: &Path, seed: u64) -> ScenarioResult {
    let start = std::time::Instant::now();
    let raw = match fs::read_to_string(path) {
        Ok(r) => r,
        Err(e) => {
            return ScenarioResult {
                id: path.display().to_string(),
                covers: vec![],
                passed: false,
                details: vec![format!("read error: {}", e)],
                elapsed_ms: 0,
            };
        }
    };
    let spec: ScenarioSpec = match serde_yaml::from_str(&raw) {
        Ok(s) => s,
        Err(e) => {
            return ScenarioResult {
                id: path.display().to_string(),
                covers: vec![],
                passed: false,
                details: vec![format!("YAML error: {}", e)],
                elapsed_ms: 0,
            };
        }
    };

    let mut world = match MaterializedWorld::create(&spec.id, seed, &spec.world) {
        Ok(w) => w,
        Err(e) => {
            return ScenarioResult {
                id: spec.id,
                covers: spec.covers,
                passed: false,
                details: vec![format!("world setup error: {}", e)],
                elapsed_ms: 0,
            };
        }
    };

    let target = CliTarget {
        binary: pgn_bin.to_path_buf(),
    };
    let mut step_packets: BTreeMap<usize, String> = BTreeMap::new();
    let mut details = Vec::new();
    let mut passed = true;

    for (idx, step) in spec.steps.iter().enumerate() {
        if let Some(delta) = step.advance_clock_s {
            world.advance_clock(delta);
        }

        // Fault injection
        if let Some(ref fault) = step.fault {
            match fault.as_str() {
                "corrupt_ledger_tail" => {
                    let ledger = world.root().join(".pidgin").join("logs").join("ledger.jsonl");
                    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&ledger) {
                        use std::io::Write;
                        let _ = writeln!(f, "{{\"tampered\":true}}");
                    }
                    continue;
                }
                "toctou_modify_first_file" => {
                    if let Some((rel, _)) = spec.world.files.iter().next() {
                        let _ = fs::write(world.root().join(rel), b"TAMPERED_TOCTOU");
                    }
                    continue;
                }
                _ => {}
            }
        }

        let pkt_text = if let Some(ref s) = step.send {
            step_packets.insert(idx + 1, s.clone());
            s.clone()
        } else if let Some(ref ref_step) = step.send_again {
            let step_num = ref_step
                .strip_prefix("step-")
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(1);
            step_packets.get(&step_num).cloned().unwrap_or_default()
        } else {
            continue;
        };

        let pkt_file = match world.write_packet(&format!("step_{}.pgn", idx + 1), pkt_text.as_bytes()) {
            Ok(p) => p,
            Err(e) => {
                passed = false;
                details.push(format!("step {}: write error {}", idx + 1, e));
                continue;
            }
        };

        let subcmd = step.cmd.as_deref().unwrap_or_else(|| {
            if pkt_text.trim_start().starts_with("@approval") {
                "approve"
            } else {
                "run"
            }
        });

        let outcome: Outcome = if subcmd == "approve" {
            let out = Command::new(pgn_bin)
                .arg("approve")
                .arg(&pkt_file)
                .arg("--host")
                .arg(world.root())
                .output()
                .expect("failed to invoke pgn approve");
            Outcome {
                exit: out.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                expanded_yaml: None,
                audit_lines: vec![],
                elapsed: std::time::Duration::from_millis(1),
            }
        } else {
            target.invoke(world.root(), subcmd, &pkt_file)
        };

        // Check invariants I1..I10
        let invs = check_trace_invariants(&pkt_text, &outcome);
        for v in invs {
            passed = false;
            details.push(format!("step {} invariant {}: {}", idx + 1, v.id, v.message));
        }

        if let Some(ref exp) = step.expect {
            if let Some(exp_exit) = exp.exit
                && outcome.exit != exp_exit
            {
                passed = false;
                details.push(format!(
                    "step {}: expected exit {}, got {} (stderr: {})",
                    idx + 1,
                    exp_exit,
                    outcome.exit,
                    outcome.stderr.trim()
                ));
            }
            if let Some(ref allowed_exits) = exp.exit_in
                && !allowed_exits.contains(&outcome.exit)
            {
                passed = false;
                details.push(format!(
                    "step {}: expected exit in {:?}, got {}",
                    idx + 1,
                    allowed_exits,
                    outcome.exit
                ));
            }
            if let Some(ref exp_rule) = exp.rule {
                let combined = format!("{}\n{}", outcome.stdout, outcome.stderr);
                if !combined.contains(exp_rule) {
                    passed = false;
                    details.push(format!(
                        "step {}: expected rule '{}' in output, got: {}",
                        idx + 1,
                        exp_rule,
                        combined.trim()
                    ));
                }
            }
            if let Some(ref exp_risk) = exp.expanded_risk {
                let got_risk = outcome
                    .expanded_yaml
                    .as_ref()
                    .and_then(|y| y.get("effective_risk"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if got_risk != exp_risk {
                    passed = false;
                    details.push(format!(
                        "step {}: expected expanded risk '{}', got '{}'",
                        idx + 1,
                        exp_risk,
                        got_risk
                    ));
                }
            }
        }
    }

    ScenarioResult {
        id: spec.id,
        covers: spec.covers,
        passed,
        details,
        elapsed_ms: start.elapsed().as_millis(),
    }
}
