//! The focused trie subtree the browser draws (phase 5).
//!
//! [`trie_view`] picks a few hundred nodes around a search: the path from the
//! root to the query, the strongest siblings along that path, and the
//! strongest descendants of the query. Everything else is summarized per node
//! as `more: {nodes, words, count}` so the UI can draw "+N more" stubs, which
//! [`expand`] opens one level at a time.
//!
//! Every node carries a `focus` in `[0.15, 1]` that decays with trie distance
//! from the target; the UI maps it to opacity, stroke width and label size.

use std::collections::HashMap;

use serde::Serialize;

use crate::json;
use crate::tokenize::normalize_query;
use crate::trie::{Node, NodeId, Trie};

#[derive(Clone, Copy, Debug)]
pub struct ViewOpts {
    /// Siblings shown per level along the path (besides the path node itself).
    pub siblings: usize,
    /// Levels of descendants shown under the target.
    pub depth: usize,
    /// Children shown per descendant node.
    pub children: usize,
    /// Upper bound on the number of nodes returned.
    pub max_nodes: usize,
}

impl Default for ViewOpts {
    fn default() -> Self {
        ViewOpts { siblings: 5, depth: 3, children: 6, max_nodes: 300 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Path,
    Target,
    Sibling,
    Descendant,
}

/// Focus for a node `distance` edges away from the target. Beyond `i32::MAX` edges
/// (never, in practice) the power is 0, so the focus stays at its 0.15 floor.
pub fn focus(distance: usize) -> f64 {
    0.85f64.powi(i32::try_from(distance).unwrap_or(i32::MAX)).max(0.15)
}

/// Children of `id` that have words in mode `m`, strongest first.
fn ranked_children(trie: &Trie, id: NodeId, m: usize) -> Vec<NodeId> {
    let mut kids: Vec<NodeId> =
        trie.node(id).children.iter().copied().filter(|&c| trie.node(c).subtree_words[m] > 0).collect();
    kids.sort_by(|&a, &b| {
        let (na, nb) = (trie.node(a), trie.node(b));
        nb.subtree_count[m].cmp(&na.subtree_count[m]).then(na.ch.cmp(&nb.ch))
    });
    kids
}

/// Trie distance between two nodes (edges through their lowest common ancestor).
fn distance(trie: &Trie, a: NodeId, b: NodeId) -> usize {
    let (mut x, mut y) = (a, b);
    let mut d = 0;
    while trie.node(x).depth > trie.node(y).depth {
        x = trie.node(x).parent;
        d += 1;
    }
    while trie.node(y).depth > trie.node(x).depth {
        y = trie.node(y).parent;
        d += 1;
    }
    while x != y {
        x = trie.node(x).parent;
        y = trie.node(y).parent;
        d += 2;
    }
    d
}

/// The deepest node along `text` whose subtree has words in mode `m`, and
/// whether the whole text was matched.
fn longest_match(trie: &Trie, text: &str, m: usize) -> (NodeId, bool) {
    let mut at: NodeId = 0;
    for ch in text.chars() {
        match trie.child(at, ch).filter(|&c| trie.node(c).subtree_words[m] > 0) {
            Some(c) => at = c,
            None => return (at, false),
        }
    }
    (at, true)
}

struct Picked {
    roles: HashMap<NodeId, Role>,
    max: usize,
}

impl Picked {
    fn full(&self) -> bool {
        self.roles.len() >= self.max
    }

    fn add(&mut self, id: NodeId, role: Role) -> bool {
        if self.roles.contains_key(&id) {
            return true;
        }
        if self.full() {
            return false;
        }
        self.roles.insert(id, role);
        true
    }

    /// Adds up to `limit` of `parent`'s strongest children (other than `skip`) until the
    /// budget runs out. Returns the children that are in.
    fn add_ranked(
        &mut self,
        trie: &Trie,
        parent: NodeId,
        m: usize,
        limit: usize,
        skip: Option<NodeId>,
        role: Role,
    ) -> Vec<NodeId> {
        let mut added = Vec::new();
        for c in ranked_children(trie, parent, m).into_iter().filter(|&c| Some(c) != skip).take(limit) {
            if !self.add(c, role) {
                break;
            }
            added.push(c);
        }
        added
    }

    /// Descendants of `target`, breadth first, so the budget fills shallow levels.
    fn add_descendants(&mut self, trie: &Trie, target: NodeId, m: usize, opts: &ViewOpts) {
        let mut level = vec![target];
        for _ in 0..opts.depth {
            let mut next = Vec::new();
            for &n in &level {
                next.extend(self.add_ranked(trie, n, m, opts.children, None, Role::Descendant));
            }
            level = next;
        }
    }

    /// Siblings along the path, closest to the target first.
    fn add_siblings(&mut self, trie: &Trie, path: &[NodeId], m: usize, limit: usize) {
        for w in path.windows(2).rev() {
            self.add_ranked(trie, w[0], m, limit, Some(w[1]), Role::Sibling);
        }
    }
}

/// What [`trie_view`] returns: the search, its target node and the focused subtree.
#[derive(Clone, Debug, Serialize)]
pub struct TrieView {
    /// The normalized query.
    pub query: String,
    /// Whether the whole query is a prefix in the trie (else `target` is its longest match).
    pub found: bool,
    pub target: NodeId,
    pub target_prefix: String,
    pub include_stage: bool,
    pub node_count: usize,
    pub root: ViewNode,
}

/// One drawn node with the children picked for the view.
#[derive(Clone, Debug, Serialize)]
pub struct ViewNode {
    pub id: NodeId,
    /// The edge letter ("" for the root).
    pub ch: String,
    pub prefix: String,
    pub depth: u16,
    /// A counted word ends here.
    pub word: bool,
    pub count: u64,
    pub subtree_count: u64,
    pub subtree_words: u32,
    #[serde(serialize_with = "json::num")]
    pub focus: f64,
    pub role: Role,
    pub children: Vec<ViewNode>,
    /// The children left out, summed (`None` when all are shown).
    pub more: Option<More>,
}

/// The hidden children of a node, behind a "+N more" stub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct More {
    pub nodes: u32,
    pub words: u32,
    pub count: u64,
}

/// What [`expand`] returns: the node, or `{"error": ...}` for an unknown id.
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Expansion {
    Node(ViewNode),
    Error { error: String },
}

/// The focused subtree for `query` in mode `m` (0 = spoken text only).
pub fn trie_view(trie: &Trie, query: &str, m: usize, opts: &ViewOpts) -> TrieView {
    let text = normalize_query(query);
    let (target, found) = longest_match(trie, &text, m);
    let path = trie.path(target);
    let mut picked = Picked { roles: HashMap::new(), max: opts.max_nodes.max(path.len()) };
    for &p in &path {
        picked.add(p, if p == target { Role::Target } else { Role::Path });
    }

    // Descendants first, keeping room for the siblings along the path.
    let sibling_room = (path.len() - 1) * opts.siblings;
    let saved_max = picked.max;
    picked.max = saved_max.saturating_sub(sibling_room).max(path.len());
    picked.add_descendants(trie, target, m, opts);
    picked.max = saved_max;
    picked.add_siblings(trie, &path, m, opts.siblings);

    let node_count = picked.roles.len();
    let root = Renderer { trie, m, roles: &picked.roles, target: Some(target) }.node(0, String::new());
    TrieView {
        query: text,
        found,
        target,
        target_prefix: trie.prefix_of(target),
        include_stage: m == 1,
        node_count,
        root,
    }
}

/// One more level under `node`: its `limit` strongest children, each with a
/// `more` summary of its own children. `target`, if given, sets the focus.
pub fn expand(trie: &Trie, node: NodeId, m: usize, limit: usize, target: Option<NodeId>) -> Expansion {
    if node as usize >= trie.nodes.len() {
        return Expansion::Error { error: format!("no trie node {node}") };
    }
    let mut roles = HashMap::new();
    roles.insert(node, Role::Descendant);
    for c in ranked_children(trie, node, m).into_iter().take(limit) {
        roles.insert(c, Role::Descendant);
    }
    let target = target.filter(|&t| (t as usize) < trie.nodes.len());
    Expansion::Node(Renderer { trie, m, roles: &roles, target }.node(node, trie.prefix_of(node)))
}

/// Renders trie nodes for a view: the nodes in `roles` are shown, the other children of a
/// shown node are summed up in its `more`. `target`, if given, sets the focus.
struct Renderer<'a> {
    trie: &'a Trie,
    m: usize,
    roles: &'a HashMap<NodeId, Role>,
    target: Option<NodeId>,
}

