//! Trie-view snapshot and invariant tests on the real corpus (`web/public/corpus.bin`,
//! written by `cargo run --release -p ingest`). Skipped with a note when the file is missing.
//!
//! Snapshots live in `tests/snapshots/` and depend on the edition: after switching
//! editions or changing `view.rs` on purpose, regenerate them with
//! `UPDATE_SNAPSHOTS=1 cargo test -p corpus --test real_corpus` and review the diff.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;

use corpus::json::Json;
use corpus::view::{expand, trie_view, ViewOpts};
use corpus::Index;

fn index() -> Option<&'static Index> {
    static IX: OnceLock<Option<Index>> = OnceLock::new();
    IX.get_or_init(|| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/public/corpus.bin");
        match std::fs::read(&path) {
            Ok(bytes) => Some(Index::from_bytes(&bytes).expect("corpus.bin loads")),
            Err(_) => {
                eprintln!("skipped: {} not found (run `cargo run --release -p ingest`)", path.display());
                None
            }
        }
    })
    .as_ref()
}

fn get<'a>(j: &'a Json, key: &str) -> &'a Json {
    match j {
        Json::Obj(f) => &f.iter().find(|(k, _)| *k == key).unwrap_or_else(|| panic!("no key {key}")).1,
        _ => panic!("not an object"),
    }
}

fn int(j: &Json) -> i64 {
    match j {
        Json::Int(i) => *i,
        _ => panic!("not an int: {j:?}"),
    }
}

fn num(j: &Json) -> f64 {
    match j {
        Json::Int(i) => *i as f64,
        Json::Num(f) => *f,
        _ => panic!("not a number: {j:?}"),
    }
}

fn s(j: &Json) -> &str {
    match j {
        Json::Str(s) => s,
        _ => panic!("not a string: {j:?}"),
    }
}

fn kids(j: &Json) -> &[Json] {
    match get(j, "children") {
        Json::Arr(a) => a,
        _ => panic!("children is not an array"),
    }
}

/// Checks every node of a view against the trie and returns the node count.
fn check(ix: &Index, node: &Json, m: usize) -> usize {
    let id = int(get(node, "id")) as u32;
    let t = ix.trie.node(id);
    assert_eq!(s(get(node, "prefix")), ix.trie.prefix_of(id));
    assert_eq!(int(get(node, "count")) as u64, t.count[m]);
    assert_eq!(int(get(node, "subtree_count")) as u64, t.subtree_count[m]);
    assert_eq!(int(get(node, "subtree_words")) as u32, t.subtree_words[m]);
    assert!(t.subtree_words[m] > 0, "empty branch {} shown", ix.trie.prefix_of(id));
    let f = num(get(node, "focus"));
    assert!((0.15..=1.0).contains(&f), "focus {f}");

    let children = kids(node);
    let chars: Vec<&str> = children.iter().map(|c| s(get(c, "ch"))).collect();
    let mut sorted = chars.clone();
    sorted.sort();
    assert_eq!(chars, sorted, "children sorted by character");

    // Shown children plus the "+N more" summary account for the whole subtree.
    let (mut words, mut count) = (u64::from(t.count[m] > 0), t.count[m]);
    for c in children {
        words += int(get(c, "subtree_words")) as u64;
        count += int(get(c, "subtree_count")) as u64;
    }
    let eligible = t.children.iter().filter(|&&c| ix.trie.node(c).subtree_words[m] > 0).count();
    match get(node, "more") {
        Json::Null => assert_eq!(children.len(), eligible),
        more => {
            assert_eq!(children.len() + int(get(more, "nodes")) as usize, eligible);
            words += int(get(more, "words")) as u64;
            count += int(get(more, "count")) as u64;
        }
    }
    assert_eq!(words, u64::from(t.subtree_words[m]));
    assert_eq!(count, t.subtree_count[m]);

    1 + children.iter().map(|c| check(ix, c, m)).sum::<usize>()
}

