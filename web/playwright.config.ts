import { defineConfig } from "@playwright/test";

// Smoke test against the dev server, using the installed Microsoft Edge (no browser
// download). Needs `npm run build:data` first. Set PW_CHANNEL=chrome to use Chrome.
export default defineConfig({
  testDir: "e2e",
  timeout: 30_000,
  use: {
    baseURL: "http://localhost:5173",
    channel: process.env.PW_CHANNEL ?? "msedge",
    viewport: { width: 1400, height: 900 },
  },
  webServer: {
    command: "npm run dev",
    url: "http://localhost:5173",
    reuseExistingServer: true,
    timeout: 60_000,
  },
});
