//! Splits the Gutenberg text into works, then (for plays) acts, scenes,
//! speakers and stage directions.
//!
//! The output is a flat list of [`Chunk`]s: pieces of a source line that share
//! the same work / act / scene / speaker / [`Kind`]. A line can produce several
//! chunks, e.g. `O brawling love! [_Aside._] ’Tis self-love` gives Text,
//! Direction, Text.
//!
//! Two editions of eBook #100 are supported:
//!
//! **Modern Gutenberg edition** (gutenberg.org today):
//! ```text
//! *** START OF THE PROJECT GUTENBERG EBOOK ... ***
//! Contents                      <- book table of contents, one title per line
//! THE SONNETS                   <- each work starts with its title
//! ACT I / SCENE I. Rousillon.   <- headings
//!  Enter Bertram, ...           <- stage direction (indented one space)
//! COUNTESS.                     <- speaker on its own line, speech below
//!  [_Exit._]                    <- bracketed direction
//! ```
//!
//! **1994 World Library edition** (Etext #100, e.g. the MIT OpenCourseWare copy):
//! ```text
//! <<THIS ELECTRONIC VERSION ... >>   <- copyright notice, repeated throughout
//! 1603                               <- year, title, byline start each work
//! ALLS WELL THAT ENDS WELL
//! by William Shakespeare
//! ACT I. SCENE 1.                    <- heading, location on the next line
//! Rousillon. The COUNT'S palace
//!   COUNTESS. In delivering my son   <- speaker and speech on one line
//!     but I must attend his Majesty  <- continuation, indented further
//!                        Enter PAROLLES          <- deeply indented direction
//!   LAFEU. Farewell.            Exit             <- right-aligned direction
//! ```
//! Some plays in this edition abbreviate speakers in mixed case (`Ham.`,
//! `Laer.`, `1. Watch.`), and indentation differs between plays, so each play's
//! layout is detected before it is segmented (see [`Layout`]).

use std::collections::{HashMap, HashSet};

use crate::ids::{to_u16, to_u32};
use crate::normalize::{norm_title, parse_number};
use crate::profile::Profile;
use crate::works::{self, Genre, WorkKind};

