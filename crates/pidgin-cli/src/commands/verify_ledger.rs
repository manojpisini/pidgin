use std::path::PathBuf;

use pidgin_protocol::logging::verify_ledger_chain;

use super::canonicalize_host;

pub fn run(host: PathBuf, json: bool) {
    let host_root = canonicalize_host(&host);
    match verify_ledger_chain(&host_root) {
        Ok(status) => {
            if json {
                println!("{}", serde_json::to_string_pretty(&status).unwrap());
            } else if status.valid {
                println!(
                    "Ledger chain VALID ({} entries, head={})",
                    status.entries, status.head_hash
                );
            } else {
                eprintln!(
                    "Ledger chain BROKEN at seq={} ({} valid entries before break)",
                    status.broken_at_seq.unwrap_or(0),
                    status.entries
                );
            }
            if !status.valid {
                std::process::exit(2);
            }
        }
        Err(e) => {
            eprintln!("Error verifying ledger: {}", e);
            std::process::exit(5);
        }
    }
}
