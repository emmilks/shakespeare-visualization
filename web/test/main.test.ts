// @vitest-environment jsdom
// The page wiring in main.ts, on the real index.html markup with a fake API.
import { Blob as NodeBlob } from "node:buffer";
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
    /** Like the worker: refuses a text with a control character (the page's own checks let U+0001 through). */
    loadText = vi.fn((bytes: Uint8Array) => {
      if (bytes.includes(1)) return Promise.reject(new Error("Line 1 contains the control character U+0001."));
      const work = { ...summary().works[0], title: "<img src=x onerror=alert(1)> A Tale", short: "A Tale" };
      const warnings = ["1 word was longer than 100 characters and skipped."];
      return Promise.resolve({ ...summary(), profile: "generic", works: [{ ...work, kind: "book" }], warnings });
    });
    useShakespeare = vi.fn(() => Promise.resolve(summary()));
  }
  return { Api };
});

interface FakeApi {
  loadText: ReturnType<typeof vi.fn>;
  useShakespeare: ReturnType<typeof vi.fn>;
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

/** A file the user could pick. jsdom's File has no arrayBuffer() (browsers' do), so it reads through Node's Blob. */
function userFile(parts: (string | Uint8Array<ArrayBuffer>)[], name: string): File {
  const f = new File(parts, name);
  Object.defineProperty(f, "arrayBuffer", { value: () => new NodeBlob(parts).arrayBuffer() });
  return f;
}

/** Chooses `files` in the "Open a text…" input. */
async function pick(...files: File[]) {
  const upload = $<HTMLInputElement>("#upload");
  Object.defineProperty(upload, "files", { configurable: true, value: files });
  upload.dispatchEvent(new Event("change"));
  await settle();
}

const status = () => $("#corpus-status");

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
      "813,923 words · 28,107 distinct · 12 works by William Shakespeare (spoken text). Type a word or prefix, or click a branch.",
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

  it("opens a text file, shows what it is as text, and goes back to Shakespeare", async () => {
    await pick();
    expect(api().loadText).not.toHaveBeenCalled();
    const tale = "CHAPTER I.\n\nThe cat sat.";
    await pick(userFile([tale], "tale.txt"));
    // The bytes sent are the file's (compared as text: jsdom's and Node's Uint8Arrays are different classes).
    expect(new TextDecoder().decode(api().loadText.mock.lastCall?.[0])).toBe(tale);
    expect(status().hidden).toBe(false);
    expect(status().textContent).toBe(
      "Exploring “<img src=x onerror=alert(1)> A Tale” by William Shakespeare (tale.txt): 813,923 words, 28,107 distinct. " +
        "1 word was longer than 100 characters and skipped.",
    );
    expect(status().querySelector("img")).toBeNull();
    expect(status().classList.contains("error")).toBe(false);
    expect($("h1").textContent).toBe("Trie Explorer: A Tale");
    expect(document.title).toMatch(/ — Trie Explorer: A Tale$/);
    expect($<HTMLInputElement>("#upload").disabled).toBe(false);
    expect($("#back").hidden).toBe(false);

    $("#back").click();
    await settle();
    expect(api().useShakespeare).toHaveBeenCalledTimes(1);
    expect($("#back").hidden).toBe(true);
    expect(status().hidden).toBe(true);
    expect($("h1").textContent).toBe("Shakespeare Trie Explorer");
  });

  it("refuses a file that isn't plain text, here or in the worker, and stays on the corpus it had", async () => {
    api().loadText.mockClear();
    await pick(userFile(["%PDF-1.7"], "notes.pdf"));
    expect(status().textContent).toBe("notes.pdf was not opened. Only plain text files (.txt) can be opened.");
    expect(status().classList.contains("error")).toBe(true);
    await pick(userFile([new Uint8Array([0x50, 0x4b, 0x03, 0x04, 0x00])], "thesis.txt"));
    expect(status().textContent).toMatch(/^thesis\.txt was not opened\. This file is a ZIP archive/);
    expect(api().loadText).not.toHaveBeenCalled();
    await pick(userFile(["bell\u0001"], "bell.txt"));
    expect(api().loadText).toHaveBeenCalledTimes(1);
    expect(status().textContent).toBe("bell.txt was not opened. Line 1 contains the control character U+0001.");
    expect($("h1").textContent).toBe("Shakespeare Trie Explorer");
    expect($("#back").hidden).toBe(true);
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