impl Renderer<'_> {
    /// Node `id`, spelled `prefix`, with its shown subtree.
    fn node(&self, id: NodeId, prefix: String) -> ViewNode {
        let (n, m) = (self.trie.node(id), self.m);
        let (children, more) = self.children(n, &prefix);
        let f = self.target.map_or(1.0, |t| focus(distance(self.trie, id, t)));
        ViewNode {
            id,
            ch: edge_label(id, n.ch),
            prefix,
            depth: n.depth,
            word: n.counted(m),
            count: n.count[m],
            subtree_count: n.subtree_count[m],
            subtree_words: n.subtree_words[m],
            focus: (f * 1000.0).round() / 1000.0,
            role: self.roles.get(&id).copied().unwrap_or(Role::Descendant),
            children,
            more,
        }
    }

    /// The shown children of `n` (whose prefix is `prefix`), and a summary of the hidden ones, if any.
    fn children(&self, n: &Node, prefix: &str) -> (Vec<ViewNode>, Option<More>) {
        let mut shown = Vec::new();
        let mut hidden = More { nodes: 0, words: 0, count: 0 };
        let visible = n.children.iter().map(|&c| (c, self.trie.node(c))).filter(|(_, cn)| cn.subtree_words[self.m] > 0);
        for (c, cn) in visible {
            if self.roles.contains_key(&c) {
                shown.push(self.node(c, format!("{prefix}{}", cn.ch)));
            } else {
                hidden.add(cn, self.m);
            }
        }
        (shown, (hidden.nodes > 0).then_some(hidden))
    }
}

