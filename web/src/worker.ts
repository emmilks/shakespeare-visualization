// Web Worker that owns the WASM `Explorer`. Messages in: {id, method, args};
// messages out: {id, result} or {id, error}, plus one {ready} / {failed} at startup.
// Requests are checked against RequestSchema before they reach the Explorer.

import { z } from "zod/mini";
import init, { Explorer } from "./wasm/shakespeare_wasm.js";

const id = z.number();
const query = z.string();
const stage = z.boolean();
const size = z.number();

/** Each method with the arguments the Explorer takes, in order. */
const RequestSchema = z.discriminatedUnion("method", [
  z.object({ id, method: z.literal("summary"), args: z.tuple([]) }),
  z.object({ id, method: z.literal("complete"), args: z.tuple([query, size, stage]) }),
  z.object({ id, method: z.literal("stats"), args: z.tuple([query, stage]) }),
  z.object({ id, method: z.literal("kwic"), args: z.tuple([query, stage, size, size]) }),
  z.object({ id, method: z.literal("kwic_sample"), args: z.tuple([query, stage, size]) }),
  z.object({ id, method: z.literal("trie_view"), args: z.tuple([query, stage, size, size, size, size]) }),
  z.object({ id, method: z.literal("expand"), args: z.tuple([id, stage, size, z.nullable(id)]) }),
]);
export type Request = z.infer<typeof RequestSchema>;

let explorer: Explorer | null = null;
const queue: Request[] = [];

/** Calls the Explorer method named in the request; every method returns JSON text. */
function call(ex: Explorer, req: Request): string {
  switch (req.method) {
    case "summary":
      return ex.summary();
    case "complete":
      return ex.complete(...req.args);
    case "stats":
      return ex.stats(...req.args);
    case "kwic":
      return ex.kwic(...req.args);
    case "kwic_sample":
      return ex.kwic_sample(...req.args);
    case "trie_view":
      return ex.trie_view(...req.args);
    case "expand":
      return ex.expand(...req.args);
  }
}

function answer(ex: Explorer, req: Request): void {
  try {
    const result: unknown = JSON.parse(call(ex, req));
    self.postMessage({ id: req.id, result });
  } catch (e) {
    self.postMessage({ id: req.id, error: String(e instanceof Error ? e.message : e) });
  }
}

/** Answers a request that doesn't match RequestSchema with an error, if it has an id to answer to. */
function reject(data: unknown, error: z.core.$ZodError): void {
  const withId = z.object({ id }).safeParse(data);
  if (withId.success) self.postMessage({ id: withId.data.id, error: `bad request: ${z.prettifyError(error)}` });
  else console.error("unreadable request", data);
}

self.onmessage = (ev: MessageEvent<unknown>) => {
  const req = RequestSchema.safeParse(ev.data);
  if (!req.success) reject(ev.data, req.error);
  else if (explorer) answer(explorer, req.data);
  else queue.push(req.data);
};

async function start(): Promise<void> {
  const t0 = performance.now();
  const [, res] = await Promise.all([init(), fetch(new URL("/corpus.bin", self.location.origin))]);
  if (!res.ok) throw new Error(`corpus.bin: HTTP ${res.status}`);
  const bytes = new Uint8Array(await res.arrayBuffer());
  const t1 = performance.now();
  const ex = new Explorer(bytes);
  explorer = ex;
  const t2 = performance.now();
  self.postMessage({
    ready: { fetchMs: Math.round(t1 - t0), indexMs: Math.round(t2 - t1), bytes: bytes.length },
  });
  for (const req of queue.splice(0)) answer(ex, req);
}

start().catch((e) => {
  const message = String(e instanceof Error ? e.message : e);
  self.postMessage({ failed: message });
  for (const req of queue.splice(0)) self.postMessage({ id: req.id, error: message });
});
