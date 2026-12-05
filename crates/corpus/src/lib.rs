//! Shakespeare corpus pipeline.
//!
//! - [`segment`](mod@segment) splits the Gutenberg text into works, acts, scenes, speakers and stage directions, for
//!   the [`Profile`] that reads eBook #100; [`tokenize`](mod@tokenize) turns text into normalized words; [`Corpus`]
//!   ties them together and is saved as `corpus.bin` ([`binfmt`]).
//! - [`Index`] derives counts, postings and the [`trie`] from a corpus;
//!   [`stats`] answers searches; [`json`] formats results for the browser.
//!
//! This crate does no file or network IO so it can be compiled to WASM later.

pub mod binfmt;
pub mod corpus;
pub mod freq_hist;
pub mod generic;
mod ids;
pub mod index;
pub mod input;
pub mod json;
pub mod normalize;
pub mod profile;
pub mod sections;
pub mod segment;
pub mod stats;
pub mod tokenize;
pub mod trie;
pub mod view;
pub mod works;

pub use binfmt::FormatError;
pub use corpus::Corpus;
pub use index::Index;
pub use input::{build_checked, InputError};
pub use profile::Profile;
pub use segment::{segment, Chunk, Kind, Segmented, Speaker, Work};
pub use tokenize::tokenize;
pub use works::{Genre, WorkKind};
