//! Build the corpus and query it from the terminal.
//!
//! ```text
//! cargo run -p ingest                       download (once), segment, write data/debug/ and web/public/corpus.bin
//!     [--refresh] [--input PATH] [--no-dump]
//! cargo run -p ingest -- --text NAME        download (once) and check a pinned test text (iliad, odyssey,
//!     [--refresh] [--no-dump]               frankenstein, hamlet, sonnets or all), build it as an upload
//!                                           is built and write data/debug/NAME/; corpus.bin is not touched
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
mod texts;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use bpaf::{construct, long, positional, OptionParser, ParseFailure, Parser};
use corpus::{build_checked, Corpus, Index};

#[derive(Debug, PartialEq)]
enum Command {
    /// Help (or the version) was asked for: the text to print.
    Help(String),
    Build {
        refresh: bool,
        input: Option<PathBuf>,
        dump: bool,
    },
    /// `--text NAME`: build pinned test texts.
    Texts {
        name: String,
        refresh: bool,
        dump: bool,
    },
    Stats(stats_cmd::StatsArgs),
    Complete {
        prefix: String,
        stage: bool,
    },
}

fn stage() -> impl Parser<bool> {
    long("stage").help("Also count speaker names and stage directions").switch()
}

/// `stats WORD [--stage] [--json] [--kwic N]`
fn stats_command() -> impl Parser<Command> {
    let stage = stage();
    let json = long("json").help("Print JSON instead of text").switch();
    let kwic = long("kwic").help("How many concordance lines to show").argument::<usize>("N").fallback(10);
    let query = positional::<String>("WORD").help("A word or prefix (ending in -)");
    construct!(stage, json, kwic, query)
        .map(|(stage, json, kwic, query)| Command::Stats(stats_cmd::StatsArgs { query, stage, json, kwic }))
        .to_options()
        .descr("Dashboard numbers for a word or prefix, from corpus.bin")
        .command("stats")
}

/// `complete [PREFIX] [--stage]`
fn complete_command() -> impl Parser<Command> {
    let stage = stage();
    let prefix = positional::<String>("PREFIX").help("The start of a word (none: the most frequent words)");
    let prefix = prefix.fallback(String::new());
    construct!(stage, prefix)
        .map(|(stage, prefix)| Command::Complete { prefix, stage })
        .to_options()
        .descr("The most frequent words starting with PREFIX")
        .command("complete")
}

fn refresh() -> impl Parser<bool> {
    long("refresh").help("Download the text again even if it is there").switch()
}

fn no_dump() -> impl Parser<bool> {
    long("no-dump").help("Don't write the debug dump to data/debug/").switch()
}

/// `--text NAME [--refresh] [--no-dump]`
fn texts_command() -> impl Parser<Command> {
    let help = "Build a pinned test text instead: iliad, odyssey, frankenstein, hamlet, sonnets or all";
    let name = long("text").help(help).argument::<String>("NAME");
    let (refresh, no_dump) = (refresh(), no_dump());
    construct!(name, refresh, no_dump).map(|(name, refresh, no_dump)| Command::Texts { name, refresh, dump: !no_dump })
}

/// No command: `[--refresh] [--input PATH] [--no-dump]`
fn build_command() -> impl Parser<Command> {
    let refresh = refresh();
    let input = long("input").help("Read this text instead of data/raw/pg100.txt").argument::<PathBuf>("PATH");
    let input = input.optional();
    let no_dump = no_dump();
    construct!(refresh, input, no_dump).map(|(refresh, input, no_dump)| Command::Build {
        refresh,
        input,
        dump: !no_dump,
    })
}

