//! Human-readable checks of the segmentation: a summary and one file per work.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use corpus::{Corpus, Kind, WorkKind};

const REVIEW_SAMPLES_PER_WORK: usize = 3;

pub fn summary(c: &Corpus) -> String {
    let seg = &c.seg;
    let mut s = String::new();
    let totals = c.kind_totals();
    let text_vocab = c.word_counts(false).iter().filter(|&&n| n > 0).count();
    let all_vocab = c.word_counts(true).iter().filter(|&&n| n > 0).count();
    let plays = seg.works.iter().filter(|w| w.kind == WorkKind::Play).count();

    let _ = writeln!(s, "CORPUS SUMMARY");
    let _ = writeln!(s, "==============");
    let _ = writeln!(s, "Edition: {}", seg.edition.as_str());
    let _ = writeln!(s, "Lines read: {}", seg.lines.len());
    let _ = writeln!(s, "Works found: {} ({} plays, {} poetry)", seg.works.len(), plays, seg.works.len() - plays);
    let _ = writeln!(
        s,
        "Tokens: text {} | speaker names {} | directions {} | headings {} | front matter {}",
        totals[Kind::Text as usize],
        totals[Kind::Speaker as usize],
        totals[Kind::Direction as usize],
        totals[Kind::Heading as usize],
        totals[Kind::FrontMatter as usize],
    );
    let _ = writeln!(s, "Distinct words: {text_vocab} (text only), {all_vocab} (with speaker names and directions)");

    // Per-work table.
    let mut per_work: Vec<WorkStats> = vec![WorkStats::default(); seg.works.len()];
    for (t, _) in c.tokens.iter().enumerate() {
        let ch = &seg.chunks[c.token_chunk[t] as usize];
        per_work[ch.work as usize].tokens[ch.kind as usize] += 1;
    }
    for ch in &seg.chunks {
        let ws = &mut per_work[ch.work as usize];
        if ch.act > 0 && seg.works[ch.work as usize].kind == WorkKind::Play {
            ws.acts.insert(ch.act);
        }
        if ch.scene > 0 {
            ws.scenes.insert((ch.act, ch.scene));
        }
        if let Some(sp) = ch.speaker {
            ws.speakers.insert(sp);
        }
    }
    for &(w, _) in &seg.review.unattributed_text {
        per_work[w as usize].unattributed += 1;
    }
    for &(w, _) in &seg.review.indented_text_starts {
        per_work[w as usize].indented += 1;
    }

    let _ = writeln!(s, "\nPER WORK");
    let _ = writeln!(
        s,
        "{:>3}  {:<30} {:<8} {:>5} {:>5} {:>6} {:>5} {:>8} {:>6} {:>6} {:>6} {:>6}",
        "#", "work", "genre", "year", "acts", "scenes", "spkrs", "text", "spkr", "dir", "unattr", "indent"
    );
    for (w, ws) in seg.works.iter().zip(&per_work) {
        let _ = writeln!(
            s,
            "{:>3}  {:<30} {:<8} {:>5} {:>5} {:>6} {:>5} {:>8} {:>6} {:>6} {:>6} {:>6}",
            w.id,
            truncate(&w.short, 30),
            w.genre.as_str(),
            w.year.map_or("?".into(), |y| y.to_string()),
            ws.acts.len(),
            ws.scenes.len(),
            ws.speakers.len(),
            ws.tokens[Kind::Text as usize],
            ws.tokens[Kind::Speaker as usize],
            ws.tokens[Kind::Direction as usize],
            ws.unattributed,
            ws.indented,
        );
    }
    let _ = writeln!(s, "(scenes counts sonnet/section numbers for poetry; unattr = text lines with no speaker;");
    let _ = writeln!(s, " indent = indented paragraph starts classified as text, possibly missed directions)");

    let _ = writeln!(s, "\nPLAY LAYOUTS (detected from indentation)");
    for (w, desc) in &seg.review.layouts {
        let _ = writeln!(s, "  {:<30} {desc}", truncate(&seg.works[*w as usize].short, 30));
    }

    let _ = writeln!(s, "\nWARNINGS ({})", seg.warnings.len());
    for w in &seg.warnings {
        let _ = writeln!(s, "  - {w}");
    }

    // Top words.
    let counts = c.word_counts(false);
    let mut ranked: Vec<(u32, u64)> = counts.iter().enumerate().map(|(i, &n)| (i as u32, n)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let _ = writeln!(s, "\nTOP 40 WORDS (text only)");
    for row in ranked.iter().take(40).collect::<Vec<_>>().chunks(4) {
        let line: Vec<String> = row.iter().map(|(w, n)| format!("{:<12} {:>6}", c.vocab[*w as usize], n)).collect();
        let _ = writeln!(s, "  {}", line.join("   "));
    }

    // Speakers that speak only once: often misdetected capitalized lines.
    let mut speeches: HashMap<u32, u32> = HashMap::new();
    for ch in seg.chunks.iter().filter(|ch| ch.kind == Kind::Speaker) {
        *speeches.entry(ch.speaker.unwrap()).or_default() += 1;
    }
    let mut once: Vec<(&str, &str)> = speeches
        .iter()
        .filter(|(_, &n)| n == 1)
        .map(|(&sp, _)| {
            let speaker = &seg.speakers[sp as usize];
            (seg.works[speaker.work as usize].short.as_str(), speaker.name.as_str())
        })
        .collect();
    once.sort();
    let _ = writeln!(s, "\nREVIEW: SPEAKERS WITH ONE SPEECH ({}) — real minor characters, or misdetected lines?", once.len());
    for (work, name) in once.iter().take(80) {
        let _ = writeln!(s, "  {work:<30} {name}");
    }
    if once.len() > 80 {
        let _ = writeln!(s, "  … {} more", once.len() - 80);
    }

    // How directions start, to spot odd ones.
    let mut first_words: HashMap<String, u32> = HashMap::new();
    for ch in seg.chunks.iter().filter(|ch| ch.kind == Kind::Direction) {
        let fw = ch.text.split_whitespace().next().unwrap_or("");
        let fw = fw.trim_matches(|c: char| !c.is_alphanumeric() && c != '-').to_lowercase();
        *first_words.entry(fw).or_default() += 1;
    }
    let mut fw: Vec<_> = first_words.into_iter().collect();
    fw.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let _ = writeln!(s, "\nREVIEW: FIRST WORDS OF STAGE DIRECTIONS (top 30)");
    for row in fw.iter().take(30).collect::<Vec<_>>().chunks(5) {
        let line: Vec<String> = row.iter().map(|(w, n)| format!("{w:<12} {n:>5}")).collect();
        let _ = writeln!(s, "  {}", line.join("   "));
    }

    review_samples(&mut s, c, "INDENTED PARAGRAPH STARTS CLASSIFIED AS TEXT", &seg.review.indented_text_starts);
    review_samples(&mut s, c, "TEXT LINES WITH NO SPEAKER", &seg.review.unattributed_text);
    s
}

fn review_samples(s: &mut String, c: &Corpus, title: &str, items: &[(u16, u32)]) {
    let _ = writeln!(s, "\nREVIEW: {title} ({} total, up to {REVIEW_SAMPLES_PER_WORK} per work)", items.len());
    let mut shown: HashMap<u16, usize> = HashMap::new();
    for &(w, line) in items {
        let n = shown.entry(w).or_default();
        if *n >= REVIEW_SAMPLES_PER_WORK {
            continue;
        }
        *n += 1;
        let _ = writeln!(
            s,
            "  {:<24} line {:>6}: {}",
            truncate(&c.seg.works[w as usize].short, 24),
            line + c.seg.line_offset + 1,
            truncate(c.seg.lines[line as usize].trim(), 80)
        );
    }
}

#[derive(Clone, Default)]
struct WorkStats {
    tokens: [u64; 5],
    acts: std::collections::BTreeSet<u8>,
    scenes: std::collections::BTreeSet<(u8, u8)>,
    speakers: std::collections::BTreeSet<u32>,
    unattributed: usize,
    indented: usize,
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Writes `summary.txt` and one `NN-slug.txt` per work, replacing older dumps.
pub fn write_dump(c: &Corpus, summary: &str, dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "txt") {
            fs::remove_file(path)?;
        }
    }
    fs::write(dir.join("summary.txt"), summary)?;

    let seg = &c.seg;
    let mut files: Vec<String> = seg
        .works
        .iter()
        .map(|w| {
            format!(
                "# {} | {} | genre={} | year≈{} | kind={}\n# columns: line in data/raw/pg100.txt | kind (T text, S speaker, D direction, H heading, FM front matter) | act.scene | speaker | text\n\n",
                w.title,
                w.short,
                w.genre.as_str(),
                w.year.map_or("?".into(), |y| y.to_string()),
                w.kind.as_str()
            )
        })
        .collect();

    for ch in &seg.chunks {
        let work = &seg.works[ch.work as usize];
        let loc = match work.kind {
            WorkKind::Play => format!("{}.{}", ch.act, ch.scene),
            _ if ch.scene > 0 => format!("§{}", ch.scene),
            _ => String::new(),
        };
        let speaker = ch.speaker.map_or("", |sp| seg.speakers[sp as usize].name.as_str());
        let _ = writeln!(
            files[ch.work as usize],
            "{:>6}  {:<2}  {:<6} {:<22} {}",
            ch.line + seg.line_offset + 1,
            ch.kind.code(),
            loc,
            truncate(speaker, 22),
            ch.text
        );
    }

    for (w, body) in seg.works.iter().zip(files) {
        fs::write(dir.join(format!("{:02}-{}.txt", w.id, slug(&w.short))), body)?;
    }
    Ok(())
}
