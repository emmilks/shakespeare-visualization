# Shakespeare Trie Explorer — Implementation Plan

## Handoff: where to pick up

**Phases 1–8 are done.** Phase 8 (2026-12-01) replaced the crowded Phase 6 dashboard with one summary line, "Often near"
chips, five sample lines, the top 10 works and a closed "More statistics" area (see the Phase 8 section). On
2026-12-02 CRAP analysis joined the change process and CI: first with a limit of 15 (by refactoring alone), then 8 or
less, reached by adding unit tests for the code no test reached (the `ingest` CLI, the page, dashboard, chart drawing,
worker and API client) and folding the tiny helpers of the first round back into normal-sized functions. What remains
is in "Later": switching to the modern edition before publishing, a deploy job (and maybe a bundle-size check) when
going public, optional speaker-name mapping and gzipped `corpus.bin`, and the "maybe never" idea of generalizing to
other texts.

### Change process (required for every code change, agreed 2026-12-01)

Every change to the code (Rust, TypeScript, CSS, HTML, configs) goes through these steps before it is done:

1. **Lint and fix.** Run every linter and fix what they report:
   - Rust: `npm run lint:rust` (clippy on the workspace with all targets, plus the `shakespeare-wasm` crate for
     `wasm32-unknown-unknown`; warnings are errors).
   - `npm run lint` runs the four web linters:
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
   intended trie-view change (`UPDATE_SNAPSHOTS=1`, review the diff, say so). Adding new tests for code that has none
   is fine (agreed 2026-12-02); don't modify existing ones unless strictly necessary.
3. **Run every test suite and the build**, all from `web/`:
   - `npm run test:rust`: `cargo test --workspace` (102 tests: the corpus crate incl. the real-corpus snapshots on
     `web/public/corpus.bin` and the segmentation fallbacks, and 21 `ingest` unit tests on the small fixture texts) and
     `wasm-pack test --node` (6 tests).
   - `npm run build:wasm`, so the browser runs the current Rust code.
   - `npm test`: 68 Vitest tests. The DOM ones (`dashboard`, `trie-chart-render`, `main`, `more-stats`, `worker`) run
     in jsdom with fakes for the API, the WASM module, `ResizeObserver` and the SVG geometry d3 reads; shared results
     live in `web/test/fixtures.ts`. `main.test.ts` loads the real `index.html` markup.
   - `npm run crap` (added 2026-12-02): every function's CRAP score must be 8 or less (the tools fail scores above the
     threshold). `crap:rust` runs the workspace tests under `cargo llvm-cov` and scores them with crap4rs (cognitive
     complexity, where each `?` counts); `crap:ts` runs Vitest with V8 coverage and scores `src/` with crap4ts
     (cyclomatic complexity; anonymous callbacks aren't scored). A fully tested function scores its complexity, so keep
     functions at complexity 8 or less and test them; untested code scores `c² + c`. Write function signatures on one
     line: crap4ts can't match a multi-line signature to its coverage and scores it as untested. Scripts:
     `web/scripts/crap-rust.mjs`, `web/scripts/crap-ts.mjs` (they rewrite the coverage files' absolute Windows paths to
     the relative ones the tools match).
   - `npm run build`: tsc + Vite.
   - `npm run test:e2e`: 2 Playwright smoke tests in the installed Microsoft Edge (`PW_CHANNEL=chrome` for Chrome); it
     starts or reuses the dev server.
4. **Commit only when everything is clean and green**, with a descriptive message that lists what changed and the checks
   that passed. If anything fails or a warning can't be fixed without touching tests, stop and report it; don't commit.
5. **Keep commits small** (agreed 2026-12-02):
   - Commit as you go, after each logical step; don't do all the work and commit at the end.
   - Before starting a multi-part task, list the commits you plan to make.
   - Each commit is one logical change that builds and passes the checks above on its own.
   - Aim for under ~300 changed lines per commit (excluding lockfiles and generated files); break bigger steps down.
   - Keep refactors, renames, moves and formatting in separate commits from behavior changes.
   - Put tests in the same commit as the code they cover.
   - Never use `git commit --no-verify`.

`npm run check` (in `web/`) runs steps 1 and 3 in order and stops at the first failure. Update the test counts above
when tests are added. A fresh checkout needs `npm install` and `npm run build:data` first (rebuilds `corpus.bin` and
`src/wasm/`).

### CI (GitHub Actions)

`.github/workflows/ci.yml` runs the same checks on every pull request to `main`, on every push to `main` (merges
included) and by hand (`workflow_dispatch`). Jobs run in parallel:

- **lint** (Ubuntu): clippy (native and wasm32), then `npm run build:wasm` (type-aware ESLint needs the generated
  bindings), then `npm run lint` (ESLint, html-validate, Biome, markdownlint, actionlint). No corpus needed.
- **test** (Ubuntu and Windows): downloads the 1994 MIT text, checks its SHA-256 (cached by hash), builds `corpus.bin`
  with `ingest -- --input data/raw/pg100.txt --no-dump`, then runs `test:rust` (cargo + wasm-pack), `build:wasm`,
  Vitest, the CRAP analysis (Ubuntu only; cargo-llvm-cov and crap4rs 0.6.2 via `taiki-e/install-action`; it needs
  `corpus.bin` because the real-corpus tests count toward Rust coverage), `npm run build` and Playwright (Chrome on
  Ubuntu, Edge on Windows like the dev machine). The Playwright report is uploaded as an artifact when a test job
  fails. `fail-fast` is off, so one OS failing doesn't hide the other.

`.github/workflows/audit.yml` reports security advisories (`npm audit` on `web/package-lock.json`, `cargo audit` on
`Cargo.lock`) on pull requests, pushes to `main`, weekly (Mondays) and by hand. It never fails: findings become
warnings and go into the job summary. Don't make it a required check. (At the time of writing npm audit reports two
moderate advisories in dev-only lint tooling: `glob` and `katex` via markdownlint.)

