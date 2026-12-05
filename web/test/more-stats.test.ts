// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderMore } from "../src/more-stats";
import { bookSummary, sections, stats, summary } from "./fixtures";

describe("More statistics", () => {
  it("draws the speakers, the rate sentence and three charts", () => {
    const el = document.createElement("div");
    renderMore(el, stats(), summary(), false);
    expect(el.querySelector(".rate")!.textContent).toContain("2,505.2 per million words · dispersion 0.31");
    expect([...el.querySelectorAll("#p-speakers .bl-label")].map((l) => l.textContent)).toEqual([
      "ROMEO Romeo and Juliet",
      "JULIET Romeo and Juliet",
    ]);
    for (const id of ["position", "time", "zipf"]) {
      expect(el.querySelector(`#p-${id} .plot svg`), id).not.toBeNull();
    }
    expect(el.querySelectorAll("#p-position table tbody tr")).toHaveLength(20);
    expect(el.querySelector("#p-zipf .sub")!.textContent).toContain("“love” is number 65");
    expect(el.querySelector("#p-zipf svg")!.textContent).toContain("love (#65)");
  });

  it("describes a prefix and leaves the rank out when there is none", () => {
    const el = document.createElement("div");
    renderMore(el, stats({ is_word: false, query: "lov", rank: null, top_speakers: [] }), summary(), true);
    expect(el.querySelector("#p-position .sub")!.textContent).toContain("words starting with “lov”");
    expect(el.querySelector("#p-zipf .sub")!.textContent).not.toContain("number");
    expect(el.querySelector("#p-speakers .empty")!.textContent).toBe("No speakers.");
  });

  it("shows an uploaded text's position and rank, without speakers or years", () => {
    const el = document.createElement("div");
    renderMore(el, stats({ by_section: sections(3), top_speakers: [] }), bookSummary(), false);
    expect(el.querySelector(".rate")!.textContent).toContain("(0 = spread evenly across the sections,");
    expect([...el.querySelectorAll("h2")].map((h) => h.textContent)).toEqual([
      "Position in the text",
      "Rank and frequency",
      "Word frequencies",
    ]);
    expect(el.querySelector("#p-position .sub")!.textContent).toBe(
      "Where “love” falls between the first and last line of the text",
    );
    expect(el.querySelector("#p-position svg")!.textContent).toContain("position in text (%)");
    expect(el.querySelector("#p-position thead")!.textContent).toBe("Part of the textOccurrences");
    expect(el.querySelector("#p-zipf .plot svg")).not.toBeNull();
  });
});
