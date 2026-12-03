//! Dashboard statistics for a search: a whole word (`love`) or, when the input
//! is not a counted word, a prefix (`lov` → every word starting with "lov").

use std::collections::HashMap;

use crate::ids::{to_u16, to_u32};
use crate::index::{genre_index, mode, Index, GENRES};
use crate::json::Json;
use crate::segment::Kind;
use crate::tokenize::{normalize_query, tokenize_spans};
use crate::trie::NodeId;
use crate::works::Genre;

/// Bins in the position-within-play histogram.
pub const POSITION_BINS: usize = 20;
/// Tokens on each side considered for collocates.
pub const WINDOW: usize = 4;
/// Speakers need this many spoken words to appear in the by-rate ranking.
pub const MIN_SPEAKER_WORDS: u64 = 1000;

/// Function words (Early Modern English included) left out of the main
/// collocate list, which otherwise fills up with "i", "my", "the".
pub const STOPWORDS: &[&str] = &[
    "a", "about", "after", "again", "against", "all", "am", "an", "and", "any", "are", "art", "as", "at", "be", "been",
    "being", "but", "by", "can", "could", "did", "didst", "do", "does", "doth", "dost", "for", "from", "had", "hadst",
    "has", "hast", "hath", "have", "he", "her", "here", "hers", "him", "his", "how", "i", "if", "in", "into", "is",
    "it", "its", "it's", "let", "may", "me", "might", "mine", "more", "most", "much", "must", "my", "myself", "no",
    "nor", "not", "now", "o", "of", "on", "or", "our", "ours", "shall", "shalt", "she", "should", "so", "some", "such",
    "than", "that", "the", "thee", "their", "them", "then", "there", "these", "they", "this", "those", "thou", "thus",
    "thy", "thine", "thyself", "to", "too", "up", "upon", "us", "very", "was", "we", "were", "what", "when", "where",
    "which", "while", "who", "whom", "why", "will", "wilt", "with", "would", "ye", "yet", "you", "your", "yours",
    "'tis", "i'll", "i'm", "th'", "o'", "i'", "an't", "'em", "ay", "nay", "sir", "come", "go", "make", "well", "good",
];

// ---------------------------------------------------------------------------
// Query resolution
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Query {
    /// Normalized search text.
    pub text: String,
    /// Trie node for the text.
    pub node: NodeId,
    /// The text is itself a counted word (otherwise it is a prefix).
    pub is_word: bool,
    /// Word ids the statistics cover: the word itself, or every word under the prefix.
    pub words: Vec<u32>,
}

#[derive(Clone, Debug)]
pub enum Resolved {
    Found(Query),
    NotFound {
        query: String,
        /// Close words (edit distance), most likely first.
        suggestions: Vec<String>,
        /// The text only occurs in speaker names or stage directions.
        stage_only: bool,
    },
}

pub fn resolve(ix: &Index, raw: &str, include_stage: bool) -> Resolved {
    let m = mode(include_stage);
    let text = normalize_query(raw);
    match find_counted(ix, &text, m) {
        Ok(node) => Resolved::Found(query_at(ix, text, node, m)),
        Err(stage_only) => not_found(ix, text, m, stage_only),
    }
}

/// The trie node for `text` if it has words counted in mode `m`; otherwise whether
/// the text only occurs in speaker names or stage directions.
fn find_counted(ix: &Index, text: &str, m: usize) -> Result<NodeId, bool> {
    if text.is_empty() || text.contains(char::is_whitespace) {
        return Err(false);
    }
    let node = ix.trie.find(text).ok_or(false)?;
    let n = ix.trie.node(node);
    if n.subtree_words[m] == 0 {
        return Err(m == 0 && n.subtree_words[1] > 0);
    }
    Ok(node)
}

