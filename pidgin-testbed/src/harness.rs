//! Black-box target harness for invoking `pgn` CLI.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Outcome {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
    pub expanded_yaml: Option<serde_yaml::Value>,
    pub audit_lines: Vec<String>,
    pub elapsed: Duration,
}

pub trait Target {
    fn invoke(&self, host_root: &Path, subcommand: &str, packet_path: &Path) -> Outcome;
}

pub struct CliTarget {
    pub binary: PathBuf,
}

impl Target for CliTarget {
    fn invoke(&self, host_root: &Path, subcommand: &str, packet_path: &Path) -> Outcome {
        let start = Instant::now();
        let out = Command::new(&self.binary)
            .arg(subcommand)
            .arg(packet_path)
            .arg("--host")
            .arg(host_root)
            .output()
            .expect("failed to execute pgn binary");
        let elapsed = start.elapsed();

        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let exit = out.status.code().unwrap_or(-1);

        // Extract YAML block between `---` markers if `run` succeeded
        let expanded_yaml = if exit == 0 && stdout.contains("---") {
            let parts: Vec<&str> = stdout.split("---").collect();
            if parts.len() >= 2 {
                serde_yaml::from_str::<serde_yaml::Value>(parts[1]).ok()
            } else {
                None
            }
        } else {
            None
        };

        let ledger_path = host_root.join(".pidgin").join("logs").join("ledger.jsonl");
        let audit_lines = std::fs::read_to_string(ledger_path)
            .map(|s| s.lines().map(|l| l.to_string()).collect())
            .unwrap_or_default();

        Outcome {
            exit,
            stdout,
            stderr,
            expanded_yaml,
            audit_lines,
            elapsed,
        }
    }
}
