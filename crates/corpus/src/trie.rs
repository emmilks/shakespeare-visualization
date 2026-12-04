//! Character trie over the vocabulary, with occurrence counts for both counting
//! modes so the stage-direction toggle never needs a rebuild.
//!
//! Mode index `m`: 0 = spoken text only (default), 1 = also speaker names and
//! stage directions. A word belongs to the trie if it is counted in mode 1;
//! a node whose `subtree_words[0]` is 0 only exists when stage text is shown.

use crate::ids::to_u32;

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

impl Node {
    /// Starts the subtree totals with this node's own word.
    fn add_own_count(&mut self) {
        for m in 0..2 {
            self.subtree_count[m] += self.count[m];
            self.subtree_words[m] += u32::from(self.count[m] > 0);
        }
    }

    /// Whether a word ends here that is counted in mode `m`.
    pub(crate) fn counted(&self, m: usize) -> bool {
        self.word.is_some() && self.count[m] > 0
    }

    fn new(ch: char, parent: NodeId, depth: u16) -> Node {
        Node {
            ch,
            parent,
            depth,
            children: Vec::new(),
            word: None,
            count: [0; 2],
            subtree_count: [0; 2],
            subtree_words: [0; 2],
        }
    }
}

impl Trie {
    /// Builds the trie from the vocabulary and per-mode counts (`counts[m][word]`).
    pub fn build(vocab: &[String], counts: &[Vec<u64>; 2]) -> Trie {
        let mut trie = Trie { nodes: vec![Node::new('\0', 0, 0)] };
        for (id, word) in vocab.iter().enumerate().filter(|&(id, _)| counts[1][id] > 0) {
            let at = word.chars().fold(0, |at, ch| trie.child_or_insert(at, ch));
            let node = &mut trie.nodes[at as usize];
            node.word = Some(to_u32(id));
            node.count = [counts[0][id], counts[1][id]];
        }
        trie.accumulate();
        trie
    }

    /// The child of `at` for `ch`, created if missing (children stay sorted).
    fn child_or_insert(&mut self, at: NodeId, ch: char) -> NodeId {
        let kids = &self.nodes[at as usize].children;
        match kids.binary_search_by(|&k| self.nodes[k as usize].ch.cmp(&ch)) {
            Ok(pos) => kids[pos],
            Err(pos) => {
                let new_id: NodeId = to_u32(self.nodes.len());
                self.nodes.push(Node::new(ch, at, self.nodes[at as usize].depth + 1));
                self.nodes[at as usize].children.insert(pos, new_id);
                new_id
            }
        }
    }

    /// Fills in `subtree_count` and `subtree_words`. Children always have larger ids
    /// than their parents, so one backwards pass accumulates every subtree.
    fn accumulate(&mut self) {
        for i in (0..self.nodes.len()).rev() {
            self.nodes[i].add_own_count();
            if i > 0 {
                self.add_to_parent(i);
            }
        }
    }

    fn add_to_parent(&mut self, i: usize) {
        let node = &self.nodes[i];
        let (sc, sw, p) = (node.subtree_count, node.subtree_words, node.parent as usize);
        for m in 0..2 {
            self.nodes[p].subtree_count[m] += sc[m];
            self.nodes[p].subtree_words[m] += sw[m];
        }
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

    /// Nodes in the subtree of `id` (inclusive) whose word is counted in mode `m`,
    /// depth first: in alphabetical order, or with children in reverse order.
    fn counted_words(&self, id: NodeId, m: usize, alphabetical: bool) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if node.subtree_words[m] > 0 {
                out.extend(node.counted(m).then_some(n));
                push_children(&mut stack, &node.children, alphabetical);
            }
        }
        out
    }

    /// Word ids in the subtree of `id` that are counted in mode `m`, in
    /// alphabetical order.
    pub fn words_under(&self, id: NodeId, m: usize) -> Vec<u32> {
        self.counted_words(id, m, true).into_iter().filter_map(|n| self.nodes[n as usize].word).collect()
    }

    /// The most frequent words starting with `prefix`, most frequent first.
    pub fn completions(&self, prefix: &str, limit: usize, m: usize) -> Vec<(u32, u64)> {
        let Some(at) = self.find(prefix) else { return Vec::new() };
        let nodes = self.counted_words(at, m, false).into_iter().map(|n| &self.nodes[n as usize]);
        let mut found: Vec<(u32, u64)> = nodes.filter_map(|node| Some((node.word?, node.count[m]))).collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        found.truncate(limit);
        found
    }

    /// The longest word in the subtree of `id` (ties: more frequent first).
    pub fn longest_under(&self, id: NodeId, m: usize) -> Option<NodeId> {
        let key = |&n: &NodeId| {
            let node = &self.nodes[n as usize];
            std::cmp::Reverse((node.depth, node.count[m]))
        };
        // `min_by_key` keeps the first of equal keys, like a strict "better than" scan.
        self.counted_words(id, m, false).into_iter().min_by_key(key)
    }

    /// Words within `max_dist` edits of `query` (insertions, deletions,
    /// substitutions and swaps of adjacent letters), closest and then most
    /// frequent first. Walks the trie once, pruning branches that cannot get
    /// close enough.
    pub fn suggest(&self, query: &str, max_dist: usize, limit: usize, m: usize) -> Vec<(u32, usize)> {
        let q: Vec<char> = query.chars().collect();
        let first_row: Vec<usize> = (0..=q.len()).collect();
        let roots = self.nodes[0].children.iter();
        let stack = roots.map(|&c| Frame { node: c, prev: first_row.clone(), prev2: None, prev_ch: '\0' }).collect();
        let mut search = Suggestions { trie: self, q, max_dist, m, found: Vec::new(), stack };
        while let Some(frame) = search.stack.pop() {
            search.visit(frame);
        }
        let mut found = search.found;
        found.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        found.truncate(limit);
        found.into_iter().map(|(w, d, _)| (w, d)).collect()
    }
}

