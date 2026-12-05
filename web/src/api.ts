// Promise-based client for the WASM worker. Everything the worker sends is checked
// against the Zod schemas in types.ts before it reaches the page.

import { z } from "zod/mini";
import {
  CompletionsSchema,
  ExpandSchema,
  KwicOrNotFoundSchema,
  StatsOrNotFoundSchema,
  SummarySchema,
  TrieViewSchema,
  type Completion,
  type Kwic,
  type NotFound,
  type Stats,
  type Summary,
  type TrieNode,
  type TrieView,
  type TrieViewOptions,
} from "./types";

const LoadInfoSchema = z.object({
  /** Fetching corpus.bin and instantiating the WASM module, in parallel. */
  fetchMs: z.number(),
  /** Decoding corpus.bin and rebuilding the index. */
  indexMs: z.number(),
  bytes: z.number(),
});
export type LoadInfo = z.infer<typeof LoadInfoSchema>;

/** Messages from the worker (see worker.ts). `error` comes before `result`, whose `unknown` also matches a missing key. */
const WorkerMessageSchema = z.union([
  z.object({ ready: LoadInfoSchema }),
  z.object({ failed: z.string() }),
  z.object({ id: z.number(), error: z.string() }),
  z.object({ id: z.number(), result: z.unknown() }),
]);

/** A schema the worker's answer must match. */
type Schema<T> = z.ZodMiniType<T>;

type Pending = { resolve: (v: unknown) => void; reject: (e: Error) => void };

export class Api {
  private worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
  private pending = new Map<number, Pending>();
  private nextId = 1;
  /** Resolves once the corpus is indexed and queries can run. */
  readonly ready: Promise<LoadInfo>;

  constructor() {
    this.ready = new Promise((resolve, reject) => {
      this.worker.onmessage = (ev: MessageEvent<unknown>) => {
        const parsed = WorkerMessageSchema.safeParse(ev.data);
        if (!parsed.success) return console.error("unexpected message from the worker", ev.data);
        const d = parsed.data;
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

  /** Sends one call; the answer must match `schema`, or the promise rejects with the mismatch. */
  private call<T>(schema: Schema<T>, method: string, ...args: unknown[]): Promise<T> {
    return this.send(schema, method, args, []);
  }

  /** Posts `{id, method, args}`, handing the `transfer` buffers to the worker instead of copying them. */
  private async send<T>(schema: Schema<T>, method: string, args: unknown[], transfer: Transferable[]): Promise<T> {
    const id = this.nextId++;
    const result = await new Promise<unknown>((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.worker.postMessage({ id, method, args }, transfer);
    });
    return schema.parse(result);
  }

  /** Replaces the corpus with an uploaded text (its bytes; their buffer moves to the worker and is empty here
   * afterwards). Rejects with a message for the user if the text is refused; the corpus is then unchanged. */
  loadText(bytes: Uint8Array<ArrayBuffer>): Promise<Summary> {
    return this.send(SummarySchema, "load_text", [bytes], [bytes.buffer]);
  }

  /** Goes back to Shakespeare's corpus, dropping an uploaded text. */
  useShakespeare(): Promise<Summary> {
    return this.call(SummarySchema, "use_shakespeare");
  }

  summary(): Promise<Summary> {
    return this.call(SummarySchema, "summary");
  }

  complete(prefix: string, limit = 10, includeStage = false): Promise<Completion[]> {
    return this.call(CompletionsSchema, "complete", prefix, limit, includeStage);
  }

  stats(query: string, includeStage = false): Promise<Stats | NotFound> {
    return this.call(StatsOrNotFoundSchema, "stats", query, includeStage);
  }

  kwic(query: string, includeStage = false, offset = 0, limit = 25): Promise<Kwic | NotFound> {
    return this.call(KwicOrNotFoundSchema, "kwic", query, includeStage, offset, limit);
  }

  /** `n` lines spread through the corpus, one per work where possible. */
  kwicSample(query: string, includeStage = false, n = 5): Promise<Kwic | NotFound> {
    return this.call(KwicOrNotFoundSchema, "kwic_sample", query, includeStage, n);
  }

  /** Options left out (or 0) use the Rust defaults. */
  trieView(query: string, includeStage = false, o: TrieViewOptions = {}): Promise<TrieView> {
    const sizes = [o.siblings, o.depth, o.children, o.maxNodes].map((v) => v ?? 0);
    return this.call(TrieViewSchema, "trie_view", query, includeStage, ...sizes);
  }

  /** The next level under a "+N more" stub; pass the view's target id to keep focus consistent. */
  async expand(nodeId: number, includeStage = false, limit = 10, target?: number): Promise<TrieNode> {
    const answer = await this.call(ExpandSchema, "expand", nodeId, includeStage, limit, target ?? null);
    if ("error" in answer) throw new Error(answer.error);
    return answer;
  }
}
