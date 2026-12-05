//! The generic profile: any text, such as a Project Gutenberg book or a file a user
//! provides. The whole text is one work, split into sections by its headings.
//!
//! - Between Gutenberg's `*** START OF` / `*** END OF` markers when they are there.
//! - A section starts at a line set off by blank lines that names one: `BOOK I.`,
//!   `Chapter 12`, `Letter 4`, `CANTO III.—The Wood` (a word from [`SECTION_WORDS`] and a
//!   number). Bare numerals (`IV.`) count only when no such headings exist. A contents
//!   list is skipped: its lines are not set off, and when its entries are, the first
//!   heading appearing again marks where the text really starts.
//! - Before the first section is front matter (title page, contents, prefaces); from a
//!   set-off `FOOTNOTES`, `NOTES`, `INDEX`… after the last section on is back matter.
//!   Neither is counted, nor are headings and `[Illustration]` lines.
//! - Without headings, the text is split into up to [`MAX_PARTS`] equal parts at
//!   paragraph breaks.
//!
//! Sections are numbered in reading order in `Chunk::scene` (Frankenstein's letters
//! 1–4 and chapters 1–24 are sections 1–28); each section's heading chunk names it.

use crate::ids::to_u32;
use crate::normalize::parse_number;
use crate::profile::Profile;
use crate::segment::{gutenberg_body, Chunk, Edition, Kind, Review, Segmented, Work};
use crate::works::{Genre, WorkKind};

/// Words that, followed by a number, make a section heading.
const SECTION_WORDS: &[&str] =
    &["book", "chapter", "letter", "part", "canto", "section", "stave", "volume", "act", "scene", "epistle"];

const NUMBER_WORDS: &[&str] = &[
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
];

/// Headings after the last section that start notes or an index rather than the work.
const BACK_MATTER: &[&str] = &["footnotes", "endnotes", "notes", "index", "glossary", "appendix"];

/// Most parts a text without headings is split into, and the fewest non-blank lines per part.
const MAX_PARTS: usize = 10;
const LINES_PER_PART: usize = 50;

/// Longest line read as a heading, in characters.
const MAX_HEADING_CHARS: usize = 80;

/// Segments `raw` as one work with numbered sections.
pub fn segment_generic(raw: &str) -> Segmented {
    let raw = raw.trim_start_matches('\u{feff}');
    let edition = if raw.contains("*** START OF") { Edition::Modern } else { Edition::Unknown };
    let (body, line_offset) = gutenberg_body(raw);
    let lines: Vec<String> = body.lines().map(|l| l.trim_end().to_string()).collect();
    let mut warnings = Vec::new();
    let headings = section_headings(&lines);
    let back = headings.last().map_or(lines.len(), |&last| back_matter(&lines, last));
    let starts = if headings.is_empty() { equal_parts(&lines, &mut warnings) } else { headings.clone() };
    let body = headings.first().copied().unwrap_or(0);
    let layout = Sections { starts, headings, body, back };
    let chunks = layout.chunks(&lines);
    let title = book_title(raw, &lines);
    let work = Work {
        id: 0,
        short: short_title(&title),
        title,
        genre: Genre::Unknown,
        year: None,
        kind: WorkKind::Book,
        author: header_field(raw, "Author:"),
        translator: header_field(raw, "Translator:"),
        first_line: 0,
        body_line: to_u32(body),
        end_line: to_u32(lines.len()),
    };
    let (speakers, review) = (Vec::new(), Review::default());
    Segmented {
        profile: Profile::Generic,
        edition,
        lines,
        line_offset,
        works: vec![work],
        speakers,
        chunks,
        warnings,
        review,
    }
}

/// Where a text's sections start, and which lines are counted.
struct Sections {
    /// First line of each section.
    starts: Vec<usize>,
    /// Section heading lines (empty when the text was split into equal parts).
    headings: Vec<usize>,
    /// First counted line, and the first line of the back matter.
    body: usize,
    back: usize,
}

impl Sections {
    fn chunks(&self, lines: &[String]) -> Vec<Chunk> {
        let mut in_illustration = false;
        let mut chunks = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let t = line.trim();
            in_illustration |= t.starts_with("[Illustration");
            let kind = if in_illustration { Kind::Heading } else { self.kind(i) };
            in_illustration &= !t.contains(']');
            chunks.extend(self.chunk(i, line, kind));
        }
        chunks
    }

    /// Line `i` as one chunk of `kind`, unless it has no letters or digits.
    fn chunk(&self, i: usize, line: &str, kind: Kind) -> Option<Chunk> {
        let text = line.trim();
        if !text.chars().any(char::is_alphanumeric) {
            return None;
        }
        let start = to_u32(line.len() - line.trim_start().len());
        // There are no more sections than lines, and line numbers are u32 too.
        let scene = to_u32(self.starts.partition_point(|&s| s <= i));
        let (work, act, speaker, line) = (0, 0, None, to_u32(i));
        Some(Chunk { work, act, scene, speaker, kind, line, start, text: text.to_string() })
    }

    fn kind(&self, i: usize) -> Kind {
        if i < self.body || i >= self.back {
            Kind::FrontMatter
        } else if self.headings.binary_search(&i).is_ok() {
            Kind::Heading
        } else {
            Kind::Text
        }
    }
}

fn blank(lines: &[String], i: usize) -> bool {
    lines.get(i).is_none_or(|l| l.trim().is_empty())
}

/// A non-blank line with a blank line (or the start or end of the text) on each side.
fn set_off(lines: &[String], i: usize) -> bool {
    !blank(lines, i) && (i == 0 || blank(lines, i - 1)) && blank(lines, i + 1)
}

