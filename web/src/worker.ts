// Web Worker that owns the WASM `Explorer`s: Shakespeare's, loaded at startup, and the one for a text the user
// uploaded, if any. Queries go to the current one. Messages in: {id, method, args}; messages out: {id, result} or
// {id, error}, plus one {ready} / {failed} at startup. Requests are checked against RequestSchema before they reach
// an Explorer; an uploaded text is checked again, and cleaned, in Rust (`corpus::input`).

import { z } from "zod/mini";
import init, { Explorer } from "./wasm/shakespeare_wasm.js";

const id = z.number();
const query = z.string();
const stage = z.boolean();
const size = z.number();

/** Largest upload, as in `corpus::input::MAX_BYTES`. */
const MAX_UPLOAD_BYTES = 15 * 1024 * 1024;
const upload = z.instanceof(Uint8Array).check(z.refine((b) => b.length <= MAX_UPLOAD_BYTES, "the file is over 15 MB"));

/** Each method with the arguments the Explorer takes, in order. */
const RequestSchema = z.discriminatedUnion("method", [
  z.object({ id, method: z.literal("summary"), args: z.tuple([]) }),
  z.object({ id, method: z.literal("complete"), args: z.tuple([query, size, stage]) }),
  z.object({ id, method: z.literal("stats"), args: z.tuple([query, stage]) }),
  z.object({ id, method: z.literal("kwic"), args: z.tuple([query, stage, size, size]) }),
  z.object({ id, method: z.literal("kwic_sample"), args: z.tuple([query, stage, size]) }),
  z.object({ id, method: z.literal("trie_view"), args: z.tuple([query, stage, size, size, size, size]) }),
  z.object({ id, method: z.literal("expand"), args: z.tuple([id, stage, size, z.nullable(id)]) }),
  z.object({ id, method: z.literal("load_text"), args: z.tuple([upload]) }),
  z.object({ id, method: z.literal("use_shakespeare"), args: z.tuple([]) }),
]);
export type Request = z.infer<typeof RequestSchema>;

/** Shakespeare's explorer, and the one queries go to (Shakespeare's or an upload's); null until loaded. */
let explorers: { shakespeare: Explorer; current: Explorer } | null = null;
const queue: Request[] = [];

/** Each method's arguments, keyed by its name. */
type ArgsOf = { [R in Request as R["method"]]: R["args"] };
type Method = keyof ArgsOf;

/** How to call each Explorer method; every method returns JSON text. */
const handlers: { [M in Method]: (ex: Explorer, args: ArgsOf[M]) => string } = {
  summary: (ex) => ex.summary(),
  complete: (ex, args) => ex.complete(...args),
  stats: (ex, args) => ex.stats(...args),
  kwic: (ex, args) => ex.kwic(...args),
  kwic_sample: (ex, args) => ex.kwic_sample(...args),
  trie_view: (ex, args) => ex.trie_view(...args),
  expand: (ex, args) => ex.expand(...args),
  load_text: (_, [bytes]) => switchTo(Explorer.from_text(bytes)),
  use_shakespeare: () => switchTo(null),
};

/** Makes `next` (or, given null, Shakespeare's) the current explorer, frees a replaced upload, and returns the new
 * current corpus's summary. A refused upload throws before anything changes. */
function switchTo(next: Explorer | null): string {
  if (!explorers) throw new Error("the corpus is not loaded yet");
  const { shakespeare, current } = explorers;
  if (current !== shakespeare) current.free();
  explorers.current = next ?? shakespeare;
  return explorers.current.summary();
}

/** Calls the Explorer method named in the request. */
function call<M extends Method>(ex: Explorer, req: { method: M; args: ArgsOf[M] }): string {
  return handlers[req.method](ex, req.args);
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
  else if (explorers) answer(explorers.current, req.data);
  else queue.push(req.data);
};

async function start(): Promise<void> {
  const t0 = performance.now();
  const [, res] = await Promise.all([init(), fetch(new URL("/corpus.bin", self.location.origin))]);
  if (!res.ok) throw new Error(`corpus.bin: HTTP ${res.status}`);
  const bytes = new Uint8Array(await res.arrayBuffer());
  const t1 = performance.now();
  const ex = new Explorer(bytes);
  explorers = { shakespeare: ex, current: ex };
  const t2 = performance.now();
  self.postMessage({
    ready: { fetchMs: Math.round(t1 - t0), indexMs: Math.round(t2 - t1), bytes: bytes.length },
  });
  // In order: a queued upload changes the explorer the requests after it go to.
  for (const req of queue.splice(0)) answer(explorers.current, req);
}

start().catch((e) => {
  const message = String(e instanceof Error ? e.message : e);
  self.postMessage({ failed: message });
  for (const req of queue.splice(0)) self.postMessage({ id: req.id, error: message });
});
