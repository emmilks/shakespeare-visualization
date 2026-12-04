//! `cargo run -p ingest -- stats WORD` and `complete PREFIX`: print what the
//! dashboard will show, computed from `corpus.bin` exactly as the browser will.

use corpus::stats::{self, Location, Resolved, SpeakerCount, Stats};
use corpus::Index;

#[derive(Debug, PartialEq)]
pub struct StatsArgs {
    pub query: String,
    pub stage: bool,
    pub json: bool,
    pub kwic: usize,
}

pub fn run_stats(ix: &Index, a: &StatsArgs) -> String {
    match stats::resolve(ix, &a.query, a.stage) {
        Resolved::NotFound { query, suggestions, stage_only } => not_found(&query, &suggestions, stage_only, a.json),
        Resolved::Found(q) => {
            let st = stats::compute(ix, &q, a.stage);
            let kw = stats::kwic(ix, &q, a.stage, 0, a.kwic);
            if a.json {
                format!("{{\"stats\":{},\"kwic\":{}}}", st.to_json(), kw.to_json())
            } else {
                render(ix, &st, &kw)
            }
        }
    }
}

fn not_found(query: &str, suggestions: &[String], stage_only: bool, json: bool) -> String {
    if json {
        return stats::not_found_json(query, suggestions, stage_only);
    }
    let mut s = format!("\"{query}\" is not in the corpus");
    if stage_only {
        s.push_str(" as spoken text; it only occurs in speaker names or stage directions (try --stage)");
    }
    s.push('.');
    if !suggestions.is_empty() {
        s.push_str(&format!(" Did you mean: {}?", suggestions.join(", ")));
    }
    s
}

pub fn run_complete(ix: &Index, prefix: &str, stage: bool) -> String {
    let p = corpus::tokenize::normalize_query(prefix);
    let m = corpus::index::mode(stage);
    let found = ix.trie.completions(&p, 20, m);
    if found.is_empty() {
        return format!("No words start with \"{p}\".");
    }
    let mut s = format!("Most frequent words starting with \"{p}\":\n");
    for (w, c) in found {
        s.push_str(&format!("  {:<20} {:>8}\n", ix.corpus.vocab[w as usize], thousands(c)));
    }
    s
}

/// `1234567` → `1,234,567`.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let groups: Vec<&str> = digits.as_bytes().rchunks(3).rev().filter_map(|g| std::str::from_utf8(g).ok()).collect();
    groups.join(",")
}

/// "Hamlet 3.1, HAMLET (line 1234)"; prologues, sonnet numbers and poems as fits.
fn place(ix: &Index, l: &Location) -> String {
    let work = &ix.corpus.seg.works[l.work as usize];
    let mut s = l.work_short.clone();
    match work.kind {
        corpus::WorkKind::Play if l.act > 0 => {
            s.push_str(&format!(" {}.{}", l.act, l.scene));
        }
        corpus::WorkKind::Play => s.push_str(" (prologue/induction)"),
        _ if l.scene > 0 => {
            s.push_str(&format!(" §{}", l.scene));
        }
        _ => {}
    }
    if let Some(sp) = &l.speaker {
        s.push_str(&format!(", {sp}"));
    }
    s.push_str(&format!(" (line {})", l.line_number));
    s
}

fn speakers_table(out: &mut String, rows: &[SpeakerCount]) {
    for r in rows {
        out.push_str(&format!(
            "  {:<22} {:<26} {:>6}  {:>6.2} per 1k of {} words\n",
            truncate(&r.name, 22),
            truncate(&r.work_short, 26),
            thousands(r.count),
            r.per_1k,
            thousands(r.speaker_words)
        ));
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n - 1).collect();
        t.push('…');
        t
    }
}

fn sparkline(values: &[u64]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    values
        .iter()
        .map(|&v| {
            // 0..=7, since no value exceeds `max`.
            let level = (v * 7 + max / 2) / max;
            usize::try_from(level).ok().and_then(|i| BARS.get(i)).copied().unwrap_or('█')
        })
        .collect()
}

fn render(ix: &Index, s: &Stats, kw: &stats::Kwic) -> String {
    let mut o = String::new();
    heading(&mut o, ix, s);
    overview(&mut o, ix, s);
    trie_facts(&mut o, s);
    distribution(&mut o, ix, s);
    speakers_and_collocates(&mut o, s);
    concordance(&mut o, ix, kw);
    o
}

fn heading(o: &mut String, ix: &Index, s: &Stats) {
    let what = if s.is_word { "word".to_string() } else { format!("prefix, {} words", s.distinct_words) };
    let mode = if s.include_stage {
        "including speaker names and stage directions"
    } else {
        "spoken text only (add --stage to include speaker names and stage directions)"
    };
    o.push_str(&format!("\"{}\" — {what} · {mode}\n", s.query));
    o.push_str(&format!(
        "Corpus: {} ({} counted words)\n\n",
        ix.corpus.seg.edition.as_str(),
        thousands(s.corpus_tokens)
    ));
}

