import { describe, expect, it } from "vitest";
import { describeView, findNode, mergeExpansion } from "../src/trie-chart";
import type { TrieNode, TrieView } from "../src/types";

let nextId = 1;
function node(prefix: string, o: Partial<TrieNode> = {}): TrieNode {
  return {
    id: prefix ? nextId++ : 0,
    ch: prefix.slice(-1),
    prefix,
    depth: prefix.length,
    word: false,
    count: 0,
    subtree_count: 0,
    subtree_words: 0,
    focus: 1,
    role: "descendant",
    children: [],
    more: null,
    ...o,
  };
}

/** root → l → lo → lov (target) → love → lover, with a sibling "la"; "love" has 3 hidden children. */
function sample(): { view: TrieView; love: TrieNode } {
  nextId = 1;
  const love = node("love", {
    word: true,
    count: 10,
    subtree_count: 20,
    subtree_words: 5,
    more: { nodes: 3, words: 3, count: 6 },
  });
  love.children = [node("lover", { word: true, count: 4, subtree_count: 4, subtree_words: 1 })];
  const lov = node("lov", { role: "target", subtree_count: 20, subtree_words: 5, children: [love] });
  const la = node("la", {
    role: "sibling",
    subtree_count: 7,
    subtree_words: 2,
    more: { nodes: 2, words: 2, count: 7 },
  });
  const lo = node("lo", { role: "path", word: true, count: 3, subtree_count: 23, subtree_words: 6, children: [lov] });
  const l = node("l", { role: "path", subtree_count: 30, subtree_words: 8, children: [la, lo] });
  const root = node("", { role: "path", subtree_count: 30, subtree_words: 8, children: [l] });
  const view: TrieView = {
    query: "lov",
    found: true,
    target: lov.id,
    target_prefix: "lov",
    include_stage: false,
    node_count: 7,
    root,
  };
  return { view, love };
}

describe("findNode", () => {
  it("finds nodes by id", () => {
    const { view, love } = sample();
    expect(findNode(view.root, love.id)).toBe(love);
    expect(findNode(view.root, 999)).toBeNull();
  });
});

describe("mergeExpansion", () => {
  it("adds new children in character order and recomputes the hidden rest", () => {
    const { view, love } = sample();
    const loved = node("loved", { word: true, count: 2, subtree_count: 2, subtree_words: 1 });
    const loves = node("loves", { word: true, count: 3, subtree_count: 3, subtree_words: 1 });
    const lover = { ...love.children[0] };
    // expand(love, limit 3) returns its three strongest children; one stays hidden.
    mergeExpansion(view, { ...love, children: [lover, loves, loved], more: { nodes: 1, words: 1, count: 1 } });
    expect(love.children.map((c) => c.prefix)).toEqual(["loved", "lover", "loves"]);
    expect(love.more).toEqual({ nodes: 1, words: 1, count: 1 });
    expect(view.node_count).toBe(9);
  });

  it("clears the stub when everything is shown", () => {
    const { view, love } = sample();
    const kids = ["a", "b", "c"].map((c) => node(`love${c}`, { subtree_count: 2, subtree_words: 1 }));
    mergeExpansion(view, { ...love, children: [...kids, { ...love.children[0] }], more: null });
    expect(love.more).toBeNull();
    expect(love.children.map((c) => c.prefix)).toEqual(["lovea", "loveb", "lovec", "lover"]);
  });

  it("ignores unknown nodes", () => {
    const { view } = sample();
    mergeExpansion(view, node("zzz"));
    expect(view.node_count).toBe(7);
  });
});

describe("describeView", () => {
  it("describes the path, continuations and neighbors", () => {
    const { view } = sample();
    expect(describeView(view)).toEqual([
      "Path from the root: l → lo (word) → lov.",
      "5 words start with “lov” (20 occurrences).",
      "Most frequent continuations: love (10), lover (4).",
      "Neighboring branches: la… (7).",
    ]);
  });

  it("says when only a prefix matched", () => {
    const { view } = sample();
    view.found = false;
    view.query = "lovz";
    expect(describeView(view)[0]).toContain("showing the longest matching prefix “lov”");
  });
});
