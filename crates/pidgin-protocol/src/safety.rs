use crate::ast::{FieldValue, PgnPacket};
use crate::registry::{ActionRegistry, SafetyRules, WorkflowRegistry};
use crate::resolver::ResolvedRef;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum SafetyRuleId {
    Sg1,
    Sg2,
    Sg3,
    Sg4,
    Sg5,
    Sg6,
    Sg7,
    Sg8,
    Sg9,
}

impl std::fmt::Display for SafetyRuleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SafetyRuleId::Sg1 => write!(f, "SG-1"),
            SafetyRuleId::Sg2 => write!(f, "SG-2"),
            SafetyRuleId::Sg3 => write!(f, "SG-3"),
            SafetyRuleId::Sg4 => write!(f, "SG-4"),
            SafetyRuleId::Sg5 => write!(f, "SG-5"),
            SafetyRuleId::Sg6 => write!(f, "SG-6"),
            SafetyRuleId::Sg7 => write!(f, "SG-7"),
            SafetyRuleId::Sg8 => write!(f, "SG-8"),
            SafetyRuleId::Sg9 => write!(f, "SG-9"),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SafetyResult {
    pub allowed: bool,
    pub blocked: bool,
    pub fired_rules: Vec<SafetyRuleId>,
    pub human_required: bool,
    pub effective_risk: String,
}

pub fn check_safety(
    packet: &PgnPacket,
    action_registry: &ActionRegistry,
    safety_rules: &SafetyRules,
    workflows: &WorkflowRegistry,
) -> SafetyResult {
    let mut fired_rules = Vec::new();
    let mut human_required = false;

    // Compute effective risk
    let effective_risk = compute_effective_risk(packet, workflows);

    // SG-1: do and deny conflict
    if let (Some(FieldValue::List(do_list)), Some(FieldValue::List(denied_list))) =
        (packet.fields.get("do"), packet.fields.get("deny"))
    {
        for action in do_list {
            if denied_list.contains(action) {
                fired_rules.push(SafetyRuleId::Sg1);
                break;
            }
        }
    }

    // SG-2: human_gated action without human=yes
    if let Some(FieldValue::List(do_list)) = packet.fields.get("do") {
        let human_field = packet.fields.get("human");
        let has_human_yes = matches!(human_field, Some(FieldValue::Scalar(s)) if s == "yes");

        for action in do_list {
            if action_registry.human_gated.contains(action) && !has_human_yes {
                fired_rules.push(SafetyRuleId::Sg2);
                break;
            }
        }
    }

    // SG-3: high/crit risk defaults to human=yes, explicit human=no on high/crit blocks
    if effective_risk == "high" || effective_risk == "crit" {
        human_required = true;
        if let Some(FieldValue::Scalar(human)) = packet.fields.get("human")
            && human == "no"
        {
            fired_rules.push(SafetyRuleId::Sg3);
        }
    }

    // SG-4: private path referenced in `in` or `out`
    for field_name in ["in", "out"] {
        if let Some(FieldValue::List(references)) = packet.fields.get(field_name) {
            let mut hit = false;
            for reference in references {
                // Strip namespace prefix: "file:.env" -> ".env"
                let bare = reference.splitn(2, ':').last().unwrap_or(reference);
                if matches_private_pattern(bare, &safety_rules.private_paths) {
                    fired_rules.push(SafetyRuleId::Sg4);
                    hit = true;
                    break;
                }
            }
            if hit {
                break;
            }
        }
    }

    // SG-5: unknown workflow
    if let Some(FieldValue::Scalar(wf_name)) = packet.fields.get("wf")
        && !workflows.workflows.contains_key(wf_name)
    {
        fired_rules.push(SafetyRuleId::Sg5);
    }

    // SG-6: invalid mode
    if let (Some(FieldValue::Scalar(wf_name)), Some(FieldValue::Scalar(mode))) =
        (packet.fields.get("wf"), packet.fields.get("mode"))
        && let Some(workflow) = workflows.workflows.get(wf_name)
        && !workflow.allowed_modes.contains(mode)
    {
        fired_rules.push(SafetyRuleId::Sg6);
    }

    // Taint tracking: tainted inputs require human=yes for controlled/high/crit actions
    let has_taint = match packet.fields.get("taint") {
        Some(FieldValue::Scalar(s)) => !s.trim().is_empty(),
        Some(FieldValue::List(items)) => !items.is_empty(),
        None => false,
    };
    if has_taint {
        human_required = true;
        let has_human_yes = matches!(
            packet.fields.get("human"),
            Some(FieldValue::Scalar(s)) if s == "yes"
        );
        if (effective_risk == "high" || effective_risk == "crit") && !has_human_yes {
            fired_rules.push(SafetyRuleId::Sg3);
        }
    }

    // SG-7: note field is never parsed for instructions (tested implicitly - no action taken)

    // SG-8: missing required inputs (checked at expansion time, not here)

    // SG-9: critical risk requires approval packet (checked at expansion time)

    let blocked = !fired_rules.is_empty();
    let allowed = !blocked;

    SafetyResult {
        allowed,
        blocked,
        fired_rules,
        human_required,
        effective_risk,
    }
}

