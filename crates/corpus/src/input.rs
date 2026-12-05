//! Checks a text a user provides before it is segmented and indexed.
//!
//! An uploaded file is untrusted. [`clean_text`] accepts only plain UTF-8 text of a bounded size:
//! - at most [`MAX_BYTES`], checked before anything else is read;
//! - valid UTF-8, with no control characters but tab, form feed and line breaks (a binary file,
//!   an executable or an archive renamed `.txt` fails here);
//! - lines of at most [`MAX_LINE_CHARS`] characters, and no more than [`MAX_COMBINING_RUN`]
//!   combining marks in a row ("Zalgo" text).
//!
//! It removes a byte order mark, zero-width characters and bidirectional controls (which could
//! hide or reorder text without showing it) and turns `\r\n` and a lone `\r` into `\n`.
//!
//! [`build_checked`] then builds the corpus and checks its size before the index and trie are
//! built from it: word count, distinct words and the vocabulary's total length. Words longer than
//! [`MAX_WORD_CHARS`] (a mangled URL, a run of letters) are skipped, with a warning, rather than
//! refusing the whole text.

use thiserror::Error;

use crate::ids::to_u32;
use crate::Corpus;

/// Largest file accepted, in bytes (15 MB; the complete works of Shakespeare are about 5.5 MB).
pub const MAX_BYTES: usize = 15 * 1024 * 1024;
/// Longest line, in characters.
pub const MAX_LINE_CHARS: usize = 100_000;
/// Most combining marks in a row.
pub const MAX_COMBINING_RUN: usize = 8;
/// Most words (tokens) in the text.
pub const MAX_TOKENS: usize = 4_000_000;
/// Most distinct words.
pub const MAX_WORDS: usize = 200_000;
/// Longest word kept, in characters (the trie is as deep as the longest word); longer ones are skipped.
pub const MAX_WORD_CHARS: usize = 100;
/// Most characters in all distinct words together (bounds the size of the trie).
pub const MAX_VOCAB_CHARS: usize = 1_000_000;

/// Why a text was refused. The messages are shown to the user as they are.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum InputError {
    #[error("The file is {bytes} bytes; the limit is {max} bytes (15 MB).")]
    TooLarge { bytes: usize, max: usize },
    #[error("The file is not UTF-8 text (invalid data at byte {at}).")]
    NotUtf8 { at: usize },
    #[error("Line {line} contains the control character U+{code:04X}: this is not a plain text file.")]
    ControlChar { line: usize, code: u32 },
    #[error("Line {line} is longer than {max} characters.")]
    LineTooLong { line: usize, max: usize },
    #[error("Line {line} has more than {max} combining marks in a row.")]
    CombiningMarks { line: usize, max: usize },
    #[error("The text has no words to count.")]
    NoWords,
    #[error("The text has more than {max} words.")]
    TooManyTokens { max: usize },
    #[error("The text has more than {max} different words.")]
    TooManyWords { max: usize },
    #[error("The text's different words have more than {max} characters in all.")]
    VocabTooLarge { max: usize },
}

/// Checks `bytes` as plain text and returns it cleaned (see the module docs).
pub fn clean_text(bytes: &[u8]) -> Result<String, InputError> {
    if bytes.len() > MAX_BYTES {
        return Err(InputError::TooLarge { bytes: bytes.len(), max: MAX_BYTES });
    }
    let text = std::str::from_utf8(bytes).map_err(|e| InputError::NotUtf8 { at: e.valid_up_to() })?;
    let mut cleaner = Cleaner { out: String::with_capacity(text.len()), line: 1, ..Cleaner::default() };
    for c in text.chars() {
        cleaner.add(c)?;
    }
    Ok(cleaner.out)
}

/// Checks and cleans `bytes`, then builds the corpus with the profile that fits it and checks its size.
pub fn build_checked(bytes: &[u8]) -> Result<Corpus, InputError> {
    let corpus = without_long_words(Corpus::build_any(&clean_text(bytes)?));
    check_counts(&corpus)?;
    check_vocab(&corpus.vocab)?;
    Ok(corpus)
}

/// The text has counted words, and not too many.
fn check_counts(corpus: &Corpus) -> Result<(), InputError> {
    if corpus.tokens.len() > MAX_TOKENS {
        return Err(InputError::TooManyTokens { max: MAX_TOKENS });
    }
    if corpus.word_counts(false).iter().all(|&n| n == 0) {
        return Err(InputError::NoWords);
    }
    Ok(())
}

/// The vocabulary is small enough for the trie.
fn check_vocab(vocab: &[String]) -> Result<(), InputError> {
    if vocab.len() > MAX_WORDS {
        return Err(InputError::TooManyWords { max: MAX_WORDS });
    }
    if vocab.iter().map(|w| w.chars().count()).sum::<usize>() > MAX_VOCAB_CHARS {
        return Err(InputError::VocabTooLarge { max: MAX_VOCAB_CHARS });
    }
    Ok(())
}

/// `corpus` without the words longer than [`MAX_WORD_CHARS`]: they leave the vocabulary and the
/// token stream (their text stays in the lines), and a warning says how many were skipped.
fn without_long_words(corpus: Corpus) -> Corpus {
    let Corpus { mut seg, vocab, tokens, token_chunk, .. } = corpus;
    let keep: Vec<bool> = vocab.iter().map(|w| w.chars().count() <= MAX_WORD_CHARS).collect();
    seg.warnings.extend(skipped_warning(keep.iter().filter(|&&k| !k).count()));
    let (kept, new_id) = renumber(vocab, &keep);
    let (tokens, token_chunk) = tokens
        .into_iter()
        .zip(token_chunk)
        .filter(|&(w, _)| keep[w as usize])
        .map(|(w, chunk)| (new_id[w as usize], chunk))
        .unzip();
    let word_ids = kept.iter().enumerate().map(|(i, w)| (w.clone(), to_u32(i))).collect();
    Corpus { seg, vocab: kept, word_ids, tokens, token_chunk }
}