`.github/dependabot.yml` opens weekly update PRs for npm (`/web`), Cargo and the GitHub Actions versions, with minor
and patch updates grouped per ecosystem. Each PR runs CI, so updates only land green.

`rust-toolchain.toml` pins Rust (1.100.0, with clippy, rustfmt, llvm-tools-preview and the wasm32 target) locally and
in CI, so a new Rust release can't change clippy's verdict unannounced. Bump it on purpose and fix any new warnings in
the same change.

Notes:

- The tests are pinned to the 1994 edition. `ingest` would try gutenberg.org first and get the modern edition, so CI
  downloads `CORPUS_URL` and checks `CORPUS_SHA256` (both in `ci.yml`'s `env`). When switching editions, update
  both together with the snapshots and the smoke test's numbers.
- Runs are cancelled when a newer commit is pushed to the same branch or PR; the workflows only have read access.
- **Branch protection** (the user will set it up with the GitHub repo): require the `lint` and both `test` checks on
  `main`; not the audit jobs.
- Not verified yet: the repo has no GitHub remote, so the workflows have not run. Check the first run, especially
  Playwright with Chrome on Ubuntu (not tried locally) and shellcheck's verdict on the scripts (no shellcheck locally).

Things to know:

- **Snapshots** (`crates/corpus/tests/snapshots/*.txt`: love, self-, exeunt with and without stage text) depend on the
  edition and on `view.rs`. After an intended change, run `UPDATE_SNAPSHOTS=1 cargo test -p corpus --test real_corpus`
  and review the diff. The real-corpus tests print "skipped" and pass when `corpus.bin` is missing.
- **Bundle**: the page (trie + dashboard, plain HTML) is 91 KB of JS (33 KB gzipped); Observable Plot lives only in the
  `more-stats` chunk (244 KB, 83 KB gzipped), loaded the first time "More statistics" is opened (its open state is
  remembered for the session in `sessionStorage`); the `.wasm` is 234 KB (106 KB gzipped). Switching to modular d3
  imports was not done: d3 is already tree-shaken (`sideEffects: false`) and most of the weight is Plot itself.
- **Accessibility**: "Trie as text" in the legend row (`describeView` in `trie-chart.ts`; it is also the SVG's
  `aria-describedby`): path, word count, top continuations, nearest neighboring branches. Trie nodes are in pre-order in
  the DOM, so Tab follows the tree. The position chart has a "Show as table" view (`table()` in `widgets.ts`); the works
  list is plain HTML with visible names and values, which covers the light-mode contrast warning for the genre colors. A
  `forced-colors` block maps the tokens to system colors. **Not verified**: forced-colors mode itself (the browser tools
  here cannot emulate it); check it on Windows with a contrast theme.
- **Trie polish done**: radial levels are pushed out by one 60 px ring so the first levels have more room; in horizontal
  mode the letters of open nodes sit above-left of the node, off the incoming link.
- **Shared formatting** lives in `web/src/format.ts` (`fmt`, `plural`, `esc`, `place`, `clip`…).
- The repo is under git (branch `main`, no remote yet). `.gitignore` covers generated files, `node_modules`, build
  output and Playwright output.

## Status

- Phases 1–7 done. Verified on the real text (1994 edition from MIT): 38 works, 0 warnings, ~814k counted words.
  `corpus.bin` is 8.6 MB; reloading it and rebuilding the index takes ≈ 0.2 s natively and ≈ 0.3 s in the browser (WASM,
  in a worker); `.wasm` is 234 KB. 66 tests.
- Phase 5: the trie view works in both layouts, with search, autocomplete, the stage toggle, "+N" expansion and URL
  state; production build 70 KB JS (25 KB gzipped) + 234 KB WASM (106 KB gzipped).
- Phase 6: the dashboard (tiles, five Plot charts, three bar lists, paged concordance) sits beside the trie on wide
  screens and below it on narrow ones; JS bundle 333 KB (113 KB gzipped).
- Phase 7: 73 Rust tests (incl. real-corpus snapshots), 5 WASM tests, 15 Vitest tests, 2 Playwright smoke tests;
  dashboard lazy-loaded (first-load JS 84 KB); trie text version, chart tables, forced-colors styles; radial spacing and
  label placement fixed.
- Phase 8: streamlined dashboard; new `kwic_sample` (lines spread over different works); concordance lines now start and
  end with the speech itself (no inline speaker names or trailing "Exit."). With the later trie fixes: 75 Rust, 6 WASM,
  30 Vitest, 2 Playwright tests.
- CRAP (2026-12-02): every function scores 8 or less; 102 Rust (incl. 21 for `ingest`), 6 WASM, 68 Vitest, 2
  Playwright tests.
- Next: see "Later" (modern edition before publishing, deploy job when going public).

## Decisions so far

| Topic | Decision |
| --- | --- |
| "Surrounding words" | Words that share a common prefix with the search word (trie neighbors) |
| Runtime | Rust compiled to **WASM**, runs in the browser; no server |
| Speaker names / stage directions | Excluded from counts by default; a UI toggle adds them back |
| Never counted | Titles, years, bylines, act/scene headings and locations, sonnet numbers, capitalized dedications and song titles, play contents and Dramatis Personæ, the 1994 copyright notices |
| Songs in plays | Counted as spoken text |
| Hyphenated words | Kept whole (`self-love`, `by-and-by`); `--` and dashes split words; the 1994 edition's single-hyphen dashes (`pity-they`) split too |
| Search input | A counted word → word stats; otherwise a prefix → stats over all words under it; otherwise "did you mean" (edit distance, adjacent swaps count as one edit) plus a note when the word only occurs in stage text |
| Hosting | Local only for now; deployment later (static files) |
| Frontend | Vanilla TypeScript + Vite + D3 (+ Observable Plot) |
| Dashboard (Phase 8) | Answers "how common, what does it travel with, show me the lines, where is it used". Visible: summary line, "Often near" chips, sample lines, top-10 works. Everything else in one closed "More statistics" area. The CLI keeps reporting every statistic |
| Trie layout | Horizontal (default) and radial, with a toggle |
| Source text | gutenberg.org first, the MIT OpenCourseWare copy (1994 edition) as fallback; currently the **MIT copy** |
| Editions | Both supported. The 1994 edition has 38 works (no Pericles, Two Noble Kinsmen, Venus and Adonis, Lucrece, Passionate Pilgrim, Phoenix and the Turtle) and allows personal, non-commercial use only → **switch to the modern edition before publishing** (`cargo run -p ingest -- --refresh`) |
| Speaker names | Kept as the edition writes them (the 1994 edition abbreviates some: `Ham`, `Rom`, `Jul`); mapping them to full names is an optional follow-up |
| Serialization | **Hand-rolled `corpus.bin`** (varints; no serde) and a tiny JSON writer, so the `corpus` crate has zero dependencies and the WASM stays small |
| WASM boundary | Query functions return **JSON strings** (parsed with `JSON.parse`), not serde-wasm-bindgen objects |
| Dev machine | Windows; Rust, wasm-pack and Node.js installed |

## Architecture

1. **`corpus` crate** (pure Rust, no IO, no dependencies): segmentation, tokenizer, `corpus.bin` format, index, trie,
   stats, JSON.
2. **`ingest` CLI**: downloads the text once; segments it; writes the debug dump and `web/public/corpus.bin`. `stats
   WORD` and `complete PREFIX` read that same file.
3. **`wasm` crate**: a `wasm-bindgen` wrapper around `corpus` (`Explorer`), loaded in a Web Worker.
4. **`web`** (Vite + TypeScript): WASM in a Web Worker; D3 for the trie, Observable Plot for the charts.

### Repo layout

```text
crates/corpus/src   segment.rs tokenize.rs works.rs normalize.rs corpus.rs
                    binfmt.rs index.rs trie.rs stats.rs json.rs view.rs
crates/corpus/tests segment_fixture.rs (modern) segment_1994.rs index_stats.rs + fixtures
crates/ingest/src   main.rs download.rs report.rs stats_cmd.rs   (examples/hyphens.rs)
crates/wasm/src     lib.rs (Explorer: JSON-string exports)
web/src             main.ts state.ts format.ts summary-line.ts trie-chart.ts dashboard.ts more-stats.ts widgets.ts
                    worker.ts api.ts types.ts style.css; wasm/ generated
web/test, web/e2e    Vitest unit tests, Playwright smoke test
crates/corpus/tests/snapshots  trie-view snapshots (real corpus)
web/public          corpus.bin generated
data/raw, data/debug  git-ignored
claude/plan.md      this file
```

## Phase 1 — Segmentation (done)

- The edition is detected automatically, and the 1994 copyright notices are blanked out.
- Works are located by the table of contents, then by year/title/byline, then by capitalized titles.
- Each play's layout is detected separately, because the 1994 indentation varies from play to play.
- Headings: centered ones and the `ACT Il.` typo included. Scene locations are headings too.
- Stage directions in every form: paragraphs, Exit/Exeunt lines, deeply indented lines worded like directions,
  right-aligned tails, brackets, and `[A dance] Exeunt`.
- An unnamed prologue or epilogue speech is credited to the role.
- About 52 lines are left with no speaker.

## Phase 2 — Tokenizer (done)

- Lowercase; curly apostrophes become straight.
- Rules for elisions and for hyphens versus dashes.
- `tokenize_spans` gives byte ranges, used for highlighting.

## Phase 3 — Index, trie, stats (done)

- **`corpus.bin`** holds, in order:
  - a magic string and version number, then the edition
  - the source lines, joined
  - works and speakers
  - chunks: work, act, scene, speaker, kind, line delta, start, length, token count
  - the vocabulary and the tokens (varints)

  Loading re-tokenizes every chunk to check that the file matches the tokenizer. The file is 8.6 MB for the 1994 text,
  about 5 MB of which is the source lines.
- **`Index`**, rebuilt on load:
  - counts and totals for each mode, and competition ranks
  - sorted counts, for the Zipf curve
  - postings (only kinds that can be counted)
  - token ranges and totals per work, genre totals, and spoken words per speaker
  - the trie
- **`Trie`**: a node arena with children sorted by character, and `count` / `subtree_count` / `subtree_words` for each
  mode. Functions: `find`, `path`, `prefix_of`, `words_under`, `completions`, `longest_under`, and `suggest` (a pruned
  Damerau–Levenshtein walk). About 80k nodes.
- **`stats::resolve`** returns a word, a prefix, or not found (with suggestions and a stage-only flag).
- **`stats::compute`** returns:
  - frequency, rate per million, rank, top %, and distinct words
  - for a prefix, its most frequent words (top 50)
  - counts by work and by genre (per 10k words), works containing it, and Gries' DP
  - top speakers by count and by rate (speakers with ≥ 1,000 words; spoken text only)
  - collocates within ±4 words by log-likelihood, with and without a stopword list
  - a 20-bin position-in-play histogram
  - trie facts: depth, words with the prefix, extensions, longest extension, siblings, share of the parent
  - first and last location, hapax, and unique work
- **`stats::kwic`**: a paged concordance. Each entry is the source line split into before / match / after, with work,
  act.scene, speaker and line number.
- **`stats::corpus_summary`**: edition, totals, vocabulary sizes, works (genre, year, kind, tokens per mode), and Zipf
  curve samples.
- Spot checks:
  - love: 2,039 occurrences, rank 65; highest rates in Two Gentlemen and the Sonnets; top collocates hate, dear, dearly,
    true
  - death: rises toward the ends of plays
  - ghost: peaks in Hamlet
  - witch: peaks in Merry Wives

## Phase 4 — WASM interface (`crates/wasm`) (done)

- `Explorer` exports, all returning JSON strings: `new(bytes)`, `summary()`, `complete`, `stats`, `kwic`, `trie_view`,
  `expand`.
- `view.rs` in `corpus` builds the focused subtree (unit-tested natively).
- Web Worker + promise client (`api.ts`) + types (`types.ts`); `npm run build:data`.
- Results: `.wasm` 234 KB; ready in ≈ 0.36 s; browser answers match the CLI.

## Phase 5 — Trie visualization (done)

- Render the focused subtree with `d3-hierarchy` (SVG), `d3-zoom` and animated transitions.
- Focus sets each node's opacity, stroke width and label size.
- Complete words get a ring; node size ∝ log(subtree_count).
- Clicking a word node searches for it; clicking a "+N more" stub calls `expand`.
- Horizontal / radial toggle, kept in the URL as `layout=h|r`. In radial mode, labels flip on the left half so they stay
  upright.
- Later fixes (2026-12-01):
  - Radial mode turns the whole tree so the target points right (3 o'clock), so the search word always reads left to
    right; the path from the root comes in from the left.
  - The target's label is its whole word in a larger bold font, which used to overlap neighbors (e.g. "goddess" over
    "godden" in horizontal mode). The tree layout now gives the target and its parent twice the usual separation from
    their neighbors (`TARGET_ROOM`).
  - Label spacing uses measured line boxes: the chart measures a hidden SVG text once per font size (`lineBox`),
    because browsers round line boxes to whole pixels and the ratio to the font size isn't constant. `labelGap` is the
    taller neighbor's line box plus 1 px. Horizontal rows are at least that far apart.
  - Radial mode scales all radii by one factor (`radialSpread`, capped at 2.5) so that labels on the **same ring**
    (leaves and collapsed nodes, compared with their neighbors on that ring, wrapping around) are a `labelGap` apart.
    Comparing leaves on different rings (an earlier version) inflated sparse trees like "sweet" to 2.5×.
  - Where the cap isn't enough (the densest views: one-letter searches), `crowdedLabels` hides the weaker label (by
    occurrences) of each colliding pair on a ring; the target and path labels are never hidden, and hidden labels stay
    in the tooltip, the ARIA label and "Trie as text". Letters of open nodes sit beside the incoming link.
  - Checked by measuring every label's rotated rectangle in the chart's own coordinates, after transitions settle, for
    17 searches (incl. "a", "b", "t", "s" and the empty search) in both layouts: no overlaps at all; labels hidden only
    in radial "b" (25 of 376) and "t" (2 of 363). Note when measuring: at the fitted zoom of dense views (0.15–0.2×)
    `getBBox` rounds text boxes to screen pixels (multiples of 5 units), which shows false overlaps; zoom in to check.

