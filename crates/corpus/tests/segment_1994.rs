//! Runs the pipeline on a small file laid out like the 1994 World Library
//! edition (Etext #100), e.g. the MIT OpenCourseWare copy.

use corpus::segment::Edition;
use corpus::{Corpus, Kind, WorkKind};

const FIXTURE: &str = include_str!("fixtures/mini_1994.txt");

fn corpus() -> Corpus {
    Corpus::build(FIXTURE)
}

/// (kind, act, scene, speaker) of the first chunk whose text starts with `prefix`.
fn who(c: &Corpus, prefix: &str) -> (Kind, u8, u32, Option<String>) {
    let ch = c
        .seg
        .chunks
        .iter()
        .find(|ch| ch.text.starts_with(prefix))
        .unwrap_or_else(|| panic!("no chunk starts with {prefix:?}"));
    (ch.kind, ch.act, ch.scene, ch.speaker.map(|s| c.seg.speakers[s as usize].name.clone()))
}

#[test]
fn detects_edition_and_works() {
    let c = corpus();
    assert_eq!(c.seg.edition, Edition::WorldLibrary1994);
    assert!(c.seg.warnings.is_empty(), "unexpected warnings: {:?}", c.seg.warnings);
    let works: Vec<_> = c.seg.works.iter().map(|w| (w.short.as_str(), w.kind)).collect();
    assert_eq!(
        works,
        vec![
            ("Sonnets", WorkKind::Sonnets),
            ("All's Well That Ends Well", WorkKind::Play),
            ("A Lover's Complaint", WorkKind::Poem),
        ]
    );
}

#[test]
fn notices_header_and_footer_are_never_counted() {
    let c = corpus();
    for w in ["zebrafish", "notice", "etext", "header"] {
        assert!(!c.word_ids.contains_key(w), "{w} should not be in the vocabulary");
    }
    // The byline is a heading: tokenized, but never counted.
    let william = c.word_ids["william"] as usize;
    assert_eq!(c.word_counts(true)[william], 0);
}

#[test]
fn year_title_byline_are_headings() {
    let c = corpus();
    assert_eq!(who(&c, "1603").0, Kind::Heading);
    assert_eq!(who(&c, "ALLS WELL").0, Kind::Heading);
    assert_eq!(who(&c, "by William Shakespeare").0, Kind::Heading);
}

#[test]
fn sonnets_are_numbered() {
    let c = corpus();
    assert_eq!(who(&c, "Pity the world"), (Kind::Text, 0, 2, None));
}

#[test]
fn front_matter_and_locations() {
    let c = corpus();
    assert_eq!(who(&c, "A WIDOW OF FLORENCE").0, Kind::FrontMatter);
    assert_eq!(who(&c, "SCENE:").0, Kind::FrontMatter);
    assert_eq!(who(&c, "Rousillon. The COUNT'S palace"), (Kind::Heading, 1, 1, None));
    assert_eq!(who(&c, "Paris. The KING'S palace"), (Kind::Heading, 2, 1, None), "ACT Il. typo");
}

#[test]
fn inline_speakers_and_continuations() {
    let c = corpus();
    assert_eq!(who(&c, "In delivering"), (Kind::Text, 1, 1, Some("COUNTESS".into())));
    assert_eq!(who(&c, "ward, evermore"), (Kind::Text, 1, 1, Some("BERTRAM".into())));
    assert_eq!(who(&c, "Pardon, my lord"), (Kind::Text, 1, 1, Some("LAFEU".into())));
    assert_eq!(who(&c, "Ay."), (Kind::Text, 1, 1, Some("HELENA".into())));
}

#[test]
fn abbreviated_speakers_need_two_appearances() {
    let c = corpus();
    assert_eq!(who(&c, "My tables!"), (Kind::Text, 1, 1, Some("Ham".into())));
    assert_eq!(who(&c, "That one may smile"), (Kind::Text, 1, 1, Some("Ham".into())));
}

