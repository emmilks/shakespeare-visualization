//! Dashboard statistics for a search: a whole word (`love`) or, when the input
//! is not a counted word, a prefix (`lov` → every word starting with "lov").

use std::collections::HashMap;

use crate::freq_hist::{freq_bins, FreqBin};
use crate::ids::{to_u16, to_u32};
use crate::index::{genre_index, mode, Index, GENRES};
use crate::json;
use crate::profile::Profile;
use crate::segment::Kind;
use crate::tokenize::{normalize_query, tokenize_spans};
use crate::trie::NodeId;
use crate::works::Genre;
use serde::Serialize;

/// Bins in the position histogram (within a play, or within a book).
pub const POSITION_BINS: usize = 20;
/// Tokens on each side considered for collocates.
pub const WINDOW: usize = 4;
/// Speakers need this many spoken words to appear in the by-rate ranking.
pub const MIN_SPEAKER_WORDS: u64 = 1000;

/// Function words left out of the main collocate list, which otherwise fills up
/// with "i", "my", "the", and of the corpus's most frequent words: Early Modern
/// English first, then modern English for other texts (from "also").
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
    "also", "another", "among", "around", "because", "before", "behind", "below", "beneath", "between", "beyond",
    "both", "cannot", "can't", "couldn't", "didn't", "doesn't", "don't", "during", "each", "either", "else", "ere",
    "even", "ever", "every", "few", "further", "having", "himself", "herself", "however", "i'd", "i've", "itself",
    "just", "many", "neither", "none", "off", "once", "one", "only", "onto", "other", "others", "ought", "over", "own",
    "perhaps", "quite", "rather", "same", "several", "since", "still", "though", "through", "till", "toward",
    "towards", "under", "unless", "until", "whether", "whose", "within", "without", "yourself", "won't", "wouldn't",
    "isn't", "wasn't", "weren't", "hasn't", "haven't", "hadn't", "you're", "you've", "you'll", "he's", "she's",
    "that's", "there's", "we're", "they're", "we've", "they've", "we'll", "they'll", "down", "out", "although",
    "across",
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
    let node = find_one_word(ix, text).ok_or(false)?;
    let n = ix.trie.node(node);
    if n.subtree_words[m] == 0 {
        return Err(m == 0 && n.subtree_words[1] > 0);
    }
    Ok(node)
}

