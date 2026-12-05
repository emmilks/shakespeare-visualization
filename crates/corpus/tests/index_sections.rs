//! Counting a word section by section and by position in a text read with the generic profile, on small
//! made-up books; Shakespeare's works have no sections. The real Frankenstein is checked in `real_texts.rs`.

use corpus::stats::{self, Resolved, SectionCount};
use corpus::{Corpus, Index};

fn index(text: &str) -> Index {
    Index::new(Corpus::build_any(text))
}

fn stats_of(ix: &Index, word: &str, stage: bool) -> stats::Stats {
    match stats::resolve(ix, word, stage) {
        Resolved::Found(q) => stats::compute(ix, &q, stage),
        other => panic!("{word:?} not found: {other:?}"),
    }
}

fn rows(s: &stats::Stats) -> Vec<(u32, &str, u64, u64)> {
    s.by_section.iter().map(|r: &SectionCount| (r.section, r.name.as_str(), r.count, r.tokens)).collect()
}

/// A title page, two letters and two chapters, an illustration inside a chapter, and notes at the end.
const TALE: &str = "\
Title: A Tale

*** START OF THE PROJECT GUTENBERG EBOOK A TALE ***

A TALE

The cat is not counted here.

Letter 1

The cat wrote to the dog.

Letter 2

The dog wrote back.

CHAPTER I.

[Illustration: A cat]

The cat sat on the mat. The cat slept.

CHAPTER II.

At last the cat left.

FOOTNOTES

The cat in a note is not counted.

*** END OF THE PROJECT GUTENBERG EBOOK A TALE ***
";

#[test]
fn a_word_is_counted_in_each_section_under_its_heading() {
    let ix = index(TALE);
    let s = stats_of(&ix, "cat", false);
    assert_eq!(s.frequency, 4);
    assert_eq!(
        rows(&s),
        vec![(1, "Letter 1", 1, 6), (2, "Letter 2", 0, 4), (3, "CHAPTER I.", 2, 9), (4, "CHAPTER II.", 1, 5)]
    );
    assert_eq!(s.by_section[3].per_10k, 2000.0);
    // Dispersion is across the sections: half of |0 - 4/24| + |2/4 - 9/24| + |1/4 - 5/24|.
    assert!((s.dispersion_dp - 1.0 / 6.0).abs() < 1e-12, "{}", s.dispersion_dp);
    // The book is one work, and the histogram covers it.
    assert_eq!(s.position_histogram.iter().sum::<u64>(), 4);
    assert_eq!(s.position_histogram.len(), stats::POSITION_BINS);
    assert!(s.position_histogram[0] > 0, "the first counted word is a cat: {:?}", s.position_histogram);
}

#[test]
fn a_text_without_headings_has_numbered_parts() {
    let text: String = (0..120).map(|i| format!("Line {i} of the river.\n\n")).collect();
    let ix = index(&text);
    let s = stats_of(&ix, "river", false);
    assert!(s.by_section.len() >= 2, "{:?}", rows(&s));
    for (i, r) in s.by_section.iter().enumerate() {
        assert_eq!((r.section as usize, r.name.clone()), (i + 1, format!("Part {}", i + 1)));
    }
    assert_eq!(s.by_section.iter().map(|r| r.count).sum::<u64>(), 120);
    assert_eq!(s.position_histogram.iter().sum::<u64>(), 120);
}

#[test]
fn shakespeare_has_no_sections() {
    let ix = Index::new(Corpus::build(include_str!("fixtures/mini_pg100.txt")));
    assert!(ix.sections.is_empty());
    for stage in [false, true] {
        assert!(stats_of(&ix, "the", stage).by_section.is_empty());
    }
}
