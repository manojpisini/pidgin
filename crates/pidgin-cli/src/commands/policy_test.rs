use std::fs;
use std::path::PathBuf;

use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::registry::{evaluate_custom_policies, load_custom_policies};
use pidgin_protocol::safety::check_safety;

use super::{canonicalize_host, load_pipeline_configs};

pub fn run(suite_file: PathBuf, host: PathBuf) {
    let cfg = load_pipeline_configs(&host);
    let host_root = canonicalize_host(&host);
    let custom = load_custom_policies(&host_root);

    let raw = fs::read_to_string(&suite_file).unwrap_or_else(|e| {
        eprintln!("Error reading {}: {}", suite_file.display(), e);
        std::process::exit(1);
    });
    let doc: serde_yaml::Value = serde_yaml::from_str(&raw).unwrap_or_else(|e| {
        eprintln!("Invalid YAML {}: {}", suite_file.display(), e);
        std::process::exit(1);
    });
    let cases = doc
        .get("cases")
        .and_then(|v| v.as_sequence())
        .unwrap_or_else(|| {
            eprintln!("Suite must contain a `cases:` list");
            std::process::exit(1);
        });

    let mut failed = 0usize;
    for (idx, case) in cases.iter().enumerate() {
        let name = case
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("unnamed");
        let packet_text = case.get("packet").and_then(|v| v.as_str()).unwrap_or("");
        let expect_allowed = case
            .get("expect_allowed")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let expect_rule = case.get("expect_rule").and_then(|v| v.as_str());

        let packet = match parse_packet(packet_text) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("FAIL [{}] #{}: parse error: {}", name, idx + 1, e);
                failed += 1;
                continue;
            }
        };

        let sres = check_safety(&packet, &cfg.actions, &cfg.safety_rules, &cfg.workflows);
        let custom_hits = evaluate_custom_policies(&packet, &custom);
        let allowed = sres.allowed && custom_hits.is_empty();

        let mut rule_matched = true;
        if let Some(er) = expect_rule {
            rule_matched = sres.fired_rules.iter().any(|r| r.to_string() == er)
                || custom_hits.iter().any(|(id, _)| id == er);
        }

        if allowed == expect_allowed && rule_matched {
            println!("PASS {}", name);
        } else {
            eprintln!(
                "FAIL {} (expected allowed={} rule={:?}, got allowed={} rules={:?} custom={:?})",
                name, expect_allowed, expect_rule, allowed, sres.fired_rules, custom_hits
            );
            failed += 1;
        }
    }

    if failed > 0 {
        std::process::exit(2);
    }
}
