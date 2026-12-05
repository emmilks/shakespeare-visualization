//! The pinned Gutenberg texts (`cargo run -p ingest -- --text all` downloads them to `data/raw/` and checks
//! their SHA-256), built the way an upload is built (`build_checked`): Homer and Frankenstein with the generic
//! profile, single Shakespeare files with the Shakespeare one. A test is skipped, with a note, when its file is
//! missing; CI downloads them all.

use std::path::PathBuf;

use corpus::stats::{self, Resolved};
use corpus::{build_checked, segment, Corpus, Index, Kind, Profile, Segmented};

/// `data/raw/pgN.txt`, if it has been downloaded.
fn raw(ebook: u32) -> Option<Vec<u8>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../data/raw/pg{ebook}.txt"));
    let bytes = std::fs::read(&path).ok();
    if bytes.is_none() {
        eprintln!("skipped: {} not found (run `cargo run --release -p ingest -- --text all`)", path.display());
    }
    bytes
}

fn build(ebook: u32) -> Option<Corpus> {
    raw(ebook).map(|bytes| build_checked(&bytes).expect("the pinned text is accepted"))
}

/// Counted occurrences of `word` (spoken text and poems; not headings or front matter).
fn count(corpus: &Corpus, word: &str) -> u64 {
    corpus.word_ids.get(word).map_or(0, |&id| corpus.word_counts(false)[id as usize])
}

fn counted_words(corpus: &Corpus) -> u64 {
    corpus.word_counts(false).iter().sum()
}

/// The section heading lines, in order.
fn headings(corpus: &Corpus) -> Vec<&str> {
    corpus.seg.chunks.iter().filter(|c| c.kind == Kind::Heading).map(|c| c.text.as_str()).collect()
}

/// The generic profile's reading of a book: one work, `sections` sections, no warnings.
fn assert_book(corpus: &Corpus, title: &str, sections: u32) {
    let seg = &corpus.seg;
    assert_eq!(seg.profile, Profile::Generic);
    assert_eq!(seg.works.len(), 1);
    assert_eq!(seg.works[0].title, title);
    assert!(seg.warnings.is_empty(), "{:?}", seg.warnings);
    assert_eq!(seg.chunks.iter().map(|c| c.scene).max(), Some(sections));
}

#[test]
fn the_iliad_has_its_24_books() {
    let Some(c) = build(2199) else { return };
    assert_book(&c, "The Iliad", 24);
    let books = headings(&c);
    assert_eq!((books.len(), books[0], books[23]), (24, "BOOK I.", "BOOK XXIV."));
    assert_eq!(counted_words(&c), 153_235);
    // Butler uses the Roman names: Jove, not Zeus (once, in the translator's sense).
    assert_eq!([count(&c, "achilles"), count(&c, "hector"), count(&c, "zeus")], [435, 468, 1]);
}

#[test]
fn the_odyssey_has_its_24_books_without_prefaces_or_notes() {
    let Some(c) = build(1727) else { return };
    assert_book(&c, "The Odyssey", 24);
    let books: Vec<&str> = headings(&c).into_iter().filter(|h| h.starts_with("BOOK")).collect();
    assert_eq!((books.len(), books[0], books[23]), (24, "BOOK I", "BOOK XXIV"));
    assert_eq!(counted_words(&c), 117_692);
    assert_eq!(c.kind_totals()[Kind::FrontMatter as usize], 11_655, "prefaces and footnotes are not counted");
    assert_eq!([count(&c, "ulysses"), count(&c, "penelope"), count(&c, "telemachus")], [600, 105, 261]);
}

#[test]
fn frankenstein_has_4_letters_and_24_chapters() {
    let Some(c) = build(84) else { return };
    assert_book(&c, "Frankenstein; or, The modern Prometheus", 28);
    assert_eq!(c.seg.works[0].short, "Frankenstein");
    let parts = headings(&c);
    assert_eq!(parts.iter().filter(|h| h.starts_with("Letter ")).count(), 4);
    assert_eq!(parts.iter().filter(|h| h.starts_with("Chapter ")).count(), 24);
    assert_eq!((parts[0], parts[4], parts[27]), ("Letter 1", "Chapter 1", "Chapter 24"));
    assert_eq!(counted_words(&c), 75_012);
    assert_eq!([count(&c, "monster"), count(&c, "elizabeth"), count(&c, "clerval")], [31, 88, 59]);

    // The dashboard's "By section": every letter and chapter, named by its heading, adding up to the word's count.
    let ix = Index::new(c);
    let Resolved::Found(q) = stats::resolve(&ix, "monster", false) else { panic!("monster is a word") };
    let s = stats::compute(&ix, &q, false);
    let names: Vec<&str> = s.by_section.iter().map(|r| r.name.as_str()).collect();
    assert_eq!((names.len(), names[0], names[4], names[27]), (28, "Letter 1", "Chapter 1", "Chapter 24"));
    assert_eq!(s.by_section.iter().map(|r| r.tokens).sum::<u64>(), 75_012);
    assert_eq!(s.by_section.iter().map(|r| r.count).sum::<u64>(), 31);
    assert_eq!(s.position_histogram.iter().sum::<u64>(), 31);
}

