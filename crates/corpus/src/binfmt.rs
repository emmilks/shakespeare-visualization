//! `corpus.bin`: the segmented, tokenized corpus in a compact binary form for
//! the browser, encoded with [postcard](https://docs.rs/postcard) (serde; integers
//! wider than a byte are varints, enums are their variant index).
//!
//! Layout: the magic string `SHAKESPEARE-CORPUS`, then postcard's encoding of the
//! format version and a [`Stored`] record:
//! ```text
//! edition, line_offset
//! line count, then the lines joined with '\n' as one string
//! works      (title, short, genre, year, kind, author, translator, first_line, body_line, end_line)
//! speakers   (work, name)
//! chunks     (work, act, scene, speaker, kind, line delta from the previous
//!             chunk, start, byte length, token count)
//! vocab      words
//! tokens     word ids
//! profile    the text profile that segmented it
//! ```
//! Chunk text is not stored separately: it is the slice `start..start+length` of its
//! line. The variant order of `Profile`, `Edition`, `Genre`, `WorkKind` and `Kind` is part of
//! the format; bump [`VERSION`] when it or a record changes. Everything derived
//! (postings, trie, counts) is rebuilt on load by [`crate::Index`].

use serde::{Deserialize, Serialize};

use crate::corpus::Corpus;
use crate::ids::{to_u16, to_u32};
use crate::profile::Profile;
use crate::segment::{Chunk, Edition, Kind, Review, Segmented, Speaker, Work};
use crate::tokenize::tokenize_spans;
use crate::works::{Genre, WorkKind};

const MAGIC: &[u8] = b"SHAKESPEARE-CORPUS";
const VERSION: u32 = 6;

/// Why `corpus.bin` couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormatError {
    /// The file doesn't start with the magic string.
    #[error("not a corpus.bin file (bad magic)")]
    NotCorpusBin,
    /// Written by another version of this format.
    #[error("corpus.bin version {0}, expected {expected}; rerun `cargo run -p ingest`", expected = VERSION)]
    Version(u32),
    /// postcard couldn't decode the records (truncated, bad UTF-8, an unknown enum value, a number too large).
    #[error("corpus.bin: {0}")]
    Decode(#[from] postcard::Error),
    #[error("corpus.bin: expected {expected} lines, found {found}")]
    LineCount { expected: usize, found: usize },
    #[error("corpus.bin: token refers to an unknown word")]
    UnknownWord,
    #[error("corpus.bin: unexpected trailing bytes")]
    TrailingBytes,
    #[error("corpus.bin: chunk token counts do not match the token list")]
    ChunkTokenCounts,
    #[error("corpus.bin: chunk line out of range")]
    ChunkLine,
    #[error("corpus.bin: chunk offset out of range")]
    ChunkOffset,
    /// The text contains a word the stored vocabulary lacks.
    #[error("corpus.bin: word {0:?} missing from vocabulary")]
    MissingWord(String),
    /// The stored tokens differ from re-tokenizing the text, at this word.
    #[error("corpus.bin does not match this tokenizer (at {0:?}); rerun `cargo run -p ingest`")]
    TokenizerMismatch(String),
    #[error("corpus.bin: token count does not match the text")]
    TokenCount,
}

type Result<T> = std::result::Result<T, FormatError>;

/// Everything `corpus.bin` stores after the magic string and version. Strings borrow from the file.
#[derive(Debug, Serialize, Deserialize)]
struct Stored<'a> {
    edition: Edition,
    line_offset: u32,
    line_count: u32,
    lines: &'a str,
    #[serde(borrow)]
    works: Vec<StoredWork<'a>>,
    #[serde(borrow)]
    speakers: Vec<StoredSpeaker<'a>>,
    chunks: Vec<StoredChunk>,
    #[serde(borrow)]
    vocab: Vec<&'a str>,
    tokens: Vec<u32>,
    profile: Profile,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredWork<'a> {
    title: &'a str,
    short: &'a str,
    genre: Genre,
    year: Option<u16>,
    kind: WorkKind,
    author: Option<&'a str>,
    translator: Option<&'a str>,
    first_line: u32,
    body_line: u32,
    end_line: u32,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredSpeaker<'a> {
    work: u16,
    name: &'a str,
}

