// Small, hand-made results in the shapes the WASM Explorer returns (see src/types.ts),
// shared by the DOM tests.
import type { Genre, Kwic, NotFound, SectionCount, Stats, Summary, TrieNode, TrieView, WorkInfo } from "../src/types";

const GENRES: Genre[] = ["tragedy", "comedy", "history", "romance", "poetry"];

/** 12 works, so the "Where it's used" list (top 10) has more to show. Work 0 is a play, 1 the Sonnets. */
export function summary(): Summary {
  const works: WorkInfo[] = Array.from({ length: 12 }, (_, i) => ({
    id: i,
    title: i === 0 ? "The Tragedy of Romeo and Juliet" : `Work ${i}`,
    short: i === 0 ? "Romeo and Juliet" : i === 1 ? "Sonnets" : `Work ${i}`,
    genre: GENRES[i % GENRES.length],
    year: i === 2 ? null : 1590 + i,
    kind: i === 1 ? "sonnets" : "play",
    author: "William Shakespeare",
    translator: null,
    tokens: [10_000 + i, 11_000 + i],
  }));
  return {
    profile: "shakespeare",
    edition: "test edition",
    warnings: [],
    tokens: [813_923, 900_000],
    vocab_size: [28_107, 29_000],
    works,
    top_words: [
      ["the", "and", "i", "to", "of"].map((word, i) => ({ word, count: 27_000 - 1000 * i, per_10k: 331.7 - 12 * i })),
      [{ word: "the", count: 28_000, per_10k: 311.1 }],
    ],
    rare_words: [
      ["abed", "abjure", "abode", "abound", "abroach"].map((word) => ({ word, count: 1, per_10k: 0.01 })),
      [{ word: "abed", count: 1, per_10k: 0.01 }],
    ],
    once: [9_412, 9_500],
    freq_bins: [
      [
        { lo: 1, hi: 1, words: 9_412 },
        { lo: 2, hi: 2, words: 3_100 },
        { lo: 3, hi: 4, words: 2_000 },
        { lo: 5, hi: 8, words: 1 },
      ],
      [{ lo: 1, hi: 1, words: 9_500 }],
    ],
    zipf: [
      [
        [1, 30_000],
        [10, 5_000],
        [100, 400],
        [1000, 20],
      ],
      [
        [1, 31_000],
        [10, 5_100],
        [100, 410],
        [1000, 21],
      ],
    ],
  };
}

/** An uploaded text: one book, read with the generic profile. */
export function bookSummary(): Summary {
  const book: WorkInfo = {
    ...summary().works[0],
    ...{ title: "A Tale", short: "A Tale", genre: "unknown", year: null, author: "Ann Author" },
  };
  return { ...summary(), profile: "generic", works: [{ ...book, kind: "book" }], tokens: [5000, 5000] };
}

/** `n` sections named "Chapter 1"…; the word is in every third one, most often (per 10k) in the last of those. */
export function sections(n: number): SectionCount[] {
  return Array.from({ length: n }, (_, i) => {
    const count = i % 3 === 0 ? 1 + i : 0;
    return { section: i + 1, name: `Chapter ${i + 1}`, count, tokens: 1000, per_10k: count * 10 };
  });
}

/** Stats for "love": in all 12 works, two collocates, two speakers. */
export function stats(o: Partial<Stats> = {}): Stats {
  return {
    found: true,
    query: "love",
    is_word: true,
    include_stage: false,
    frequency: 2039,
    corpus_tokens: 813_923,
    per_million: 2505.2,
    rank: 65,
    vocab_size: 28_107,
    top_percent: 0.23,
    distinct_words: 1,
    words: [["love", 2039]],
    by_work: Array.from({ length: 12 }, (_, i) => ({
      work: i,
      count: 12 - i,
      tokens: 10_000,
      per_10k: (12 - i) / 1.5,
    })),
    by_genre: GENRES.map((genre, i) => ({ genre, count: i, tokens: 1000, per_10k: i })),
    by_section: [],
    works_containing: 12,
    dispersion_dp: 0.31,
    top_speakers: [
      { name: "ROMEO", work_short: "Romeo and Juliet", count: 40, speaker_words: 4000, per_1k: 10 },
      { name: "JULIET", work_short: "Romeo and Juliet", count: 30, speaker_words: 3000, per_1k: 10 },
    ],
    top_speakers_by_rate: [],
    collocates: [
      { word: "hate", together: 12, total: 200, ll: 40 },
      { word: "dear", together: 9, total: 300, ll: 20 },
    ],
    collocates_all: [],
    position_histogram: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20],
    trie: {
      depth: 4,
      words_with_prefix: 30,
      extensions: 29,
      longest_extension: "loveliness",
      siblings: 2,
      share_of_parent: 0.8,
    },
    first: null,
    last: null,
    hapax: false,
    unique_work: null,
    ...o,
  };
}

