//! Turns a run of text into normalized, lowercase words.
//!
//! Rules:
//! - A word is a run of letters (any script, so `æ` and `é` count).
//! - Apostrophes between letters stay in the word: `o'er`, `beauty's`, `i'll`.
//! - A leading `’` (right single quote) is an elision and stays: `’tis` → `'tis`.
//!   A leading `‘` or `'` is usually an opening quote and is dropped, unless the
//!   word is a known elision (`'tis`, `'gainst`, …).
//! - A trailing apostrophe is dropped (it is usually a closing quote or a plural
//!   possessive), except for known elisions: `th'`, `o'`, `i'`, …
//! - A single hyphen between letters stays: `self-love` is one word.
//!   `--` and dashes split words. The 1994 edition also writes a dash as a
//!   single hyphen (`pity-they are virtues`); a hyphen counts as a dash when the
//!   next word is a pronoun or conjunction that starts a new clause, or when a
//!   capital follows a lowercase letter (`madam-Sir`).
//! - Digits, underscores (Gutenberg italics) and other punctuation split words.
//! - Curly apostrophes become `'`.

/// Words that keep a leading apostrophe even when written with `'` or `‘`.
const LEADING_ELISIONS: &[&str] = &[
    "tis", "twas", "twere", "twill", "twould", "twixt", "tween", "gainst", "em", "mongst", "scape",
    "bout", "s", "t",
];

/// Words that keep a trailing apostrophe (`th' other`, `o' the`, `i' faith`).
const TRAILING_ELISIONS: &[&str] = &["th", "o", "i", "wi", "ne", "ha", "ta"];

/// Words that start a new clause: a hyphen right before one of them is a dash.
const DASH_FOLLOWERS: &[&str] = &[
    "they", "he", "she", "i", "you", "we", "it", "but", "and", "or", "what", "how", "why", "when",
    "the", "that", "this", "my", "his", "her", "your", "our", "their", "thou", "thee", "nay", "ay",
    "yes", "if", "not",
];

/// Whether the hyphen at `i` (between two letters) is really a dash.
fn hyphen_is_dash(chars: &[char], i: usize) -> bool {
    if chars[i + 1].is_uppercase() && chars[i - 1].is_lowercase() {
        return true;
    }
    let next: String = chars[i + 1..]
        .iter()
        .take_while(|c| c.is_alphabetic())
        .flat_map(|c| c.to_lowercase())
        .collect();
    // "by-and-by", "one-and-twenty", "he'll": the follower is part of a longer word.
    let after = chars.get(i + 1 + next.chars().count()).copied();
    let continues = after.is_some_and(|c| is_apostrophe(c) || c == '-');
    DASH_FOLLOWERS.contains(&next.as_str()) && !continues
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | '‘' | 'ʼ')
}

/// A word and where it sits in the source text (byte offsets, end exclusive).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub word: String,
}

pub fn tokenize(text: &str) -> Vec<String> {
    tokenize_spans(text).into_iter().map(|s| s.word).collect()
}

pub fn tokenize_into(text: &str, out: &mut Vec<String>) {
    out.extend(tokenize_spans(text).into_iter().map(|s| s.word));
}

/// Words with their byte ranges in `text`. A kept leading apostrophe is part of
/// the range; a dropped opening quote is not.
pub fn tokenize_spans(text: &str) -> Vec<Span> {
    let indexed: Vec<(usize, char)> = text.char_indices().collect();
    let chars: Vec<char> = indexed.iter().map(|&(_, c)| c).collect();
    let n = chars.len();
    let byte_at = |i: usize| if i < n { indexed[i].0 } else { text.len() };
    let letter = |i: usize| i < n && chars[i].is_alphabetic();
    let mut out = Vec::new();
    let mut i = 0;

    while i < n {
        let c = chars[i];
        let prev_is_letter = i > 0 && chars[i - 1].is_alphabetic();
        let leading_apostrophe = is_apostrophe(c) && letter(i + 1) && !prev_is_letter;
        if !c.is_alphabetic() && !leading_apostrophe {
            i += 1;
            continue;
        }

        let start = i;
        if leading_apostrophe {
            i += 1;
        }

        let mut word = String::new();
        while i < n {
            let c = chars[i];
            if c.is_alphabetic() {
                word.extend(c.to_lowercase());
                i += 1;
            } else if is_apostrophe(c) && !word.is_empty() && letter(i + 1) {
                word.push('\'');
                i += 1;
            } else if c == '-' && !word.is_empty() && letter(i + 1) && chars[i - 1] != '-' && !hyphen_is_dash(&chars, i) {
                word.push('-');
                i += 1;
            } else {
                break;
            }
        }

        if i < n && is_apostrophe(chars[i]) && TRAILING_ELISIONS.contains(&word.as_str()) {
            word.push('\'');
            i += 1;
        }

        let mut span_start = start;
        if leading_apostrophe {
            let keep = chars[start] == '’' || LEADING_ELISIONS.contains(&word.as_str());
            if keep {
                word.insert(0, '\'');
            } else {
                span_start = start + 1;
            }
        }

        // "&c." (et cetera) would otherwise produce the word "c".
        if word == "c" && start > 0 && chars[start - 1] == '&' {
            continue;
        }

        out.push(Span { start: byte_at(span_start), end: byte_at(i), word });
    }
    out
}

