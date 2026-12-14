use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::Serialize;

use crate::ast::{FieldValue, PgnPacket};
use crate::resolver::{ResolutionStatus, ResolvedRef, parse_ref_qualifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DisclosureTier {
    /// Packet metadata only.
    L0,
    /// Per-ref digest (size, first lines preview, range metadata).
    L1,
    /// Full or ranged content.
    L2,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PacketBudget {
    pub max_tokens: Option<usize>,
    pub max_files: Option<usize>,
    pub max_bytes: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct ContextPlan {
    pub run_id: String,
    pub primary_refs: Vec<ContextRef>,
    pub retrieval_methods: Vec<String>,
    pub token_budget: usize,
    pub compression_allowed: bool,
    pub total_bytes: usize,
    pub estimated_tokens: usize,
    pub budget: PacketBudget,
    pub budget_exceeded: bool,
    pub budget_errors: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ContextRef {
    pub reference: String,
    pub resolved: bool,
    pub required: bool,
    pub path: Option<String>,
    pub bytes: Option<usize>,
    pub retrieval_method: String,
    pub disclosure_tier: DisclosureTier,
    pub l1_preview: Option<String>,
}

fn parse_byte_size(raw: &str) -> Option<usize> {
    let s = raw.trim().to_ascii_uppercase();
    if let Some(n) = s.strip_suffix("GB") {
        n.trim().parse::<usize>().ok().map(|v| v * 1024 * 1024 * 1024)
    } else if let Some(n) = s.strip_suffix("MB") {
        n.trim().parse::<usize>().ok().map(|v| v * 1024 * 1024)
    } else if let Some(n) = s.strip_suffix("KB") {
        n.trim().parse::<usize>().ok().map(|v| v * 1024)
    } else if let Some(n) = s.strip_suffix('B') {
        n.trim().parse::<usize>().ok()
    } else {
        s.parse::<usize>().ok()
    }
}

pub fn parse_budget(packet: &PgnPacket) -> PacketBudget {
    let mut budget = PacketBudget::default();
    if let Some(FieldValue::List(items)) = packet.fields.get("budget") {
        for item in items {
            if let Some((k, v)) = item.split_once(':') {
                match k.trim() {
                    "tokens" => budget.max_tokens = v.trim().parse::<usize>().ok(),
                    "files" => budget.max_files = v.trim().parse::<usize>().ok(),
                    "bytes" => budget.max_bytes = parse_byte_size(v),
                    _ => {}
                }
            }
        }
    }
    budget
}

fn pick_retrieval_method(path: &Path) -> String {
    match path.extension().and_then(|e| e.to_str()) {
        Some("rs" | "py" | "js" | "ts" | "go" | "java" | "c" | "cpp" | "h") => {
            "full_text".to_string()
        }
        Some("yaml" | "yml" | "json" | "toml") => "full_text".to_string(),
        Some("md" | "txt" | "rst") => "full_text".to_string(),
        Some("png" | "jpg" | "jpeg" | "gif" | "svg") => "metadata_only".to_string(),
        Some("pdf") => "metadata_only".to_string(),
        _ => "full_text".to_string(),
    }
}

fn measure_selected_bytes(path: &Path, reference: &str) -> usize {
    let (_, q) = parse_ref_qualifiers(reference);
    let file_len = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);

    if let Some((start, end)) = q.bytes {
        let end_clamped = (end as usize).min(file_len);
        return end_clamped.saturating_sub(start as usize);
    }

    if let Some((start_line, end_line)) = q.lines
        && let Ok(file) = File::open(path)
    {
        let reader = BufReader::new(file);
        let mut total = 0usize;
        for (idx, line) in reader.lines().enumerate() {
            let line_no = idx + 1;
            if line_no > end_line {
                break;
            }
            if line_no >= start_line
                && let Ok(l) = line
            {
                total += l.len() + 1;
            }
        }
        return total;
    }

    file_len
}

fn read_l1_preview(path: &Path, reference: &str) -> Option<String> {
    let (_, q) = parse_ref_qualifiers(reference);
    if let Some((start, end)) = q.bytes {
        let mut file = File::open(path).ok()?;
        file.seek(SeekFrom::Start(start)).ok()?;
        let take = ((end - start) as usize).min(256);
        let mut buf = vec![0u8; take];
        let n = file.read(&mut buf).ok()?;
        return Some(String::from_utf8_lossy(&buf[..n]).into_owned());
    }
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut lines = Vec::new();
    let start_line = q.lines.map(|(s, _)| s).unwrap_or(1);
    let end_line = q.lines.map(|(_, e)| e.min(start_line + 2)).unwrap_or(3);
    for (idx, line) in reader.lines().enumerate() {
        let line_no = idx + 1;
        if line_no > end_line {
            break;
        }
        if line_no >= start_line
            && let Ok(l) = line
        {
            lines.push(l);
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

pub fn build_context_plan(packet: &PgnPacket, resolved: &[ResolvedRef]) -> ContextPlan {
    let budget = parse_budget(packet);
    let mut total_bytes = 0usize;
    let mut resolved_file_count = 0usize;

    let mut primary_refs: Vec<ContextRef> = resolved
        .iter()
        .map(|r| {
            let (bytes, method, tier, preview) = match (&r.resolved_path, r.status) {
                (Some(path), ResolutionStatus::Resolved) => {
                    let size = measure_selected_bytes(path, &r.original);
                    let method = pick_retrieval_method(path);
                    let preview = read_l1_preview(path, &r.original);
                    let tier = if method == "metadata_only" {
                        DisclosureTier::L1
                    } else {
                        DisclosureTier::L2
                    };
                    resolved_file_count += 1;
                    (Some(size), method, tier, preview)
                }
                _ => (None, "full_text".to_string(), DisclosureTier::L0, None),
            };
            if let Some(b) = bytes {
                total_bytes += b;
            }
            ContextRef {
                reference: r.original.clone(),
                resolved: matches!(r.status, ResolutionStatus::Resolved),
                required: r.required,
                path: r.resolved_path.as_ref().map(|p| p.display().to_string()),
                bytes,
                retrieval_method: method,
                disclosure_tier: tier,
                l1_preview: preview,
            }
        })
        .collect();

    // Downgrade optional L2 refs to L1 if we exceed byte/token budget
    if let Some(max_bytes) = budget.max_bytes
        && total_bytes > max_bytes
    {
        for r in &mut primary_refs {
            if total_bytes <= max_bytes {
                break;
            }
            if !r.required && r.disclosure_tier == DisclosureTier::L2 {
                if let Some(b) = r.bytes {
                    total_bytes = total_bytes.saturating_sub(b);
                }
                r.disclosure_tier = DisclosureTier::L1;
            }
        }
    }

    let estimated_tokens = total_bytes.div_ceil(4);
    let token_budget = budget.max_tokens.unwrap_or_else(|| estimated_tokens.max(1000));

    let mut budget_errors = Vec::new();
    if let Some(max_files) = budget.max_files
        && resolved_file_count > max_files
    {
        budget_errors.push(format!(
            "file count {} exceeds budget files:{}",
            resolved_file_count, max_files
        ));
    }
    if let Some(max_bytes) = budget.max_bytes
        && total_bytes > max_bytes
    {
        budget_errors.push(format!(
            "required bytes {} exceeds budget bytes:{}",
            total_bytes, max_bytes
        ));
    }
    if let Some(max_tokens) = budget.max_tokens
        && estimated_tokens > max_tokens
    {
        budget_errors.push(format!(
            "estimated tokens {} exceeds budget tokens:{}",
            estimated_tokens, max_tokens
        ));
    }
    let budget_exceeded = !budget_errors.is_empty();

    let mut methods: Vec<String> = primary_refs
        .iter()
        .map(|r| r.retrieval_method.clone())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    methods.sort();

    ContextPlan {
        run_id: packet.run_id.clone(),
        primary_refs,
        retrieval_methods: methods,
        token_budget,
        compression_allowed: total_bytes > 50_000,
        total_bytes,
        estimated_tokens,
        budget,
        budget_exceeded,
        budget_errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_packet;

    #[test]
    fn budget_and_line_range_work() {
        let dir = std::env::temp_dir().join(format!("pidgin_ctx_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("log.txt");
        std::fs::write(&file, "line1\nline2\nline3\nline4\n").unwrap();

        let pgn = "@run test.ctx\nwf=generic_review\nmode=draft\nin=[file:log.txt#L2-3]\nout=[notes]\nbudget=[tokens:50,files:5,bytes:1KB]";
        let packet = parse_packet(pgn).unwrap();
        let resolved = vec![ResolvedRef {
            original: "file:log.txt#L2-3".into(),
            namespace: "file".into(),
            ref_id: "log.txt".into(),
            resolved_path: Some(file),
            confidence: 1.0,
            required: true,
            status: ResolutionStatus::Resolved,
        }];

        let plan = build_context_plan(&packet, &resolved);
        assert!(!plan.budget_exceeded);
        assert_eq!(plan.total_bytes, 12); // "line2\nline3\n"
        assert_eq!(plan.primary_refs[0].disclosure_tier, DisclosureTier::L2);
        assert_eq!(plan.primary_refs[0].l1_preview.as_deref(), Some("line2\nline3"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
