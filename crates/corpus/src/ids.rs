//! Ids, line numbers and offsets are stored as `u32` (`u16` for works) to keep
//! `corpus.bin` and the in-memory index small. These convert a count or index of an
//! in-memory list; the corpus is many orders of magnitude below either limit.

/// `n` as a `u32` id, line number or offset.
pub(crate) fn to_u32(n: usize) -> u32 {
    u32::try_from(n).expect("fewer than 2^32 tokens, lines and words: the corpus is about a million words")
}

/// `n` as a `u16` work id.
pub(crate) fn to_u16(n: usize) -> u16 {
    u16::try_from(n).expect("fewer than 2^16 works: the works table has about 40")
}