/// The trie node for `text`, if it is one word (not empty, no spaces) or a prefix of one.
fn find_one_word(ix: &Index, text: &str) -> Option<NodeId> {
    let one_word = !text.is_empty() && !text.contains(char::is_whitespace);
    one_word.then(|| ix.trie.find(text)).flatten()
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

#[derive(Clone, Debug, Serialize)]
pub struct Location {
    pub work: u16,
    pub work_short: String,
    pub act: u8,
    pub scene: u32,
    pub speaker: Option<String>,
    /// 1-based line number in the downloaded text file.
    pub line_number: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkCount {
    pub work: u16,
    pub count: u64,
    /// Counted tokens in the work.
    pub tokens: u64,
    #[serde(serialize_with = "json::num")]
    pub per_10k: f64,
}

/// A word's count in one section of a text read with the generic profile.
#[derive(Clone, Debug, Serialize)]
pub struct SectionCount {
    /// Section number, in reading order from 1.
    pub section: u32,
    /// Its heading as in the text (`CHAPTER 1.`), or `Part N`.
    pub name: String,
    pub count: u64,
    /// Counted tokens in the section.
    pub tokens: u64,
    #[serde(serialize_with = "json::num")]
    pub per_10k: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct GenreCount {
    pub genre: &'static str,
    pub count: u64,
    pub tokens: u64,
    #[serde(serialize_with = "json::num")]
    pub per_10k: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SpeakerCount {
    pub name: String,
    pub work_short: String,
    pub count: u64,
    /// Total words this speaker speaks.
    pub speaker_words: u64,
    #[serde(serialize_with = "json::num")]
    pub per_1k: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Collocate {
    pub word: String,
    /// Times it occurs within the window.
    pub together: u64,
    /// Its total frequency.
    pub total: u64,
    /// Log-likelihood (G²) of the association; larger is stronger.
    #[serde(serialize_with = "json::num")]
    pub ll: f64,
}

#[derive(Clone, Debug, Serialize)]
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
    #[serde(serialize_with = "json::num")]
    pub share_of_parent: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Stats {
    pub query: String,
    pub is_word: bool,
    pub include_stage: bool,
    pub frequency: u64,
    pub corpus_tokens: u64,
    #[serde(serialize_with = "json::num")]
    pub per_million: f64,
    /// Rank among all words by frequency (1 = most frequent); words only.
    pub rank: Option<u32>,
    pub vocab_size: u32,
    /// Rank as a percentage of the vocabulary (0.1 = in the top 0.1%).
    #[serde(serialize_with = "json::opt_num")]
    pub top_percent: Option<f64>,
    /// Distinct words covered (1 for a word).
    pub distinct_words: u32,
    /// For a prefix: the most frequent words under it.
    pub words: Vec<(String, u64)>,
    pub by_work: Vec<WorkCount>,
    pub by_genre: Vec<GenreCount>,
    /// Per section with counted tokens, in reading order; empty for Shakespeare.
    pub by_section: Vec<SectionCount>,
    pub works_containing: u32,
    /// Gries' deviation of proportions across works (a book's sections): 0 = spread
    /// exactly like the corpus, 1 = all in one tiny work or section.
    #[serde(serialize_with = "json::num")]
    pub dispersion_dp: f64,
    pub top_speakers: Vec<SpeakerCount>,
    /// Speakers with at least [`MIN_SPEAKER_WORDS`] words, by rate.
    pub top_speakers_by_rate: Vec<SpeakerCount>,
    /// Collocates without [`STOPWORDS`].
    pub collocates: Vec<Collocate>,
    /// Collocates including function words.
    pub collocates_all: Vec<Collocate>,
    /// Occurrences in plays and books by position within the work (start → end).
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
        by_section: by_section(ix, &occ.per_section, m),
        works_containing,
        dispersion_dp: dispersion(ix, &occ, m),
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

/// Where the occurrences are: per work, per section, per speaker (spoken text only), and by position within works.
struct Occurrences {
    per_work: Vec<u64>,
    per_section: Vec<u64>,
    per_speaker: HashMap<u32, u64>,
    histogram: Vec<u64>,
}

impl Occurrences {
    fn tally(ix: &Index, positions: &[u32]) -> Occurrences {
        let seg = &ix.corpus.seg;
        let mut o = Occurrences {
            per_work: vec![0; seg.works.len()],
            per_section: vec![0; ix.sections.len()],
            per_speaker: HashMap::new(),
            histogram: vec![0; POSITION_BINS],
        };
        for &t in positions {
            o.add(ix, t);
        }
        o
    }

    /// Counts the occurrence at token `t`.
    fn add(&mut self, ix: &Index, t: u32) {
        let chunk = &ix.corpus.seg.chunks[ix.corpus.token_chunk[t as usize] as usize];
        let w = chunk.work as usize;
        self.per_work[w] += 1;
        if let Some(c) = self.per_section.get_mut(chunk.scene as usize) {
            *c += 1;
        }
        if let (Kind::Text, Some(sp)) = (ix.token_kind[t as usize], chunk.speaker) {
            *self.per_speaker.entry(sp).or_default() += 1;
        }
        if ix.has_positions(w) {
            self.histogram[position_bin(ix, w, t)] += 1;
        }
    }
}

/// Which of the [`POSITION_BINS`] equal parts of work `w` token `t` falls in.
fn position_bin(ix: &Index, w: usize, t: u32) -> usize {
    let (start, end) = ix.position_range(w);
    let frac = f64::from(t.saturating_sub(start)) / f64::from(end.saturating_sub(start).max(1));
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

/// Sections with counted tokens, in reading order.
fn by_section(ix: &Index, per_section: &[u64], m: usize) -> Vec<SectionCount> {
    let row = |(i, &count): (usize, &u64)| {
        let tokens = ix.sections.totals[m][i];
        let name = ix.sections.names[i].clone();
        // There are no more sections than lines, and line numbers are u32.
        let section = to_u32(i);
        (tokens > 0).then(|| SectionCount { section, name, count, tokens, per_10k: rate(count, tokens, 10_000.0) })
    };
    per_section.iter().enumerate().filter_map(row).collect()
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

/// Gries' DP across the works, or across a book's sections (a single work would always give 0).
fn dispersion(ix: &Index, occ: &Occurrences, m: usize) -> f64 {
    if ix.sections.is_empty() {
        deviation_of_proportions(&occ.per_work, &ix.work_totals[m], ix.totals[m])
    } else {
        deviation_of_proportions(&occ.per_section, &ix.sections.totals[m], ix.totals[m])
    }
}

/// Gries' DP: half the sum of differences between each part's share of the
/// occurrences and its share (`sizes` of `n` tokens) of the corpus.
fn deviation_of_proportions(counts: &[u64], sizes: &[u64], n: u64) -> f64 {
    let f: u64 = counts.iter().sum();
    if f == 0 || n == 0 {
        return 0.0;
    }
    let diff = |(&c, &size): (&u64, &u64)| (c as f64 / f as f64 - size as f64 / n as f64).abs();
    0.5 * counts.iter().zip(sizes).map(diff).sum::<f64>()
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

#[derive(Clone, Debug, Serialize)]
pub struct KwicEntry {
    pub location: Location,
    /// The source line split around the match.
    pub before: String,
    pub matched: String,
    pub after: String,
}

#[derive(Clone, Debug, Serialize)]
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

/// One work in the corpus overview.
#[derive(Serialize)]
struct WorkInfo<'a> {
    id: u32,
    title: &'a str,
    short: &'a str,
    genre: &'static str,
    year: Option<u16>,
    kind: &'static str,
    /// Who wrote it, when known.
    author: Option<&'a str>,
    /// Who translated it, when known.
    translator: Option<&'a str>,
    /// Counted tokens per mode.
    tokens: [u64; 2],
}

/// One of the corpus's most or least frequent words.
#[derive(Clone, Debug, Serialize)]
pub struct TopWord {
    pub word: String,
    pub count: u64,
    /// Occurrences per 10,000 counted words.
    #[serde(serialize_with = "json::num")]
    pub per_10k: f64,
}

/// Words shown in the overview's most- and least-frequent lists.
pub const TOP_WORDS: usize = 5;

/// The `n` most frequent words counted in mode `m`, without [`STOPWORDS`] (the same function words "Often near"
/// leaves out), most frequent first (ties: first seen first).
pub fn top_words(ix: &Index, m: usize, n: usize) -> Vec<TopWord> {
    ranked(ix, m, n, |a, b| b.cmp(&a))
}

/// The `n` least frequent words counted in mode `m`, without [`STOPWORDS`], least frequent first (ties: first seen
/// first). Most words occur once, so these are usually the first words in the text that occur only once.
pub fn rare_words(ix: &Index, m: usize, n: usize) -> Vec<TopWord> {
    ranked(ix, m, n, |a, b| a.cmp(&b))
}

/// How many words counted in mode `m`, without [`STOPWORDS`], occur exactly once.
pub fn once_count(ix: &Index, m: usize) -> u64 {
    content_words(ix, m).filter(|&w| ix.counts[m][w] == 1).map(|_| 1u64).sum()
}

/// The ids of the words counted in mode `m`, without [`STOPWORDS`], in first-seen order.
pub(crate) fn content_words(ix: &Index, m: usize) -> impl Iterator<Item = usize> + '_ {
    let counts = &ix.counts[m];
    (0..counts.len()).filter(move |&w| counts[w] > 0 && !STOPWORDS.contains(&ix.corpus.vocab[w].as_str()))
}

/// The first `n` content words of mode `m` sorted by count with `by`, ties in first-seen order.
fn ranked(ix: &Index, m: usize, n: usize, by: fn(u64, u64) -> std::cmp::Ordering) -> Vec<TopWord> {
    let counts = &ix.counts[m];
    let mut order: Vec<usize> = content_words(ix, m).collect();
    order.sort_by(|&a, &b| by(counts[a], counts[b]).then(a.cmp(&b)));
    let row = |w: usize| TopWord {
        word: ix.corpus.vocab[w].clone(),
        count: counts[w],
        per_10k: rate(counts[w], ix.totals[m], 10_000.0),
    };
    order.into_iter().take(n).map(row).collect()
}

/// The corpus overview: profile, edition, warnings (e.g. skipped words in an upload), totals per mode, works, the
/// most and least frequent words and Zipf curve samples.
#[derive(Serialize)]
struct Summary<'a> {
    profile: Profile,
    edition: &'static str,
    warnings: &'a [String],
    tokens: [u64; 2],
    vocab_size: [u32; 2],
    works: Vec<WorkInfo<'a>>,
    /// The [`TOP_WORDS`] most frequent words per mode, without function words.
    top_words: [Vec<TopWord>; 2],
    /// The [`TOP_WORDS`] least frequent words per mode, without function words.
    rare_words: [Vec<TopWord>; 2],
    /// Per mode, how many words (without function words) occur exactly once.
    once: [u64; 2],
    /// The word-frequency histogram per mode (see [`crate::freq_hist`]).
    freq_bins: [Vec<FreqBin>; 2],
    zipf: [Vec<(u32, u64)>; 2],
}

/// The corpus overview as JSON (the private `Summary` struct lists its fields).
pub fn corpus_summary(ix: &Index) -> String {
    let seg = &ix.corpus.seg;
    let works = seg
        .works
        .iter()
        .enumerate()
        .map(|(w, work)| WorkInfo {
            id: to_u32(w),
            title: &work.title,
            short: &work.short,
            genre: work.genre.as_str(),
            year: work.year,
            kind: work.kind.as_str(),
            author: work.author.as_deref(),
            translator: work.translator.as_deref(),
            tokens: [ix.work_totals[0][w], ix.work_totals[1][w]],
        })
        .collect();
    json::to_string(&Summary {
        profile: seg.profile,
        edition: seg.edition.as_str(),
        warnings: &seg.warnings,
        tokens: ix.totals,
        vocab_size: ix.vocab_size,
        works,
        top_words: [top_words(ix, 0, TOP_WORDS), top_words(ix, 1, TOP_WORDS)],
        rare_words: [rare_words(ix, 0, TOP_WORDS), rare_words(ix, 1, TOP_WORDS)],
        once: [once_count(ix, 0), once_count(ix, 1)],
        freq_bins: [freq_bins(ix, 0), freq_bins(ix, 1)],
        zipf: [ix.zipf_curve(0, 60), ix.zipf_curve(1, 60)],
    })
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/// A found result: `{"found": true}` followed by the result's own fields.
#[derive(Serialize)]
struct Found<'a, T> {
    found: bool,
    #[serde(flatten)]
    result: &'a T,
}

impl Stats {
    /// `{"found": true, ...}`, the answer the browser gets.
    pub fn to_json(&self) -> String {
        json::to_string(&Found { found: true, result: self })
    }
}

impl Kwic {
    pub fn to_json(&self) -> String {
        json::to_string(self)
    }
}

#[derive(Serialize)]
struct NotFound<'a> {
    found: bool,
    query: &'a str,
    suggestions: &'a [String],
    stage_only: bool,
}

/// `{"found": false, query, suggestions, stage_only}`.
pub fn not_found_json(query: &str, suggestions: &[String], stage_only: bool) -> String {
    json::to_string(&NotFound { found: false, query, suggestions, stage_only })
}

#[derive(Serialize)]
struct Completion<'a> {
    word: &'a str,
    count: u64,
}

/// The `limit` most frequent words starting with `prefix`, as `[{word, count}]`.
pub fn completions_json(ix: &Index, prefix: &str, limit: usize, include_stage: bool) -> String {
    let p = normalize_query(prefix);
    let items = ix.trie.completions(&p, limit, mode(include_stage));
    let vocab = &ix.corpus.vocab;
    let list: Vec<Completion> =
        items.into_iter().filter_map(|(w, count)| Some(Completion { word: vocab.get(w as usize)?, count })).collect();
    json::to_string(&list)
}
