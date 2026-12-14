//! Cryptographic handoff receipts and anti-TOCTOU verification.
//!
//! At `check` / `expand` / `run` time, Pidgin hashes the `.pgn` packet and every
//! resolved file/blob input into a deterministic `HandoffReceipt` (optionally
//! signed with HMAC-SHA256 if `.pidgin/RECEIPT_KEY` or `PIDGIN_RECEIPT_KEY` is
//! present). Executors can call `verify_receipt` right before acting to ensure
//! neither the packet nor any referenced file changed after validation.

use std::collections::BTreeMap;
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
#[cfg(not(target_arch = "wasm32"))]
use rand_core::OsRng;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ed25519_signature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ed25519_pubkey: Option<String>,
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

fn parse_hex_exact<const N: usize>(hex: &str) -> Option<[u8; N]> {
    let s = hex.trim();
    if s.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, chunk) in s.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let hi = (chunk[0] as char).to_digit(16)? as u8;
        let lo = (chunk[1] as char).to_digit(16)? as u8;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn load_ed25519_signing_key(host_root: &Path) -> Option<SigningKey> {
    if let Ok(env_key) = std::env::var("PIDGIN_RECEIPT_ED25519_SK")
        && let Some(seed) = parse_hex_exact::<32>(&env_key)
    {
        return Some(SigningKey::from_bytes(&seed));
    }
    let key_file = host_root.join(".pidgin").join("RECEIPT_ED25519_SK");
    let raw = std::fs::read_to_string(&key_file).ok()?;
    parse_hex_exact::<32>(&raw).map(|seed| SigningKey::from_bytes(&seed))
}

fn load_ed25519_verifying_key(host_root: &Path) -> Option<VerifyingKey> {
    if let Ok(env_pk) = std::env::var("PIDGIN_RECEIPT_ED25519_PK")
        && let Some(bytes) = parse_hex_exact::<32>(&env_pk)
        && let Ok(vk) = VerifyingKey::from_bytes(&bytes)
    {
        return Some(vk);
    }
    let key_file = host_root.join(".pidgin").join("RECEIPT_ED25519_PK");
    if let Ok(raw) = std::fs::read_to_string(&key_file)
        && let Some(bytes) = parse_hex_exact::<32>(&raw)
        && let Ok(vk) = VerifyingKey::from_bytes(&bytes)
    {
        return Some(vk);
    }
    load_ed25519_signing_key(host_root).map(|sk| sk.verifying_key())
}

/// Generate a fresh Ed25519 keypair under `.pidgin/RECEIPT_ED25519_SK` and `.pidgin/RECEIPT_ED25519_PK`.
/// Returns `(pubkey_hex, sk_path, pk_path)`.
#[cfg(not(target_arch = "wasm32"))]
pub fn generate_ed25519_keypair(
    host_root: &Path,
    force: bool,
) -> Result<(String, std::path::PathBuf, std::path::PathBuf), String> {
    let cfg_dir = host_root.join(".pidgin");
    std::fs::create_dir_all(&cfg_dir).map_err(|e| format!("failed to create .pidgin dir: {e}"))?;
    let sk_path = cfg_dir.join("RECEIPT_ED25519_SK");
    let pk_path = cfg_dir.join("RECEIPT_ED25519_PK");
    if !force && (sk_path.exists() || pk_path.exists()) {
        return Err(
            "Ed25519 receipt keypair already exists (pass --force to overwrite)".to_string(),
        );
    }
    let mut seed = [0u8; 32];
    rand_core::RngCore::fill_bytes(&mut OsRng, &mut seed);
    let sk = SigningKey::from_bytes(&seed);
    let pk = sk.verifying_key();
    let sk_hex = encode_hex(&sk.to_bytes());
    let pk_hex = encode_hex(pk.as_bytes());
    std::fs::write(&sk_path, format!("{sk_hex}\n"))
        .map_err(|e| format!("failed to write signing key: {e}"))?;
    std::fs::write(&pk_path, format!("{pk_hex}\n"))
        .map_err(|e| format!("failed to write verifying key: {e}"))?;
    Ok((pk_hex, sk_path, pk_path))
}