## Phase 6 — Dashboard (done)

- A KPI row.
- Counts by work, colored by genre, and over the chronology.
- The position-in-play histogram.
- Speakers, by count and by rate.
- Collocates, with a toggle for function words.
- For a prefix, the breakdown of words under it.
- A Zipf plot with the word marked.
- The concordance, with paging.
- URL state: `?w=love&stage=0&layout=h`.

## Phase 7 — Testing, performance, polish (done)

Trie-view snapshot tests, `wasm-bindgen-test`, Vitest, a Playwright smoke test, and accessibility (keyboard search, ARIA
labels, a text fallback for the trie path).

## Phase 8 — Streamlined dashboard (done)

Agreed with the user (2026-12-01): combine "where + in context" with "word relationships", show few numbers, let the
lines and the trie do the talking.

### What the reader sees (top to bottom, right of the trie)

1. **Summary line** — one sentence, no tiles: `love · 2,039 occurrences · rank 65 (top 0.23%) · in 38 of 38 works`, plus
   "only in *Hamlet*" or "occurs once" when true. For a prefix: `lov… · 54 words · 2,612 occurrences · most often love,
   loves, lov'd`. This is the existing info line above the trie, extended; the dashboard does not repeat it.
2. **Often near** — one row of 6–8 collocate chips (function words excluded), each a button that searches the word:
   `Often near: hate · dear · dearly · true · …`. Hidden when there are none.
