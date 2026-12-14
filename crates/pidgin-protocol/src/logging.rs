use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

const MAX_LOG_LINE: usize = 4096;

fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|&c| c.is_ascii_graphic() || c == ' ' || c == '\t')
        .take(256)
        .collect()
}

#[derive(Debug)]
pub enum LogEvent {
    Parse {
        run_id: String,
        ok: bool,
    },
    Validate {
        run_id: String,
        ok: bool,
    },
    SafetyGate {
        run_id: String,
        blocked: bool,
        rules: String,
    },
    Resolve {
        run_id: String,
        refs_total: usize,
        refs_unresolved: usize,
    },
    Expand {
        run_id: String,
        packet_type: String,
    },
    Run {
        run_id: String,
        status: String,
    },
}

pub fn log_event(path: &Path, event: &LogEvent) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let timestamp = iso8601_utc_now();
    let line = format_line(timestamp, event);

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{}", line)?;
    file.flush()?;
    Ok(())
}

/// Full ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SS.mmmZ`) using pure stdlib time.
pub fn iso8601_utc_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);

    // Howard Hinnant's civil_from_days algorithm (days since 1970-01-01)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    let h = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    let s = secs_of_day % 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year, m, d, h, min, s, millis
    )
}

fn format_line(timestamp: String, event: &LogEvent) -> String {
    let line = match event {
        LogEvent::Parse { run_id, ok } => {
            format!(
                "[{}] PARSE {} {}",
                timestamp,
                if *ok { "OK" } else { "FAIL" },
                sanitize(run_id)
            )
        }
        LogEvent::Validate { run_id, ok } => {
            format!(
                "[{}] VALIDATE {} {}",
                timestamp,
                if *ok { "OK" } else { "FAIL" },
                sanitize(run_id)
            )
        }
        LogEvent::SafetyGate {
            run_id,
            blocked,
            rules,
        } => {
            format!(
                "[{}] SAFETY {} {} rules=[{}]",
                timestamp,
                if *blocked { "BLOCKED" } else { "PASS" },
                sanitize(run_id),
                sanitize(rules),
            )
        }
        LogEvent::Resolve {
            run_id,
            refs_total,
            refs_unresolved,
        } => {
            format!(
                "[{}] RESOLVE {} refs={} unresolved={}",
                timestamp,
                sanitize(run_id),
                refs_total,
                refs_unresolved
            )
        }
        LogEvent::Expand {
            run_id,
            packet_type,
        } => {
            format!(
                "[{}] EXPAND {} type={}",
                timestamp,
                sanitize(run_id),
                sanitize(packet_type)
            )
        }
        LogEvent::Run { run_id, status } => {
            format!(
                "[{}] RUN {} status={}",
                timestamp,
                sanitize(run_id),
                sanitize(status)
            )
        }
    };
    if line.len() > MAX_LOG_LINE {
        line[..MAX_LOG_LINE].to_string()
    } else {
        line
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LedgerEntry {
    pub ts_utc: String,
    pub stage: String,
    pub run_id: String,
    pub packet_sha256: String,
    pub ok: bool,
    pub details: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChainedLedgerEntry {
    pub seq: u64,
    pub ts_utc: String,
    pub stage: String,
    pub run_id: String,
    pub packet_sha256: String,
    pub ok: bool,
    pub details: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LedgerChainStatus {
    pub valid: bool,
    pub entries: usize,
    pub broken_at_seq: Option<u64>,
    pub head_hash: String,
}

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn compute_entry_hash(seq: u64, entry: &LedgerEntry, prev_hash: &str) -> String {
    let payload = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        seq,
        entry.ts_utc,
        entry.stage,
        entry.run_id,
        entry.packet_sha256,
        entry.ok,
        entry.details,
        prev_hash
    );
    crate::cas::sha256_hex(payload.as_bytes())
}

fn compute_chained_hash(entry: &ChainedLedgerEntry) -> String {
    let payload = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        entry.seq,
        entry.ts_utc,
        entry.stage,
        entry.run_id,
        entry.packet_sha256,
        entry.ok,
        entry.details,
        entry.prev_hash
    );
    crate::cas::sha256_hex(payload.as_bytes())
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct AdvisoryLock(std::path::PathBuf);

impl Drop for AdvisoryLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn acquire_lock(target: &Path) -> Option<AdvisoryLock> {
    let lock_path = target.with_extension("lock");
    for _ in 0..50 {
        if OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .is_ok()
        {
            return Some(AdvisoryLock(lock_path));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    None
}

/// Append a hash-chained JSONL event to `<host_root>/.pidgin/logs/ledger.jsonl`.
pub fn append_ledger_entry(host_root: &Path, entry: &LedgerEntry) -> std::io::Result<()> {
    let path = host_root.join(".pidgin").join("logs").join("ledger.jsonl");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _lock = acquire_lock(&path);

    let (seq, prev_hash) = if path.exists() {
        let content = std::fs::read_to_string(&path)?;
        if let Some(last_line) = content.lines().rev().find(|l| !l.trim().is_empty())
            && let Ok(last) = serde_yaml::from_str::<ChainedLedgerEntry>(last_line)
        {
            (last.seq + 1, last.entry_hash)
        } else {
            (1, GENESIS_HASH.to_string())
        }
    } else {
        (1, GENESIS_HASH.to_string())
    };

    let entry_hash = compute_entry_hash(seq, entry, &prev_hash);

    let json_line = format!(
        "{{\"seq\":{},\"ts_utc\":{},\"stage\":{},\"run_id\":{},\"packet_sha256\":{},\"ok\":{},\"details\":{},\"prev_hash\":{},\"entry_hash\":{}}}",
        seq,
        json_escape(&entry.ts_utc),
        json_escape(&entry.stage),
        json_escape(&entry.run_id),
        json_escape(&entry.packet_sha256),
        entry.ok,
        json_escape(&entry.details),
        json_escape(&prev_hash),
        json_escape(&entry_hash),
    );
    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(file, "{}", json_line)?;
    file.flush()?;
    Ok(())
}

/// Verify the hash chain of `<host_root>/.pidgin/logs/ledger.jsonl`.
pub fn verify_ledger_chain(host_root: &Path) -> std::io::Result<LedgerChainStatus> {
    let path = host_root.join(".pidgin").join("logs").join("ledger.jsonl");
    if !path.exists() {
        return Ok(LedgerChainStatus {
            valid: true,
            entries: 0,
            broken_at_seq: None,
            head_hash: GENESIS_HASH.to_string(),
        });
    }
    let content = std::fs::read_to_string(&path)?;
    let mut expected_prev = GENESIS_HASH.to_string();
    let mut count = 0usize;

    for (idx, line) in content.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let seq_expected = (idx + 1) as u64;
        let Ok(parsed) = serde_yaml::from_str::<ChainedLedgerEntry>(line) else {
            return Ok(LedgerChainStatus {
                valid: false,
                entries: count,
                broken_at_seq: Some(seq_expected),
                head_hash: expected_prev,
            });
        };
        let recomputed = compute_chained_hash(&parsed);
        if parsed.seq != seq_expected
            || parsed.prev_hash != expected_prev
            || parsed.entry_hash != recomputed
        {
            return Ok(LedgerChainStatus {
                valid: false,
                entries: count,
                broken_at_seq: Some(parsed.seq),
                head_hash: expected_prev,
            });
        }
        expected_prev = parsed.entry_hash;
        count += 1;
    }

    Ok(LedgerChainStatus {
        valid: true,
        entries: count,
        broken_at_seq: None,
        head_hash: expected_prev,
    })
}

/// Read all JSONL ledger lines matching `run_id` for replay/audit.
pub fn read_ledger_for_run(host_root: &Path, run_id: &str) -> std::io::Result<Vec<String>> {
    let path = host_root.join(".pidgin").join("logs").join("ledger.jsonl");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(&path)?;
    let needle = format!("\"run_id\":{}", json_escape(run_id));
    Ok(content
        .lines()
        .filter(|line| line.contains(&needle))
        .map(|s| s.to_string())
        .collect())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ApprovalRecord {
    pub run_id: String,
    pub status: String,
    pub human: String,
    pub approved_at_utc: String,
    pub packet_sha256: String,
    #[serde(default)]
    pub target_packet_sha256: Option<String>,
    #[serde(default)]
    pub approver: Option<String>,
    #[serde(default)]
    pub expires_at_epoch_s: Option<u64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ApprovalBundle {
    pub records: Vec<ApprovalRecord>,
}

fn approval_file_path(host_root: &Path, run_id: &str) -> std::path::PathBuf {
    let safe_id: String = run_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    host_root
        .join(".pidgin")
        .join("approvals")
        .join(format!("{}.yaml", safe_id))
}

fn load_approval_records(host_root: &Path, run_id: &str) -> Vec<ApprovalRecord> {
    let path = approval_file_path(host_root, run_id);
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    if let Ok(bundle) = serde_yaml::from_str::<ApprovalBundle>(&content) {
        return bundle.records;
    }
    if let Ok(single) = serde_yaml::from_str::<ApprovalRecord>(&content) {
        return vec![single];
    }
    Vec::new()
}

/// Persist an `@approval` record (supporting multi-party approvals) so SG-9 can verify critical-risk packets.
pub fn record_approval(host_root: &Path, record: &ApprovalRecord) -> std::io::Result<()> {
    let path = approval_file_path(host_root, &record.run_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut records = load_approval_records(host_root, &record.run_id);
    if let Some(ref approver) = record.approver {
        records.retain(|r| r.approver.as_deref() != Some(approver.as_str()));
    }
    records.push(record.clone());
    let bundle = ApprovalBundle { records };
    let yaml = serde_yaml::to_string(&bundle).map_err(std::io::Error::other)?;
    std::fs::write(&path, yaml)?;
    Ok(())
}

/// Check whether valid, unexpired `@approval` records exist for `run_id`,
/// optionally bound to `target_packet_sha256` and requiring `min_approvals` distinct approvers.
pub fn has_valid_approval_for_packet(
    host_root: &Path,
    run_id: &str,
    packet_sha256: &str,
    min_approvals: usize,
) -> bool {
    let now = crate::state::now_epoch_secs();
    let records = load_approval_records(host_root, run_id);
    let mut approvers = std::collections::HashSet::new();
    let mut valid_count = 0usize;

    for r in records {
        if r.run_id != run_id || r.status != "ok" || r.human != "yes" {
            continue;
        }
        if let Some(exp) = r.expires_at_epoch_s
            && now > exp
        {
            continue;
        }
        if let Some(ref target_hash) = r.target_packet_sha256
            && target_hash != packet_sha256
        {
            continue;
        }
        if let Some(approver) = r.approver {
            if approvers.insert(approver) {
                valid_count += 1;
            }
        } else {
            valid_count += 1;
        }
    }

    valid_count >= min_approvals.max(1)
}

/// Backward-compatible single-approval check.
pub fn has_valid_approval(host_root: &Path, run_id: &str) -> bool {
    has_valid_approval_for_packet(host_root, run_id, "", 1)
}
