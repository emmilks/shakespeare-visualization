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
use crate::segment::{Chunk, Edition, Kind, Review, Segmented, Speaker, Work};
use crate::tokenize::tokenize_spans;
use crate::works::{Genre, WorkKind};

const MAGIC: &[u8] = b"SHAKESPEARE-CORPUS";
const VERSION: u64 = 1;

// ---------------------------------------------------------------------------
// Enum codes
// ---------------------------------------------------------------------------

fn kind_from(b: u8) -> Result<Kind, String> {
    Ok(match b {
        0 => Kind::Text,
        1 => Kind::Speaker,
        2 => Kind::Direction,
        3 => Kind::Heading,
        4 => Kind::FrontMatter,
        _ => return Err(format!("bad kind {b}")),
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

fn genre_from(b: u8) -> Result<Genre, String> {
    Ok(match b {
        0 => Genre::Comedy,
        1 => Genre::History,
        2 => Genre::Tragedy,
        3 => Genre::Romance,
        4 => Genre::Poetry,
        5 => Genre::Unknown,
        _ => return Err(format!("bad genre {b}")),
    })
}

fn work_kind_code(k: WorkKind) -> u8 {
    match k {
        WorkKind::Play => 0,
        WorkKind::Sonnets => 1,
        WorkKind::Poem => 2,
    }
}

fn work_kind_from(b: u8) -> Result<WorkKind, String> {
    Ok(match b {
        0 => WorkKind::Play,
        1 => WorkKind::Sonnets,
        2 => WorkKind::Poem,
        _ => return Err(format!("bad work kind {b}")),
    })
}

fn edition_code(e: Edition) -> u8 {
    match e {
        Edition::Modern => 0,
        Edition::WorldLibrary1994 => 1,
        Edition::Unknown => 2,
    }
}

fn edition_from(b: u8) -> Result<Edition, String> {
    Ok(match b {
        0 => Edition::Modern,
        1 => Edition::WorldLibrary1994,
        2 => Edition::Unknown,
        _ => return Err(format!("bad edition {b}")),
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
    fn u8(&mut self) -> Result<u8, String> {
        let b = *self.buf.get(self.pos).ok_or("corpus.bin is truncated")?;
        self.pos += 1;
        Ok(b)
    }

    fn uv(&mut self) -> Result<u64, String> {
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
                return Err("corpus.bin: varint too long".into());
            }
        }
    }

    fn u32(&mut self) -> Result<u32, String> {
        u32::try_from(self.uv()?).map_err(|_| "corpus.bin: value out of range".to_string())
    }

    fn len(&mut self) -> Result<usize, String> {
        let n = self.uv()? as usize;
        // Guard against absurd counts from a corrupt file.
        if n > self.buf.len() * 8 + 16 {
            return Err("corpus.bin: implausible length".into());
        }
        Ok(n)
    }

    fn str(&mut self) -> Result<&'a str, String> {
        let n = self.len()?;
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or("corpus.bin is truncated")?;
        let s = std::str::from_utf8(&self.buf[self.pos..end]).map_err(|e| format!("corpus.bin: bad UTF-8: {e}"))?;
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

    pub fn from_bytes(bytes: &[u8]) -> Result<Corpus, String> {
        let mut r = Reader::open(bytes)?;
        let (mut seg, stored) = r.segmented()?;
        let (vocab, tokens) = r.vocab_and_tokens()?;
        let token_chunk = token_chunks(&stored, tokens.len())?;
        attach_texts(&mut seg, &stored)?;
        let word_ids = vocab.iter().enumerate().map(|(i, w)| (w.clone(), i as u32)).collect();
        let corpus = Corpus { seg, vocab, word_ids, tokens, token_chunk };
        corpus.check_tokens()?;
        Ok(corpus)
    }

    /// Re-tokenizing each chunk must give back the stored tokens. Cheap insurance
    /// that the file and the tokenizer agree.
    fn check_tokens(&self) -> Result<(), String> {
        let spans = self.seg.chunks.iter().flat_map(|chunk| tokenize_spans(&chunk.text));
        let mut stored = self.tokens.iter();
        for span in spans {
            let id = self.word_ids.get(&span.word);
            let id = id.ok_or_else(|| format!("corpus.bin: word {:?} missing from vocabulary", span.word))?;
            if stored.next() != Some(id) {
                return Err(format!(
                    "corpus.bin does not match this tokenizer (at {:?}); rerun `cargo run -p ingest`",
                    span.word
                ));
            }
        }
        match stored.next() {
            Some(_) => Err("corpus.bin: token count does not match the text".into()),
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
    fn open(bytes: &'a [u8]) -> Result<Reader<'a>, String> {
        if !bytes.starts_with(MAGIC) {
            return Err("not a corpus.bin file (bad magic)".into());
        }
        let mut r = Reader { buf: bytes, pos: MAGIC.len() };
        let version = r.uv()?;
        if version != VERSION {
            return Err(format!("corpus.bin version {version}, expected {VERSION}; rerun `cargo run -p ingest`"));
        }
        Ok(r)
    }

    /// A count, then that many items.
    fn list<T>(&mut self, mut item: impl FnMut(&mut Self, usize) -> Result<T, String>) -> Result<Vec<T>, String> {
        let n = self.len()?;
        (0..n).map(|i| item(self, i)).collect()
    }

    /// Edition, lines, works, speakers and chunks (whose text is attached later).
    fn segmented(&mut self) -> Result<(Segmented, Vec<StoredChunk>), String> {
        let edition = edition_from(self.u8()?)?;
        let line_offset = self.u32()?;
        let lines = self.lines()?;
        let works = self.list(Reader::work)?;
        let speakers = self.list(Reader::speaker)?;
        let mut line = 0;
        let (chunks, stored): (Vec<Chunk>, Vec<StoredChunk>) = self.list(|r, _| r.chunk(&mut line))?.into_iter().unzip();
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

    fn lines(&mut self) -> Result<Vec<String>, String> {
        let n_lines = self.len()?;
        let joined = self.str()?;
        let lines: Vec<String> = if n_lines == 0 { Vec::new() } else { joined.split('\n').map(str::to_string).collect() };
        if lines.len() != n_lines {
            return Err(format!("corpus.bin: expected {n_lines} lines, found {}", lines.len()));
        }
        Ok(lines)
    }

    fn work(&mut self, id: usize) -> Result<Work, String> {
        let title = self.str()?.to_string();
        let short = self.str()?.to_string();
        let genre = self.code(genre_from)?;
        let year = self.u16("bad year")?;
        let kind = self.code(work_kind_from)?;
        let [first_line, body_line, end_line] = self.u32s()?;
        let year = (year != 0).then_some(year);
        Ok(Work { id: id as u16, title, short, genre, year, kind, first_line, body_line, end_line })
    }

    fn speaker(&mut self, _: usize) -> Result<Speaker, String> {
        let work = self.u16("bad speaker work")?;
        Ok(Speaker { work, name: self.str()?.to_string() })
    }

    /// One chunk; `line` carries the previous chunk's line (lines are stored as deltas).
    fn chunk(&mut self, line: &mut u32) -> Result<(Chunk, StoredChunk), String> {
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
    fn code<T>(&mut self, from: fn(u8) -> Result<T, String>) -> Result<T, String> {
        from(self.u8()?)
    }

    fn u16(&mut self, what: &str) -> Result<u16, String> {
        u16::try_from(self.uv()?).map_err(|_| what.to_string())
    }

    /// `N` varints in a row, each fitting a u32.
    fn u32s<const N: usize>(&mut self) -> Result<[u32; N], String> {
        let mut out = [0; N];
        for v in &mut out {
            *v = self.u32()?;
        }
        Ok(out)
    }

    /// The vocabulary, then the tokens (word ids), which must end the file.
    fn vocab_and_tokens(&mut self) -> Result<(Vec<String>, Vec<u32>), String> {
        let vocab = self.list(|r, _| Ok(r.str()?.to_string()))?;
        let tokens = self.tokens(vocab.len())?;
        self.finish()?;
        Ok((vocab, tokens))
    }

    fn tokens(&mut self, vocab_len: usize) -> Result<Vec<u32>, String> {
        let known = |t: u32| ((t as usize) < vocab_len).then_some(t);
        let unknown = || "corpus.bin: token refers to an unknown word".to_string();
        self.list(|r, _| known(r.u32()?).ok_or_else(unknown))
    }

    fn finish(&self) -> Result<(), String> {
        if self.pos != self.buf.len() {
            return Err("corpus.bin: unexpected trailing bytes".into());
        }
        Ok(())
    }
}

/// Rebuilds the token -> chunk map from each chunk's token count.
fn token_chunks(stored: &[StoredChunk], n_tokens: usize) -> Result<Vec<u32>, String> {
    let token_chunk: Vec<u32> =
        stored.iter().enumerate().flat_map(|(ci, s)| std::iter::repeat_n(ci as u32, s.tokens)).collect();
    if token_chunk.len() != n_tokens {
        return Err("corpus.bin: chunk token counts do not match the token list".into());
    }
    Ok(token_chunk)
}

/// Each chunk's text is a slice of its line.
fn attach_texts(seg: &mut Segmented, stored: &[StoredChunk]) -> Result<(), String> {
    for (chunk, s) in seg.chunks.iter_mut().zip(stored) {
        let l = seg.lines.get(chunk.line as usize).ok_or("corpus.bin: chunk line out of range")?;
        let start = chunk.start as usize;
        let text = l.get(start..start + s.len).ok_or("corpus.bin: chunk offset out of range")?;
        chunk.text = text.to_string();
    }
    Ok(())
}
