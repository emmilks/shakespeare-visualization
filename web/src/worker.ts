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

function answer(req: Request): void {
  try {
    const ex = explorer!;
    const fn = ex[req.method] as (...a: unknown[]) => string;
    const json = fn.apply(ex, req.args);
    self.postMessage({ id: req.id, result: JSON.parse(json) });
  } catch (e) {
    self.postMessage({ id: req.id, error: String(e instanceof Error ? e.message : e) });
  }
}

self.onmessage = (ev: MessageEvent<Request>) => {
  if (explorer) answer(ev.data);
  else queue.push(ev.data);
};

async function start(): Promise<void> {
  const t0 = performance.now();
  const [, res] = await Promise.all([init(), fetch(new URL("/corpus.bin", self.location.origin))]);
  if (!res.ok) throw new Error(`corpus.bin: HTTP ${res.status}`);
  const bytes = new Uint8Array(await res.arrayBuffer());
  const t1 = performance.now();
  explorer = new Explorer(bytes);
  const t2 = performance.now();
  self.postMessage({
    ready: { fetchMs: Math.round(t1 - t0), indexMs: Math.round(t2 - t1), bytes: bytes.length },
  });
  for (const req of queue.splice(0)) answer(req);
}

start().catch((e) => {
  const message = String(e instanceof Error ? e.message : e);
  self.postMessage({ failed: message });
  for (const req of queue.splice(0)) self.postMessage({ id: req.id, error: message });
});