/// The warning for `skipped` overlong words, if any.
fn skipped_warning(skipped: usize) -> Option<String> {
    let what = if skipped == 1 { "word was" } else { "words were" };
    (skipped > 0).then(|| format!("{skipped} {what} longer than {MAX_WORD_CHARS} characters and skipped."))
}

/// The words of `vocab` to `keep`, and each old id's new id (its place among the kept words).
fn renumber(vocab: Vec<String>, keep: &[bool]) -> (Vec<String>, Vec<u32>) {
    let mut new_id = Vec::with_capacity(vocab.len());
    let mut kept = Vec::new();
    for (word, &k) in vocab.into_iter().zip(keep) {
        new_id.push(to_u32(kept.len()));
        if k {
            kept.push(word);
        }
    }
    (kept, new_id)
}

/// Builds the cleaned text one character at a time.
#[derive(Default)]
struct Cleaner {
    out: String,
    /// Current line (from 1), its length in characters, and the combining marks just read.
    line: usize,
    line_chars: usize,
    marks: usize,
    /// The last character was `\r`, so a `\n` now ends the same line.
    after_cr: bool,
}

impl Cleaner {
    fn add(&mut self, c: char) -> Result<(), InputError> {
        match c {
            '\n' | '\r' => self.newline(c),
            c if invisible(c) => {}
            c if c.is_control() && c != '\t' && c != '\u{c}' => {
                return Err(InputError::ControlChar { line: self.line, code: u32::from(c) })
            }
            c => self.push(c)?,
        }
        Ok(())
    }

    fn newline(&mut self, c: char) {
        let crlf = c == '\n' && self.after_cr;
        self.after_cr = c == '\r';
        if !crlf {
            self.out.push('\n');
            self.line += 1;
            self.line_chars = 0;
            self.marks = 0;
        }
    }

    fn push(&mut self, c: char) -> Result<(), InputError> {
        self.after_cr = false;
        self.line_chars += 1;
        if self.line_chars > MAX_LINE_CHARS {
            return Err(InputError::LineTooLong { line: self.line, max: MAX_LINE_CHARS });
        }
        self.marks = if combining(c) { self.marks + 1 } else { 0 };
        if self.marks > MAX_COMBINING_RUN {
            return Err(InputError::CombiningMarks { line: self.line, max: MAX_COMBINING_RUN });
        }
        self.out.push(c);
        Ok(())
    }
}

/// Characters that take no space: byte order mark, zero-width space and joiners, word joiner,
/// invisible operators, soft hyphen, and the bidirectional marks, embeddings, overrides and isolates.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{feff}' | '\u{ad}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{061c}'
            | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// Combining diacritical marks (the blocks "Zalgo" text stacks).
fn combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks_become_newlines() {
        assert_eq!(clean_text(b"a\r\nb\rc\n\r\nd"), Ok("a\nb\nc\n\nd".to_string()));
    }

    #[test]
    fn invisible_characters_are_removed() {
        let text = "\u{feff}lo\u{200b}ve \u{202e}evil\u{202c} soft\u{ad}ly";
        assert_eq!(clean_text(text.as_bytes()), Ok("love evil softly".to_string()));
    }

    #[test]
    fn tab_and_form_feed_are_kept() {
        assert_eq!(clean_text(b"a\tb\x0cc"), Ok("a\tb\x0cc".to_string()));
    }

    #[test]
    fn control_characters_are_refused_with_their_line() {
        assert_eq!(clean_text(b"ok\nok\nbad\x07"), Err(InputError::ControlChar { line: 3, code: 7 }));
        assert_eq!(clean_text("x\u{85}".as_bytes()), Err(InputError::ControlChar { line: 1, code: 0x85 }));
        assert_eq!(clean_text(b"\x7f"), Err(InputError::ControlChar { line: 1, code: 0x7f }));
    }

    #[test]
    fn combining_marks_are_limited_per_run() {
        let ok = format!("e{}", "\u{301}".repeat(MAX_COMBINING_RUN));
        assert!(clean_text(ok.as_bytes()).is_ok());
        let zalgo = format!("a\ne{}", "\u{301}".repeat(MAX_COMBINING_RUN + 1));
        assert_eq!(clean_text(zalgo.as_bytes()), Err(InputError::CombiningMarks { line: 2, max: MAX_COMBINING_RUN }));
    }

    #[test]
    fn skipped_words_are_counted_in_the_warning() {
        assert_eq!(skipped_warning(0), None);
        assert_eq!(
            skipped_warning(2),
            Some(format!("2 words were longer than {MAX_WORD_CHARS} characters and skipped."))
        );
    }

    #[test]
    fn vocabulary_limits() {
        assert_eq!(check_vocab(&["a".repeat(MAX_WORD_CHARS)]), Ok(()));
        let many: Vec<String> = (0..=MAX_WORDS).map(|i| i.to_string()).collect();
        assert_eq!(check_vocab(&many), Err(InputError::TooManyWords { max: MAX_WORDS }));
        let long: Vec<String> = (0..MAX_VOCAB_CHARS / 50 + 1).map(|i| format!("{i:0>50}")).collect();
        assert_eq!(check_vocab(&long), Err(InputError::VocabTooLarge { max: MAX_VOCAB_CHARS }));
    }
}
