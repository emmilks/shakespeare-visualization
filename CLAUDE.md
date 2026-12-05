# Agent instructions

The project, its decisions and its history are in `claude/plan.md`; read it first.

## Working style

- Before starting a multi-step task, list the commits you plan to make, then work through them in order.
- Commit after each logical step. Do not do all the work and commit once at the end.
- Each commit is one logical change that builds and passes all checks on its own.
- Keep commits under ~300 changed lines, not counting lockfiles and generated files. If a step is bigger, split it.
- Keep refactors, renames, file moves and formatting in separate commits from behavior changes.
- Put tests in the same commit as the code they cover.
- If the pre-commit hook rejects a commit, fix the cause. Run `git reset` to unstage, then stage
  one logical change at a time with `git add <path>`.
- Nothing is pushed unless the user asks.

## Verification

- Run the project's check command before every commit, and fix every failure. One command covers both languages:
  `npm run check` in `web/` (steps 1 and 3 of the change process below, in order; it stops at the first failure).
- A task is not done until the check passes. Never say something works without running it.
- A fresh checkout needs `npm install` and `npm run build:data` (in `web/`) first; it rebuilds `corpus.bin` and
  `src/wasm/`, and downloads the pinned test texts (Iliad, Odyssey, Frankenstein, Hamlet, Sonnets) to `data/raw/`.

## Change process

Every change to the code (Rust, TypeScript, CSS, HTML, configs) goes through these steps before it is done:

1. **Format, lint and fix.** Format the code, then run every linter and fix what it reports:
   - Formatting: `npm run format` formats the code; `npm run fmt` checks it and is the first step of the check.
     `fmt:rust` is `cargo fmt --all --check` (`rustfmt.toml`: 120 columns); `fmt:web` is `prettier --check .` in `web/`
     (`.prettierrc.json`: 120 columns; `.prettierignore` leaves out generated files and `index.html`, whose style
     html-validate checks). If Prettier wraps a function signature over 120 columns, shorten it or mark it
     `// prettier-ignore`: crap4ts needs it on one line (see `crap` below).
   - Rust: `npm run lint:rust` (clippy on the workspace with all targets, plus the `shakespeare-wasm` crate for
     `wasm32-unknown-unknown`; warnings are errors).
   - `npm run lint` runs the web and repo linters:
     - TypeScript, `lint:ts`: ESLint, with the recommended rules everywhere and type-aware `recommendedTypeChecked` for
       `src/` (`web/eslint.config.js`).
     - HTML, `lint:html`: html-validate with `html-validate:recommended` on `index.html` (`web/.htmlvalidate.json`).
     - CSS, `lint:css`: Biome's recommended lint rules on `src/**/*.css`; its formatter is off (`web/biome.json`).
     - Markdown, `lint:md`: markdownlint-cli2 on the repo's own `.md` files, with the default rules and line length 120
       (tables and code blocks exempt) (`.markdownlint-cli2.jsonc` at the repo root).
     - GitHub Actions, `lint:actions`: actionlint on `.github/workflows/` (installed with `winget install
       rhysd.actionlint`; CI installs it with `taiki-e/install-action` and also runs shellcheck on the scripts).
2. **Never change test code to get green.** Tests are `crates/*/tests/`, `#[cfg(test)]` modules, `web/test/`, `web/e2e/`
   and `web/playwright.config.ts`. Fix the app code instead. The only exceptions are a change the user asked for that
   intentionally changes behavior (then update the tests and say so), and regenerating real-corpus snapshots after an
   intended trie-view change (`UPDATE_EXPECT=1 cargo test -p corpus --test real_corpus`, review the diff, say so).
   Adding new tests for code that has none is fine; don't modify existing ones unless strictly necessary.
