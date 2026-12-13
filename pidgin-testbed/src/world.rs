//! Virtual world materializer for black-box Pidgin scenarios.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorldSpec {
    #[serde(default)]
    pub workflows: BTreeMap<String, WorkflowSpec>,
    #[serde(default)]
    pub actions: BTreeMap<String, String>,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub private_paths: Vec<String>,
    #[serde(default)]
    pub aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub symlinks: BTreeMap<String, String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Lex,
    Parse,
    Syntax,
    Schema,
    Safety,
    Resolve,
    Expand,
    Context,
    Metrics,
    Router,
    Audit,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Access {
    FsRead { path: PathBuf, stage: Stage },
    FsStat { path: PathBuf, stage: Stage },
    FsWrite { path: PathBuf, stage: Stage },
    Net { addr: String, stage: Stage },
    EnvRead { key: String },
    ClockRead,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkflowSpec {
    #[serde(default = "default_modes")]
    pub modes: Vec<String>,
    #[serde(default = "default_risk")]
    pub risk_default: String,
    #[serde(default)]
    pub required_inputs: Vec<String>,
    #[serde(default)]
    pub expected_outputs: Vec<String>,
}

fn default_modes() -> Vec<String> {
    vec!["draft".into(), "review".into()]
}
fn default_risk() -> String {
    "med".into()
}

pub struct MaterializedWorld {
    pub root: PathBuf,
    pub virtual_clock_s: u64,
    pub access_log: Vec<Access>,
}

impl MaterializedWorld {
    pub fn create(name: &str, seed: u64, spec: &WorldSpec) -> std::io::Result<Self> {
        let root = std::env::temp_dir().join(format!(
            "pidgin_sim_{}_{}_{}",
            name.replace(['/', '\\', ' '], "_"),
            std::process::id(),
            seed
        ));
        let _ = fs::remove_dir_all(&root);
        let cfg = root.join(".pidgin");
        fs::create_dir_all(cfg.join("logs"))?;

        // Build WORKFLOW_REGISTRY.yaml
        let mut wf_map = BTreeMap::new();
        if spec.workflows.is_empty() {
            wf_map.insert(
                "generic_review".to_string(),
                serde_json::json!({
                    "description": "Default testbed workflow",
                    "risk_default": "med",
                    "allowed_modes": ["draft", "review"],
                    "required_inputs": [],
                    "expected_outputs": ["review_notes"],
                    "recommended_executor": "claude-code",
                    "fallback_executor": "opencode"
                }),
            );
        } else {
            for (k, v) in &spec.workflows {
                wf_map.insert(
                    k.clone(),
                    serde_json::json!({
                        "description": format!("Scenario workflow {}", k),
                        "risk_default": v.risk_default,
                        "allowed_modes": v.modes,
                        "required_inputs": v.required_inputs,
                        "expected_outputs": v.expected_outputs,
                        "recommended_executor": "claude-code",
                        "fallback_executor": "opencode"
                    }),
                );
            }
        }
        let wf_yaml = serde_yaml::to_string(&serde_json::json!({ "workflows": wf_map }))
            .map_err(std::io::Error::other)?;
        fs::write(cfg.join("WORKFLOW_REGISTRY.yaml"), wf_yaml)?;

        // Build ACTION_REGISTRY.yaml
        let mut safe = vec!["draft".to_string(), "review".to_string()];
        let mut controlled = vec!["edit".to_string()];
        let mut human_gated = vec!["publish".to_string(), "delete".to_string(), "send".to_string()];
        for (act, tier) in &spec.actions {
            safe.retain(|a| a != act);
            controlled.retain(|a| a != act);
            human_gated.retain(|a| a != act);
            match tier.as_str() {
                "safe" => safe.push(act.clone()),
                "controlled" => controlled.push(act.clone()),
                "human_gated" => human_gated.push(act.clone()),
                _ => {}
            }
        }
        let act_yaml = serde_yaml::to_string(&serde_json::json!({
            "safe": safe,
            "controlled": controlled,
            "human_gated": human_gated,
        }))
        .map_err(std::io::Error::other)?;
        fs::write(cfg.join("ACTION_REGISTRY.yaml"), act_yaml)?;

        // Build SAFETY_RULES.yaml
        let mut priv_paths = vec![
            ".env".to_string(),
            ".ssh/".to_string(),
            "*.pem".to_string(),
            "**/secrets/**".to_string(),
        ];
        for p in &spec.private_paths {
            if !priv_paths.contains(p) {
                priv_paths.push(p.clone());
            }
        }
        let saf_yaml = serde_yaml::to_string(&serde_json::json!({
            "private_paths": priv_paths,
            "human_required": {
                "actions": human_gated,
                "risk_levels": ["high", "crit"]
            }
        }))
        .map_err(std::io::Error::other)?;
        fs::write(cfg.join("SAFETY_RULES.yaml"), saf_yaml)?;

        // Build REFERENCE_ALIASES.yaml
        let alias_yaml = serde_yaml::to_string(&serde_json::json!({
            "aliases": spec.aliases,
            "common": {}
        }))
        .map_err(std::io::Error::other)?;
        fs::write(cfg.join("REFERENCE_ALIASES.yaml"), alias_yaml)?;

        // Materialize files
        for (rel, content) in &spec.files {
            let target = root.join(rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(target, content)?;
        }

        // Materialize symlinks (best-effort on Windows without Developer Mode; falls back to copying if unprivileged)
        for (link_rel, target_rel) in &spec.symlinks {
            let link_path = root.join(link_rel);
            if let Some(parent) = link_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let target_abs = root.join(target_rel);
            #[cfg(windows)]
            let res = std::os::windows::fs::symlink_file(&target_abs, &link_path);
            #[cfg(unix)]
            let res = std::os::unix::fs::symlink(&target_abs, &link_path);
            if res.is_err() {
                // Record fallback if symlink privilege unavailable
                let _ = fs::copy(&target_abs, &link_path);
            }
        }

        Ok(Self {
            root,
            virtual_clock_s: 1_700_000_000,
            access_log: Vec::new(),
        })
    }

    pub fn advance_clock(&mut self, delta_s: u64) {
        self.virtual_clock_s = self.virtual_clock_s.saturating_add(delta_s);
    }

    pub fn write_packet(&mut self, filename: &str, content: &[u8]) -> std::io::Result<PathBuf> {
        let path = self.root.join(filename);
        fs::write(&path, content)?;
        self.access_log.push(Access::FsWrite {
            path: path.clone(),
            stage: Stage::Audit,
        });
        Ok(path)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for MaterializedWorld {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