/// A chunk without its text, plus its text's byte length and its token count.
#[derive(Debug, Serialize, Deserialize)]
struct StoredChunk {
    work: u16,
    act: u8,
    scene: u32,
    speaker: Option<u32>,
    kind: Kind,
    line_delta: u32,
    start: u32,
    len: u32,
    tokens: u32,
}

impl Corpus {
    pub fn to_bytes(&self) -> Vec<u8> {
        let seg = &self.seg;
        let lines = seg.lines.join("\n");
        // Tokens per chunk, so the token -> chunk map can be rebuilt.
        let mut per_chunk = vec![0u32; seg.chunks.len()];
        for &c in &self.token_chunk {
            per_chunk[c as usize] += 1;
        }
        let mut prev_line = 0;
        let chunks = seg.chunks.iter().zip(per_chunk).map(|(ch, tokens)| {
            let line_delta = ch.line - prev_line;
            prev_line = ch.line;
            let (work, act, scene, speaker, kind, start) = (ch.work, ch.act, ch.scene, ch.speaker, ch.kind, ch.start);
            StoredChunk { work, act, scene, speaker, kind, line_delta, start, len: to_u32(ch.text.len()), tokens }
        });
        let stored = Stored {
            edition: seg.edition,
            line_offset: seg.line_offset,
            line_count: to_u32(seg.lines.len()),
            lines: &lines,
            works: seg.works.iter().map(StoredWork::from).collect(),
            speakers: seg.speakers.iter().map(|sp| StoredSpeaker { work: sp.work, name: &sp.name }).collect(),
            chunks: chunks.collect(),
            vocab: self.vocab.iter().map(String::as_str).collect(),
            tokens: self.tokens.clone(),
            profile: seg.profile,
        };
        postcard::to_extend(&(VERSION, &stored), MAGIC.to_vec())
            .expect("plain structs, lists and strings always encode into a Vec")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Corpus> {
        let corpus = Stored::decode(bytes)?.into_corpus()?;
        corpus.check_tokens()?;
        Ok(corpus)
    }

    /// Re-tokenizing each chunk must give back the stored tokens. Cheap insurance
    /// that the file and the tokenizer agree.
    fn check_tokens(&self) -> Result<()> {
        let spans = self.seg.chunks.iter().flat_map(|chunk| tokenize_spans(&chunk.text));
        let mut stored = self.tokens.iter();
        for span in spans {
            self.check_token(span.word, stored.next())?;
        }
        stored.next().map_or(Ok(()), |_| Err(FormatError::TokenCount))
    }

    /// The next word of the text must be in the vocabulary and be the `stored` token.
    fn check_token(&self, word: String, stored: Option<&u32>) -> Result<()> {
        match self.word_ids.get(&word) {
            None => Err(FormatError::MissingWord(word)),
            Some(id) if stored != Some(id) => Err(FormatError::TokenizerMismatch(word)),
            Some(_) => Ok(()),
        }
    }
}

impl<'a> Stored<'a> {
    /// Checks the magic string and the version, then decodes the records, which must end the file.
    fn decode(bytes: &'a [u8]) -> Result<Stored<'a>> {
        let rest = after_header(bytes)?;
        let (stored, rest) = postcard::take_from_bytes::<Stored>(rest)?;
        if !rest.is_empty() {
            return Err(FormatError::TrailingBytes);
        }
        Ok(stored)
    }

    /// The corpus these records describe, after checking that they agree with each other.
    fn into_corpus(self) -> Result<Corpus> {
        let seg = self.segmented()?;
        let token_chunk = token_chunks(&self.chunks, self.tokens.len())?;
        let vocab = self.vocab()?;
        let word_ids = vocab.iter().enumerate().map(|(i, w)| (w.clone(), to_u32(i))).collect();
        Ok(Corpus { seg, vocab, word_ids, tokens: self.tokens, token_chunk })
    }

    /// Edition, lines, works, speakers and chunks.
    fn segmented(&self) -> Result<Segmented> {
        let lines = self.lines()?;
        let chunks = chunks(&self.chunks, &lines)?;
        Ok(Segmented {
            profile: self.profile,
            edition: self.edition,
            lines,
            line_offset: self.line_offset,
            works: self.works.iter().enumerate().map(|(id, w)| w.to_work(id)).collect(),
            speakers: self.speakers.iter().map(|sp| Speaker { work: sp.work, name: sp.name.to_string() }).collect(),
            chunks,
            warnings: Vec::new(),
            review: Review::default(),
        })
    }

    /// The vocabulary; every token must be one of its words.
    fn vocab(&self) -> Result<Vec<String>> {
        if self.tokens.iter().any(|&t| t as usize >= self.vocab.len()) {
            return Err(FormatError::UnknownWord);
        }
        Ok(self.vocab.iter().map(|w| w.to_string()).collect())
    }

    fn lines(&self) -> Result<Vec<String>> {
        let expected = self.line_count as usize;
        let lines: Vec<String> =
            if expected == 0 { Vec::new() } else { self.lines.split('\n').map(str::to_string).collect() };
        if lines.len() != expected {
            return Err(FormatError::LineCount { expected, found: lines.len() });
        }
        Ok(lines)
    }
}

/// Checks the magic string and the format version; returns the bytes after them.
fn after_header(bytes: &[u8]) -> Result<&[u8]> {
    let rest = bytes.strip_prefix(MAGIC).ok_or(FormatError::NotCorpusBin)?;
    let (version, rest) = postcard::take_from_bytes::<u32>(rest)?;
    if version != VERSION {
        return Err(FormatError::Version(version));
    }
    Ok(rest)
}

impl<'a> From<&'a Work> for StoredWork<'a> {
    fn from(w: &'a Work) -> Self {
        let (genre, year, kind) = (w.genre, w.year, w.kind);
        let (first_line, body_line, end_line) = (w.first_line, w.body_line, w.end_line);
        let (author, translator) = (w.author.as_deref(), w.translator.as_deref());
        let (title, short) = (w.title.as_str(), w.short.as_str());
        StoredWork { title, short, genre, year, kind, author, translator, first_line, body_line, end_line }
    }
}

impl StoredWork<'_> {
    fn to_work(&self, id: usize) -> Work {
        let (title, short) = (self.title.to_string(), self.short.to_string());
        let (genre, year, kind) = (self.genre, self.year, self.kind);
        let (first_line, body_line, end_line) = (self.first_line, self.body_line, self.end_line);
        let (author, translator) = (self.author.map(str::to_string), self.translator.map(str::to_string));
        Work { id: to_u16(id), title, short, genre, year, kind, author, translator, first_line, body_line, end_line }
    }
}