/// What a piece of text is. Only `Text` is counted by default; the UI toggle
/// adds `Speaker` and `Direction`. Headings and front matter are never counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum Kind {
    /// Spoken lines in plays, and the poems.
    Text = 0,
    /// A speaker prefix such as `HAMLET.`
    Speaker = 1,
    /// Stage directions: `Enter …`, `Exeunt`, `[_Aside._]`
    Direction = 2,
    /// Titles, act/scene headings and locations, sonnet numbers, bylines,
    /// dedications in capitals.
    Heading = 3,
    /// A play's own contents list and Dramatis Personæ.
    FrontMatter = 4,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Kind::Text => "T",
            Kind::Speaker => "S",
            Kind::Direction => "D",
            Kind::Heading => "H",
            Kind::FrontMatter => "FM",
        }
    }

    /// Whether tokens of this kind count toward statistics.
    pub fn counted(self, include_stage: bool) -> bool {
        match self {
            Kind::Text => true,
            Kind::Speaker | Kind::Direction => include_stage,
            Kind::Heading | Kind::FrontMatter => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Edition {
    /// Current gutenberg.org text with `*** START OF` markers.
    Modern,
    /// 1994 World Library text with `<<THIS ELECTRONIC VERSION…>>` notices.
    WorldLibrary1994,
    Unknown,
}

impl Edition {
    pub fn as_str(self) -> &'static str {
        match self {
            Edition::Modern => "modern Gutenberg edition",
            Edition::WorldLibrary1994 => "1994 World Library edition (Etext #100)",
            Edition::Unknown => "unknown edition",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Work {
    pub id: u16,
    /// Title as it appears in the text.
    pub title: String,
    /// Short display title from the metadata table (falls back to `title`).
    pub short: String,
    pub genre: Genre,
    pub year: Option<u16>,
    pub kind: WorkKind,
    /// Who wrote it, when known: Shakespeare for his works, a book's Gutenberg `Author:` line.
    pub author: Option<String>,
    /// Who translated it, when known: a book's Gutenberg `Translator:` line.
    pub translator: Option<String>,
    /// Line index (into [`Segmented::lines`]) where the work starts.
    pub first_line: u32,
    /// Line index where the counted body starts (after front matter).
    pub body_line: u32,
    /// One past the last line of the work.
    pub end_line: u32,
}

#[derive(Clone, Debug)]
pub struct Speaker {
    pub work: u16,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Chunk {
    pub work: u16,
    /// Act number; 0 = prologue / induction / not in an act. Unused for poems.
    pub act: u8,
    /// Scene number in plays; sonnet or section number in poems and books; 0 = none.
    pub scene: u32,
    /// Index into [`Segmented::speakers`]. Always `None` for directions.
    pub speaker: Option<u32>,
    pub kind: Kind,
    /// Line index into [`Segmented::lines`].
    pub line: u32,
    /// Byte offset of `text` within its line, so matches can be highlighted in context.
    pub start: u32,
    pub text: String,
}

/// Things worth a human look in the debug dump.
#[derive(Clone, Debug, Default)]
pub struct Review {
    /// Indented lines at the start of a paragraph that were classified as Text.
    pub indented_text_starts: Vec<(u16, u32)>,
    /// Text lines in a play body with no speaker.
    pub unattributed_text: Vec<(u16, u32)>,
    /// Detected layout per play: (work, description).
    pub layouts: Vec<(u16, String)>,
}

#[derive(Clone, Debug)]
pub struct Segmented {
    /// The profile that segmented the text.
    pub profile: Profile,
    pub edition: Edition,
    /// Source lines between the Gutenberg START/END markers. Copyright notice
    /// blocks are blanked out (kept as empty lines so line numbers still match).
    pub lines: Vec<String>,
    /// Line number in the original file of `lines[0]` (0-based).
    pub line_offset: u32,
    pub works: Vec<Work>,
    pub speakers: Vec<Speaker>,
    pub chunks: Vec<Chunk>,
    pub warnings: Vec<String>,
    pub review: Review,
}

pub fn segment(raw: &str) -> Segmented {
    let mut warnings = Vec::new();
    let raw = raw.trim_start_matches('\u{feff}');
    let edition = detect_edition(raw);
    let (body, line_offset) = strip_boilerplate(raw, edition, &mut warnings);
    let mut lines: Vec<String> = body.lines().map(|l| l.trim_end().to_string()).collect();
    blank_out_notices(&mut lines);

    let mut out = Segmented {
        profile: Profile::Shakespeare,
        edition,
        lines,
        line_offset,
        works: Vec::new(),
        speakers: Vec::new(),
        chunks: Vec::new(),
        warnings,
        review: Review::default(),
    };

    let starts = locate_works(&out.lines, &mut out.warnings);
    let mut speaker_ids: HashMap<(u16, String), u32> = HashMap::new();

    for (idx, ws) in starts.iter().enumerate() {
        let end = starts.get(idx + 1).map_or(out.lines.len(), |s| s.first_line);
        let work = segment_work(&mut out, &mut speaker_ids, ws, end);
        out.works.push(work);
    }

    if out.works.is_empty() {
        out.warnings.push("No works found. Is this the Gutenberg eBook #100 text?".into());
    }
    out
}

fn detect_edition(raw: &str) -> Edition {
    if raw.contains("*** START OF") {
        Edition::Modern
    } else if raw.contains("<<THIS ELECTRONIC VERSION") {
        Edition::WorldLibrary1994
    } else {
        Edition::Unknown
    }
}

/// Segments one work (lines `ws.first_line..end`) into `out`'s chunks and speakers.
fn segment_work(
    out: &mut Segmented,
    speaker_ids: &mut HashMap<(u16, String), u32>,
    ws: &WorkStart,
    end: usize,
) -> Work {
    let id = to_u16(out.works.len());
    let mut work = new_work(&out.lines, ws, end, id, &mut out.warnings);
    let mut ctx = Ctx {
        lines: &out.lines,
        work: id,
        chunks: &mut out.chunks,
        speakers: &mut out.speakers,
        speaker_ids,
        warnings: &mut out.warnings,
        review: &mut out.review,
    };
    // Year line (1994 edition) and title are headings.
    for (i, line) in out.lines.iter().enumerate().take(ws.title_line + 1).skip(ws.first_line) {
        ctx.push(0, 0, None, Kind::Heading, i, line);
    }
    let after_title = ws.title_line + 1;
    match work.kind {
        WorkKind::Play => work.body_line = to_u32(segment_play_work(&mut ctx, &ws.title, after_title, end)),
        WorkKind::Sonnets | WorkKind::Poem | WorkKind::Book => segment_poem(&mut ctx, after_title, end),
    }
    work
}

/// The work's metadata from the works table; a work missing from it is a play if it has act headings.
fn new_work(lines: &[String], ws: &WorkStart, end: usize, id: u16, warnings: &mut Vec<String>) -> Work {
    let meta = works::lookup(&norm_title(&ws.title));
    if meta.is_none() {
        warnings.push(format!(
            "No metadata for work \"{}\" (line {}); genre and year unknown. Add keys to works.rs.",
            ws.title,
            ws.title_line + 1
        ));
    }
    let has_acts = || lines[ws.title_line..end].iter().any(|l| is_act_heading(l));
    let guess = || if has_acts() { WorkKind::Play } else { WorkKind::Poem };
    Work {
        id,
        title: ws.title.clone(),
        short: meta.map_or_else(|| ws.title.clone(), |m| m.short.to_string()),
        genre: meta.map_or(Genre::Unknown, |m| m.genre),
        year: meta.map(|m| m.year),
        kind: meta.map_or_else(guess, |m| m.kind),
        author: Some(works::SHAKESPEARE.to_string()),
        translator: None,
        first_line: to_u32(ws.first_line),
        body_line: to_u32(ws.title_line) + 1,
        end_line: to_u32(end),
    }
}

/// Front matter (contents, Dramatis Personæ) up to the play's body, then the body. Returns where the body starts.
fn segment_play_work(ctx: &mut Ctx, title: &str, after_title: usize, end: usize) -> usize {
    let lines = ctx.lines;
    let body_start = find_play_body(lines, after_title, end, title, ctx.warnings);
    for (i, line) in lines.iter().enumerate().take(body_start).skip(after_title) {
        let kind = if is_byline(line.trim()) { Kind::Heading } else { Kind::FrontMatter };
        ctx.push(0, 0, None, kind, i, line);
    }
    let layout = Layout::detect(&lines[body_start..end]);
    ctx.review.layouts.push((ctx.work, layout.describe()));
    segment_play(ctx, &layout, body_start, end);
    body_start
}

// ---------------------------------------------------------------------------
// Boilerplate and work boundaries
// ---------------------------------------------------------------------------

/// Returns the text to segment and the number of lines skipped before it.
fn strip_boilerplate<'a>(raw: &'a str, edition: Edition, warnings: &mut Vec<String>) -> (&'a str, u32) {
    if edition == Edition::Unknown {
        warnings.push(
            "Neither Gutenberg START/END markers nor 1994 copyright notices found; reading the whole file.".into(),
        );
    }
    gutenberg_body(raw)
}

/// The text between Gutenberg's START and END markers (all of it when they are missing), and the line number of
/// its first line in `raw`.
pub(crate) fn gutenberg_body(raw: &str) -> (&str, u32) {
    let start = match raw.find("*** START OF") {
        Some(i) => raw[i..].find('\n').map_or(raw.len(), |nl| i + nl + 1),
        None => 0,
    };
    let end_markers = ["*** END OF", "End of this Etext", "End of the Project Gutenberg", "End of Project Gutenberg"];
    let end = end_markers.iter().filter_map(|m| raw[start..].find(m)).min().map_or(raw.len(), |i| start + i);
    let offset = to_u32(raw[..start].matches('\n').count());
    (&raw[start..end], offset)
}

/// The 1994 edition repeats a copyright notice `<<THIS ELECTRONIC VERSION … >>`
/// between works and inside plays. Blank it out so it is never counted.
fn blank_out_notices(lines: &mut [String]) {
    let mut in_notice = false;
    for line in lines.iter_mut() {
        in_notice |= line.trim_start().starts_with("<<THIS ELECTRONIC VERSION");
        if in_notice {
            in_notice = !line.contains(">>");
            line.clear();
        }
    }
}

fn is_byline(t: &str) -> bool {
    t.eq_ignore_ascii_case("by William Shakespeare")
}

fn is_year_line(t: &str) -> bool {
    t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()) && (t.starts_with("15") || t.starts_with("16"))
}

#[derive(Debug)]
struct WorkStart {
    /// First line of the work (the year line in the 1994 edition).
    first_line: usize,
    title_line: usize,
    title: String,
}

fn locate_works(lines: &[String], warnings: &mut Vec<String>) -> Vec<WorkStart> {
    // Modern edition: titles from the book's table of contents.
    if let Some(starts) = locate_by_contents(lines, warnings) {
        return starts;
    }
    // 1994 edition: "YEAR / TITLE / by William Shakespeare".
    let by_byline = locate_by_byline(lines);
    if !by_byline.is_empty() {
        return by_byline;
    }
    warnings.push("No table of contents or bylines found; locating works by their titles.".into());
    locate_by_titles(lines)
}

/// Finds each title of the book's table of contents in the body, in order.
fn locate_by_contents(lines: &[String], warnings: &mut Vec<String>) -> Option<Vec<WorkStart>> {
    let (titles, mut from) = works_contents(lines)?;
    let mut starts = Vec::new();
    for title in titles {
        match title_line(lines, from, &title) {
            Some(i) => {
                starts.push(WorkStart { first_line: i, title_line: i, title: lines[i].trim().to_string() });
                from = i + 1;
            }
            None => {
                warnings.push(format!("Title \"{title}\" is in the table of contents but was not found in the body."))
            }
        }
    }
    (!starts.is_empty()).then_some(starts)
}

/// The first line from `from` on that is `title`, set off by a blank line before it.
fn title_line(lines: &[String], from: usize, title: &str) -> Option<usize> {
    let want = norm_title(title);
    (from..lines.len()).find(|&i| preceded_by_blanks(lines, i, 1) && is_title(lines, i, &want))
}

/// Whether line `i` is the title `want`, or a longer form of it that the play's own
/// "Contents" follows (the modern edition lists "KING RICHARD THE SECOND" in the book's
/// contents and heads the play "THE LIFE AND DEATH OF KING RICHARD THE SECOND").
fn is_title(lines: &[String], i: usize, want: &str) -> bool {
    let t = norm_title(&lines[i]);
    let longer = t.strip_suffix(want).is_some_and(|head| head.ends_with(' '));
    t == want || (longer && contents_follows(lines, i))
}

/// Whether the next non-blank line after line `i` is a "Contents" heading.
fn contents_follows(lines: &[String], i: usize) -> bool {
    let next = lines.iter().skip(i + 1).map(|l| l.trim()).find(|t| !t.is_empty());
    next.is_some_and(|t| t.eq_ignore_ascii_case("contents"))
}

/// Last resort: capitalized lines, preceded by blank lines, that match the metadata table (first match per work).
fn locate_by_titles(lines: &[String]) -> Vec<WorkStart> {
    let mut used = HashSet::new();
    (0..lines.len())
        .filter(|&i| could_be_title(lines, i))
        .filter_map(|i| Some((i, works::lookup(&norm_title(&lines[i]))?.short)))
        .filter(|&(_, short)| used.insert(short))
        .map(|(i, _)| WorkStart { first_line: i, title_line: i, title: lines[i].trim().to_string() })
        .collect()
}

fn could_be_title(lines: &[String], i: usize) -> bool {
    let t = lines[i].trim();
    !(t.is_empty() || t.ends_with('.') || t.chars().any(char::is_lowercase)) && preceded_by_blanks(lines, i, 2)
}

/// The nearest non-blank line before line `i`.
fn prev_nonblank(lines: &[String], i: usize) -> Option<usize> {
    (0..i).rev().find(|&k| !lines[k].trim().is_empty())
}

/// Finds works whose title line is followed by "by William Shakespeare". Only
/// titles that match the metadata table count, which skips the book's own title.
fn locate_by_byline(lines: &[String]) -> Vec<WorkStart> {
    let bylines = lines.iter().enumerate().filter(|(_, l)| is_byline(l.trim()));
    bylines.filter_map(|(i, _)| work_before_byline(lines, i)).collect()
}

/// The work whose byline is line `i`: its title, and the year line above it if there is one.
fn work_before_byline(lines: &[String], i: usize) -> Option<WorkStart> {
    let title_line = prev_nonblank(lines, i)?;
    let title = lines[title_line].trim();
    works::lookup(&norm_title(title))?;
    let year = prev_nonblank(lines, title_line).filter(|&y| is_year_line(lines[y].trim()));
    Some(WorkStart { first_line: year.unwrap_or(title_line), title_line, title: title.to_string() })
}

/// A title line is non-blank and preceded by at least `n` blank lines (or the start of text).
fn preceded_by_blanks(lines: &[String], i: usize, n: usize) -> bool {
    !lines[i].trim().is_empty() && (1..=n).all(|k| i < k || lines[i - k].trim().is_empty())
}

/// The book's list of works. A single play's file has only the play's own contents (ACT I, Scene I…), which
/// lists no works.
fn works_contents(lines: &[String]) -> Option<(Vec<String>, usize)> {
    let (titles, from) = read_book_contents(lines)?;
    let play_contents = titles.first().is_some_and(|t| parse_heading(t).is_some());
    (!play_contents).then_some((titles, from))
}

/// Reads the titles listed under the first "Contents" line. The list ends where
/// the first title appears again (that is where the first work begins).
fn read_book_contents(lines: &[String]) -> Option<(Vec<String>, usize)> {
    let contents = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("contents"))?;
    let mut titles: Vec<String> = Vec::new();
    let entries = lines.iter().map(|l| l.trim()).enumerate().skip(contents + 1).filter(|(_, t)| !t.is_empty());
    // More than 80 titles without the first one again: not a contents list.
    for (i, t) in entries.take(81) {
        if repeats_first(&titles, t) {
            return Some((titles, i));
        }
        titles.push(t.to_string());
    }
    None
}

/// Whether `t` is the first of `titles` again.
fn repeats_first(titles: &[String], t: &str) -> bool {
    titles.first().is_some_and(|first| norm_title(t) == norm_title(first))
}

/// The counted body of a play starts at the first act/prologue/induction
/// heading after the Dramatis Personæ. Without a Dramatis Personæ, it starts at
/// the last "ACT I" heading (the first one is usually in the play's contents).
fn find_play_body(lines: &[String], from: usize, end: usize, title: &str, warnings: &mut Vec<String>) -> usize {
    if let Some(i) = body_after_dramatis(lines, from, end) {
        return i;
    }
    let last_act_one = (from..end).rev().find(|&i| matches!(parse_heading(&lines[i]), Some(Heading::Act(1, _))));
    if let Some(i) = last_act_one {
        warnings.push(format!(
            "\"{title}\": no Dramatis Personæ found; body starts at ACT I (line {}). Any prologue before it is treated as front matter.",
            i + 1
        ));
        return i;
    }
    warnings
        .push(format!("\"{title}\": could not find where the play text starts; counting everything after the title."));
    from
}

/// The first act/prologue/induction heading after the Dramatis Personæ, if there is one.
fn body_after_dramatis(lines: &[String], from: usize, end: usize) -> Option<usize> {
    let dramatis = (from..end).find(|&i| is_dramatis_heading(&lines[i]))?;
    (dramatis + 1..end).find(|&i| is_body_opening_heading(&lines[i]))
}

fn is_dramatis_heading(line: &str) -> bool {
    let l = line.to_lowercase();
    l.contains("dramatis person") || l.contains("persons represented")
}

// ---------------------------------------------------------------------------
// Headings
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heading {
    Act(u8, Option<u8>),
    Scene(u8),
    /// Prologue or induction, optionally with a scene number (`INDUCTION. SCENE I.`).
    Opening(Option<u8>),
    Epilogue,
    End,
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn parse_heading(line: &str) -> Option<Heading> {
    let up = line.split_whitespace().map(fix_roman_typo).collect::<Vec<_>>().join(" ").to_uppercase();
    let words: Vec<&str> = up.split_whitespace().collect();
    numbered_heading(&words).or_else(|| bare_heading(&up, indent_of(line) >= 10))
}

/// Typo-tolerant: the 1994 edition has "ACT Il." with a lowercase L for II.
fn fix_roman_typo(w: &str) -> String {
    let typo = w.len() <= 5 && w.contains('l') && w.chars().all(|c| "IVXl.".contains(c));
    if typo {
        w.replace('l', "I")
    } else {
        w.to_string()
    }
}

fn heading_number(w: &str) -> Option<u8> {
    parse_number(w.trim_end_matches(['.', ',', ':'])).and_then(|n| u8::try_from(n).ok())
}

/// The number after the first "SCENE" in `words`.
fn scene_number(words: &[&str]) -> Option<u8> {
    let p = words.iter().position(|w| w.trim_end_matches('.') == "SCENE")?;
    heading_number(words.get(p + 1)?)
}

/// `ACT n [SCENE m]`, `SCENE n`, `INDUCTION. SCENE n` (words in upper case).
fn numbered_heading(words: &[&str]) -> Option<Heading> {
    let (first, rest) = words.split_first()?;
    let number = rest.first().and_then(|w| heading_number(w));
    match first.trim_end_matches('.') {
        "ACT" => number.map(|act| Heading::Act(act, scene_number(&rest[1..]))),
        "SCENE" => number.map(Heading::Scene),
        "INDUCTION" | "PROLOGUE" if rest.len() >= 2 => scene_number(rest).map(|s| Heading::Opening(Some(s))),
        _ => None,
    }
}

/// A bare word is a heading. With a period it is usually a speaker
/// ("PROLOGUE. Gentles, perchance…"), unless the line is centered.
fn bare_heading(up: &str, centered: bool) -> Option<Heading> {
    let bare = up.trim();
    let bare = if centered { bare.trim_end_matches('.') } else { bare };
    match bare.strip_prefix("THE ").unwrap_or(bare) {
        "PROLOGUE" | "INDUCTION" => Some(Heading::Opening(None)),
        "EPILOGUE" => Some(Heading::Epilogue),
        "END" | "FINIS" | "FINIS." | "END." => Some(Heading::End),
        _ => None,
    }
}

fn is_act_heading(line: &str) -> bool {
    matches!(parse_heading(line), Some(Heading::Act(..)))
}

fn is_body_opening_heading(line: &str) -> bool {
    matches!(parse_heading(line), Some(Heading::Act(..) | Heading::Opening(_)))
}

// ---------------------------------------------------------------------------
// Speakers
// ---------------------------------------------------------------------------

/// Splits `NAME. rest` or `NAME.` into the name and the rest, if the prefix is
/// shaped like a speaker name: 1–4 words, each starting with a capital letter
/// or a digit (`1. Watch.`), no sentence punctuation. Says nothing about case.
fn split_name_prefix(t: &str) -> Option<(&str, &str)> {
    let t = t.trim();
    whole_line_name(t).or_else(|| leading_name(t))
}

/// Whole line is a name: "HAMLET.", "MRS. PAGE.", "1. Watch." An inner ". " is
/// only allowed after a number or a title, so "COBWEB. Ready." is a speech.
fn whole_line_name(t: &str) -> Option<(&str, &str)> {
    let name = t.strip_suffix('.')?;
    let inner_ok = name.find(". ").is_none_or(|d| {
        let before = &name[..d];
        before.chars().all(|c| c.is_ascii_digit())
            || matches!(before.to_uppercase().as_str(), "MRS" | "MR" | "ST" | "DR" | "M")
    });
    (inner_ok && valid_name(name)).then_some((name.trim(), ""))
}

/// `NAME. rest`. In "1. Watch. text" the leading number belongs to the name.
fn leading_name(t: &str) -> Option<(&str, &str)> {
    let search_from = match t.find(". ") {
        Some(dot) if dot > 0 && t[..dot].chars().all(|c| c.is_ascii_digit()) => dot + 2,
        _ => 0,
    };
    let d = t[search_from..].find(". ")?;
    let (name, rest) = (&t[..search_from + d], t[search_from + d + 2..].trim());
    valid_name(name).then_some((name.trim(), rest))
}

/// 1–4 words of at most 32 characters together, each starting with a capital or a digit,
/// at least one of two or more letters ("O, O, O, O" and "I" are not names), and not a
/// heading or a stage direction.
fn valid_name(name: &str) -> bool {
    let name = name.trim();
    let words: Vec<&str> = name.split_whitespace().collect();
    name.chars().count() <= 32
        && (1..=4).contains(&words.len())
        && words.iter().all(|w| is_name_word(w))
        && name.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() >= 2)
        && !is_reserved_name(words[0], name)
}

fn is_name_word(w: &str) -> bool {
    w.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit())
        && w.chars().all(|c| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-' | '&' | '.' | ','))
}

/// Starts like a heading or a stage direction, or is "THE END".
fn is_reserved_name(first_word: &str, name: &str) -> bool {
    let first = first_word.trim_end_matches([',', '.']).to_lowercase();
    matches!(first.as_str(), "act" | "scene" | "contents" | "finis")
        || STRONG_DIRECTIONS.contains(&first.as_str())
        || name.eq_ignore_ascii_case("THE END")
}

/// The name starts with a capitalized word of 2+ letters (`PRINCE OF Morocco`, after a
/// number in `1 KEEPER`), so it is treated like an all-caps name and normalized to uppercase.
fn caps_led(name: &str) -> bool {
    let mut words = name.split_whitespace().skip_while(|w| w.chars().all(|c| c.is_ascii_digit()));
    words.next().is_some_and(|w| {
        let letters: Vec<char> = w.chars().filter(|c| c.is_alphabetic()).collect();
        letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase())
    })
}

/// A line in capitals with at least one real word: song titles, repeated titles.
fn is_caps_line(t: &str) -> bool {
    !t.chars().any(char::is_lowercase) && t.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() >= 2)
}

