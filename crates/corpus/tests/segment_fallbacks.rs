//! Segmentation of texts that lack what the two real editions have: no table of
//! contents or bylines, plays without a Dramatis Personæ, titles missing from the
//! works table. These paths only produce warnings on the real text, so they are
//! checked here on small made-up texts.

use corpus::segment::Edition;
use corpus::{segment, Genre, Kind, WorkKind};

fn has_warning(warnings: &[String], part: &str) -> bool {
    warnings.iter().any(|w| w.contains(part))
}

/// No START marker, no copyright notices, no contents, no bylines: works are found by
/// capitalized titles that match the works table, each work at most once.
const BARE: &str = "\
Some preface text.


THE TEMPEST


ACT I
ACT II


ACT I

SCENE I. On a ship at sea.

MASTER.
Boatswain!


MACBETH

Thunder and lightning.

FIRST WITCH.
When shall we three meet again?


THE TEMPEST

A second copy of the title is not a new work.
";

#[test]
fn bare_text_locates_works_by_title() {
    let seg = segment(BARE);
    assert_eq!(seg.edition, Edition::Unknown);
    assert!(has_warning(&seg.warnings, "reading the whole file"));
    assert!(has_warning(&seg.warnings, "locating works by their titles"));
    let titles: Vec<&str> = seg.works.iter().map(|w| w.short.as_str()).collect();
    assert_eq!(titles, ["The Tempest", "Macbeth"]);
}

#[test]
fn play_without_dramatis_personae_starts_at_the_last_act_one() {
    let seg = segment(BARE);
    let tempest = &seg.works[0];
    assert_eq!(seg.lines[tempest.body_line as usize].trim(), "ACT I");
    assert!(tempest.body_line > tempest.first_line + 3, "the contents' ACT I is front matter");
    assert!(has_warning(&seg.warnings, "\"THE TEMPEST\": no Dramatis Personæ found"));
    let master = seg.chunks.iter().find(|c| c.kind == Kind::Speaker && c.work == 0).expect("a speaker");
    assert_eq!(master.text, "MASTER");
    assert_eq!((master.act, master.scene), (1, 1));
}

#[test]
fn play_without_any_act_heading_counts_everything_after_the_title() {
    let seg = segment(BARE);
    let macbeth = &seg.works[1];
    assert!(has_warning(&seg.warnings, "\"MACBETH\": could not find where the play text starts"));
    assert_eq!(macbeth.body_line, macbeth.first_line + 1);
    let witch = seg.chunks.iter().find(|c| c.kind == Kind::Speaker && c.work == 1).expect("a speaker");
    assert_eq!(witch.text, "FIRST WITCH");
}

/// A modern-style text whose contents list titles the works table doesn't know.
const UNKNOWN_TITLES: &str = "\
*** START OF THE PROJECT GUTENBERG EBOOK TEST ***

Contents

    A NEW PLAY
    A NEW POEM
    A LOST PLAY



A NEW PLAY

ACT I

SCENE I. Somewhere.

HERO.
Hello there.



A NEW POEM

Some verse that runs along,
and then it ends.

*** END OF THE PROJECT GUTENBERG EBOOK TEST ***
";

#[test]
fn works_missing_from_the_table_are_guessed() {
    let seg = segment(UNKNOWN_TITLES);
    assert_eq!(seg.edition, Edition::Modern);
    assert!(has_warning(&seg.warnings, "\"A LOST PLAY\" is in the table of contents but was not found"));
    assert!(has_warning(&seg.warnings, "No metadata for work \"A NEW PLAY\""));
    let kinds: Vec<(WorkKind, Genre, Option<u16>)> = seg.works.iter().map(|w| (w.kind, w.genre, w.year)).collect();
    assert_eq!(kinds, [(WorkKind::Play, Genre::Unknown, None), (WorkKind::Poem, Genre::Unknown, None)]);
    assert_eq!(seg.works[0].short, "A NEW PLAY", "the title stands in for the short title");
    let poem_text: Vec<&str> =
        seg.chunks.iter().filter(|c| c.work == 1 && c.kind == Kind::Text).map(|c| c.text.as_str()).collect();
    assert_eq!(poem_text, ["Some verse that runs along,", "and then it ends."]);
}

#[test]
fn text_without_works_warns() {
    let seg = segment("Nothing here but prose.\n");
    assert!(seg.works.is_empty());
    assert!(has_warning(&seg.warnings, "No works found"));
}

#[test]
fn a_long_table_of_contents_is_not_one() {
    // More than 80 entries without the first title repeating: not a table of contents.
    let mut text = String::from("*** START OF THE PROJECT GUTENBERG EBOOK TEST ***\n\nContents\n\n");
    for i in 0..90 {
        text.push_str(&format!("Entry {i}\n"));
    }
    let seg = segment(&text);
    assert!(seg.works.is_empty());
    assert!(has_warning(&seg.warnings, "locating works by their titles"));
}
