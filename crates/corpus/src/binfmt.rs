//! `corpus.bin`: the segmented, tokenized corpus in a compact binary form for
//! the browser. Hand-rolled (no serde) to keep the crate dependency-free and
//! the WASM small.
//!
//! Layout (all integers LEB128 varints unless noted):
//! ```text
//! magic  "SHAKESPEARE-CORPUS"  version
//! edition u8
//! lines      count, then the lines joined with '\n' as one string
//! works      count × (title, short, genre u8, year (0 = unknown), kind u8,
//!                     first_line, body_line, end_line)
//! speakers   count × (work, name)
//! chunks     count × (work, act u8, scene u8, speaker+1 (0 = none), kind u8,
//!                     line delta from previous chunk, start, byte length,
//!                     token count)
//! vocab      count × word
//! tokens     count × word id
//! ```
//! Strings are a varint byte length followed by UTF-8 bytes. Chunk text is
//! not stored separately: it is the slice `start..start+length` of its line.
//! Everything derived (postings, trie, counts) is rebuilt on load by [`crate::Index`].

use crate::corpus::Corpus;
use crate::ids::{to_u16, to_u32};
use crate::segment::{Chunk, Edition, Kind, Review, Segmented, Speaker, Work};
use crate::tokenize::tokenize_spans;
use crate::works::{Genre, WorkKind};

const MAGIC: &[u8] = b"SHAKESPEARE-CORPUS";
const VERSION: u64 = 1;

/// Why `corpus.bin` couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// The file doesn't start with the magic string.
    NotCorpusBin,
    /// Written by another version of this format.
    Version(u64),
    Truncated,
    VarintTooLong,
    ValueOutOfRange,
    ImplausibleLength,
    BadUtf8(std::str::Utf8Error),
    /// A one-byte enum code (`what`: kind, genre, work kind, edition) that isn't defined.
    BadCode {
        what: &'static str,
        code: u8,
    },
    /// A number too large for its field (the message names the field).
    BadField(&'static str),
    LineCount {
        expected: usize,
        found: usize,
    },
    UnknownWord,
    TrailingBytes,
    ChunkTokenCounts,
    ChunkLine,
    ChunkOffset,
    /// The text contains a word the stored vocabulary lacks.
    MissingWord(String),
    /// The stored tokens differ from re-tokenizing the text, at this word.
    TokenizerMismatch(String),
    TokenCount,
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatError::NotCorpusBin => write!(f, "not a corpus.bin file (bad magic)"),
            FormatError::Version(v) => {
                write!(f, "corpus.bin version {v}, expected {VERSION}; rerun `cargo run -p ingest`")
            }
            FormatError::Truncated => write!(f, "corpus.bin is truncated"),
            FormatError::VarintTooLong => write!(f, "corpus.bin: varint too long"),
            FormatError::ValueOutOfRange => write!(f, "corpus.bin: value out of range"),
            FormatError::ImplausibleLength => write!(f, "corpus.bin: implausible length"),
            FormatError::BadUtf8(e) => write!(f, "corpus.bin: bad UTF-8: {e}"),
            FormatError::BadCode { what, code } => write!(f, "bad {what} {code}"),
            FormatError::BadField(what) => write!(f, "{what}"),
            FormatError::LineCount { expected, found } => {
                write!(f, "corpus.bin: expected {expected} lines, found {found}")
            }
            FormatError::UnknownWord => write!(f, "corpus.bin: token refers to an unknown word"),
            FormatError::TrailingBytes => write!(f, "corpus.bin: unexpected trailing bytes"),
            FormatError::ChunkTokenCounts => write!(f, "corpus.bin: chunk token counts do not match the token list"),
            FormatError::ChunkLine => write!(f, "corpus.bin: chunk line out of range"),
            FormatError::ChunkOffset => write!(f, "corpus.bin: chunk offset out of range"),
            FormatError::MissingWord(w) => write!(f, "corpus.bin: word {w:?} missing from vocabulary"),
            FormatError::TokenizerMismatch(w) => {
                write!(f, "corpus.bin does not match this tokenizer (at {w:?}); rerun `cargo run -p ingest`")
            }
            FormatError::TokenCount => write!(f, "corpus.bin: token count does not match the text"),
        }
    }
}