export function notFound(o: Partial<NotFound> = {}): NotFound {
  return { found: false, query: "lvoe", suggestions: ["love"], stage_only: false, ...o };
}

/** `n` lines from `offset` of `total`, alternating between Romeo and Juliet (spoken) and the Sonnets. */
export function kwic(total: number, offset: number, n: number): Kwic {
  const count = Math.max(0, Math.min(n, total - offset));
  const entries = Array.from({ length: count }, (_, i) => ({
    location: {
      work: (offset + i) % 2,
      work_short: (offset + i) % 2 ? "Sonnets" : "Romeo and Juliet",
      act: (offset + i) % 2 ? 0 : 1,
      scene: (offset + i) % 2 ? 18 : 1,
      speaker: (offset + i) % 2 ? null : "ROMEO",
      line_number: 1000 + offset + i,
    },
    before: "O brawling ",
    matched: "love",
    after: "! O loving hate!",
  }));
  return { total, offset, entries };
}

let nextId = 1;
export function node(prefix: string, o: Partial<TrieNode> = {}): TrieNode {
  return {
    id: prefix ? nextId++ : 0,
    ch: prefix.slice(-1),
    prefix,
    depth: prefix.length,
    word: false,
    count: 0,
    subtree_count: 10,
    subtree_words: 1,
    focus: 1,
    role: "descendant",
    children: [],
    more: null,
    ...o,
  };
}

/** root → l → lo → lov (target) → love (word; 3 hidden children) → lover, with siblings "la" (2 hidden) and "lu". */
export function view(o: Partial<TrieView> = {}): TrieView {
  nextId = 1;
  const love = node("love", {
    word: true,
    count: 10,
    subtree_count: 20,
    subtree_words: 5,
    focus: 0.85,
    more: { nodes: 3, words: 3, count: 6 },
  });
  love.children = [node("lover", { word: true, count: 4, subtree_count: 4, focus: 0.7 })];
  const lov = node("lov", { role: "target", subtree_count: 20, subtree_words: 5, children: [love] });
  const lo = node("lo", { role: "path", focus: 0.85, subtree_count: 25, children: [lov] });
  const la = node("la", {
    role: "sibling",
    focus: 0.6,
    subtree_count: 7,
    subtree_words: 2,
    more: { nodes: 2, words: 2, count: 7 },
  });
  const lu = node("lu", { role: "sibling", focus: 0.6, word: true, count: 3, subtree_count: 3 });
  const l = node("l", { role: "path", focus: 0.7, subtree_count: 40, children: [la, lo, lu] });
  const root = node("", { role: "path", focus: 0.6, subtree_count: 900, subtree_words: 100, children: [l] });
  return {
    query: "lov",
    found: true,
    target: lov.id,
    target_prefix: "lov",
    include_stage: false,
    node_count: 8,
    root,
    ...o,
  };
}

/** The children a "+N more" stub under `parent` opens. */
export function expansion(parent: TrieNode): TrieNode {
  return {
    ...parent,
    children: [...parent.children, node(`${parent.prefix}d`, { word: true, count: 2, subtree_count: 2 })],
    more: { nodes: 2, words: 2, count: 4 },
  };
}

/** Lets pending promises and zero-delay timers run. */
export const settle = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