fn contains_strong_direction(t: &str) -> bool {
    t.split_whitespace().any(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-').to_lowercase();
        STRONG_DIRECTIONS.contains(&w.as_str())
    })
}

/// Words typical of stage directions (not of songs or letters).
/// Words that are common in speech or songs (music, within, above, comes…) are
/// deliberately left out.
const DIRECTION_VOCAB: &[&str] = &[
    "enters",
    "enter",
    "exit",
    "exeunt",
    "re-enter",
    "sits",
    "riseth",
    "passes",
    "pass",
    "appears",
    "descends",
    "ascends",
    "kneels",
    "flourish",
    "alarum",
    "alarums",
    "trumpet",
    "trumpets",
    "drum",
    "drums",
    "horns",
    "aside",
    "parley",
    "marcheth",
    "attending",
    "attended",
    "discovered",
    "unseen",
    "throws",
    "vanishes",
    "beaten",
    "retires",
    "manet",
    "dumb",
    "curtains",
    "leap",
    "leaps",
    "converse",
];

/// For a line set apart from the speech indent: is it a direction rather than a song or letter?
fn looks_like_direction(t: &str) -> bool {
    t.split_whitespace().any(|w| {
        let core = w.trim_matches(|c: char| !c.is_alphabetic() && c != '-' && c != '\'');
        let core = core.trim_end_matches("'s").trim_end_matches('\'');
        let letters: Vec<char> = core.chars().filter(|c| c.is_alphabetic()).collect();
        let caps_name = letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase());
        caps_name || DIRECTION_VOCAB.contains(&core.to_lowercase().as_str())
    })
}