/// Occurrences, spread across works, and the first and last occurrence.
fn overview(o: &mut String, ix: &Index, s: &Stats) {
    frequency(o, s);
    o.push_str(&format!(
        "  Works         appears in {} of {}; dispersion DP {:.3} (0 = spread like the corpus, 1 = concentrated)\n",
        s.works_containing,
        ix.corpus.seg.works.len(),
        s.dispersion_dp
    ));
    rarity(o, s);
    first_and_last(o, ix, s);
}

/// How often the query occurs, and its rank when it is one word.
fn frequency(o: &mut String, s: &Stats) {
    o.push_str(&format!("  Occurrences   {}  ({:.1} per million words", thousands(s.frequency), s.per_million));
    if let (Some(r), Some(p)) = (s.rank, s.top_percent) {
        o.push_str(&format!(
            "; rank {} of {}, top {:.2}%",
            thousands(u64::from(r)),
            thousands(u64::from(s.vocab_size)),
            p
        ));
    }
    o.push_str(")\n");
}

/// Whether the query is unique to one work, or occurs only once.
fn rarity(o: &mut String, s: &Stats) {
    if let Some(w) = &s.unique_work {
        o.push_str(&format!("  Unique to     {w}\n"));
    }
    if s.hapax {
        o.push_str("  Hapax         occurs exactly once in the corpus\n");
    }
}

fn first_and_last(o: &mut String, ix: &Index, s: &Stats) {
    for (label, l) in [("First", &s.first), ("Last ", &s.last)] {
        if let Some(l) = l {
            o.push_str(&format!("  {label}         {}\n", place(ix, l)));
        }
    }
}

/// The query's place in the trie, and for a prefix the words under it.
fn trie_facts(o: &mut String, s: &Stats) {
    let t = &s.trie;
    o.push_str("\nTRIE\n");
    o.push_str(&format!(
        "  Depth {} · {} words start with \"{}\" · {} extend it\n",
        t.depth,
        thousands(u64::from(t.words_with_prefix)),
        s.query,
        thousands(u64::from(t.extensions))
    ));
    o.push_str(&format!(
        "  Longest extension: {} · {} sibling branches · {:.1}% of occurrences under its parent prefix\n",
        t.longest_extension.as_deref().unwrap_or("—"),
        t.siblings,
        t.share_of_parent * 100.0
    ));
    if s.is_word {
        return;
    }
    o.push_str(&format!("\nWORDS UNDER THE PREFIX (top {})\n", s.words.len().min(15)));
    for (w, c) in s.words.iter().take(15) {
        o.push_str(&format!("  {:<24} {:>8}\n", w, thousands(*c)));
    }
}

/// By genre, and the works with the highest rate.
fn distribution(o: &mut String, ix: &Index, s: &Stats) {
    o.push_str("\nBY GENRE\n");
    for g in &s.by_genre {
        o.push_str(&format!("  {:<8} {:>8}  {:>7.2} per 10k words\n", g.genre, thousands(g.count), g.per_10k));
    }
    let mut works: Vec<_> = s.by_work.iter().filter(|w| w.count > 0).collect();
    works.sort_by(|a, b| b.per_10k.total_cmp(&a.per_10k));
    o.push_str(&format!("\nBY WORK (highest rate first, top 12 of {})\n", works.len()));
    for w in works.iter().take(12) {
        let work = &ix.corpus.seg.works[w.work as usize];
        o.push_str(&format!(
            "  {:<30} {:>6} {:>7.2} per 10k  ({}, {})\n",
            truncate(&work.short, 30),
            thousands(w.count),
            w.per_10k,
            work.genre.as_str(),
            work.year.map_or("?".into(), |y| format!("c. {y}"))
        ));
    }
}

/// Top speakers, collocates and the position-in-play histogram.
fn speakers_and_collocates(o: &mut String, s: &Stats) {
    o.push_str("\nTOP SPEAKERS (by count)\n");
    speakers_table(o, &s.top_speakers);
    o.push_str(&format!("\nTOP SPEAKERS (by rate, speakers with ≥ {} words)\n", stats::MIN_SPEAKER_WORDS));
    speakers_table(o, &s.top_speakers_by_rate);

    o.push_str(&format!("\nCOLLOCATES (within {} words, log-likelihood; function words left out)\n", stats::WINDOW));
    for c in s.collocates.iter().take(15) {
        o.push_str(&format!(
            "  {:<16} together {:>5} of {:>7}   G² {:>8.1}\n",
            c.word,
            thousands(c.together),
            thousands(c.total),
            c.ll
        ));
    }
    let all: Vec<&str> = s.collocates_all.iter().take(10).map(|c| c.word.as_str()).collect();
    o.push_str(&format!("  (with function words: {})\n", all.join(", ")));

    o.push_str(&format!("\nPOSITION WITHIN PLAYS (start → end, {} bins)\n", stats::POSITION_BINS));
    o.push_str(&format!("  {}  {:?}\n", sparkline(&s.position_histogram), s.position_histogram));
}

