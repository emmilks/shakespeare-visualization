// CRAP analysis of the TypeScript sources: measures coverage of src/ with the Vitest unit
// tests (V8), then scores every function with crap4ts (cyclomatic complexity) and fails when
// one scores 6 or more. Extra arguments are passed on to crap4ts.
//
// Vitest writes absolute source paths (with backslashes on Windows), while crap4ts matches
// them against the files it finds under src/, so the paths are rewritten in between.
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(web, "coverage");
const raw = join(outDir, "coverage-final.json");
const relative = join(outDir, "coverage-relative.json");
// Scores must stay below 6. The tools fail only on scores above the threshold, and they print
// scores to two decimals, so 5.99 lets 5.99 pass and fails 6.00.
const THRESHOLD = "5.99";

/** Runs a package binary; stops this script with its exit code if it fails. */
function run(args) {
  const { status } = spawnSync("npx", args, { cwd: web, stdio: "inherit", shell: process.platform === "win32" });
  if (status !== 0) process.exit(status ?? 1);
}

run([
  "vitest",
  "run",
  "--coverage.enabled",
  "--coverage.provider=v8",
  "--coverage.reporter=json",
  "--coverage.include=src/*.ts",
  `--coverage.reportsDirectory=${outDir}`,
]);

const slash = (p) => p.replaceAll("\\", "/");
const prefix = `${slash(web)}/`;
const rel = (p) => slash(p).replace(prefix, "");
const files = JSON.parse(readFileSync(raw, "utf8"));
const out = Object.fromEntries(Object.entries(files).map(([path, data]) => [rel(path), { ...data, path: rel(path) }]));
writeFileSync(relative, JSON.stringify(out));

// The 10 worst functions by default; pass e.g. `--top 50` to see more.
const view = process.argv.length > 2 ? process.argv.slice(2) : ["--sort", "crap", "--top", "10"];
run(["crap4ts", "--coverage", relative, "--src", "src", "--threshold", THRESHOLD, ...view]);