fn clean_name(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace('’', "'")
}

// ---------------------------------------------------------------------------
// Stage directions
// ---------------------------------------------------------------------------

/// First words that always start a stage direction.
const STRONG_DIRECTIONS: &[&str] = &[
    "enter",
    "re-enter",
    "reenter",
    "exit",
    "exeunt",
    "manet",
    "manent",
    "flourish",
    "sennet",
    "tucket",
    "hautboys",
    "alarum",
    "alarums",
    "excursions",
];

/// First words that start a direction when the line is set apart from speech.
const WEAK_DIRECTIONS: &[&str] = &[
    "music",
    "thunder",
    "lightning",
    "drum",
    "drums",
    "trumpet",
    "trumpets",
    "sound",
    "sounds",
    "retreat",
    "shout",
    "shouts",
    "noise",
    "storm",
    "dies",
    "sings",
    "song",
    "kneels",
    "they",
    "cornets",
    "dance",
    "knocking",
    "knock",
    "knocks",
    "bell",
    "horns",
    "within",
    "alarm",
    "alarms",
    "march",
    "loud",
    "solemn",
    "aside",
];

/// Action verbs that, after a wide gap at the end of a spoken line, mark a
/// right-aligned direction (1994 edition: `Farewell.          Exit`).
const ACTION_WORDS: &[&str] = &[
    "dies", "die", "kneels", "kneel", "kisses", "kiss", "gives", "give", "giving", "strikes", "strike", "stabs",
    "stab", "sings", "reads", "draws", "drinks", "sleeps", "wakes", "falls", "rises", "weeps", "embraces", "fight",
    "fights", "wrestle", "play", "plays", "sits", "sit", "stands", "kills", "retires", "offers", "takes", "throws",
    "beats", "points", "whispers", "writes", "aside", "kisses", "beckons", "bows", "faints", "swoons", "descends",
    "ascends",
];

/// Words that start a right-aligned direction only after a very wide gap
/// (`All may be well.                    He kneels.`).
const PRONOUN_STARTS: &[&str] = &["he", "she", "they", "the", "a", "both", "all", "here", "it"];

fn first_word_lower(t: &str) -> String {
    t.split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric() && c != '-').to_lowercase()
}

/// If `text` ends with a right-aligned direction after a gap of spaces, returns
/// the byte offset where the direction starts.
fn trailing_direction(text: &str) -> Option<usize> {
    // The last gap of 3+ spaces after text decides.
    let (gap_start, gap_end) = last_wide_gap(text)?;
    let fw = first_word_lower(&text[gap_end..]);
    let fw = fw.as_str();
    let keyword = STRONG_DIRECTIONS.contains(&fw) || WEAK_DIRECTIONS.contains(&fw) || ACTION_WORDS.contains(&fw);
    let pronoun = PRONOUN_STARTS.contains(&fw) && gap_end - gap_start >= 6;
    (keyword || pronoun).then_some(gap_end)
}

/// Start and end of the rightmost run of 3+ spaces with text on both sides.
fn last_wide_gap(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut gaps = std::iter::successors(gap_before(bytes, bytes.len()), |&(start, _)| gap_before(bytes, start));
    gaps.find(|&(start, end)| end - start >= 3 && start > 0 && end < bytes.len())
}

