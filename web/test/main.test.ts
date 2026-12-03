// @vitest-environment jsdom
// The page wiring in main.ts, on the real index.html markup with a fake API.
import { readFileSync } from "node:fs";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { findNode } from "../src/trie-chart";
import type { TrieView } from "../src/types";
import { expansion, notFound, settle, stats, summary, view } from "./fixtures";

const fake = vi.hoisted(() => ({ fail: false }));

vi.mock("../src/api", async () => {
  const { kwic } = await import("./fixtures");
  class Api {
    last: TrieView | null = null;
    ready = fake.fail
      ? Promise.reject(new Error("worker failed to start"))
      : Promise.resolve({ fetchMs: 1, indexMs: 1, bytes: 1 });
    summary = vi.fn(() => Promise.resolve(summary()));
    trieView = vi.fn((w: string, stage: boolean) => {
      this.last = view({ query: w, include_stage: stage, found: w !== "lvoe" });
      return Promise.resolve(this.last);
    });
    stats = vi.fn((w: string, stage: boolean) =>
      Promise.resolve(
        w === "love"
          ? stats({ include_stage: stage })
          : notFound({ query: w, stage_only: w === "exeunt", suggestions: w === "lvoe" ? ["love"] : [] }),
      ),
    );
    complete = vi.fn(() => Promise.resolve([{ word: "love", count: 2039 }]));
    kwic = vi.fn(() => Promise.resolve(kwic(30, 0, 20)));
    kwicSample = vi.fn(() => Promise.resolve(kwic(30, 0, 5)));
    expand = vi.fn((id: number) => Promise.resolve(expansion(findNode(this.last!.root, id)!)));
  }
  return { Api };
});

interface FakeApi {
  stats: ReturnType<typeof vi.fn>;
  complete: ReturnType<typeof vi.fn>;
  expand: ReturnType<typeof vi.fn>;
}
const api = () => (window as unknown as { api: FakeApi }).api;
const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const info = () => $("#info").textContent ?? "";
const body = readFileSync("index.html", "utf8").match(/<body>([\s\S]*)<\/body>/)![1];

function stubBrowser() {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
    },
  );
  window.scrollTo = vi.fn() as typeof window.scrollTo;
  (SVGElement.prototype as unknown as { getBBox: () => DOMRect }).getBBox = () => ({ height: 15 }) as DOMRect;
  Object.defineProperty(SVGElement.prototype, "transform", {
    configurable: true,
    get: () => ({ baseVal: { consolidate: () => null } }),
  });
  for (const size of ["width", "height"]) {
    Object.defineProperty(SVGElement.prototype, size, { configurable: true, get: () => ({ baseVal: { value: 800 } }) });
  }
}

/** Types `w` into the search box and submits it. */
async function submit(w: string) {
  $<HTMLInputElement>("#q").value = w;
  $<HTMLFormElement>("#search").requestSubmit();
  await settle();
}

beforeAll(async () => {
  stubBrowser();
  history.replaceState(null, "", "/?w=love");
  document.body.innerHTML = body;
  await import("../src/main");
  await vi.waitFor(() => expect(info()).toContain("2,039 occurrences"));
});

afterAll(() => vi.unstubAllGlobals());

