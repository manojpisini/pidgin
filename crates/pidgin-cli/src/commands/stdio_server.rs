use std::ffi::{CStr, CString};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use pidgin_protocol::ffi::{
    pidgin_canonical_pgn, pidgin_check_json, pidgin_expand_json, pidgin_free_string,
    pidgin_parse_json,
};
use serde_json::Value;

struct StdioRequest {
    op: String,
    packet: String,
    host: Option<String>,
}

fn take_c_str(ptr: *mut std::os::raw::c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let out = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
    unsafe { pidgin_free_string(ptr) };
    out
}

pub fn run(host: PathBuf) {
    let default_host = host.display().to_string();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let Ok(raw_line) = line else {
            break;
        };
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: StdioRequest = match serde_json::from_str::<Value>(trimmed) {
            Ok(v) => {
                let op = v.get("op").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let packet = v.get("packet").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let host = v.get("host").and_then(|x| x.as_str()).map(|s| s.to_string());
                if op.is_empty() || packet.is_empty() {
                    let _ = writeln!(
                        out,
                        "{}",
                        serde_json::json!({"schema": 1, "ok": false, "exit": 1, "error": "request requires non-empty 'op' and 'packet'"})
                    );
                    let _ = out.flush();
                    continue;
                }
                StdioRequest { op, packet, host }
            }
            Err(e) => {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({"schema": 1, "ok": false, "exit": 1, "error": format!("invalid request JSON: {e}")})
                );
                let _ = out.flush();
                continue;
            }
        };
        let Ok(c_pkt) = CString::new(req.packet) else {
            let _ = writeln!(
                out,
                "{}",
                serde_json::json!({"schema": 1, "ok": false, "exit": 1, "error": "packet contains NUL byte"})
            );
            let _ = out.flush();
            continue;
        };
        let host_str = req.host.unwrap_or_else(|| default_host.clone());
        let Ok(c_host) = CString::new(host_str) else {
            let _ = writeln!(
                out,
                "{}",
                serde_json::json!({"schema": 1, "ok": false, "exit": 4, "error": "host contains NUL byte"})
            );
            let _ = out.flush();
            continue;
        };

        let mut ptr: *mut std::os::raw::c_char = std::ptr::null_mut();
        match req.op.as_str() {
            "check" => {
                unsafe { pidgin_check_json(c_pkt.as_ptr(), c_host.as_ptr(), &mut ptr) };
                let _ = writeln!(out, "{}", take_c_str(ptr));
            }
            "expand" => {
                unsafe { pidgin_expand_json(c_pkt.as_ptr(), c_host.as_ptr(), &mut ptr) };
                let _ = writeln!(out, "{}", take_c_str(ptr));
            }
            "parse" => {
                unsafe { pidgin_parse_json(c_pkt.as_ptr(), &mut ptr) };
                let _ = writeln!(out, "{}", take_c_str(ptr));
            }
            "canonical" => {
                let rc = unsafe { pidgin_canonical_pgn(c_pkt.as_ptr(), &mut ptr) };
                let canonical = take_c_str(ptr);
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({"schema": 1, "ok": rc == 0, "exit": rc, "canonical": canonical})
                );
            }
            other => {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({"schema": 1, "ok": false, "exit": 1, "error": format!("unknown op: {other}")})
                );
            }
        }
        let _ = out.flush();
    }
}
