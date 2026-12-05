// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { settle } from "./fixtures";

// The generated WASM bindings: an Explorer whose methods echo their arguments as JSON.
const init = vi.fn(() => Promise.resolve());
class Explorer {
  /** Every explorer made, in order: Shakespeare's first, then the uploads'. */
  static made: Explorer[] = [];
  /** Like `corpus::input`, refuses a text with a NUL byte. */
  static from_text = (bytes: Uint8Array) => {
    if (bytes.includes(0)) throw new Error("Line 1 contains the control character U+0000.");
    return new Explorer(bytes);
  };
  constructor(readonly bytes: Uint8Array) {
    Explorer.made.push(this);
  }
  free = vi.fn();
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

  it("switches to an uploaded text and back to Shakespeare, freeing each replaced upload", async () => {
    Explorer.made = [];
    await startWorker({ ok: true, arrayBuffer: () => Promise.resolve(new ArrayBuffer(4)) });
    await settle();
    posted = [];
    send(1, "load_text", [new Uint8Array([104, 105])]);
    send(2, "load_text", [new Uint8Array([104, 105, 33])]);
    send(3, "stats", ["hi", false]);
    send(4, "load_text", [new Uint8Array([104, 0])]);
    send(5, "summary");
    send(6, "load_text", ["not bytes"]);
    send(7, "load_text", [new Uint8Array(15 * 1024 * 1024 + 1)]);
    send(8, "use_shakespeare");
    send(9, "summary");
    expect(posted).toEqual([
      { id: 1, result: { bytes: 2 } },
      { id: 2, result: { bytes: 3 } },
      { id: 3, result: ["stats", "hi", false] },
      { id: 4, error: "Line 1 contains the control character U+0000." },
      { id: 5, result: { bytes: 3 } },
      { id: 6, error: expect.stringMatching(/^bad request: .*args/s) },
      { id: 7, error: expect.stringMatching(/^bad request: .*over 15 MB/s) },
      { id: 8, result: { bytes: 4 } },
      { id: 9, result: { bytes: 4 } },
    ]);
    const [shakespeare, first, second] = Explorer.made;
    expect(shakespeare.free).not.toHaveBeenCalled();
    expect(first.free).toHaveBeenCalledTimes(1);
    expect(second.free).toHaveBeenCalledTimes(1);
  });

  it("answers an upload sent before the corpus is loaded once it is, in order", async () => {
    vi.resetModules();
    let respond: (r: Partial<Response>) => void = () => {};
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise((r) => (respond = r))),
    );
    await import("../src/worker");
    send(1, "load_text", [new Uint8Array([97])]);
    send(2, "summary");
    respond({ ok: true, arrayBuffer: () => Promise.resolve(new ArrayBuffer(4)) });
    await settle();
    expect(posted.slice(1)).toEqual([
      { id: 1, result: { bytes: 1 } },
      { id: 2, result: { bytes: 1 } },
    ]);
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