/// A word if one ends at `node` (and is counted), otherwise every word under the prefix.
fn query_at(ix: &Index, text: String, node: NodeId, m: usize) -> Query {
    let n = ix.trie.node(node);
    let word = n.word.filter(|_| n.count[m] > 0);
    let words = match word {
        Some(w) => vec![w],
        None => ix.trie.words_under(node, m),
    };
    Query { text, node, is_word: word.is_some(), words }
}

/// Not found, with close words (one edit for short queries, two for longer ones).
fn not_found(ix: &Index, text: String, m: usize, stage_only: bool) -> Resolved {
    let max = if text.chars().count() <= 4 { 1 } else { 2 };
    let suggestions = if text.is_empty() {
        Vec::new()
    } else {
        ix.trie.suggest(&text, max, 5, m).into_iter().map(|(w, _)| ix.corpus.vocab[w as usize].clone()).collect()
    };
    Resolved::NotFound { query: text, suggestions, stage_only }
}
// ---------------------------------------------------------------------------
// Result types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Location {
    pub work: u16,
    pub work_short: String,
    pub act: u8,
    pub scene: u8,
    pub speaker: Option<String>,
    /// 1-based line number in the downloaded text file.
    pub line_number: u32,
}

#[derive(Clone, Debug)]
pub struct WorkCount {
    pub work: u16,
    pub count: u64,
    /// Counted tokens in the work.
    pub tokens: u64,
    pub per_10k: f64,
}

#[derive(Clone, Debug)]
pub struct GenreCount {
    pub genre: &'static str,
    pub count: u64,
    pub tokens: u64,
    pub per_10k: f64,
}

#[derive(Clone, Debug)]
pub struct SpeakerCount {
    pub name: String,
    pub work_short: String,
    pub count: u64,
    /// Total words this speaker speaks.
    pub speaker_words: u64,
    pub per_1k: f64,
}

#[derive(Clone, Debug)]
pub struct Collocate {
    pub word: String,
    /// Times it occurs within the window.
    pub together: u64,
    /// Its total frequency.
    pub total: u64,
    /// Log-likelihood (G²) of the association; larger is stronger.
    pub ll: f64,
}

#[derive(Clone, Debug)]
pub struct TrieFacts {
    /// Characters in the query.
    pub depth: u16,
    /// Distinct counted words starting with the query (the word itself included).
    pub words_with_prefix: u32,
    /// Words that extend the query (excluding the query word itself).
    pub extensions: u32,
    pub longest_extension: Option<String>,
    /// Other branches at the same point (children of the parent node, minus this one).
    pub siblings: u32,
    /// This branch's share of all occurrences under the parent node.
    pub share_of_parent: f64,
}

#[derive(Clone, Debug)]
pub struct Stats {
    pub query: String,
    pub is_word: bool,
    pub include_stage: bool,
    pub frequency: u64,
    pub corpus_tokens: u64,
    pub per_million: f64,
    /// Rank among all words by frequency (1 = most frequent); words only.
    pub rank: Option<u32>,
    pub vocab_size: u32,
    /// Rank as a percentage of the vocabulary (0.1 = in the top 0.1%).
    pub top_percent: Option<f64>,
    /// Distinct words covered (1 for a word).
    pub distinct_words: u32,
    /// For a prefix: the most frequent words under it.
    pub words: Vec<(String, u64)>,
    pub by_work: Vec<WorkCount>,
    pub by_genre: Vec<GenreCount>,
    pub works_containing: u32,
    /// Gries' deviation of proportions across works: 0 = spread exactly like
    /// the corpus, 1 = all in one tiny work.
    pub dispersion_dp: f64,
    pub top_speakers: Vec<SpeakerCount>,
    /// Speakers with at least [`MIN_SPEAKER_WORDS`] words, by rate.
    pub top_speakers_by_rate: Vec<SpeakerCount>,
    /// Collocates without [`STOPWORDS`].
    pub collocates: Vec<Collocate>,
    /// Collocates including function words.
    pub collocates_all: Vec<Collocate>,
    /// Occurrences in plays by position within the play (start → end).
    pub position_histogram: Vec<u64>,
    pub trie: TrieFacts,
    pub first: Option<Location>,
    pub last: Option<Location>,
    pub hapax: bool,
    /// Short title of the only work it appears in, if just one.
    pub unique_work: Option<String>,
}