/// The chunks with their text, a slice of their line (lines are stored as deltas).
fn chunks(stored: &[StoredChunk], lines: &[String]) -> Result<Vec<Chunk>> {
    let mut line = 0u32;
    let mut out = Vec::with_capacity(stored.len());
    for s in stored {
        line = line.checked_add(s.line_delta).ok_or(FormatError::ChunkLine)?;
        let l = lines.get(line as usize).ok_or(FormatError::ChunkLine)?;
        let start = s.start as usize;
        let end = start.checked_add(s.len as usize).ok_or(FormatError::ChunkOffset)?;
        let text = l.get(start..end).ok_or(FormatError::ChunkOffset)?.to_string();
        let (work, act, scene, speaker, kind) = (s.work, s.act, s.scene, s.speaker, s.kind);
        out.push(Chunk { work, act, scene, speaker, kind, line, start: s.start, text });
    }
    Ok(out)
}

/// Rebuilds the token -> chunk map from each chunk's token count.
fn token_chunks(stored: &[StoredChunk], n_tokens: usize) -> Result<Vec<u32>> {
    let token_chunk: Vec<u32> =
        stored.iter().enumerate().flat_map(|(ci, s)| std::iter::repeat_n(to_u32(ci), s.tokens as usize)).collect();
    if token_chunk.len() != n_tokens {
        return Err(FormatError::ChunkTokenCounts);
    }
    Ok(token_chunk)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that starts with the magic string and the current version, then `rest`.
    fn file(rest: &[u8]) -> Vec<u8> {
        [MAGIC, &[6], rest].concat()
    }

    fn error(bytes: &[u8]) -> FormatError {
        Corpus::from_bytes(bytes).err().expect("the file is damaged")
    }

    /// One line, "So be it.", as one chunk of three tokens.
    fn small() -> Stored<'static> {
        let chunk = StoredChunk {
            work: 0,
            act: 0,
            scene: 0,
            speaker: None,
            kind: Kind::Text,
            line_delta: 0,
            start: 0,
            len: 9,
            tokens: 3,
        };
        Stored {
            edition: Edition::Unknown,
            line_offset: 0,
            line_count: 1,
            lines: "So be it.",
            works: Vec::new(),
            speakers: Vec::new(),
            chunks: vec![chunk],
            vocab: vec!["be", "it", "so"],
            tokens: vec![2, 0, 1],
            profile: Profile::Shakespeare,
        }
    }

    fn encode(stored: &Stored) -> Vec<u8> {
        postcard::to_extend(&(VERSION, stored), MAGIC.to_vec()).expect("encodes")
    }

    #[test]
    fn damaged_files_name_what_is_wrong() {
        assert_eq!(error(b"not a corpus"), FormatError::NotCorpusBin);
        assert_eq!(error(&[MAGIC, &[5]].concat()), FormatError::Version(5));
        assert_eq!(error(&file(&[])), FormatError::Decode(postcard::Error::DeserializeUnexpectedEnd));
        // An edition past the last variant.
        assert!(matches!(error(&file(&[9])), FormatError::Decode(_)));
        // Edition, line offset, one line of one byte that isn't UTF-8.
        let utf8 = error(&file(&[1, 0, 1, 1, 0xff]));
        assert_eq!(utf8, FormatError::Decode(postcard::Error::DeserializeBadUtf8));
        assert!(std::error::Error::source(&utf8).is_some());
    }

    #[test]
    fn records_that_disagree_name_what_is_wrong() {
        assert!(Corpus::from_bytes(&encode(&small())).is_ok());
        assert_eq!(error(&[encode(&small()), vec![0]].concat()), FormatError::TrailingBytes);
        type Damage = fn(&mut Stored);
        let cases: [(Damage, FormatError); 6] = [
            (|s| s.line_count = 2, FormatError::LineCount { expected: 2, found: 1 }),
            (|s| s.chunks[0].line_delta = 1, FormatError::ChunkLine),
            (|s| s.chunks[0].len = 10, FormatError::ChunkOffset),
            (|s| s.chunks[0].tokens = 2, FormatError::ChunkTokenCounts),
            (|s| s.tokens[0] = 3, FormatError::UnknownWord),
            (|s| s.tokens.swap(0, 1), FormatError::TokenizerMismatch("so".into())),
        ];
        for (damage, expected) in cases {
            let mut stored = small();
            damage(&mut stored);
            assert_eq!(error(&encode(&stored)), expected);
        }
    }

    #[test]
    fn the_profile_is_stored_and_checked() {
        let corpus = Corpus::from_bytes(&encode(&small())).expect("loads");
        assert_eq!(corpus.seg.profile, Profile::Shakespeare);
        assert_eq!(Corpus::from_bytes(&corpus.to_bytes()).expect("reloads").seg.profile, Profile::Shakespeare);
        // The profile is the last field: a variant past the last one doesn't decode.
        let mut bytes = encode(&small());
        if let Some(last) = bytes.last_mut() {
            *last = 9;
        }
        assert!(matches!(error(&bytes), FormatError::Decode(_)));
    }

    #[test]
    fn messages_read_as_before() {
        assert_eq!(FormatError::NotCorpusBin.to_string(), "not a corpus.bin file (bad magic)");
        assert_eq!(
            FormatError::Version(5).to_string(),
            "corpus.bin version 5, expected 6; rerun `cargo run -p ingest`"
        );
        assert!(FormatError::Decode(postcard::Error::DeserializeUnexpectedEnd).to_string().starts_with("corpus.bin: "));
        assert_eq!(
            FormatError::LineCount { expected: 3, found: 2 }.to_string(),
            "corpus.bin: expected 3 lines, found 2"
        );
        assert_eq!(
            FormatError::TokenizerMismatch("o'er".into()).to_string(),
            "corpus.bin does not match this tokenizer (at \"o'er\"); rerun `cargo run -p ingest`"
        );
        assert!(std::error::Error::source(&FormatError::ChunkLine).is_none());
    }
}
