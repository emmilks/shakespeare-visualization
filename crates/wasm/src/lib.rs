//! WASM interface for the web worker. Every query returns a JSON string,
//! parsed with `JSON.parse` on the TypeScript side (see `web/src/types.ts`).

use corpus::index::mode;
use corpus::json::Json;
use corpus::stats::{self, Resolved};
use corpus::view::{self, ViewOpts};
use corpus::Index;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Explorer {
    ix: Index,
}

#[wasm_bindgen]
impl Explorer {
    /// Loads `corpus.bin` and rebuilds the index.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<Explorer, JsError> {
        Index::from_bytes(bytes).map(|ix| Explorer { ix }).map_err(|e| JsError::new(&e.to_string()))
    }

    /// Edition, totals, works and Zipf curve samples.
    pub fn summary(&self) -> String {
        stats::corpus_summary(&self.ix).to_string()
    }

    /// The most frequent words starting with `prefix`: `[{word, count}]`.
    pub fn complete(&self, prefix: &str, limit: usize, include_stage: bool) -> String {
        let p = corpus::tokenize::normalize_query(prefix);
        let items = self.ix.trie.completions(&p, limit, mode(include_stage));
        Json::Arr(
            items
                .into_iter()
                .map(|(w, c)| {
                    Json::Obj(vec![
                        ("word", Json::str(self.ix.corpus.vocab[w as usize].clone())),
                        ("count", Json::int(c)),
                    ])
                })
                .collect(),
        )
        .to_string()
    }

    /// Full statistics for a word or prefix, or `{found: false, suggestions}`.
    pub fn stats(&self, query: &str, include_stage: bool) -> String {
        match stats::resolve(&self.ix, query, include_stage) {
            Resolved::Found(q) => stats::compute(&self.ix, &q, include_stage).to_json().to_string(),
            Resolved::NotFound { query, suggestions, stage_only } => {
                stats::not_found_json(&query, &suggestions, stage_only).to_string()
            }
        }
    }

    /// A page of the concordance (`{total, offset, entries}`), or not found.
    pub fn kwic(&self, query: &str, include_stage: bool, offset: usize, limit: usize) -> String {
        match stats::resolve(&self.ix, query, include_stage) {
            Resolved::Found(q) => stats::kwic(&self.ix, &q, include_stage, offset, limit).to_json().to_string(),
            Resolved::NotFound { query, suggestions, stage_only } => {
                stats::not_found_json(&query, &suggestions, stage_only).to_string()
            }
        }
    }

    /// `n` concordance lines spread through the corpus, one per work where possible.
    pub fn kwic_sample(&self, query: &str, include_stage: bool, n: usize) -> String {
        match stats::resolve(&self.ix, query, include_stage) {
            Resolved::Found(q) => stats::kwic_sample(&self.ix, &q, include_stage, n).to_json().to_string(),
            Resolved::NotFound { query, suggestions, stage_only } => {
                stats::not_found_json(&query, &suggestions, stage_only).to_string()
            }
        }
    }

    /// The focused trie subtree around `query`. Zero for any option means its default.
    pub fn trie_view(
        &self,
        query: &str,
        include_stage: bool,
        siblings: usize,
        depth: usize,
        children: usize,
        max_nodes: usize,
    ) -> String {
        let d = ViewOpts::default();
        let pick = |v: usize, def: usize| if v == 0 { def } else { v };
        let opts = ViewOpts {
            siblings: pick(siblings, d.siblings),
            depth: pick(depth, d.depth),
            children: pick(children, d.children),
            max_nodes: pick(max_nodes, d.max_nodes),
        };
        view::trie_view(&self.ix.trie, query, mode(include_stage), &opts).to_string()
    }

    /// The next level under a "+N more" stub; `target` (the view's target id) sets focus.
    pub fn expand(&self, node_id: u32, include_stage: bool, limit: usize, target: Option<u32>) -> String {
        view::expand(&self.ix.trie, node_id, mode(include_stage), limit, target).to_string()
    }
}
