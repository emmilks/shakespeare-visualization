//! Everything derived from a [`Corpus`] that queries need: per-mode counts,
//! ranks, postings, work/genre/speaker totals and the trie. Built in one pass
//! when the corpus is loaded (in the browser, from `corpus.bin`).

use crate::corpus::Corpus;
use crate::segment::Kind;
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
    pub trie: Trie,
}

impl Index {
    pub fn new(corpus: Corpus) -> Index {
        let n_words = corpus.vocab.len();
        let n_works = corpus.seg.works.len();
        let token_kind: Vec<Kind> = corpus.token_chunk.iter().map(|&c| corpus.seg.chunks[c as usize].kind).collect();

        let mut counts = [vec![0u64; n_words], vec![0u64; n_words]];
        let mut totals = [0u64; 2];
        let mut postings: Vec<Vec<u32>> = vec![Vec::new(); n_words];
        let mut work_ranges = vec![(u32::MAX, 0u32); n_works];
        let mut work_totals = [vec![0u64; n_works], vec![0u64; n_works]];
        let mut speaker_totals = vec![0u64; corpus.seg.speakers.len()];

        for (t, (&w, &kind)) in corpus.tokens.iter().zip(&token_kind).enumerate() {
            let chunk = &corpus.seg.chunks[corpus.token_chunk[t] as usize];
            let work = chunk.work as usize;
            let r = &mut work_ranges[work];
            r.0 = r.0.min(t as u32);
            r.1 = r.1.max(t as u32 + 1);
            if !kind.counted(true) {
                continue;
            }
            postings[w as usize].push(t as u32);
            for m in 0..2 {
                if kind.counted(m == 1) {
                    counts[m][w as usize] += 1;
                    totals[m] += 1;
                    work_totals[m][work] += 1;
                }
            }
            if kind == Kind::Text {
                if let Some(sp) = chunk.speaker {
                    speaker_totals[sp as usize] += 1;
                }
            }
        }
        for r in &mut work_ranges {
            if r.0 == u32::MAX {
                *r = (0, 0);
            }
        }

        let mut genre_totals = [[0u64; 5]; 2];
        for (w, work) in corpus.seg.works.iter().enumerate() {
            for m in 0..2 {
                genre_totals[m][genre_index(work.genre)] += work_totals[m][w];
            }
        }

        let mut rank = [vec![0u32; n_words], vec![0u32; n_words]];
        let mut sorted_counts = [Vec::new(), Vec::new()];
        let mut vocab_size = [0u32; 2];
        for m in 0..2 {
            let mut order: Vec<u32> = (0..n_words as u32).filter(|&w| counts[m][w as usize] > 0).collect();
            order.sort_by(|&a, &b| counts[m][b as usize].cmp(&counts[m][a as usize]).then(a.cmp(&b)));
            vocab_size[m] = order.len() as u32;
            let mut prev = u64::MAX;
            let mut current_rank = 0u32;
            for (i, &w) in order.iter().enumerate() {
                let c = counts[m][w as usize];
                if c != prev {
                    current_rank = i as u32 + 1;
                    prev = c;
                }
                rank[m][w as usize] = current_rank;
            }
            sorted_counts[m] = order.iter().map(|&w| counts[m][w as usize]).collect();
        }

        let trie = Trie::build(&corpus.vocab, &counts);
        Index {
            corpus,
            token_kind,
            counts,
            totals,
            vocab_size,
            rank,
            sorted_counts,
            postings,
            work_ranges,
            work_totals,
            genre_totals,
            speaker_totals,
            trie,
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Index, String> {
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
                out.push((rank as u32, counts[rank - 1]));
            }
        }
        out
    }
}
