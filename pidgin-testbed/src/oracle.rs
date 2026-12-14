//! Independent, deliberately naive reference oracle derived solely from SPEC.md.
//! Shares zero code with `pidgin-protocol` so bugs in both are caught by differential testing.

use std::collections::{BTreeMap, HashSet};

use crate::world::WorldSpec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedVerdict {
    pub allowed: bool,
    pub expected_exit: i32,
    pub fired_rules: Vec<String>,
}

/// Naive line-by-line SPEC.md parser & validator.
pub fn decide(world: &WorldSpec, input: &str) -> ExpectedVerdict {
    let trimmed = input.strip_prefix('\u{FEFF}').unwrap_or(input).trim();
    if trimmed.len() > 1_000_000 {
        return ExpectedVerdict {
            allowed: false,
            expected_exit: 1,
            fired_rules: vec![],
        };
    }

    let mut directive = String::new();
    let mut fields: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut is_list_field: BTreeMap<String, bool> = BTreeMap::new();

    for raw_line in trimmed.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if directive.is_empty() {
            if !line.starts_with('@') {
                return ExpectedVerdict {
                    allowed: false,
                    expected_exit: 1,
                    fired_rules: vec![],
                };
            }
            let mut parts = line[1..].split_whitespace();
            let dir = parts.next().unwrap_or("");
            let run_id = parts.next().unwrap_or("");
            if dir.is_empty() || run_id.is_empty() {
                return ExpectedVerdict {
                    allowed: false,
                    expected_exit: 1,
                    fired_rules: vec![],
                };
            }
            directive = dir.to_string();
            continue;
        }

        let Some((k, v)) = line.split_once('=') else {
            return ExpectedVerdict {
                allowed: false,
                expected_exit: 1,
                fired_rules: vec![],
            };
        };
        if k.contains(char::is_whitespace) || v.starts_with(char::is_whitespace) {
            return ExpectedVerdict {
                allowed: false,
                expected_exit: 1,
                fired_rules: vec![],
            };
        }
        if fields.contains_key(k) {
            return ExpectedVerdict {
                allowed: false,
                expected_exit: 1,
                fired_rules: vec![],
            };
        }
        if v.starts_with('[') && v.ends_with(']') {
            let inner = &v[1..v.len() - 1];
            let items: Vec<String> = if inner.trim().is_empty() {
                vec![]
            } else {
                inner
                    .split(',')
                    .map(|s| s.trim().trim_matches('"').to_string())
                    .collect()
            };
            is_list_field.insert(k.to_string(), true);
            fields.insert(k.to_string(), items);
        } else {
            is_list_field.insert(k.to_string(), false);
            fields.insert(k.to_string(), vec![v.trim_matches('"').to_string()]);
        }
    }

    if directive.is_empty() {
        return ExpectedVerdict {
            allowed: false,
            expected_exit: 1,
            fired_rules: vec![],
        };
    }

    // Syntax check for @run
    if directive == "run" {
        for req in ["wf", "mode", "in", "out"] {
            if !fields.contains_key(req) {
                return ExpectedVerdict {
                    allowed: false,
                    expected_exit: 1,
                    fired_rules: vec![],
                };
            }
        }
        for list_req in ["in", "out"] {
            if !is_list_field.get(list_req).copied().unwrap_or(false) {
                return ExpectedVerdict {
                    allowed: false,
                    expected_exit: 1,
                    fired_rules: vec![],
                };
            }
        }
    }

    let mut rules = Vec::new();
    let do_set: HashSet<&str> = fields
        .get("do")
        .map(|v| v.iter().map(|s| s.as_str()).collect())
        .unwrap_or_default();
    let deny_set: HashSet<&str> = fields
        .get("deny")
        .map(|v| v.iter().map(|s| s.as_str()).collect())
        .unwrap_or_default();

    // SG-1: do & deny intersection
    if do_set.intersection(&deny_set).next().is_some() {
        rules.push("SG-1".to_string());
    }

    let human = fields
        .get("human")
        .and_then(|v| v.first())
        .map(|s| s.as_str())
        .unwrap_or("");

    // SG-2: human_gated without human=yes
    for act in &do_set {
        let is_gated = world
            .actions
            .get(*act)
            .map(|t| t == "human_gated")
            .unwrap_or_else(|| matches!(*act, "publish" | "delete" | "send"));
        if is_gated && human != "yes" {
            rules.push("SG-2".to_string());
            break;
        }
    }

    let risk = fields
        .get("risk")
        .and_then(|v| v.first())
        .map(|s| s.as_str())
        .unwrap_or("med");

    // SG-3: high/crit with human=no
    if (risk == "high" || risk == "crit") && human == "no" {
        rules.push("SG-3".to_string());
    }

    // SG-9: crit risk on @run without separate @approval
    if directive == "run" && risk == "crit" {
        rules.push("SG-9".to_string());
    }

    // SG-4: private paths in `in` or `out`
    for field in ["in", "out"] {
        if let Some(refs) = fields.get(field) {
            for r in refs {
                let lower = r.replace('\\', "/").to_ascii_lowercase();
                let bare = lower.split(':').nth(1).unwrap_or(&lower);
                if bare.contains(".env")
                    || bare.contains(".ssh")
                    || bare.ends_with(".pem")
                    || bare.contains("secrets")
                {
                    rules.push("SG-4".to_string());
                    break;
                }
            }
        }
    }

    // SG-5 / SG-6
    if let Some(wf) = fields.get("wf").and_then(|v| v.first())
        && !world.workflows.is_empty()
    {
        if let Some(wf_spec) = world.workflows.get(wf) {
            if let Some(mode) = fields.get("mode").and_then(|v| v.first())
                && !wf_spec.modes.contains(mode)
            {
                rules.push("SG-6".to_string());
            }
        } else {
            rules.push("SG-5".to_string());
        }
    }

    let allowed = rules.is_empty();
    ExpectedVerdict {
        allowed,
        expected_exit: if allowed { 0 } else { 2 },
        fired_rules: rules,
    }
}