3. **Run every test suite and the build**, all from `web/`:
   - `npm run test:rust`: `cargo test --workspace` (the corpus crate incl. the real-corpus snapshots on
     `web/public/corpus.bin`, the segmentation fallbacks, the pinned texts (`real_texts.rs`, skipped with a note when a
     file is missing) and the hostile and fuzzed inputs, and the `ingest` unit tests on the small fixture texts) and
     `wasm-pack test --node`.
   - `npm run build:wasm`, so the browser runs the current Rust code.
   - `npm test`: Vitest. The DOM tests (`dashboard`, `trie-chart-render`, `main`, `more-stats`, `worker`, `no-html`)
     run in jsdom with fakes for the API, the WASM module, `ResizeObserver` and the SVG geometry d3 reads; shared
     results live in `web/test/fixtures.ts`. `main.test.ts` loads the real `index.html` markup.
   - `npm run crap`: every function's CRAP score must be below 6 (the scripts pass `--threshold 5.99`: the tools fail
     scores above the threshold).
     `crap:rust` runs the workspace tests under `cargo llvm-cov` and scores them with crap4rs (cognitive complexity,
     where each `?` counts); `crap:ts` runs Vitest with V8 coverage and scores `src/` with crap4ts (cyclomatic
     complexity; anonymous callbacks aren't scored). A fully tested function scores its complexity, so keep functions
     at complexity 5 or less and test them; untested code scores `c² + c`. Don't clutter the code with tiny untested
     helpers: a slightly larger function is fine if it is tested. Write function signatures on one line: crap4ts can't
     match a multi-line signature to its coverage and scores it as untested. Scripts: `web/scripts/crap-rust.mjs`,
     `web/scripts/crap-ts.mjs` (they rewrite the coverage files' absolute Windows paths to the relative ones the tools
     match).
   - `npm run build`: tsc + Vite.
   - `npm run test:e2e`: Playwright tests in the installed Microsoft Edge (`PW_CHANNEL=chrome` for Chrome): the page,
     opening Frankenstein and refusing malicious files, and the Content-Security-Policy. It starts or reuses the dev
     server.
4. **Commit only when everything is clean and green**, with a descriptive message that lists what changed and the checks
   that passed. If anything fails or a warning can't be fixed without touching tests, stop and report it; don't commit.

## Never do these

- Never use `git commit --no-verify` or skip hooks in any other way.
- Never edit lint, compiler or formatter config to make errors go away: `tsconfig.json`,
  `eslint.config.*`, the `[lints]` table in `Cargo.toml`, `clippy.toml`, `rustfmt.toml`,
  or CI config. If you think a rule is wrong, stop and ask.
- Never delete, skip or weaken a test to make it pass (`.skip`, `.only`, `#[ignore]`, loosened
  assertions, removed cases). If a test seems wrong, explain why and ask.
- Never add a dependency without saying why in the commit message. Prefer the standard library
  and dependencies the project already has.
- Never leave placeholder code: `TODO` stubs, `todo!()`, `unimplemented!()`,
  `throw new Error("not implemented")`, or functions that fake a result.

## Opened files are hostile

A user can open any `.txt` file, so every string that comes from a text (titles, section names, speakers, lines,
warnings, the query) is untrusted.

- Show it only as text: `textContent`, d3's `.text()`, or `esc()` from `format.ts` inside HTML strings. `panel()`'s
  subtitle and `innerHTML` take HTML, so escape what goes in. `web/test/no-html.test.ts` must cover any new view that
  builds HTML.
- Never loosen the Content-Security-Policy in `index.html` (no `'unsafe-inline'` or `'unsafe-eval'` for scripts, no
  other origins) to make something work. If a feature seems to need it, stop and ask.
- Keep the checks in all three places (`web/src/upload.ts`, the worker's Zod schemas, `crates/corpus/src/input.rs`);
  new work on a text (a pass, a recursion, a table) must stay bounded by the limits in `input.rs`, and a new limit
  gets a hostile-input test.
- An opened text stays in the page: never send it anywhere, store it, or put it in the URL.

## When you are stuck

If you can't make something type-check, compile or pass tests without breaking a rule above,
stop and report what's blocking you. A clear "I'm stuck on X" is better than a workaround that
hides the problem.

## TypeScript

- Do not use `any`, explicit or implicit. Use `unknown` and narrow it, or define a proper type.
- Do not use `@ts-ignore` or `@ts-nocheck`. Use `@ts-expect-error` only with a comment explaining
  why, and only when there's no typed alternative.
- Do not use non-null assertions (`foo!`). Handle the null or undefined case.
- Avoid `as` casts. Never cast an object literal (`{} as Foo`) or external data (`res.json() as User`).
- Validate data from outside the program (API responses, parsed JSON, env vars, user input)
  with the project's schema library (Zod or similar), and derive the types from the schemas.
- Await or explicitly handle every promise. No floating promises.
- Make switches over unions exhaustive.
- Reuse existing types and helpers. Search the codebase before writing a new utility.

## Rust

- Do not use `.unwrap()` or `panic!` outside tests. Propagate errors with `?`. Use `.expect("reason")`
  only for invariants that truly can't fail, and say why in the message.
- Do not write `unsafe` code. If you think you need it, stop and ask.
- Do not add `#[allow(...)]`. If a lint has to be suppressed, use
  `#[expect(lint_name, reason = "...")]` with a real reason, and mention it in your final report.
- Do not discard a `Result` or a `#[must_use]` value with `let _ =`. Handle it or propagate it.
- Do not add `.clone()`, `Rc<RefCell<_>>`, `Arc<Mutex<_>>` or `'static` bounds just to get past the
  borrow checker. Restructure ownership or borrowing instead, and ask if you're stuck.
- Library code uses typed errors (an enum, e.g. with `thiserror`). `anyhow` and `Box<dyn Error>`
  are only for binaries and tests.
- Prefer `.get()` over indexing when an out-of-bounds index is possible.
- Avoid lossy `as` numeric casts. Use `From`/`TryFrom`.
- Serialize with serde: answers for the browser derive `Serialize` and go through `corpus::json::to_string` (floats
  with `#[serde(serialize_with = "json::num")]`); `corpus.bin` is postcard. Changing a stored record in `binfmt.rs` or
  the variant order of a stored enum changes the format: bump `VERSION` and rebuild with `npm run build:data`.
- `ingest` parses its arguments with bpaf and returns `anyhow::Result` with context. Tests use `tempfile` for
  temporary folders and `expect-test` for snapshots.

## Final report

In addition to what you already report when you finish a task, add this list:

- the commits you made
- any lint suppressions or `@ts-expect-error`/`#[expect]` you added, and why
- any dependencies you added
- anything you were unsure about or left unfinished
