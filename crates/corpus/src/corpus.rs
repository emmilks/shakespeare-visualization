//! The tokenized corpus. Phase 3 adds postings, span tables and the trie on top.

use std::collections::HashMap;

use crate::ids::to_u32;
use crate::profile::Profile;
use crate::segment::{Kind, Segmented};
use crate::tokenize::tokenize_into;

pub struct Corpus {
    pub seg: Segmented,
    /// Word id → word.
    pub vocab: Vec<String>,
    pub word_ids: HashMap<String, u32>,
    /// The whole corpus as word ids, in reading order.
    pub tokens: Vec<u32>,
    /// For each token, the index of its chunk in `seg.chunks` (gives work,
    /// act, scene, speaker, kind and source line).
    pub token_chunk: Vec<u32>,
}

impl Corpus {
    /// Builds the corpus of eBook #100 (the Shakespeare profile).
    pub fn build(raw: &str) -> Corpus {
        Corpus::build_with(Profile::Shakespeare, raw)
    }

    /// Segments `raw` with `profile` and tokenizes it.
    pub fn build_with(profile: Profile, raw: &str) -> Corpus {
        Corpus::tokenized(profile.segment(raw))
    }

    /// Segments `raw` with the profile that fits it ([`Profile::segment_any`]) and tokenizes it.
    pub fn build_any(raw: &str) -> Corpus {
        Corpus::tokenized(Profile::segment_any(raw))
    }

    fn tokenized(seg: Segmented) -> Corpus {
        let mut vocab = Vec::new();
        let mut word_ids: HashMap<String, u32> = HashMap::new();
        let mut tokens = Vec::new();
        let mut token_chunk = Vec::new();
        let mut buf = Vec::new();

        for (ci, chunk) in seg.chunks.iter().enumerate() {
            buf.clear();
            tokenize_into(&chunk.text, &mut buf);
            for word in buf.drain(..) {
                tokens.push(intern(&mut vocab, &mut word_ids, word));
                token_chunk.push(to_u32(ci));
            }
        }

        Corpus { seg, vocab, word_ids, tokens, token_chunk }
    }

    pub fn kind_of(&self, token: usize) -> Kind {
        self.seg.chunks[self.token_chunk[token] as usize].kind
    }

    /// Occurrences of every word id under the given counting mode.
    pub fn word_counts(&self, include_stage: bool) -> Vec<u64> {
        let mut counts = vec![0u64; self.vocab.len()];
        for (t, &w) in self.tokens.iter().enumerate() {
            if self.kind_of(t).counted(include_stage) {
                counts[w as usize] += 1;
            }
        }
        counts
    }

    /// Number of tokens of each kind, indexed by `Kind as usize`.
    pub fn kind_totals(&self) -> [u64; 5] {
        let mut totals = [0u64; 5];
        for t in 0..self.tokens.len() {
            totals[self.kind_of(t) as usize] += 1;
        }
        totals
    }
}

/// The id of `word`, added to the vocabulary if it is new.
fn intern(vocab: &mut Vec<String>, word_ids: &mut HashMap<String, u32>, word: String) -> u32 {
    *word_ids.entry(word).or_insert_with_key(|w| {
        vocab.push(w.clone());
        to_u32(vocab.len() - 1)
    })
}
