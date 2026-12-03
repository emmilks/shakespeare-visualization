// Web Worker that owns the WASM `Explorer`. Messages in: {id, method, args};
// messages out: {id, result} or {id, error}, plus one {ready} / {failed} at startup.

import init, { Explorer } from "./wasm/shakespeare_wasm.js";

type Method = "summary" | "complete" | "stats" | "kwic" | "kwic_sample" | "trie_view" | "expand";

export interface Request {
  id: number;
  method: Method;
  args: unknown[];
}

let explorer: Explorer | null = null;
const queue: Request[] = [];

const str = (a: unknown[], i: number) => a[i] as string;
const num = (a: unknown[], i: number) => a[i] as number;
const bool = (a: unknown[], i: number) => a[i] as boolean;

/** Each method's call on the Explorer, from the request's arguments; every method returns JSON text. */
const METHODS: Record<Method, (ex: Explorer, a: unknown[]) => string> = {
  summary: (ex) => ex.summary(),
  complete: (ex, a) => ex.complete(str(a, 0), num(a, 1), bool(a, 2)),
  stats: (ex, a) => ex.stats(str(a, 0), bool(a, 1)),
  kwic: (ex, a) => ex.kwic(str(a, 0), bool(a, 1), num(a, 2), num(a, 3)),
  kwic_sample: (ex, a) => ex.kwic_sample(str(a, 0), bool(a, 1), num(a, 2)),
  trie_view: (ex, a) => ex.trie_view(str(a, 0), bool(a, 1), num(a, 2), num(a, 3), num(a, 4), num(a, 5)),
  expand: (ex, a) => ex.expand(num(a, 0), bool(a, 1), num(a, 2), a[3] as number | null | undefined),
};

/** Calls the Explorer method named in the request. */
function call(ex: Explorer, { method, args }: Request): string {
  return METHODS[method](ex, args);
}

function answer(ex: Explorer, req: Request): void {
  try {
    const result: unknown = JSON.parse(call(ex, req));
    self.postMessage({ id: req.id, result });
  } catch (e) {
    self.postMessage({ id: req.id, error: String(e instanceof Error ? e.message : e) });
  }
}

self.onmessage = (ev: MessageEvent<Request>) => {
  if (explorer) answer(explorer, ev.data);
  else queue.push(ev.data);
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
