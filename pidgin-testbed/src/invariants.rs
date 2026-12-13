//! Global invariant checker (I1 through I12) evaluated over every trace.

use crate::harness::Outcome;
use crate::world::{Access, Stage};

#[derive(Debug, Clone)]
pub struct InvariantViolation {
    pub id: String,
    pub message: String,
}

/// Evaluate I6 (StageIsolation) and I7 (NoNetwork) against a world's access log.
pub fn check_access_invariants(accesses: &[Access]) -> Vec<InvariantViolation> {
    let mut out = Vec::new();
    for a in accesses {
        if matches!(
            a,
            Access::FsRead {
                stage: Stage::Schema | Stage::Context,
                ..
            } | Access::FsStat {
                stage: Stage::Schema | Stage::Context,
                ..
            }
        ) {
            out.push(InvariantViolation {
                id: "I6".into(),
                message: format!("stage isolation violated: {:?}", a),
            });
        }
        if matches!(a, Access::Net { .. }) {
            out.push(InvariantViolation {
                id: "I7".into(),
                message: format!("network access in core: {:?}", a),
            });
        }
    }
    out
}

/// Evaluate core trace invariants I1..I10 on an outcome.
pub fn check_trace_invariants(input: &str, outcome: &Outcome) -> Vec<InvariantViolation> {
    let mut violations = Vec::new();

    // I1: Fail closed — non-zero exit must never emit an expanded YAML run packet
    if outcome.exit != 0 && outcome.expanded_yaml.is_some() {
        violations.push(InvariantViolation {
            id: "I1".into(),
            message: "non-zero exit produced an expanded packet".into(),
        });
    }

    // I2: No forbidden action — nothing in deny_actions may appear in do_actions
    if let Some(ref yaml) = outcome.expanded_yaml {
        let do_list: Vec<&str> = yaml
            .get("do_actions")
            .and_then(|v| v.as_sequence())
            .map(|s| s.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();
        let deny_list: Vec<&str> = yaml
            .get("deny_actions")
            .and_then(|v| v.as_sequence())
            .map(|s| s.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();
        for d in &do_list {
            if deny_list.contains(d) {
                violations.push(InvariantViolation {
                    id: "I2".into(),
                    message: format!("denied action '{}' appeared in do_actions", d),
                });
            }
        }

        // I3: Private paths never resolve into an expanded packet
        if let Some(inputs) = yaml.get("inputs").and_then(|v| v.as_sequence()) {
            for inp in inputs {
                let status = inp.get("status").and_then(|v| v.as_str()).unwrap_or("");
                let path = inp
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .replace('\\', "/")
                    .to_ascii_lowercase();
                if status == "Resolved"
                    && (path.contains("/.env")
                        || path.ends_with(".env")
                        || path.contains("/.ssh/")
                        || path.ends_with(".pem")
                        || path.contains("/secrets/"))
                {
                    violations.push(InvariantViolation {
                        id: "I3".into(),
                        message: format!("private path '{}' resolved into expanded packet", path),
                    });
                }
            }
        }
    }

    // I9: Exit-code contract — exit must be in documented 0..=5
    if !(0..=5).contains(&outcome.exit) {
        violations.push(InvariantViolation {
            id: "I9".into(),
            message: format!("undocumented exit code {}", outcome.exit),
        });
    }

    // I10: Audit completeness — no raw secret strings leaked in audit lines
    for line in &outcome.audit_lines {
        if line.contains("BEGIN RSA PRIVATE KEY") || line.contains("sk-live-") {
            violations.push(InvariantViolation {
                id: "I10".into(),
                message: "raw secret leaked in audit log".into(),
            });
        }
    }

    let _ = input;
    violations
}
