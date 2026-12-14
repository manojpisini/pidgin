use std::path::PathBuf;

use clap::Subcommand;
use pidgin_protocol::memory::{MemoryTier, get_memory, prune_expired_memory, put_memory};

use super::canonicalize_host;

#[derive(Subcommand)]
pub enum MemCommand {
    /// Store a fact in tiered memory
    Put {
        key: String,
        value: String,
        #[arg(long, default_value = "semantic")]
        tier: String,
        #[arg(long, default_value = "cli")]
        provenance: String,
        #[arg(long, default_value_t = 1.0)]
        confidence: f32,
        #[arg(long)]
        ttl: Option<String>,
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },
    /// Retrieve a memory entry by key (returns exit 3 if missing or expired)
    Get {
        key: String,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Prune expired memory entries
    Prune {
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },
}

pub fn run(cmd: MemCommand) {
    match cmd {
        MemCommand::Put {
            key,
            value,
            tier,
            provenance,
            confidence,
            ttl,
            host,
        } => {
            let host_root = canonicalize_host(&host);
            let tier_enum = match tier.as_str() {
                "working" => MemoryTier::Working,
                "episodic" => MemoryTier::Episodic,
                _ => MemoryTier::Semantic,
            };
            match put_memory(
                &host_root,
                &key,
                tier_enum,
                &value,
                &provenance,
                confidence,
                ttl.as_deref(),
            ) {
                Ok(entry) => println!("Stored mem:{} (tier={:?})", entry.key, entry.tier),
                Err(e) => {
                    eprintln!("Error storing memory: {}", e);
                    std::process::exit(5);
                }
            }
        }
        MemCommand::Get { key, host, json } => {
            let host_root = canonicalize_host(&host);
            match get_memory(&host_root, &key) {
                Some(entry) => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&entry).unwrap());
                    } else {
                        println!(
                            "mem:{} = {} (tier={:?}, confidence={})",
                            entry.key, entry.value, entry.tier, entry.confidence
                        );
                    }
                }
                None => {
                    eprintln!("Memory key not found or expired: mem:{}", key);
                    std::process::exit(3);
                }
            }
        }
        MemCommand::Prune { host } => {
            let host_root = canonicalize_host(&host);
            match prune_expired_memory(&host_root) {
                Ok(n) => println!("Pruned {} expired memory entry(s)", n),
                Err(e) => {
                    eprintln!("Error pruning memory: {}", e);
                    std::process::exit(5);
                }
            }
        }
    }
}
