// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Api } from "../src/api";
import { Dashboard, genreColor } from "../src/dashboard";
import type { Kwic } from "../src/types";
import { bookSummary, kwic, notFound, sections, settle, stats, summary } from "./fixtures";

// "More statistics" draws Observable Plot charts; here it is enough that it's called.
const renderMore = vi.fn();
vi.mock("../src/more-stats", () => ({ renderMore }));

let resize: () => void = () => {};
class FakeResizeObserver {
  constructor(cb: () => void) {
    resize = cb;
  }
  observe() {}
}

function setup() {
  vi.stubGlobal("ResizeObserver", FakeResizeObserver);
  Element.prototype.scrollIntoView = vi.fn();
  const api = {
    kwic: vi.fn((_q: string, _s: boolean, offset: number, limit: number) => Promise.resolve(kwic(30, offset, limit))),
    kwicSample: vi.fn(() => Promise.resolve(kwic(30, 0, 5))),
  };
  const search = vi.fn();
  const el = document.createElement("section");
  document.body.replaceChildren(el);
  const dash = new Dashboard(el, api as unknown as Api, { search });
  dash.setSummary(summary());
  const click = (selector: string) => el.querySelector<HTMLElement>(selector)!.click();
  return { api, search, el, dash, click };
}

beforeEach(() => {
  sessionStorage.clear();
  renderMore.mockClear();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("Dashboard", () => {
  it("explains itself before a search and after a miss", () => {
    const { el, dash } = setup();
    dash.show(null, false);
    expect(el.querySelector(".notice")!.textContent).toContain("Search a word");
    dash.show(notFound(), false);
    expect(el.querySelector(".notice")).not.toBeNull();
  });

  it("shows the corpus's most frequent words when nothing is searched, and searches one when clicked", () => {
    const { el, dash, search, click } = setup();
    dash.show(null, false);
    const rows = () => [...el.querySelectorAll("#p-top .bar-list li")];
    expect(el.querySelector("#p-top h2")!.textContent).toBe("Most frequent words");
    expect(el.querySelector("#p-top .sub")!.textContent).toBe(
      "Occurrences per 10,000 words (spoken text), leaving out words like “the” and “and”",
    );
    expect(rows().map((r) => r.querySelector(".bl-label")!.textContent)).toEqual([
      "the 27,000 times",
      "and 26,000 times",
      "i 25,000 times",
      "to 24,000 times",
      "of 23,000 times",
    ]);
    expect(rows()[0].querySelector(".bl-val")!.textContent).toBe("331.7");
    expect(rows()[0].getAttribute("title")).toBe("the: 27,000 occurrences, 331.7 per 10,000 words");
    click("#p-top [data-word='and']");
    expect(search).toHaveBeenCalledWith("and");
    // With stage text: that mode's words. After a miss too. Without a summary: just the notice.
    dash.show(notFound(), true);
    expect(rows()).toHaveLength(1);
    expect(el.querySelector("#p-top .sub")!.textContent).toMatch(/^Occurrences per 10,000 words \(all text\), /);
    dash.setSummary({ ...summary(), top_words: [[], []] });
    dash.show(null, false);
    expect(el.querySelector("#p-top")).toBeNull();
    expect(el.querySelector(".notice")).not.toBeNull();
  });

  it("keeps the most frequent words below the places after a search", () => {
    const { el, dash, search, click } = setup();
    dash.show(stats(), false);
    const ids = [...el.querySelectorAll(".panel, details")].map((p) => p.id);
    expect(ids.slice(-3)).toEqual(["p-works", "p-top", "more"]);
    expect(el.querySelectorAll("#p-top li")).toHaveLength(5);
    click("#p-top [data-word='i']");
    expect(search).toHaveBeenCalledWith("i");
  });

  it("switches the word list to the least frequent words and back", () => {
    const { el, dash, search, click } = setup();
    dash.show(stats(), false);
    const labels = () => [...el.querySelectorAll("#p-top .bl-label")].map((b) => b.textContent);
    const checked = () => el.querySelector<HTMLInputElement>("#p-top input:checked")!.value;
    expect(checked()).toBe("most");
    expect(el.querySelector("#p-top .once")).toBeNull();
    click("#p-top input[value='least']");
    expect(el.querySelector("#p-top h2")!.textContent).toBe("Least frequent words");
    expect(labels()).toEqual(["abed 1 time", "abjure 1 time", "abode 1 time", "abound 1 time", "abroach 1 time"]);
    expect(el.querySelector("#p-top .once")!.textContent).toBe("9,407 more words occur only once.");
    // Rates too small for one decimal keep two digits; the bars share the most frequent word's scale.
    expect(el.querySelector("#p-top .bl-val")!.textContent).toBe("0.01");
    expect(el.querySelector<HTMLElement>("#p-top .bl-bar")!.style.width).toBe("0.5%");
    expect(document.activeElement).toBe(el.querySelector("#p-top input[value='least']"));
    click("#p-top [data-word='abjure']");
    expect(search).toHaveBeenCalledWith("abjure");
    // The choice stays for the next search and in the empty state; stage text has its own list and count.
    dash.show(null, true);
    expect(checked()).toBe("least");
    expect(labels()).toEqual(["abed 1 time"]);
    expect(el.querySelector("#p-top .once")!.textContent).toBe("9,499 more words occur only once.");
    dash.setSummary({ ...summary(), once: [6, 6] });
    dash.show(stats(), false);
    expect(el.querySelector("#p-top .once")!.textContent).toBe("1 more word occurs only once.");
    dash.setSummary({ ...summary(), once: [5, 5] });
    dash.show(stats(), false);
    expect(el.querySelector("#p-top .once")).toBeNull();
    click("#p-top input[value='most']");
    expect(el.querySelector("#p-top h2")!.textContent).toBe("Most frequent words");
    expect(labels()[0]).toBe("the 27,000 times");
    // Choosing the shown list again changes nothing.
    click("#p-top input[value='most']");
    expect(checked()).toBe("most");
  });

  it("shows collocate chips that search their word", () => {
    const { el, dash, search, click } = setup();
    dash.show(stats(), false);
    expect([...el.querySelectorAll(".chip")].map((c) => c.textContent)).toEqual(["hate", "dear"]);
    expect(el.querySelector(".chip")!.getAttribute("title")).toBe("hate: 12 times within 4 words of “love”");
    click(".chip");
    expect(search).toHaveBeenCalledWith("hate");
  });

  it("leaves out the chips when there are no collocates", () => {
    const { el, dash } = setup();
    dash.show(stats({ collocates: [] }), false);
    expect(el.querySelector(".near")).toBeNull();
  });

  it("shows sample lines, then all lines a page at a time", async () => {
    const { el, dash, api, click } = setup();
    dash.show(stats(), true);
    await settle();
    expect(api.kwicSample).toHaveBeenCalledWith("love", true, 5);
    const samples = el.querySelectorAll(".sample");
    expect(samples).toHaveLength(5);
    expect(samples[0].querySelector(".sample-where")!.textContent).toMatch(
      /^Romeo and Juliet 1\.1 · ROMEO line 1,000$/,
    );
    expect(samples[1].querySelector(".speaker")).toBeNull();

    click("[data-all-lines]");
    await settle();
    expect(api.kwic).toHaveBeenLastCalledWith("love", true, 0, 20);
    expect(el.querySelector(".pager span")!.textContent).toBe("1–20 of 30");
    expect(el.querySelector<HTMLButtonElement>("[data-page='-1']")!.disabled).toBe(true);

    click("[data-page='1']");
    await settle();
    expect(api.kwic).toHaveBeenLastCalledWith("love", true, 20, 20);
    expect(el.querySelector(".pager span")!.textContent).toBe("21–30 of 30");
    expect(el.querySelector<HTMLButtonElement>("[data-page='1']")!.disabled).toBe(true);
    expect(el.querySelector("ol.samples")!.getAttribute("start")).toBe("21");

    click("[data-page='-1']");
    await settle();
    expect(api.kwic).toHaveBeenLastCalledWith("love", true, 0, 20);

    click("[data-all-lines]");
    await settle();
    expect(el.querySelector(".pager")).toBeNull();
  });

  it("offers no 'Show all' when the sample is everything", async () => {
    const { el, dash, api } = setup();
    api.kwicSample.mockResolvedValueOnce(kwic(3, 0, 3));
    dash.show(stats(), false);
    await settle();
    expect(el.querySelectorAll(".sample")).toHaveLength(3);
    expect(el.querySelector("[data-all-lines]")).toBeNull();
  });

  it("ignores lines that arrive after a newer search", async () => {
    const { el, dash, api } = setup();
    let answer: (k: Kwic) => void = () => {};
    api.kwicSample.mockReturnValueOnce(new Promise<Kwic>((r) => (answer = r)));
    dash.show(stats(), false);
    dash.show(null, false);
    answer(kwic(30, 0, 5));
    await settle();
    expect(el.querySelector(".sample")).toBeNull();
  });

  it("lists the top 10 works, and all of them on request", () => {
    const { el, dash, click } = setup();
    dash.show(stats(), false);
    const rows = () => el.querySelectorAll("#p-works .bar-list li");
    expect(rows()).toHaveLength(10);
    expect(rows()[0].getAttribute("title")).toMatch(
      /^The Tragedy of Romeo and Juliet \(Tragedy, 1590\): 12 occurrences, 8(\.0)? per 10,000 words$/,
    );
    expect(el.querySelectorAll(".genre-legend li").length).toBeGreaterThan(0);
    click("[data-all-works]");
    expect(rows()).toHaveLength(12);
    expect(el.querySelector("[data-all-works]")!.textContent).toBe("Show top 10");
    expect(document.activeElement).toBe(el.querySelector("[data-all-works]"));
    expect([...rows()].some((r) => r.getAttribute("title")!.startsWith("Work 2 (History):"))).toBe(true);
    click("[data-all-works]");
    expect(rows()).toHaveLength(10);
  });

  it("works without the corpus summary", () => {
    const { el, dash, api } = setup();
    const bare = new Dashboard(el, api as unknown as Api, { search: vi.fn() });
    bare.show(stats(), false);
    expect(el.querySelector("#p-works .empty")!.textContent).toBe("Not in any work.");
    expect(el.querySelector("[data-all-works]")).toBeNull();
    expect(dash).toBeDefined();
  });

  it("loads More statistics when opened, remembers that, and redraws on resize", async () => {
    const { el, dash } = setup();
    Object.defineProperty(el, "clientWidth", { configurable: true, value: 300 });
    dash.show(stats(), false);
    const more = el.querySelector<HTMLDetailsElement>("#more")!;
    expect(more.open).toBe(false);
    more.open = true; // fires "toggle"
    await vi.waitFor(() => expect(renderMore).toHaveBeenCalledTimes(1));
    expect(sessionStorage.getItem("dash.moreOpen")).toBe("1");

    // The next search opens it right away.
    dash.show(stats({ query: "hate" }), false);
    expect(el.querySelector<HTMLDetailsElement>("#more")!.open).toBe(true);
    await vi.waitFor(() => expect(renderMore).toHaveBeenCalledTimes(2));

    // A real width change redraws; a tiny one doesn't.
    Object.defineProperty(el, "clientWidth", { configurable: true, value: 500 });
    resize();
    expect(renderMore).toHaveBeenCalledTimes(3);
    resize();
    expect(renderMore).toHaveBeenCalledTimes(3);

    const details = el.querySelector<HTMLDetailsElement>("#more")!;
    details.open = false;
    await vi.waitFor(() => expect(sessionStorage.getItem("dash.moreOpen")).toBe("0"));
  });

  it("starts closed when storage is unavailable", async () => {
    const { el, dash } = setup();
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    dash.show(stats(), false);
    const more = el.querySelector<HTMLDetailsElement>("#more")!;
    expect(more.open).toBe(false);
    more.open = true;
    await settle();
    expect(renderMore).toHaveBeenCalled();
  });

  it("ignores clicks on controls when there is nothing shown", () => {
    const { el, dash } = setup();
    dash.show(null, false);
    el.innerHTML = `<button data-all-works>x</button>`;
    expect(() => el.querySelector<HTMLElement>("button")!.click()).not.toThrow();
  });

  it("shows an uploaded text by section, in the order of the text", async () => {
    const { el, dash, api } = setup();
    dash.setSummary(bookSummary());
    dash.show(null, false);
    expect(el.querySelector(".notice")!.textContent).toContain("where the text uses it");
    const by = [...sections(4), { section: 5, name: "<b>CANTO V.</b>", count: 2, tokens: 400, per_10k: 50 }];
    const k = kwic(1, 0, 1);
    k.entries[0].location.scene = 5;
    api.kwicSample.mockResolvedValueOnce(k);
    dash.show(stats({ by_section: by }), false);
    expect(el.querySelector("#p-works h2")!.textContent).toBe("By section");
    expect(el.querySelector("#p-works .sub")!.textContent).toBe(
      "Occurrences per 10,000 words, in the order of the text",
    );
    const rows = [...el.querySelectorAll("#p-works .bar-list li")];
    expect(rows.map((r) => r.querySelector(".bl-label")!.firstChild!.textContent?.trim())).toEqual([
      "Chapter 1",
      "Chapter 2",
      "Chapter 3",
      "Chapter 4",
      "<b>CANTO V.</b>",
    ]);
    expect(el.querySelector("#p-works b")).toBeNull();
    expect(rows[4].getAttribute("title")).toBe("<b>CANTO V.</b>: 2 occurrences in 400 words, 50 per 10,000 words");
    expect(el.querySelector(".genre-legend")).toBeNull();
    // No bar for a section without the word.
    const widths = rows.map((r) => r.querySelector<HTMLElement>(".bl-bar")!.style.width);
    expect(widths).toEqual(["20%", "0%", "0%", "80%", "100%"]);
    expect(el.querySelector("[data-all-works]")).toBeNull();
    // A line names the section it is in.
    await settle();
    expect(el.querySelector(".sample-where")!.textContent).toMatch(/^<b>CANTO V\.<\/b> · ROMEO line 1,000$/);
  });

  it("lists the 10 sections with the highest rate when there are many, and all of them on request", () => {
    const { el, dash, click } = setup();
    dash.setSummary(bookSummary());
    dash.show(stats({ by_section: sections(40) }), false);
    const names = () => [...el.querySelectorAll("#p-works .bl-label")].map((l) => l.firstChild!.textContent?.trim());
    const sub = () => el.querySelector("#p-works .sub")!.textContent;
    expect(names()).toEqual([40, 37, 34, 31, 28, 25, 22, 19, 16, 13].map((i) => `Chapter ${i}`));
    expect(sub()).toBe("Occurrences per 10,000 words, the 10 highest first");
    click("[data-all-works]");
    expect(names()).toHaveLength(40);
    expect(names()[0]).toBe("Chapter 1");
    expect(sub()).toBe("Occurrences per 10,000 words, in the order of the text");
    expect(el.querySelector("[data-all-works]")!.textContent).toBe("Show top 10");
    click("[data-all-works]");
    expect(names()).toHaveLength(10);
    expect(el.querySelector("[data-all-works]")!.textContent).toBe("Show all 40 sections");
  });

  it("colors genres from the series palette", () => {
    expect(genreColor("comedy")).toBe("var(--series-1)");
    expect(genreColor("unknown")).toBe("var(--muted)");
  });
});
