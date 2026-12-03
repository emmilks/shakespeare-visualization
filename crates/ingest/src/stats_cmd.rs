//! `cargo run -p ingest -- stats WORD` and `complete PREFIX`: print what the
//! dashboard will show, computed from `corpus.bin` exactly as the browser will.

use std::fmt::Write as _;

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
        Resolved::NotFound { query, suggestions, stage_only } => {
            if a.json {
                return stats::not_found_json(&query, &suggestions, stage_only).to_string();
            }
            let mut s = format!("\"{query}\" is not in the corpus");
            if stage_only {
                s.push_str(" as spoken text; it only occurs in speaker names or stage directions (try --stage)");
            }
            s.push('.');
            if !suggestions.is_empty() {
                let _ = write!(s, " Did you mean: {}?", suggestions.join(", "));
            }
            s
        }
        Resolved::Found(q) => {
            let st = stats::compute(ix, &q, a.stage);
            let kw = stats::kwic(ix, &q, a.stage, 0, a.kwic);
            if a.json {
                return format!(
                    "{{\"stats\":{},\"kwic\":{}}}",
                    st.to_json(),
                    kw.to_json()
                );
            }
            render(ix, &st, &kw)
        }
    }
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
        let _ = writeln!(s, "  {:<20} {:>8}", ix.corpus.vocab[w as usize], thousands(c));
    }
    s
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn place(ix: &Index, l: &Location) -> String {
    let work = &ix.corpus.seg.works[l.work as usize];
    let mut s = l.work_short.clone();
    match work.kind {
        corpus::WorkKind::Play if l.act > 0 => {
            let _ = write!(s, " {}.{}", l.act, l.scene);
        }
        corpus::WorkKind::Play => s.push_str(" (prologue/induction)"),
        _ if l.scene > 0 => {
            let _ = write!(s, " §{}", l.scene);
        }
        _ => {}
    }
    if let Some(sp) = &l.speaker {
        let _ = write!(s, ", {sp}");
    }
    let _ = write!(s, " (line {})", l.line_number);
    s
}

