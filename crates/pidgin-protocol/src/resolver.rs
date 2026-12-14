use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ast::{FieldValue, PgnPacket};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum ResolutionStatus {
    Resolved,
    Missing,
    Unresolved,
    Forbidden,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedRef {
    pub original: String,
    pub namespace: String,
    pub ref_id: String,
    pub resolved_path: Option<std::path::PathBuf>,
    pub confidence: f32,
    pub required: bool,
    pub status: ResolutionStatus,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReferenceAliases {
    pub aliases: BTreeMap<String, String>,
    pub common: BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct ResolverContext {
    pub host_root: PathBuf,
    pub aliases: ReferenceAliases,
    pub required_inputs: Vec<String>,
}

pub fn parse_ref(reference: &str) -> Option<(String, String)> {
    let trimmed = reference.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(idx) = trimmed.find(':') {
        let namespace = trimmed[..idx].trim().to_string();
        let ref_id = trimmed[idx + 1..].trim().to_string();
        if !namespace.is_empty() && !ref_id.is_empty() {
            return Some((namespace, ref_id));
        }
    }
    // Bare alias — use empty namespace to signal alias lookup
    Some((String::new(), trimmed.to_string()))
}

pub fn expand_alias(bare: &str, aliases: &ReferenceAliases) -> Option<String> {
    aliases
        .aliases
        .get(bare)
        .or_else(|| aliases.common.get(bare))
        .cloned()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RefQualifiers {
    pub sha256_pin: Option<String>,
    pub blake3_pin: Option<String>,
    pub lines: Option<(usize, usize)>,
    pub bytes: Option<(u64, u64)>,
}

/// Split optional `#L<start>[-<end>]`, `@bytes=<start>..<end>`, and `@sha256:<hex>`
/// qualifiers from a reference string, returning `(base_ref, qualifiers)`.
pub fn parse_ref_qualifiers(reference: &str) -> (&str, RefQualifiers) {
    let mut base = reference.trim();
    let mut q = RefQualifiers::default();

    // Extract trailing `#L...` if present
    if let Some(hash_idx) = base.rfind('#') {
        let frag = &base[hash_idx + 1..];
        if let Some(rest) = frag.strip_prefix('L') {
            if let Some((a, b)) = rest.split_once('-') {
                if let (Ok(s), Ok(e)) = (a.parse::<usize>(), b.parse::<usize>())
                    && s >= 1
                    && e >= s
                {
                    q.lines = Some((s, e));
                    base = &base[..hash_idx];
                }
            } else if let Ok(line) = rest.parse::<usize>()
                && line >= 1
            {
                q.lines = Some((line, line));
                base = &base[..hash_idx];
            }
        }
    }

    // Extract `@sha256:<hex>` and `@bytes=<start>..<end>` (or `+<len>`)
    while let Some(at_idx) = base.rfind('@') {
        let tag = &base[at_idx + 1..];
        if let Some(hex) = tag.strip_prefix("sha256:") {
            if let Some(norm) = crate::cas::parse_blob_digest(hex) {
                q.sha256_pin = Some(norm);
                base = &base[..at_idx];
                continue;
            }
        } else if let Some(hex) = tag.strip_prefix("blake3:") {
            if let Some(norm) = crate::cas::parse_blob_digest(hex) {
                q.blake3_pin = Some(norm);
                base = &base[..at_idx];
                continue;
            }
        } else if let Some(spec) = tag.strip_prefix("bytes=") {
            if let Some((a, b)) = spec.split_once("..") {
                if let (Ok(s), Ok(e)) = (a.parse::<u64>(), b.parse::<u64>())
                    && e >= s
                {
                    q.bytes = Some((s, e));
                    base = &base[..at_idx];
                    continue;
                }
            } else if let Some((a, len_s)) = spec.split_once('+')
                && let (Ok(s), Ok(len)) = (a.parse::<u64>(), len_s.parse::<u64>())
            {
                q.bytes = Some((s, s.saturating_add(len)));
                base = &base[..at_idx];
                continue;
            }
        }
        break;
    }

    (base, q)
}

pub fn resolve_ref(reference: &str, ctx: &ResolverContext) -> ResolvedRef {
    let original = reference.to_string();
    let required = ctx.required_inputs.contains(&original);
    let (base_ref, qualifiers) = parse_ref_qualifiers(reference);

    let parsed = parse_ref(base_ref);
    let parsed = match parsed {
        Some(p) => p,
        None => {
            return ResolvedRef {
                original,
                namespace: String::new(),
                ref_id: String::new(),
                resolved_path: None,
                confidence: 0.0,
                required,
                status: ResolutionStatus::Unresolved,
            };
        }
    };

    let (namespace, ref_id) = parsed;

    // Bare alias — try to expand
    let (namespace, ref_id) = if namespace.is_empty() {
        match expand_alias(&ref_id, &ctx.aliases) {
            Some(expanded) => match parse_ref(&expanded) {
                Some((ns, id)) => (ns, id),
                None => {
                    return ResolvedRef {
                        original,
                        namespace: String::new(),
                        ref_id: ref_id.clone(),
                        resolved_path: None,
                        confidence: 0.3,
                        required,
                        status: ResolutionStatus::Unresolved,
                    };
                }
            },
            None => {
                return ResolvedRef {
                    original,
                    namespace: String::new(),
                    ref_id: ref_id.clone(),
                    resolved_path: None,
                    confidence: 0.0,
                    required,
                    status: ResolutionStatus::Unresolved,
                };
            }
        }
    } else {
        (namespace, ref_id)
    };

    match namespace.as_str() {
        "file" => {
            let mut resolved =
                resolve_path_ref(&original, &ref_id, &ctx.host_root, required, "file", |p| {
                    p.exists()
                });
            if resolved.status == ResolutionStatus::Resolved
                && let Some(expected_hex) = &qualifiers.sha256_pin
            {
                let verified = resolved
                    .resolved_path
                    .as_deref()
                    .and_then(|p| crate::cas::sha256_file(p).ok())
                    .is_some_and(|actual| &actual == expected_hex);
                if !verified {
                    resolved.status = ResolutionStatus::Forbidden;
                    resolved.confidence = 0.0;
                }
            }
            if resolved.status == ResolutionStatus::Resolved
                && let Some(expected_b3) = &qualifiers.blake3_pin
            {
                let verified = resolved
                    .resolved_path
                    .as_deref()
                    .and_then(|p| crate::cas::blake3_file(p).ok())
                    .is_some_and(|actual| &actual == expected_b3);
                if !verified {
                    resolved.status = ResolutionStatus::Forbidden;
                    resolved.confidence = 0.0;
                }
            }
            resolved
        }
        "folder" => resolve_path_ref(
            &original,
            &ref_id,
            &ctx.host_root,
            required,
            "folder",
            |p| p.is_dir(),
        ),
        "blob" => match crate::cas::verify_blob(&ctx.host_root, &ref_id) {
            Ok(Some(meta)) => ResolvedRef {
                original,
                namespace,
                ref_id,
                resolved_path: Some(meta.path),
                confidence: 1.0,
                required,
                status: ResolutionStatus::Resolved,
            },
            Ok(None) => {
                let resolved_path = crate::cas::blob_path(&ctx.host_root, &ref_id);
                ResolvedRef {
                    original,
                    namespace,
                    ref_id,
                    resolved_path,
                    confidence: 0.0,
                    required,
                    status: ResolutionStatus::Missing,
                }
            }
            Err(_) => ResolvedRef {
                original,
                namespace,
                ref_id,
                resolved_path: None,
                confidence: 0.0,
                required,
                status: ResolutionStatus::Forbidden,
            },
        },
        "mem" => match crate::memory::get_memory(&ctx.host_root, &ref_id) {
            Some(entry) => ResolvedRef {
                original,
                namespace,
                ref_id: ref_id.clone(),
                resolved_path: Some(crate::memory::memory_path(&ctx.host_root, &ref_id)),
                confidence: entry.confidence,
                required,
                status: ResolutionStatus::Resolved,
            },
            None => ResolvedRef {
                original,
                namespace,
                ref_id,
                resolved_path: None,
                confidence: 0.0,
                required,
                status: ResolutionStatus::Missing,
            },
        },
        _ => ResolvedRef {
            original,
            namespace,
            ref_id,
            resolved_path: None,
            confidence: 0.0,
            required,
            status: ResolutionStatus::Unresolved,
        },
    }
}

pub fn resolve_all(packet: &PgnPacket, ctx: &ResolverContext) -> Vec<ResolvedRef> {
    let mut results = Vec::new();

    for field_name in &["in", "out"] {
        if let Some(FieldValue::List(refs)) = packet.fields.get(*field_name) {
            for reference in refs {
                results.push(resolve_ref(reference, ctx));
            }
        }
    }

    results
}

fn resolve_symlink_target(path: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 || !path.is_symlink() {
        return None;
    }
    let target = std::fs::read_link(path).ok()?;
    let absolute = if target.is_absolute() {
        target
    } else if let Some(parent) = path.parent() {
        parent.join(&target)
    } else {
        target
    };
    if absolute.is_symlink() {
        resolve_symlink_target(&absolute, depth - 1)
    } else {
        Some(absolute)
    }
}

fn is_path_within_root(candidate: &Path, root: &Path) -> bool {
    let canonical_root = match root.canonicalize() {
        Ok(r) => r,
        Err(_) => return false,
    };

    // Resolve symlinks explicitly if present
    if let Some(sym_target) = resolve_symlink_target(candidate, 8)
        && !sym_target.starts_with(&canonical_root)
    {
        return false;
    }

    // If the path exists, use canonicalize for proper symlink resolution
    if let Ok(canonical) = candidate.canonicalize() {
        return canonical.starts_with(&canonical_root);
    }

    // For non-existent paths: verify component-by-component that the path
    // doesn't use ParentDir to escape above canonical_root
    let root_comps: Vec<_> = canonical_root.components().collect();
    let candidate_comps: Vec<_> = candidate.components().collect();

    if candidate_comps.len() < root_comps.len() {
        return false;
    }

    // First root_len components must match root exactly
    for (i, rc) in root_comps.iter().enumerate() {
        if candidate_comps.get(i) != Some(rc) {
            return false;
        }
    }

    // Remaining components must not escape above root via ParentDir
    let mut relative_depth: isize = 0;
    for comp in &candidate_comps[root_comps.len()..] {
        match comp {
            std::path::Component::ParentDir => {
                relative_depth -= 1;
                if relative_depth < 0 {
                    return false;
                }
            }
            std::path::Component::Normal(_) | std::path::Component::CurDir => {
                relative_depth += 1;
            }
            _ => return false,
        }
    }

    true
}

fn has_suspicious_windows_path(ref_id: &str) -> bool {
    let trimmed = ref_id.trim();
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return true;
    }
    // Alternate Data Streams (`foo.txt:stream`, `.env::$DATA`) or embedded drive letters
    if trimmed.contains(':') {
        return true;
    }
    // 8.3 short-name aliases (`~1`, `~2`, e.g., `SECRET~1.ENV`)
    for segment in trimmed.split(['/', '\\']) {
        let stem = segment.split('.').next().unwrap_or(segment);
        if let Some(idx) = stem.rfind('~') {
            let digits = &stem[idx + 1..];
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

fn resolve_path_ref(
    original: &str,
    ref_id: &str,
    host_root: &Path,
    required: bool,
    namespace: &str,
    exists_fn: fn(&Path) -> bool,
) -> ResolvedRef {
    if has_suspicious_windows_path(ref_id) {
        return ResolvedRef {
            original: original.to_string(),
            namespace: namespace.to_string(),
            ref_id: ref_id.to_string(),
            resolved_path: None,
            confidence: 0.0,
            required,
            status: ResolutionStatus::Forbidden,
        };
    }
    let canonical_root = match host_root.canonicalize() {
        Ok(r) => r,
        Err(_) => {
            return ResolvedRef {
                original: original.to_string(),
                namespace: namespace.to_string(),
                ref_id: ref_id.to_string(),
                resolved_path: None,
                confidence: 0.0,
                required,
                status: ResolutionStatus::Forbidden,
            };
        }
    };
    let resolved_path = canonical_root.join(ref_id);

    if !is_path_within_root(&resolved_path, &canonical_root) {
        return ResolvedRef {
            original: original.to_string(),
            namespace: namespace.to_string(),
            ref_id: ref_id.to_string(),
            resolved_path: None,
            confidence: 0.0,
            required,
            status: ResolutionStatus::Forbidden,
        };
    }

    let (status, confidence) = if exists_fn(&resolved_path) {
        (ResolutionStatus::Resolved, 1.0)
    } else {
        (ResolutionStatus::Missing, 0.0)
    };

    ResolvedRef {
        original: original.to_string(),
        namespace: namespace.to_string(),
        ref_id: ref_id.to_string(),
        resolved_path: Some(resolved_path),
        confidence,
        required,
        status,
    }
}

pub fn load_aliases(path: &Path) -> Result<ReferenceAliases, crate::registry::ConfigError> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() > 10_485_760 {
        return Err(crate::registry::ConfigError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "config file {} exceeds maximum size ({} > 10 MiB)",
                path.display(),
                metadata.len()
            ),
        )));
    }
    let content = std::fs::read_to_string(path)?;
    let aliases: ReferenceAliases = serde_yaml::from_str(&content)?;
    Ok(aliases)
}
