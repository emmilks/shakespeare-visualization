//! Build the corpus and query it from the terminal.
//!
//! ```text
//! cargo run -p ingest                       download (once), segment, write data/debug/ and web/public/corpus.bin
//!     [--refresh] [--input PATH] [--no-dump]
//! cargo run -p ingest -- stats WORD         dashboard numbers for a word or prefix, from corpus.bin
//!     [--stage] [--json] [--kwic N]
//! cargo run -p ingest -- complete PREFIX    most frequent words starting with PREFIX
//!     [--stage]
//! ```
//! `stats` and `complete` read `web/public/corpus.bin`, the same file the
//! browser loads, and build it first if it is missing.

mod download;
mod report;
mod stats_cmd;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use corpus::{Corpus, Index};

const USAGE: &str = "\
Usage:
  cargo run -p ingest [-- --refresh] [--input PATH] [--no-dump]
  cargo run -p ingest -- stats WORD [--stage] [--json] [--kwic N]
  cargo run -p ingest -- complete PREFIX [--stage]

  (use --release for speed: cargo run --release -p ingest -- stats love)";

enum Command {
    Build { refresh: bool, input: Option<PathBuf>, dump: bool },
    Stats(stats_cmd::StatsArgs),
    Complete { prefix: String, stage: bool },
}

fn parse_args() -> Result<Command, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        std::process::exit(0);
    }
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| -> Result<Option<String>, String> {
        match args.iter().position(|a| a == name) {
            Some(i) => args.get(i + 1).cloned().map(Some).ok_or(format!("{name} needs a value")),
            None => Ok(None),
        }
    };
    let positional = |skip_values: &[&str]| -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < args.len() {
            if skip_values.contains(&args[i].as_str()) {
                i += 2;
                continue;
            }
            if !args[i].starts_with("--") {
                out.push(args[i].clone());
            }
            i += 1;
        }
        out
    };
    let known = |allowed: &[&str]| -> Result<(), String> {
        match args.iter().find(|a| a.starts_with("--") && !allowed.contains(&a.as_str())) {
            Some(bad) => Err(format!("unknown option {bad}\n\n{USAGE}")),
            None => Ok(()),
        }
    };

    match args.first().map(String::as_str) {
        Some("stats") => {
            known(&["--stage", "--json", "--kwic"])?;
            let pos = positional(&["--kwic"]);
            let query = pos.get(1).cloned().ok_or(format!("stats needs a word\n\n{USAGE}"))?;
            let kwic = match value("--kwic")? {
                Some(v) => v.parse().map_err(|_| format!("--kwic needs a number, got {v}"))?,
                None => 10,
            };
            Ok(Command::Stats(stats_cmd::StatsArgs { query, stage: flag("--stage"), json: flag("--json"), kwic }))
        }
        Some("complete") => {
            known(&["--stage"])?;
            let pos = positional(&[]);
            let prefix = pos.get(1).cloned().unwrap_or_default();
            Ok(Command::Complete { prefix, stage: flag("--stage") })
        }
        Some(other) if !other.starts_with("--") => Err(format!("unknown command {other}\n\n{USAGE}")),
        _ => {
            known(&["--refresh", "--no-dump", "--input"])?;
            Ok(Command::Build {
                refresh: flag("--refresh"),
                input: value("--input")?.map(PathBuf::from),
                dump: !flag("--no-dump"),
            })
        }
    }
}

fn repo_root() -> PathBuf {
    // crates/ingest -> crates -> repo root
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().and_then(Path::parent).unwrap_or(manifest).to_path_buf()
}

fn bin_path(root: &Path) -> PathBuf {
    root.join("web").join("public").join("corpus.bin")
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let root = repo_root();
    match parse_args()? {
        Command::Build { refresh, input, dump } => build(&root, refresh, input, dump),
        Command::Stats(args) => {
            let ix = load_index(&root)?;
            println!("{}", stats_cmd::run_stats(&ix, &args));
            Ok(())
        }
        Command::Complete { prefix, stage } => {
            let ix = load_index(&root)?;
            println!("{}", stats_cmd::run_complete(&ix, &prefix, stage));
            Ok(())
        }
    }
}

fn build(root: &Path, refresh: bool, input: Option<PathBuf>, dump: bool) -> Result<(), String> {
    let input = match input {
        Some(p) => p,
        None => {
            let path = root.join("data").join("raw").join("pg100.txt");
            download::ensure(&path, refresh)?;
            path
        }
    };

    let bytes = std::fs::read(&input).map_err(|e| format!("reading {}: {e}", input.display()))?;
    let text = String::from_utf8_lossy(&bytes);

    let t0 = Instant::now();
    let corpus = Corpus::build(&text);
    let elapsed = t0.elapsed();

    let summary = report::summary(&corpus);
    println!("{summary}");
    println!("Segmented and tokenized in {:.0} ms.", elapsed.as_secs_f64() * 1000.0);

    if dump {
        let dir = root.join("data").join("debug");
        report::write_dump(&corpus, &summary, &dir).map_err(|e| format!("writing debug dump: {e}"))?;
        println!("Debug dump written to {}", dir.display());
    }

    let bin = bin_path(root);
    let encoded = corpus.to_bytes();
    if let Some(dir) = bin.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    }
    std::fs::write(&bin, &encoded).map_err(|e| format!("writing {}: {e}", bin.display()))?;
    println!("Wrote {} ({:.1} MB)", bin.display(), encoded.len() as f64 / 1e6);

    // Prove the file loads and indexes before anything depends on it.
    let t0 = Instant::now();
    let ix = Index::from_bytes(&encoded)?;
    println!(
        "Reloaded and indexed in {:.0} ms: {} words in the trie, {} trie nodes.",
        t0.elapsed().as_secs_f64() * 1000.0,
        ix.vocab_size[1],
        ix.trie.nodes.len()
    );
    Ok(())
}

fn load_index(root: &Path) -> Result<Index, String> {
    let bin = bin_path(root);
    if !bin.exists() {
        eprintln!("{} not found; building it first.", bin.display());
        build(root, false, None, false)?;
        eprintln!();
    }
    let bytes = std::fs::read(&bin).map_err(|e| format!("reading {}: {e}", bin.display()))?;
    let t0 = Instant::now();
    let ix = Index::from_bytes(&bytes).map_err(|e| format!("{e}\nRebuild it with `cargo run -p ingest`."))?;
    eprintln!("(loaded {} in {:.0} ms)", bin.display(), t0.elapsed().as_secs_f64() * 1000.0);
    Ok(ix)
}