fn speakers_table(out: &mut String, rows: &[SpeakerCount]) {
    for r in rows {
        let _ = writeln!(
            out,
            "  {:<22} {:<26} {:>6}  {:>6.2} per 1k of {} words",
            truncate(&r.name, 22),
            truncate(&r.work_short, 26),
            thousands(r.count),
            r.per_1k,
            thousands(r.speaker_words)
        );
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
    values.iter().map(|&v| BARS[((v * 7 + max / 2) / max) as usize]).collect()
}

fn render(ix: &Index, s: &Stats, kw: &stats::Kwic) -> String {
    let seg = &ix.corpus.seg;
    let mut o = String::new();
    let what = if s.is_word { "word".to_string() } else { format!("prefix, {} words", s.distinct_words) };
    let mode = if s.include_stage {
        "including speaker names and stage directions"
    } else {
        "spoken text only (add --stage to include speaker names and stage directions)"
    };
    let _ = writeln!(o, "\"{}\" — {what} · {mode}", s.query);
    let _ = writeln!(o, "Corpus: {} ({} counted words)\n", seg.edition.as_str(), thousands(s.corpus_tokens));

    let _ = write!(o, "  Occurrences   {}  ({:.1} per million words", thousands(s.frequency), s.per_million);
    if let (Some(r), Some(p)) = (s.rank, s.top_percent) {
        let _ = write!(o, "; rank {} of {}, top {:.2}%", thousands(u64::from(r)), thousands(u64::from(s.vocab_size)), p);
    }
    let _ = writeln!(o, ")");
    let _ = writeln!(
        o,
        "  Works         appears in {} of {}; dispersion DP {:.3} (0 = spread like the corpus, 1 = concentrated)",
        s.works_containing,
        seg.works.len(),
        s.dispersion_dp
    );
    if let Some(w) = &s.unique_work {
        let _ = writeln!(o, "  Unique to     {w}");
    }
    if s.hapax {
        let _ = writeln!(o, "  Hapax         occurs exactly once in the corpus");
    }
    if let Some(f) = &s.first {
        let _ = writeln!(o, "  First         {}", place(ix, f));
    }
    if let Some(l) = &s.last {
        let _ = writeln!(o, "  Last          {}", place(ix, l));
    }

    let t = &s.trie;
    let _ = writeln!(o, "\nTRIE");
    let _ = writeln!(o, "  Depth {} · {} words start with \"{}\" · {} extend it", t.depth, thousands(u64::from(t.words_with_prefix)), s.query, thousands(u64::from(t.extensions)));
    let _ = writeln!(
        o,
        "  Longest extension: {} · {} sibling branches · {:.1}% of occurrences under its parent prefix",
        t.longest_extension.as_deref().unwrap_or("—"),
        t.siblings,
        t.share_of_parent * 100.0
    );

    if !s.is_word {
        let _ = writeln!(o, "\nWORDS UNDER THE PREFIX (top {})", s.words.len().min(15));
        for (w, c) in s.words.iter().take(15) {
            let _ = writeln!(o, "  {:<24} {:>8}", w, thousands(*c));
        }
    }

    let _ = writeln!(o, "\nBY GENRE");
    for g in &s.by_genre {
        let _ = writeln!(o, "  {:<8} {:>8}  {:>7.2} per 10k words", g.genre, thousands(g.count), g.per_10k);
    }

    let mut works: Vec<_> = s.by_work.iter().filter(|w| w.count > 0).collect();
    works.sort_by(|a, b| b.per_10k.total_cmp(&a.per_10k));
    let _ = writeln!(o, "\nBY WORK (highest rate first, top 12 of {})", works.len());
    for w in works.iter().take(12) {
        let work = &seg.works[w.work as usize];
        let _ = writeln!(
            o,
            "  {:<30} {:>6} {:>7.2} per 10k  ({}, {})",
            truncate(&work.short, 30),
            thousands(w.count),
            w.per_10k,
            work.genre.as_str(),
            work.year.map_or("?".into(), |y| format!("c. {y}"))
        );
    }

    let _ = writeln!(o, "\nTOP SPEAKERS (by count)");
    speakers_table(&mut o, &s.top_speakers);
    let _ = writeln!(o, "\nTOP SPEAKERS (by rate, speakers with ≥ {} words)", stats::MIN_SPEAKER_WORDS);
    speakers_table(&mut o, &s.top_speakers_by_rate);

    let _ = writeln!(o, "\nCOLLOCATES (within {} words, log-likelihood; function words left out)", stats::WINDOW);
    for c in s.collocates.iter().take(15) {
        let _ = writeln!(o, "  {:<16} together {:>5} of {:>7}   G² {:>8.1}", c.word, thousands(c.together), thousands(c.total), c.ll);
    }
    let all: Vec<&str> = s.collocates_all.iter().take(10).map(|c| c.word.as_str()).collect();
    let _ = writeln!(o, "  (with function words: {})", all.join(", "));

    let _ = writeln!(o, "\nPOSITION WITHIN PLAYS (start → end, {} bins)", stats::POSITION_BINS);
    let _ = writeln!(o, "  {}  {:?}", sparkline(&s.position_histogram), s.position_histogram);

    if !kw.entries.is_empty() {
        let _ = writeln!(o, "\nCONCORDANCE (first {} of {})", kw.entries.len(), thousands(kw.total));
        for e in &kw.entries {
            let left: String = {
                let chars: Vec<char> = e.before.chars().collect();
                let keep = chars.len().saturating_sub(40);
                let s: String = chars[keep..].iter().collect();
                if keep > 0 { format!("…{s}") } else { s }
            };
            let _ = writeln!(o, "  {:>41}[{}]{:<41}  {}", left, e.matched, truncate(&e.after, 41), place(ix, &e.location));
        }
    }
    o
}