3. **Sample lines** — 5 lines from *different* works, spread across the corpus, match highlighted, each with `Work
   act.scene · SPEAKER`. Below: **Show all 2,039 lines**, which expands the full paged concordance (20 per page) in
   place.
4. **Where it's used** — the 10 works with the highest rate per 10,000 words, as an HTML bar list: work name, bar
   colored by genre, count. A one-line genre legend above it. **Show all 38 works** expands the list. The separate genre
   chart and the by-work Plot chart go away.
5. **More statistics** — one `<details>`, closed by default, holding:
   - Speakers: top 10 by count (the by-rate list is dropped).
   - Position in the play (histogram, with its table view).
   - Over time (rate by year of composition).
   - Rank–frequency curve with the word marked, plus per-million rate and dispersion (DP) as a sentence.

### Removed from the page (still computed; the CLI still prints them)

The four KPI tiles, first/last occurrence, the genre chart, speakers by rate, the collocate bar list and its
function-word toggle, the "words starting with" list (the trie shows it), and the always-visible full concordance.

### Empty or not-found searches

No overview panels: one line of corpus totals (`813,923 words · 28,107 distinct · 38 works`) and the did-you-mean links
that already exist in the info line.

### Implementation notes

- **Sample lines need a new query**: `stats::kwic_sample(ix, q, include_stage, n)` in `corpus` picks `n` occurrences
  evenly spaced through the corpus, at most one per work while enough works remain (taking the first occurrence in each
  chosen work's stretch). Unit-test it on the fixtures; export it as `Explorer.kwic_sample(query, stage, n)` and
  `api.kwicSample`. (The first page of the normal concordance is all Sonnets, which is why a plain `kwic(0, 5)` won't
  do.)
- **Lighter page**: with the by-work chart now plain HTML, Observable Plot is only needed inside "More statistics". Load
  the Plot-based part with `import()` the first time the area is opened (and remember the open state for the session),
  so most visits never download it.
- Keep the genre palette (`--series-1…5`) for the by-work bars; text stays in text colors.
- `dashboard.ts` shrinks: remove `tiles`, `genreChart`, `worksChart`, `collocates` bar list, `loadWords`; split the Plot
  charts into `more-stats.ts`.
- Info line (`renderInfo` in `main.ts`): add top %, hapax / unique-work flags, and the prefix wording above.

### As built

- Files: `summary-line.ts` (the line above the trie), `dashboard.ts` (chips, lines, works; no Plot), `more-stats.ts`
  (lazy, Plot), `widgets.ts` (bar list, table, panel). `main.ts` imports the dashboard statically again.
- `stats::kwic_sample` and `Explorer.kwic_sample` as planned. While checking the sample lines, two fixes in `kwic_entry`
  (CLI too): `before` starts at the chunk (the 1994 edition prints the speaker's name at the start of the line) and
  `after` ends at the chunk (no trailing stage direction such as "Exit.").
- Work bars show the rate per 10,000 words as the value and "N times" under the name; the tooltip has title, genre and
  year.
- Empty and not-found searches: the dashboard shows one sentence explaining what will appear; the info line carries
  corpus totals or the did-you-mean links.

### Task list (done)

1. `kwic_sample` in Rust + tests; `Explorer` export + WASM test; `api.ts`/`types.ts`.
2. Summary line changes in `main.ts`.
3. New `dashboard.ts`: Often near, Sample lines (+ Show all → paged concordance), Where it's used (top 10 + Show all
   38).
4. `more-stats.ts`: speakers, position, over time, rank–frequency + DP/per-million sentence, loaded on first open.
5. Empty / not-found state.
6. CSS: remove the tile and panel styles that are no longer used; chip and sample-line styles; check both themes and 375
   px width.
7. Tests: update the Playwright smoke test (no tiles; sample lines; Show all lines paging; collocate chip click; More
   statistics opens and draws); Vitest for anything pure that moves (e.g. the by-work top-10 selection).
8. Update README ("Run the explorer") and this plan.

## Milestones

0. Toolchain — done
1. Corpus segmented — done
2. `ingest -- stats love` — done
3. WASM answers queries in the browser console (Phase 4) — done
4. Trie view, both layouts (Phase 5) — done
5. Dashboard (Phase 6) — done
6. Hardening (Phase 7) — done
7. Streamlined dashboard (Phase 8) — done

## Later

- Switch to the modern Gutenberg edition before deploying (the 1994 text is for personal, non-commercial use).
- When going public: a deploy job that builds the static site from `main` and publishes it (e.g. GitHub Pages).
- When going public, maybe: a bundle-size check in CI that fails when the page's JS or the `.wasm` grows past a set
  limit (gzipped). When it fails, either find what grew (often a new import pulling in a large library: import less
  or load it on demand, as with Observable Plot) or raise the limit on purpose in the same PR, so growth is a reviewed
  decision. For the `.wasm`, `opt-level = "s"` is the fallback. Today: 33 KB of JS and 106 KB of WASM, gzipped.
- Optional: map the 1994 speaker abbreviations (`Ham` → HAMLET) using each play's Dramatis Personæ.
- Optional: gzip `corpus.bin` for hosting (local dev serves it uncompressed).
- Idea, maybe never: generalize the explorer to any text, e.g. other Project Gutenberg works such as the *Iliad* and
  the *Odyssey*, or a text file the user provides. Notes for if it happens:
  - What is Shakespeare-specific today: segmentation (works, acts, scenes, speakers, stage directions, the 1994
    layout quirks), the works table (genres, years), the tokenizer's elision rules, and dashboard pieces built on that
    structure ("Who says it", "Position in the play", genre colors, "Over time").
  - The trie, counts, collocates, sample lines and concordance don't depend on that structure, so a generic mode could
    keep them and segment by Gutenberg's header/footer markers and by chapters or books ("BOOK I", "CHAPTER 1") instead
    of plays and speakers.
  - A text profile per source (how to find works and sections, which dashboard panels apply) keeps the Shakespeare
    mode as is; `corpus.bin` would record which profile built it.
  - User-provided files could be indexed in the browser: `Corpus::build` is pure Rust with no IO, so it already
    compiles to WASM; the worker would build from the uploaded text instead of fetching `corpus.bin`.
  - The *Iliad* and *Odyssey* on Gutenberg are English translations (e.g. Butler, Pope), so the counts describe the
    translation; the UI should name the translator and edition.
  - Tests would need fixtures and snapshots per profile, and the CI corpus pinning (URL + SHA-256) per text.
