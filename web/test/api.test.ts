import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Api } from "../src/api";

/** Stands in for the WASM worker: records what it is sent; tests answer through `reply`. */
class FakeWorker {
  static last: FakeWorker;
  sent: { id: number; method: string; args: unknown[] }[] = [];
  onmessage: ((ev: { data: unknown }) => void) | null = null;
  onerror: ((ev: { message: string }) => void) | null = null;
  constructor() {
    FakeWorker.last = this;
  }
  postMessage(m: { id: number; method: string; args: unknown[] }) {
    this.sent.push(m);
  }
  reply(data: unknown) {
    this.onmessage!({ data });
  }
}

beforeEach(() => vi.stubGlobal("Worker", FakeWorker));
afterEach(() => vi.unstubAllGlobals());

describe("Api", () => {
  it("resolves ready once the worker has loaded the corpus", async () => {
    const api = new Api();
    FakeWorker.last.reply({ ready: { fetchMs: 1, indexMs: 2, bytes: 3 } });
    await expect(api.ready).resolves.toEqual({ fetchMs: 1, indexMs: 2, bytes: 3 });
  });

  it("rejects ready when loading fails or the worker can't start", async () => {
    const failed = new Api();
    FakeWorker.last.reply({ failed: "corpus.bin: HTTP 404" });
    await expect(failed.ready).rejects.toThrow("corpus.bin: HTTP 404");
    const broken = new Api();
    FakeWorker.last.onerror!({ message: "" });
    await expect(broken.ready).rejects.toThrow("worker failed to start");
  });

  it("sends each call with an id and settles it with the matching answer", async () => {
    const api = new Api();
    const w = FakeWorker.last;
    const stats = api.stats("love", true);
    const kwic = api.kwic("love");
    expect(w.sent).toEqual([
      { id: 1, method: "stats", args: ["love", true] },
      { id: 2, method: "kwic", args: ["love", false, 0, 25] },
    ]);
    w.reply({ id: 2, error: "boom" });
    w.reply({ id: 1, result: { found: true } });
    w.reply({ id: 99, result: "nobody asked" });
    await expect(stats).resolves.toEqual({ found: true });
    await expect(kwic).rejects.toThrow("boom");
  });

  it("passes every method's arguments, with defaults", () => {
    const api = new Api();
    void api.summary();
    void api.complete("lo");
    void api.kwicSample("love");
    void api.trieView("love", false, { depth: 2 });
    void api.expand(7);
    void api.expand(7, true, 5, 3);
    expect(FakeWorker.last.sent.map((m) => [m.method, m.args])).toEqual([
      ["summary", []],
      ["complete", ["lo", 10, false]],
      ["kwic_sample", ["love", false, 5]],
      ["trie_view", ["love", false, 0, 2, 0, 0]],
      ["expand", [7, false, 10, null]],
      ["expand", [7, true, 5, 3]],
    ]);
  });
});
