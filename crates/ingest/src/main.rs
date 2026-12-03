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

#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Build { refresh: bool, input: Option<PathBuf>, dump: bool },
    Stats(stats_cmd::StatsArgs),
    Complete { prefix: String, stage: bool },
}

/// The command-line arguments after the program name.
struct Args<'a>(&'a [String]);

impl Args<'_> {
    fn flag(&self, name: &str) -> bool {
        self.0.iter().any(|a| a == name)
    }

    /// The argument after option `name`, if the option is given.
    fn value(&self, name: &str) -> Result<Option<String>, String> {
        let Some(i) = self.0.iter().position(|a| a == name) else { return Ok(None) };
        self.0.get(i + 1).cloned().map(Some).ok_or(format!("{name} needs a value"))
    }

    /// The `n`-th argument that is neither an option nor the value of one of `takes_value`.
    fn positional(&self, n: usize, takes_value: &[&str]) -> Option<String> {
        let is_value = |i: usize| i > 0 && takes_value.contains(&self.0[i - 1].as_str());
        let mut kept = self.0.iter().enumerate().filter(|&(i, a)| !a.starts_with("--") && !is_value(i));
        kept.nth(n).map(|(_, a)| a.clone())
    }

    /// Fails on an option not in `allowed`.
    fn known(&self, allowed: &[&str]) -> Result<(), String> {
        match self.0.iter().find(|a| a.starts_with("--") && !allowed.contains(&a.as_str())) {
            Some(bad) => Err(format!("unknown option {bad}\n\n{USAGE}")),
            None => Ok(()),
        }
    }

    fn stats(&self) -> Result<Command, String> {
        self.known(&["--stage", "--json", "--kwic"])?;
        let query = self.positional(1, &["--kwic"]).ok_or(format!("stats needs a word\n\n{USAGE}"))?;
        let kwic = match self.value("--kwic")? {
            Some(v) => v.parse().map_err(|_| format!("--kwic needs a number, got {v}"))?,
            None => 10,
        };
        Ok(Command::Stats(stats_cmd::StatsArgs { query, stage: self.flag("--stage"), json: self.flag("--json"), kwic }))
    }

    fn complete(&self) -> Result<Command, String> {
        self.known(&["--stage"])?;
        let prefix = self.positional(1, &[]).unwrap_or_default();
        Ok(Command::Complete { prefix, stage: self.flag("--stage") })
    }

    fn build(&self) -> Result<Command, String> {
        self.known(&["--refresh", "--no-dump", "--input"])?;
        let input = self.value("--input")?.map(PathBuf::from);
        Ok(Command::Build { refresh: self.flag("--refresh"), input, dump: !self.flag("--no-dump") })
    }
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    let args = Args(args);
    if args.flag("-h") || args.flag("--help") {
        return Ok(Command::Help);
    }
    match args.0.first().map(String::as_str) {
        Some("stats") => args.stats(),
        Some("complete") => args.complete(),
        Some(other) if !other.starts_with("--") => Err(format!("unknown command {other}\n\n{USAGE}")),
        _ => args.build(),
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&repo_root(), &args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the command in `args` with `root` as the repo root (data/ and web/public/ live there).
fn run(root: &Path, args: &[String]) -> Result<(), String> {
    match parse_args(args)? {
        Command::Help => println!("{USAGE}"),
        Command::Build { refresh, input, dump } => build(root, refresh, input, dump)?,
        Command::Stats(a) => println!("{}", stats_cmd::run_stats(&load_index(root)?, &a)),
        Command::Complete { prefix, stage } => {
            println!("{}", stats_cmd::run_complete(&load_index(root)?, &prefix, stage))
        }
    }
    Ok(())
}

/// Segments and tokenizes `input` (by default `data/raw/pg100.txt`, downloaded first if
/// needed), prints the summary and writes the outputs.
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
    write_outputs(root, &corpus, &summary, dump)
}

/// Writes the debug dump (if asked) and `corpus.bin`, then proves the file loads and
/// indexes before anything depends on it.
fn write_outputs(root: &Path, corpus: &Corpus, summary: &str, dump: bool) -> Result<(), String> {
    if dump {
        let dir = root.join("data").join("debug");
        report::write_dump(corpus, summary, &dir).map_err(|e| format!("writing debug dump: {e}"))?;
        println!("Debug dump written to {}", dir.display());
    }
    let bin = bin_path(root);
    let encoded = corpus.to_bytes();
    if let Some(dir) = bin.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    }
    std::fs::write(&bin, &encoded).map_err(|e| format!("writing {}: {e}", bin.display()))?;
    println!("Wrote {} ({:.1} MB)", bin.display(), encoded.len() as f64 / 1e6);

    let t0 = Instant::now();
    let ix = Index::from_bytes(&encoded).map_err(|e| e.to_string())?;
    println!(
        "Reloaded and indexed in {:.0} ms: {} words in the trie, {} trie nodes.",
        t0.elapsed().as_secs_f64() * 1000.0,
        ix.vocab_size[1],
        ix.trie.nodes.len()
    );
    Ok(())
}

