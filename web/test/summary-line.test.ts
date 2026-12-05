// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { worksByRate } from "../src/dashboard";
import { corpusLine, statsLine, topPercent, uploadLine } from "../src/summary-line";
import type { Stats, Summary, WorkInfo } from "../src/types";

const text = (html: string) => {
  const d = document.createElement("div");
  d.innerHTML = html;
  return d.textContent;
};

function stats(o: Partial<Stats>): Stats {
  return {
    found: true,
    query: "love",
    is_word: true,
    include_stage: false,
    frequency: 2039,
    corpus_tokens: 813923,
    per_million: 2505.2,
    rank: 65,
    vocab_size: 28107,
    top_percent: 0.2313,
    distinct_words: 1,
    words: [["love", 2039]],
    by_work: [],
    by_genre: [],
    works_containing: 38,
    dispersion_dp: 0.28,
    top_speakers: [],
    top_speakers_by_rate: [],
    collocates: [],
    collocates_all: [],
    position_histogram: [],
    trie: {
      depth: 4,
      words_with_prefix: 48,
      extensions: 47,
      longest_extension: null,
      siblings: 2,
      share_of_parent: 0.9,
    },
    first: null,
    last: null,
    hapax: false,
    unique_work: null,
    ...o,
  };
}

describe("summary line", () => {
  it("formats a word", () => {
    expect(text(statsLine(stats({}), 38))).toBe("love · 2,039 occurrences · rank 65 (top 0.23%) · in 38 of 38 works");
  });

  it("flags a word unique to one work and a hapax", () => {
    const s = stats({
      query: "honorificabilitudinitatibus",
      frequency: 1,
      rank: 20000,
      top_percent: 71.2,
      works_containing: 1,
      unique_work: "Love's Labour's Lost",
      hapax: true,
    });
    expect(text(statsLine(s, 38))).toBe(
      "honorificabilitudinitatibus · 1 occurrence · rank 20,000 (top 71%) · only in Love's Labour's Lost · occurs once",
    );
  });

  it("formats a prefix with its top words as buttons", () => {
    const s = stats({
      query: "lov",
      is_word: false,
      rank: null,
      top_percent: null,
      distinct_words: 54,
      frequency: 2893,
      words: [
        ["love", 2039],
        ["loves", 197],
        ["lov'd", 136],
        ["loving", 115],
      ],
    });
    const html = statsLine(s, 38);
    expect(text(html)).toBe("lov… · 54 words · 2,893 occurrences · most often love, loves, lov'd");
    expect(html).toContain(`data-word="lov&#39;d"`);
  });

  it("rounds the top percentage by size", () => {
    expect(topPercent(0.2313)).toBe("top 0.23%");
    expect(topPercent(1.84)).toBe("top 1.8%");
    expect(topPercent(12.4)).toBe("top 12%");
  });

  it("shows corpus totals when nothing is searched", () => {
    const summary = {
      tokens: [813923, 900000],
      vocab_size: [28107, 28331],
      works: new Array(38),
    } as unknown as Summary;
    expect(corpusLine(summary, false)).toBe(
      "813,923 words · 28,107 distinct · 38 works (spoken text). Type a word or prefix, or click a branch.",
    );
  });
});

describe("worksByRate", () => {
  it("drops works without the word and sorts by rate, then count", () => {
    const work = (id: number): WorkInfo => ({
      id,
      title: `W${id}`,
      short: `W${id}`,
      genre: "comedy",
      year: 1600,
      kind: "play",
      author: null,
      translator: null,
      tokens: [1, 1],
    });
    const works = [0, 1, 2, 3].map(work);
    const s = stats({
      by_work: [
        { work: 0, count: 0, tokens: 100, per_10k: 0 },
        { work: 1, count: 5, tokens: 100, per_10k: 2 },
        { work: 2, count: 9, tokens: 100, per_10k: 3 },
        { work: 3, count: 7, tokens: 100, per_10k: 2 },
      ],
    });
    expect(worksByRate(s, works).map((r) => r.work.id)).toEqual([2, 3, 1]);
  });
});

describe("uploadLine", () => {
  const work = (title: string): WorkInfo => ({
    id: 0,
    title,
    short: title,
    genre: "unknown",
    year: null,
    kind: "book",
    author: null,
    translator: null,
    tokens: [75_012, 75_012],
  });
  const opened = (profile: Summary["profile"], works: WorkInfo[], warnings: string[] = []): Summary => ({
    profile,
    edition: "unknown",
    warnings,
    tokens: [75_012, 75_012],
    vocab_size: [7_072, 7_072],
    works,
    top_words: [[], []],
    rare_words: [[], []],
    once: [0, 0],
    freq_bins: [[], []],
    zipf: [[], []],
  });

  it("names the opened text and its size, then any warnings", () => {
    const s = opened("generic", [work("Frankenstein")], ["2 words were longer than 100 characters and skipped."]);
    expect(uploadLine(s, "pg84.txt")).toBe(
      "Exploring “Frankenstein” (pg84.txt): 75,012 words, 7,072 distinct. " +
        "2 words were longer than 100 characters and skipped.",
    );
  });

  it("names the author when the text's header gives one, and a single text by its title", () => {
    const tale = {
      ...work("Frankenstein; or, The modern Prometheus"),
      short: "Frankenstein",
      author: "Mary <b>Shelley</b>",
    };
    const s = opened("generic", [tale]);
    expect(uploadLine(s, "pg84.txt")).toBe(
      "Exploring “Frankenstein; or, The modern Prometheus” by Mary <b>Shelley</b> (pg84.txt): 75,012 words, 7,072 distinct.",
    );
    expect(text(corpusLine(s, false))).toBe(
      "75,012 words · 7,072 distinct · Frankenstein by Mary <b>Shelley</b> (spoken text). Type a word or prefix, or click a branch.",
    );
    // Works by different authors, or one unknown: no author.
    const mixed = opened("generic", [tale, { ...tale, author: "Homer" }]);
    expect(text(corpusLine(mixed, false))).toContain("· 2 works (spoken text)");
    expect(text(corpusLine(opened("generic", [{ ...tale, author: null }]), false))).toContain("· Frankenstein (spoken");
  });

  it("credits the translator, with or without the author", () => {
    const iliad = { ...work("The Iliad"), author: "Homer", translator: "Samuel <b>Butler</b>" };
    expect(uploadLine(opened("generic", [iliad]), "pg2199.txt")).toMatch(
      /^Exploring “The Iliad” by Homer, translated by Samuel <b>Butler<\/b> \(pg2199\.txt\): /,
    );
    expect(text(corpusLine(opened("generic", [iliad]), false))).toContain(
      "· The Iliad by Homer, translated by Samuel <b>Butler</b> (spoken text).",
    );
    const anonymous = opened("generic", [{ ...iliad, author: null }]);
    expect(text(corpusLine(anonymous, false))).toContain("· The Iliad translated by Samuel <b>Butler</b> (spoken");
  });

  it("says when a file was read as Shakespeare, and names it by its file when it holds several works", () => {
    const s = opened("shakespeare", [work("Hamlet"), work("The Sonnets")]);
    expect(uploadLine(s, "works.txt")).toBe(
      "Exploring “works.txt” (works.txt): 75,012 words, 7,072 distinct. Read as Shakespeare: acts, scenes and speakers.",
    );
  });
});
