//! Everything derived from a [`Corpus`] that queries need: per-mode counts,
//! ranks, postings, work/genre/speaker totals and the trie. Built in one pass
//! when the corpus is loaded (in the browser, from `corpus.bin`).

use crate::corpus::Corpus;
use crate::ids::to_u32;
use crate::sections::Sections;
use crate::segment::{Chunk, Kind, Work};
use crate::trie::Trie;
use crate::works::{Genre, WorkKind};

/// Counting mode: 0 = spoken text only, 1 = also speaker names and stage directions.
pub fn mode(include_stage: bool) -> usize {
    usize::from(include_stage)
}

pub const GENRES: [Genre; 5] = [Genre::Comedy, Genre::History, Genre::Tragedy, Genre::Romance, Genre::Poetry];

pub fn genre_index(g: Genre) -> usize {
    match g {
        Genre::Comedy => 0,
        Genre::History => 1,
        Genre::Tragedy => 2,
        Genre::Romance => 3,
        Genre::Poetry | Genre::Unknown => 4,
    }
}

pub struct Index {
    pub corpus: Corpus,
    /// Kind of every token (copied out of its chunk for speed).
    pub token_kind: Vec<Kind>,
    /// `counts[m][word]`: occurrences counted in mode `m`.
    pub counts: [Vec<u64>; 2],
    /// Total counted tokens per mode.
    pub totals: [u64; 2],
    /// Distinct words with a non-zero count, per mode.
    pub vocab_size: [u32; 2],
    /// `rank[m][word]`: 1-based competition rank by count (ties share a rank); 0 if not counted.
    pub rank: [Vec<u32>; 2],
    /// Counts sorted descending, per mode (for the rank–frequency curve).
    pub sorted_counts: [Vec<u64>; 2],
    /// Token positions of each word (only kinds that can ever be counted).
    pub postings: Vec<Vec<u32>>,
    /// Token range `[start, end)` of each work.
    pub work_ranges: Vec<(u32, u32)>,
    /// `work_totals[m][work]`: counted tokens per work.
    pub work_totals: [Vec<u64>; 2],
    /// `genre_totals[m][genre_index]`.
    pub genre_totals: [[u64; 5]; 2],
    /// Spoken (Text) tokens per speaker.
    pub speaker_totals: Vec<u64>,
    /// Sections of a text read with the generic profile; empty for Shakespeare.
    pub sections: Sections,
    pub trie: Trie,
}