/// Start and end of the run of spaces that holds the last space before `end`.
fn gap_before(bytes: &[u8], end: usize) -> Option<(usize, usize)> {
    let gap_end = bytes[..end].iter().rposition(|&b| b == b' ')? + 1;
    let gap_start = bytes[..gap_end].iter().rposition(|&b| b != b' ').map_or(0, |p| p + 1);
    Some((gap_start, gap_end))
}

// ---------------------------------------------------------------------------
// Per-play layout
// ---------------------------------------------------------------------------

/// How a play lays out speeches, learned from its own lines.
#[derive(Debug)]
pub struct Layout {
    /// Indentation of speaker lines (`  HAMLET. …` → 2).
    speaker_indent: usize,
    /// Indentation of speech that continues on following lines.
    cont_indent: usize,
    /// Speaker lines are indented less than continuation lines (1994 edition),
    /// so indentation tells speech from directions and speaker lines apart.
    hanging: bool,
    /// Mixed-case speaker abbreviations (`Ham`, `Laer`, `1. Watch`) that occur
    /// at least twice at the speaker indent.
    mixed_names: Vec<String>,
}

impl Layout {
    fn detect(lines: &[String]) -> Layout {
        let (speaker_indents, other_indents) = count_indents(lines);
        let speaker_indent = most_common(&speaker_indents).unwrap_or(0);
        let cont_indent = most_common(&other_indents).unwrap_or(speaker_indent);
        let hanging = cont_indent > speaker_indent;
        let mixed_names = if hanging { mixed_case_names(lines, speaker_indent) } else { Vec::new() };
        Layout { speaker_indent, cont_indent, hanging, mixed_names }
    }

    fn describe(&self) -> String {
        format!(
            "speaker indent {}, continuation indent {}{}{}",
            self.speaker_indent,
            self.cont_indent,
            if self.hanging { ", hanging" } else { "" },
            if self.mixed_names.is_empty() {
                String::new()
            } else {
                format!(", {} abbreviated speaker names", self.mixed_names.len())
            }
        )
    }

    /// Speaker name and the rest of the line, if this line starts a speech.
    fn speaker<'t>(&self, line: &'t str) -> Option<(String, &'t str)> {
        let ind = indent_of(line);
        if self.off_speaker_indent(ind) {
            return None;
        }
        let (name, rest) = split_name_prefix(line)?;
        if caps_led(name) {
            return self.caps_speaker(name, rest);
        }
        self.mixed_speaker(name, rest, ind)
    }

    /// In a hanging layout only lines at the speaker indent (±1) can start a speech.
    fn off_speaker_indent(&self, ind: usize) -> bool {
        self.hanging && ind.abs_diff(self.speaker_indent) > 1
    }

    /// A known mixed-case abbreviation (`Ham`) followed by speech, at the speaker indent of a hanging layout.
    fn mixed_speaker<'t>(&self, name: &str, rest: &'t str, ind: usize) -> Option<(String, &'t str)> {
        let name = clean_name(name);
        (self.hanging && ind == self.speaker_indent && !rest.is_empty() && self.mixed_names.contains(&name))
            .then_some((name, rest))
    }

    /// A capitalized name. Without indentation to go by, "NAME. rest" needs real speech
    /// after the name (not more capitals).
    fn caps_speaker<'t>(&self, name: &str, rest: &'t str) -> Option<(String, &'t str)> {
        let shouty_rest = !rest.is_empty() && !rest.chars().any(char::is_lowercase) && !rest.starts_with('[');
        (self.hanging || !shouty_rest).then(|| (clean_name(name).to_uppercase(), rest))
    }

    /// Indentation used by speech lines (speaker lines or continuation). In a
    /// hanging layout indentation drifts within a play (Henry V switches to 1/3),
    /// so anything from 1 to one past the continuation indent counts.
    fn is_speech_indent(&self, ind: usize) -> bool {
        if self.hanging {
            ind == self.speaker_indent || (1..=self.cont_indent + 1).contains(&ind)
        } else {
            ind == self.cont_indent || ind == self.speaker_indent
        }
    }

    /// Whether a line reads as speech: a speaker line (at the speaker indent, in a hanging
    /// layout), or a line at a hanging layout's continuation indent.
    fn reads_as_speech(&self, line: &PlayLine) -> bool {
        let speaker_line = line.speaker.is_some() && !(self.hanging && line.ind != self.speaker_indent);
        speaker_line || (self.hanging && line.ind == self.cont_indent)
    }

    /// Whether a line at `ind` ends a multi-line direction indented `dir_indent`: in a hanging
    /// layout, speech resuming at another indent, or a jump in indentation.
    fn ends_direction(&self, dir_indent: usize, ind: usize) -> bool {
        let speech_resumes = ind != dir_indent && self.is_speech_indent(ind);
        self.hanging && (speech_resumes || ind.abs_diff(dir_indent) > 8)
    }

    /// Whether a line at `ind` is back at speech after a bracket opened at `bracket_indent`.
    fn speech_after_bracket(&self, ind: usize, bracket_indent: usize) -> bool {
        ind == self.cont_indent && (self.hanging || bracket_indent != self.cont_indent)
    }
}

/// How often each indentation occurs on speaker lines and on other lines near the margin.
fn count_indents(lines: &[String]) -> (HashMap<usize, usize>, HashMap<usize, usize>) {
    let mut speaker: HashMap<usize, usize> = HashMap::new();
    let mut other: HashMap<usize, usize> = HashMap::new();
    for line in lines.iter().filter(|l| !l.trim().is_empty()) {
        let ind = indent_of(line);
        if looks_like_speaker_line(line.trim(), ind) {
            *speaker.entry(ind).or_default() += 1;
        } else if ind <= 6 {
            *other.entry(ind).or_default() += 1;
        }
    }
    (speaker, other)
}

/// Speaker candidates: capitalized names, or any "Name. speech" (abbreviations
/// such as "Ham. …") near the left margin.
fn looks_like_speaker_line(t: &str, ind: usize) -> bool {
    ind <= 3 && split_name_prefix(t).is_some_and(|(name, rest)| caps_led(name) || !rest.is_empty())
}

/// The most frequent indentation; ties go to the smaller one.
fn most_common(counts: &HashMap<usize, usize>) -> Option<usize> {
    counts.iter().max_by_key(|(&k, &v)| (v, usize::MAX - k)).map(|(&k, _)| k)
}

/// Mixed-case `Name. speech` prefixes at the speaker indent that occur at least twice, sorted.
fn mixed_case_names(lines: &[String], speaker_indent: usize) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let at_indent = lines.iter().filter(|l| indent_of(l) == speaker_indent);
    let prefixes = at_indent.filter_map(|l| split_name_prefix(l.trim()));
    for (name, _) in prefixes.filter(|&(name, rest)| !caps_led(name) && !rest.is_empty()) {
        *counts.entry(clean_name(name)).or_default() += 1;
    }
    let mut names: Vec<String> = counts.into_iter().filter(|(_, n)| *n >= 2).map(|(k, _)| k).collect();
    names.sort();
    names
}

// ---------------------------------------------------------------------------
// Per-work segmentation
// ---------------------------------------------------------------------------

struct Ctx<'a> {
    lines: &'a [String],
    work: u16,
    chunks: &'a mut Vec<Chunk>,
    speakers: &'a mut Vec<Speaker>,
    speaker_ids: &'a mut HashMap<(u16, String), u32>,
    warnings: &'a mut Vec<String>,
    review: &'a mut Review,
}

