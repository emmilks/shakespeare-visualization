// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { settle } from "./fixtures";

// The generated WASM bindings: an Explorer whose methods echo their arguments as JSON.
const init = vi.fn(() => Promise.resolve());
class Explorer {
  constructor(readonly bytes: Uint8Array) {}
  summary = () => JSON.stringify({ bytes: this.bytes.length });
  complete = (...a: unknown[]) => JSON.stringify(["complete", ...a]);
  stats = (...a: unknown[]) => JSON.stringify(["stats", ...a]);
  kwic = (...a: unknown[]) => JSON.stringify(["kwic", ...a]);
  kwic_sample = (...a: unknown[]) => JSON.stringify(["kwic_sample", ...a]);
  trie_view = (...a: unknown[]) => JSON.stringify(["trie_view", ...a]);
  expand = () => {
    throw new Error("no trie node 99");
  };
}
vi.mock("../src/wasm/shakespeare_wasm.js", () => ({ default: init, Explorer }));

let posted: unknown[] = [];
const send = (id: number, method: string, args: unknown[] = []) =>
  (self.onmessage as (ev: MessageEvent) => void)({ data: { id, method, args } } as MessageEvent);

/** Loads a fresh copy of the worker module with `fetch` answering `response`. */
async function startWorker(response: Partial<Response>) {
  vi.resetModules();
  vi.stubGlobal(
    "fetch",
    vi.fn(() => Promise.resolve(response)),
  );
  await import("../src/worker");
}

beforeEach(() => {
  posted = [];
  self.postMessage = ((m: unknown) => void posted.push(m)) as typeof self.postMessage;
});
afterEach(() => vi.unstubAllGlobals());

describe("worker", () => {
  it("queues requests until the corpus is loaded, then answers every method", async () => {
    await startWorker({ ok: true, arrayBuffer: () => Promise.resolve(new ArrayBuffer(4)) });
    send(1, "summary");
    await settle();
    expect(posted[0]).toMatchObject({ ready: { bytes: 4 } });
    expect(posted[1]).toEqual({ id: 1, result: { bytes: 4 } });

    posted = [];
    send(2, "complete", ["lo", 8, false]);
    send(3, "stats", ["love", true]);
    send(4, "kwic", ["love", false, 0, 20]);
    send(5, "kwic_sample", ["love", false, 5]);
    send(6, "trie_view", ["love", false, 0, 0, 0, 0]);
    send(7, "expand", [99, false, 10, null]);
    expect(posted).toEqual([
      { id: 2, result: ["complete", "lo", 8, false] },
      { id: 3, result: ["stats", "love", true] },
      { id: 4, result: ["kwic", "love", false, 0, 20] },
      { id: 5, result: ["kwic_sample", "love", false, 5] },
      { id: 6, result: ["trie_view", "love", false, 0, 0, 0, 0] },
      { id: 7, error: "no trie node 99" },
    ]);
  });

  it("answers a request with wrong arguments with an error, and logs one without an id", async () => {
    await startWorker({ ok: true, arrayBuffer: () => Promise.resolve(new ArrayBuffer(4)) });
    await settle();
    posted = [];
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    send(1, "stats", [42, true]);
    send(2, "drop_tables");
    (self.onmessage as (ev: MessageEvent) => void)({ data: "hello" } as MessageEvent);
    expect(posted).toEqual([
      { id: 1, error: expect.stringMatching(/^bad request: .*args/s) },
      { id: 2, error: expect.stringMatching(/^bad request: .*method/s) },
    ]);
    expect(log).toHaveBeenCalledWith("unreadable request", "hello");
    log.mockRestore();
  });

  it("reports a failed load, also to the requests waiting for it", async () => {
    vi.resetModules();
    let respond: (r: Partial<Response>) => void = () => {};
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise((r) => (respond = r))),
    );
    await import("../src/worker");
    send(1, "summary");
    respond({ ok: false, status: 404 });
    await settle();
    expect(posted).toEqual([{ failed: "corpus.bin: HTTP 404" }, { id: 1, error: "corpus.bin: HTTP 404" }]);
  });

  it("reports failures that aren't Errors as text", async () => {
    vi.resetModules();
    vi.stubGlobal(
      "fetch",
      vi.fn(() => Promise.reject("offline")),
    );
    await import("../src/worker");
    await settle();
    expect(posted).toEqual([{ failed: "offline" }]);
  });
});
