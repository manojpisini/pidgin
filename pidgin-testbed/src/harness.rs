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

pub struct PySdkTarget {
    pub pgn_binary: PathBuf,
    pub python_src: PathBuf,
}

impl Target for PySdkTarget {
    fn invoke(&self, host_root: &Path, subcommand: &str, packet_path: &Path) -> Outcome {
        let start = Instant::now();
        let raw = std::fs::read(packet_path).unwrap_or_default();
        let script = if subcommand == "run" {
            "import dataclasses, json, sys; from pidgin_runtime import Pidgin; p = Pidgin(host=sys.argv[1]); raw = sys.stdin.buffer.read().decode('utf-8', 'replace'); v = p.check_result(raw); out = {'ok': v.ok, 'exit': v.exit_code, 'errors': v.errors, 'rules': v.safety.fired_rules if v.safety else []}; (out.update({'expanded': dataclasses.asdict(p.expand(raw))}) if v.ok else None); print(json.dumps(out)); sys.exit(v.exit_code)"
        } else if subcommand == "check" {
            "import json, sys; from pidgin_runtime import Pidgin; v = Pidgin(host=sys.argv[1]).check_result(sys.stdin.buffer.read().decode('utf-8', 'replace')); print(json.dumps({'ok': v.ok, 'exit': v.exit_code, 'errors': v.errors, 'rules': v.safety.fired_rules if v.safety else []})); sys.exit(v.exit_code)"
        } else {
            "import sys; sys.exit(0)"
        };
        let python_exe = if Path::new("../python/pidgin-python/.venv/Scripts/python.exe").exists() {
            "../python/pidgin-python/.venv/Scripts/python.exe"
        } else {
            "python"
        };
        let mut child = Command::new(python_exe)
            .arg("-c")
            .arg(script)
            .arg(host_root)
            .env("PYTHONPATH", &self.python_src)
            .env("PGN_BIN", &self.pgn_binary)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("failed to spawn python for PySdkTarget");
        if let Some(mut sin) = child.stdin.take() {
            use std::io::Write;
            let _ = sin.write_all(&raw);
        }
        let out = child.wait_with_output().expect("failed waiting for python");
        Outcome {
            exit: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            expanded_yaml: None,
            audit_lines: vec![],
            elapsed: start.elapsed(),
        }
    }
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
