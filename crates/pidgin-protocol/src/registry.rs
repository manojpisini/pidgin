use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use serde::Deserialize;

const MAX_CONFIG_SIZE: u64 = 10_485_760; // 10 MiB

#[derive(Debug, Clone, Deserialize)]
pub struct ActionRegistry {
    pub safe: Vec<String>,
    pub controlled: Vec<String>,
    pub human_gated: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkflowEntry {
    pub description: String,
    pub risk_default: String,
    pub allowed_modes: Vec<String>,
    pub required_inputs: Vec<String>,
    pub expected_outputs: Vec<String>,
    pub recommended_executor: String,
    pub fallback_executor: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkflowRegistry {
    pub workflows: BTreeMap<String, WorkflowEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HumanRequired {
    pub actions: Vec<String>,
    pub risk_levels: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SafetyRules {
    pub private_paths: Vec<String>,
    pub human_required: HumanRequired,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read config file: {0}")]
    Io(#[from] std::io::Error),

    #[error("failed to parse YAML: {0}")]
    Yaml(#[from] serde_yaml::Error),
}

fn read_yaml_to_string(path: &Path) -> Result<String, ConfigError> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() > MAX_CONFIG_SIZE {
        return Err(ConfigError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "config file {} exceeds maximum size ({} > {})",
                path.display(),
                metadata.len(),
                MAX_CONFIG_SIZE
            ),
        )));
    }
    Ok(std::fs::read_to_string(path)?)
}

pub fn load_action_registry(path: &Path) -> Result<ActionRegistry, ConfigError> {
    let content = read_yaml_to_string(path)?;
    let registry: ActionRegistry = serde_yaml::from_str(&content)?;
    Ok(registry)
}

pub fn load_workflow_registry(path: &Path) -> Result<WorkflowRegistry, ConfigError> {
    let content = read_yaml_to_string(path)?;
    let registry: WorkflowRegistry = serde_yaml::from_str(&content)?;
    Ok(registry)
}

pub fn load_safety_rules(path: &Path) -> Result<SafetyRules, ConfigError> {
    let content = read_yaml_to_string(path)?;
    let rules: SafetyRules = serde_yaml::from_str(&content)?;
    Ok(rules)
}

/// Compute a deterministic SHA-256 digest over `.pidgin/` policy & registry files.
pub fn compute_policy_hash(host_root: &Path) -> String {
    let cfg_dir = host_root.join(".pidgin");
    let mut hasher = crate::cas::Sha256::new();
    for name in [
        "WORKFLOW_REGISTRY.yaml",
        "ACTION_REGISTRY.yaml",
        "SAFETY_RULES.yaml",
        "REFERENCE_ALIASES.yaml",
        "POLICY_RULES.yaml",
    ] {
        hasher.update(name.as_bytes());
        hasher.update(b"\0");
        if let Ok(bytes) = std::fs::read(cfg_dir.join(name)) {
            hasher.update(&bytes);
        }
        hasher.update(b"\0");
    }
    let digest = hasher.finalize();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

#[derive(Debug, Clone)]
pub struct HostConfigs {
    pub actions: ActionRegistry,
    pub workflows: WorkflowRegistry,
    pub safety: SafetyRules,
    pub aliases: crate::resolver::ReferenceAliases,
}

#[derive(Debug, Clone)]
struct CachedHostEntry {
    mtimes: [Option<SystemTime>; 4],
    configs: Arc<HostConfigs>,
}

/// Thread-safe, mtime-invalidated in-memory cache for `.pidgin/` host registries.
#[derive(Debug, Default)]
pub struct RegistryCache {
    entries: RwLock<BTreeMap<PathBuf, CachedHostEntry>>,
}

impl RegistryCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(&self, host_root: &Path) -> Result<Arc<HostConfigs>, ConfigError> {
        let cfg_dir = host_root.join(".pidgin");
        let p_actions = cfg_dir.join("ACTION_REGISTRY.yaml");
        let p_workflows = cfg_dir.join("WORKFLOW_REGISTRY.yaml");
        let p_safety = cfg_dir.join("SAFETY_RULES.yaml");
        let p_aliases = cfg_dir.join("REFERENCE_ALIASES.yaml");

        let mtimes = [
            std::fs::metadata(&p_actions).and_then(|m| m.modified()).ok(),
            std::fs::metadata(&p_workflows).and_then(|m| m.modified()).ok(),
            std::fs::metadata(&p_safety).and_then(|m| m.modified()).ok(),
            std::fs::metadata(&p_aliases).and_then(|m| m.modified()).ok(),
        ];

        let key = host_root.to_path_buf();
        if let Ok(guard) = self.entries.read()
            && let Some(cached) = guard.get(&key)
            && cached.mtimes == mtimes
        {
            return Ok(Arc::clone(&cached.configs));
        }

        let configs = Arc::new(HostConfigs {
            actions: load_action_registry(&p_actions)?,
            workflows: load_workflow_registry(&p_workflows)?,
            safety: load_safety_rules(&p_safety)?,
            aliases: crate::resolver::load_aliases(&p_aliases).unwrap_or(
                crate::resolver::ReferenceAliases {
                    aliases: BTreeMap::new(),
                    common: BTreeMap::new(),
                },
            ),
        });

        if let Ok(mut guard) = self.entries.write() {
            guard.insert(
                key,
                CachedHostEntry {
                    mtimes,
                    configs: Arc::clone(&configs),
                },
            );
        }

        Ok(configs)
    }
}

/// Process-wide mtime-invalidated registry cache for FFI, batch, and server callers.
pub fn global_registry_cache() -> &'static RegistryCache {
    static CACHE: std::sync::OnceLock<RegistryCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(RegistryCache::new)
}

#[derive(Debug, Clone, Deserialize)]
pub struct CustomPolicyRule {
    pub id: String,
    pub description: String,
    pub when_field: Option<String>,
    pub when_equals: Option<String>,
    pub require_field: Option<String>,
    pub require_equals: Option<String>,
    pub forbid_field: Option<String>,
    pub forbid_value: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CustomPolicySet {
    #[serde(default)]
    pub rules: Vec<CustomPolicyRule>,
}

pub fn load_custom_policies(host_root: &Path) -> CustomPolicySet {
    let path = host_root.join(".pidgin").join("POLICY_RULES.yaml");
    let Ok(content) = read_yaml_to_string(&path) else {
        return CustomPolicySet::default();
    };
    serde_yaml::from_str(&content).unwrap_or_default()
}

fn field_contains(packet: &crate::ast::PgnPacket, field: &str, expected: &str) -> bool {
    match packet.fields.get(field) {
        Some(crate::ast::FieldValue::Scalar(s)) => s == expected,
        Some(crate::ast::FieldValue::List(items)) => items.iter().any(|i| i == expected),
        None => false,
    }
}

/// Evaluate declarative custom rules from `.pidgin/POLICY_RULES.yaml`.
pub fn evaluate_custom_policies(
    packet: &crate::ast::PgnPacket,
    policy_set: &CustomPolicySet,
) -> Vec<(String, String)> {
    let mut violations = Vec::new();
    for rule in &policy_set.rules {
        if let Some(ref wf) = rule.when_field {
            let cond_met = match &rule.when_equals {
                Some(val) => field_contains(packet, wf, val),
                None => packet.fields.contains_key(wf),
            };
            if !cond_met {
                continue;
            }
        }
        if let Some(ref req_f) = rule.require_field {
            let ok = match &rule.require_equals {
                Some(val) => field_contains(packet, req_f, val),
                None => packet.fields.contains_key(req_f),
            };
            if !ok {
                violations.push((rule.id.clone(), rule.description.clone()));
            }
        }
        if let (Some(fb_f), Some(fb_v)) = (&rule.forbid_field, &rule.forbid_value)
            && field_contains(packet, fb_f, fb_v)
        {
            violations.push((rule.id.clone(), rule.description.clone()));
        }
    }
    violations
}

#[cfg(test)]
mod custom_policy_tests {
    use super::*;
    use crate::parser::parse_packet;

    #[test]
    fn custom_policy_rule_blocks_and_passes() {
        let yaml = r#"
rules:
  - id: POL-1
    description: "deploy mode requires ticket field"
    when_field: mode
    when_equals: deploy
    require_field: ticket
"#;
        let set: CustomPolicySet = serde_yaml::from_str(yaml).unwrap();
        let bad = parse_packet("@run p.1\nwf=generic_review\nmode=deploy\nin=[a]\nout=[b]").unwrap();
        assert_eq!(evaluate_custom_policies(&bad, &set).len(), 1);

        let ok = parse_packet(
            "@run p.2\nwf=generic_review\nmode=deploy\nticket=JIRA-1\nin=[a]\nout=[b]",
        )
        .unwrap();
        assert!(evaluate_custom_policies(&ok, &set).is_empty());
    }
}
