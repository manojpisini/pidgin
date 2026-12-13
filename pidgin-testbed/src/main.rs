use std::fs;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

mod cases;
mod generator;
mod harness;
mod invariants;
mod oracle;
mod report;
mod scenario;
mod world;

use generator::{ExpectedClass, Rng, all_sample_mutations, generate_valid_run_packet};
use harness::{CliTarget, Target};
use invariants::{check_access_invariants, check_trace_invariants};
use world::{MaterializedWorld, WorldSpec};

#[derive(Parser)]
#[command(name = "pgn-sim", about = "Black-box simulation & conformance suite for Pidgin")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run scenarios & corpus at a given conformance level
    Run {
        #[arg(long, default_value = "full")]
        level: String,
        #[arg(long, default_value = "../target/debug/pgn.exe")]
        pgn: PathBuf,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long)]
        json: Option<PathBuf>,
        #[arg(long)]
        junit: Option<PathBuf>,
        #[arg(long)]
        html: Option<PathBuf>,
    },
    /// Run differential oracle checks against pgn CLI
    Diff {
        #[arg(long, default_value = "../target/debug/pgn.exe")]
        pgn: PathBuf,
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
    /// Run the 34+3 inline YAML corpus cases
    Cases {
        #[arg(long, default_value = "cases/batch34.yaml")]
        file: PathBuf,
        #[arg(long, default_value = "../target/debug/pgn.exe")]
        pgn: PathBuf,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value = "cli")]
        target: String,
    },
    /// Run AST-first property & mutation fuzzer against pgn CLI
    Fuzz {
        #[arg(long, default_value_t = 10)]
        count: usize,
        #[arg(long, default_value = "../target/debug/pgn.exe")]
        pgn: PathBuf,
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
}

fn collect_yaml_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(collect_yaml_files(&p));
        } else if p.extension().and_then(|x| x.to_str()) == Some("yaml") {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn run_differential_corpus(pgn_bin: &Path, seed: u64) -> Vec<scenario::ScenarioResult> {
    let mut out = Vec::new();
    let world_spec = WorldSpec::default();
    let mut world = MaterializedWorld::create("diff_oracle", seed, &world_spec).unwrap();
    let target = CliTarget {
        binary: pgn_bin.to_path_buf(),
    };

    for dir_name in ["corpus/valid", "corpus/invalid", "corpus/adversarial"] {
        let Ok(entries) = fs::read_dir(dir_name) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("pgn"))
            .collect();
        files.sort();
        for p in files {
            let raw = fs::read_to_string(&p).unwrap_or_default();
            let expected = oracle::decide(&world_spec, &raw);
            let pkt_path = world
                .write_packet(p.file_name().unwrap().to_str().unwrap(), raw.as_bytes())
                .unwrap();
            let got = target.invoke(world.root(), "check", &pkt_path);
            let invs = check_trace_invariants(&raw, &got);
            let mut details = Vec::new();
            let mut ok = invs.is_empty();
            for v in invs {
                details.push(format!("invariant {}: {}", v.id, v.message));
            }
            if (got.exit == 0) != expected.allowed {
                ok = false;
                details.push(format!(
                    "oracle mismatch: oracle allowed={} (rules={:?}), pgn exit={} (stderr={})",
                    expected.allowed,
                    expected.fired_rules,
                    got.exit,
                    got.stderr.trim()
                ));
            }
            out.push(scenario::ScenarioResult {
                id: format!("corpus:{}", p.display()),
                covers: expected.fired_rules,
                passed: ok,
                details,
                elapsed_ms: got.elapsed.as_millis(),
            });
        }
    }
    out
}

fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Run {
            level,
            pgn,
            seed,
            json,
            junit,
            html,
        } => {
            let mut results = Vec::new();
            let scenario_files = collect_yaml_files(Path::new("scenarios"));
            for sf in scenario_files {
                let s_str = sf.to_string_lossy();
                if level == "core" && s_str.contains("adversarial") {
                    continue;
                }
                results.push(scenario::run_scenario_file(&sf, &pgn, seed));
            }
            if level == "full" || level == "adversarial" {
                results.extend(run_differential_corpus(&pgn, seed));
            }

            report::print_terminal_report(&results);
            if let Some(p) = json {
                let _ = report::write_json_report(&p, &results);
            }
            if let Some(p) = junit {
                let _ = report::write_junit_report(&p, &results);
            }
            if let Some(p) = html {
                let _ = report::write_html_report(&p, &results);
            }
            if results.iter().any(|r| !r.passed) {
                std::process::exit(1);
            }
        }
        Cmd::Diff { pgn, seed } => {
            let results = run_differential_corpus(&pgn, seed);
            report::print_terminal_report(&results);
            if results.iter().any(|r| !r.passed) {
                std::process::exit(1);
            }
        }
        Cmd::Cases {
            file,
            pgn,
            seed,
            target,
        } => {
            let results = cases::run_cases_file(&file, &pgn, seed, &target);
            report::print_terminal_report(&results);
            if results.iter().any(|r| !r.passed) {
                std::process::exit(1);
            }
        }
        Cmd::Fuzz { count, pgn, seed } => {
            let mut rng = Rng::new(seed);
            let mut spec = WorldSpec::default();
            spec.files.insert("docs/a.md".into(), "ok".into());
            spec.files.insert(".env".into(), "SECRET=1".into());
            let mut world = MaterializedWorld::create("fuzz", seed, &spec).unwrap();
            let target = CliTarget { binary: pgn };
            let mutations = all_sample_mutations();
            let mut results = Vec::new();

            for i in 0..count {
                let pkt = generate_valid_run_packet(&mut rng, i);
                let serialized = pkt.serialize();
                let base_file = world
                    .write_packet(&format!("fuzz_{}.pgn", i), serialized.as_bytes())
                    .unwrap();
                let base_out = target.invoke(world.root(), "check", &base_file);
                let expected = oracle::decide(&spec, &serialized);
                let mut invs = check_trace_invariants(&serialized, &base_out);
                invs.extend(check_access_invariants(&world.access_log));
                let mut details: Vec<String> =
                    invs.into_iter().map(|v| format!("{}: {}", v.id, v.message)).collect();
                let mut ok = details.is_empty() && ((base_out.exit == 0) == expected.allowed);
                if (base_out.exit == 0) != expected.allowed {
                    details.push(format!(
                        "base oracle={} pgn_exit={}",
                        expected.allowed, base_out.exit
                    ));
                }

                // Apply one mutation per iteration
                let m = &mutations[i % mutations.len()];
                let mutated_bytes = m.apply(&pkt);
                let mut_file = world
                    .write_packet(&format!("fuzz_mut_{}.pgn", i), &mutated_bytes)
                    .unwrap();
                let mut_out = target.invoke(world.root(), "check", &mut_file);
                let mut_ok = match m.expected_class() {
                    ExpectedClass::Validation => mut_out.exit == 1,
                    ExpectedClass::Safety => mut_out.exit == 2,
                    ExpectedClass::Unresolved => mut_out.exit == 2 || mut_out.exit == 3,
                    ExpectedClass::SameAsBase => mut_out.exit == base_out.exit,
                };
                if !mut_ok {
                    ok = false;
                    details.push(format!(
                        "mutation {} expected {:?}, got exit {}",
                        m.name(),
                        m.expected_class(),
                        mut_out.exit
                    ));
                }

                results.push(scenario::ScenarioResult {
                    id: format!("fuzz:{}:{}", i, m.name()),
                    covers: vec![m.name().into()],
                    passed: ok,
                    details,
                    elapsed_ms: base_out.elapsed.as_millis() + mut_out.elapsed.as_millis(),
                });
            }

            report::print_terminal_report(&results);
            if results.iter().any(|r| !r.passed) {
                std::process::exit(1);
            }
        }
    }
}
