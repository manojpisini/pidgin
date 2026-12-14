use std::fs;
use std::path::PathBuf;

use clap::Subcommand;
use pidgin_protocol::bundle::{PgnbBundle, pack_bundle, verify_bundle};
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::receipt::issue_receipt;
use pidgin_protocol::resolver::{ResolverContext, resolve_all};
use pidgin_protocol::safety::check_safety;

use super::{canonicalize_host, get_required_inputs, load_pipeline_configs};

#[derive(Subcommand)]
pub enum BundleCommand {
    /// Pack a .pgn packet, its resolved blobs, policy hash, and receipt into a .pgnb archive
    Pack {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },
    /// Verify a .pgnb bundle offline
    Verify {
        bundle: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

pub fn run(cmd: BundleCommand) {
    match cmd {
        BundleCommand::Pack { file, out, host } => {
            let cfg = load_pipeline_configs(&host);
            let host_root = canonicalize_host(&host);
            let content = fs::read_to_string(&file).unwrap_or_else(|e| {
                eprintln!("Error reading {}: {}", file.display(), e);
                std::process::exit(1);
            });
            let packet = parse_packet(&content).unwrap_or_else(|e| {
                eprintln!("Parse error in {}: {}", file.display(), e);
                std::process::exit(1);
            });
            let safety = check_safety(&packet, &cfg.actions, &cfg.safety_rules, &cfg.workflows);
            let required_inputs = get_required_inputs(&packet, &cfg.workflows);
            let ctx = ResolverContext {
                host_root: host_root.clone(),
                aliases: cfg.aliases,
                required_inputs,
            };
            let resolved = resolve_all(&packet, &ctx);
            let receipt = issue_receipt(&content, &packet, &resolved, &safety, &host_root);
            let bundle = pack_bundle(&content, &resolved, Some(receipt), &host_root)
                .unwrap_or_else(|e| {
                    eprintln!("Error packing bundle: {}", e);
                    std::process::exit(5);
                });
            let json = serde_json::to_string_pretty(&bundle).unwrap();
            fs::write(&out, json).unwrap_or_else(|e| {
                eprintln!("Error writing {}: {}", out.display(), e);
                std::process::exit(5);
            });
            println!(
                "Packed {} ({} blob(s)) -> {}",
                file.display(),
                bundle.blobs.len(),
                out.display()
            );
        }
        BundleCommand::Verify { bundle, json } => {
            let raw = fs::read_to_string(&bundle).unwrap_or_else(|e| {
                eprintln!("Error reading {}: {}", bundle.display(), e);
                std::process::exit(1);
            });
            let parsed: PgnbBundle = serde_json::from_str(&raw).unwrap_or_else(|e| {
                eprintln!("Invalid .pgnb bundle {}: {}", bundle.display(), e);
                std::process::exit(1);
            });
            let res = verify_bundle(&parsed);
            if json {
                println!("{}", serde_json::to_string_pretty(&res).unwrap());
            } else if res.valid {
                println!(
                    "Bundle VALID: run_id={}, policy_sha256={}, blobs={}",
                    parsed.run_id,
                    parsed.policy_sha256,
                    parsed.blobs.len()
                );
            } else {
                eprintln!("Bundle INVALID: canonical_match={}", res.canonical_match);
                for b in &res.broken_blobs {
                    eprintln!("  - corrupted blob: {}", b);
                }
            }
            if !res.valid {
                std::process::exit(2);
            }
        }
    }
}
