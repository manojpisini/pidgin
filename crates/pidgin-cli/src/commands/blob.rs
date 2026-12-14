use std::fs;
use std::io::Read;
use std::path::PathBuf;

use clap::Subcommand;
use pidgin_protocol::cas::{blob_path, put_blob_bytes, put_blob_file, verify_blob};

use super::canonicalize_host;

#[derive(Subcommand)]
pub enum BlobCommand {
    /// Store a file (or stdin with '-') in the content-addressed blob store
    Put {
        /// Path to file, or '-' to read from stdin
        source: String,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Retrieve a blob by sha256 digest (or `blob:sha256:<hex>`)
    Get {
        digest: String,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Verify integrity and print metadata for a blob
    Stat {
        digest: String,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

pub fn run(cmd: BlobCommand) {
    match cmd {
        BlobCommand::Put { source, host, json } => {
            let host_root = canonicalize_host(&host);
            let meta = if source == "-" {
                let mut buf = Vec::new();
                if let Err(e) = std::io::stdin().read_to_end(&mut buf) {
                    eprintln!("Error reading stdin: {}", e);
                    std::process::exit(5);
                }
                put_blob_bytes(&host_root, &buf)
            } else {
                put_blob_file(&host_root, PathBuf::from(&source).as_path())
            };
            match meta {
                Ok(m) => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&m).unwrap());
                    } else {
                        println!("{}", m.reference);
                    }
                }
                Err(e) => {
                    eprintln!("Error storing blob: {}", e);
                    std::process::exit(5);
                }
            }
        }
        BlobCommand::Get { digest, host, out } => {
            let host_root = canonicalize_host(&host);
            let norm = digest.strip_prefix("blob:").unwrap_or(&digest);
            match verify_blob(&host_root, norm) {
                Ok(Some(meta)) => {
                    if let Some(out_path) = out {
                        if let Err(e) = fs::copy(&meta.path, &out_path) {
                            eprintln!("Error writing {}: {}", out_path.display(), e);
                            std::process::exit(5);
                        }
                    } else {
                        let mut f = fs::File::open(&meta.path).unwrap_or_else(|e| {
                            eprintln!("Error opening blob: {}", e);
                            std::process::exit(5);
                        });
                        if let Err(e) = std::io::copy(&mut f, &mut std::io::stdout()) {
                            eprintln!("Error streaming blob: {}", e);
                            std::process::exit(5);
                        }
                    }
                }
                Ok(None) => {
                    eprintln!("Blob not found: {}", digest);
                    std::process::exit(3);
                }
                Err(e) => {
                    eprintln!("Blob integrity error: {}", e);
                    std::process::exit(2);
                }
            }
        }
        BlobCommand::Stat { digest, host, json } => {
            let host_root = canonicalize_host(&host);
            let norm = digest.strip_prefix("blob:").unwrap_or(&digest);
            match verify_blob(&host_root, norm) {
                Ok(Some(meta)) => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&meta).unwrap());
                    } else {
                        println!(
                            "{} ({} bytes) -> {}",
                            meta.reference,
                            meta.size_bytes,
                            meta.path.display()
                        );
                    }
                }
                Ok(None) => {
                    let expected = blob_path(&host_root, norm)
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "invalid digest".to_string());
                    eprintln!("Blob missing ({})", expected);
                    std::process::exit(3);
                }
                Err(e) => {
                    eprintln!("Blob corrupted: {}", e);
                    std::process::exit(2);
                }
            }
        }
    }
}
