// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderMore } from "../src/more-stats";
import { stats, summary } from "./fixtures";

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
});
