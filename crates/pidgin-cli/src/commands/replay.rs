use std::path::PathBuf;

use pidgin_protocol::cas::sha256_hex;
use pidgin_protocol::logging::{ChainedLedgerEntry, read_ledger_for_run};

use super::canonicalize_host;

pub fn run(run_id: String, host: PathBuf, otel: bool) {
    let host_root = canonicalize_host(&host);
    match read_ledger_for_run(&host_root, &run_id) {
        Ok(lines) if lines.is_empty() => {
            eprintln!("No ledger entries found for run_id={}", run_id);
            std::process::exit(3);
        }
        Ok(lines) => {
            if otel {
                let trace_id = sha256_hex(run_id.as_bytes())[..32].to_string();
                let mut spans = Vec::new();
                for line in &lines {
                    if let Ok(entry) = serde_json::from_str::<ChainedLedgerEntry>(line) {
                        let span_seed = format!("{}:{}", entry.run_id, entry.seq);
                        let span_id = sha256_hex(span_seed.as_bytes())[..16].to_string();
                        spans.push(serde_json::json!({
                            "traceId": trace_id,
                            "spanId": span_id,
                            "name": format!("pidgin.{}", entry.stage.to_ascii_lowercase()),
                            "timestampUtc": entry.ts_utc,
                            "status": { "code": if entry.ok { "STATUS_CODE_OK" } else { "STATUS_CODE_ERROR" } },
                            "attributes": {
                                "pidgin.run_id": entry.run_id,
                                "pidgin.seq": entry.seq,
                                "pidgin.packet_sha256": entry.packet_sha256,
                                "pidgin.entry_hash": entry.entry_hash,
                                "pidgin.details": entry.details,
                            }
                        }));
                    }
                }
                let out = serde_json::json!({ "resourceSpans": [{ "spans": spans }] });
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                for line in lines {
                    println!("{}", line);
                }
            }
        }
        Err(e) => {
            eprintln!("Error reading ledger: {}", e);
            std::process::exit(5);
        }
    }
}
