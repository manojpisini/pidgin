use std::fs;
use std::path::PathBuf;

use pidgin_protocol::ast::{Directive, FieldValue};
use pidgin_protocol::cas::sha256_hex;
use pidgin_protocol::logging::{ApprovalRecord, LedgerEntry, append_ledger_entry, iso8601_utc_now, record_approval};
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::validator::syntax::validate_syntax;

use super::canonicalize_host;

pub fn run(file: PathBuf, host: PathBuf) {
    let host_root = canonicalize_host(&host);
    let content = fs::read_to_string(&file).unwrap_or_else(|e| {
        eprintln!("{}: Error reading approval packet: {}", file.display(), e);
        std::process::exit(1);
    });
    let packet = parse_packet(&content).unwrap_or_else(|e| {
        eprintln!("{}: Parse error: {}", file.display(), e);
        std::process::exit(1);
    });
    if packet.directive != Directive::Approval {
        eprintln!("{}: Expected @approval directive", file.display());
        std::process::exit(1);
    }
    let syntax_errors = validate_syntax(&packet);
    if !syntax_errors.is_empty() {
        for err in &syntax_errors {
            eprintln!("  [{}] {}", err.code, err.message);
        }
        std::process::exit(1);
    }

    let status = match packet.fields.get("status") {
        Some(FieldValue::Scalar(s)) => s.clone(),
        _ => String::new(),
    };
    let human = match packet.fields.get("human") {
        Some(FieldValue::Scalar(s)) => s.clone(),
        _ => String::new(),
    };

    if status != "ok" || human != "yes" {
        eprintln!(
            "{}: Approval rejected (requires status=ok and human=yes)",
            file.display()
        );
        std::process::exit(2);
    }

    let packet_sha256 = sha256_hex(content.as_bytes());
    let target_packet_sha256 = packet.fields.get("packet_hash").and_then(|v| match v {
        FieldValue::Scalar(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    });
    let approver = packet.fields.get("approver").and_then(|v| match v {
        FieldValue::Scalar(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    });
    let expires_at_epoch_s = packet
        .fields
        .get("ttl")
        .and_then(|v| match v {
            FieldValue::Scalar(s) => pidgin_protocol::state::parse_ttl_secs(s),
            _ => None,
        })
        .map(|secs| pidgin_protocol::state::now_epoch_secs().saturating_add(secs));

    let record = ApprovalRecord {
        run_id: packet.run_id.clone(),
        status,
        human,
        approved_at_utc: iso8601_utc_now(),
        packet_sha256: packet_sha256.clone(),
        target_packet_sha256,
        approver,
        expires_at_epoch_s,
    };

    if let Err(e) = record_approval(&host_root, &record) {
        eprintln!("Failed to persist approval: {}", e);
        std::process::exit(5);
    }
    let _ = append_ledger_entry(
        &host_root,
        &LedgerEntry {
            ts_utc: record.approved_at_utc.clone(),
            stage: "APPROVAL".to_string(),
            run_id: packet.run_id.clone(),
            packet_sha256,
            ok: true,
            details: "status=ok human=yes".to_string(),
        },
    );

    println!("Recorded @approval for run_id={}", packet.run_id);
}
