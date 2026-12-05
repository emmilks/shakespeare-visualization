//! Text profiles: how a text is split into works and sections, and which statistics
//! apply to it. `corpus.bin` records the profile that built it.

use serde::{Deserialize, Serialize};

use crate::segment::{segment, Segmented};

/// How a text is segmented. The variant order is part of the `corpus.bin` format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    /// eBook #100, the complete works: plays (acts, scenes, speakers, stage directions),
    /// the Sonnets and the poems.
    Shakespeare,
}

impl Profile {
    /// Splits `raw` the way this profile reads texts.
    pub fn segment(self, raw: &str) -> Segmented {
        match self {
            Profile::Shakespeare => segment(raw),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Profile::Shakespeare => "Shakespeare (eBook #100)",
        }
    }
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
}
