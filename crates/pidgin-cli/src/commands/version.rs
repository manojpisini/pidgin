pub fn run(json: bool) {
    let core_version = env!("CARGO_PKG_VERSION");
    let protocol_version = "1.0";
    if json {
        let out = serde_json::json!({
            "core": core_version,
            "cli": core_version,
            "protocol": 1,
            "core_version": core_version,
            "protocol_version": protocol_version,
        });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else {
        println!("pgn {} (protocol {})", core_version, protocol_version);
    }
}
