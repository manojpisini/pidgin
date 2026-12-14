use clap::{Parser, Subcommand};
use std::path::PathBuf;

mod commands;

#[derive(Parser)]
#[command(
    name = "pgn",
    about = "Pidgin — A compact agent handoff protocol runtime",
    version
)]
struct Cli {
    /// Output format (`text` or `json`)
    #[arg(long, global = true)]
    format: Option<String>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Parse a Pidgin packet and print the AST
    Parse {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Validate a Pidgin packet (syntax + schema)
    Validate {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Validate → safety gate → resolve, end to end
    Check {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        receipt: Option<PathBuf>,
    },

    /// Resolve all short references in a packet
    Resolve {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Expand a packet into its executable form
    Expand {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        r#out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },

    /// Build a context plan for what to retrieve
    ContextPlan {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Estimate token cost of a packet
    Measure {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Run the full pipeline (parse → validate → safety → resolve → expand)
    Run {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        receipt: Option<PathBuf>,
    },

    /// Manage content-addressed blobs for large handoff payloads
    Blob {
        #[command(subcommand)]
        cmd: commands::blob::BlobCommand,
    },

    /// Record a human @approval packet for a critical-risk run_id (SG-9)
    Approve {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },

    /// Verify a cryptographic handoff receipt against current files (anti-TOCTOU)
    VerifyReceipt {
        receipt: PathBuf,
        packet: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Replay persisted JSONL ledger events for a run_id
    Replay {
        run_id: String,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        otel: bool,
    },

    /// Verify the tamper-evident hash chain of .pidgin/logs/ledger.jsonl
    VerifyLedger {
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Explain why a packet passes or is blocked and suggest the minimal fix
    Explain {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Pack or verify portable .pgnb handoff bundles
    Bundle {
        #[command(subcommand)]
        cmd: commands::bundle::BundleCommand,
    },

    /// Compute a delta handoff diff between two .pgn packets
    Diff {
        old_file: PathBuf,
        new_file: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Record an executor outcome for outcome-aware routing
    RecordOutcome {
        run_id: String,
        #[arg(long)]
        workflow: String,
        #[arg(long)]
        executor: String,
        #[arg(long)]
        success: bool,
        #[arg(long, default_value_t = 0)]
        latency_ms: u64,
        #[arg(long, default_value_t = 0)]
        cost_tokens: u64,
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },

    /// Watch a folder for new .pgn files and process them automatically
    Watch {
        #[arg(default_value = ".")]
        folder: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },

    /// Check host configuration
    Doctor {
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Print core and protocol versions
    Version {
        #[arg(long)]
        json: bool,
    },

    /// Generate an Ed25519 keypair for signing handoff receipts
    Keygen {
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },

    /// Persistent newline-delimited JSON stdin/stdout server (zero spawn overhead)
    StdioServer {
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },

    /// Scaffold a default .pidgin/ config directory
    Init {
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        force: bool,
    },

    /// Print full documentation for agents (grammar, CLI, safety, integration)
    Docs,

    /// Start the HTTP server
    #[cfg(feature = "server")]
    Serve {
        #[arg(long, default_value = "0.0.0.0:3847")]
        bind: std::net::SocketAddr,
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },

    /// Manage tiered memory (working, episodic, semantic)
    Mem {
        #[command(subcommand)]
        cmd: commands::mem::MemCommand,
    },

    /// Diff two .pidgin/ policy directories and show policy_sha256 changes
    PolicyDiff {
        old_host: PathBuf,
        new_host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Run a declarative YAML policy test suite against .pidgin/
    PolicyTest {
        suite: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },

    /// Execute a @batch packet fan-out/fan-in check
    Batch {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Print runtime protocol capabilities for negotiation
    Negotiate {
        #[arg(long)]
        json: bool,
    },

    /// Validate, route, and dispatch a packet to an executor process
    Dispatch {
        file: PathBuf,
        #[arg(long, default_value = ".")]
        host: PathBuf,
        #[arg(long)]
        exec: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },

    /// Start the .pgn Language Server Protocol (LSP) over stdio
    Lsp {
        #[arg(long, default_value = ".")]
        host: PathBuf,
    },
}

#[cfg(feature = "server")]
#[tokio::main]
async fn main() {
    run().await;
}

#[cfg(not(feature = "server"))]
fn main() {
    run();
}

#[cfg(feature = "server")]
async fn run() {
    let cli = Cli::parse();
    let fj = cli.format.as_deref() == Some("json");

    match cli.command {
        Commands::Parse { file, json } => commands::parse::run(file, json || fj),
        Commands::Validate { files, host, json } => commands::validate::run(files, host, json || fj),
        Commands::Check {
            file,
            host,
            json,
            receipt,
        } => commands::check::run(file, host, json || fj, receipt),
        Commands::Resolve { file, host, json } => commands::resolve::run(file, host, json || fj),
        Commands::Expand {
            file,
            host,
            r#out,
            json,
        } => commands::expand::run(file, host, r#out, json || fj),
        Commands::ContextPlan { file, host, json } => commands::context_plan::run(file, host, json || fj),
        Commands::Measure { file, json } => commands::measure::run(file, json || fj),
        Commands::Run {
            file,
            host,
            out,
            receipt,
        } => commands::run::run(file, host, out, receipt),
        Commands::Blob { cmd } => commands::blob::run(cmd),
        Commands::Approve { file, host } => commands::approve::run(file, host),
        Commands::VerifyReceipt {
            receipt,
            packet,
            host,
            json,
        } => commands::verify_receipt::run(receipt, packet, host, json),
        Commands::Replay { run_id, host, otel } => commands::replay::run(run_id, host, otel),
        Commands::VerifyLedger { host, json } => commands::verify_ledger::run(host, json),
        Commands::Explain { file, host, json } => commands::explain::run(file, host, json),
        Commands::Bundle { cmd } => commands::bundle::run(cmd),
        Commands::Diff {
            old_file,
            new_file,
            json,
        } => commands::diff::run(old_file, new_file, json),
        Commands::RecordOutcome {
            run_id,
            workflow,
            executor,
            success,
            latency_ms,
            cost_tokens,
            host,
        } => commands::record_outcome::run(
            run_id,
            workflow,
            executor,
            success,
            latency_ms,
            cost_tokens,
            host,
        ),
        Commands::Mem { cmd } => commands::mem::run(cmd),
        Commands::PolicyDiff {
            old_host,
            new_host,
            json,
        } => commands::policy_diff::run(old_host, new_host, json),
        Commands::PolicyTest { suite, host } => commands::policy_test::run(suite, host),
        Commands::Batch { file, host, json } => commands::batch::run(file, host, json),
        Commands::Negotiate { json } => commands::negotiate::run(json || fj),
        Commands::Dispatch {
            file,
            host,
            exec,
            dry_run,
        } => commands::dispatch::run(file, host, exec, dry_run),
        Commands::Lsp { host } => commands::lsp::run(host),
        Commands::Watch { folder, host } => commands::watch::run(folder, host),
        Commands::Doctor { host, json } => commands::doctor::run(host, json || fj),
        Commands::Version { json } => commands::version::run(json || fj),
        Commands::Keygen { host, force, json } => commands::keygen::run(host, force, json || fj),
        Commands::StdioServer { host } => commands::stdio_server::run(host),
        Commands::Init { host, force } => commands::init::run(host, force),
        Commands::Docs => commands::docs::run(),
        #[cfg(feature = "server")]
        Commands::Serve { bind, host } => commands::serve::run(bind, host).await,
    }
}

#[cfg(not(feature = "server"))]
fn run() {
    let cli = Cli::parse();
    let fj = cli.format.as_deref() == Some("json");

    match cli.command {
        Commands::Parse { file, json } => commands::parse::run(file, json || fj),
        Commands::Validate { files, host, json } => commands::validate::run(files, host, json || fj),
        Commands::Check {
            file,
            host,
            json,
            receipt,
        } => commands::check::run(file, host, json || fj, receipt),
        Commands::Resolve { file, host, json } => commands::resolve::run(file, host, json || fj),
        Commands::Expand {
            file,
            host,
            r#out,
            json,
        } => commands::expand::run(file, host, r#out, json || fj),
        Commands::ContextPlan { file, host, json } => commands::context_plan::run(file, host, json || fj),
        Commands::Measure { file, json } => commands::measure::run(file, json || fj),
        Commands::Run {
            file,
            host,
            out,
            receipt,
        } => commands::run::run(file, host, out, receipt),
        Commands::Blob { cmd } => commands::blob::run(cmd),
        Commands::Approve { file, host } => commands::approve::run(file, host),
        Commands::VerifyReceipt {
            receipt,
            packet,
            host,
            json,
        } => commands::verify_receipt::run(receipt, packet, host, json),
        Commands::Replay { run_id, host, otel } => commands::replay::run(run_id, host, otel),
        Commands::VerifyLedger { host, json } => commands::verify_ledger::run(host, json),
        Commands::Explain { file, host, json } => commands::explain::run(file, host, json),
        Commands::Bundle { cmd } => commands::bundle::run(cmd),
        Commands::Diff {
            old_file,
            new_file,
            json,
        } => commands::diff::run(old_file, new_file, json),
        Commands::RecordOutcome {
            run_id,
            workflow,
            executor,
            success,
            latency_ms,
            cost_tokens,
            host,
        } => commands::record_outcome::run(
            run_id,
            workflow,
            executor,
            success,
            latency_ms,
            cost_tokens,
            host,
        ),
        Commands::Mem { cmd } => commands::mem::run(cmd),
        Commands::PolicyDiff {
            old_host,
            new_host,
            json,
        } => commands::policy_diff::run(old_host, new_host, json),
        Commands::PolicyTest { suite, host } => commands::policy_test::run(suite, host),
        Commands::Batch { file, host, json } => commands::batch::run(file, host, json),
        Commands::Negotiate { json } => commands::negotiate::run(json || fj),
        Commands::Dispatch {
            file,
            host,
            exec,
            dry_run,
        } => commands::dispatch::run(file, host, exec, dry_run),
        Commands::Lsp { host } => commands::lsp::run(host),
        Commands::Watch { folder, host } => commands::watch::run(folder, host),
        Commands::Doctor { host, json } => commands::doctor::run(host, json || fj),
        Commands::Version { json } => commands::version::run(json || fj),
        Commands::Keygen { host, force, json } => commands::keygen::run(host, force, json || fj),
        Commands::StdioServer { host } => commands::stdio_server::run(host),
        Commands::Init { host, force } => commands::init::run(host, force),
        Commands::Docs => commands::docs::run(),
    }
}