impl Ctx<'_> {
    fn push(&mut self, act: u8, scene: u8, speaker: Option<u32>, kind: Kind, line: usize, text: &str) {
        let text = text.trim();
        // Directions belong to no speaker, so speaker stats only see spoken words.
        let speaker = if kind == Kind::Direction { None } else { speaker };
        if text.chars().any(char::is_alphanumeric) {
            let start = offset_in(&self.lines[line], text);
            self.chunks.push(Chunk {
                work: self.work,
                act,
                scene: u32::from(scene),
                speaker,
                kind,
                line: to_u32(line),
                start,
                text: text.to_string(),
            });
        }
    }

    fn speaker_id(&mut self, name: String) -> u32 {
        let next = to_u32(self.speakers.len());
        let key = (self.work, name);
        if let Some(&id) = self.speaker_ids.get(&key) {
            return id;
        }
        self.speakers.push(Speaker { work: self.work, name: key.1.clone() });
        self.speaker_ids.insert(key, next);
        next
    }
}

/// Byte offset of `part` inside `line`. Every chunk is a slice of its line, so
/// pointer arithmetic is exact; `find` is a fallback that should never be needed.
fn offset_in(line: &str, part: &str) -> u32 {
    let base = line.as_ptr() as usize;
    let p = part.as_ptr() as usize;
    if p >= base && p + part.len() <= base + line.len() {
        to_u32(p - base)
    } else {
        to_u32(line.find(part).unwrap_or(0))
    }
}

struct PlayState {
    act: u8,
    scene: u8,
    speaker: Option<u32>,
    /// Start of a paragraph (previous line blank).
    para_start: bool,
    /// The previous line was an act/scene heading (next line may be its location).
    after_heading: bool,
    /// Inside a stage direction that spans lines, and its first line's indent.
    in_direction: Option<usize>,
    /// Inside a `[ ... ]` that has not closed yet: indent of its first line,
    /// how many lines it has run, and after how many it is given up as unclosed.
    in_bracket: Option<usize>,
    bracket_lines: usize,
    bracket_cap: usize,
    /// After a PROLOGUE / EPILOGUE heading: who speaks if no speaker is named.
    role: Option<&'static str>,
}

/// One non-blank line of a play, with what is known about it before it is classified.
struct PlayLine<'t> {
    i: usize,
    raw: &'t str,
    t: &'t str,
    ind: usize,
    fw: String,
    /// The previous line was blank.
    para_start: bool,
    /// The previous line was an act/scene heading.
    after_heading: bool,
    speaker: Option<(String, &'t str)>,
}

impl PlayState {
    fn new() -> PlayState {
        PlayState {
            act: 0,
            scene: 0,
            speaker: None,
            para_start: true,
            after_heading: false,
            in_direction: None,
            in_bracket: None,
            bracket_lines: 0,
            bracket_cap: UNCLOSED_BRACKET_LINES,
            role: None,
        }
    }

    fn blank_line(&mut self, hanging: bool) {
        self.para_start = true;
        // In the 1994 edition the location may follow the heading after a blank line.
        self.after_heading &= hanging;
        self.in_direction = None;
        self.in_bracket = None;
    }

    fn begin_line<'t>(&mut self, layout: &Layout, i: usize, raw: &'t str) -> PlayLine<'t> {
        let t = raw.trim();
        PlayLine {
            i,
            raw,
            t,
            ind: indent_of(raw),
            fw: first_word_lower(t),
            para_start: std::mem::replace(&mut self.para_start, false),
            after_heading: std::mem::replace(&mut self.after_heading, false),
            speaker: layout.speaker(raw),
        }
    }

    /// No one has spoken in this scene yet, and no prologue or epilogue speaks it.
    fn nobody_speaks(&self) -> bool {
        self.speaker.is_none() && self.role.is_none()
    }

    /// An open bracket ends when speech clearly resumes.
    fn close_bracket_on_speech(&mut self, layout: &Layout, line: &PlayLine) {
        let Some(bracket_indent) = self.in_bracket else { return };
        if line.speaker.is_some() || layout.speech_after_bracket(line.ind, bracket_indent) {
            self.in_bracket = None;
        }
    }

    fn enter_heading(&mut self, h: Heading, t: &str) {
        match h {
            Heading::Act(a, s) => (self.act, self.scene) = (a, s.unwrap_or(0)),
            Heading::Scene(s) => self.scene = s,
            Heading::Opening(s) => (self.act, self.scene) = (0, s.unwrap_or(0)),
            Heading::Epilogue => self.scene = 0,
            Heading::End => {}
        }
        self.speaker = None;
        self.in_direction = None;
        self.after_heading = matches!(h, Heading::Act(..) | Heading::Scene(_) | Heading::Opening(Some(_)));
        let up = t.to_uppercase();
        self.role = ["PROLOGUE", "EPILOGUE"].into_iter().find(|r| up.contains(r));
    }
}

fn segment_play(ctx: &mut Ctx, layout: &Layout, from: usize, end: usize) {
    let mut st = PlayState::new();
    let lines = ctx.lines;
    for (i, raw) in lines.iter().enumerate().take(end).skip(from) {
        if raw.trim().is_empty() {
            st.blank_line(layout.hanging);
            continue;
        }
        let line = st.begin_line(layout, i, raw);
        play_line(ctx, layout, &mut st, line);
    }
}

fn play_line(ctx: &mut Ctx, layout: &Layout, st: &mut PlayState, mut line: PlayLine) {
    st.close_bracket_on_speech(layout, &line);
    let outside_brackets = st.in_bracket.is_none();
    let handled = (outside_brackets && structural_line(ctx, layout, st, &mut line))
        || continue_direction(ctx, layout, st, &line)
        || (outside_brackets && set_apart_line(ctx, layout, st, &line));
    if !handled {
        push_speech_at(ctx, st, line.i, line.ind, line.t);
    }
}

/// Headings, a scene's location, and speaker lines. Returns whether the line was one.
fn structural_line(ctx: &mut Ctx, layout: &Layout, st: &mut PlayState, line: &mut PlayLine) -> bool {
    if let Some(h) = parse_heading(line.raw) {
        st.enter_heading(h, line.t);
        ctx.push(st.act, st.scene, None, Kind::Heading, line.i, line.t);
        return true;
    }
    if is_location(layout, line) {
        ctx.push(st.act, st.scene, None, Kind::Heading, line.i, line.t);
        return true;
    }
    let Some((name, rest)) = line.speaker.take() else { return false };
    let id = ctx.speaker_id(name);
    st.speaker = Some(id);
    st.role = None;
    st.in_direction = None;
    let name_part = &line.t[..line.t.len() - rest.len()];
    ctx.push(st.act, st.scene, Some(id), Kind::Speaker, line.i, name_part.trim_end_matches(['.', ' ']));
    if !rest.is_empty() {
        push_speech_at(ctx, st, line.i, line.ind, rest);
    }
    true
}

/// A scene's location on the line right after its heading (1994 edition).
fn is_location(layout: &Layout, line: &PlayLine) -> bool {
    let short = line.t.split_whitespace().count() <= 12;
    line.after_heading && short && !layout.reads_as_speech(line) && !reads_as_direction(line.t)
}

fn reads_as_direction(t: &str) -> bool {
    t.starts_with('[') || contains_strong_direction(t)
}

/// Continuation of a multi-line direction. Returns whether the line was one.
fn continue_direction(ctx: &mut Ctx, layout: &Layout, st: &mut PlayState, line: &PlayLine) -> bool {
    let Some(dir_indent) = st.in_direction else { return false };
    if layout.ends_direction(dir_indent, line.ind) {
        st.in_direction = None;
        return false;
    }
    push_with_brackets(ctx, st, line.i, line.ind, line.t, Kind::Direction);
    true
}

