//! Hand-curated metadata for each work, matched against the titles in the
//! Gutenberg table of contents.
//!
//! Years are approximate composition dates (scholarly estimates vary by a few
//! years); they are only used to order works on a timeline.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Genre {
    Comedy,
    History,
    Tragedy,
    Romance,
    Poetry,
    Unknown,
}

impl Genre {
    pub fn as_str(self) -> &'static str {
        match self {
            Genre::Comedy => "comedy",
            Genre::History => "history",
            Genre::Tragedy => "tragedy",
            Genre::Romance => "romance",
            Genre::Poetry => "poetry",
            Genre::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum WorkKind {
    Play,
    Sonnets,
    Poem,
    /// A whole text in the generic profile (a book), split into sections.
    Book,
}

impl WorkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WorkKind::Play => "play",
            WorkKind::Sonnets => "sonnets",
            WorkKind::Poem => "poem",
            WorkKind::Book => "book",
        }
    }
}

#[derive(Debug)]
pub struct WorkMeta {
    /// Alternative key sets: the work matches if every key of any one set
    /// appears in the normalized (uppercase, straight-apostrophe) title.
    pub keys: &'static [&'static [&'static str]],
    pub short: &'static str,
    pub genre: Genre,
    pub year: u16,
    pub kind: WorkKind,
}

use Genre::*;
use WorkKind::*;

const fn m(
    keys: &'static [&'static [&'static str]],
    short: &'static str,
    genre: Genre,
    year: u16,
    kind: WorkKind,
) -> WorkMeta {
    WorkMeta { keys, short, genre, year, kind }
}

/// The author of every work the Shakespeare profile reads.
pub const SHAKESPEARE: &str = "William Shakespeare";

pub const WORKS: &[WorkMeta] = &[
    // Poetry
    m(&[&["SONNETS"]], "Sonnets", Poetry, 1609, Sonnets),
    m(&[&["COMPLAINT"]], "A Lover's Complaint", Poetry, 1609, Poem),
    m(&[&["PILGRIM"]], "The Passionate Pilgrim", Poetry, 1599, Poem),
    m(&[&["PHOENIX"]], "The Phoenix and the Turtle", Poetry, 1601, Poem),
    m(&[&["LUCRECE"]], "The Rape of Lucrece", Poetry, 1594, Poem),
    m(&[&["VENUS"]], "Venus and Adonis", Poetry, 1593, Poem),
    // Histories (more specific keys first)
    m(&[&["FIRST PART", "HENRY THE FOURTH"], &["FIRST PART", "HENRY IV"]], "1 Henry IV", History, 1597, Play),
    m(&[&["SECOND PART", "HENRY THE FOURTH"], &["SECOND PART", "HENRY IV"]], "2 Henry IV", History, 1598, Play),
    m(&[&["HENRY THE FIFTH"]], "Henry V", History, 1599, Play),
    m(&[&["FIRST PART", "HENRY THE SIXTH"]], "1 Henry VI", History, 1592, Play),
    m(&[&["SECOND PART", "HENRY THE SIXTH"]], "2 Henry VI", History, 1591, Play),
    m(&[&["THIRD PART", "HENRY THE SIXTH"]], "3 Henry VI", History, 1591, Play),
    m(&[&["HENRY THE EIGHTH"]], "Henry VIII", History, 1613, Play),
    m(&[&["KING JOHN"]], "King John", History, 1596, Play),
    m(&[&["RICHARD THE SECOND"]], "Richard II", History, 1595, Play),
    m(&[&["RICHARD THE THIRD"], &["RICHARD III"]], "Richard III", History, 1592, Play),
    // Tragedies
    m(&[&["CLEOPATRA"]], "Antony and Cleopatra", Tragedy, 1606, Play),
    m(&[&["CORIOLANUS"]], "Coriolanus", Tragedy, 1608, Play),
    m(&[&["HAMLET"]], "Hamlet", Tragedy, 1600, Play),
    m(&[&["JULIUS CAESAR"]], "Julius Caesar", Tragedy, 1599, Play),
    m(&[&["KING LEAR"]], "King Lear", Tragedy, 1606, Play),
    m(&[&["MACBETH"]], "Macbeth", Tragedy, 1606, Play),
    m(&[&["OTHELLO"]], "Othello", Tragedy, 1604, Play),
    m(&[&["ROMEO"]], "Romeo and Juliet", Tragedy, 1595, Play),
    m(&[&["TIMON"]], "Timon of Athens", Tragedy, 1606, Play),
    m(&[&["TITUS"]], "Titus Andronicus", Tragedy, 1592, Play),
    // Printed among the tragedies in the First Folio; often called a "problem play".
    m(&[&["TROILUS"]], "Troilus and Cressida", Tragedy, 1602, Play),
    // Romances
    m(&[&["CYMBELINE"]], "Cymbeline", Romance, 1610, Play),
    m(&[&["PERICLES"]], "Pericles", Romance, 1607, Play),
    m(&[&["TEMPEST"]], "The Tempest", Romance, 1611, Play),
    m(&[&["WINTER"]], "The Winter's Tale", Romance, 1610, Play),
    m(&[&["KINSMEN"]], "The Two Noble Kinsmen", Romance, 1613, Play),
    // Comedies
    m(&[&["ENDS WELL"]], "All's Well That Ends Well", Comedy, 1605, Play),
    m(&[&["AS YOU LIKE"]], "As You Like It", Comedy, 1599, Play),
    m(&[&["ERRORS"]], "The Comedy of Errors", Comedy, 1594, Play),
    m(&[&["LABOUR"]], "Love's Labour's Lost", Comedy, 1595, Play),
    m(&[&["MEASURE FOR MEASURE"]], "Measure for Measure", Comedy, 1603, Play),
    m(&[&["MERCHANT"]], "The Merchant of Venice", Comedy, 1597, Play),
    m(&[&["MERRY WIVES"]], "The Merry Wives of Windsor", Comedy, 1597, Play),
    m(&[&["MIDSUMMER"]], "A Midsummer Night's Dream", Comedy, 1595, Play),
    m(&[&["MUCH ADO"]], "Much Ado About Nothing", Comedy, 1598, Play),
    m(&[&["TAMING"]], "The Taming of the Shrew", Comedy, 1590, Play),
    m(&[&["TWELFTH"]], "Twelfth Night", Comedy, 1601, Play),
    m(&[&["TWO GENTLEMEN"]], "The Two Gentlemen of Verona", Comedy, 1590, Play),
];

/// Find metadata for a title already normalized with [`crate::normalize::norm_title`].
pub fn lookup(norm_title: &str) -> Option<&'static WorkMeta> {
    WORKS.iter().find(|meta| meta.keys.iter().any(|set| set.iter().all(|k| norm_title.contains(k))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normalize::norm_title;

    #[test]
    fn titles_resolve_to_the_right_work() {
        let cases = [
            ("THE SONNETS", "Sonnets"),
            ("THE FIRST PART OF KING HENRY THE FOURTH", "1 Henry IV"),
            ("THE SECOND PART OF KING HENRY THE SIXTH", "2 Henry VI"),
            ("THE TRAGEDY OF OTHELLO, THE MOOR OF VENICE", "Othello"),
            ("THE MERCHANT OF VENICE", "The Merchant of Venice"),
            ("LOVE’S LABOUR’S LOST", "Love's Labour's Lost"),
            ("THE TRAGEDY OF JULIUS CAESAR", "Julius Caesar"),
            ("THE TRAGEDY OF ANTONY AND CLEOPATRA", "Antony and Cleopatra"),
            ("KING RICHARD THE THIRD", "Richard III"),
            // 1994 World Library edition spellings
            ("ALLS WELL THAT ENDS WELL", "All's Well That Ends Well"),
            ("SECOND PART OF KING HENRY IV", "2 Henry IV"),
            ("KING RICHARD III", "Richard III"),
            ("KING RICHARD THE SECOND", "Richard II"),
            ("THE TRAGEDY OF OTHELLO, MOOR OF VENICE", "Othello"),
            ("THE HISTORY OF TROILUS AND CRESSIDA", "Troilus and Cressida"),
            ("TWELFTH NIGHT; OR, WHAT YOU WILL", "Twelfth Night"),
            ("A LOVER'S COMPLAINT", "A Lover's Complaint"),
        ];
        for (title, short) in cases {
            let meta = lookup(&norm_title(title)).unwrap_or_else(|| panic!("no match for {title}"));
            assert_eq!(meta.short, short, "{title}");
        }
    }
}