/// Pushes `children` for a depth-first walk: reversed, so they pop in order, when `in_order`.
fn push_children(stack: &mut Vec<NodeId>, children: &[NodeId], in_order: bool) {
    let first = stack.len();
    stack.extend(children);
    if in_order {
        stack[first..].reverse();
    }
}

/// The state of [`Trie::suggest`]'s walk: the query, the nodes still to visit and the words found.
struct Suggestions<'a> {
    trie: &'a Trie,
    q: Vec<char>,
    max_dist: usize,
    m: usize,
    /// (word, distance, count)
    found: Vec<(u32, usize, u64)>,
    stack: Vec<Frame>,
}

impl Suggestions<'_> {
    /// Records the frame's word if it is close enough, and queues its children unless every
    /// word below is too far.
    fn visit(&mut self, frame: Frame) {
        let node = self.trie.node(frame.node);
        if node.subtree_words[self.m] == 0 {
            return;
        }
        let row = frame.next_row(&self.q, node.ch);
        let d = row[self.q.len()];
        if node.counted(self.m) && (1..=self.max_dist).contains(&d) {
            self.found.extend(node.word.map(|w| (w, d, node.count[self.m])));
        }
        if row.iter().min().is_some_and(|&best| best <= self.max_dist + 1) {
            self.stack.extend(node.children.iter().map(|&c| frame.child(c, &row, node.ch)));
        }
    }
}

/// A node still to visit in [`Trie::suggest`], with the edit-distance rows of its
/// parent and grandparent.
struct Frame {
    node: NodeId,
    prev: Vec<usize>,
    prev2: Option<Vec<usize>>,
    /// The parent's character.
    prev_ch: char,
}

impl Frame {
    /// This node's row of the Damerau–Levenshtein table against `q`, for trie character `ch`.
    fn next_row(&self, q: &[char], ch: char) -> Vec<usize> {
        let prev = &self.prev;
        let mut row = Vec::with_capacity(q.len() + 1);
        row.push(prev[0] + 1);
        for j in 1..=q.len() {
            let cost = usize::from(q[j - 1] != ch);
            let best = (row[j - 1] + 1).min(prev[j] + 1).min(prev[j - 1] + cost);
            row.push(best.min(self.swap_cost(q, ch, j)));
        }
        row
    }

    /// The cost of reaching column `j` by swapping two adjacent letters (`usize::MAX` if they don't match).
    fn swap_cost(&self, q: &[char], ch: char, j: usize) -> usize {
        match &self.prev2 {
            Some(pp) if j > 1 && q[j - 1] == self.prev_ch && q[j - 2] == ch => pp[j - 2] + 1,
            _ => usize::MAX,
        }
    }

    fn child(&self, node: NodeId, row: &[usize], ch: char) -> Frame {
        Frame { node, prev: row.to_vec(), prev2: Some(self.prev.clone()), prev_ch: ch }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Vec<String>, Trie) {
        let vocab: Vec<String> =
            ["love", "lover", "loved", "lord", "enter", "lovely"].iter().map(|s| s.to_string()).collect();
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
