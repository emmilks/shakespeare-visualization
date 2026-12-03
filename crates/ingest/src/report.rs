//! Human-readable checks of the segmentation: a summary and one file per work.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use corpus::{Chunk, Corpus, Kind, Segmented, Work, WorkKind};

const REVIEW_SAMPLES_PER_WORK: usize = 3;

pub fn summary(c: &Corpus) -> String {
    let mut s = String::new();
    overview(&mut s, c);
    work_table(&mut s, c);
    layouts_and_warnings(&mut s, &c.seg);
    top_words(&mut s, c);
    one_speech_speakers(&mut s, &c.seg);
    direction_first_words(&mut s, &c.seg);
    review_samples(&mut s, c, "INDENTED PARAGRAPH STARTS CLASSIFIED AS TEXT", &c.seg.review.indented_text_starts);
    review_samples(&mut s, c, "TEXT LINES WITH NO SPEAKER", &c.seg.review.unattributed_text);
    s
}

fn overview(s: &mut String, c: &Corpus) {
    let seg = &c.seg;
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
}

fn work_table(s: &mut String, c: &Corpus) {
    let per_work = work_stats(c);
    let _ = writeln!(s, "\nPER WORK");
    let _ = writeln!(
        s,
        "{:>3}  {:<30} {:<8} {:>5} {:>5} {:>6} {:>5} {:>8} {:>6} {:>6} {:>6} {:>6}",
        "#", "work", "genre", "year", "acts", "scenes", "spkrs", "text", "spkr", "dir", "unattr", "indent"
    );
    for (w, ws) in c.seg.works.iter().zip(&per_work) {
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
}

fn work_stats(c: &Corpus) -> Vec<WorkStats> {
    let seg = &c.seg;
    let mut per_work: Vec<WorkStats> = vec![WorkStats::default(); seg.works.len()];
    for &ci in &c.token_chunk {
        let ch = &seg.chunks[ci as usize];
        per_work[ch.work as usize].tokens[ch.kind as usize] += 1;
    }
    for ch in &seg.chunks {
        per_work[ch.work as usize].add_chunk(ch, seg.works[ch.work as usize].kind);
    }
    for &(w, _) in &seg.review.unattributed_text {
        per_work[w as usize].unattributed += 1;
    }
    for &(w, _) in &seg.review.indented_text_starts {
        per_work[w as usize].indented += 1;
    }
    per_work
}

fn layouts_and_warnings(s: &mut String, seg: &Segmented) {
    let _ = writeln!(s, "\nPLAY LAYOUTS (detected from indentation)");
    for (w, desc) in &seg.review.layouts {
        let _ = writeln!(s, "  {:<30} {desc}", truncate(&seg.works[*w as usize].short, 30));
    }
    let _ = writeln!(s, "\nWARNINGS ({})", seg.warnings.len());
    for w in &seg.warnings {
        let _ = writeln!(s, "  - {w}");
    }
}

fn top_words(s: &mut String, c: &Corpus) {
    let counts = c.word_counts(false);
    let mut ranked: Vec<(u32, u64)> = counts.iter().enumerate().map(|(i, &n)| (i as u32, n)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let _ = writeln!(s, "\nTOP 40 WORDS (text only)");
    for row in ranked.iter().take(40).collect::<Vec<_>>().chunks(4) {
        let line: Vec<String> = row.iter().map(|(w, n)| format!("{:<12} {:>6}", c.vocab[*w as usize], n)).collect();
        let _ = writeln!(s, "  {}", line.join("   "));
    }
}

/// Speakers that speak only once: often misdetected capitalized lines.
fn one_speech_speakers(s: &mut String, seg: &Segmented) {
    let speeches = speeches_per_speaker(seg);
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
}

fn speeches_per_speaker(seg: &Segmented) -> HashMap<u32, u32> {
    let mut speeches: HashMap<u32, u32> = HashMap::new();
    for sp in seg.chunks.iter().filter(|ch| ch.kind == Kind::Speaker).filter_map(|ch| ch.speaker) {
        *speeches.entry(sp).or_default() += 1;
    }
    speeches
}

/// How directions start, to spot odd ones.
fn direction_first_words(s: &mut String, seg: &Segmented) {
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
}

fn review_samples(s: &mut String, c: &Corpus, title: &str, items: &[(u16, u32)]) {
    let _ = writeln!(s, "\nREVIEW: {title} ({} total, up to {REVIEW_SAMPLES_PER_WORK} per work)", items.len());
    let mut shown: HashMap<u16, usize> = HashMap::new();
    let mut room_in = |w: u16| {
        let n = shown.entry(w).or_default();
        *n += 1;
        *n <= REVIEW_SAMPLES_PER_WORK
    };
    for &(w, line) in items.iter().filter(|&&(w, _)| room_in(w)) {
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

impl WorkStats {
    fn add_chunk(&mut self, ch: &Chunk, kind: WorkKind) {
        let in_act = ch.act > 0 && kind == WorkKind::Play;
        self.acts.extend(in_act.then_some(ch.act));
        self.scenes.extend((ch.scene > 0).then_some((ch.act, ch.scene)));
        self.speakers.extend(ch.speaker);
    }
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

/// Lowercase letters and digits, with every other run of characters turned into one dash.
fn slug(s: &str) -> String {
    let dashed: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    dashed.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-")
}

/// Writes `summary.txt` and one `NN-slug.txt` per work, replacing older dumps.
pub fn write_dump(c: &Corpus, summary: &str, dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    remove_old_dump(dir)?;
    fs::write(dir.join("summary.txt"), summary)?;
    for (w, body) in c.seg.works.iter().zip(work_dumps(&c.seg)) {
        fs::write(dir.join(format!("{:02}-{}.txt", w.id, slug(&w.short))), body)?;
    }
    Ok(())
}

/// Removes the `.txt` files of an older dump.
fn remove_old_dump(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "txt") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// The dump text of each work: a header, then one line per chunk.
fn work_dumps(seg: &Segmented) -> Vec<String> {
    let mut files: Vec<String> = seg.works.iter().map(work_header).collect();
    for ch in &seg.chunks {
        let work = &seg.works[ch.work as usize];
        let speaker = ch.speaker.map_or("", |sp| seg.speakers[sp as usize].name.as_str());
        let _ = writeln!(
            files[ch.work as usize],
            "{:>6}  {:<2}  {:<6} {:<22} {}",
            ch.line + seg.line_offset + 1,
            ch.kind.code(),
            chunk_location(work.kind, ch),
            truncate(speaker, 22),
            ch.text
        );
    }
    files
}

fn work_header(w: &Work) -> String {
    format!(
        "# {} | {} | genre={} | year≈{} | kind={}\n# columns: line in data/raw/pg100.txt | kind (T text, S speaker, D direction, H heading, FM front matter) | act.scene | speaker | text\n\n",
        w.title,
        w.short,
        w.genre.as_str(),
        w.year.map_or("?".into(), |y| y.to_string()),
        w.kind.as_str()
    )
}

/// `act.scene` in plays, `§n` for a sonnet or section.
fn chunk_location(kind: WorkKind, ch: &Chunk) -> String {
    match kind {
        WorkKind::Play => format!("{}.{}", ch.act, ch.scene),
        _ if ch.scene > 0 => format!("§{}", ch.scene),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{fixture_corpus, temp_dir};

    #[test]
    fn summary_has_every_section() {
        let s = summary(&fixture_corpus());
        for section in [
            "CORPUS SUMMARY",
            "Edition: modern Gutenberg edition",
            "PER WORK",
            "PLAY LAYOUTS",
            "WARNINGS (",
            "TOP 40 WORDS",
            "SPEAKERS WITH ONE SPEECH",
            "FIRST WORDS OF STAGE DIRECTIONS",
            "INDENTED PARAGRAPH STARTS CLASSIFIED AS TEXT",
            "TEXT LINES WITH NO SPEAKER",
        ] {
            assert!(s.contains(section), "missing {section}");
        }
        assert!(s.contains("Romeo and Juliet"));
    }

    #[test]
    fn review_samples_show_at_most_three_per_work() {
        let c = fixture_corpus();
        let mut s = String::new();
        review_samples(&mut s, &c, "TEST", &[(1, 30), (1, 31), (1, 32), (1, 33), (0, 20)]);
        assert!(s.starts_with("\nREVIEW: TEST (5 total, up to 3 per work)\n"));
        assert_eq!(s.lines().filter(|l| l.contains(" line ")).count(), 4);
    }

    #[test]
    fn dump_replaces_older_text_files() {
        let c = fixture_corpus();
        let dir = temp_dir("dump");
        fs::write(dir.join("old.txt"), "stale").unwrap();
        fs::write(dir.join("notes.md"), "kept").unwrap();
        write_dump(&c, "the summary", &dir).unwrap();
        assert!(!dir.join("old.txt").exists());
        assert!(dir.join("notes.md").exists());
        assert_eq!(fs::read_to_string(dir.join("summary.txt")).unwrap(), "the summary");
        let romeo = fs::read_to_string(dir.join("01-romeo-and-juliet.txt")).unwrap();
        assert!(romeo.starts_with("# THE TRAGEDY OF ROMEO AND JULIET | Romeo and Juliet | genre=tragedy"), "{romeo}");
        assert!(romeo.lines().any(|l| l.contains("  S   1.1    SAMPSON")), "{romeo}");
        let sonnets = fs::read_to_string(dir.join("00-sonnets.txt")).unwrap();
        assert!(sonnets.lines().any(|l| l.contains("  T   §1 ")), "{sonnets}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_helpers() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
        assert_eq!(slug("Love's Labour's Lost"), "love-s-labour-s-lost");
        assert_eq!(slug("  Henry IV, Part 1 "), "henry-iv-part-1");
    }
}
