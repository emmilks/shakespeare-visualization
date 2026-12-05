//! Text profiles: how a text is split into works and sections, and which statistics
//! apply to it. `corpus.bin` records the profile that built it.

use serde::{Deserialize, Serialize};

use crate::generic::segment_generic;
use crate::segment::{segment, Edition, Segmented};
use crate::works::{Genre, WorkKind};

/// How a text is segmented. The variant order is part of the `corpus.bin` format (postcard stores the
/// variant's index); the browser gets the lowercase name (`"shakespeare"`, `"generic"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    /// eBook #100, the complete works: plays (acts, scenes, speakers, stage directions),
    /// the Sonnets and the poems.
    Shakespeare,
    /// Any text: one work in sections found from its headings ([`crate::generic`]).
    Generic,
}

impl Profile {
    /// Splits `raw` the way this profile reads texts.
    pub fn segment(self, raw: &str) -> Segmented {
        match self {
            Profile::Shakespeare => segment(raw),
            Profile::Generic => segment_generic(raw),
        }
    }

    /// Segments `raw` with the profile that fits it: Shakespeare when the Shakespeare profile finds works in
    /// it and the text is Shakespeare's (by its Gutenberg header's `Author:`, the 1994 edition's notices, or
    /// a work from the works table that reads like itself: a play with its speakers, or the Sonnets), else the
    /// generic profile.
    pub fn segment_any(raw: &str) -> Segmented {
        let shakespeare = segment(raw);
        if !shakespeare.works.is_empty() && (names_shakespeare(raw, &shakespeare) || has_known_work(&shakespeare)) {
            shakespeare
        } else {
            segment_generic(raw)
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Profile::Shakespeare => "Shakespeare (eBook #100)",
            Profile::Generic => "any text (sections from its headings)",
        }
    }
}

/// The Gutenberg header names Shakespeare as the author, or the text is the 1994 edition of eBook #100.
fn names_shakespeare(raw: &str, seg: &Segmented) -> bool {
    let header = raw.find("*** START OF").map_or("", |i| &raw[..i]);
    let author = header.lines().any(|l| l.starts_with("Author:") && l.to_lowercase().contains("shakespeare"));
    author || seg.edition == Edition::WorldLibrary1994
}

/// A work from the works table that reads like itself, so the text is Shakespeare's even without a header: a
/// play with at least three speakers, or the Sonnets with at least 100 numbered sonnets.
fn has_known_work(seg: &Segmented) -> bool {
    seg.works.iter().filter(|w| w.genre != Genre::Unknown).any(|w| match w.kind {
        WorkKind::Play => seg.speakers.iter().filter(|s| s.work == w.id).count() >= 3,
        WorkKind::Sonnets => seg.chunks.iter().filter(|c| c.work == w.id).map(|c| c.scene).max() >= Some(100),
        WorkKind::Poem | WorkKind::Book => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shakespeare_profile_segments_like_segment() {
        let text = "*** START OF THE PROJECT GUTENBERG EBOOK X ***\n\nTHE TEMPEST\n\nACT I\n\nMASTER.\nBoatswain!\n";
        let seg = Profile::Shakespeare.segment(text);
        assert_eq!(seg.profile, Profile::Shakespeare);
        assert_eq!(seg.chunks.len(), segment(text).chunks.len());
        assert_eq!(Profile::Shakespeare.as_str(), "Shakespeare (eBook #100)");
    }

    #[test]
    fn generic_profile_reads_any_text() {
        let seg = Profile::Generic.segment(
            "Chapter 1

It began.

Chapter 2

It ended.
",
        );
        assert_eq!(seg.profile, Profile::Generic);
        assert_eq!(seg.works.len(), 1);
        assert_eq!(Profile::Generic.as_str(), "any text (sections from its headings)");
    }
}
