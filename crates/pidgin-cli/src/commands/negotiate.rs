pub fn run(json: bool) {
    let manifest = serde_json::json!({
        "protocol": "pidgin",
        "version": "1.0",
        "core_version": env!("CARGO_PKG_VERSION"),
        "directives": [
            "run", "result", "approval", "context",
            "delegate", "progress", "error", "cancel", "batch"
        ],
        "hash_algorithms": ["sha256", "blake3"],
        "tokenizers": ["cl100k", "o200k", "claude", "gemini", "llama"],
        "safety_rules": ["SG-1", "SG-2", "SG-3", "SG-4", "SG-5", "SG-6", "SG-7", "SG-8", "SG-9"],
        "features": {
            "cas_blobs": true,
            "range_selectors": true,
            "tiered_disclosure": ["L0", "L1", "L2"],
            "hash_chained_ledger": true,
            "monotonic_attenuation": true,
            "bundles_pgnb": true,
            "otel_export": true
        }
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&manifest).unwrap());
    } else {
        println!("pidgin v1.0 (directives=9, hashes=sha256,blake3, safety=SG-1..SG-9)");
    }
}
