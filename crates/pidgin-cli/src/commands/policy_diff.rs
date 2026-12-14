use std::path::PathBuf;

use pidgin_protocol::registry::{
    compute_policy_hash, load_action_registry, load_safety_rules, load_workflow_registry,
};

pub fn run(old_host: PathBuf, new_host: PathBuf, json: bool) {
    let old_hash = compute_policy_hash(&old_host);
    let new_hash = compute_policy_hash(&new_host);

    let old_wf = load_workflow_registry(&old_host.join(".pidgin").join("WORKFLOW_REGISTRY.yaml"));
    let new_wf = load_workflow_registry(&new_host.join(".pidgin").join("WORKFLOW_REGISTRY.yaml"));
    let old_act = load_action_registry(&old_host.join(".pidgin").join("ACTION_REGISTRY.yaml"));
    let new_act = load_action_registry(&new_host.join(".pidgin").join("ACTION_REGISTRY.yaml"));
    let old_saf = load_safety_rules(&old_host.join(".pidgin").join("SAFETY_RULES.yaml"));
    let new_saf = load_safety_rules(&new_host.join(".pidgin").join("SAFETY_RULES.yaml"));

    let mut added_workflows = Vec::new();
    let mut removed_workflows = Vec::new();
    if let (Ok(ow), Ok(nw)) = (&old_wf, &new_wf) {
        for k in nw.workflows.keys() {
            if !ow.workflows.contains_key(k) {
                added_workflows.push(k.clone());
            }
        }
        for k in ow.workflows.keys() {
            if !nw.workflows.contains_key(k) {
                removed_workflows.push(k.clone());
            }
        }
    }

    let mut added_private_paths = Vec::new();
    let mut removed_private_paths = Vec::new();
    if let (Ok(os), Ok(ns)) = (&old_saf, &new_saf) {
        for p in &ns.private_paths {
            if !os.private_paths.contains(p) {
                added_private_paths.push(p.clone());
            }
        }
        for p in &os.private_paths {
            if !ns.private_paths.contains(p) {
                removed_private_paths.push(p.clone());
            }
        }
    }

    let mut added_human_gated = Vec::new();
    if let (Ok(oa), Ok(na)) = (&old_act, &new_act) {
        for a in &na.human_gated {
            if !oa.human_gated.contains(a) {
                added_human_gated.push(a.clone());
            }
        }
    }

    if json {
        let out = serde_json::json!({
            "changed": old_hash != new_hash,
            "old_policy_sha256": old_hash,
            "new_policy_sha256": new_hash,
            "added_workflows": added_workflows,
            "removed_workflows": removed_workflows,
            "added_private_paths": added_private_paths,
            "removed_private_paths": removed_private_paths,
            "added_human_gated_actions": added_human_gated,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else {
        println!(
            "Policy diff: changed={} ({} -> {})",
            old_hash != new_hash,
            &old_hash[..12],
            &new_hash[..12]
        );
        for w in &added_workflows {
            println!("  + workflow: {}", w);
        }
        for w in &removed_workflows {
            println!("  - workflow: {}", w);
        }
        for p in &added_private_paths {
            println!("  + private_path: {}", p);
        }
        for p in &removed_private_paths {
            println!("  - private_path: {}", p);
        }
        for a in &added_human_gated {
            println!("  + human_gated: {}", a);
        }
    }
}