/// The index from `corpus.bin`, built first if the file is missing.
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

/// Fixtures shared by the unit tests: the small test texts of the `corpus` crate.
#[cfg(test)]
mod test_support {
    use std::path::{Path, PathBuf};

    use corpus::{Corpus, Index};

    /// The small modern-edition text (sonnets, part of Romeo and Juliet, Venus and Adonis).
    pub fn fixture_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/tests/fixtures/mini_pg100.txt")
    }

    pub fn fixture_corpus() -> Corpus {
        Corpus::build(&std::fs::read_to_string(fixture_path()).expect("fixture"))
    }

    pub fn fixture_index() -> Index {
        Index::new(fixture_corpus())
    }

    /// A fresh, empty directory for one test.
    pub fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ingest-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{fixture_path, temp_dir};
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    fn parse(s: &str) -> Result<Command, String> {
        parse_args(&args(s))
    }

    fn stats(query: &str, stage: bool, json: bool, kwic: usize) -> Command {
        Command::Stats(stats_cmd::StatsArgs { query: query.into(), stage, json, kwic })
    }

    #[test]
    fn parses_commands() {
        assert_eq!(parse(""), Ok(Command::Build { refresh: false, input: None, dump: true }));
        assert_eq!(
            parse("--refresh --input x.txt --no-dump"),
            Ok(Command::Build { refresh: true, input: Some("x.txt".into()), dump: false })
        );
        assert_eq!(parse("stats love"), Ok(stats("love", false, false, 10)));
        assert_eq!(parse("stats --kwic 3 love --stage --json"), Ok(stats("love", true, true, 3)));
        assert_eq!(parse("complete lov --stage"), Ok(Command::Complete { prefix: "lov".into(), stage: true }));
        assert_eq!(parse("complete"), Ok(Command::Complete { prefix: String::new(), stage: false }));
        assert_eq!(parse("stats love -h"), Ok(Command::Help));
        assert_eq!(parse("--help"), Ok(Command::Help));
    }

    #[test]
    fn rejects_bad_arguments() {
        let err = |s: &str| parse(s).unwrap_err();
        assert!(err("stats").starts_with("stats needs a word"));
        assert_eq!(err("stats love --kwic"), "--kwic needs a value");
        assert_eq!(err("stats love --kwic x"), "--kwic needs a number, got x");
        assert!(err("bogus").starts_with("unknown command bogus"));
        assert!(err("--bogus").starts_with("unknown option --bogus"));
        assert!(err("complete a --json").starts_with("unknown option --json"));
        assert_eq!(err("--input"), "--input needs a value");
    }

    #[test]
    fn builds_dumps_and_answers_queries() {
        let root = temp_dir("build");
        let input = fixture_path().display().to_string();
        run(&root, &["--input".into(), input]).expect("build");
        assert!(bin_path(&root).exists());
        assert!(root.join("data/debug/summary.txt").exists());
        assert!(root.join("data/debug/01-romeo-and-juliet.txt").exists());
        run(&root, &args("stats love")).expect("stats");
        run(&root, &args("complete lo")).expect("complete");
        run(&root, &args("--help")).expect("help");
        assert!(run(&root, &args("bogus")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn builds_corpus_bin_from_the_saved_text_when_missing() {
        // With data/raw/pg100.txt in place nothing is downloaded.
        let root = temp_dir("load");
        let raw = root.join("data").join("raw");
        std::fs::create_dir_all(&raw).unwrap();
        std::fs::copy(fixture_path(), raw.join("pg100.txt")).unwrap();
        let ix = load_index(&root).expect("built and loaded");
        assert!(ix.corpus.seg.works.len() >= 3);
        assert!(bin_path(&root).exists());
        assert!(!root.join("data/debug").exists(), "no dump when building for a query");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reports_a_corrupt_corpus_bin() {
        let root = temp_dir("corrupt");
        std::fs::create_dir_all(bin_path(&root).parent().unwrap()).unwrap();
        std::fs::write(bin_path(&root), b"not a corpus").unwrap();
        let err = load_index(&root).err().expect("an error");
        assert!(err.contains("Rebuild it with"), "{err}");
        assert!(build(&root, false, Some(root.join("missing.txt")), false).unwrap_err().starts_with("reading "));
        let _ = std::fs::remove_dir_all(&root);
    }
}