// ---------------------------------------------------------------------------
// Computation
// ---------------------------------------------------------------------------

pub fn location(ix: &Index, token: u32) -> Location {
    let seg = &ix.corpus.seg;
    let chunk = &seg.chunks[ix.corpus.token_chunk[token as usize] as usize];
    Location {
        work: chunk.work,
        work_short: seg.works[chunk.work as usize].short.clone(),
        act: chunk.act,
        scene: chunk.scene,
        speaker: chunk.speaker.map(|s| seg.speakers[s as usize].name.clone()),
        line_number: chunk.line + seg.line_offset + 1,
    }
}

pub fn compute(ix: &Index, q: &Query, include_stage: bool) -> Stats {
    let m = mode(include_stage);
    let positions = ix.positions(&q.words, m);
    let f = positions.len() as u64;
    let n = ix.totals[m];
    let occ = Occurrences::tally(ix, &positions);
    let works_containing = to_u32(occ.per_work.iter().filter(|&&c| c > 0).count());
    let (top_speakers, top_speakers_by_rate) = speaker_tables(ix, &occ.per_speaker);
    let rank = q.is_word.then(|| ix.rank[m][q.words[0] as usize]);
    let vocab_size = ix.vocab_size[m];

    Stats {
        query: q.text.clone(),
        is_word: q.is_word,
        include_stage,
        frequency: f,
        corpus_tokens: n,
        per_million: rate(f, n, 1_000_000.0),
        rank,
        vocab_size,
        top_percent: rank.map(|r| 100.0 * f64::from(r) / f64::from(vocab_size.max(1))),
        distinct_words: to_u32(q.words.len()),
        words: prefix_words(ix, q, m),
        by_work: by_work(ix, &occ.per_work, m),
        by_genre: by_genre(ix, &occ.per_work, m),
        works_containing,
        dispersion_dp: dispersion(ix, &occ.per_work, m),
        top_speakers,
        top_speakers_by_rate,
        collocates: collocates(ix, q, &positions, m, 20, true),
        collocates_all: collocates(ix, q, &positions, m, 20, false),
        position_histogram: occ.histogram,
        trie: trie_facts(ix, q, m),
        first: positions.first().map(|&t| location(ix, t)),
        last: positions.last().map(|&t| location(ix, t)),
        hapax: f == 1,
        unique_work: (works_containing == 1).then(|| only_work(ix, &occ.per_work)).flatten(),
    }
}

/// Where the occurrences are: per work, per speaker (spoken text only), and by position within plays.
struct Occurrences {
    per_work: Vec<u64>,
    per_speaker: HashMap<u32, u64>,
    histogram: Vec<u64>,
}

impl Occurrences {
    fn tally(ix: &Index, positions: &[u32]) -> Occurrences {
        let seg = &ix.corpus.seg;
        let mut o = Occurrences {
            per_work: vec![0; seg.works.len()],
            per_speaker: HashMap::new(),
            histogram: vec![0; POSITION_BINS],
        };
        for &t in positions {
            let chunk = &seg.chunks[ix.corpus.token_chunk[t as usize] as usize];
            let w = chunk.work as usize;
            o.per_work[w] += 1;
            if let (Kind::Text, Some(sp)) = (ix.token_kind[t as usize], chunk.speaker) {
                *o.per_speaker.entry(sp).or_default() += 1;
            }
            if ix.is_play(w) {
                o.histogram[position_bin(ix, w, t)] += 1;
            }
        }
        o
    }
}

/// Which of the [`POSITION_BINS`] equal parts of play `w` token `t` falls in.
fn position_bin(ix: &Index, w: usize, t: u32) -> usize {
    let (start, end) = ix.work_ranges[w];
    let frac = f64::from(t - start) / f64::from((end - start).max(1));
    ((frac * POSITION_BINS as f64) as usize).min(POSITION_BINS - 1)
}

