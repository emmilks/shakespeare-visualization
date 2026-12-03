//! Small text helpers shared by segmentation and tokenization.

/// Uppercase, straight apostrophes, collapsed whitespace, no trailing period.
/// Used to compare titles from the table of contents with headings in the body.
pub fn norm_title(s: &str) -> String {
    let words: Vec<String> = s.split_whitespace().map(|w| w.replace(['’', '‘'], "'").to_uppercase()).collect();
    words.join(" ").trim_end_matches('.').to_string()
}

/// Parse a Roman numeral (I..C range is plenty) or an Arabic number.
/// Returns `None` for anything else, including empty strings.
pub fn parse_number(s: &str) -> Option<u16> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse().ok().filter(|&n| n > 0);
    }
    parse_roman(s)
}

fn parse_roman(s: &str) -> Option<u16> {
    let digits: Vec<u16> = s.chars().map(roman_value).collect::<Option<_>>()?;
    // A digit before a larger one is subtracted ("IV" = 5 - 1).
    let signed = |(i, &d): (usize, &u16)| {
        let smaller = digits.get(i + 1).is_some_and(|&next| next > d);
        if smaller { -i32::from(d) } else { i32::from(d) }
    };
    let total: i32 = digits.iter().enumerate().map(signed).sum();
    let total = u16::try_from(total).ok().filter(|&t| t > 0)?;
    // Reject non-canonical spellings such as "IIII" or "VX" by round-tripping.
    (to_roman(total) == s.to_ascii_uppercase()).then_some(total)
}

fn roman_value(c: char) -> Option<u16> {
    match c.to_ascii_uppercase() {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        _ => None,
    }
}

fn to_roman(mut n: u16) -> String {
    const TABLE: [(u16, &str); 9] = [
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (v, s) in TABLE {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_normalize() {
        assert_eq!(norm_title("  Love’s   Labour’s Lost. "), "LOVE'S LABOUR'S LOST");
    }

    #[test]
    fn numbers_parse() {
        assert_eq!(parse_number("I"), Some(1));
        assert_eq!(parse_number("iv"), Some(4));
        assert_eq!(parse_number("XIX"), Some(19));
        assert_eq!(parse_number("154"), Some(154));
        assert_eq!(parse_number("IIII"), None);
        assert_eq!(parse_number("INDIVIDABLE"), None);
        assert_eq!(parse_number("DURING"), None);
        assert_eq!(parse_number(""), None);
    }
}