impl Index {
    pub fn new(corpus: Corpus) -> Index {
        let token_kind: Vec<Kind> = corpus.token_chunk.iter().map(|&c| corpus.seg.chunks[c as usize].kind).collect();
        let t = Tallies::count(&corpus, &token_kind);
        let genre_totals = genre_totals(&corpus.seg.works, &t.work_totals);
        let [r0, r1] = [Ranking::of(&t.counts[0]), Ranking::of(&t.counts[1])];
        let trie = Trie::build(&corpus.vocab, &t.counts);
        let sections = Sections::of(&corpus, &token_kind);
        Index {
            corpus,
            token_kind,
            counts: t.counts,
            totals: t.totals,
            vocab_size: [r0.size, r1.size],
            rank: [r0.rank, r1.rank],
            sorted_counts: [r0.sorted, r1.sorted],
            postings: t.postings,
            work_ranges: t.work_ranges,
            work_totals: t.work_totals,
            genre_totals,
            speaker_totals: t.speaker_totals,
            sections,
            trie,
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Index, crate::binfmt::FormatError> {
        Ok(Index::new(Corpus::from_bytes(bytes)?))
    }

    /// Positions of `words` counted in mode `m`, merged in reading order.
    pub fn positions(&self, words: &[u32], m: usize) -> Vec<u32> {
        let include_stage = m == 1;
        let mut out: Vec<u32> = words
            .iter()
            .flat_map(|&w| self.postings[w as usize].iter().copied())
            .filter(|&t| self.token_kind[t as usize].counted(include_stage))
            .collect();
        if words.len() > 1 {
            out.sort_unstable();
        }
        out
    }

    /// Plays only: works whose kind is Play.
    pub fn is_play(&self, work: usize) -> bool {
        self.corpus.seg.works[work].kind == WorkKind::Play
    }

    /// Works the position histogram covers: plays, and books (a text read with the generic profile).
    pub fn has_positions(&self, work: usize) -> bool {
        matches!(self.corpus.seg.works[work].kind, WorkKind::Play | WorkKind::Book)
    }

    /// The token range positions within work `work` are measured on: a play's whole range, a book's counted text.
    pub fn position_range(&self, work: usize) -> (u32, u32) {
        match self.corpus.seg.works[work].kind {
            WorkKind::Book => self.sections.span,
            _ => self.work_ranges[work],
        }
    }

    /// The rank–frequency curve sampled at roughly log-spaced ranks, for a Zipf plot.
    pub fn zipf_curve(&self, m: usize, points: usize) -> Vec<(u32, u64)> {
        let counts = &self.sorted_counts[m];
        if counts.is_empty() {
            return Vec::new();
        }
        let n = counts.len() as f64;
        let mut out: Vec<(u32, u64)> = Vec::new();
        for i in 0..points {
            let rank = n.powf(i as f64 / (points - 1).max(1) as f64).round() as usize;
            let rank = rank.clamp(1, counts.len());
            if out.last().map(|&(r, _)| r as usize) != Some(rank) {
                out.push((to_u32(rank), counts[rank - 1]));
            }
        }
        out
    }
}

/// Counts gathered in one pass over the tokens.
struct Tallies {
    counts: [Vec<u64>; 2],
    totals: [u64; 2],
    postings: Vec<Vec<u32>>,
    work_ranges: Vec<(u32, u32)>,
    work_totals: [Vec<u64>; 2],
    speaker_totals: Vec<u64>,
}

impl Tallies {
    fn count(corpus: &Corpus, token_kind: &[Kind]) -> Tallies {
        let (n_words, n_works) = (corpus.vocab.len(), corpus.seg.works.len());
        let mut t = Tallies {
            counts: [vec![0; n_words], vec![0; n_words]],
            totals: [0; 2],
            postings: vec![Vec::new(); n_words],
            work_ranges: vec![(u32::MAX, 0); n_works],
            work_totals: [vec![0; n_works], vec![0; n_works]],
            speaker_totals: vec![0; corpus.seg.speakers.len()],
        };
        for (i, (&w, &kind)) in corpus.tokens.iter().zip(token_kind).enumerate() {
            let chunk = &corpus.seg.chunks[corpus.token_chunk[i] as usize];
            t.add(to_u32(i), w as usize, kind, chunk);
        }
        // Works without tokens get an empty range.
        for r in t.work_ranges.iter_mut().filter(|r| r.0 == u32::MAX) {
            *r = (0, 0);
        }
        t
    }

    fn add(&mut self, t: u32, w: usize, kind: Kind, chunk: &Chunk) {
        let work = chunk.work as usize;
        let r = &mut self.work_ranges[work];
        *r = (r.0.min(t), r.1.max(t + 1));
        if !kind.counted(true) {
            return;
        }
        self.postings[w].push(t);
        for m in (0..2).filter(|&m| kind.counted(m == 1)) {
            self.counts[m][w] += 1;
            self.totals[m] += 1;
            self.work_totals[m][work] += 1;
        }
        if let (Kind::Text, Some(sp)) = (kind, chunk.speaker) {
            self.speaker_totals[sp as usize] += 1;
        }
    }
}

/// `genre_totals[m][genre_index]` from the per-work totals.
fn genre_totals(works: &[Work], work_totals: &[Vec<u64>; 2]) -> [[u64; 5]; 2] {
    let mut out = [[0u64; 5]; 2];
    for (w, work) in works.iter().enumerate() {
        for m in 0..2 {
            out[m][genre_index(work.genre)] += work_totals[m][w];
        }
    }
    out
}

/// The words of one mode ordered by count.
struct Ranking {
    /// 1-based competition rank per word (ties share a rank); 0 if not counted.
    rank: Vec<u32>,
    /// Counts sorted descending.
    sorted: Vec<u64>,
    /// Words with a non-zero count.
    size: u32,
}

impl Ranking {
    fn of(counts: &[u64]) -> Ranking {
        let mut order: Vec<u32> = (0..to_u32(counts.len())).filter(|&w| counts[w as usize] > 0).collect();
        order.sort_by(|&a, &b| counts[b as usize].cmp(&counts[a as usize]).then(a.cmp(&b)));
        let sorted: Vec<u64> = order.iter().map(|&w| counts[w as usize]).collect();
        let mut rank = vec![0u32; counts.len()];
        for (&w, &c) in order.iter().zip(&sorted) {
            // A tie shares the rank of the first word with that count.
            rank[w as usize] = to_u32(sorted.partition_point(|&s| s > c)) + 1;
        }
        Ranking { rank, sorted, size: to_u32(order.len()) }
    }
}