/// The query's words (a prefix has many), most frequent first, at most 50.
fn prefix_words(ix: &Index, q: &Query, m: usize) -> Vec<(String, u64)> {
    let mut words: Vec<(String, u64)> =
        q.words.iter().map(|&w| (ix.corpus.vocab[w as usize].clone(), ix.counts[m][w as usize])).collect();
    words.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    words.truncate(50);
    words
}

fn by_work(ix: &Index, per_work: &[u64], m: usize) -> Vec<WorkCount> {
    let row = |(w, &count): (usize, &u64)| {
        let tokens = ix.work_totals[m][w];
        WorkCount { work: to_u16(w), count, tokens, per_10k: rate(count, tokens, 10_000.0) }
    };
    per_work.iter().enumerate().map(row).collect()
}

fn by_genre(ix: &Index, per_work: &[u64], m: usize) -> Vec<GenreCount> {
    let mut genre_counts = [0u64; 5];
    for (w, work) in ix.corpus.seg.works.iter().enumerate() {
        genre_counts[genre_index(work.genre)] += per_work[w];
    }
    let row = |(i, g): (usize, &Genre)| {
        let tokens = ix.genre_totals[m][i];
        GenreCount {
            genre: g.as_str(),
            count: genre_counts[i],
            tokens,
            per_10k: rate(genre_counts[i], tokens, 10_000.0),
        }
    };
    GENRES.iter().enumerate().map(row).collect()
}

/// Gries' DP: half the sum of differences between each work's share of the
/// occurrences and its share of the corpus.
fn dispersion(ix: &Index, per_work: &[u64], m: usize) -> f64 {
    let f: u64 = per_work.iter().sum();
    let n = ix.totals[m];
    if f == 0 || n == 0 {
        return 0.0;
    }
    let diff = |(w, &c): (usize, &u64)| (c as f64 / f as f64 - ix.work_totals[m][w] as f64 / n as f64).abs();
    0.5 * per_work.iter().enumerate().map(diff).sum::<f64>()
}

/// The short title of the first work with an occurrence.
fn only_work(ix: &Index, per_work: &[u64]) -> Option<String> {
    per_work.iter().position(|&c| c > 0).map(|w| ix.corpus.seg.works[w].short.clone())
}

/// The top 10 speakers by count, and by rate among speakers with at least [`MIN_SPEAKER_WORDS`] words.
fn speaker_tables(ix: &Index, per_speaker: &HashMap<u32, u64>) -> (Vec<SpeakerCount>, Vec<SpeakerCount>) {
    let mut speakers: Vec<(u32, u64)> = per_speaker.iter().map(|(&sp, &c)| (sp, c)).collect();
    speakers.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top = speakers.iter().take(10).map(|&(sp, c)| speaker_row(ix, sp, c)).collect();
    let mut by_rate: Vec<SpeakerCount> = speakers
        .iter()
        .filter(|&&(sp, _)| ix.speaker_totals[sp as usize] >= MIN_SPEAKER_WORDS)
        .map(|&(sp, c)| speaker_row(ix, sp, c))
        .collect();
    by_rate.sort_by(|a, b| b.per_1k.total_cmp(&a.per_1k).then(b.count.cmp(&a.count)));
    by_rate.truncate(10);
    (top, by_rate)
}

fn speaker_row(ix: &Index, sp: u32, count: u64) -> SpeakerCount {
    let seg = &ix.corpus.seg;
    let s = &seg.speakers[sp as usize];
    let total = ix.speaker_totals[sp as usize];
    SpeakerCount {
        name: s.name.clone(),
        work_short: seg.works[s.work as usize].short.clone(),
        count,
        speaker_words: total,
        per_1k: rate(count, total, 1000.0),
    }
}

