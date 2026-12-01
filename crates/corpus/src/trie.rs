//! Character trie over the vocabulary, with occurrence counts for both counting
//! modes so the stage-direction toggle never needs a rebuild.
//!
//! Mode index `m`: 0 = spoken text only (default), 1 = also speaker names and
//! stage directions. A word belongs to the trie if it is counted in mode 1;
//! a node whose `subtree_words[0]` is 0 only exists when stage text is shown.

/// Index into [`Trie::nodes`]. The root is node 0.
pub type NodeId = u32;

#[derive(Clone, Debug)]
pub struct Node {
    /// Edge label from the parent (`'\0'` for the root).
    pub ch: char,
    pub parent: NodeId,
    /// Number of characters from the root.
    pub depth: u16,
    /// Children sorted by character.
    pub children: Vec<NodeId>,
    /// The word that ends here, if any.
    pub word: Option<u32>,
    /// Occurrences of the word ending here, per mode.
    pub count: [u64; 2],
    /// Occurrences of all words in this subtree (this node included), per mode.
    pub subtree_count: [u64; 2],
    /// Distinct words in this subtree with a non-zero count, per mode.
    pub subtree_words: [u32; 2],
}

#[derive(Clone, Debug)]
pub struct Trie {
    pub nodes: Vec<Node>,
}