impl std::error::Error for FormatError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FormatError::BadUtf8(e) => Some(e),
            _ => None,
        }
    }
}

type Result<T> = std::result::Result<T, FormatError>;

// ---------------------------------------------------------------------------
// Enum codes
// ---------------------------------------------------------------------------

fn kind_from(b: u8) -> Result<Kind> {
    Ok(match b {
        0 => Kind::Text,
        1 => Kind::Speaker,
        2 => Kind::Direction,
        3 => Kind::Heading,
        4 => Kind::FrontMatter,
        _ => return Err(FormatError::BadCode { what: "kind", code: b }),
    })
}

fn genre_code(g: Genre) -> u8 {
    match g {
        Genre::Comedy => 0,
        Genre::History => 1,
        Genre::Tragedy => 2,
        Genre::Romance => 3,
        Genre::Poetry => 4,
        Genre::Unknown => 5,
    }
}

fn genre_from(b: u8) -> Result<Genre> {
    Ok(match b {
        0 => Genre::Comedy,
        1 => Genre::History,
        2 => Genre::Tragedy,
        3 => Genre::Romance,
        4 => Genre::Poetry,
        5 => Genre::Unknown,
        _ => return Err(FormatError::BadCode { what: "genre", code: b }),
    })
}

fn work_kind_code(k: WorkKind) -> u8 {
    match k {
        WorkKind::Play => 0,
        WorkKind::Sonnets => 1,
        WorkKind::Poem => 2,
    }
}

fn work_kind_from(b: u8) -> Result<WorkKind> {
    Ok(match b {
        0 => WorkKind::Play,
        1 => WorkKind::Sonnets,
        2 => WorkKind::Poem,
        _ => return Err(FormatError::BadCode { what: "work kind", code: b }),
    })
}

fn edition_code(e: Edition) -> u8 {
    match e {
        Edition::Modern => 0,
        Edition::WorldLibrary1994 => 1,
        Edition::Unknown => 2,
    }
}

fn edition_from(b: u8) -> Result<Edition> {
    Ok(match b {
        0 => Edition::Modern,
        1 => Edition::WorldLibrary1994,
        2 => Edition::Unknown,
        _ => return Err(FormatError::BadCode { what: "edition", code: b }),
    })
}

// ---------------------------------------------------------------------------
// Writer / reader
// ---------------------------------------------------------------------------

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn uv(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.buf.push(byte);
                return;
            }
            self.buf.push(byte | 0x80);
        }
    }

    fn str(&mut self, s: &str) {
        self.uv(s.len() as u64);
        self.buf.extend_from_slice(s.as_bytes());
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Result<u8> {
        let b = *self.buf.get(self.pos).ok_or(FormatError::Truncated)?;
        self.pos += 1;
        Ok(b)
    }

    fn uv(&mut self) -> Result<u64> {
        let mut v = 0u64;
        let mut shift = 0;
        loop {
            let b = self.u8()?;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
            if shift > 63 {
                return Err(FormatError::VarintTooLong);
            }
        }
    }

    fn u32(&mut self) -> Result<u32> {
        u32::try_from(self.uv()?).map_err(|_| FormatError::ValueOutOfRange)
    }

    fn len(&mut self) -> Result<usize> {
        let n = usize::try_from(self.uv()?).map_err(|_| FormatError::ImplausibleLength)?;
        // Guard against absurd counts from a corrupt file.
        if n > self.buf.len() * 8 + 16 {
            return Err(FormatError::ImplausibleLength);
        }
        Ok(n)
    }

    fn str(&mut self) -> Result<&'a str> {
        let n = self.len()?;
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or(FormatError::Truncated)?;
        let s = std::str::from_utf8(&self.buf[self.pos..end]).map_err(FormatError::BadUtf8)?;
        self.pos = end;
        Ok(s)
    }
}

