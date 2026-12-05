//! Fuzz-style tests: many deterministic pseudo-random inputs go through the whole upload path
//! (`build_checked`, the index, then the same queries the browser makes). Each must be refused
//! with an `InputError` or answered; nothing may panic. A fixed seed keeps failures repeatable:
//! the failing case's seed and input are in the panic message.

use corpus::index::mode;
use corpus::stats::{self, Resolved};
use corpus::view::{self, ViewOpts};
use corpus::{build_checked, Index};

const MODERN: &str = include_str!("fixtures/mini_pg100.txt");
const EDITION_1994: &str = include_str!("fixtures/mini_1994.txt");

/// Lines that drive the segmenters' rules: headings, speakers, directions, contents, markers.
const STRUCTURE: &[&str] = &[
    "*** START OF THE PROJECT GUTENBERG EBOOK THE COMPLETE WORKS ***",
    "*** END OF THE PROJECT GUTENBERG EBOOK ***",
    "Title: The Odyssey",
    "Author: William Shakespeare",
    "Contents",
    "THE TEMPEST",
    "THE TRAGEDY OF HAMLET, PRINCE OF DENMARK",
    "THE SONNETS",
    "Dramatis Personæ",
    "ACT I",
    "ACT IV. SCENE 2.",
    "SCENE III. A room in the castle.",
    "HAMLET.",
    "  Ham. To be, or not to be.",
    "Enter Hamlet.",
    "[_Exit._]",
    "[Aside.",
    "Exeunt.]",
    "                                   Exit.",
    "BOOK I.",
    "CHAPTER XII.",
    "Letter 4",
    "IV.",
    "154",
    "FOOTNOTES:",
    "INDEX",
    "[Illustration: a ship]",
    "THE END",
    "Shall I compare thee to a summer’s day?",
    "’Tis o’er, th’ self-love by-and-by--pity-they",
    "",
    "",
];

/// xorshift64*: small, fast and the same on every platform.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).expect("small")).expect("below n")
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Builds `bytes` as an upload and, if accepted, asks it what the browser asks.
fn exercise(seed: u64, bytes: &[u8]) {
    let Ok(corpus) = build_checked(bytes) else { return };
    let some_word = corpus.vocab.get(usize::try_from(seed).expect("small") % corpus.vocab.len()).cloned();
    let ix = Index::new(corpus);
    assert!(!stats::corpus_summary(&ix).is_empty());
    let word = some_word.unwrap_or_default();
    let prefix: String = word.chars().take(2).collect();
    for q in [word.as_str(), prefix.as_str(), "the", "zzzq", "", "'", "-"] {
        for stage in [false, true] {
            if let Resolved::Found(found) = stats::resolve(&ix, q, stage) {
                assert!(stats::compute(&ix, &found, stage).to_json().starts_with('{'));
                assert!(stats::kwic(&ix, &found, stage, 0, 20).to_json().starts_with('{'));
                assert!(stats::kwic_sample(&ix, &found, stage, 5).to_json().starts_with('{'));
            }
            assert!(stats::completions_json(&ix, q, 10, stage).starts_with('['));
            let view = view::trie_view(&ix.trie, q, mode(stage), &ViewOpts::default());
            assert!(corpus::json::to_string(&view).starts_with('{'));
            let expansion = view::expand(&ix.trie, 1, mode(stage), 10, Some(2));
            assert!(corpus::json::to_string(&expansion).starts_with('{'));
        }
    }
}

/// Runs `make` for `cases` seeds, reporting the seed and input of a case that panics.
fn fuzz(cases: u64, make: impl Fn(&mut Rng) -> Vec<u8>) {
    for seed in 1..=cases {
        let input = make(&mut Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)));
        let outcome = std::panic::catch_unwind(|| exercise(seed, &input));
        assert!(outcome.is_ok(), "seed {seed} panicked on {:?}", String::from_utf8_lossy(&input));
    }
}

#[test]
fn random_bytes() {
    fuzz(300, |rng| (0..rng.below(600)).map(|_| u8::try_from(rng.next() >> 56).expect("one byte")).collect());
}

#[test]
fn random_printable_text() {
    let alphabet: Vec<char> = "abcXYZ  \n\n.,;:'’-–—[]_()&!?0123456789æéßΩж文\t".chars().collect();
    fuzz(300, |rng| (0..rng.below(1500)).map(|_| alphabet[rng.below(alphabet.len())]).collect::<String>().into_bytes());
}

#[test]
fn shuffled_structural_lines() {
    fuzz(400, |rng| {
        let lines: Vec<&str> = (0..rng.below(120)).map(|_| rng.pick(STRUCTURE)).collect();
        lines.join("\n").into_bytes()
    });
}

#[test]
fn mutated_shakespeare_fixtures() {
    fuzz(300, |rng| {
        let source = if rng.below(2) == 0 { MODERN } else { EDITION_1994 };
        let mut lines: Vec<&str> = source.lines().collect();
        for _ in 0..rng.below(12) {
            let (at, other) = (rng.below(lines.len()), rng.below(lines.len()));
            match rng.below(3) {
                0 => drop(lines.remove(at)),
                1 => lines.insert(at, rng.pick(STRUCTURE)),
                _ => lines.swap(at, other),
            }
        }
        lines.join("\n").into_bytes()
    });
}
