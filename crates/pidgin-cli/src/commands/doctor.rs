use std::path::PathBuf;

pub fn run(host: PathBuf, json: bool) {
    let config_dir = host.join(".pidgin");
    let checks = vec![
        ("WORKFLOW_REGISTRY.yaml", config_dir.join("WORKFLOW_REGISTRY.yaml")),
        ("ACTION_REGISTRY.yaml", config_dir.join("ACTION_REGISTRY.yaml")),
        ("SAFETY_RULES.yaml", config_dir.join("SAFETY_RULES.yaml")),
        ("REFERENCE_ALIASES.yaml", config_dir.join("REFERENCE_ALIASES.yaml")),
    ];

    let mut all_ok = true;
    let mut results = Vec::new();
    for (name, path) in &checks {
        let exists = path.exists();
        let valid_yaml = if exists {
            std::fs::read_to_string(path)
                .ok()
                .is_some_and(|c| serde_yaml::from_str::<serde_yaml::Value>(&c).is_ok())
        } else {
            false
        };
        if !exists || !valid_yaml {
            all_ok = false;
        }
        if !json {
            if exists {
                println!("  OK  {}", name);
                if valid_yaml {
                    println!("  OK  {} (valid YAML)", name);
                } else {
                    eprintln!("  INVALID  {} (malformed YAML)", name);
                }
            } else {
                eprintln!("  MISS  {}", name);
            }
        }
        results.push(serde_json::json!({
            "file": name,
            "exists": exists,
            "valid_yaml": valid_yaml,
        }));
    }

    if json {
        let out = serde_json::json!({
            "ok": all_ok,
            "core_version": env!("CARGO_PKG_VERSION"),
            "protocol_version": "1.0",
            "host": host.display().to_string(),
            "checks": results,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else if all_ok {
        println!("All checks passed");
    }

    if !all_ok {
        std::process::exit(4);
    }
}
