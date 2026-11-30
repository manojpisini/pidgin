//! Tiered memory store (`working`, `episodic`, `semantic`) with TTL, provenance,
//! confidence, and fail-closed memory write-gating.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ast::{FieldValue, PgnPacket};
use crate::cas::{hmac_sha256_hex, sha256_bytes};
use crate::logging::iso8601_utc_now;
use crate::state::{now_epoch_secs, parse_ttl_secs};

/// Redact common secret/token patterns before persisting to memory or logs.
pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    for prefix in ["sk-", "ghp_", "gho_", "AKIA", "xoxb-", "Bearer "] {
        let mut search_from = 0usize;
        while let Some(rel) = out[search_from..].find(prefix) {
            let start = search_from + rel;
            let val_start = start + prefix.len();
            let mut end = val_start;
            for ch in out[val_start..].chars() {
                if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                    end += ch.len_utf8();
                } else {
                    break;
                }
            }
            if end > val_start + 4 {
                out.replace_range(start..end, "[REDACTED]");
                search_from = start + "[REDACTED]".len();
            } else {
                search_from = val_start;
            }
        }
    }
    if out.contains("PRIVATE KEY-----") {
        return "[REDACTED_PRIVATE_KEY]".to_string();
    }
    out
}

fn load_store_key(host_root: &Path) -> Option<Vec<u8>> {
    if let Ok(k) = std::env::var("PIDGIN_STORE_KEY")
        && !k.is_empty()
    {
        return Some(k.into_bytes());
    }
    let path = host_root.join(".pidgin").join("STORE_KEY");
    fs::read(&path).ok().filter(|b| !b.is_empty())
}

