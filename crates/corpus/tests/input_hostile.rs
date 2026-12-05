//! Files a user could upload that are not plain text, or are text built to exhaust the app:
//! `build_checked` refuses each with a clear error, or accepts it as harmless text.

use corpus::input::{
    build_checked, clean_text, InputError, MAX_BYTES, MAX_LINE_CHARS, MAX_TOKENS, MAX_VOCAB_CHARS, MAX_WORDS,
    MAX_WORD_CHARS,
};
use corpus::{Corpus, Kind};

fn build(text: &str) -> Corpus {
    build_checked(text.as_bytes()).expect("the text is accepted")
}

/// `n` distinct words of letters only ("a", "b", …, "z", "ba", …), `width` letters at least.
fn distinct_words(n: usize, width: usize) -> String {
    let word = |mut i: usize| {
        let mut w = Vec::new();
        while w.len() < width || i > 0 {
            w.push(b'a' + u8::try_from(i % 26).expect("below 26"));
            i /= 26;
        }
        String::from_utf8(w).expect("ASCII letters")
    };
    (0..n).map(|i| word(i) + if i % 10 == 9 { "\n" } else { " " }).collect()
}

#[test]
fn binary_files_renamed_txt_are_refused() {
    // Windows executable, PNG, PDF (binary marker line), ZIP / .docx, UTF-16 text.
    let exe = b"MZ\x90\x00\x03\x00\x00\x00\x04\x00\x00\x00\xff\xff\x00\x00This program cannot be run in DOS mode.";
    assert_eq!(build_checked(exe).err(), Some(InputError::NotUtf8 { at: 2 }));
    assert_eq!(build_checked(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").err(), Some(InputError::NotUtf8 { at: 0 }));
    assert_eq!(build_checked(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj").err(), Some(InputError::NotUtf8 { at: 10 }));
    let zip = b"PK\x03\x04\x14\x00\x06\x00word/document.xml";
    assert_eq!(build_checked(zip).err(), Some(InputError::ControlChar { line: 1, code: 3 }));
    assert_eq!(build_checked(b"\xff\xfeh\x00i\x00").err(), Some(InputError::NotUtf8 { at: 0 }));
}

#[test]
fn text_with_a_nul_byte_is_refused() {
    assert_eq!(
        build_checked(b"Chapter 1\n\nIt was a dark\x00 night.").err(),
        Some(InputError::ControlChar { line: 3, code: 0 })
    );
}

#[test]
fn the_size_is_checked_before_the_content() {
    let huge = vec![0xff_u8; MAX_BYTES + 1];
    assert_eq!(build_checked(&huge).err(), Some(InputError::TooLarge { bytes: MAX_BYTES + 1, max: MAX_BYTES }));
    let lines: Vec<u8> = (0..MAX_BYTES).map(|i| if i % 100 == 99 { b'\n' } else { b' ' }).collect();
    assert!(clean_text(&lines).is_ok());
}

#[test]
fn a_line_may_be_long_but_not_endless() {
    assert!(clean_text("x".repeat(MAX_LINE_CHARS).as_bytes()).is_ok());
    let long = format!("one\ntwo\n{}", "é".repeat(MAX_LINE_CHARS + 1));
    assert_eq!(build_checked(long.as_bytes()).err(), Some(InputError::LineTooLong { line: 3, max: MAX_LINE_CHARS }));
}

#[test]
fn markup_is_kept_as_plain_text() {
    let text = "<script>alert('x')</script> and <img src=x onerror=alert(1)> love";
    let corpus = build(text);
    assert!(corpus.seg.chunks.iter().any(|c| c.text.contains("<script>alert('x')</script>")));
    assert!(["script", "img", "onerror", "love"].iter().all(|w| corpus.word_ids.contains_key(*w)));
}

#[test]
fn hidden_characters_do_not_change_the_words() {
    let corpus = build("lo\u{200b}ve evil\u{202e}doog\u{202c} \u{feff}gentle\u{2066}man\u{2069}");
    let mut words = corpus.vocab.clone();
    words.sort();
    assert_eq!(words, ["evildoog", "gentleman", "love"]);
}

#[test]
fn old_mac_line_endings_split_lines_and_sections() {
    let text = "CHAPTER I\r\rIt was a dark night.\r\rCHAPTER II\r\rThe rain fell.\r";
    let corpus = build(text);
    let headings: Vec<(u32, &str)> =
        corpus.seg.chunks.iter().filter(|c| c.kind == Kind::Heading).map(|c| (c.scene, c.text.as_str())).collect();
    assert_eq!(headings, [(1, "CHAPTER I"), (2, "CHAPTER II")]);
}

#[test]
fn a_text_with_nothing_to_count_is_refused() {
    for text in ["", "   \n\n\t", "1234 -- ... !!!", "\u{200b}\u{feff}"] {
        assert_eq!(build_checked(text.as_bytes()).err(), Some(InputError::NoWords), "{text:?}");
    }
}

#[test]
fn too_many_words_are_refused() {
    let words = "a a a a a a a a a a\n".repeat(MAX_TOKENS / 10) + "a";
    assert_eq!(build_checked(words.as_bytes()).err(), Some(InputError::TooManyTokens { max: MAX_TOKENS }));
}

#[test]
fn too_many_distinct_words_are_refused() {
    let text = distinct_words(MAX_WORDS + 1, 1);
    assert_eq!(build_checked(text.as_bytes()).err(), Some(InputError::TooManyWords { max: MAX_WORDS }));
    assert!(build_checked(distinct_words(1000, 1).as_bytes()).is_ok());
}

#[test]
fn overlong_words_are_skipped_with_a_warning() {
    let long = "ab".repeat(MAX_WORD_CHARS / 2 + 1);
    let text = format!(
        "A word: {long}.
And {long} love {}
love",
        "x".repeat(MAX_WORD_CHARS)
    );
    let corpus = build(&text);
    let mut words: Vec<(&str, usize)> = corpus.vocab.iter().map(|w| (w.as_str(), w.chars().count())).collect();
    words.sort();
    assert_eq!(words, [("a", 1), ("and", 3), ("love", 4), ("word", 4), (&*"x".repeat(MAX_WORD_CHARS), MAX_WORD_CHARS)]);
    let love = corpus.word_ids["love"];
    assert_eq!(corpus.tokens.iter().filter(|&&w| w == love).count(), 2);
    assert_eq!(corpus.tokens.len(), corpus.token_chunk.len());
    assert!(corpus.tokens.iter().all(|&w| (w as usize) < corpus.vocab.len()));
    assert!(corpus.seg.warnings.contains(&format!("1 word was longer than {MAX_WORD_CHARS} characters and skipped.")));
    assert!(corpus.seg.chunks.iter().any(|c| c.text.contains(&long)), "the line keeps its text");
}

#[test]
fn a_text_of_only_overlong_words_has_nothing_to_count() {
    let text = format!("{} {}", "a".repeat(MAX_WORD_CHARS + 1), "b".repeat(MAX_WORD_CHARS + 5));
    assert_eq!(build_checked(text.as_bytes()).err(), Some(InputError::NoWords));
}

#[test]
fn a_huge_vocabulary_is_refused() {
    let text = distinct_words(MAX_VOCAB_CHARS / 40 + 1, 40);
    assert_eq!(build_checked(text.as_bytes()).err(), Some(InputError::VocabTooLarge { max: MAX_VOCAB_CHARS }));
}

#[test]
fn errors_read_as_sentences() {
    let err = InputError::ControlChar { line: 12, code: 0 };
    assert_eq!(err.to_string(), "Line 12 contains the control character U+0000: this is not a plain text file.");
    assert_eq!(InputError::NoWords.to_string(), "The text has no words to count.");
}
