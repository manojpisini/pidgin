//! Portable `.pgnb` handoff archive: packet + canonical digest + policy hash +
//! receipt + embedded content-addressed blobs in a single offline-verifiable file.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::cas::sha256_hex;
use crate::parser::parse_packet;
use crate::receipt::HandoffReceipt;
use crate::registry::compute_policy_hash;
use crate::resolver::{ResolutionStatus, ResolvedRef};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundledBlob {
    pub sha256: String,
    pub size_bytes: usize,
    pub data_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PgnbBundle {
    pub bundle_version: String,
    pub run_id: String,
    pub packet_text: String,
    pub canonical_sha256: String,
    pub policy_sha256: String,
    pub receipt: Option<HandoffReceipt>,
    pub blobs: BTreeMap<String, BundledBlob>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BundleVerification {
    pub valid: bool,
    pub canonical_match: bool,
    pub broken_blobs: Vec<String>,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.as_chunks::<4>().0 {
        let v0 = b64_val(chunk[0])?;
        let v1 = b64_val(chunk[1])?;
        let p2 = chunk[2] == b'=';
        let p3 = chunk[3] == b'=';
        let v2 = if p2 { 0 } else { b64_val(chunk[2])? };
        let v3 = if p3 { 0 } else { b64_val(chunk[3])? };
        let triple = ((v0 as u32) << 18) | ((v1 as u32) << 12) | ((v2 as u32) << 6) | (v3 as u32);
        out.push(((triple >> 16) & 0xff) as u8);
        if !p2 {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if !p3 {
            out.push((triple & 0xff) as u8);
        }
    }
    Some(out)
}

/// Pack a packet, its resolved file/blob payloads, policy hash, and optional receipt into a `.pgnb` bundle.
pub fn pack_bundle(
    packet_text: &str,
    resolved: &[ResolvedRef],
    receipt: Option<HandoffReceipt>,
    host_root: &Path,
) -> Result<PgnbBundle, String> {
    let packet = parse_packet(packet_text).map_err(|e| e.to_string())?;
    let mut blobs = BTreeMap::new();
    for r in resolved {
        if r.status == ResolutionStatus::Resolved
            && let Some(path) = &r.resolved_path
            && path.is_file()
        {
            let data = fs::read(path).map_err(|e| e.to_string())?;
            let sha256 = sha256_hex(&data);
            blobs.insert(
                r.original.clone(),
                BundledBlob {
                    sha256,
                    size_bytes: data.len(),
                    data_b64: base64_encode(&data),
                },
            );
        }
    }

    Ok(PgnbBundle {
        bundle_version: "1.0".to_string(),
        run_id: packet.run_id.clone(),
        packet_text: packet_text.to_string(),
        canonical_sha256: packet.canonical_sha256(),
        policy_sha256: compute_policy_hash(host_root),
        receipt,
        blobs,
    })
}

/// Verify a `.pgnb` bundle offline: checks canonical packet digest and every embedded blob's SHA-256.
pub fn verify_bundle(bundle: &PgnbBundle) -> BundleVerification {
    let canonical_match = parse_packet(&bundle.packet_text)
        .map(|p| p.canonical_sha256() == bundle.canonical_sha256)
        .unwrap_or(false);

    let mut broken_blobs = Vec::new();
    for (name, blob) in &bundle.blobs {
        let ok = base64_decode(&blob.data_b64)
            .map(|bytes| bytes.len() == blob.size_bytes && sha256_hex(&bytes) == blob.sha256)
            .unwrap_or(false);
        if !ok {
            broken_blobs.push(name.clone());
        }
    }

    let valid = canonical_match && broken_blobs.is_empty();
    BundleVerification {
        valid,
        canonical_match,
        broken_blobs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_pack_and_verify_roundtrip() {
        let dir = std::env::temp_dir().join(format!("pidgin_bundle_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("doc.txt");
        fs::write(&file, b"hello bundle world").unwrap();

        let pgn = "@run test.bundle\nwf=generic_review\nmode=draft\nin=[file:doc.txt]\nout=[notes]";
        let resolved = vec![ResolvedRef {
            original: "file:doc.txt".into(),
            namespace: "file".into(),
            ref_id: "doc.txt".into(),
            resolved_path: Some(file),
            confidence: 1.0,
            required: true,
            status: ResolutionStatus::Resolved,
        }];

        let mut bundle = pack_bundle(pgn, &resolved, None, &dir).unwrap();
        assert!(verify_bundle(&bundle).valid);

        // Tamper with embedded blob
        bundle.blobs.get_mut("file:doc.txt").unwrap().sha256 = "0".repeat(64);
        let bad = verify_bundle(&bundle);
        assert!(!bad.valid);
        assert_eq!(bad.broken_blobs, vec!["file:doc.txt"]);

        let _ = fs::remove_dir_all(&dir);
    }
}
