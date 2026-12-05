//! The generic profile on small made-up texts laid out like Project Gutenberg books:
//! sections from headings, front and back matter, contents lists, and texts without
//! headings. The real Iliad, Odyssey and Frankenstein are checked by later tests.

use corpus::{Corpus, Kind, Profile, Segmented, WorkKind};

fn seg(text: &str) -> Segmented {
    Profile::Generic.segment(text)
}

/// (section, text) of every chunk of `kind`.
fn of_kind(s: &Segmented, kind: Kind) -> Vec<(u32, &str)> {
    s.chunks.iter().filter(|c| c.kind == kind).map(|c| (c.scene, c.text.as_str())).collect()
}

/// Like Butler's Odyssey: header, a preface, a contents list, an illustration, books with and
/// without a period, a prose line starting "Book i.," and footnotes at the end.
const BOOK: &str = "\
Title: The Odyssey
Author: Homer
Translator: Samuel Butler

*** START OF THE PROJECT GUTENBERG EBOOK THE ODYSSEY ***

[Illustration]

The Odyssey

PREFACE

This translation is intended to supplement a work.

Contents
 BOOK I.
 BOOK II.



BOOK I

Tell me, O muse, of that ingenious hero.
The story is continued in
Book i., is continued to the end of Book iv.

[Illustration: Ulysses
at sea]

BOOK II.—THE ASSEMBLY

Now when the child of morning appeared.[1]

FOOTNOTES:

[1] [ A note by the translator.]

*** END OF THE PROJECT GUTENBERG EBOOK THE ODYSSEY ***
Licence text.
";

#[test]
fn a_book_is_one_work_in_sections() {
    let s = seg(BOOK);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    assert_eq!(s.profile, Profile::Generic);
    assert!(s.speakers.is_empty());
    let [work] = s.works.as_slice() else { panic!("one work: {:?}", s.works) };
    assert_eq!((work.title.as_str(), work.short.as_str(), work.kind), ("The Odyssey", "The Odyssey", WorkKind::Book));
    assert_eq!(
        of_kind(&s, Kind::Heading)[1..],
        [(1, "BOOK I"), (1, "[Illustration: Ulysses"), (1, "at sea]"), (2, "BOOK II.—THE ASSEMBLY")]
    );
    assert_eq!(
        of_kind(&s, Kind::Text),
        [
            (1, "Tell me, O muse, of that ingenious hero."),
            (1, "The story is continued in"),
            (1, "Book i., is continued to the end of Book iv."),
            (2, "Now when the child of morning appeared.[1]"),
        ]
    );
    let front = of_kind(&s, Kind::FrontMatter);
    assert!(front.contains(&(0, "PREFACE")) && front.contains(&(0, "BOOK II.")), "{front:?}");
    assert!(front.contains(&(2, "FOOTNOTES:")) && front.contains(&(2, "[1] [ A note by the translator.]")));
    assert!(!front.iter().chain(&of_kind(&s, Kind::Text)).any(|(_, t)| t.contains("Licence")));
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
fn the_translator_comes_from_the_header_when_there_is_one() {
    let translator = |text: &str| seg(text).works[0].translator.clone();
    let header = "Title: The Iliad
Author: Homer
Translator: Samuel Butler

*** START OF X ***
Text.
";
    assert_eq!(translator(header).as_deref(), Some("Samuel Butler"));
    assert_eq!(
        translator(
            "Title: Frankenstein
Author: Mary Shelley

*** START OF X ***
Text.
"
        ),
        None
    );
    assert_eq!(
        translator(
            "*** START OF X ***
Translator: Not the header
"
        ),
        None
    );
}

#[test]
fn the_author_comes_from_the_header_when_there_is_one() {
    let author = |text: &str| seg(text).works[0].author.clone();
    let header = "Title: The Iliad
Author: Homer
Translator: Samuel Butler

*** START OF X ***
Text.
";
    assert_eq!(author(header).as_deref(), Some("Homer"));
    let two = "Author: Jane Doe and
        John Roe

*** START OF X ***
Text.
";
    assert_eq!(author(two).as_deref(), Some("Jane Doe and John Roe"));
    // Not known: no header, an empty field, or "Author:" in the text itself.
    assert_eq!(
        author(
            "by Mary Shelley

Text.
"
        ),
        None
    );
    assert_eq!(
        author(
            "Author:

*** START OF X ***
Text.
"
        ),
        None
    );
    assert_eq!(
        author(
            "*** START OF X ***
Author: Not the header
"
        ),
        None
    );
    let long = format!(
        "Author: {}
*** START OF X ***
",
        "name ".repeat(40)
    );
    assert_eq!(author(&long).map(|a| a.chars().count()), Some(80));
}

/// Frankenstein's layout: letters, then chapters, numbered on; the contents entries are set off
/// by blank lines here, so only the repeat of the first heading tells them from the text.
const LETTERS: &str = "\
CONTENTS

Letter 1

Chapter 1

Chapter 2



Letter 1

You will rejoice to hear.

Chapter 1

I am by birth a Genevese.

Chapter 2

We were brought up together.
";

#[test]
fn sections_are_numbered_in_reading_order_after_a_spaced_contents_list() {
    let s = seg(LETTERS);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    assert_eq!(of_kind(&s, Kind::Heading), [(1, "Letter 1"), (2, "Chapter 1"), (3, "Chapter 2")]);
    assert_eq!(of_kind(&s, Kind::Text).iter().map(|&(n, _)| n).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(of_kind(&s, Kind::FrontMatter).len(), 4);
}

#[test]
fn a_repeated_heading_after_real_text_is_not_a_contents_list() {
    let text = "ACT I\n\nFirst play, first act.\nMore of it.\n\nACT II\n\nSecond act.\n\nACT I\n\nSecond play.\n";
    let s = seg(text);
    assert_eq!(of_kind(&s, Kind::Heading), [(1, "ACT I"), (2, "ACT II"), (3, "ACT I")]);
    assert!(of_kind(&s, Kind::FrontMatter).is_empty());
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
fn a_text_without_headings_is_split_into_equal_parts_at_paragraphs() {
    let text: String = (0..300).map(|i| format!("Paragraph {i} of plain prose.\n\n")).collect();
    let s = seg(&text);
    assert_eq!(s.warnings, ["No section headings found; the text is split into 6 equal parts."]);
    let text_chunks = of_kind(&s, Kind::Text);
    assert_eq!(text_chunks.len(), 300);
    assert_eq!((text_chunks[0].0, text_chunks[299].0), (1, 6));
    assert_eq!(text_chunks.iter().filter(|&&(n, _)| n == 3).count(), 50);
    assert_eq!(seg("").warnings, ["The text is empty."]);
}

#[test]
fn more_than_255_sections_are_numbered_on() {
    let text: String = (1..=300)
        .map(|i| {
            format!(
                "Chapter {i}

Words of chapter {i}.

"
            )
        })
        .collect();
    let s = seg(&text);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let text_chunks = of_kind(&s, Kind::Text);
    assert_eq!(text_chunks.len(), 300);
    assert!(text_chunks.iter().zip(1..).all(|(&(n, t), i)| n == i && t == format!("Words of chapter {i}.")));
    let again = Corpus::from_bytes(&Corpus::build_with(Profile::Generic, &text).to_bytes()).expect("loads");
    assert_eq!(again.seg.chunks.last().map(|c| c.scene), Some(300));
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