impl Trie {
    /// Builds the trie from the vocabulary and per-mode counts (`counts[m][word]`).
    pub fn build(vocab: &[String], counts: &[Vec<u64>; 2]) -> Trie {
        let mut nodes = vec![Node {
            ch: '\0',
            parent: 0,
            depth: 0,
            children: Vec::new(),
            word: None,
            count: [0; 2],
            subtree_count: [0; 2],
            subtree_words: [0; 2],
        }];
        for (id, word) in vocab.iter().enumerate() {
            if counts[1][id] == 0 {
                continue;
            }
            let mut at: NodeId = 0;
            for ch in word.chars() {
                let found = {
                    let kids = &nodes[at as usize].children;
                    kids.binary_search_by(|&k| nodes[k as usize].ch.cmp(&ch))
                };
                at = match found {
                    Ok(pos) => nodes[at as usize].children[pos],
                    Err(pos) => {
                        let new_id = nodes.len() as NodeId;
                        let depth = nodes[at as usize].depth + 1;
                        nodes.push(Node {
                            ch,
                            parent: at,
                            depth,
                            children: Vec::new(),
                            word: None,
                            count: [0; 2],
                            subtree_count: [0; 2],
                            subtree_words: [0; 2],
                        });
                        nodes[at as usize].children.insert(pos, new_id);
                        new_id
                    }
                };
            }
            let node = &mut nodes[at as usize];
            node.word = Some(id as u32);
            for m in 0..2 {
                node.count[m] = counts[m][id];
            }
        }
        // Children always have larger ids than their parents, so one backwards
        // pass accumulates every subtree.
        for i in (0..nodes.len()).rev() {
            for m in 0..2 {
                nodes[i].subtree_count[m] += nodes[i].count[m];
                nodes[i].subtree_words[m] += u32::from(nodes[i].count[m] > 0);
            }
            if i > 0 {
                let (sc, sw) = (nodes[i].subtree_count, nodes[i].subtree_words);
                let p = nodes[i].parent as usize;
                for m in 0..2 {
                    nodes[p].subtree_count[m] += sc[m];
                    nodes[p].subtree_words[m] += sw[m];
                }
            }
        }
        Trie { nodes }
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn child(&self, id: NodeId, ch: char) -> Option<NodeId> {
        let kids = &self.nodes[id as usize].children;
        kids.binary_search_by(|&k| self.nodes[k as usize].ch.cmp(&ch)).ok().map(|pos| kids[pos])
    }

    /// The node reached by `prefix`, if any (the root for an empty prefix).
    pub fn find(&self, prefix: &str) -> Option<NodeId> {
        prefix.chars().try_fold(0, |at, ch| self.child(at, ch))
    }

    /// The string spelled from the root to `id`.
    pub fn prefix_of(&self, mut id: NodeId) -> String {
        let mut chars = Vec::new();
        while id != 0 {
            let n = &self.nodes[id as usize];
            chars.push(n.ch);
            id = n.parent;
        }
        chars.iter().rev().collect()
    }

    /// Nodes from the root to `id`, inclusive.
    pub fn path(&self, mut id: NodeId) -> Vec<NodeId> {
        let mut out = vec![id];
        while id != 0 {
            id = self.nodes[id as usize].parent;
            out.push(id);
        }
        out.reverse();
        out
    }

    /// Word ids in the subtree of `id` that are counted in mode `m`, in
    /// alphabetical order.
    pub fn words_under(&self, id: NodeId, m: usize) -> Vec<u32> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if node.subtree_words[m] == 0 {
                continue;
            }
            if let (Some(w), true) = (node.word, node.count[m] > 0) {
                out.push(w);
            }
            stack.extend(node.children.iter().rev());
        }
        out
    }

    /// The most frequent words starting with `prefix`, most frequent first.
    pub fn completions(&self, prefix: &str, limit: usize, m: usize) -> Vec<(u32, u64)> {
        let Some(at) = self.find(prefix) else { return Vec::new() };
        let mut found: Vec<(u32, u64)> = Vec::new();
        let mut stack = vec![at];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if node.subtree_words[m] == 0 {
                continue;
            }
            if let Some(w) = node.word.filter(|_| node.count[m] > 0) {
                found.push((w, node.count[m]));
            }
            stack.extend(node.children.iter());
        }
        found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        found.truncate(limit);
        found
    }

    /// The longest word in the subtree of `id` (ties: more frequent first).
    pub fn longest_under(&self, id: NodeId, m: usize) -> Option<NodeId> {
        let mut best: Option<NodeId> = None;
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if node.subtree_words[m] == 0 {
                continue;
            }
            if node.word.is_some() && node.count[m] > 0 {
                let better = match best {
                    None => true,
                    Some(b) => {
                        let bn = &self.nodes[b as usize];
                        (node.depth, node.count[m]) > (bn.depth, bn.count[m])
                    }
                };
                if better {
                    best = Some(n);
                }
            }
            stack.extend(node.children.iter());
        }
        best
    }

    /// Words within `max_dist` edits of `query` (insertions, deletions,
    /// substitutions and swaps of adjacent letters), closest and then most
    /// frequent first. Walks the trie once, pruning branches that cannot get
    /// close enough.
    pub fn suggest(&self, query: &str, max_dist: usize, limit: usize, m: usize) -> Vec<(u32, usize)> {
        let q: Vec<char> = query.chars().collect();
        let first_row: Vec<usize> = (0..=q.len()).collect();
        let mut found: Vec<(u32, usize, u64)> = Vec::new();
        // (node, previous row, row before that, previous trie character)
        type Frame = (NodeId, Vec<usize>, Option<Vec<usize>>, char);
        let mut stack: Vec<Frame> =
            self.nodes[0].children.iter().map(|&c| (c, first_row.clone(), None, '\0')).collect();
        while let Some((n, prev, prev2, prev_ch)) = stack.pop() {
            let node = &self.nodes[n as usize];
            if node.subtree_words[m] == 0 {
                continue;
            }
            let mut row = Vec::with_capacity(q.len() + 1);
            row.push(prev[0] + 1);
            for j in 1..=q.len() {
                let cost = usize::from(q[j - 1] != node.ch);
                let mut best = (row[j - 1] + 1).min(prev[j] + 1).min(prev[j - 1] + cost);
                if let Some(pp) = &prev2 {
                    if j > 1 && q[j - 1] == prev_ch && q[j - 2] == node.ch {
                        best = best.min(pp[j - 2] + 1);
                    }
                }
                row.push(best);
            }
            if let Some(w) = node.word.filter(|_| node.count[m] > 0) {
                let d = row[q.len()];
                if d <= max_dist && d > 0 {
                    found.push((w, d, node.count[m]));
                }
            }
            if row.iter().min().is_some_and(|&best| best <= max_dist + 1) {
                for &c in &node.children {
                    stack.push((c, row.clone(), Some(prev.clone()), node.ch));
                }
            }
        }
        found.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        found.truncate(limit);
        found.into_iter().map(|(w, d, _)| (w, d)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Vec<String>, Trie) {
        let vocab: Vec<String> = ["love", "lover", "loved", "lord", "enter", "lovely"].iter().map(|s| s.to_string()).collect();
        // "enter" appears only in stage directions (mode 1).
        let counts = [vec![10, 3, 2, 7, 0, 1], vec![10, 3, 2, 7, 5, 1]];
        let trie = Trie::build(&vocab, &counts);
        (vocab, trie)
    }

    #[test]
    fn counts_and_subtrees() {
        let (_, t) = sample();
        let lov = t.find("lov").unwrap();
        assert_eq!(t.node(lov).subtree_count, [16, 16]);
        assert_eq!(t.node(lov).subtree_words, [4, 4]);
        assert_eq!(t.node(0).subtree_count, [23, 28]);
        assert_eq!(t.node(0).subtree_words, [5, 6]);
        let love = t.find("love").unwrap();
        assert_eq!(t.node(love).count, [10, 10]);
        assert_eq!(t.prefix_of(love), "love");
        assert_eq!(t.path(love).len(), 5);
        assert!(t.find("lx").is_none());
    }

    #[test]
    fn completions_by_frequency() {
        let (vocab, t) = sample();
        let names = |v: Vec<(u32, u64)>| v.into_iter().map(|(w, _)| vocab[w as usize].clone()).collect::<Vec<_>>();
        assert_eq!(names(t.completions("lo", 3, 0)), vec!["love", "lord", "lover"]);
        assert_eq!(names(t.completions("e", 5, 0)), Vec::<String>::new(), "stage-only word hidden in mode 0");
        assert_eq!(names(t.completions("e", 5, 1)), vec!["enter"]);
    }

    #[test]
    fn words_under_and_longest() {
        let (vocab, t) = sample();
        let lov = t.find("lov").unwrap();
        let words: Vec<_> = t.words_under(lov, 0).into_iter().map(|w| vocab[w as usize].as_str()).collect();
        assert_eq!(words, vec!["love", "loved", "lovely", "lover"]);
        assert_eq!(t.prefix_of(t.longest_under(lov, 0).unwrap()), "lovely");
    }

    #[test]
    fn suggestions() {
        let (vocab, t) = sample();
        let s: Vec<_> = t.suggest("lvoe", 2, 3, 0).into_iter().map(|(w, d)| (vocab[w as usize].as_str(), d)).collect();
        assert_eq!(s[0], ("love", 1), "\"vo\" swapped");
        let s: Vec<_> = t.suggest("loev", 1, 3, 0).into_iter().map(|(w, d)| (vocab[w as usize].as_str(), d)).collect();
        assert_eq!(s[0], ("love", 1), "\"ev\" swapped");
        let s: Vec<_> = t.suggest("lvoer", 2, 3, 0).into_iter().map(|(w, d)| (vocab[w as usize].as_str(), d)).collect();
        assert_eq!(s[0], ("lover", 1));
        assert!(t.suggest("xyzzy", 2, 3, 0).is_empty());
        let s: Vec<_> = t.suggest("lovr", 1, 5, 0).into_iter().map(|(w, d)| (vocab[w as usize].as_str(), d)).collect();
        assert_eq!(s, vec![("love", 1), ("lover", 1)]);
    }
}