/// The whole command line: `stats`, `complete`, or (with no command) build the corpus.
fn parser() -> OptionParser<Command> {
    let stats = stats_command();
    let complete = complete_command();
    let texts = texts_command();
    let build = build_command();
    construct!([stats, complete, texts, build])
        .to_options()
        .descr("Build the Shakespeare corpus (no command) or query it from the terminal.")
        .footer("Use --release for speed: cargo run --release -p ingest -- stats love")
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    match parser().run_inner(args) {
        Ok(command) => Ok(command),
        Err(ParseFailure::Stdout(doc, full)) => Ok(Command::Help(doc.monochrome(full))),
        Err(ParseFailure::Completion(text)) => Ok(Command::Help(text)),
        Err(ParseFailure::Stderr(doc)) => Err(doc.monochrome(false)),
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
    exit_code(run(&repo_root(), &args))
}

/// Success, or the error printed with its causes and a failure code.
fn exit_code(result: Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the command in `args` with `root` as the repo root (data/ and web/public/ live there).
fn run(root: &Path, args: &[String]) -> Result<()> {
    match parse_args(args).map_err(|e| anyhow!(e))? {
        Command::Help(text) => println!("{text}"),
        Command::Build { refresh, input, dump } => build(root, refresh, input, dump)?,
        Command::Texts { name, refresh, dump } => build_texts(root, &name, refresh, dump)?,
        Command::Stats(a) => println!("{}", stats_cmd::run_stats(&load_index(root)?, &a)),
        Command::Complete { prefix, stage } => {
            println!("{}", stats_cmd::run_complete(&load_index(root)?, &prefix, stage))
        }
    }
    Ok(())
}

/// Segments and tokenizes `input` (by default `data/raw/pg100.txt`, downloaded first if
/// needed), prints the summary and writes the outputs.
fn build(root: &Path, refresh: bool, input: Option<PathBuf>, dump: bool) -> Result<()> {
    let input = match input {
        Some(p) => p,
        None => {
            let path = root.join("data").join("raw").join("pg100.txt");
            download::ensure(&path, &download::COMPLETE_WORKS, refresh)?;
            path
        }
    };
    let bytes = std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
    let text = String::from_utf8_lossy(&bytes);

    let t0 = Instant::now();
    let corpus = Corpus::build(&text);
    let elapsed = t0.elapsed();

    let summary = report::summary(&corpus);
    println!("{summary}");
    println!("Segmented and tokenized in {:.0} ms.", elapsed.as_secs_f64() * 1000.0);
    write_outputs(root, &corpus, &summary, dump)
}

/// Builds the pinned texts `name` stands for (one, or `all`).
fn build_texts(root: &Path, name: &str, refresh: bool, dump: bool) -> Result<()> {
    for text in texts::select(name)? {
        build_text(root, text, refresh, dump)?;
    }
    Ok(())
}

/// Downloads (if needed) and checks the pinned `text`, builds it the way an upload is built, prints its summary
/// and writes its debug dump to `data/debug/NAME/` (if asked).
fn build_text(root: &Path, text: &texts::PinnedText, refresh: bool, dump: bool) -> Result<()> {
    let path = root.join("data").join("raw").join(text.file_name());
    download::ensure(&path, &text.wanted(), refresh)?;
    let corpus = read_checked(&path)?;
    let summary = report::summary(&corpus);
    println!("{summary}");
    let dir = root.join("data").join("debug").join(text.name);
    if dump {
        write_debug_dump(&dir, &corpus, &summary)?;
    }
    Ok(())
}

/// The file at `path`, read and built like an upload (`corpus::build_checked`).
fn read_checked(path: &Path) -> Result<Corpus> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    build_checked(&bytes).with_context(|| format!("building {}", path.display()))
}

/// Writes the debug dump (if asked) and `corpus.bin`, then proves the file loads and
/// indexes before anything depends on it.
fn write_outputs(root: &Path, corpus: &Corpus, summary: &str, dump: bool) -> Result<()> {
    if dump {
        write_debug_dump(&root.join("data").join("debug"), corpus, summary)?;
    }
    let encoded = corpus.to_bytes();
    write_bin(&bin_path(root), &encoded)?;
    reload(&encoded)
}

/// Writes the summary and one file per work to `dir`.
fn write_debug_dump(dir: &Path, corpus: &Corpus, summary: &str) -> Result<()> {
    report::write_dump(corpus, summary, dir).context("writing debug dump")?;
    println!("Debug dump written to {}", dir.display());
    Ok(())
}

/// Writes `corpus.bin`, creating its folder if needed.
fn write_bin(bin: &Path, encoded: &[u8]) -> Result<()> {
    if let Some(dir) = bin.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(bin, encoded).with_context(|| format!("writing {}", bin.display()))?;
    println!("Wrote {} ({:.1} MB)", bin.display(), encoded.len() as f64 / 1e6);
    Ok(())
}

/// Loads the written bytes back, as the browser will, and reports the index's size.
fn reload(encoded: &[u8]) -> Result<()> {
    let t0 = Instant::now();
    let ix = Index::from_bytes(encoded)?;
    println!(
        "Reloaded and indexed in {:.0} ms: {} words in the trie, {} trie nodes.",
        t0.elapsed().as_secs_f64() * 1000.0,
        ix.vocab_size[1],
        ix.trie.nodes.len()
    );
    Ok(())
}

/// The index from `corpus.bin`, built first if the file is missing.
fn load_index(root: &Path) -> Result<Index> {
    let bin = bin_path(root);
    if !bin.exists() {
        eprintln!("{} not found; building it first.", bin.display());
        build(root, false, None, false)?;
        eprintln!();
    }
    let bytes = std::fs::read(&bin).with_context(|| format!("reading {}", bin.display()))?;
    let t0 = Instant::now();
    let ix = Index::from_bytes(&bytes).map_err(|e| anyhow!("{e}\nRebuild it with `cargo run -p ingest`."))?;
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

    /// A fresh, empty directory for one test, deleted with everything in it when the
    /// returned guard is dropped.
    pub fn temp_dir(name: &str) -> tempfile::TempDir {
        tempfile::Builder::new().prefix(&format!("ingest-test-{name}-")).tempdir().expect("temp dir")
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
    fn exit_code_is_failure_for_an_error() {
        assert_eq!(exit_code(Ok(())), ExitCode::SUCCESS);
        assert_eq!(exit_code(Err(anyhow!("no corpus.bin"))), ExitCode::FAILURE);
    }

    #[test]
    fn parses_commands() {
        assert_eq!(parse(""), Ok(Command::Build { refresh: false, input: None, dump: true }));
        assert_eq!(
            parse("--refresh --input x.txt --no-dump"),
            Ok(Command::Build { refresh: true, input: Some("x.txt".into()), dump: false })
        );
        assert_eq!(
            parse("--text all --no-dump"),
            Ok(Command::Texts { name: "all".into(), refresh: false, dump: false })
        );
        assert_eq!(
            parse("--refresh --text iliad"),
            Ok(Command::Texts { name: "iliad".into(), refresh: true, dump: true })
        );
        assert_eq!(parse("stats love"), Ok(stats("love", false, false, 10)));
        assert_eq!(parse("stats --kwic 3 love --stage --json"), Ok(stats("love", true, true, 3)));
        assert_eq!(parse("complete lov --stage"), Ok(Command::Complete { prefix: "lov".into(), stage: true }));
        assert_eq!(parse("complete"), Ok(Command::Complete { prefix: String::new(), stage: false }));
        assert!(matches!(parse("stats love -h"), Ok(Command::Help(h)) if h.contains("Usage: stats")));
        assert!(matches!(parse("--help"), Ok(Command::Help(h)) if h.contains("--no-dump") && h.contains("complete")));
    }

    #[test]
    fn rejects_bad_arguments() {
        let err = |s: &str| parse(s).unwrap_err();
        assert_eq!(err("stats"), "expected `WORD`, pass `--help` for usage information");
        assert_eq!(err("stats love --kwic"), "`--kwic` requires an argument `N`");
        assert_eq!(err("stats love --kwic x"), "couldn't parse `x`: invalid digit found in string");
        assert_eq!(err("bogus"), "`bogus` is not expected in this context");
        assert_eq!(err("--bogus"), "`--bogus` is not expected in this context");
        assert_eq!(err("complete a --json"), "`--json` is not expected in this context");
        assert_eq!(err("--input"), "`--input` requires an argument `PATH`");
    }

    #[test]
    fn builds_dumps_and_answers_queries() {
        let tmp = temp_dir("build");
        let root = tmp.path();
        let input = fixture_path().display().to_string();
        run(root, &["--input".into(), input]).expect("build");
        assert!(bin_path(root).exists());
        assert!(root.join("data/debug/summary.txt").exists());
        assert!(root.join("data/debug/01-romeo-and-juliet.txt").exists());
        run(root, &args("stats love")).expect("stats");
        run(root, &args("complete lo")).expect("complete");
        run(root, &args("--help")).expect("help");
        assert!(run(root, &args("bogus")).is_err());
    }

    #[test]
    fn builds_corpus_bin_from_the_saved_text_when_missing() {
        // With data/raw/pg100.txt in place nothing is downloaded.
        let tmp = temp_dir("load");
        let root = tmp.path();
        let raw = root.join("data").join("raw");
        std::fs::create_dir_all(&raw).unwrap();
        std::fs::copy(fixture_path(), raw.join("pg100.txt")).unwrap();
        let ix = load_index(root).expect("built and loaded");
        assert!(ix.corpus.seg.works.len() >= 3);
        assert!(bin_path(root).exists());
        assert!(!root.join("data/debug").exists(), "no dump when building for a query");
    }

    /// A pinned text whose file the test writes, so nothing is downloaded.
    fn pinned(name: &'static str, sha256: &'static str) -> texts::PinnedText {
        texts::PinnedText { name, ebook: 1, url: "https://a.test/1/pg1.txt", sha256 }
    }

    #[test]
    fn builds_a_pinned_text_like_an_upload() {
        let tmp = temp_dir("text");
        let root = tmp.path();
        let raw = root.join("data").join("raw");
        std::fs::create_dir_all(&raw).unwrap();
        std::fs::write(raw.join("pg1.txt"), "abc").unwrap();
        let abc = pinned("abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        build_text(root, &abc, false, true).expect("built");
        assert!(root.join("data/debug/abc/summary.txt").exists());
        assert!(!bin_path(root).exists(), "corpus.bin is not touched");
        // A text the upload checks refuse is an error that names the file.
        std::fs::write(raw.join("pg1.txt"), "\0").unwrap();
        let nul = pinned("nul", "6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d");
        let err = format!("{:#}", build_text(root, &nul, false, false).unwrap_err());
        assert!(
            err.starts_with("building ") && err.ends_with("control character U+0000: this is not a plain text file.")
        );
        assert!(run(root, &args("--text beowulf")).is_err());
    }

    #[test]
    fn reports_a_corrupt_corpus_bin() {
        let tmp = temp_dir("corrupt");
        let root = tmp.path();
        std::fs::create_dir_all(bin_path(root).parent().unwrap()).unwrap();
        std::fs::write(bin_path(root), b"not a corpus").unwrap();
        let err = load_index(root).err().expect("an error").to_string();
        assert!(err.contains("Rebuild it with"), "{err}");
        assert!(build(root, false, Some(root.join("missing.txt")), false)
            .unwrap_err()
            .to_string()
            .starts_with("reading "));
    }
}