/// Song titles and stage directions; anything else is noted as speech. Returns whether the line was handled.
fn set_apart_line(ctx: &mut Ctx, layout: &Layout, st: &mut PlayState, line: &PlayLine) -> bool {
    let set_apart = !layout.is_speech_indent(line.ind);
    let off_speech = layout.hanging && set_apart;
    // Song titles and repeated titles in capitals.
    if off_speech && is_caps_line(line.t) && !line.t.starts_with('[') {
        ctx.push(st.act, st.scene, None, Kind::Heading, line.i, line.t);
        return true;
    }
    if starts_direction(layout, st, line, set_apart) {
        st.in_direction = Some(line.ind);
        push_with_brackets(ctx, st, line.i, line.ind, line.t, Kind::Direction);
        return true;
    }
    note_speech(ctx, layout, st, line);
    false
}

fn starts_direction(layout: &Layout, st: &PlayState, line: &PlayLine, set_apart: bool) -> bool {
    let fw = line.fw.as_str();
    // Exit / Exeunt / Re-enter never start a spoken line (checked against the
    // 1994 text), while "Enter" can ("Enter the house").
    let always = matches!(fw, "exit" | "exeunt" | "re-enter" | "reenter" | "manet" | "manent");
    let strong = STRONG_DIRECTIONS.contains(&fw) && (line.para_start || set_apart);
    // 1994 edition: set apart from speech and worded like a direction.
    let worded = layout.hanging && set_apart && looks_like_direction(without_trailing_direction(line.t));
    always || strong || weak_direction_start(layout, line, set_apart) || worded || modern_direction(layout, st, line)
}

/// Modern edition: a paragraph before anyone speaks that has "Enter", "Alarum"… in it is
/// the scene's opening direction, even when it starts at the margin ("Sound trumpets. Enter
/// the King…"). Later on, a paragraph set in by one space (where this edition puts its
/// directions) is one when it is worded like a direction (" Dumb-show. Enter Pericles…").
fn modern_direction(layout: &Layout, st: &PlayState, line: &PlayLine) -> bool {
    !layout.hanging && line.para_start && worded_as_direction(line.t, st.nobody_speaks(), line.ind == 1)
}

/// Whether a paragraph's first line `t` reads as a direction: one with "Enter", "Alarum"… in it
/// before anyone speaks, and also one with other direction words when it is set in by one space.
fn worded_as_direction(t: &str, nobody_speaks: bool, set_in: bool) -> bool {
    let strong = contains_strong_direction(t);
    (nobody_speaks && strong) || (set_in && (strong || looks_like_direction(t)))
}

/// "Music", "Dies", "Sings"… start a direction only when the line is indented past the speech.
fn weak_direction_start(layout: &Layout, line: &PlayLine, set_apart: bool) -> bool {
    let fw = line.fw.as_str();
    let weak = WEAK_DIRECTIONS.contains(&fw) || ACTION_WORDS.contains(&fw);
    weak && set_apart && line.ind > layout.cont_indent && (line.para_start || layout.hanging)
}

/// The line without a right-aligned "Exeunt" at its end.
fn without_trailing_direction(t: &str) -> &str {
    trailing_direction(t).map_or(t, |at| &t[..at])
}

/// Bookkeeping for a line of speech: who speaks it, and the review lists.
fn note_speech(ctx: &mut Ctx, layout: &Layout, st: &mut PlayState, line: &PlayLine) {
    // An unnamed prologue/epilogue speech belongs to that role.
    if let (None, Some(role)) = (st.speaker, st.role) {
        st.speaker = Some(ctx.speaker_id(role.to_string()));
    }
    review_speech(ctx, layout, st.speaker.is_none(), line);
}

/// Lists a speech line (not a bracketed one) for review: when it starts a paragraph indented past the speech, or
/// has no speaker.
fn review_speech(ctx: &mut Ctx, layout: &Layout, unattributed: bool, line: &PlayLine) {
    if line.t.starts_with('[') {
        return;
    }
    if line.para_start && line.ind > layout.cont_indent {
        ctx.review.indented_text_starts.push((ctx.work, to_u32(line.i)));
    }
    if unattributed {
        ctx.review.unattributed_text.push((ctx.work, to_u32(line.i)));
    }
}

/// Spoken text: brackets become directions, and so does a right-aligned
/// direction at the end of the line.
fn push_speech_at(ctx: &mut Ctx, st: &mut PlayState, line: usize, indent: usize, text: &str) {
    let text = text.trim_start();
    match trailing_direction(text) {
        Some(at) if st.in_bracket.is_none() => {
            push_with_brackets(ctx, st, line, indent, &text[..at], Kind::Text);
            push_with_brackets(ctx, st, line, indent, &text[at..], Kind::Direction);
        }
        _ => push_with_brackets(ctx, st, line, indent, text, Kind::Text),
    }
}

/// Pushes `text`, splitting out `[ ... ]` spans as directions. Text outside
/// brackets gets `outside` as its kind. Brackets may span lines (up to 4).
fn push_with_brackets(ctx: &mut Ctx, st: &mut PlayState, line: usize, indent: usize, text: &str, outside: Kind) {
    let mut rest = Some(text);
    while let Some(r) = rest {
        rest = if st.in_bracket.is_some() {
            inside_bracket(ctx, st, line, r, outside)
        } else {
            outside_bracket(ctx, st, line, indent, r, outside)
        };
    }
}

/// Text inside an open `[`: everything up to `]` is a direction. Returns the text after
/// the bracket, or `None` when nothing is left to push.
fn inside_bracket<'t>(ctx: &mut Ctx, st: &mut PlayState, line: usize, text: &'t str, outside: Kind) -> Option<&'t str> {
    let Some(j) = text.find(']') else {
        unclosed_bracket(ctx, st, line, text);
        return None;
    };
    ctx.push(st.act, st.scene, st.speaker, Kind::Direction, line, &text[..j]);
    st.in_bracket = None;
    let rest = &text[j + 1..];
    if outside == Kind::Text && exits_after_bracket(rest) {
        ctx.push(st.act, st.scene, st.speaker, Kind::Direction, line, rest);
        return None;
    }
    Some(rest)
}

/// A line of an open bracket's direction; after `bracket_cap` lines the bracket is taken as unclosed.
fn unclosed_bracket(ctx: &mut Ctx, st: &mut PlayState, line: usize, text: &str) {
    ctx.push(st.act, st.scene, st.speaker, Kind::Direction, line, text);
    st.bracket_lines += 1;
    if st.bracket_lines >= st.bracket_cap {
        st.in_bracket = None;
        ctx.warnings.push(format!("Unclosed '[' near line {}; stopped treating text as a direction.", line + 1));
    }
}

/// "[A dance] Exeunt": an exit right after a bracketed direction.
fn exits_after_bracket(rest: &str) -> bool {
    matches!(first_word_lower(rest).as_str(), "exit" | "exeunt") && !rest.contains('[')
}

/// Text outside brackets, up to the next `[`. Returns the text after the `[`, or `None` when there is none.
fn outside_bracket<'t>(
    ctx: &mut Ctx,
    st: &mut PlayState,
    line: usize,
    indent: usize,
    text: &'t str,
    outside: Kind,
) -> Option<&'t str> {
    let Some(j) = text.find('[') else {
        ctx.push(st.act, st.scene, st.speaker, outside, line, text);
        return None;
    };
    ctx.push(st.act, st.scene, st.speaker, outside, line, &text[..j]);
    let rest = &text[j + 1..];
    let span = bracket_span(ctx.lines, line, rest);
    // A `[` set inline after other text that never closes and is followed by speech is a stray
    // one (the modern edition's "[_Reads_.] [_So sweet a kiss…"): its text goes on as it was.
    // A right-aligned one ("sorry sight.           [Looks on his hands.") is still a direction.
    if span.is_some() || !inline_after_text(&text[..j]) || looks_like_direction(rest) {
        st.in_bracket = Some(indent);
        st.bracket_lines = 0;
        st.bracket_cap = span.map_or(UNCLOSED_BRACKET_LINES, |n| n.max(UNCLOSED_BRACKET_LINES));
    }
    Some(rest)
}

