# Shakespeare Trie Explorer — Implementation Plan

## Handoff: where to pick up

**Phases 1–7 are done.** The explorer is feature-complete for local use. What remains is in "Later" below (switching to the modern edition before publishing, a static-host build, optional speaker-name mapping).

To check everything still works:

1. `cargo test` — 73 tests (corpus unit tests, fixtures, `real_corpus.rs` snapshots on `web/public/corpus.bin`, and the `Explorer` tests natively).
2. `wasm-pack test --node crates/wasm` — the same `Explorer` tests as WebAssembly, plus the bad-bytes error (5 tests).
3. `cd web && npm install && npm run build:data` — rebuilds `corpus.bin` and `src/wasm/`.
4. `npm test` — 15 Vitest unit tests (`web/test/`).
5. `npm run test:e2e` — 2 Playwright smoke tests in the installed Microsoft Edge (`PW_CHANNEL=chrome` for Chrome); starts or reuses the dev server.
6. `npm run build` — tsc + Vite.

Things to know:

- **Snapshots** (`crates/corpus/tests/snapshots/*.txt`: love, self-, exeunt with and without stage text) depend on the edition and on `view.rs`. After an intended change, run `UPDATE_SNAPSHOTS=1 cargo test -p corpus --test real_corpus` and review the diff. The real-corpus tests print "skipped" and pass when `corpus.bin` is missing.
- **Bundle**: the dashboard (and Observable Plot) is a separate chunk loaded with `import()` after the trie draws: first-load JS is 84 KB (30 KB gzipped), the dashboard chunk 254 KB (86 KB gzipped), the `.wasm` 234 KB (106 KB gzipped). Switching to modular d3 imports was not done: d3 is already tree-shaken (`sideEffects: false`) and most of the weight is Plot itself.
- **Accessibility**: "Trie as text" in the legend row (`describeView` in `trie-chart.ts`; it is also the SVG's `aria-describedby`): path, word count, top continuations, nearest neighboring branches. Trie nodes are in pre-order in the DOM, so Tab follows the tree. Genre, work and position charts have a "Show as table" view (`table()` in `dashboard.ts`), which also covers the light-mode contrast warning for the genre colors. A `forced-colors` block maps the tokens to system colors. **Not verified**: forced-colors mode itself (the browser tools here cannot emulate it); check it on Windows with a contrast theme.
- **Trie polish done**: radial levels are pushed out by one 60 px ring so the first levels have more room; in horizontal mode the letters of open nodes sit above-left of the node, off the incoming link.
- **Shared formatting** lives in `web/src/format.ts` (`fmt`, `plural`, `esc`, `place`, `clip`…).
- The repo is not under git yet (`git init` if wanted). `.gitignore` already covers generated files and Playwright output.

## Status
- Phases 1–7 done. Verified on the real text (1994 edition from MIT): 38 works, 0 warnings, ~814k counted words. `corpus.bin` is 8.6 MB; reloading it and rebuilding the index takes ≈ 0.2 s natively and ≈ 0.3 s in the browser (WASM, in a worker); `.wasm` is 234 KB. 66 tests.
- Phase 5: the trie view works in both layouts, with search, autocomplete, the stage toggle, "+N" expansion and URL state; production build 70 KB JS (25 KB gzipped) + 234 KB WASM (106 KB gzipped).
- Phase 6: the dashboard (tiles, five Plot charts, three bar lists, paged concordance) sits beside the trie on wide screens and below it on narrow ones; JS bundle 333 KB (113 KB gzipped).
- Phase 7: 73 Rust tests (incl. real-corpus snapshots), 5 WASM tests, 15 Vitest tests, 2 Playwright smoke tests; dashboard lazy-loaded (first-load JS 84 KB); trie text version, chart tables, forced-colors styles; radial spacing and label placement fixed.
- Next: see "Later" (modern edition before publishing, static hosting).

## Decisions so far
| Topic | Decision |
|---|---|
| "Surrounding words" | Words that share a common prefix with the search word (trie neighbors) |
| Runtime | Rust compiled to **WASM**, runs in the browser; no server |
| Speaker names / stage directions | Excluded from counts by default; a UI toggle adds them back |
| Never counted | Titles, years, bylines, act/scene headings and locations, sonnet numbers, capitalized dedications and song titles, play contents and Dramatis Personæ, the 1994 copyright notices |
| Songs in plays | Counted as spoken text |
| Hyphenated words | Kept whole (`self-love`, `by-and-by`); `--` and dashes split words; the 1994 edition's single-hyphen dashes (`pity-they`) split too |
| Search input | A counted word → word stats; otherwise a prefix → stats over all words under it; otherwise "did you mean" (edit distance, adjacent swaps count as one edit) plus a note when the word only occurs in stage text |
| Hosting | Local only for now; deployment later (static files) |
| Frontend | Vanilla TypeScript + Vite + D3 (+ Observable Plot) |
| Trie layout | Horizontal (default) and radial, with a toggle |
| Source text | gutenberg.org first, the MIT OpenCourseWare copy (1994 edition) as fallback; currently the **MIT copy** |
| Editions | Both supported. The 1994 edition has 38 works (no Pericles, Two Noble Kinsmen, Venus and Adonis, Lucrece, Passionate Pilgrim, Phoenix and the Turtle) and allows personal, non-commercial use only → **switch to the modern edition before publishing** (`cargo run -p ingest -- --refresh`) |
| Speaker names | Kept as the edition writes them (the 1994 edition abbreviates some: `Ham`, `Rom`, `Jul`); mapping them to full names is an optional follow-up |
| Serialization | **Hand-rolled `corpus.bin`** (varints; no serde) and a tiny JSON writer, so the `corpus` crate has zero dependencies and the WASM stays small |
| WASM boundary | Query functions return **JSON strings** (parsed with `JSON.parse`), not serde-wasm-bindgen objects |
| Dev machine | Windows; Rust, wasm-pack and Node.js installed |

## Architecture
1. **`corpus` crate** (pure Rust, no IO, no dependencies): segmentation, tokenizer, `corpus.bin` format, index, trie, stats, JSON.
2. **`ingest` CLI**: downloads the text once; segments it; writes the debug dump and `web/public/corpus.bin`. `stats WORD` and `complete PREFIX` read that same file.
3. **`wasm` crate**: a `wasm-bindgen` wrapper around `corpus` (`Explorer`), loaded in a Web Worker.
4. **`web`** (Vite + TypeScript): WASM in a Web Worker; D3 for the trie, Observable Plot for the charts.

### Repo layout
```
crates/corpus/src   segment.rs tokenize.rs works.rs normalize.rs corpus.rs
                    binfmt.rs index.rs trie.rs stats.rs json.rs view.rs
crates/corpus/tests segment_fixture.rs (modern) segment_1994.rs index_stats.rs + fixtures
crates/ingest/src   main.rs download.rs report.rs stats_cmd.rs   (examples/hyphens.rs)
crates/wasm/src     lib.rs (Explorer: JSON-string exports)
web/src             main.ts state.ts format.ts trie-chart.ts dashboard.ts worker.ts api.ts types.ts style.css; wasm/ generated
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
- Stage directions in every form: paragraphs, Exit/Exeunt lines, deeply indented lines worded like directions, right-aligned tails, brackets, and `[A dance] Exeunt`.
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

  Loading re-tokenizes every chunk to check that the file matches the tokenizer. The file is 8.6 MB for the 1994 text, about 5 MB of which is the source lines.
- **`Index`**, rebuilt on load:
  - counts and totals for each mode, and competition ranks
  - sorted counts, for the Zipf curve
  - postings (only kinds that can be counted)
  - token ranges and totals per work, genre totals, and spoken words per speaker
  - the trie
- **`Trie`**: a node arena with children sorted by character, and `count` / `subtree_count` / `subtree_words` for each mode. Functions: `find`, `path`, `prefix_of`, `words_under`, `completions`, `longest_under`, and `suggest` (a pruned Damerau–Levenshtein walk). About 80k nodes.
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
- **`stats::kwic`**: a paged concordance. Each entry is the source line split into before / match / after, with work, act.scene, speaker and line number.
- **`stats::corpus_summary`**: edition, totals, vocabulary sizes, works (genre, year, kind, tokens per mode), and Zipf curve samples.
- Spot checks:
  - love: 2,039 occurrences, rank 65; highest rates in Two Gentlemen and the Sonnets; top collocates hate, dear, dearly, true
  - death: rises toward the ends of plays
  - ghost: peaks in Hamlet
  - witch: peaks in Merry Wives

## Phase 4 — WASM interface (`crates/wasm`) (done)
- `Explorer` exports, all returning JSON strings: `new(bytes)`, `summary()`, `complete`, `stats`, `kwic`, `trie_view`, `expand`.
- `view.rs` in `corpus` builds the focused subtree (unit-tested natively).
- Web Worker + promise client (`api.ts`) + types (`types.ts`); `npm run build:data`.
- Results: `.wasm` 234 KB; ready in ≈ 0.36 s; browser answers match the CLI.

## Phase 5 — Trie visualization (done)
- Render the focused subtree with `d3-hierarchy` (SVG), `d3-zoom` and animated transitions.
- Focus sets each node's opacity, stroke width and label size.
- Complete words get a ring; node size ∝ log(subtree_count).
- Clicking a word node searches for it; clicking a "+N more" stub calls `expand`.
- Horizontal / radial toggle, kept in the URL as `layout=h|r`. In radial mode, labels flip on the left half so they stay upright.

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
Trie-view snapshot tests, `wasm-bindgen-test`, Vitest, a Playwright smoke test, and accessibility (keyboard search, ARIA labels, a text fallback for the trie path).

## Milestones
0. Toolchain — done
1. Corpus segmented — done
2. `ingest -- stats love` — done
3. WASM answers queries in the browser console (Phase 4) — done
4. Trie view, both layouts (Phase 5) — done
5. Dashboard (Phase 6) — done
6. Hardening (Phase 7) — done

## Later
- Switch to the modern Gutenberg edition before deploying; set up a static-host build workflow.
- Optional: map the 1994 speaker abbreviations (`Ham` → HAMLET) using each play's Dramatis Personæ.
- Optional: gzip `corpus.bin` for hosting (local dev serves it uncompressed).
