use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use pidgin_protocol::ast::FieldValue;
use pidgin_protocol::parser::parse_packet;

pub fn run(old_file: PathBuf, new_file: PathBuf, json: bool) {
    let old_raw = fs::read_to_string(&old_file).unwrap_or_else(|e| {
        eprintln!("Error reading {}: {}", old_file.display(), e);
        std::process::exit(1);
    });
    let new_raw = fs::read_to_string(&new_file).unwrap_or_else(|e| {
        eprintln!("Error reading {}: {}", new_file.display(), e);
        std::process::exit(1);
    });
    let old_pkt = parse_packet(&old_raw).unwrap_or_else(|e| {
        eprintln!("Parse error in {}: {}", old_file.display(), e);
        std::process::exit(1);
    });
    let new_pkt = parse_packet(&new_raw).unwrap_or_else(|e| {
        eprintln!("Parse error in {}: {}", new_file.display(), e);
        std::process::exit(1);
    });

    let mut changed: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    let mut removed: Vec<String> = Vec::new();

    for (k, new_val) in &new_pkt.fields {
        match old_pkt.fields.get(k) {
            Some(old_val) if old_val == new_val => {}
            _ => {
                let val_json = match new_val {
                    FieldValue::Scalar(s) => serde_json::json!(s),
                    FieldValue::List(items) => serde_json::json!(items),
                };
                changed.insert(k.clone(), val_json);
            }
        }
    }
    for k in old_pkt.fields.keys() {
        if !new_pkt.fields.contains_key(k) {
            removed.push(k.clone());
        }
    }

    if json {
        let out = serde_json::json!({
            "delta_from": old_pkt.run_id,
            "delta_from_sha256": old_pkt.canonical_sha256(),
            "run_id": new_pkt.run_id,
            "changed_fields": changed,
            "removed_fields": removed,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else {
        println!(
            "@{} {} (delta_from={}@{})",
            new_pkt.directive.directive_name(),
            new_pkt.run_id,
            old_pkt.run_id,
            &old_pkt.canonical_sha256()[..12]
        );
        for (k, v) in &changed {
            println!("  + {}={}", k, v);
        }
        for k in &removed {
            println!("  - {}", k);
        }
    }
}
