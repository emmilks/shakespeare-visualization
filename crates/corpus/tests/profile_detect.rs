//! Choosing the profile for a text (`Profile::segment_any`): Shakespeare's texts get the
//! Shakespeare profile in every form (the complete works in either edition, a single
//! play or the Sonnets, with or without a Gutenberg header); everything else, including
//! a novel that mentions a play's title, gets the generic profile.

use corpus::segment::Edition;
use corpus::{Corpus, Kind, Profile, Segmented};

const MODERN: &str = include_str!("fixtures/mini_pg100.txt");
const EDITION_1994: &str = include_str!("fixtures/mini_1994.txt");

/// A single play as Gutenberg publishes it: its own contents list (acts and scenes), no list of works.
const PLAY_BODY: &str = "\
THE TRAGEDY OF HAMLET, PRINCE OF DENMARK

by William Shakespeare




Contents

 ACT I
 Scene I. Elsinore. A platform before the Castle
 Scene II. Elsinore. A room of state in the Castle


Dramatis Personæ

HAMLET, Prince of Denmark
HORATIO, Friend to Hamlet



ACT I

SCENE I. Elsinore. A platform before the Castle.

 Enter Francisco and Barnardo.

BARNARDO.
Who’s there?

FRANCISCO.
Nay, answer me. Stand and unfold yourself.

HORATIO.
Friends to this ground.

 [_Exeunt._]

SCENE II. Elsinore. A room of state in the Castle.

HAMLET.
A little more than kin, and less than kind.
";

fn with_header(author: &str, body: &str) -> String {
    format!("Title: Hamlet\nAuthor: {author}\n\n*** START OF THE PROJECT GUTENBERG EBOOK HAMLET ***\n\n{body}\n*** END OF THE PROJECT GUTENBERG EBOOK HAMLET ***\n")
}

fn shorts(seg: &Segmented) -> Vec<&str> {
    seg.works.iter().map(|w| w.short.as_str()).collect()
}

#[test]
fn the_complete_works_get_the_shakespeare_profile_in_both_editions() {
    let modern = Profile::segment_any(MODERN);
    assert_eq!((modern.profile, modern.edition), (Profile::Shakespeare, Edition::Modern));
    assert_eq!(shorts(&modern), ["Sonnets", "Romeo and Juliet", "Venus and Adonis"]);
    let old = Profile::segment_any(EDITION_1994);
    assert_eq!((old.profile, old.edition), (Profile::Shakespeare, Edition::WorldLibrary1994));
    assert_eq!(old.chunks.len(), Profile::Shakespeare.segment(EDITION_1994).chunks.len());
}

#[test]
fn a_single_play_is_found_by_its_title_not_its_own_contents() {
    for text in [with_header("William Shakespeare", PLAY_BODY), PLAY_BODY.to_string()] {
        let seg = Profile::segment_any(&text);
        assert_eq!(seg.profile, Profile::Shakespeare);
        assert_eq!(shorts(&seg), ["Hamlet"]);
        let names: Vec<&str> = seg.speakers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["BARNARDO", "FRANCISCO", "HORATIO", "HAMLET"]);
        let hamlet = seg.chunks.iter().find(|c| c.text.starts_with("A little more"));
        assert_eq!(hamlet.map(|c| (c.kind, c.act, c.scene)), Some((Kind::Text, 1, 2)));
    }
}

/// The Sonnets without a Gutenberg header: the works table names them, and they are numbered.
fn sonnets(count: u32) -> String {
    let body: String = (1..=count)
        .map(|n| format!("                    {n}\n\n  Line one of sonnet {n},\n  and line two.\n\n"))
        .collect();
    format!("\n\nTHE SONNETS\n\n{body}")
}

#[test]
fn the_sonnets_without_a_header_are_shakespeare_when_numbered_like_them() {
    let seg = Profile::segment_any(&sonnets(120));
    assert_eq!((seg.profile, shorts(&seg)), (Profile::Shakespeare, vec!["Sonnets"]));
    assert_eq!(seg.chunks.iter().map(|c| c.scene).max(), Some(120));
    // A few numbered poems under that title could be anyone's.
    assert_eq!(Profile::segment_any(&sonnets(12)).profile, Profile::Generic);
}

#[test]
fn other_texts_get_the_generic_profile() {
    let novel =
        "\n\nCHAPTER I\n\nWe went to see a play.\n\n\nTHE TEMPEST\n\nIt was a dark night.\n\nCHAPTER II\n\nThe end.\n";
    let seg = Profile::segment_any(novel);
    assert_eq!((seg.profile, shorts(&seg)), (Profile::Generic, vec!["CHAPTER I"]));
    // A header naming Shakespeare is not enough when the Shakespeare profile finds no works.
    let not_a_play = with_header("William Shakespeare", "Some notes about the plays.\n");
    assert_eq!(Profile::segment_any(&not_a_play).profile, Profile::Generic);
    // Another author's play with the same layout is not Shakespeare's.
    let other = with_header("Christopher Marlowe", &PLAY_BODY.replace("HAMLET, PRINCE OF DENMARK", "FAUSTUS"));
    assert_eq!(Profile::segment_any(&other).profile, Profile::Generic);
    assert_eq!(Profile::segment_any("").profile, Profile::Generic);
}

#[test]
fn build_any_tokenizes_with_the_chosen_profile() {
    let play = Corpus::build_any(&with_header("William Shakespeare", PLAY_BODY));
    assert_eq!(play.seg.profile, Profile::Shakespeare);
    assert!(play.word_ids.contains_key("kin"));
    let book = Corpus::build_any("Book I\n\nSing, O muse.\n\nBook II\n\nThe dawn came.\n");
    assert_eq!(book.seg.profile, Profile::Generic);
    assert_eq!(book.word_counts(false).iter().sum::<u64>(), 6);
}