#[test]
fn butlers_translations_name_their_translator() {
    for (ebook, translator) in [(2199, Some("Samuel Butler")), (1727, Some("Samuel Butler")), (84, None), (1524, None)]
    {
        if let Some(c) = build(ebook) {
            assert!(c.seg.works.iter().all(|w| w.translator.as_deref() == translator), "pg{ebook}");
        }
    }
}

#[test]
fn every_pinned_text_names_its_author() {
    let author = |ebook| build(ebook).map(|c| c.seg.works.iter().map(|w| w.author.clone()).collect::<Vec<_>>());
    for (ebook, name) in [(2199, "Homer"), (1727, "Homer"), (84, "Mary Wollstonecraft Shelley")] {
        if let Some(authors) = author(ebook) {
            assert_eq!(authors, vec![Some(name.to_string())], "pg{ebook}");
        }
    }
    for ebook in [1524, 1041] {
        if let Some(authors) = author(ebook) {
            assert!(authors.iter().all(|a| a.as_deref() == Some("William Shakespeare")), "pg{ebook}: {authors:?}");
        }
    }
}

/// A work's pieces as (kind, act, scene, speaker, text), comparable across files: not its front matter, nor
/// a byline (the single play's file has "by William Shakespeare" under its title; neither is counted).
fn pieces(seg: &Segmented, work: u16) -> Vec<(Kind, u8, u32, Option<&str>, &str)> {
    let speaker = |id: Option<u32>| id.and_then(|i| seg.speakers.get(i as usize)).map(|s| s.name.as_str());
    let byline = |c: &&corpus::Chunk| c.kind == Kind::Heading && c.text.starts_with("by ");
    let of_work = seg.chunks.iter().filter(|c| c.work == work && c.kind != Kind::FrontMatter && !byline(c));
    of_work.map(|c| (c.kind, c.act, c.scene, speaker(c.speaker), c.text.as_str())).collect()
}

#[test]
fn hamlet_alone_reads_like_hamlet_in_the_complete_works() {
    let Some(c) = build(1524) else { return };
    let seg = &c.seg;
    assert_eq!(seg.profile, Profile::Shakespeare);
    assert_eq!((seg.works.len(), seg.works[0].short.as_str()), (1, "Hamlet"));
    assert!(seg.warnings.is_empty(), "{:?}", seg.warnings);
    assert_eq!(seg.speakers.len(), 35);
    assert_eq!(seg.chunks.iter().map(|ch| (ch.act, ch.scene)).max(), Some((5, 2)));
    assert_eq!(counted_words(&c), 29_574);
    assert_eq!([count(&c, "ophelia"), count(&c, "be"), count(&c, "denmark")], [21, 222, 19]);
    let Some(complete) = raw(100) else { return };
    let all = segment(&String::from_utf8_lossy(&complete));
    let hamlet = all.works.iter().find(|w| w.short == "Hamlet").expect("Hamlet is in the complete works");
    assert_eq!(pieces(seg, 0), pieces(&all, hamlet.id));
}

#[test]
fn the_sonnets_alone_are_shakespeares_154() {
    let Some(c) = build(1041) else { return };
    let seg = &c.seg;
    assert_eq!(seg.profile, Profile::Shakespeare);
    assert_eq!((seg.works.len(), seg.works[0].short.as_str()), (1, "Sonnets"));
    assert!(seg.warnings.is_empty(), "{:?}", seg.warnings);
    assert_eq!(seg.chunks.iter().map(|ch| ch.scene).max(), Some(154));
    assert_eq!(headings(&c).last(), Some(&"CLIV"));
    assert_eq!(counted_words(&c), 17_518);
    assert_eq!([count(&c, "love"), count(&c, "beauty"), count(&c, "thee")], [162, 52, 162]);
}
