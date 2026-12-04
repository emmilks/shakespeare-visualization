// CRAP analysis of the Rust crates: measures line coverage of the whole workspace with
// cargo-llvm-cov, then scores every function with crap4rs (cognitive complexity) and fails
// when one scores 6 or more. Extra arguments are passed on to crap4rs.
//
// cargo-llvm-cov writes absolute source paths (with backslashes on Windows), while crap4rs
// matches them against the relative --src roots, so the paths are rewritten in between.
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const outDir = join(root, "target", "crap");
const raw = join(outDir, "lcov.info");
const relative = join(outDir, "lcov-relative.info");
// Scores must stay below 6. The tools fail only on scores above the threshold, and they print
// scores to two decimals, so 5.99 lets 5.99 pass and fails 6.00.
const THRESHOLD = "5.99";

/** Runs a command from the repo root; stops this script with its exit code if it fails. */
function run(cmd, args) {
  const { status, error } = spawnSync(cmd, args, { cwd: root, stdio: "inherit" });
  if (error) console.error(`${cmd}: ${error.message} (install it with cargo install, see README)`);
  if (status !== 0) process.exit(status ?? 1);
}

mkdirSync(outDir, { recursive: true });
run("cargo", ["llvm-cov", "--workspace", "--lcov", "--output-path", raw]);

const slash = (p) => p.replaceAll("\\", "/");
const prefix = `${slash(root)}/`;
const lcov = readFileSync(raw, "utf8").replace(/^SF:(.*)$/gm, (_, p) => `SF:${slash(p).replace(prefix, "")}`);
writeFileSync(relative, lcov);

const sources = ["crates/corpus/src", "crates/ingest/src", "crates/wasm/src"].flatMap((s) => ["--src", s]);
// Only the failing functions by default (worst first); pass e.g. `--top 20` to see more.
const view = process.argv.length > 2 ? process.argv.slice(2) : ["--only-failing"];
run("crap4rs", ["--coverage", relative, ...sources, "--threshold", THRESHOLD, ...view]);
