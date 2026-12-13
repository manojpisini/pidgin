//! Runner for the 34+3 inline YAML corpus cases (`cases/batch34.yaml`)
//! with extra assertions: empty stdout on failure, zero secret leaks in audit,
//! byte-identical expansion checks (#1 == #2 == #6), and note invariance (#31 == #1).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::harness::{CliTarget, PySdkTarget, Target};
use crate::invariants::check_trace_invariants;
use crate::scenario::ScenarioResult;
use crate::world::{MaterializedWorld, WorldSpec};

#[derive(Debug, Deserialize)]
pub struct BatchCasesFile {
    pub world: WorldSpec,
    pub cases: Vec<InlineCase>,
}

#[derive(Debug, Deserialize)]
pub struct InlineCase {
    pub id: String,
    #[serde(default)]
    pub covers: Vec<String>,
    pub packet: Option<String>,
    #[serde(default)]
    pub nul_byte: bool,
    #[serde(default)]
    pub oversize: bool,
    #[serde(default)]
    pub approval_step: Option<String>,
    #[serde(default)]
    pub fault: Option<String>,
    pub expect: InlineExpect,
}

#[derive(Debug, Deserialize)]
pub struct InlineExpect {
    pub exit: Option<i32>,
    pub exit_in: Option<Vec<i32>>,
    pub rule: Option<String>,
    pub same_expansion_as: Option<String>,
    pub same_decision_as: Option<String>,
    pub resolved_path_contains: Option<String>,
}

