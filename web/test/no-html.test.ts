// @vitest-environment jsdom
// Nothing renders text from a file as HTML. An uploaded text controls every string in the results (titles, section
// names, speakers, the lines around a word, warnings), so each one is given markup here, and every view that builds
// HTML (the summary lines, the dashboard with its lines and "More statistics") must show it as text.
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Api } from "../src/api";
import { Dashboard } from "../src/dashboard";
import { renderMore } from "../src/more-stats";
import { corpusLine, notFoundLine, statsLine, uploadLine } from "../src/summary-line";
import { bookSummary, kwic, notFound, sections, settle, stats, summary } from "./fixtures";

const MARKUP = `<img data-injected src=x onerror="alert(1)"><script data-injected>alert(2)</script>"'&`;

/** Fields that the WASM side fills from a fixed list, checked by the Zod schemas: never text from the file. */
const FIXED = new Set(["genre", "kind", "profile"]);

/** `value` with MARKUP put in front of every string, at any depth, except the fixed fields. */
function poisoned<T>(value: T): T {
  return JSON.parse(
    JSON.stringify(value, (key, v: unknown) => (typeof v === "string" && !FIXED.has(key) ? `${MARKUP}${v}` : v)),
  ) as T;
}

/** Fails if markup became elements; `shown`: it must also appear, as text. */
function expectText(el: Element, shown = true): void {
  expect(el.querySelector("[data-injected], img, script, [onerror]")).toBeNull();
  if (shown) expect(el.textContent).toContain(MARKUP);
}

afterEach(() => {
  vi.unstubAllGlobals();
  sessionStorage.clear();
});

describe("text from a file is never HTML", () => {
  it("in the lines above the trie", () => {
    const el = document.createElement("p");
    for (const s of [summary(), bookSummary()]) {
      for (const html of [
        statsLine(poisoned(stats({ unique_work: "Frankenstein" })), 1),
        notFoundLine(poisoned(notFound({ stage_only: true })), false, `${MARKUP}lov`),
      ]) {
        el.innerHTML = html;
        expectText(el);
      }
      // The status line is plain text, which the page sets as textContent (main.test.ts checks that).
      const status = uploadLine(poisoned({ ...s, warnings: ["1 word was skipped."] }), `${MARKUP}.txt`);
      expect(status).toContain(`Exploring “${MARKUP}`);
      // Corpus totals: numbers only.
      el.innerHTML = corpusLine(poisoned(s), false);
      expectText(el, false);
    }
  });

  it("in the dashboard, its lines and More statistics, for Shakespeare and for an uploaded text", async () => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
      },
    );
    sessionStorage.setItem("dash.moreOpen", "1");
    const api = { kwicSample: vi.fn(() => Promise.resolve(poisoned(kwic(5, 0, 5)))) };
    for (const s of [summary(), bookSummary()]) {
      const el = document.createElement("section");
      document.body.replaceChildren(el);
      const dash = new Dashboard(el, api as unknown as Api, { search: vi.fn() });
      dash.setSummary(poisoned(s));
      // Nothing searched: the most frequent words.
      dash.show(null, false);
      expect(el.querySelectorAll("#p-top li")).toHaveLength(5);
      expectText(el);
      dash.show(poisoned(stats({ by_section: sections(3), unique_work: "A Tale" })), false);
      await vi.waitFor(() => expect(el.querySelector("#more .plot svg")).not.toBeNull());
      await settle();
      expect(el.querySelectorAll(".sample")).toHaveLength(5);
      expectText(el);
    }
  });

  it("in the least frequent words", () => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
      },
    );
    const el = document.createElement("section");
    document.body.replaceChildren(el);
    const api = { kwicSample: vi.fn() };
    const dash = new Dashboard(el, api as unknown as Api, { search: vi.fn() });
    dash.setSummary(poisoned(summary()));
    dash.show(null, false);
    el.querySelector<HTMLElement>("#p-top input[value='least']")!.click();
    expect(el.querySelectorAll("#p-top li")).toHaveLength(5);
    expectText(el);
  });

  it("in More statistics on its own, with every chart", () => {
    const el = document.createElement("div");
    renderMore(el, poisoned(stats()), poisoned(summary()), false);
    expectText(el);
    expect(el.querySelector("#p-speakers")!.textContent).toContain(`${MARKUP}ROMEO`);
  });
});