/// The character on the edge into node `id` (none for the root).
fn edge_label(id: NodeId, ch: char) -> String {
    if id == 0 {
        String::new()
    } else {
        ch.to_string()
    }
}

impl More {
    /// Counts the hidden child `n` in mode `m`.
    fn add(&mut self, n: &Node, m: usize) {
        self.nodes += 1;
        self.words += n.subtree_words[m];
        self.count += n.subtree_count[m];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// The view as the JSON the browser gets.
    fn trie_view(trie: &Trie, query: &str, m: usize, opts: &ViewOpts) -> Value {
        serde_json::to_value(super::trie_view(trie, query, m, opts)).expect("serializes")
    }

    fn expand(trie: &Trie, node: NodeId, m: usize, limit: usize, target: Option<NodeId>) -> Value {
        serde_json::to_value(super::expand(trie, node, m, limit, target)).expect("serializes")
    }

    fn sample() -> Trie {
        let vocab: Vec<String> = ["love", "lover", "loved", "lord", "enter", "lovely", "lo", "lust", "a"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        // "enter" appears only in stage directions (mode 1).
        let counts = [vec![10, 3, 2, 7, 0, 1, 4, 2, 9], vec![10, 3, 2, 7, 5, 1, 4, 2, 9]];
        Trie::build(&vocab, &counts)
    }

    fn get<'a>(j: &'a Value, key: &str) -> &'a Value {
        j.get(key).unwrap_or_else(|| panic!("no key {key}"))
    }

    fn kids(j: &Value) -> &[Value] {
        get(j, "children").as_array().expect("children is an array")
    }

    fn s(j: &Value) -> &str {
        j.as_str().expect("a string")
    }

    fn all(j: &Value, out: &mut Vec<String>) {
        out.push(s(get(j, "prefix")).to_string());
        for k in kids(j) {
            all(k, out);
        }
    }

