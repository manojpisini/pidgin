use std::fs;
use std::path::PathBuf;

use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::receipt::{HandoffReceipt, verify_receipt};
use pidgin_protocol::resolver::{ResolverContext, resolve_all};

use super::{canonicalize_host, get_required_inputs, load_pipeline_configs};

pub fn run(receipt_file: PathBuf, packet_file: PathBuf, host: PathBuf, json: bool) {
    let cfg = load_pipeline_configs(&host);
    let host_root = canonicalize_host(&host);

    let receipt_raw = fs::read_to_string(&receipt_file).unwrap_or_else(|e| {
        eprintln!("Error reading receipt {}: {}", receipt_file.display(), e);
        std::process::exit(1);
    });
    let receipt: HandoffReceipt = serde_json::from_str(&receipt_raw).unwrap_or_else(|e| {
        eprintln!("Invalid receipt JSON {}: {}", receipt_file.display(), e);
        std::process::exit(1);
    });

    let packet_raw = fs::read_to_string(&packet_file).unwrap_or_else(|e| {
        eprintln!("Error reading packet {}: {}", packet_file.display(), e);
        std::process::exit(1);
    });
    let packet = parse_packet(&packet_raw).unwrap_or_else(|e| {
        eprintln!("Parse error in {}: {}", packet_file.display(), e);
        std::process::exit(1);
    });

    let required_inputs = get_required_inputs(&packet, &cfg.workflows);
    let ctx = ResolverContext {
        host_root: host_root.clone(),
        aliases: cfg.aliases,
        required_inputs,
    };
    let resolved = resolve_all(&packet, &ctx);
    let verification = verify_receipt(&receipt, &packet_raw, &resolved, &host_root);

    if json {
        println!("{}", serde_json::to_string_pretty(&verification).unwrap());
    } else if verification.valid {
        println!("Receipt VALID for run_id={}", receipt.run_id);
    } else {
        eprintln!("Receipt INVALID for run_id={}", receipt.run_id);
        if !verification.packet_match {
            eprintln!("  - packet content changed since check/expand");
        }
        if !verification.commitment_match {
            eprintln!("  - cryptographic commitment/HMAC mismatch");
        }
        for m in &verification.mismatched_inputs {
            eprintln!("  - input modified (TOCTOU): {}", m);
        }
        for m in &verification.missing_inputs {
            eprintln!("  - input missing: {}", m);
        }
    }

    if !verification.valid {
        std::process::exit(2);
    }
}
