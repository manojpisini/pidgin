use std::path::PathBuf;

use pidgin_protocol::logging::iso8601_utc_now;
use pidgin_protocol::router::{ExecutorOutcome, record_outcome};

use super::canonicalize_host;

pub fn run(
    run_id: String,
    workflow: String,
    executor: String,
    success: bool,
    latency_ms: u64,
    cost_tokens: u64,
    host: PathBuf,
) {
    let host_root = canonicalize_host(&host);
    let outcome = ExecutorOutcome {
        ts_utc: iso8601_utc_now(),
        run_id: run_id.clone(),
        workflow,
        executor: executor.clone(),
        success,
        latency_ms,
        cost_tokens,
    };
    if let Err(e) = record_outcome(&host_root, &outcome) {
        eprintln!("Failed to record outcome: {}", e);
        std::process::exit(5);
    }
    println!(
        "Recorded outcome: run_id={}, executor={}, success={}",
        run_id, executor, success
    );
}
