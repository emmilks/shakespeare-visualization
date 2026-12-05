//! The generic profile on small made-up texts laid out like Project Gutenberg books:
//! the title, sections from headings, and texts without them. The real Iliad, Odyssey and Frankenstein are checked by later tests.

use corpus::{Corpus, Kind, Profile, Segmented, WorkKind};

fn seg(text: &str) -> Segmented {
    Profile::Generic.segment(text)
}

/// (section, text) of every chunk of `kind`.
fn of_kind(s: &Segmented, kind: Kind) -> Vec<(u8, &str)> {
    s.chunks.iter().filter(|c| c.kind == kind).map(|c| (c.scene, c.text.as_str())).collect()
}

#[test]
fn the_title_comes_from_the_header_or_the_first_line() {
    let wrapped =
        "Title: Frankenstein; or,\n       The modern Prometheus\nAuthor: Mary Shelley\n\n*** START OF X ***\nText.\n";
    let w = &seg(wrapped).works[0];
    assert_eq!((w.title.as_str(), w.short.as_str()), ("Frankenstein; or, The modern Prometheus", "Frankenstein"));
    assert_eq!(seg("\n\n  A Plain Title  \n\nSome words.\n").works[0].title, "A Plain Title");
    assert_eq!(seg("").works[0].title, "Untitled text");
    let long = format!("{}\n", "word ".repeat(40));
    assert_eq!(seg(&long).works[0].title.chars().count(), 80);
}

#[test]
fn headings_are_set_off_and_shaped_like_headings() {
    let text = "\
CHAPTER ONE

It began.
Chapter 2
was not a heading: it is inside a paragraph.

book 3

Lowercase is not a heading either.

Part of the story

goes on.

Canto IV: The Wood

Midway upon the journey.
";
    let s = seg(text);
    assert_eq!(of_kind(&s, Kind::Heading), [(1, "CHAPTER ONE"), (2, "Canto IV: The Wood")]);
    assert_eq!(of_kind(&s, Kind::Text).len(), 8);
}

#[test]
fn bare_numerals_count_only_without_worded_headings() {
    let numerals = "I.\n\nFirst.\n\nII.\n\nSecond.\n";
    assert_eq!(of_kind(&seg(numerals), Kind::Heading), [(1, "I."), (2, "II.")]);
    let mixed = "BOOK I\n\nFirst.\n\nII.\n\nStill book one.\n\nBOOK II\n\nSecond.\n";
    assert_eq!(of_kind(&seg(mixed), Kind::Heading), [(1, "BOOK I"), (2, "BOOK II")]);
}

#[test]
fn a_single_heading_makes_no_sections() {
    let s = seg("Chapter 1\n\nOnly one chapter.\n");
    assert_eq!(s.warnings, ["No section headings found; the text is one section."]);
    assert_eq!(of_kind(&s, Kind::Text), [(1, "Chapter 1"), (1, "Only one chapter.")]);
}

#[test]
fn a_generic_corpus_survives_corpus_bin() {
    let corpus = Corpus::build_with(
        Profile::Generic,
        "Book I

Sing, O muse.

Book II

The dawn came.
",
    );
    let again = Corpus::from_bytes(&corpus.to_bytes()).expect("loads");
    assert_eq!(again.seg.profile, Profile::Generic);
    assert_eq!(again.seg.works[0].kind, WorkKind::Book);
    assert_eq!(again.tokens, corpus.tokens);
    assert_eq!(again.word_counts(false), corpus.word_counts(false));
}
