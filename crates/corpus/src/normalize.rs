//! Small text helpers shared by segmentation and tokenization.

/// Uppercase, straight apostrophes, collapsed whitespace, no trailing period.
/// Used to compare titles from the table of contents with headings in the body.
pub fn norm_title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        for c in word.chars() {
            match c {
                '’' | '‘' => out.push('\''),
                _ => out.extend(c.to_uppercase()),
            }
        }
    }
    while out.ends_with('.') {
        out.pop();
    }
    out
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
    let value = |c: char| match c.to_ascii_uppercase() {
        'I' => Some(1u16),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        _ => None,
    };
    let digits: Option<Vec<u16>> = s.chars().map(value).collect();
    let digits = digits?;
    let mut total: i32 = 0;
    for (i, &d) in digits.iter().enumerate() {
        if digits.get(i + 1).is_some_and(|&next| next > d) {
            total -= i32::from(d);
        } else {
            total += i32::from(d);
        }
    }
    let total = u16::try_from(total).ok().filter(|&t| t > 0)?;
    // Reject non-canonical spellings such as "IIII" or "VX" by round-tripping.
    (to_roman(total) == s.to_ascii_uppercase()).then_some(total)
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
