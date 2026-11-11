//! Cryptographic handoff receipts and anti-TOCTOU verification.
//!
//! At `check` / `expand` / `run` time, Pidgin hashes the `.pgn` packet and every
//! resolved file/blob input into a deterministic `HandoffReceipt` (optionally
//! signed with HMAC-SHA256 if `.pidgin/RECEIPT_KEY` or `PIDGIN_RECEIPT_KEY` is
//! present). Executors can call `verify_receipt` right before acting to ensure
//! neither the packet nor any referenced file changed after validation.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ast::PgnPacket;
use crate::cas::{hmac_sha256_hex, sha256_file, sha256_hex};
use crate::logging::iso8601_utc_now;
use crate::resolver::{ResolutionStatus, ResolvedRef};
use crate::safety::SafetyResult;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HandoffReceipt {
    pub receipt_version: String,
    pub run_id: String,
    pub issued_at_utc: String,
    pub packet_sha256: String,
    #[serde(default)]
    pub policy_sha256: String,
    pub effective_risk: String,
    pub human_required: bool,
    pub input_hashes: BTreeMap<String, String>,
    pub commitment: String,
    pub signed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReceiptVerification {
    pub valid: bool,
    pub packet_match: bool,
    pub commitment_match: bool,
    pub mismatched_inputs: Vec<String>,
    pub missing_inputs: Vec<String>,
}

fn load_hmac_key(host_root: &Path) -> Option<Vec<u8>> {
    if let Ok(env_key) = std::env::var("PIDGIN_RECEIPT_KEY")
        && !env_key.is_empty()
    {
        return Some(env_key.into_bytes());
    }
    let key_file = host_root.join(".pidgin").join("RECEIPT_KEY");
    std::fs::read(&key_file)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().as_bytes().to_vec())
        .filter(|k| !k.is_empty())
}

fn compute_commitment(
    run_id: &str,
    packet_sha256: &str,
    policy_sha256: &str,
    effective_risk: &str,
    human_required: bool,
    input_hashes: &BTreeMap<String, String>,
    key: Option<&[u8]>,
) -> (String, bool) {
    let mut canonical = format!(
        "v1|{}|{}|{}|{}|{}",
        run_id, packet_sha256, policy_sha256, effective_risk, human_required
    );
    for (k, v) in input_hashes {
        canonical.push('|');
        canonical.push_str(k);
        canonical.push('=');
        canonical.push_str(v);
    }
    if let Some(k) = key {
        (hmac_sha256_hex(k, canonical.as_bytes()), true)
    } else {
        (sha256_hex(canonical.as_bytes()), false)
    }
}

/// Issue a `HandoffReceipt` committing to the raw packet and all resolved file/blob inputs.
pub fn issue_receipt(
    packet_text: &str,
    packet: &PgnPacket,
    resolved_refs: &[ResolvedRef],
    safety: &SafetyResult,
    host_root: &Path,
) -> HandoffReceipt {
    let packet_sha256 = sha256_hex(packet_text.as_bytes());
    let mut input_hashes = BTreeMap::new();

    for r in resolved_refs {
        if r.status == ResolutionStatus::Resolved
            && let Some(path) = &r.resolved_path
            && path.is_file()
            && let Ok(digest) = sha256_file(path)
        {
            input_hashes.insert(r.original.clone(), digest);
        }
    }

    let policy_sha256 = crate::registry::compute_policy_hash(host_root);
    let key = load_hmac_key(host_root);
    let (commitment, signed) = compute_commitment(
        &packet.run_id,
        &packet_sha256,
        &policy_sha256,
        &safety.effective_risk,
        safety.human_required,
        &input_hashes,
        key.as_deref(),
    );

    HandoffReceipt {
        receipt_version: "1.0".to_string(),
        run_id: packet.run_id.clone(),
        issued_at_utc: iso8601_utc_now(),
        packet_sha256,
        policy_sha256,
        effective_risk: safety.effective_risk.clone(),
        human_required: safety.human_required,
        input_hashes,
        commitment,
        signed,
    }
}

/// Verify a `HandoffReceipt` against the current `.pgn` text and host filesystem (anti-TOCTOU).
pub fn verify_receipt(
    receipt: &HandoffReceipt,
    current_packet_text: &str,
    resolved_refs: &[ResolvedRef],
    host_root: &Path,
) -> ReceiptVerification {
    let current_packet_hash = sha256_hex(current_packet_text.as_bytes());
    let packet_match = current_packet_hash == receipt.packet_sha256;

    let key = load_hmac_key(host_root);
    let (expected_commitment, _) = compute_commitment(
        &receipt.run_id,
        &receipt.packet_sha256,
        &receipt.policy_sha256,
        &receipt.effective_risk,
        receipt.human_required,
        &receipt.input_hashes,
        key.as_deref(),
    );
    let commitment_match = if receipt.signed && key.is_none() {
        false
    } else {
        expected_commitment == receipt.commitment
    };

    let mut mismatched_inputs = Vec::new();
    let mut missing_inputs = Vec::new();

    for (ref_name, expected_hash) in &receipt.input_hashes {
        let Some(r) = resolved_refs.iter().find(|r| &r.original == ref_name) else {
            missing_inputs.push(ref_name.clone());
            continue;
        };
        let Some(path) = &r.resolved_path else {
            missing_inputs.push(ref_name.clone());
            continue;
        };
        match sha256_file(path) {
            Ok(actual) if &actual == expected_hash => {}
            Ok(_) => mismatched_inputs.push(ref_name.clone()),
            Err(_) => missing_inputs.push(ref_name.clone()),
        }
    }

    let valid = packet_match
        && commitment_match
        && mismatched_inputs.is_empty()
        && missing_inputs.is_empty();

    ReceiptVerification {
        valid,
        packet_match,
        commitment_match,
        mismatched_inputs,
        missing_inputs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_packet;
    use crate::safety::SafetyResult;

    #[test]
    fn receipt_detects_packet_and_file_tampering() {
        let dir = std::env::temp_dir().join(format!("pidgin_rcpt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("subject.md");
        std::fs::write(&file_path, b"original content").unwrap();

        let pgn = "@run test.rcpt\nwf=generic_review\nmode=draft\nin=[file:subject.md]\nout=[notes]";
        let packet = parse_packet(pgn).unwrap();
        let resolved = vec![ResolvedRef {
            original: "file:subject.md".into(),
            namespace: "file".into(),
            ref_id: "subject.md".into(),
            resolved_path: Some(file_path.clone()),
            confidence: 1.0,
            required: true,
            status: ResolutionStatus::Resolved,
        }];
        let safety = SafetyResult {
            allowed: true,
            blocked: false,
            fired_rules: vec![],
            human_required: false,
            effective_risk: "low".into(),
        };

        let receipt = issue_receipt(pgn, &packet, &resolved, &safety, &dir);
        let ok = verify_receipt(&receipt, pgn, &resolved, &dir);
        assert!(ok.valid);

        // Tamper with referenced file (TOCTOU)
        std::fs::write(&file_path, b"tampered content").unwrap();
        let bad_file = verify_receipt(&receipt, pgn, &resolved, &dir);
        assert!(!bad_file.valid);
        assert_eq!(bad_file.mismatched_inputs, vec!["file:subject.md"]);

        // Tamper with packet text
        let bad_pkt = verify_receipt(&receipt, "@run test.rcpt\nwf=other\nmode=draft\nin=[file:subject.md]\nout=[notes]", &resolved, &dir);
        assert!(!bad_pkt.valid);
        assert!(!bad_pkt.packet_match);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