/// Whether `before`, the text before a `[` on its line, ends in a single space: the `[`
/// follows other text (or a closed bracket) inline, not at the start or after a wide gap.
fn inline_after_text(before: &str) -> bool {
    before.ends_with(' ') && !before.ends_with("  ")
}

/// Lines after which a `[` that doesn't close within its paragraph stops being a direction.
const UNCLOSED_BRACKET_LINES: usize = 4;

/// Most lines a bracketed direction spans. The look-ahead stops there, so a text full of `[`
/// in one long paragraph is not scanned to the paragraph's end for every bracket.
const MAX_BRACKET_LINES: usize = 40;

/// How many lines the bracket opened on line `line` spans (`rest` is its text there), if its
/// `]` comes before the paragraph ends (a blank line) and within [`MAX_BRACKET_LINES`].
fn bracket_span(lines: &[String], line: usize, rest: &str) -> Option<usize> {
    if rest.contains(']') {
        return Some(1);
    }
    let mut paragraph = lines.get(line + 1..)?.iter().take(MAX_BRACKET_LINES - 1).take_while(|l| !l.trim().is_empty());
    paragraph.position(|l| l.contains(']')).map(|i| i + 2)
}

fn segment_poem(ctx: &mut Ctx, from: usize, end: usize) {
    let mut section: u8 = 0;
    let lines = ctx.lines;
    for (i, line) in lines.iter().enumerate().take(end).skip(from) {
        let t = line.trim();
        let number = parse_number(t.trim_end_matches('.')).map(|n| u8::try_from(n).unwrap_or(u8::MAX));
        section = number.unwrap_or(section);
        let heading = number.is_some() || is_byline(t) || is_caps_line(t);
        ctx.push(0, section, None, if heading { Kind::Heading } else { Kind::Text }, i, t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings() {
        assert_eq!(parse_heading("ACT I"), Some(Heading::Act(1, None)));
        assert_eq!(parse_heading("ACT IV. SCENE 2."), Some(Heading::Act(4, Some(2))));
        assert_eq!(parse_heading("ACT I. SCENE 1."), Some(Heading::Act(1, Some(1))));
        assert_eq!(parse_heading("ACT Il. SCENE 1"), Some(Heading::Act(2, Some(1))), "lowercase L typo");
        assert_eq!(parse_heading("SCENE III. A room in the castle."), Some(Heading::Scene(3)));
        assert_eq!(parse_heading("Scene II. A Street."), Some(Heading::Scene(2)));
        assert_eq!(parse_heading("                            SCENE VII."), Some(Heading::Scene(7)));
        assert_eq!(parse_heading("THE PROLOGUE"), Some(Heading::Opening(None)));
        assert_eq!(parse_heading("                     THE PROLOGUE."), Some(Heading::Opening(None)));
        assert_eq!(parse_heading("                           EPILOGUE."), Some(Heading::Epilogue));
        assert_eq!(parse_heading("                      INDUCTION. SCENE I."), Some(Heading::Opening(Some(1))));
        assert_eq!(parse_heading("INDUCTION"), Some(Heading::Opening(None)));
        assert_eq!(parse_heading("SCENE: Verona; Mantua."), None);
        assert_eq!(parse_heading("SCENE:"), None);
        assert_eq!(parse_heading("SCENE. During the greater part of the Play in Verona"), None);
        assert_eq!(parse_heading("Scene individable, or poem unlimited"), None);
        assert_eq!(parse_heading("PROLOGUE."), None);
        assert_eq!(parse_heading("  PROLOGUE. Gentles, perchance you wonder at this show;"), None);
    }

    fn modern() -> Layout {
        Layout { speaker_indent: 0, cont_indent: 0, hanging: false, mixed_names: vec![] }
    }

    fn hanging() -> Layout {
        Layout { speaker_indent: 2, cont_indent: 4, hanging: true, mixed_names: vec!["Ham".into(), "1. Watch".into()] }
    }

    fn sp(l: &Layout, line: &str) -> Option<(String, String)> {
        l.speaker(line).map(|(n, r)| (n, r.to_string()))
    }

    #[test]
    fn speakers_modern() {
        let l = modern();
        assert_eq!(sp(&l, "HAMLET."), Some(("HAMLET".into(), "".into())));
        assert_eq!(sp(&l, "LADY MACBETH."), Some(("LADY MACBETH".into(), "".into())));
        assert_eq!(sp(&l, "FIRST LORD."), Some(("FIRST LORD".into(), "".into())));
        assert_eq!(sp(&l, "MRS. PAGE."), Some(("MRS. PAGE".into(), "".into())));
        assert_eq!(sp(&l, "1 KEEPER."), Some(("1 KEEPER".into(), "".into())));
        assert_eq!(sp(&l, "2 WATCHMAN. Ay."), Some(("2 WATCHMAN".into(), "Ay.".into())));
        assert_eq!(sp(&l, "HAMLET. To be, or not to be"), Some(("HAMLET".into(), "To be, or not to be".into())));
        assert_eq!(sp(&l, "O, O, O, O."), None);
        assert_eq!(sp(&l, "COBWEB. READY."), None, "without indentation, a shouted rest is not speech");
        assert_eq!(sp(&l, "I."), None);
        assert_eq!(sp(&l, "To be, or not to be."), None);
        assert_eq!(sp(&l, "ESCALUS, Prince of Verona."), None);
        assert_eq!(sp(&l, "Ham. Nay come!"), None, "mixed case needs a hanging layout");
    }

    #[test]
    fn speakers_hanging() {
        let l = hanging();
        assert_eq!(
            sp(&l, "  COUNTESS. In delivering my son"),
            Some(("COUNTESS".into(), "In delivering my son".into()))
        );
        assert_eq!(sp(&l, "  LAFEU.  [Kneeling]  Pardon"), Some(("LAFEU".into(), "[Kneeling]  Pardon".into())));
        assert_eq!(sp(&l, "  Ham. Nay come! again!"), Some(("Ham".into(), "Nay come! again!".into())));
        assert_eq!(sp(&l, "  2. Watch. [aside] I know that Deformed."), None, "not in mixed_names");
        assert_eq!(
            sp(&l, "  1. Watch. How if 'a will not stand?"),
            Some(("1. Watch".into(), "How if 'a will not stand?".into()))
        );
        assert_eq!(
            sp(&l, "  OTHELLO.               What if I do obey?"),
            Some(("OTHELLO".into(), "What if I do obey?".into()))
        );
        assert_eq!(sp(&l, "    Ay. I will."), None, "continuation indent");
        assert_eq!(sp(&l, "  COBWEB. Ready."), Some(("COBWEB".into(), "Ready.".into())));
        assert_eq!(sp(&l, "  LYSANDER. Proceed, Moon."), Some(("LYSANDER".into(), "Proceed, Moon.".into())));
        assert_eq!(sp(&l, "  Ay. I will."), None, "unknown mixed-case name");
        assert_eq!(sp(&l, "                                    DIANA CAPILET.'"), None);
    }

    #[test]
    fn trailing_directions() {
        let at = |s: &str| trailing_direction(s).map(|i| s[i..].to_string());
        assert_eq!(at("Heaven bless him! Farewell, Bertram.            Exit"), Some("Exit".into()));
        assert_eq!(at("All may be well.                                  He kneels."), Some("He kneels.".into()));
        assert_eq!(at("Come, my lord.                                They play."), Some("They play.".into()));
        assert_eq!(at("Nay, then.   Exeunt"), Some("Exeunt".into()));
        assert_eq!(at("To be, or not to be, that is the question"), None);
        assert_eq!(at("Sirrah,   the man"), None, "pronoun start needs a wide gap");
    }
}
