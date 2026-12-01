/// <reference types="vitest/config" />
import { defineConfig } from "vite";

// The WASM module is loaded by a Web Worker; worker output uses ES modules.
export default defineConfig({
  worker: { format: "es" },
  server: { port: 5173 },
  // Unit tests only; the Playwright smoke test lives in e2e/.
  test: { include: ["test/**/*.test.ts"] },
});