fn rate(count: u64, total: u64, per: f64) -> f64 {
    if total == 0 {
        0.0
    } else {
        count as f64 * per / total as f64
    }
}

fn trie_facts(ix: &Index, q: &Query, m: usize) -> TrieFacts {
    let t = &ix.trie;
    let node = t.node(q.node);
    let parent = t.node(node.parent);
    let siblings = to_u32(parent.children.iter().filter(|&&c| c != q.node && t.node(c).subtree_words[m] > 0).count());
    let longest = t.longest_under(q.node, m).filter(|&l| !(q.is_word && l == q.node)).map(|l| t.prefix_of(l));
    TrieFacts {
        depth: node.depth,
        words_with_prefix: node.subtree_words[m],
        extensions: node.subtree_words[m] - u32::from(q.is_word),
        longest_extension: longest,
        siblings,
        share_of_parent: if q.node == 0 {
            1.0
        } else {
            node.subtree_count[m] as f64 / parent.subtree_count[m].max(1) as f64
        },
    }
}

/// Words that occur within [`WINDOW`] counted tokens of the query more often
/// than chance, ranked by Dunning's log-likelihood. Windows do not cross works.
fn collocates(
    ix: &Index,
    q: &Query,
    positions: &[u32],
    m: usize,
    limit: usize,
    skip_stopwords: bool,
) -> Vec<Collocate> {
    let (together, slots) = co_occurrences(ix, q, positions, m);
    let stopword = |w: u32| skip_stopwords && STOPWORDS.contains(&ix.corpus.vocab[w as usize].as_str());
    let mut out: Vec<Collocate> = together
        .into_iter()
        .filter(|&(w, a)| a >= 3 && !stopword(w))
        .filter_map(|(w, a)| collocate(ix, w, a, slots, m))
        .collect();
    out.sort_by(|a, b| b.ll.total_cmp(&a.ll).then(a.word.cmp(&b.word)));
    out.truncate(limit);
    out
}

/// How often each other word falls in a window around the query, and how many window slots there were.
fn co_occurrences(ix: &Index, q: &Query, positions: &[u32], m: usize) -> (HashMap<u32, u64>, u64) {
    let mut query_words = q.words.clone();
    query_words.sort_unstable();
    let mut together: HashMap<u32, u64> = HashMap::new();
    let mut slots = 0u64;
    for t in positions.iter().flat_map(|&p| window(ix, p, m == 1)) {
        slots += 1;
        let w = ix.corpus.tokens[t as usize];
        if query_words.binary_search(&w).is_err() {
            *together.entry(w).or_default() += 1;
        }
    }
    (together, slots)
}

/// The counted tokens within [`WINDOW`] of position `p` on each side, inside its work.
fn window(ix: &Index, p: u32, include_stage: bool) -> impl Iterator<Item = u32> + '_ {
    let work = ix.corpus.seg.chunks[ix.corpus.token_chunk[p as usize] as usize].work as usize;
    let (start, end) = ix.work_ranges[work];
    let counted = move |t: &u32| ix.token_kind[*t as usize].counted(include_stage);
    let before = (start..p).rev().filter(counted).take(WINDOW);
    let after = (p + 1..end).filter(counted).take(WINDOW);
    before.chain(after)
}

/// Word `w`, seen `a` times in `slots` window slots, if that is more than chance.
fn collocate(ix: &Index, w: u32, a: u64, slots: u64, m: usize) -> Option<Collocate> {
    let n = ix.totals[m] as f64;
    let c2 = ix.counts[m][w as usize] as f64;
    let a_f = a as f64;
    let expected = slots as f64 * c2 / n;
    if a_f <= expected {
        return None;
    }
    let k11 = a_f;
    let k12 = (slots as f64 - a_f).max(0.0);
    let k21 = (c2 - a_f).max(0.0);
    let k22 = (n - k11 - k12 - k21).max(0.0);
    Some(Collocate {
        word: ix.corpus.vocab[w as usize].clone(),
        together: a,
        total: c2 as u64,
        ll: log_likelihood(k11, k12, k21, k22),
    })
}