fn xor_keystream(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (counter, chunk) in data.chunks(32).enumerate() {
        let mut block_in = Vec::with_capacity(key.len() + nonce.len() + 8);
        block_in.extend_from_slice(key);
        block_in.extend_from_slice(nonce);
        block_in.extend_from_slice(&(counter as u64).to_le_bytes());
        let mask = sha256_bytes(&block_in);
        for (i, &b) in chunk.iter().enumerate() {
            out.push(b ^ mask[i]);
        }
    }
    out
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for pair in s.as_bytes().as_chunks::<2>().0 {
        let hi = (pair[0] as char).to_digit(16)? as u8;
        let lo = (pair[1] as char).to_digit(16)? as u8;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn encrypt_if_keyed(host_root: &Path, plaintext: &str) -> String {
    let Some(key) = load_store_key(host_root) else {
        return plaintext.to_string();
    };
    let nonce = now_epoch_secs().to_le_bytes();
    let cipher = xor_keystream(&key, &nonce, plaintext.as_bytes());
    let mut mac_in = nonce.to_vec();
    mac_in.extend_from_slice(&cipher);
    let tag = hmac_sha256_hex(&key, &mac_in);
    format!("ENC1:{}:{}:{}", hex_encode(&nonce), tag, hex_encode(&cipher))
}

fn decrypt_if_keyed(host_root: &Path, stored: &str) -> Option<String> {
    let Some(rest) = stored.strip_prefix("ENC1:") else {
        return Some(stored.to_string());
    };
    let key = load_store_key(host_root)?;
    let mut parts = rest.splitn(3, ':');
    let nonce = hex_decode(parts.next()?)?;
    let expected_tag = parts.next()?;
    let cipher = hex_decode(parts.next()?)?;
    let mut mac_in = nonce.clone();
    mac_in.extend_from_slice(&cipher);
    if hmac_sha256_hex(&key, &mac_in) != expected_tag {
        return None;
    }
    let plain = xor_keystream(&key, &nonce, &cipher);
    String::from_utf8(plain).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryTier {
    Working,
    Episodic,
    Semantic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub key: String,
    pub tier: MemoryTier,
    pub value: String,
    pub provenance: String,
    pub confidence: f32,
    pub created_at_utc: String,
    pub expires_at_epoch_s: Option<u64>,
}

fn sanitize_key(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn memory_path(host_root: &Path, key: &str) -> PathBuf {
    host_root
        .join(".pidgin")
        .join("memory")
        .join(format!("{}.yaml", sanitize_key(key)))
}

pub fn put_memory(
    host_root: &Path,
    key: &str,
    tier: MemoryTier,
    value: &str,
    provenance: &str,
    confidence: f32,
    ttl: Option<&str>,
) -> std::io::Result<MemoryEntry> {
    let path = memory_path(host_root, key);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let expires_at_epoch_s = ttl
        .and_then(parse_ttl_secs)
        .map(|s| now_epoch_secs().saturating_add(s));
    let entry = MemoryEntry {
        key: key.to_string(),
        tier,
        value: redact_secrets(value),
        provenance: provenance.to_string(),
        confidence: confidence.clamp(0.0, 1.0),
        created_at_utc: iso8601_utc_now(),
        expires_at_epoch_s,
    };
    let yaml = serde_yaml::to_string(&entry).map_err(std::io::Error::other)?;
    fs::write(&path, encrypt_if_keyed(host_root, &yaml))?;
    Ok(entry)
}

pub fn get_memory(host_root: &Path, key: &str) -> Option<MemoryEntry> {
    let path = memory_path(host_root, key);
    let raw = fs::read_to_string(&path).ok()?;
    let decrypted = decrypt_if_keyed(host_root, raw.trim())?;
    let entry: MemoryEntry = serde_yaml::from_str(&decrypted).ok()?;
    if let Some(exp) = entry.expires_at_epoch_s
        && now_epoch_secs() > exp
    {
        return None;
    }
    Some(entry)
}

/// Remove expired memory entries and return count pruned.
pub fn prune_expired_memory(host_root: &Path) -> std::io::Result<usize> {
    let dir = host_root.join(".pidgin").join("memory");
    if !dir.is_dir() {
        return Ok(0);
    }
    let now = now_epoch_secs();
    let mut pruned = 0usize;
    for item in fs::read_dir(&dir)? {
        let item = item?;
        let path = item.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(entry) = serde_yaml::from_str::<MemoryEntry>(&raw)
            && let Some(exp) = entry.expires_at_epoch_s
            && now > exp
        {
            fs::remove_file(&path)?;
            pruned += 1;
        }
    }
    Ok(pruned)
}

/// Check memory write-gating: writing to `mem:` in `out` or `do=[promote_memory]`
/// requires `human=yes` whenever `taint=` is present or risk is not `low`.
pub fn check_memory_write_gate(packet: &PgnPacket, effective_risk: &str) -> Result<(), String> {
    let writes_mem_out = matches!(
        packet.fields.get("out"),
        Some(FieldValue::List(items)) if items.iter().any(|i| i.starts_with("mem:"))
    );
    let promotes = matches!(
        packet.fields.get("do"),
        Some(FieldValue::List(items)) if items.iter().any(|i| i == "promote_memory")
    );
    if !writes_mem_out && !promotes {
        return Ok(());
    }
    let has_human_yes = matches!(
        packet.fields.get("human"),
        Some(FieldValue::Scalar(s)) if s == "yes"
    );
    let has_taint = match packet.fields.get("taint") {
        Some(FieldValue::Scalar(s)) => !s.trim().is_empty(),
        Some(FieldValue::List(items)) => !items.is_empty(),
        None => false,
    };
    if (has_taint || effective_risk != "low") && !has_human_yes {
        return Err(
            "memory write-gate: durable `mem:` write requires `human=yes` when tainted or risk != low"
                .to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_packet;

    #[test]
    fn memory_put_get_and_write_gate() {
        let dir = std::env::temp_dir().join(format!("pidgin_mem_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        put_memory(&dir, "fact.1", MemoryTier::Semantic, "rust", "run.1", 0.95, Some("1h")).unwrap();
        let got = get_memory(&dir, "fact.1").unwrap();
        assert_eq!(got.value, "rust");

        let tainted_write = parse_packet(
            "@run mem.write\nwf=generic_review\nmode=draft\nin=[a]\nout=[mem:fact.2]\ntaint=web",
        )
        .unwrap();
        assert!(check_memory_write_gate(&tainted_write, "low").is_err());

        let approved_write = parse_packet(
            "@run mem.write\nwf=generic_review\nmode=draft\nin=[a]\nout=[mem:fact.2]\ntaint=web\nhuman=yes",
        )
        .unwrap();
        assert!(check_memory_write_gate(&approved_write, "med").is_ok());

        let _ = fs::remove_dir_all(&dir);
    }
}