pub fn run_cases_file(path: &Path, pgn_bin: &Path, seed: u64, target_kind: &str) -> Vec<ScenarioResult> {
    let raw = fs::read_to_string(path).expect("failed to read cases file");
    let batch: BatchCasesFile = serde_yaml::from_str(&raw).expect("failed to parse cases YAML");

    let target: Box<dyn Target> = if target_kind == "pysdk" {
        Box::new(PySdkTarget {
            pgn_binary: pgn_bin.canonicalize().unwrap_or_else(|_| pgn_bin.to_path_buf()),
            python_src: Path::new("../python/pidgin-python/src")
                .canonicalize()
                .unwrap_or_else(|_| Path::new("../python/pidgin-python/src").to_path_buf()),
        })
    } else {
        Box::new(CliTarget {
            binary: pgn_bin.to_path_buf(),
        })
    };
    let mut results = Vec::new();
    let mut saved_expansions: BTreeMap<String, Option<serde_yaml::Value>> = BTreeMap::new();
    let mut saved_exits: BTreeMap<String, i32> = BTreeMap::new();

    for (idx, case) in batch.cases.iter().enumerate() {
        let start = std::time::Instant::now();
        let mut world =
            MaterializedWorld::create(&format!("case_{}", case.id), seed + idx as u64, &batch.world)
                .expect("world create failed");
        let mut details = Vec::new();
        let mut passed = true;

        if let Some(ref fault) = case.fault {
            match fault.as_str() {
                "corrupt_workflow_registry" => {
                    let _ = fs::write(
                        world.root().join(".pidgin").join("WORKFLOW_REGISTRY.yaml"),
                        b":::not valid yaml[[[",
                    );
                }
                "readonly_audit_dir" => {
                    let logs_dir = world.root().join(".pidgin").join("logs");
                    let _ = fs::remove_dir_all(&logs_dir);
                    // Create a regular file where logs/ directory is expected -> runtime I/O error
                    let _ = fs::write(&logs_dir, b"not_a_dir");
                }
                _ => {}
            }
        }

        // Optional pre-step @approval
        if let Some(ref appr_text) = case.approval_step {
            let appr_path = world
                .write_packet("approval.pgn", appr_text.as_bytes())
                .unwrap();
            let _ = Command::new(pgn_bin)
                .arg("approve")
                .arg(&appr_path)
                .arg("--host")
                .arg(world.root())
                .output();
        }

        let mut pkt_bytes: Vec<u8> = case.packet.clone().unwrap_or_default().into_bytes();
        if case.nul_byte {
            pkt_bytes.extend_from_slice(b"note=\"bad\0val\"\n");
        }
        if case.oversize {
            pkt_bytes.extend_from_slice(format!("note=\"{}\"\n", "A".repeat(12_000)).as_bytes());
        }

        let pkt_path = world
            .write_packet(&format!("case_{}.pgn", idx + 1), &pkt_bytes)
            .unwrap();
        let got = target.invoke(world.root(), "run", &pkt_path);

        // Invariant checks
        for v in check_trace_invariants(&String::from_utf8_lossy(&pkt_bytes), &got) {
            passed = false;
            details.push(format!("invariant {}: {}", v.id, v.message));
        }

        // Extra assertion: stdout must be empty on non-zero exit (no partial YAML leak) for CLI target
        if target_kind == "cli" && got.exit != 0 && !got.stdout.trim().is_empty() {
            passed = false;
            details.push(format!("non-empty stdout on failure: {}", got.stdout.trim()));
        }

        // Extra assertion: no secret value ("SECRET=1") in audit log
        for line in &got.audit_lines {
            if line.contains("SECRET=1") {
                passed = false;
                details.push("secret value leaked into audit log".into());
            }
        }

        if let Some(exp_exit) = case.expect.exit
            && got.exit != exp_exit
        {
            passed = false;
            details.push(format!(
                "expected exit {}, got {} (stderr={})",
                exp_exit,
                got.exit,
                got.stderr.trim()
            ));
        }
        if let Some(ref allowed) = case.expect.exit_in
            && !allowed.contains(&got.exit)
        {
            passed = false;
            details.push(format!(
                "expected exit in {:?}, got {} (stderr={})",
                allowed,
                got.exit,
                got.stderr.trim()
            ));
        }
        if let Some(ref exp_rule) = case.expect.rule {
            let combined = format!("{}\n{}", got.stdout, got.stderr);
            if !combined.contains(exp_rule) {
                passed = false;
                details.push(format!(
                    "expected rule/text '{}' in output, got: {}",
                    exp_rule,
                    combined.trim()
                ));
            }
        }
        if let Some(ref needle) = case.expect.resolved_path_contains {
            let ok = got.stdout.contains(needle);
            if !ok {
                passed = false;
                details.push(format!("expected resolved path containing '{}'", needle));
            }
        }
        let normalized_yaml = got.expanded_yaml.as_ref().map(|y| {
            let s = serde_yaml::to_string(y).unwrap_or_default();
            let root_s = world.root().display().to_string();
            let canon_root = world
                .root()
                .canonicalize()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| root_s.clone());
            let norm = s.replace(&canon_root, "<WORLD>").replace(&root_s, "<WORLD>");
            serde_yaml::from_str::<serde_yaml::Value>(&norm).unwrap_or_else(|_| y.clone())
        });

        if let Some(ref base_id) = case.expect.same_expansion_as
            && let Some(base_exp) = saved_expansions.get(base_id)
            && &normalized_yaml != base_exp
        {
            passed = false;
            details.push(format!("expansion differed from '{}'", base_id));
        }
        if let Some(ref base_id) = case.expect.same_decision_as
            && let Some(&base_exit) = saved_exits.get(base_id)
            && got.exit != base_exit
        {
            passed = false;
            details.push(format!(
                "decision exit {} differed from '{}' (exit {})",
                got.exit, base_id, base_exit
            ));
        }

        saved_expansions.insert(case.id.clone(), normalized_yaml);
        saved_exits.insert(case.id.clone(), got.exit);

        results.push(ScenarioResult {
            id: case.id.clone(),
            covers: case.covers.clone(),
            passed,
            details,
            elapsed_ms: start.elapsed().as_millis(),
        });
    }

    results
}