describe("the page", () => {
  it("loads the search from the URL", () => {
    expect(document.title).toBe("love — Shakespeare Trie Explorer");
    expect($<HTMLInputElement>("#q").value).toBe("love");
    expect($("#trie-text").querySelectorAll("p").length).toBeGreaterThan(1);
    expect($("#chart").querySelectorAll("g.node").length).toBeGreaterThan(5);
    expect($("#dash").querySelector(".chip")).not.toBeNull();
  });

  it("suggests completions while typing", async () => {
    const q = $<HTMLInputElement>("#q");
    q.value = "lo";
    q.dispatchEvent(new Event("input"));
    await settle(200);
    expect(api().complete).toHaveBeenLastCalledWith("lo", 8, false);
    expect($("#completions").querySelector("option")!.value).toBe("love");
    expect(location.search).toBe("?w=lo&stage=0&layout=h");
  });

  it("says when a word is missing and offers close words", async () => {
    await submit("lvoe");
    expect(info()).toBe(
      "“lvoe” is not in the corpus (spoken text). Did you mean love? The trie shows the longest matching prefix, “lov”.",
    );
    $("#info").querySelector<HTMLButtonElement>("[data-word]")!.click();
    await settle();
    expect(info()).toContain("2,039 occurrences");
    expect(location.search).toBe("?w=love&stage=0&layout=h");
  });

  it("offers stage text for words that only occur there", async () => {
    await submit("exeunt");
    expect(info()).toContain("only occurs in speaker names or stage directions");
    $("#info").querySelector<HTMLButtonElement>("[data-stage]")!.click();
    await settle();
    expect($<HTMLInputElement>("#stage").checked).toBe(true);
    expect(api().stats).toHaveBeenLastCalledWith("exeunt", true);
    expect(info()).toContain("(all text)");
  });

  it("follows the stage text checkbox", async () => {
    const stage = $<HTMLInputElement>("#stage");
    stage.checked = false;
    stage.dispatchEvent(new Event("change"));
    await settle();
    expect(api().stats).toHaveBeenLastCalledWith("exeunt", false);
  });

  it("shows corpus totals for an empty search, and ignores an outdated answer", async () => {
    $<HTMLInputElement>("#q").value = "love";
    $<HTMLFormElement>("#search").requestSubmit();
    await submit("");
    expect(info()).toBe(
      "813,923 words · 28,107 distinct · 12 works (spoken text). Type a word or prefix, or click a branch.",
    );
    expect(document.title).toBe("Shakespeare Trie Explorer");
  });

  it("switches the layout", async () => {
    await submit("love");
    const radial = $<HTMLInputElement>("input[value='r']");
    radial.checked = true;
    radial.dispatchEvent(new Event("change"));
    expect(location.search).toContain("layout=r");
    // Radial labels are horizontal and anchored by their side of the circle.
    expect($("#chart").querySelector("g.node text[transform]")).toBeNull();
    expect($("#chart").querySelector("g.node text[text-anchor='middle']")).not.toBeNull();
    // A radio being unchecked changes nothing.
    $<HTMLInputElement>("input[value='h']").dispatchEvent(new Event("change"));
    expect(location.search).toContain("layout=r");
    $("#fit").click();
  });

  it("opens a +N stub", async () => {
    const stub = [...$("#chart").querySelectorAll("g.node")].find((g) => g.textContent?.startsWith("+3"))!;
    stub.dispatchEvent(new MouseEvent("click"));
    await settle();
    expect(api().expand).toHaveBeenCalledWith(1, false, 9, 3);
    expect([...$("#chart").querySelectorAll("g.node text")].some((t) => t.textContent === "loved")).toBe(true);
  });

  it("focuses the search box on '/'", () => {
    $<HTMLButtonElement>("#fit").focus();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "x" }));
    expect(document.activeElement).toBe($("#fit"));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "/" }));
    expect(document.activeElement).toBe($("#q"));
  });

  it("follows the browser's back and forward buttons", async () => {
    history.pushState(null, "", "/?w=lvoe&stage=1&layout=h");
    window.dispatchEvent(new PopStateEvent("popstate"));
    await settle();
    expect($<HTMLInputElement>("#stage").checked).toBe(true);
    expect($<HTMLInputElement>("input[value='h']").checked).toBe(true);
    expect(info()).toContain("“lvoe” is not in the corpus (all text)");
  });

  it("says when the corpus can't be loaded", async () => {
    fake.fail = true;
    vi.resetModules();
    document.body.innerHTML = body;
    await import("../src/main");
    await vi.waitFor(() =>
      expect(info()).toBe('Failed to load the corpus: worker failed to start. Run "npm run build:data" in web/ first.'),
    );
  });
});
