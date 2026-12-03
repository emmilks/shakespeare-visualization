// Promise-based client for the WASM worker.

import type {
  Completion,
  Kwic,
  NotFound,
  Stats,
  Summary,
  TrieNode,
  TrieView,
  TrieViewOptions,
} from "./types";

export interface LoadInfo {
  /** Fetching corpus.bin and instantiating the WASM module, in parallel. */
  fetchMs: number;
  /** Decoding corpus.bin and rebuilding the index. */
  indexMs: number;
  bytes: number;
}

type Pending = { resolve: (v: unknown) => void; reject: (e: Error) => void };

/** Messages from the worker (see worker.ts). */
type WorkerMessage =
  | { ready: LoadInfo }
  | { failed: string }
  | { id: number; result: unknown }
  | { id: number; error: string };

export class Api {
  private worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
  private pending = new Map<number, Pending>();
  private nextId = 1;
  /** Resolves once the corpus is indexed and queries can run. */
  readonly ready: Promise<LoadInfo>;

  constructor() {
    this.ready = new Promise((resolve, reject) => {
      this.worker.onmessage = (ev: MessageEvent<WorkerMessage>) => {
        const d = ev.data;
        if ("ready" in d) return resolve(d.ready);
        if ("failed" in d) return reject(new Error(d.failed));
        const p = this.pending.get(d.id);
        if (!p) return;
        this.pending.delete(d.id);
        if ("error" in d) p.reject(new Error(d.error));
        else p.resolve(d.result);
      };
      this.worker.onerror = (ev) => reject(new Error(ev.message || "worker failed to start"));
    });
  }

  private call<T>(method: string, ...args: unknown[]): Promise<T> {
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
      this.worker.postMessage({ id, method, args });
    });
  }

  summary(): Promise<Summary> {
    return this.call("summary");
  }

  complete(prefix: string, limit = 10, includeStage = false): Promise<Completion[]> {
    return this.call("complete", prefix, limit, includeStage);
  }

  stats(query: string, includeStage = false): Promise<Stats | NotFound> {
    return this.call("stats", query, includeStage);
  }

  kwic(query: string, includeStage = false, offset = 0, limit = 25): Promise<Kwic | NotFound> {
    return this.call("kwic", query, includeStage, offset, limit);
  }

  /** `n` lines spread through the corpus, one per work where possible. */
  kwicSample(query: string, includeStage = false, n = 5): Promise<Kwic | NotFound> {
    return this.call("kwic_sample", query, includeStage, n);
  }

  /** Options left out (or 0) use the Rust defaults. */
  trieView(query: string, includeStage = false, o: TrieViewOptions = {}): Promise<TrieView> {
    const sizes = [o.siblings, o.depth, o.children, o.maxNodes].map((v) => v ?? 0);
    return this.call("trie_view", query, includeStage, ...sizes);
  }

  /** The next level under a "+N more" stub; pass the view's target id to keep focus consistent. */
  expand(nodeId: number, includeStage = false, limit = 10, target?: number): Promise<TrieNode> {
    return this.call("expand", nodeId, includeStage, limit, target ?? null);
  }
}
