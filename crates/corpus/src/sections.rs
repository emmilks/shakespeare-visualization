//! The sections of a text read with the generic profile (its books, letters,
//! chapters, or equal parts): a name and the counted tokens of each, so a word
//! can be counted section by section. Shakespeare's works have none.

use crate::corpus::Corpus;
use crate::profile::Profile;
use crate::segment::{Chunk, Kind};

/// Per section number (`Chunk::scene`); section 0 is the front matter and has no counted tokens.
#[derive(Default)]
pub struct Sections {
    /// The section's heading as it appears in the text (`CHAPTER 1.`), or `Part N` for an equal part.
    pub names: Vec<String>,
    /// `totals[m][section]`: counted tokens in mode `m`.
    pub totals: [Vec<u64>; 2],
    /// Token range `[start, end)` from the first to the last counted token: the text without its front and
    /// back matter, which positions within the text are measured on.
    pub span: (u32, u32),
}

impl Sections {
    pub fn of(corpus: &Corpus, token_kind: &[Kind]) -> Sections {
        let seg = &corpus.seg;
        if seg.profile != Profile::Generic {
            return Sections::default();
        }
        let n = seg.chunks.iter().map(|c| c.scene as usize + 1).max().unwrap_or(0);
        let mut out = Sections { names: names(&seg.chunks, n), totals: [vec![0; n], vec![0; n]], span: (u32::MAX, 0) };
        for (t, (&c, &kind)) in (0u32..).zip(corpus.token_chunk.iter().zip(token_kind)) {
            out.add(t, seg.chunks[c as usize].scene as usize, kind);
        }
        out.span.0 = out.span.0.min(out.span.1);
        out
    }

    /// Counts token `t` of `kind` in `section`.
    fn add(&mut self, t: u32, section: usize, kind: Kind) {
        if kind.counted(true) {
            self.span = (self.span.0.min(t), t + 1);
        }
        for m in (0..2).filter(|&m| kind.counted(m == 1)) {
            self.totals[m][section] += 1;
        }
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Each section's name: its first chunk when that is its heading, otherwise `Part N`.
fn names(chunks: &[Chunk], n: usize) -> Vec<String> {
    let mut first: Vec<Option<&Chunk>> = vec![None; n];
    for c in chunks {
        first[c.scene as usize].get_or_insert(c);
    }
    let name = |(i, c): (usize, Option<&Chunk>)| match c {
        Some(c) if c.kind == Kind::Heading && !c.text.starts_with("[Illustration") => c.text.clone(),
        _ => format!("Part {i}"),
    };
    first.into_iter().enumerate().map(name).collect()
}