// Dunning's G² for a 2×2 contingency table.
fn log_likelihood(k11: f64, k12: f64, k21: f64, k22: f64) -> f64 {
    let n = k11 + k12 + k21 + k22;
    let term = |k: f64, row: f64, col: f64| {
        if k > 0.0 && row > 0.0 && col > 0.0 {
            k * (k * n / (row * col)).ln()
        } else {
            0.0
        }
    };
    2.0 * (term(k11, k11 + k12, k11 + k21)
        + term(k12, k11 + k12, k12 + k22)
        + term(k21, k21 + k22, k11 + k21)
        + term(k22, k21 + k22, k12 + k22))
}

// ---------------------------------------------------------------------------
// Concordance (KWIC)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct KwicEntry {
    pub location: Location,
    /// The source line split around the match.
    pub before: String,
    pub matched: String,
    pub after: String,
}

#[derive(Clone, Debug)]
pub struct Kwic {
    pub total: u64,
    pub offset: u64,
    pub entries: Vec<KwicEntry>,
}

pub fn kwic(ix: &Index, q: &Query, include_stage: bool, offset: usize, limit: usize) -> Kwic {
    let positions = ix.positions(&q.words, mode(include_stage));
    let entries = positions.iter().skip(offset).take(limit).map(|&t| kwic_entry(ix, t)).collect();
    Kwic { total: positions.len() as u64, offset: offset as u64, entries }
}

/// `n` concordance lines spread through the corpus, at most one per work while
/// enough works contain the query, in reading order (`offset` is 0, `total` is
/// the number of occurrences). Each line is the middle occurrence of an equal
/// stretch of the occurrences; when that stretch's work is already used, the
/// next unused work (in reading order, wrapping around) gives its middle
/// occurrence instead.
pub fn kwic_sample(ix: &Index, q: &Query, include_stage: bool, n: usize) -> Kwic {
    let positions = ix.positions(&q.words, mode(include_stage));
    let runs = work_runs(ix, &positions);
    let chosen = sample_indices(&runs, positions.len(), n.min(positions.len()));
    let entries = chosen.into_iter().map(|i| kwic_entry(ix, positions[i])).collect();
    Kwic { total: positions.len() as u64, offset: 0, entries }
}

/// One work's stretch of the occurrences: indices `start..end`.
struct Run {
    work: u16,
    start: usize,
    end: usize,
}

/// Occurrences come in reading order and works are contiguous, so each work's
/// occurrences form one run.
fn work_runs(ix: &Index, positions: &[u32]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (i, &t) in positions.iter().enumerate() {
        let work = ix.corpus.seg.chunks[ix.corpus.token_chunk[t as usize] as usize].work;
        match runs.last_mut() {
            Some(r) if r.work == work => r.end = i + 1,
            _ => runs.push(Run { work, start: i, end: i + 1 }),
        }
    }
    runs
}

/// `n` of the `total` occurrence indices, sorted and without repeats.
fn sample_indices(runs: &[Run], total: usize, n: usize) -> Vec<usize> {
    let mut used = vec![false; runs.len()];
    let mut chosen: Vec<usize> = Vec::with_capacity(n);
    for k in 0..n {
        let target = (2 * k + 1) * total / (2 * n);
        match pick(runs, &mut used, target) {
            Some(i) => chosen.push(i),
            // Fewer works than lines: repeat works, avoiding repeated lines.
            None if !chosen.contains(&target) => chosen.push(target),
            None => {}
        }
    }
    chosen.sort_unstable();
    chosen.dedup();
    chosen
}

