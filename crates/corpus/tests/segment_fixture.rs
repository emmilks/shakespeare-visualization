//! Runs the whole pipeline on a small hand-made file laid out like eBook #100.

use corpus::{Corpus, Genre, Kind, WorkKind};

const FIXTURE: &str = include_str!("fixtures/mini_pg100.txt");

fn corpus() -> Corpus {
    Corpus::build(FIXTURE)
}

fn chunk_texts(c: &Corpus, kind: Kind) -> Vec<String> {
    c.seg.chunks.iter().filter(|ch| ch.kind == kind).map(|ch| ch.text.clone()).collect()
}

#[test]
fn finds_all_works_with_metadata() {
    let c = corpus();
    assert!(c.seg.warnings.is_empty(), "unexpected warnings: {:?}", c.seg.warnings);
    let works: Vec<_> = c.seg.works.iter().map(|w| (w.short.as_str(), w.kind, w.genre)).collect();
    assert_eq!(
        works,
        vec![
            ("Sonnets", WorkKind::Sonnets, Genre::Poetry),
            ("Romeo and Juliet", WorkKind::Play, Genre::Tragedy),
            ("Venus and Adonis", WorkKind::Poem, Genre::Poetry),
        ]
    );
}

#[test]
fn boilerplate_is_excluded() {
    let c = corpus();
    for w in ["gutenberg", "license", "ebook", "anywhere"] {
        assert!(!c.word_ids.contains_key(w), "{w} should not be in the vocabulary");
    }
}

#[test]
fn sonnet_numbers_are_headings_and_sections() {
    let c = corpus();
    let line = c.seg.chunks.iter().find(|ch| ch.text.starts_with("When forty winters")).unwrap();
    assert_eq!((line.kind, line.scene), (Kind::Text, 2));
}

#[test]
fn play_front_matter_is_not_counted() {
    let c = corpus();
    let fm = chunk_texts(&c, Kind::FrontMatter);
    assert!(fm.iter().any(|t| t == "Dramatis Personæ"));
    assert!(fm.iter().any(|t| t.starts_with("ESCALUS")));
    assert!(fm.iter().any(|t| t.starts_with("SCENE. During")));
    let counts = c.word_counts(true);
    assert_eq!(counts[c.word_ids["escalus"] as usize], 0);
}

#[test]
fn speakers_are_detected() {
    let c = corpus();
    let names: Vec<_> = c.seg.speakers.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["CHORUS", "SAMPSON", "GREGORY", "ROMEO", "CAPULET", "SERVANT"]);
}

#[test]
fn stage_directions_are_detected() {
    let c = corpus();
    let dirs = chunk_texts(&c, Kind::Direction);
    assert_eq!(
        dirs,
        vec![
            "Enter Chorus.",
            "_Exit._",
            "Enter Sampson and Gregory armed with swords and bucklers.",
            "_Aside._",
            "Exeunt.",
            "Enter Capulet, Paris and Servant,",
            "with others following.",
            "_Exeunt Capulet and",
            "Paris._",
        ]
    );
}

#[test]
fn speech_is_attributed_with_act_and_scene() {
    let c = corpus();
    let who = |prefix: &str| {
        let ch = c.seg.chunks.iter().find(|ch| ch.text.starts_with(prefix)).unwrap();
        let speaker = ch.speaker.map(|s| c.seg.speakers[s as usize].name.clone());
        (ch.kind, ch.act, ch.scene, speaker)
    };
    assert_eq!(who("Two households"), (Kind::Text, 0, 0, Some("CHORUS".into())));
    assert_eq!(who("’Tis self-love"), (Kind::Text, 1, 1, Some("ROMEO".into())));
    assert_eq!(who("Is this the"), (Kind::Text, 1, 1, Some("ROMEO".into())));
    assert_eq!(who("But Montague"), (Kind::Text, 1, 2, Some("CAPULET".into())));
    // Old-style "NAME. speech" on one line.
    assert_eq!(who("Find them out"), (Kind::Text, 1, 2, Some("SERVANT".into())));
    assert!(c.seg.review.unattributed_text.is_empty());
}

#[test]
fn toggle_changes_counts() {
    let c = corpus();
    let enter = c.word_ids["enter"] as usize;
    assert_eq!(c.word_counts(false)[enter], 0);
    assert_eq!(c.word_counts(true)[enter], 3);
    let romeo = c.word_ids["romeo"] as usize;
    assert_eq!(c.word_counts(false)[romeo], 0, "speaker name only, plus a heading");
    assert_eq!(c.word_counts(true)[romeo], 1);
}

#[test]
fn tricky_words_survive_the_pipeline() {
    let c = corpus();
    for w in ["'tis", "self-love", "o'er-leap", "th'", "beauty's", "ta'en", "purple-colour'd", "we'll"] {
        assert!(c.word_ids.contains_key(w), "missing {w}");
    }
    assert!(!c.word_ids.contains_key("o'er-leap--th'"));
}

#[test]
fn poem_dedication_in_capitals_is_a_heading() {
    let c = corpus();
    let ded = c.seg.chunks.iter().find(|ch| ch.text.starts_with("TO THE RIGHT")).unwrap();
    assert_eq!(ded.kind, Kind::Heading);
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