/// Normalizes a search query the same way words are normalized: lowercase,
/// curly apostrophes straightened, surrounding space trimmed.
pub fn normalize_query(q: &str) -> String {
    q.trim()
        .chars()
        .map(|c| if is_apostrophe(c) { '\'' } else { c })
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{normalize_query, tokenize, tokenize_spans};

    fn t(s: &str) -> Vec<String> {
        tokenize(s)
    }

    fn v(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plain_words_lowercase() {
        assert_eq!(t("To be, or not to be"), v(&["to", "be", "or", "not", "to", "be"]));
    }

    #[test]
    fn internal_apostrophes_stay() {
        assert_eq!(t("beauty’s rose"), v(&["beauty's", "rose"]));
        assert_eq!(t("O’er the hill, I’ll go"), v(&["o'er", "the", "hill", "i'll", "go"]));
        assert_eq!(t("ne'er ta’en"), v(&["ne'er", "ta'en"]));
    }

    #[test]
    fn leading_elisions() {
        assert_eq!(t("’Tis true"), v(&["'tis", "true"]));
        assert_eq!(t("'Twas brillig"), v(&["'twas", "brillig"]));
        assert_eq!(t("’gainst the wind"), v(&["'gainst", "the", "wind"]));
    }

    #[test]
    fn opening_quotes_are_dropped() {
        assert_eq!(t("‘Come hither,’ said he"), v(&["come", "hither", "said", "he"]));
        assert_eq!(t("'Hello'"), v(&["hello"]));
    }

    #[test]
    fn trailing_elisions_kept_other_trailing_apostrophes_dropped() {
        assert_eq!(t("th’ other side"), v(&["th'", "other", "side"]));
        assert_eq!(t("o’ th’ town"), v(&["o'", "th'", "town"]));
        assert_eq!(t("i’ faith"), v(&["i'", "faith"]));
        assert_eq!(t("the lovers’ vows"), v(&["the", "lovers", "vows"]));
    }

    #[test]
    fn hyphenated_words_stay_whole() {
        assert_eq!(t("self-love"), v(&["self-love"]));
        assert_eq!(t("purple-colour’d face"), v(&["purple-colour'd", "face"]));
        assert_eq!(t("o’er-leap"), v(&["o'er-leap"]));
    }

    #[test]
    fn single_hyphen_dashes_split() {
        assert_eq!(t("with pity-they are virtues"), v(&["with", "pity", "they", "are", "virtues"]));
        assert_eq!(t("Good madam-Sir, I come"), v(&["good", "madam", "sir", "i", "come"]));
        assert_eq!(t("to-morrow, to-night"), v(&["to-morrow", "to-night"]));
        assert_eq!(t("by-and-by, one-and-twenty"), v(&["by-and-by", "one-and-twenty"]));
        assert_eq!(t("fore-betrayed"), v(&["fore-betrayed"]));
        assert_eq!(t("the-whose"), v(&["the-whose"]), "only listed followers split");
    }

    #[test]
    fn dashes_split_words() {
        assert_eq!(t("word--word"), v(&["word", "word"]));
        assert_eq!(t("word—word"), v(&["word", "word"]));
        assert_eq!(t("well- and"), v(&["well", "and"]));
        assert_eq!(t("-ish"), v(&["ish"]));
    }

    #[test]
    fn italics_digits_and_punctuation_split() {
        assert_eq!(t("[_Exit._]"), v(&["exit"]));
        assert_eq!(t("Sonnet 18: summer’s day."), v(&["sonnet", "summer's", "day"]));
        assert_eq!(t("Hail; farewell! (aside)"), v(&["hail", "farewell", "aside"]));
    }

    #[test]
    fn et_cetera_is_skipped() {
        assert_eq!(t("bread, beer, &c."), v(&["bread", "beer"]));
    }

    #[test]
    fn non_ascii_letters() {
        assert_eq!(t("Dramatis Personæ"), v(&["dramatis", "personæ"]));
        assert_eq!(t("Æsop"), v(&["æsop"]));
    }

    #[test]
    fn spans_point_at_the_source() {
        let text = "‘Come,’ quoth he; ’Tis self-love—o’er.";
        let spans = tokenize_spans(text);
        let got: Vec<(&str, &str)> = spans.iter().map(|s| (s.word.as_str(), &text[s.start..s.end])).collect();
        assert_eq!(
            got,
            vec![("come", "Come"), ("quoth", "quoth"), ("he", "he"), ("'tis", "’Tis"), ("self-love", "self-love"), ("o'er", "o’er")]
        );
    }

    #[test]
    fn queries_normalize_like_words() {
        assert_eq!(normalize_query("  O’er "), "o'er");
        assert_eq!(normalize_query("LOVE"), "love");
    }

    #[test]
    fn all_caps_speaker_names() {
        assert_eq!(t("LADY MACBETH."), v(&["lady", "macbeth"]));
    }
}