/// The section heading lines, in order; fewer than two headings make no sections.
fn section_headings(lines: &[String]) -> Vec<usize> {
    let set_off: Vec<usize> = (0..lines.len()).filter(|&i| set_off(lines, i)).collect();
    let worded: Vec<usize> = set_off.iter().copied().filter(|&i| worded_heading(&lines[i])).collect();
    let found =
        if worded.is_empty() { set_off.into_iter().filter(|&i| numeral_heading(&lines[i])).collect() } else { worded };
    let found = after_contents(lines, found);
    if found.len() < 2 {
        Vec::new()
    } else {
        found
    }
}

/// "BOOK I.", "Chapter 12", "CANTO III.—The Wood": a section word, a number, maybe a title.
fn worded_heading(line: &str) -> bool {
    let t = line.trim();
    let Some((word, rest)) = t.split_once(' ') else { return false };
    let named = word.starts_with(char::is_uppercase) && SECTION_WORDS.contains(&word.to_lowercase().as_str());
    named && t.chars().count() <= MAX_HEADING_CHARS && numbered(rest)
}

/// `rest` is a number, maybe followed by a separator and a capitalized title ("IV.—The Wood"), but not by
/// running text ("i., is continued to the end").
fn numbered(rest: &str) -> bool {
    let end = rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len());
    let (number, after) = rest.split_at(end);
    let is_number = parse_number(number).is_some() || NUMBER_WORDS.contains(&number.to_lowercase().as_str());
    let title = after.trim_start_matches(['.', ':', '—', '–', '-', ' ']);
    is_number && (title.is_empty() || title.starts_with(|c: char| c.is_uppercase() || "\"“‘'".contains(c)))
}

/// A bare section number: "IV.", "12".
fn numeral_heading(line: &str) -> bool {
    let t = line.trim().trim_end_matches('.');
    t.len() <= 8 && parse_number(t).is_some()
}

/// Drops a contents list whose entries are set off: when the first heading comes again with little more than
/// the headings themselves before it (a title line per entry at most), the text starts there.
fn after_contents(lines: &[String], mut found: Vec<usize>) -> Vec<usize> {
    let norm = |i: usize| lines[i].trim().trim_end_matches('.').to_uppercase();
    let first = found.first().map(|&i| norm(i));
    let Some(again) = found.iter().skip(1).position(|&i| Some(norm(i)) == first) else { return found };
    // `found` is sorted, so membership is a binary search: a crafted text can have many headings.
    let listed = &found[..=again];
    let other_lines =
        (listed[0]..found[again + 1]).filter(|&i| !blank(lines, i) && listed.binary_search(&i).is_err()).count();
    if other_lines <= listed.len() {
        found.drain(..=again);
    }
    found
}

/// The first back-matter heading after line `last`, or the end of the text.
fn back_matter(lines: &[String], last: usize) -> usize {
    let is_back = |i: usize| {
        let name = lines[i].trim().trim_end_matches([':', '.']).to_lowercase();
        set_off(lines, i) && BACK_MATTER.contains(&name.as_str())
    };
    (last + 1..lines.len()).find(|&i| is_back(i)).unwrap_or(lines.len())
}

/// Starts of up to [`MAX_PARTS`] parts of about equal length, each at a paragraph start.
fn equal_parts(lines: &[String], warnings: &mut Vec<String>) -> Vec<usize> {
    let text_lines = (0..lines.len()).filter(|&i| !blank(lines, i)).count();
    let parts = (text_lines / LINES_PER_PART).clamp(1, MAX_PARTS);
    warnings.push(match (text_lines, parts) {
        (0, _) => "The text is empty.".to_string(),
        (_, 1) => "No section headings found; the text is one section.".to_string(),
        _ => format!("No section headings found; the text is split into {parts} equal parts."),
    });
    let paragraph_from = |at: usize| (at..lines.len()).find(|&i| blank(lines, i.wrapping_sub(1)) && !blank(lines, i));
    let mut starts: Vec<usize> = (0..parts).filter_map(|p| paragraph_from(p * lines.len() / parts)).collect();
    starts.dedup();
    starts
}

/// The `Title:` of a Gutenberg header (with its continuation lines), else the first line of the text.
fn book_title(raw: &str, lines: &[String]) -> String {
    let first_line = || lines.iter().map(|l| l.trim()).find(|t| !t.is_empty()).map(str::to_string);
    header_field(raw, "Title:").or_else(first_line).map_or_else(|| "Untitled text".into(), |t| short_text(&t))
}

/// A field of the Gutenberg header before `*** START OF` (`Author: Homer`), with its indented continuation lines;
/// `None` when it is missing or empty. At most [`MAX_HEADING_CHARS`] characters.
fn header_field(raw: &str, name: &str) -> Option<String> {
    let header = raw.find("*** START OF").map_or("", |i| &raw[..i]);
    let mut header_lines = header.lines().skip_while(|l| !l.starts_with(name));
    let first = header_lines.next()?;
    let more = header_lines.take_while(|l| l.starts_with(' ') && !l.trim().is_empty());
    let words: Vec<&str> = std::iter::once(&first[name.len()..]).chain(more).map(str::trim).collect();
    Some(short_text(&words.join(" "))).filter(|t| !t.is_empty())
}

fn short_text(text: &str) -> String {
    text.chars().take(MAX_HEADING_CHARS).collect()
}

/// The title up to a `;` or `:` ("Frankenstein; or, The modern Prometheus" → "Frankenstein").
fn short_title(title: &str) -> String {
    title.split([';', ':']).next().map_or(title, str::trim).chars().take(60).collect()
}
