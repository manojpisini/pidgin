use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::safety::check_safety;
use pidgin_protocol::validator::schema::validate_schema;
use pidgin_protocol::validator::syntax::validate_syntax;

use super::load_pipeline_configs;

fn read_lsp_message<R: BufRead>(reader: &mut R) -> Option<serde_json::Value> {
    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(v) = trimmed.strip_prefix("Content-Length:") {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }
    if content_length == 0 {
        return None;
    }
    let mut buf = vec![0u8; content_length];
    reader.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn write_lsp_message<W: Write>(writer: &mut W, msg: &serde_json::Value) {
    let body = serde_json::to_string(msg).unwrap();
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let _ = writer.write_all(header.as_bytes());
    let _ = writer.write_all(body.as_bytes());
    let _ = writer.flush();
}

pub fn run(host: PathBuf) {
    let cfg = load_pipeline_configs(&host);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();

    while let Some(msg) = read_lsp_message(&mut reader) {
        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let id = msg.get("id").cloned();

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    write_lsp_message(
                        &mut writer,
                        &serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "capabilities": {
                                    "textDocumentSync": 1
                                },
                                "serverInfo": { "name": "pidgin-lsp", "version": "0.1.0" }
                            }
                        }),
                    );
                }
            }
            "textDocument/didOpen" | "textDocument/didChange" => {
                let params = msg.get("params");
                let uri = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|t| t.get("uri"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("");
                let text = params
                    .and_then(|p| {
                        p.get("textDocument")
                            .and_then(|t| t.get("text"))
                            .or_else(|| {
                                p.get("contentChanges")
                                    .and_then(|c| c.get(0))
                                    .and_then(|c0| c0.get("text"))
                            })
                    })
                    .and_then(|t| t.as_str())
                    .unwrap_or("");

                let mut diags = Vec::new();
                match parse_packet(text) {
                    Err(e) => diags.push(serde_json::json!({
                        "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } },
                        "severity": 1,
                        "source": "pidgin",
                        "message": e.to_string(),
                    })),
                    Ok(pkt) => {
                        for err in validate_syntax(&pkt) {
                            diags.push(serde_json::json!({
                                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } },
                                "severity": 1,
                                "source": "pidgin",
                                "message": format!("[{}] {}", err.code, err.message),
                            }));
                        }
                        for err in validate_schema(&pkt, &cfg.workflows) {
                            diags.push(serde_json::json!({
                                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } },
                                "severity": 1,
                                "source": "pidgin",
                                "message": format!("[{}] {}", err.code, err.message),
                            }));
                        }
                        let saf = check_safety(&pkt, &cfg.actions, &cfg.safety_rules, &cfg.workflows);
                        for rule in saf.fired_rules {
                            diags.push(serde_json::json!({
                                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } },
                                "severity": 1,
                                "source": "pidgin",
                                "message": format!("[{}] Safety rule blocked", rule),
                            }));
                        }
                    }
                }

                write_lsp_message(
                    &mut writer,
                    &serde_json::json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": { "uri": uri, "diagnostics": diags }
                    }),
                );
            }
            "shutdown" => {
                if let Some(req_id) = id {
                    write_lsp_message(
                        &mut writer,
                        &serde_json::json!({ "jsonrpc": "2.0", "id": req_id, "result": null }),
                    );
                }
            }
            "exit" => break,
            _ => {}
        }
    }
}