    #[test]
    fn path_target_and_descendants() {
        let t = sample();
        let v = trie_view(&t, "LOV", 0, &ViewOpts::default());
        assert_eq!(get(&v, "found"), &json!(true));
        assert_eq!(s(get(&v, "target_prefix")), "lov");
        let root = get(&v, "root");
        assert_eq!(s(get(root, "role")), "path");
        // root → l → lo → lov
        let l = kids(root).iter().find(|k| s(get(k, "ch")) == "l").unwrap();
        let lo = &kids(l)[0];
        assert_eq!(get(lo, "word"), &json!(true));
        let lov = kids(lo).iter().find(|k| s(get(k, "ch")) == "v").unwrap();
        assert_eq!(s(get(lov, "role")), "target");
        assert_eq!(get(lov, "focus"), &json!(1));
        assert_eq!(get(lov, "subtree_count"), &json!(16));
        let mut names = Vec::new();
        all(root, &mut names);
        for w in ["love", "lover", "loved", "lovely", "lor", "lu", "a"] {
            assert!(names.contains(&w.to_string()), "{w} missing from {names:?}");
        }
        assert!(!names.contains(&"lord".to_string()), "siblings stay collapsed");
        // Stage-only "enter" is hidden in mode 0 and shown in mode 1.
        assert!(!names.contains(&"e".to_string()));
        let v1 = trie_view(&t, "lov", 1, &ViewOpts::default());
        let mut names1 = Vec::new();
        all(get(&v1, "root"), &mut names1);
        assert!(names1.contains(&"e".to_string()));
    }

    #[test]
    fn focus_stays_at_its_floor_however_far() {
        assert_eq!(focus(usize::MAX), 0.15);
    }

    #[test]
    fn focus_decays_with_distance() {
        let t = sample();
        let lov = t.find("lov").unwrap();
        assert_eq!(distance(&t, lov, lov), 0);
        assert_eq!(distance(&t, t.find("lord").unwrap(), lov), 3);
        assert_eq!(distance(&t, 0, lov), 3);
        assert!((focus(1) - 0.85).abs() < 1e-9);
        assert_eq!(focus(40), 0.15);
    }

    #[test]
    fn budget_and_more_stubs() {
        let t = sample();
        let opts = ViewOpts { siblings: 0, depth: 1, children: 1, max_nodes: 300 };
        let v = trie_view(&t, "lov", 0, &opts);
        let mut names = Vec::new();
        all(get(&v, "root"), &mut names);
        assert_eq!(names, vec!["", "l", "lo", "lov", "love"]);
        // The root's hidden branch is "a".
        let more = get(get(&v, "root"), "more");
        assert_eq!(get(more, "nodes"), &json!(1));
        assert_eq!(get(more, "count"), &json!(9));
        // "love" has hidden children r, d, l.
        let love = t.find("love").unwrap();
        let ex = expand(&t, love, 0, 2, Some(t.find("lov").unwrap()));
        assert_eq!(kids(&ex).len(), 2);
        assert_eq!(get(get(&ex, "more"), "nodes"), &json!(1));
        assert_eq!(get(&ex, "focus"), &json!(0.85));

        let tiny = ViewOpts { siblings: 5, depth: 3, children: 6, max_nodes: 6 };
        let v = trie_view(&t, "lov", 0, &tiny);
        assert_eq!(get(&v, "node_count"), &json!(6));
    }

    #[test]
    fn unknown_query_falls_back_to_longest_prefix() {
        let t = sample();
        let v = trie_view(&t, "lovz", 0, &ViewOpts::default());
        assert_eq!(get(&v, "found"), &json!(false));
        assert_eq!(s(get(&v, "target_prefix")), "lov");
        // A stage-only branch does not count as a match in mode 0.
        let v = trie_view(&t, "ent", 0, &ViewOpts::default());
        assert_eq!(s(get(&v, "target_prefix")), "");
        let v = trie_view(&t, "", 0, &ViewOpts::default());
        assert_eq!(get(&v, "found"), &json!(true));
        assert_eq!(get(&v, "target"), &json!(0));
    }
}
