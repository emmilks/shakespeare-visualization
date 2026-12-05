//! The word-frequency histogram in "More statistics": how many distinct words occur once, twice, 3–4 times, 5–8
//! times and so on, without function words. It is self-contained: removing it means deleting this module, its
//! `pub mod` line and the `freq_bins` field of the summary in `stats.rs`.

use serde::Serialize;

use crate::stats::content_words;
use crate::Index;

/// One bar of the histogram: the words occurring `lo..=hi` times.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FreqBin {
    pub lo: u64,
    pub hi: u64,
    /// Distinct words in this bin.
    pub words: u64,
}

/// Which doubling bin a count falls in: 1 → 0, 2 → 1, 3–4 → 2, 5–8 → 3, 9–16 → 4, …
fn bin_of(count: u64) -> usize {
    let bits = u64::BITS - count.saturating_sub(1).leading_zeros();
    usize::try_from(bits).expect("a u64 has at most 64 bits, which fits any usize")
}

/// The largest count in doubling bin `b`: 1, 2, 4, 8, … (bin 0 is just 1; saturating past 2^63).
fn hi(b: usize) -> u64 {
    u32::try_from(b).ok().and_then(|b| 1u64.checked_shl(b)).unwrap_or(u64::MAX)
}

/// The doubling bins of the words counted in mode `m`, without function words, from 1 up to the bin of the most
/// frequent word; bins in between with no words are kept, so the axis has no gaps. Empty for an empty corpus.
pub fn freq_bins(ix: &Index, m: usize) -> Vec<FreqBin> {
    let bins: Vec<usize> = content_words(ix, m).map(|w| bin_of(ix.counts[m][w])).collect();
    let Some(&top) = bins.iter().max() else {
        return Vec::new();
    };
    let mut words = vec![0u64; top + 1];
    for b in bins {
        words[b] += 1;
    }
    words.into_iter().enumerate().map(|(b, n)| FreqBin { lo: hi(b) / 2 + 1, hi: hi(b), words: n }).collect()
}

#[cfg(test)]
mod tests {
    use super::{bin_of, hi};

    #[test]
    fn counts_fall_in_doubling_bins() {
        let bins: Vec<usize> = [1, 2, 3, 4, 5, 8, 9, 16, 17, 2745].map(bin_of).to_vec();
        assert_eq!(bins, vec![0, 1, 2, 2, 3, 3, 4, 4, 5, 12]);
        assert_eq!(bin_of(u64::MAX), 64);
        let edges: Vec<(u64, u64)> = [0, 1, 2, 3, 12].map(|b| (hi(b) / 2 + 1, hi(b))).to_vec();
        assert_eq!(edges, vec![(1, 1), (2, 2), (3, 4), (5, 8), (2049, 4096)]);
        assert_eq!(hi(64), u64::MAX);
    }
}