/// A readable outline of a view, one node per line.
fn outline(node: &Json, depth: usize, out: &mut String) {
    let prefix = s(get(node, "prefix"));
    let _ = write!(
        out,
        "{:indent$}{} [{}] {}/{} f={}",
        "",
        if prefix.is_empty() { "(root)" } else { prefix },
        s(get(node, "role")),
        int(get(node, "count")),
        int(get(node, "subtree_count")),
        num(get(node, "focus")),
        indent = depth * 2
    );
    if let Json::Obj(_) = get(node, "more") {
        let _ = write!(out, " +{}", int(get(get(node, "more"), "nodes")));
    }
    out.push('\n');
    for c in kids(node) {
        outline(c, depth + 1, out);
    }
}

fn snapshot(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots").join(format!("{name}.txt"));
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    if expected != actual {
        let line = expected.lines().zip(actual.lines()).position(|(a, b)| a != b).unwrap_or(0);
        panic!(
            "snapshot {name} differs at line {} (UPDATE_SNAPSHOTS=1 to accept):\n  expected: {}\n  actual:   {}",
            line + 1,
            expected.lines().nth(line).unwrap_or("<end>"),
            actual.lines().nth(line).unwrap_or("<end>")
        );
    }
}

fn view_snapshot(ix: &Index, query: &str, m: usize) -> String {
    let v = trie_view(&ix.trie, query, m, &ViewOpts::default());
    let n = check(ix, get(&v, "root"), m);
    assert_eq!(n as i64, int(get(&v, "node_count")));
    assert!(n <= ViewOpts::default().max_nodes);
    let mut out = format!(
        "query={query:?} mode={m} found={:?} target={:?} nodes={n}\n",
        get(&v, "found") == &Json::Bool(true),
        s(get(&v, "target_prefix"))
    );
    outline(get(&v, "root"), 0, &mut out);
    out
}

#[test]
fn snapshots() {
    let Some(ix) = index() else { return };
    for (name, query, m) in [
        ("love", "love", 0),
        ("self-", "self-", 0),
        ("exeunt_spoken", "exeunt", 0),
        ("exeunt_stage", "exeunt", 1),
    ] {
        snapshot(name, &view_snapshot(ix, query, m));
    }
}

#[test]
fn invariants_on_many_queries() {
    let Some(ix) = index() else { return };
    for q in ["", "a", "t", "th", "the", "honorificabilitudinitatibus", "qzx", "o'er", "lvoe", "Love"] {
        for m in 0..2 {
            let v = trie_view(&ix.trie, q, m, &ViewOpts::default());
            let n = check(ix, get(&v, "root"), m);
            assert!(n <= 300, "{q:?}: {n} nodes");
        }
    }
    // A tight budget still includes the whole path.
    let tiny = ViewOpts { max_nodes: 3, ..ViewOpts::default() };
    let v = trie_view(&ix.trie, "honorificabilitudinitatibus", 0, &tiny);
    assert_eq!(int(get(&v, "node_count")), 28);
}

#[test]
fn expand_pages_through_children() {
    let Some(ix) = index() else { return };
    let root = expand(&ix.trie, 0, 0, 5, None);
    assert_eq!(kids(&root).len(), 5);
    // The five strongest first letters, alphabetically.
    let letters: Vec<&str> = kids(&root).iter().map(|c| s(get(c, "ch"))).collect();
    let mut by_count: Vec<_> = ix.trie.node(0).children.clone();
    by_count.sort_by_key(|&c| std::cmp::Reverse(ix.trie.node(c).subtree_count[0]));
    let mut expected: Vec<String> = by_count[..5].iter().map(|&c| ix.trie.node(c).ch.to_string()).collect();
    expected.sort();
    assert_eq!(letters, expected);
    check(ix, &root, 0);
    let bad = expand(&ix.trie, u32::MAX, 0, 5, None);
    assert!(matches!(get(&bad, "error"), Json::Str(_)));
}