/// The occurrence shown for `target`: itself if its work is still unused, else the middle
/// of the next unused work's run (wrapping around). `None` once every work is used.
fn pick(runs: &[Run], used: &mut [bool], target: usize) -> Option<usize> {
    let run = runs.iter().position(|r| r.start <= target && target < r.end).unwrap_or(0);
    let r = (0..runs.len()).map(|d| (run + d) % runs.len()).find(|&r| !used[r])?;
    used[r] = true;
    Some(if r == run { target } else { (runs[r].start + runs[r].end - 1) / 2 })
}

fn kwic_entry(ix: &Index, t: u32) -> KwicEntry {
    let corpus = &ix.corpus;
    let ci = corpus.token_chunk[t as usize];
    let chunk = &corpus.seg.chunks[ci as usize];
    let first_token = corpus.token_chunk.partition_point(|&c| c < ci);
    let spans = tokenize_spans(&chunk.text);
    let line = &corpus.seg.lines[chunk.line as usize];
    let (s, e) = spans
        .get(t as usize - first_token)
        .map(|sp| (chunk.start as usize + sp.start, chunk.start as usize + sp.end))
        .unwrap_or((0, 0));
    // Start at the chunk, not the line: the 1994 edition puts the speaker's
    // name at the start of the line ("Ham. To be…"), and the location already
    // names the speaker.
    // Likewise stop at the chunk's end, so a trailing "Exit." stays out.
    let from = (chunk.start as usize).min(s);
    let to = (chunk.start as usize + chunk.text.len()).clamp(e, line.len());
    KwicEntry {
        location: location(ix, t),
        before: line[from..s].trim_start().to_string(),
        matched: line[s..e].to_string(),
        after: line[e..to].trim_end().to_string(),
    }
}

// ---------------------------------------------------------------------------
// Corpus overview
// ---------------------------------------------------------------------------

pub fn corpus_summary(ix: &Index) -> Json {
    let seg = &ix.corpus.seg;
    let works = seg
        .works
        .iter()
        .enumerate()
        .map(|(w, work)| {
            Json::Obj(vec![
                ("id", Json::int(to_u32(w))),
                ("title", Json::str(&work.title)),
                ("short", Json::str(&work.short)),
                ("genre", Json::str(work.genre.as_str())),
                ("year", Json::opt(work.year, Json::int)),
                ("kind", Json::str(work.kind.as_str())),
                ("tokens", Json::Arr(vec![Json::int(ix.work_totals[0][w]), Json::int(ix.work_totals[1][w])])),
            ])
        })
        .collect();
    let zipf = |m: usize| {
        Json::Arr(ix.zipf_curve(m, 60).into_iter().map(|(r, c)| Json::Arr(vec![Json::int(r), Json::int(c)])).collect())
    };
    Json::Obj(vec![
        ("edition", Json::str(seg.edition.as_str())),
        ("tokens", Json::Arr(vec![Json::int(ix.totals[0]), Json::int(ix.totals[1])])),
        ("vocab_size", Json::Arr(vec![Json::int(ix.vocab_size[0]), Json::int(ix.vocab_size[1])])),
        ("works", Json::Arr(works)),
        ("zipf", Json::Arr(vec![zipf(0), zipf(1)])),
    ])
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

impl Location {
    pub fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("work", Json::int(self.work)),
            ("work_short", Json::str(&self.work_short)),
            ("act", Json::int(self.act)),
            ("scene", Json::int(self.scene)),
            ("speaker", Json::opt(self.speaker.as_deref(), Json::str)),
            ("line_number", Json::int(self.line_number)),
        ])
    }
}

impl SpeakerCount {
    fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("name", Json::str(&self.name)),
            ("work_short", Json::str(&self.work_short)),
            ("count", Json::int(self.count)),
            ("speaker_words", Json::int(self.speaker_words)),
            ("per_1k", Json::num(self.per_1k)),
        ])
    }
}

