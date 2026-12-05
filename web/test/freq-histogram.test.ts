// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { binLabel, binText, freqChart, freqPanel } from "../src/freq-histogram";
import { renderMore } from "../src/more-stats";
import { bookSummary, sections, stats, summary } from "./fixtures";

describe("the word-frequency histogram", () => {
  it("labels the doubling bins and says how many words each holds", () => {
    expect([1, 2, 3, 2049].map((lo, i) => binLabel({ lo, hi: [1, 2, 4, 4096][i], words: 0 }))).toEqual([
      "1",
      "2",
      "3–4",
      "2,049–4,096",
    ]);
    expect(binText({ lo: 1, hi: 1, words: 12_608 })).toBe("12,608 words occur once");
    expect(binText({ lo: 2, hi: 2, words: 3_100 })).toBe("3,100 words occur 2 times");
    expect(binText({ lo: 2049, hi: 4096, words: 1 })).toBe("1 word occurs 2,049–4,096 times");
    expect(binText({ lo: 9, hi: 16, words: 0 })).toBe("0 words occur 9–16 times");
  });

  it("shows each mode's bins as bars and as a table", () => {
    const el = document.createElement("div");
    el.innerHTML = freqPanel(summary(), false);
    expect(el.querySelector("#p-freq h2")!.textContent).toBe("Word frequencies");
    expect(el.querySelector("#p-freq .sub")!.textContent).toBe(
      "How many different words occur once, twice, 3–4 times and so on (spoken text), leaving out words like “the” and “and”",
    );
    const rows = [...el.querySelectorAll("#p-freq tbody tr")].map((r) => r.textContent);
    expect(rows).toEqual(["19,412", "23,100", "3–42,000", "5–81"]);
    const svg = freqChart(summary(), false, 420);
    expect(svg.querySelectorAll("[aria-label='bar'] path")).toHaveLength(4);
    expect(svg.textContent).toContain("occurrences per word");
    // With stage text: that mode's bins.
    el.innerHTML = freqPanel(summary(), true);
    expect(el.querySelectorAll("#p-freq tbody tr")).toHaveLength(1);
    expect(el.querySelector("#p-freq .sub")!.textContent).toContain("(all text)");
    expect(freqChart(summary(), true, 420).querySelectorAll("[aria-label='bar'] path")).toHaveLength(1);
  });

  it("is the last panel of More statistics, for Shakespeare and for an uploaded text", () => {
    for (const [s, sum] of [
      [stats(), summary()],
      [stats({ by_section: sections(3), top_speakers: [] }), bookSummary()],
    ] as const) {
      const el = document.createElement("div");
      renderMore(el, s, sum, false);
      expect([...el.querySelectorAll(".panel")].at(-1)!.id).toBe("p-freq");
      expect(el.querySelector("#p-freq .plot svg")).not.toBeNull();
    }
  });
});