// ---------------------------------------------------------------------------
// Corpus <-> bytes
// ---------------------------------------------------------------------------

impl Corpus {
    pub fn to_bytes(&self) -> Vec<u8> {
        let seg = &self.seg;
        let mut w = Writer { buf: Vec::with_capacity(seg.lines.len() * 48 + self.tokens.len() * 2) };
        w.buf.extend_from_slice(MAGIC);
        w.uv(VERSION);
        w.u8(edition_code(seg.edition));
        w.uv(u64::from(seg.line_offset));

        w.uv(seg.lines.len() as u64);
        w.str(&seg.lines.join("\n"));

        w.uv(seg.works.len() as u64);
        for work in &seg.works {
            w.str(&work.title);
            w.str(&work.short);
            w.u8(genre_code(work.genre));
            w.uv(u64::from(work.year.unwrap_or(0)));
            w.u8(work_kind_code(work.kind));
            w.uv(u64::from(work.first_line));
            w.uv(u64::from(work.body_line));
            w.uv(u64::from(work.end_line));
        }

        w.uv(seg.speakers.len() as u64);
        for sp in &seg.speakers {
            w.uv(u64::from(sp.work));
            w.str(&sp.name);
        }

        // Tokens per chunk, so the token -> chunk map can be rebuilt.
        let mut per_chunk = vec![0u64; seg.chunks.len()];
        for &c in &self.token_chunk {
            per_chunk[c as usize] += 1;
        }
        w.uv(seg.chunks.len() as u64);
        let mut prev_line = 0u32;
        for (ch, &n) in seg.chunks.iter().zip(&per_chunk) {
            w.uv(u64::from(ch.work));
            w.u8(ch.act);
            w.u8(ch.scene);
            w.uv(ch.speaker.map_or(0, |s| u64::from(s) + 1));
            w.u8(ch.kind as u8);
            w.uv(u64::from(ch.line - prev_line));
            prev_line = ch.line;
            w.uv(u64::from(ch.start));
            w.uv(ch.text.len() as u64);
            w.uv(n);
        }

        w.uv(self.vocab.len() as u64);
        for word in &self.vocab {
            w.str(word);
        }

        w.uv(self.tokens.len() as u64);
        for &t in &self.tokens {
            w.uv(u64::from(t));
        }
        w.buf
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Corpus> {
        let mut r = Reader::open(bytes)?;
        let (mut seg, stored) = r.segmented()?;
        let (vocab, tokens) = r.vocab_and_tokens()?;
        let token_chunk = token_chunks(&stored, tokens.len())?;
        attach_texts(&mut seg, &stored)?;
        let word_ids = vocab.iter().enumerate().map(|(i, w)| (w.clone(), to_u32(i))).collect();
        let corpus = Corpus { seg, vocab, word_ids, tokens, token_chunk };
        corpus.check_tokens()?;
        Ok(corpus)
    }

    /// Re-tokenizing each chunk must give back the stored tokens. Cheap insurance
    /// that the file and the tokenizer agree.
    fn check_tokens(&self) -> Result<()> {
        let spans = self.seg.chunks.iter().flat_map(|chunk| tokenize_spans(&chunk.text));
        let mut stored = self.tokens.iter();
        for span in spans {
            let Some(id) = self.word_ids.get(&span.word) else {
                return Err(FormatError::MissingWord(span.word));
            };
            if stored.next() != Some(id) {
                return Err(FormatError::TokenizerMismatch(span.word));
            }
        }
        match stored.next() {
            Some(_) => Err(FormatError::TokenCount),
            None => Ok(()),
        }
    }
}

/// What the file stores per chunk besides the chunk itself: its text's byte length and its token count.
struct StoredChunk {
    len: usize,
    tokens: usize,
}

impl<'a> Reader<'a> {
    /// Checks the magic string and the format version.
    fn open(bytes: &'a [u8]) -> Result<Reader<'a>> {
        if !bytes.starts_with(MAGIC) {
            return Err(FormatError::NotCorpusBin);
        }
        let mut r = Reader { buf: bytes, pos: MAGIC.len() };
        let version = r.uv()?;
        if version != VERSION {
            return Err(FormatError::Version(version));
        }
        Ok(r)
    }

    /// A count, then that many items.
    fn list<T>(&mut self, mut item: impl FnMut(&mut Self, usize) -> Result<T>) -> Result<Vec<T>> {
        let n = self.len()?;
        (0..n).map(|i| item(self, i)).collect()
    }

    /// Edition, lines, works, speakers and chunks (whose text is attached later).
    fn segmented(&mut self) -> Result<(Segmented, Vec<StoredChunk>)> {
        let edition = edition_from(self.u8()?)?;
        let line_offset = self.u32()?;
        let lines = self.lines()?;
        let works = self.list(Reader::work)?;
        let speakers = self.list(Reader::speaker)?;
        let mut line = 0;
        let (chunks, stored): (Vec<Chunk>, Vec<StoredChunk>) =
            self.list(|r, _| r.chunk(&mut line))?.into_iter().unzip();
        let seg = Segmented {
            edition,
            lines,
            line_offset,
            works,
            speakers,
            chunks,
            warnings: Vec::new(),
            review: Review::default(),
        };
        Ok((seg, stored))
    }

    fn lines(&mut self) -> Result<Vec<String>> {
        let n_lines = self.len()?;
        let joined = self.str()?;
        let lines: Vec<String> =
            if n_lines == 0 { Vec::new() } else { joined.split('\n').map(str::to_string).collect() };
        if lines.len() != n_lines {
            return Err(FormatError::LineCount { expected: n_lines, found: lines.len() });
        }
        Ok(lines)
    }

    fn work(&mut self, id: usize) -> Result<Work> {
        let title = self.str()?.to_string();
        let short = self.str()?.to_string();
        let genre = self.code(genre_from)?;
        let year = self.u16("bad year")?;
        let kind = self.code(work_kind_from)?;
        let [first_line, body_line, end_line] = self.u32s()?;
        let year = (year != 0).then_some(year);
        Ok(Work { id: to_u16(id), title, short, genre, year, kind, first_line, body_line, end_line })
    }

    fn speaker(&mut self, _: usize) -> Result<Speaker> {
        let work = self.u16("bad speaker work")?;
        Ok(Speaker { work, name: self.str()?.to_string() })
    }

    /// One chunk; `line` carries the previous chunk's line (lines are stored as deltas).
    fn chunk(&mut self, line: &mut u32) -> Result<(Chunk, StoredChunk)> {
        let work = self.u16("bad chunk work")?;
        let (act, scene) = (self.u8()?, self.u8()?);
        let speaker = self.u32()?.checked_sub(1);
        let kind = self.code(kind_from)?;
        let [delta, start, len, tokens] = self.u32s()?;
        *line += delta;
        let stored = StoredChunk { len: len as usize, tokens: tokens as usize };
        Ok((Chunk { work, act, scene, speaker, kind, line: *line, start, text: String::new() }, stored))
    }

    /// A one-byte code decoded by `from`.
    fn code<T>(&mut self, from: fn(u8) -> Result<T>) -> Result<T> {
        from(self.u8()?)
    }

    fn u16(&mut self, what: &'static str) -> Result<u16> {
        u16::try_from(self.uv()?).map_err(|_| FormatError::BadField(what))
    }

    /// `N` varints in a row, each fitting a u32.
    fn u32s<const N: usize>(&mut self) -> Result<[u32; N]> {
        let mut out = [0; N];
        for v in &mut out {
            *v = self.u32()?;
        }
        Ok(out)
    }

    /// The vocabulary, then the tokens (word ids), which must end the file.
    fn vocab_and_tokens(&mut self) -> Result<(Vec<String>, Vec<u32>)> {
        let vocab = self.list(|r, _| Ok(r.str()?.to_string()))?;
        let tokens = self.tokens(vocab.len())?;
        self.finish()?;
        Ok((vocab, tokens))
    }

    fn tokens(&mut self, vocab_len: usize) -> Result<Vec<u32>> {
        let known = |t: u32| ((t as usize) < vocab_len).then_some(t);
        self.list(|r, _| known(r.u32()?).ok_or(FormatError::UnknownWord))
    }

    fn finish(&self) -> Result<()> {
        if self.pos != self.buf.len() {
            return Err(FormatError::TrailingBytes);
        }
        Ok(())
    }
}

/// Rebuilds the token -> chunk map from each chunk's token count.
fn token_chunks(stored: &[StoredChunk], n_tokens: usize) -> Result<Vec<u32>> {
    let token_chunk: Vec<u32> =
        stored.iter().enumerate().flat_map(|(ci, s)| std::iter::repeat_n(to_u32(ci), s.tokens)).collect();
    if token_chunk.len() != n_tokens {
        return Err(FormatError::ChunkTokenCounts);
    }
    Ok(token_chunk)
}

/// Each chunk's text is a slice of its line.
fn attach_texts(seg: &mut Segmented, stored: &[StoredChunk]) -> Result<()> {
    for (chunk, s) in seg.chunks.iter_mut().zip(stored) {
        let l = seg.lines.get(chunk.line as usize).ok_or(FormatError::ChunkLine)?;
        let start = chunk.start as usize;
        let text = l.get(start..start + s.len).ok_or(FormatError::ChunkOffset)?;
        chunk.text = text.to_string();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that starts with the magic string, version 1, then `rest`.
    fn file(rest: &[u8]) -> Vec<u8> {
        [MAGIC, &[1], rest].concat()
    }

    fn error(bytes: &[u8]) -> FormatError {
        Corpus::from_bytes(bytes).err().expect("the file is damaged")
    }

    #[test]
    fn damaged_files_name_what_is_wrong() {
        assert_eq!(error(b"not a corpus"), FormatError::NotCorpusBin);
        assert_eq!(error(&[MAGIC, &[2]].concat()), FormatError::Version(2));
        assert_eq!(error(&file(&[])), FormatError::Truncated);
        assert_eq!(error(&file(&[9])), FormatError::BadCode { what: "edition", code: 9 });
        assert_eq!(
            error(&file(&[1, 0, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80])),
            FormatError::VarintTooLong
        );
        // Edition, line offset, one line of one byte that isn't UTF-8.
        let utf8 = error(&file(&[1, 0, 1, 1, 0xff]));
        assert!(matches!(utf8, FormatError::BadUtf8(_)), "{utf8:?}");
        assert!(std::error::Error::source(&utf8).is_some());
    }

    #[test]
    fn messages_read_as_before() {
        assert_eq!(FormatError::NotCorpusBin.to_string(), "not a corpus.bin file (bad magic)");
        assert_eq!(
            FormatError::Version(2).to_string(),
            "corpus.bin version 2, expected 1; rerun `cargo run -p ingest`"
        );
        assert_eq!(FormatError::BadCode { what: "genre", code: 7 }.to_string(), "bad genre 7");
        assert_eq!(FormatError::BadField("bad year").to_string(), "bad year");
        assert_eq!(
            FormatError::LineCount { expected: 3, found: 2 }.to_string(),
            "corpus.bin: expected 3 lines, found 2"
        );
        assert_eq!(
            FormatError::TokenizerMismatch("o'er".into()).to_string(),
            "corpus.bin does not match this tokenizer (at \"o'er\"); rerun `cargo run -p ingest`"
        );
        assert!(std::error::Error::source(&FormatError::Truncated).is_none());
    }
}