impl Stats {
    pub fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("found", Json::Bool(true)),
            ("query", Json::str(&self.query)),
            ("is_word", Json::Bool(self.is_word)),
            ("include_stage", Json::Bool(self.include_stage)),
            ("frequency", Json::int(self.frequency)),
            ("corpus_tokens", Json::int(self.corpus_tokens)),
            ("per_million", Json::num(self.per_million)),
            ("rank", Json::opt(self.rank, Json::int)),
            ("vocab_size", Json::int(self.vocab_size)),
            ("top_percent", Json::opt(self.top_percent, Json::num)),
            ("distinct_words", Json::int(self.distinct_words)),
            (
                "words",
                Json::Arr(self.words.iter().map(|(w, c)| Json::Arr(vec![Json::str(w), Json::int(*c)])).collect()),
            ),
            (
                "by_work",
                Json::Arr(
                    self.by_work
                        .iter()
                        .map(|w| {
                            Json::Obj(vec![
                                ("work", Json::int(w.work)),
                                ("count", Json::int(w.count)),
                                ("tokens", Json::int(w.tokens)),
                                ("per_10k", Json::num(w.per_10k)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "by_genre",
                Json::Arr(
                    self.by_genre
                        .iter()
                        .map(|g| {
                            Json::Obj(vec![
                                ("genre", Json::str(g.genre)),
                                ("count", Json::int(g.count)),
                                ("tokens", Json::int(g.tokens)),
                                ("per_10k", Json::num(g.per_10k)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("works_containing", Json::int(self.works_containing)),
            ("dispersion_dp", Json::num(self.dispersion_dp)),
            ("top_speakers", Json::Arr(self.top_speakers.iter().map(SpeakerCount::to_json).collect())),
            ("top_speakers_by_rate", Json::Arr(self.top_speakers_by_rate.iter().map(SpeakerCount::to_json).collect())),
            ("collocates", collocates_json(&self.collocates)),
            ("collocates_all", collocates_json(&self.collocates_all)),
            ("position_histogram", Json::Arr(self.position_histogram.iter().map(|&c| Json::int(c)).collect())),
            (
                "trie",
                Json::Obj(vec![
                    ("depth", Json::int(self.trie.depth)),
                    ("words_with_prefix", Json::int(self.trie.words_with_prefix)),
                    ("extensions", Json::int(self.trie.extensions)),
                    ("longest_extension", Json::opt(self.trie.longest_extension.as_deref(), Json::str)),
                    ("siblings", Json::int(self.trie.siblings)),
                    ("share_of_parent", Json::num(self.trie.share_of_parent)),
                ]),
            ),
            ("first", Json::opt(self.first.as_ref(), Location::to_json)),
            ("last", Json::opt(self.last.as_ref(), Location::to_json)),
            ("hapax", Json::Bool(self.hapax)),
            ("unique_work", Json::opt(self.unique_work.as_deref(), Json::str)),
        ])
    }
}

fn collocates_json(list: &[Collocate]) -> Json {
    Json::Arr(
        list.iter()
            .map(|c| {
                Json::Obj(vec![
                    ("word", Json::str(&c.word)),
                    ("together", Json::int(c.together)),
                    ("total", Json::int(c.total)),
                    ("ll", Json::num(c.ll)),
                ])
            })
            .collect(),
    )
}

impl Kwic {
    pub fn to_json(&self) -> Json {
        Json::Obj(vec![
            ("total", Json::int(self.total)),
            ("offset", Json::int(self.offset)),
            (
                "entries",
                Json::Arr(
                    self.entries
                        .iter()
                        .map(|e| {
                            Json::Obj(vec![
                                ("location", e.location.to_json()),
                                ("before", Json::str(&e.before)),
                                ("matched", Json::str(&e.matched)),
                                ("after", Json::str(&e.after)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }
}

pub fn not_found_json(query: &str, suggestions: &[String], stage_only: bool) -> Json {
    Json::Obj(vec![
        ("found", Json::Bool(false)),
        ("query", Json::str(query)),
        ("suggestions", Json::Arr(suggestions.iter().map(Json::str).collect())),
        ("stage_only", Json::Bool(stage_only)),
    ])
}