/// The first lines, with up to 40 characters of context on the left.
fn concordance(o: &mut String, ix: &Index, kw: &stats::Kwic) {
    if kw.entries.is_empty() {
        return;
    }
    o.push_str(&format!("\nCONCORDANCE (first {} of {})\n", kw.entries.len(), thousands(kw.total)));
    for e in &kw.entries {
        let chars: Vec<char> = e.before.chars().collect();
        let keep = chars.len().saturating_sub(40);
        let left: String = chars[keep..].iter().collect();
        let left = if keep > 0 { format!("…{left}") } else { left };
        o.push_str(&format!(
            "  {:>41}[{}]{:<41}  {}\n",
            left,
            e.matched,
            truncate(&e.after, 41),
            place(ix, &e.location)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::fixture_index;

    fn stats_text(ix: &Index, query: &str, stage: bool) -> String {
        run_stats(ix, &StatsArgs { query: query.into(), stage, json: false, kwic: 10 })
    }

    #[test]
    fn a_word_gets_the_full_report() {
        let ix = fixture_index();
        let out = stats_text(&ix, "love", false);
        assert!(out.starts_with("\"love\" — word · spoken text only"), "{out}");
        for section in [
            "Occurrences",
            "TRIE",
            "BY GENRE",
            "BY WORK",
            "TOP SPEAKERS",
            "COLLOCATES",
            "POSITION WITHIN PLAYS",
            "CONCORDANCE",
        ] {
            assert!(out.contains(section), "missing {section}");
        }
        assert!(out.contains("[love]"), "the match is marked in the concordance");
        assert!(out.contains("Romeo and Juliet 1.1, ROMEO"), "{out}");
    }

    #[test]
    fn places_name_prologues_sonnets_and_poems() {
        let ix = fixture_index();
        assert!(stats_text(&ix, "households", false).contains("(prologue/induction), CHORUS"));
        assert!(stats_text(&ix, "creatures", false).contains("Sonnets §1"));
        let poem = stats_text(&ix, "sun", false);
        assert!(poem.contains("Unique to     Venus and Adonis") && poem.contains("Hapax"), "{poem}");
    }

    #[test]
    fn a_prefix_lists_its_words() {
        let ix = fixture_index();
        let out = stats_text(&ix, "lov", true);
        assert!(out.contains("prefix, ") && out.contains("including speaker names"), "{out}");
        assert!(out.contains("WORDS UNDER THE PREFIX"));
    }

    #[test]
    fn not_found_suggests_and_points_to_stage_text() {
        let ix = fixture_index();
        assert!(stats_text(&ix, "lvoe", false).starts_with("\"lvoe\" is not in the corpus. Did you mean: love"));
        let stage_only = stats_text(&ix, "exeunt", false);
        assert!(stage_only.contains("(try --stage)"), "{stage_only}");
        let json = run_stats(&ix, &StatsArgs { query: "zzzz".into(), stage: false, json: true, kwic: 10 });
        assert!(json.starts_with('{') && json.contains("\"found\":false"), "{json}");
    }

    #[test]
    fn json_has_stats_and_kwic() {
        let ix = fixture_index();
        let json = run_stats(&ix, &StatsArgs { query: "love".into(), stage: false, json: true, kwic: 1 });
        assert!(json.starts_with("{\"stats\":{") && json.contains(",\"kwic\":{"), "{json}");
    }

    #[test]
    fn completions_by_frequency() {
        let ix = fixture_index();
        assert!(run_complete(&ix, "LO", false).starts_with("Most frequent words starting with \"lo\":\n  lo"));
        assert_eq!(run_complete(&ix, "zzz", false), "No words start with \"zzz\".");
    }

    #[test]
    fn helpers_format_numbers_and_text() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
        assert_eq!(sparkline(&[0, 5, 10]), "▁▅█");
    }

    #[test]
    fn long_left_context_is_cut() {
        let ix = fixture_index();
        let mut o = String::new();
        let q = match stats::resolve(&ix, "end", false) {
            Resolved::Found(q) => q,
            Resolved::NotFound { .. } => panic!("\"end\" is in the fixture"),
        };
        let mut kw = stats::kwic(&ix, &q, false, 0, 1);
        kw.entries[0].before = "x".repeat(50);
        concordance(&mut o, &ix, &kw);
        assert!(o.contains(&format!("…{}[", "x".repeat(40))), "{o}");
    }
}
