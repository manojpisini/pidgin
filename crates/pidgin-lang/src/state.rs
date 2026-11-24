//! Run lifecycle state machine, idempotency keys, lineage DAG, and TTL semantics.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::ast::{FieldValue, PgnPacket};
use crate::logging::iso8601_utc_now;

pub const DEFAULT_MAX_HOPS: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Drafted,
    Checked,
    Dispatched,
    Running,
    Result,
    Approved,
    Rejected,
    Closed,
}

impl std::fmt::Display for RunState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            RunState::Drafted => "drafted",
            RunState::Checked => "checked",
            RunState::Dispatched => "dispatched",
            RunState::Running => "running",
            RunState::Result => "result",
            RunState::Approved => "approved",
            RunState::Rejected => "rejected",
            RunState::Closed => "closed",
        };
        write!(f, "{}", s)
    }
}

pub fn can_transition(from: RunState, to: RunState) -> bool {
    matches!(
        (from, to),
        (RunState::Drafted, RunState::Checked)
            | (RunState::Drafted, RunState::Rejected)
            | (RunState::Checked, RunState::Dispatched)
            | (RunState::Checked, RunState::Approved)
            | (RunState::Checked, RunState::Rejected)
            | (RunState::Checked, RunState::Closed)
            | (RunState::Dispatched, RunState::Running)
            | (RunState::Dispatched, RunState::Result)
            | (RunState::Dispatched, RunState::Rejected)
            | (RunState::Running, RunState::Result)
            | (RunState::Running, RunState::Rejected)
            | (RunState::Result, RunState::Approved)
            | (RunState::Result, RunState::Rejected)
            | (RunState::Result, RunState::Closed)
            | (RunState::Approved, RunState::Dispatched)
            | (RunState::Approved, RunState::Closed)
            | (RunState::Rejected, RunState::Closed)
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineageInfo {
    pub parent: Option<String>,
    pub trace: Option<String>,
    pub hop: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRecord {
    pub run_id: String,
    pub state: RunState,
    pub packet_sha256: String,
    pub idempotency_key: Option<String>,
    pub lineage: LineageInfo,
    #[serde(default)]
    pub do_actions: Vec<String>,
    #[serde(default)]
    pub deny_actions: Vec<String>,
    #[serde(default)]
    pub estimated_tokens: u64,
    #[serde(default)]
    pub estimated_bytes: u64,
    pub ttl_secs: Option<u64>,
    pub expires_at_epoch_s: Option<u64>,
    pub updated_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IdempotencyEntry {
    idempotency_key: String,
    run_id: String,
    packet_sha256: String,
    recorded_at_utc: String,
}

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error("illegal state transition from {0} to {1}")]
    IllegalTransition(RunState, RunState),
    #[error("lineage cycle detected involving run_id '{0}'")]
    LineageCycle(String),
    #[error("hop limit exceeded: hop={0} > max={1}")]
    HopLimitExceeded(u32, u32),
    #[error("packet TTL expired for run_id '{0}'")]
    TtlExpired(String),
    #[error("duplicate idempotency_key '{0}' already bound to run_id '{1}'")]
    DuplicateIdempotencyKey(String, String),
    #[error("capability escalation: child requests '{0}' not permitted by parent '{1}'")]
    CapabilityEscalation(String, String),
    #[error("replay detected: nonce '{0}' has already been consumed")]
    NonceReplayed(String),
    #[error("state I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("state YAML error: {0}")]
    Yaml(#[from] serde_yaml::Error),
}

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Parse `ttl=` values like `24h`, `30m`, `60s`, `7d`, or bare seconds.
pub fn parse_ttl_secs(raw: &str) -> Option<u64> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(n) = s.strip_suffix('d') {
        n.trim().parse::<u64>().ok().map(|v| v * 86_400)
    } else if let Some(n) = s.strip_suffix('h') {
        n.trim().parse::<u64>().ok().map(|v| v * 3_600)
    } else if let Some(n) = s.strip_suffix('m') {
        n.trim().parse::<u64>().ok().map(|v| v * 60)
    } else if let Some(n) = s.strip_suffix('s') {
        n.trim().parse::<u64>().ok()
    } else {
        s.parse::<u64>().ok()
    }
}

pub fn extract_lineage(packet: &PgnPacket) -> LineageInfo {
    let parent = packet.fields.get("parent").and_then(|v| match v {
        FieldValue::Scalar(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    });
    let trace = packet.fields.get("trace").and_then(|v| match v {
        FieldValue::Scalar(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    });
    let hop = packet
        .fields
        .get("hop")
        .and_then(|v| match v {
            FieldValue::Scalar(s) => s.parse::<u32>().ok(),
            _ => None,
        })
        .unwrap_or(0);
    LineageInfo { parent, trace, hop }
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn state_path(host_root: &Path, run_id: &str) -> PathBuf {
    host_root
        .join(".pidgin")
        .join("state")
        .join(format!("{}.yaml", sanitize_id(run_id)))
}

fn idempotency_path(host_root: &Path, key: &str) -> PathBuf {
    host_root
        .join(".pidgin")
        .join("state")
        .join("idempotency")
        .join(format!("{}.yaml", sanitize_id(key)))
}

pub fn load_run_record(host_root: &Path, run_id: &str) -> Option<RunRecord> {
    let raw = fs::read_to_string(state_path(host_root, run_id)).ok()?;
    serde_yaml::from_str(&raw).ok()
}

pub fn save_run_record(host_root: &Path, record: &RunRecord) -> Result<(), StateError> {
    let path = state_path(host_root, &record.run_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let yaml = serde_yaml::to_string(record)?;
    fs::write(path, yaml)?;
    Ok(())
}

/// Validate hop limits and ensure `parent=` links form an acyclic DAG.
pub fn validate_lineage_dag(
    host_root: &Path,
    run_id: &str,
    lineage: &LineageInfo,
    max_hops: u32,
) -> Result<(), StateError> {
    if lineage.hop > max_hops {
        return Err(StateError::HopLimitExceeded(lineage.hop, max_hops));
    }
    let mut seen = HashSet::new();
    seen.insert(run_id.to_string());
    let mut cursor = lineage.parent.clone();
    while let Some(parent_id) = cursor {
        if !seen.insert(parent_id.clone()) {
            return Err(StateError::LineageCycle(parent_id));
        }
        cursor = load_run_record(host_root, &parent_id).and_then(|r| r.lineage.parent);
    }
    Ok(())
}

/// Check idempotency key uniqueness; returns `Ok(Some(existing_run_id))` if already recorded.
pub fn check_idempotency(host_root: &Path, key: &str) -> Option<String> {
    let raw = fs::read_to_string(idempotency_path(host_root, key)).ok()?;
    let entry: IdempotencyEntry = serde_yaml::from_str(&raw).ok()?;
    Some(entry.run_id)
}

pub fn record_idempotency(
    host_root: &Path,
    key: &str,
    run_id: &str,
    packet_sha256: &str,
) -> Result<(), StateError> {
    let path = idempotency_path(host_root, key);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let entry = IdempotencyEntry {
        idempotency_key: key.to_string(),
        run_id: run_id.to_string(),
        packet_sha256: packet_sha256.to_string(),
        recorded_at_utc: iso8601_utc_now(),
    };
    fs::write(path, serde_yaml::to_string(&entry)?)?;
    Ok(())
}

fn extract_list(packet: &PgnPacket, key: &str) -> Vec<String> {
    packet
        .fields
        .get(key)
        .and_then(|v| match v {
            FieldValue::List(items) => Some(items.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Enforce monotonic capability attenuation across `parent=` chains:
/// child `do` must be a subset of parent `do` (when parent specifies `do`),
/// and child `do` must never re-enable any action in parent `deny`.
pub fn verify_capability_attenuation(
    host_root: &Path,
    packet: &PgnPacket,
) -> Result<(), StateError> {
    let lineage = extract_lineage(packet);
    let child_do = extract_list(packet, "do");
    let mut cursor = lineage.parent;
    let mut seen = HashSet::new();
    seen.insert(packet.run_id.clone());

    while let Some(parent_id) = cursor {
        if !seen.insert(parent_id.clone()) {
            return Err(StateError::LineageCycle(parent_id));
        }
        let Some(parent_rec) = load_run_record(host_root, &parent_id) else {
            break;
        };
        for action in &child_do {
            if parent_rec.deny_actions.contains(action) {
                return Err(StateError::CapabilityEscalation(action.clone(), parent_id));
            }
            if !parent_rec.do_actions.is_empty() && !parent_rec.do_actions.contains(action) {
                return Err(StateError::CapabilityEscalation(action.clone(), parent_id));
            }
        }
        cursor = parent_rec.lineage.parent;
    }
    Ok(())
}

/// Sum cumulative tokens and bytes across a `trace=` chain and check against limits.
pub fn sum_trace_usage(host_root: &Path, trace_id: &str) -> (u64, u64) {
    let dir = host_root.join(".pidgin").join("state");
    let Ok(entries) = fs::read_dir(&dir) else {
        return (0, 0);
    };
    let (mut tokens, mut bytes) = (0u64, 0u64);
    for item in entries.flatten() {
        let p = item.path();
        if p.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(rec) = serde_yaml::from_str::<RunRecord>(&raw)
            && rec.lineage.trace.as_deref() == Some(trace_id)
        {
            tokens = tokens.saturating_add(rec.estimated_tokens);
            bytes = bytes.saturating_add(rec.estimated_bytes);
        }
    }
    (tokens, bytes)
}

/// Advance a run's lifecycle state, enforcing transitions, TTL, lineage DAG, attenuation, and idempotency.
pub fn advance_run_state(
    host_root: &Path,
    packet: &PgnPacket,
    packet_sha256: &str,
    next_state: RunState,
) -> Result<RunRecord, StateError> {
    let lineage = extract_lineage(packet);
    validate_lineage_dag(host_root, &packet.run_id, &lineage, DEFAULT_MAX_HOPS)?;
    verify_capability_attenuation(host_root, packet)?;

    let do_actions = extract_list(packet, "do");
    let deny_actions = extract_list(packet, "deny");

    let idempotency_key = packet.fields.get("idempotency_key").and_then(|v| match v {
        FieldValue::Scalar(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    });

    let ttl_secs = packet.fields.get("ttl").and_then(|v| match v {
        FieldValue::Scalar(s) => parse_ttl_secs(s),
        _ => None,
    });

    let now = now_epoch_secs();

    if let Some(FieldValue::Scalar(nonce)) = packet.fields.get("nonce")
        && !nonce.trim().is_empty()
    {
        let nonce_path = host_root
            .join(".pidgin")
            .join("state")
            .join("nonces")
            .join(format!("{}.yaml", sanitize_id(nonce)));
        if nonce_path.exists() {
            return Err(StateError::NonceReplayed(nonce.clone()));
        }
        if let Some(parent) = nonce_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&nonce_path, format!("run_id: {}\n", packet.run_id))?;
    }

    if let Some(existing) = load_run_record(host_root, &packet.run_id) {
        if let Some(exp) = existing.expires_at_epoch_s
            && now > exp
        {
            return Err(StateError::TtlExpired(packet.run_id.clone()));
        }
        if existing.state != next_state && !can_transition(existing.state, next_state) {
            return Err(StateError::IllegalTransition(existing.state, next_state));
        }
        let updated = RunRecord {
            run_id: packet.run_id.clone(),
            state: next_state,
            packet_sha256: packet_sha256.to_string(),
            idempotency_key: idempotency_key.or(existing.idempotency_key),
            lineage,
            do_actions: if do_actions.is_empty() {
                existing.do_actions
            } else {
                do_actions
            },
            deny_actions: if deny_actions.is_empty() {
                existing.deny_actions
            } else {
                deny_actions
            },
            estimated_tokens: existing.estimated_tokens,
            estimated_bytes: existing.estimated_bytes,
            ttl_secs: ttl_secs.or(existing.ttl_secs),
            expires_at_epoch_s: existing.expires_at_epoch_s,
            updated_at_utc: iso8601_utc_now(),
        };
        save_run_record(host_root, &updated)?;
        return Ok(updated);
    }

    if let Some(ref key) = idempotency_key
        && let Some(prev_run) = check_idempotency(host_root, key)
        && prev_run != packet.run_id
    {
        return Err(StateError::DuplicateIdempotencyKey(key.clone(), prev_run));
    }

    // Initial state starts at Drafted; allow advancing Drafted -> Checked/Rejected
    if next_state != RunState::Drafted && !can_transition(RunState::Drafted, next_state) {
        return Err(StateError::IllegalTransition(RunState::Drafted, next_state));
    }

    let expires_at_epoch_s = ttl_secs.map(|t| now.saturating_add(t));
    let record = RunRecord {
        run_id: packet.run_id.clone(),
        state: next_state,
        packet_sha256: packet_sha256.to_string(),
        idempotency_key: idempotency_key.clone(),
        lineage,
        do_actions,
        deny_actions,
        estimated_tokens: 0,
        estimated_bytes: 0,
        ttl_secs,
        expires_at_epoch_s,
        updated_at_utc: iso8601_utc_now(),
    };
    save_run_record(host_root, &record)?;
    if let Some(ref key) = idempotency_key {
        record_idempotency(host_root, key, &packet.run_id, packet_sha256)?;
    }
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_packet;

    #[test]
    fn ttl_parsing_and_transitions() {
        assert_eq!(parse_ttl_secs("24h"), Some(86_400));
        assert_eq!(parse_ttl_secs("30m"), Some(1_800));
        assert_eq!(parse_ttl_secs("45s"), Some(45));
        assert!(can_transition(RunState::Drafted, RunState::Checked));
        assert!(!can_transition(RunState::Drafted, RunState::Closed));
    }

    #[test]
    fn lineage_cycle_and_hop_limit_detected() {
        let dir = std::env::temp_dir().join(format!("pidgin_state_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let p1 = parse_packet("@run run.a\nwf=generic_review\nmode=draft\nin=[x]\nout=[y]\nparent=run.b\nhop=1").unwrap();
        let p2 = parse_packet("@run run.b\nwf=generic_review\nmode=draft\nin=[x]\nout=[y]\nparent=run.a\nhop=2").unwrap();

        advance_run_state(&dir, &p1, "hash1", RunState::Checked).unwrap();
        let err = advance_run_state(&dir, &p2, "hash2", RunState::Checked).unwrap_err();
        assert!(matches!(err, StateError::LineageCycle(_)));

        let too_deep = parse_packet("@run run.deep\nwf=generic_review\nmode=draft\nin=[x]\nout=[y]\nhop=99").unwrap();
        let hop_err = advance_run_state(&dir, &too_deep, "hash3", RunState::Checked).unwrap_err();
        assert!(matches!(hop_err, StateError::HopLimitExceeded(99, _)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn monotonic_capability_attenuation_blocks_escalation() {
        let dir = std::env::temp_dir().join(format!("pidgin_atten_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let parent = parse_packet(
            "@run run.parent\nwf=generic_review\nmode=draft\nin=[x]\nout=[y]\ndo=[draft,review]\ndeny=[publish]",
        )
        .unwrap();
        advance_run_state(&dir, &parent, "phash", RunState::Checked).unwrap();

        // Valid attenuated child
        let child_ok = parse_packet(
            "@run run.child_ok\nwf=generic_review\nmode=draft\nin=[x]\nout=[y]\nparent=run.parent\nhop=1\ndo=[draft]",
        )
        .unwrap();
        assert!(verify_capability_attenuation(&dir, &child_ok).is_ok());

        // Child attempting to escalate to `publish` (in parent's deny list & outside parent's do list)
        let child_bad = parse_packet(
            "@run run.child_bad\nwf=generic_review\nmode=draft\nin=[x]\nout=[y]\nparent=run.parent\nhop=1\ndo=[draft,publish]",
        )
        .unwrap();
        let err = verify_capability_attenuation(&dir, &child_bad).unwrap_err();
        assert!(matches!(err, StateError::CapabilityEscalation(_, _)));

        let _ = fs::remove_dir_all(&dir);
    }
}