fn compute_effective_risk(packet: &PgnPacket, workflows: &WorkflowRegistry) -> String {
    let declared_risk = packet
        .fields
        .get("risk")
        .and_then(|v| match v {
            FieldValue::Scalar(s) => Some(s.as_str()),
            _ => None,
        })
        .unwrap_or("med");

    let workflow_default = packet
        .fields
        .get("wf")
        .and_then(|v| match v {
            FieldValue::Scalar(s) => workflows.workflows.get(s),
            _ => None,
        })
        .map(|w| w.risk_default.as_str())
        .unwrap_or("med");

    // If the packet declares a risk, use it; otherwise use workflow default
    if packet.fields.contains_key("risk") {
        declared_risk.to_string()
    } else {
        workflow_default.to_string()
    }
}

fn normalize_path_for_match(s: &str) -> String {
    let norm = s.replace('\\', "/").to_ascii_lowercase();
    // Strip Windows Alternate Data Stream suffix (e.g. `.env::$data` -> `.env`)
    if let Some(last_slash) = norm.rfind('/') {
        let dir = &norm[..=last_slash];
        let base = &norm[last_slash + 1..];
        let clean_base = base.split(':').next().unwrap_or(base);
        format!("{}{}", dir, clean_base)
    } else if norm.len() >= 2 && norm.as_bytes()[1] == b':' && norm.as_bytes()[0].is_ascii_alphabetic() {
        let drive = &norm[..2];
        let rest = norm[2..].split(':').next().unwrap_or(&norm[2..]);
        format!("{}{}", drive, rest)
    } else {
        norm.split(':').next().unwrap_or(&norm).to_string()
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Check if a path/reference matches any private path pattern.
/// Normalizes separators (`\` -> `/`) and case, and supports `**/`, `*.ext`,
/// dotfile prefixes (`.env` -> `.env.*`), and `*`/`?` wildcards.
fn matches_private_pattern(value: &str, patterns: &[String]) -> bool {
    let norm_val = normalize_path_for_match(value);
    let trimmed_val = norm_val.trim_start_matches("./");
    let segments: Vec<&str> = trimmed_val.split('/').filter(|s| !s.is_empty()).collect();

    for raw_pattern in patterns {
        let pat = normalize_path_for_match(raw_pattern);
        if pat.is_empty() {
            continue;
        }

        if trimmed_val == pat || wildcard_match(&pat, trimmed_val) {
            return true;
        }

        // Pattern with `**/` prefix or `/**` suffix (e.g. `**/secrets/**`, `**/.ssh/**`)
        if pat.contains("**") {
            let core = pat.trim_matches('*').trim_matches('/');
            if !core.is_empty()
                && (segments.contains(&core) || trimmed_val.contains(&format!("/{}/", core)) || trimmed_val.starts_with(&format!("{}/", core)))
            {
                return true;
            }
            let star_pat = pat.replace("**/", "*").replace("/**", "*");
            if wildcard_match(&star_pat, trimmed_val) {
                return true;
            }
        }

        // Extension match (`*.pem`) or filename match against basename
        if let Some(base) = segments.last() {
            if wildcard_match(&pat, base) {
                return true;
            }
            if pat.starts_with('.') && (*base == pat || base.starts_with(&format!("{}.", pat))) {
                return true;
            }
        }

        // Directory prefix match (`.ssh/`, `secrets/`)
        if pat.ends_with('/') {
            let dir_name = pat.trim_end_matches('/');
            if segments.contains(&dir_name) {
                return true;
            }
        }
    }
    false
}

/// Post-resolution safety check: compares canonical resolved paths against
/// private path patterns. Catches aliases or traversal that disguise a private ref.
pub fn check_resolved_refs_safety(
    resolved: &[ResolvedRef],
    private_paths: &[String],
) -> Vec<SafetyRuleId> {
    let mut fired = Vec::new();
    for r in resolved {
        if r.status == crate::resolver::ResolutionStatus::Forbidden {
            fired.push(SafetyRuleId::Sg4);
            continue;
        }
        let check_str = r
            .resolved_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| r.ref_id.clone());
        if matches_private_pattern(&check_str, private_paths) {
            fired.push(SafetyRuleId::Sg4);
        }
    }
    fired
}
