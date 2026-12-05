//! The pinned test texts: Project Gutenberg files whose SHA-256 is fixed, so the real-text tests (and CI) read
//! exactly the same content everywhere. `ingest --text NAME` downloads one (or `all`) to `data/raw/` and checks
//! it against its pin; a revised file on gutenberg.org fails the check until the pin and the tests are updated.

use anyhow::{anyhow, Result};

use crate::download::Wanted;

/// One pinned Gutenberg text.
#[derive(Debug, PartialEq)]
pub struct PinnedText {
    /// The name for `--text`.
    pub name: &'static str,
    pub ebook: u32,
    pub url: &'static str,
    pub sha256: &'static str,
}

/// Smallest plausible size of a pinned text (the Sonnets are about 120 kB); anything smaller is an error page.
const MIN_BYTES: u64 = 50_000;

/// The generic profile's test texts (Butler's prose translations of Homer, and Frankenstein) and two single
/// Shakespeare files that `Profile::segment_any` must still read as Shakespeare.
pub const TEXTS: &[PinnedText] = &[
    PinnedText {
        name: "iliad",
        ebook: 2199,
        url: "https://www.gutenberg.org/cache/epub/2199/pg2199.txt",
        sha256: "72673dcefeaa5d302b4ac1cc9ce6fd0b236831e816de41391e5cfe138ab5b077",
    },
    PinnedText {
        name: "odyssey",
        ebook: 1727,
        url: "https://www.gutenberg.org/cache/epub/1727/pg1727.txt",
        sha256: "b167ce5e348bf805dfe4355dff2eae5c2e522b11cce003a6f98bb65a753bbc69",
    },
    PinnedText {
        name: "frankenstein",
        ebook: 84,
        url: "https://www.gutenberg.org/cache/epub/84/pg84.txt",
        sha256: "2b97b7f8aad508649481d8dd4f6b54f9b965ddb3ba634e9151c815f537b49e42",
    },
    PinnedText {
        name: "hamlet",
        ebook: 1524,
        url: "https://www.gutenberg.org/cache/epub/1524/pg1524.txt",
        sha256: "31584c19795779431b5933499a45b9cecb03e8c246b6ea7e245a2b6d65e8e784",
    },
    PinnedText {
        name: "sonnets",
        ebook: 1041,
        url: "https://www.gutenberg.org/cache/epub/1041/pg1041.txt",
        sha256: "4a3a5466591e30ca93b2c19daeb24770bb08833b57b1616c972b97246e23580f",
    },
];

impl PinnedText {
    /// Its file in `data/raw/`, named like Gutenberg's: `pg2199.txt`.
    pub fn file_name(&self) -> String {
        format!("pg{}.txt", self.ebook)
    }

    /// What to download: its one URL, checked against its pin.
    pub fn wanted(&self) -> Wanted<'_> {
        Wanted { urls: std::slice::from_ref(&self.url), min_bytes: MIN_BYTES, sha256: Some(self.sha256) }
    }
}

/// The texts `name` stands for: one by its name, or `all`.
pub fn select(name: &str) -> Result<Vec<&'static PinnedText>> {
    if name == "all" {
        return Ok(TEXTS.iter().collect());
    }
    let text = TEXTS.iter().find(|t| t.name == name);
    let names: Vec<&str> = TEXTS.iter().map(|t| t.name).collect();
    text.map(|t| vec![t]).ok_or_else(|| anyhow!("no pinned text `{name}`; use one of {} or all", names.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_selected_by_name_or_all() {
        assert_eq!(select("all").expect("all").len(), TEXTS.len());
        let iliad = select("iliad").expect("known");
        assert_eq!(iliad.iter().map(|t| t.file_name()).collect::<Vec<_>>(), ["pg2199.txt"]);
        let err = select("beowulf").unwrap_err().to_string();
        assert_eq!(err, "no pinned text `beowulf`; use one of iliad, odyssey, frankenstein, hamlet, sonnets or all");
    }

    #[test]
    fn each_text_is_pinned_to_one_gutenberg_url() {
        for text in TEXTS {
            let wanted = text.wanted();
            assert_eq!(wanted.urls, [text.url]);
            assert!(text.url.ends_with(&format!("/{}/{}", text.ebook, text.file_name())), "{}", text.url);
            assert_eq!(wanted.sha256.map(str::len), Some(64));
        }
    }
}