#[test]
fn stage_directions_in_all_their_forms() {
    let c = corpus();
    let dir = |p: &str| who(&c, p).0;
    assert_eq!(dir("Enter BERTRAM"), Kind::Direction, "scene opening, column 0");
    assert_eq!(dir("Kneeling"), Kind::Direction, "bracketed");
    assert_eq!(dir("Exit"), Kind::Direction, "right-aligned after speech");
    assert_eq!(dir("Enter PAROLLES"), Kind::Direction, "deeply indented");
    assert_eq!(dir("Exeunt"), Kind::Direction, "at continuation indent, after a blank-free speech");
    assert_eq!(dir("Flourish of cornets"), Kind::Direction);
    assert_eq!(dir("He kneels."), Kind::Direction, "right-aligned, pronoun start");
    assert_eq!(dir("CLOWN sings"), Kind::Direction);
    assert_eq!(dir("A dance"), Kind::Direction);
    assert_eq!(who(&c, "Exeunt").0, Kind::Direction);
    assert!(c.seg.chunks.iter().filter(|ch| ch.text == "Exeunt").all(|ch| ch.kind == Kind::Direction));
    assert_eq!(who(&c, "Do not throw from you."), (Kind::Text, 2, 1, Some("KING".into())));
}

#[test]
fn songs_stay_spoken_text() {
    let c = corpus();
    assert_eq!(who(&c, "For I the ballad").0, Kind::Text);
    assert_eq!(who(&c, "Which men full true").0, Kind::Text);
}

#[test]
fn epilogue_heading_and_speech() {
    let c = corpus();
    assert_eq!(who(&c, "EPILOGUE.").0, Kind::Heading);
    assert_eq!(who(&c, "The king's a beggar"), (Kind::Text, 2, 0, Some("KING".into())));
    assert_eq!(who(&c, "Exeunt omnes").0, Kind::Direction);
}

#[test]
fn single_hyphen_dashes_split_but_compounds_stay() {
    let c = corpus();
    assert!(c.word_ids.contains_key("pity"));
    assert!(c.word_ids.contains_key("they"));
    assert!(!c.word_ids.contains_key("pity-they"));
    assert!(c.word_ids.contains_key("'tis"));
    assert!(c.word_ids.contains_key("o'er"));
}

#[test]
fn directions_have_no_speaker() {
    let c = corpus();
    assert!(c.seg.chunks.iter().filter(|ch| ch.kind == Kind::Direction).all(|ch| ch.speaker.is_none()));
}

#[test]
fn chunks_point_into_their_lines() {
    let c = corpus();
    for ch in &c.seg.chunks {
        let line = &c.seg.lines[ch.line as usize];
        let start = ch.start as usize;
        assert_eq!(&line[start..start + ch.text.len()], ch.text, "line {}", ch.line);
    }
}

#[test]
fn corpus_bin_round_trips() {
    let c = corpus();
    let bytes = c.to_bytes();
    let back = Corpus::from_bytes(&bytes).expect("decode");
    assert_eq!(back.vocab, c.vocab);
    assert_eq!(back.tokens, c.tokens);
    assert_eq!(back.token_chunk, c.token_chunk);
    assert_eq!(back.seg.lines, c.seg.lines);
    assert_eq!(back.seg.edition, c.seg.edition);
    assert_eq!(back.seg.works.len(), c.seg.works.len());
    for (a, b) in back.seg.works.iter().zip(&c.seg.works) {
        assert_eq!((&a.title, &a.short, a.genre, a.year, a.kind), (&b.title, &b.short, b.genre, b.year, b.kind));
        assert_eq!((a.first_line, a.body_line, a.end_line), (b.first_line, b.body_line, b.end_line));
    }
    let names = |c: &Corpus| c.seg.speakers.iter().map(|s| (s.work, s.name.clone())).collect::<Vec<_>>();
    assert_eq!(names(&back), names(&c));
    for (a, b) in back.seg.chunks.iter().zip(&c.seg.chunks) {
        assert_eq!(
            (a.work, a.act, a.scene, a.speaker, a.kind, a.line, a.start),
            (b.work, b.act, b.scene, b.speaker, b.kind, b.line, b.start)
        );
        assert_eq!(a.text, b.text);
    }
    // Corrupt files fail cleanly.
    assert!(Corpus::from_bytes(&bytes[..bytes.len() / 2]).is_err());
    assert!(Corpus::from_bytes(b"not a corpus").is_err());
}