fn canonical_commitment_payload(
    run_id: &str,
    packet_sha256: &str,
    policy_sha256: &str,
    effective_risk: &str,
    human_required: bool,
    input_hashes: &BTreeMap<String, String>,
) -> String {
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
    canonical
}

fn compute_commitment(
    canonical: &str,
    key: Option<&[u8]>,
) -> (String, bool) {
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
    let canonical = canonical_commitment_payload(
        &packet.run_id,
        &packet_sha256,
        &policy_sha256,
        &safety.effective_risk,
        safety.human_required,
        &input_hashes,
    );
    let key = load_hmac_key(host_root);
    let (commitment, hmac_signed) = compute_commitment(&canonical, key.as_deref());
    let (ed25519_signature, ed25519_pubkey) = match load_ed25519_signing_key(host_root) {
        Some(sk) => {
            let sig = sk.sign(canonical.as_bytes());
            let pk = sk.verifying_key();
            (
                Some(encode_hex(&sig.to_bytes())),
                Some(encode_hex(pk.as_bytes())),
            )
        }
        None => (None, None),
    };
    let signed = hmac_signed || ed25519_signature.is_some();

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
        ed25519_signature,
        ed25519_pubkey,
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

    let canonical = canonical_commitment_payload(
        &receipt.run_id,
        &receipt.packet_sha256,
        &receipt.policy_sha256,
        &receipt.effective_risk,
        receipt.human_required,
        &receipt.input_hashes,
    );
    let key = load_hmac_key(host_root);
    let (expected_commitment, _) = compute_commitment(&canonical, key.as_deref());
    let hmac_or_hash_ok = if receipt.signed && key.is_none() && receipt.ed25519_signature.is_none() {
        false
    } else {
        expected_commitment == receipt.commitment
    };
    let ed25519_ok = match &receipt.ed25519_signature {
        Some(sig_hex) => {
            let sig_ok = parse_hex_exact::<64>(sig_hex).map(|b| Signature::from_bytes(&b));
            let host_vk = load_ed25519_verifying_key(host_root);
            match (sig_ok, host_vk) {
                (Some(sig), Some(vk)) => {
                    let pubkey_matches = receipt
                        .ed25519_pubkey
                        .as_deref()
                        .is_none_or(|pk| pk == encode_hex(vk.as_bytes()));
                    pubkey_matches && vk.verify(canonical.as_bytes(), &sig).is_ok()
                }
                _ => false,
            }
        }
        None => true,
    };
    let commitment_match = hmac_or_hash_ok && ed25519_ok;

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

    #[test]
    fn ed25519_sign_and_verify_roundtrip() {
        let dir = std::env::temp_dir().join(format!("pidgin_ed25519_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".pidgin")).unwrap();
        let file_path = dir.join("subject.md");
        std::fs::write(&file_path, b"signed content").unwrap();

        let seed = [0x42u8; 32];
        let sk = SigningKey::from_bytes(&seed);
        std::fs::write(dir.join(".pidgin/RECEIPT_ED25519_SK"), encode_hex(&seed)).unwrap();
        std::fs::write(
            dir.join(".pidgin/RECEIPT_ED25519_PK"),
            encode_hex(sk.verifying_key().as_bytes()),
        )
        .unwrap();

        let pgn = "@run test.ed\nwf=generic_review\nmode=draft\nin=[file:subject.md]\nout=[notes]";
        let packet = parse_packet(pgn).unwrap();
        let resolved = vec![ResolvedRef {
            original: "file:subject.md".into(),
            namespace: "file".into(),
            ref_id: "subject.md".into(),
            resolved_path: Some(file_path),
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

        let mut receipt = issue_receipt(pgn, &packet, &resolved, &safety, &dir);
        assert!(receipt.signed);
        assert!(receipt.ed25519_signature.is_some());
        assert!(verify_receipt(&receipt, pgn, &resolved, &dir).valid);

        receipt.effective_risk = "crit".into();
        let tampered = verify_receipt(&receipt, pgn, &resolved, &dir);
        assert!(!tampered.valid);
        assert!(!tampered.commitment_match);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
