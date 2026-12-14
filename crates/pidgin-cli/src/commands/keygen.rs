use std::path::PathBuf;

use pidgin_protocol::receipt::generate_ed25519_keypair;

pub fn run(host: PathBuf, force: bool, json: bool) {
    match generate_ed25519_keypair(&host, force) {
        Ok((pubkey, sk_path, pk_path)) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "schema": 1,
                        "ok": true,
                        "pubkey_hex": pubkey,
                        "secret_key_path": sk_path.display().to_string(),
                        "public_key_path": pk_path.display().to_string(),
                    })
                );
            } else {
                println!("Generated Ed25519 receipt keypair:");
                println!("  public key : {pubkey}");
                println!("  secret file: {}", sk_path.display());
                println!("  public file: {}", pk_path.display());
            }
        }
        Err(err) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({"schema": 1, "ok": false, "error": err})
                );
            } else {
                eprintln!("keygen failed: {err}");
            }
            std::process::exit(4);
        }
    }
}
