//! Modern-edition layouts that the small fixture doesn't have: a play headed by a longer
//! title than the book's contents lists, a stray `[` before spoken text, a bracketed
//! direction that runs more than four lines, numbered speakers (`1 KEEPER.`), a scene's
//! opening direction that starts at the margin, and a direction set in by one space that
//! doesn't start with a direction word.

use corpus::{segment, Kind, Segmented};

const TEXT: &str = "\
*** START OF THE PROJECT GUTENBERG EBOOK THE COMPLETE WORKS OF WILLIAM SHAKESPEARE ***


                    Contents

    THE TRAGEDY OF ROMEO AND JULIET
    KING RICHARD THE SECOND




THE TRAGEDY OF ROMEO AND JULIET



Contents

ACT I
Scene I. A public place.


Dramatis Personæ

ROMEO, son to Montague.
KING RICHARD THE SECOND, a visitor.



ACT I

SCENE I. A public place.

ROMEO.
[_Reads_.] [_So sweet a kiss the golden sun gives not
    To those fresh morning drops upon the rose,
As thy eye-beams, when their fresh rays have smote
    The night of dew that on my cheeks down flows.
Nor shines the silver moon one half so bright.

 [_During the song they pinch him, and Doctor Caius comes one way and
 steals away a boy in green; and Slender another way takes a boy in
 white; Fenton comes in and steals away Anne Page. A noise of hunting is
 heard within and all the fairies run away. Falstaff pulls off his
 buck’s head, and rises up._]

ROMEO.
Farewell.



THE LIFE AND DEATH OF KING RICHARD THE SECOND



Contents

ACT I
Scene I. London. A Room in the palace.


Dramatis Personæ

KING RICHARD THE SECOND
JOHN OF GAUNT, Duke of Lancaster.



ACT I

SCENE I. London. A Room in the palace.

KING RICHARD.
Old John of Gaunt, time-honoured Lancaster.

SCENE II. A forest.

Sound trumpets. Enter two Keepers with crossbows in their hands,
and Attendants.

1 KEEPER.
Under this thick-grown brake we’ll shroud ourselves.

2 KEEPER.
I’ll stay above the hill.
";

fn texts(seg: &Segmented, work: u16, kind: Kind) -> Vec<&str> {
    seg.chunks.iter().filter(|c| c.work == work && c.kind == kind).map(|c| c.text.as_str()).collect()
}

#[test]
fn longer_play_title_than_the_contents_lists() {
    let seg = segment(TEXT);
    assert!(seg.warnings.is_empty(), "unexpected warnings: {:?}", seg.warnings);
    let titles: Vec<&str> = seg.works.iter().map(|w| w.short.as_str()).collect();
    assert_eq!(titles, ["Romeo and Juliet", "Richard II"]);
    assert_eq!(texts(&seg, 1, Kind::Text)[0], "Old John of Gaunt, time-honoured Lancaster.");
    let romeo = texts(&seg, 0, Kind::Text);
    assert!(!romeo.iter().any(|t| t.contains("Gaunt") || t.contains("LIFE AND DEATH")), "{romeo:?}");
}

#[test]
fn stray_bracket_before_speech_stays_speech() {
    let seg = segment(TEXT);
    let text = texts(&seg, 0, Kind::Text);
    assert_eq!(text.first(), Some(&"_So sweet a kiss the golden sun gives not"));
    assert!(text.contains(&"The night of dew that on my cheeks down flows."));
    assert!(texts(&seg, 0, Kind::Direction).contains(&"_Reads_."));
}

#[test]
fn bracketed_direction_runs_to_its_closing_bracket() {
    let seg = segment(TEXT);
    let directions = texts(&seg, 0, Kind::Direction);
    assert!(directions.contains(&"buck’s head, and rises up._"), "{directions:?}");
    assert!(!texts(&seg, 0, Kind::Text).iter().any(|t| t.contains("buck")));
}

#[test]
fn numbered_speakers_and_an_opening_direction_at_the_margin() {
    let seg = segment(TEXT);
    let speaker_names: Vec<&str> = seg.speakers.iter().filter(|s| s.work == 1).map(|s| s.name.as_str()).collect();
    assert_eq!(speaker_names, ["KING RICHARD", "1 KEEPER", "2 KEEPER"]);
    assert_eq!(
        texts(&seg, 1, Kind::Direction),
        ["Sound trumpets. Enter two Keepers with crossbows in their hands,", "and Attendants."]
    );
    let speech = seg.chunks.iter().filter(|c| c.work == 1 && c.kind == Kind::Text);
    assert!(speech.clone().all(|c| c.speaker.is_some()));
    assert_eq!(speech.count(), 3);
}

/// A Gower-style chorus around a dumb show: the show is set in by one space and starts
/// with "Dumb-show.", not with a direction word.
const DUMB_SHOW: &str = "\
*** START OF THE PROJECT GUTENBERG EBOOK THE COMPLETE WORKS OF WILLIAM SHAKESPEARE ***


                    Contents

    PERICLES, PRINCE OF TYRE




PERICLES, PRINCE OF TYRE



Contents

ACT IV


Dramatis Personæ

GOWER, as Chorus.



ACT IV

SCENE IV.

 Enter Gower.

GOWER.
Like motes and shadows see them move awhile;
Your ears unto your eyes I’ll reconcile.

 Dumb-show. Enter Pericles at one door with all his train; Cleon and
 Dionyza at the other. Then exeunt Cleon and Dionyza.

See how belief may suffer by foul show.
";

#[test]
fn direction_set_in_by_one_space_and_worded_like_one() {
    let seg = segment(DUMB_SHOW);
    assert!(seg.warnings.is_empty(), "unexpected warnings: {:?}", seg.warnings);
    let directions = texts(&seg, 0, Kind::Direction);
    assert!(directions.contains(&"Dionyza at the other. Then exeunt Cleon and Dionyza."), "{directions:?}");
    let speech = texts(&seg, 0, Kind::Text);
    assert_eq!(speech.last(), Some(&"See how belief may suffer by foul show."));
    assert!(!speech.iter().any(|t| t.contains("exeunt")), "{speech:?}");
}

/// A single play's file: only the play's own contents list (acts and scenes), so the play is found by its
/// title and byline instead.
const SINGLE_PLAY: &str = "\
*** START OF THE PROJECT GUTENBERG EBOOK HAMLET ***

THE TRAGEDY OF HAMLET, PRINCE OF DENMARK

by William Shakespeare


Contents

 ACT I
 Scene I. Elsinore. A platform before the Castle


Dramatis Personæ

HAMLET, Prince of Denmark



ACT I

SCENE I. Elsinore. A platform before the Castle.

BARNARDO.
Who’s there?
";

#[test]
fn a_single_play_is_found_by_its_title_not_its_own_contents() {
    let seg = segment(SINGLE_PLAY);
    assert!(seg.warnings.is_empty(), "unexpected warnings: {:?}", seg.warnings);
    let titles: Vec<&str> = seg.works.iter().map(|w| w.short.as_str()).collect();
    assert_eq!(titles, ["Hamlet"]);
    assert_eq!(texts(&seg, 0, Kind::Text), ["Who’s there?"]);
}
