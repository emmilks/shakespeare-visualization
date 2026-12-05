# Shakespeare Trie Explorer — Implementation Plan

## Handoff: where to pick up

**Phases 1–8 are done.** Phase 8 (2026-12-01) replaced the crowded Phase 6 dashboard with one summary line, "Often near"
chips, five sample lines, the top 10 works and a closed "More statistics" area (see the Phase 8 section). On 2026-12-02
CRAP analysis joined the change process and CI: first with a limit of 15 (by refactoring alone), then 8 or less, reached
by adding unit tests for the code no test reached (the `ingest` CLI, the page, dashboard, chart drawing, worker and API
client) and folding the tiny helpers of the first round back into normal-sized functions; on 2026-12-04 the limit
became below 6, by refactoring alone. On 2026-12-03 the code was
brought in line with the rules in `CLAUDE.md`: no non-null assertions or casts in the web code, Zod schemas (`zod/mini`)
checking everything that crosses the worker boundary, no discarded `Result`s, a typed `FormatError` for `corpus.bin`,
and checked conversions instead of truncating `as` casts. On 2026-12-04 the app moved to the current modern Gutenberg
edition (all 44 works), with segmentation fixes for its layout. From 2026-12-04 to 2026-12-05 the explorer was
generalized to any text: "Open a text…" explores a `.txt` file of the user's own, checked in three layers, shown only
as text and under a strict Content-Security-Policy (see "Generalizing to any text"). What remains is in "Later": a
deploy job (and maybe a bundle-size check) when going public, and optional speaker-name mapping and gzipped
`corpus.bin`.

### Change process

The change process (linters, tests, CRAP < 6, build, commit rules) and the agent rules live in `CLAUDE.md` at the
repo root. Current test counts: 183 Rust (incl. 31 for `ingest`), 9 WASM, 111 Vitest, 13 Playwright; update them
here when tests are added.

### CI (GitHub Actions)

`.github/workflows/ci.yml` runs the same checks on every pull request to `main`, on every push to `main` (merges
included) and by hand (`workflow_dispatch`). Jobs run in parallel:

- **lint** (Ubuntu): clippy (native and wasm32), then `npm run build:wasm` (type-aware ESLint needs the generated
  bindings), then `npm run lint` (ESLint, html-validate, Biome, markdownlint, actionlint). No corpus needed.
- **test** (Ubuntu and Windows; macOS on pushes to `main` and manual runs): downloads the pinned modern Gutenberg text,
  checks its SHA-256 (cached by hash), builds `corpus.bin` with `ingest -- --input data/raw/pg100.txt --no-dump`, then
  runs `test:rust` (cargo + wasm-pack), `build:wasm`, Vitest, the CRAP analysis (Ubuntu only; cargo-llvm-cov and crap4rs
  0.6.2 via `taiki-e/install-action`; it needs `corpus.bin` because the real-corpus tests count toward Rust coverage),
  `npm run build` and Playwright (Chrome on Ubuntu and macOS, Edge on Windows like the dev machine). The Playwright
  report is uploaded as an artifact when a test job fails. `fail-fast` is off, so one OS failing doesn't hide the
  others. macOS was added at the user's request (2026-12-05); the repo is private, so its runner minutes count 10×
  against the Actions quota, and at the user's choice pull requests skip it (a matrix `exclude` keyed on the event):
  each change still gets one macOS run, when it reaches `main`, and macOS can't be a required check.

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

- The tests are pinned to one copy of the modern edition (downloaded 2026-12-04). Gutenberg revises the file now and
  then, and `ingest` falls back to the 1994 edition when gutenberg.org is down, so CI downloads `CORPUS_URL` and checks
  `CORPUS_SHA256` (both in `ci.yml`'s `env`). When moving to a new revision or edition, update both together with the
  snapshots and the smoke test's numbers.
- Runs are cancelled when a newer commit is pushed to the same branch or PR; the workflows only have read access.
- **Branch protection** (the user will set it up with the GitHub repo): require the `lint` and both `test` checks on
  `main`; not the audit jobs.
- Not verified yet: the repo has no GitHub remote, so the workflows have not run. Check the first run, especially
  Playwright with Chrome on Ubuntu (not tried locally) and shellcheck's verdict on the scripts (no shellcheck locally).

Things to know:

- **Snapshots** (`crates/corpus/tests/snapshots/*.txt`: love, self-, exeunt with and without stage text) depend on the
  edition and on `view.rs`. After an intended change, run `UPDATE_EXPECT=1 cargo test -p corpus --test real_corpus`
  and review the diff. The real-corpus tests print "skipped" and pass when `corpus.bin` is missing.
- **Bundle**: the page (trie + dashboard, plain HTML) is 118 KB of JS (41 KB gzipped; 8 KB of that is `zod/mini`, which
  replaced full `zod` because that one alone doubled the page's JS); Observable Plot lives only in the
  `more-stats` chunk (244 KB, 83 KB gzipped), loaded the first time "More statistics" is opened (its open state is
  remembered for the session in `sessionStorage`); the `.wasm` is 243 KB (110 KB gzipped). Switching to modular d3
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
- CLAUDE.md rules (2026-12-03): the code follows them; 107 Rust (incl. 23 for `ingest`), 6 WASM, 72 Vitest, 2
  Playwright tests. Left on purpose: four float-to-integer casts that round deliberately (`index.rs` Zipf sampling,
  `stats.rs` position bin and collocate total, `json.rs`), since Rust has no `From`/`TryFrom` from floats, and
  indexing by ids that are valid by construction (input from outside already uses `.get()` or range checks).
- Libraries (2026-12-03): serde + serde_json for the JSON answers, postcard for `corpus.bin` (format version 2),
  thiserror for `FormatError`, anyhow and bpaf in `ingest`, tempfile and expect-test in the tests; outputs unchanged
  (the JSON is equal as values; a few tiny numbers are now written in exponent form). 111 Rust (incl. 26 for
  `ingest`), 6 WASM, 77 Vitest, 2 Playwright tests. `.wasm` 278 KB (115 KB gzipped); `corpus.bin` 8.7 MB (3.7 MB
  gzipped, unchanged).
- CRAP below 6 (2026-12-04): 33 Rust and 9 TypeScript functions scored 6 to 8; refactoring (named conditions, small
  helpers and walk-state structs, a handler table in the worker) brought every function below 6, with byte-identical
  ingest outputs. Worst scores now 5.2 (Rust) and 5.0 (TypeScript); the scripts pass `--threshold 5.99`. 112 Rust
  (incl. 27 for `ingest`), 6 WASM, 78 Vitest, 2 Playwright tests.
- Modern edition (2026-12-04): gutenberg.org was back, so the app now uses the current eBook #100 (44 works, 0
  warnings, ~885k counted words; `corpus.bin` 9.0 MB, 3.9 MB gzipped). Its layout needed segmentation fixes, all
  without changing the 1994 output: brackets whose `]` closes later in the paragraph (Merry Wives 5.5), a stray `[`
  before speech (Love's Labour's Lost 4.3), Richard II's longer title ("THE LIFE AND DEATH OF …"; its title page had
  gone to Pericles), numbered speakers (`1 KEEPER.`), opening directions at the margin (`Sound trumpets. Enter …`)
  and directions set in by one space that don't start with a direction word (Pericles' dumb shows). Unattributed
  text is left only where the source has no speaker: Gower's choruses in Pericles (48 lines), songs in The Two Noble
  Kinsmen (25), `CLEOMENES` without a period in The Winter's Tale (11), and a few scene tableaux without "Enter".
  Snapshots, smoke-test numbers and the CI pin moved to this text. 117 Rust (incl. 27 for `ingest`), 6 WASM, 78
  Vitest, 2 Playwright tests.
- Any text (2026-12-04 to 2026-12-05, done): the explorer was generalized so a user can open a text of their own; see
  "Generalizing to any text" below. Step 1 done: a `Profile` (only `Shakespeare` so far) segments the text and is
  recorded in `corpus.bin` (format version 3); outputs otherwise unchanged. Step 2 done: the generic profile
  (`generic.rs`); on the real texts it finds the Iliad's and the Odyssey's 24 books and Frankenstein's 4 letters and
  24 chapters with no warnings (153,235 / 117,692 / 75,012 counted words; the Odyssey's prefaces and footnotes are
  not counted). Then, at the user's request: no limit on the number of sections (`u32`, format version 4), and
  Shakespeare is recognized in any form (`Profile::segment_any`, below). Step 3 done: `corpus::input` checks and
  cleans an upload and refuses it with a typed, readable `InputError` (limits below). Step 4 done: `ingest --text`
  and the pinned test texts, with real-text tests, locally and in CI. Step 5 done: `Explorer::from_text` and the
  worker's `load_text` / `use_shakespeare` requests (`api.loadText`, `api.useShakespeare`). Step 6 done: "Open a
  text…" and "Back to Shakespeare" on the page. Step 7 done: an uploaded text's dashboard counts by section and
  by position in the text. Step 8 done: a strict Content-Security-Policy, and a test that no text from a file is
  rendered as HTML. Step 9 done: README (with "How an opened file is kept safe"), this plan and `CLAUDE.md` ("Opened
  files are hostile"). 175 Rust (incl. 31 for `ingest`), 9 WASM, 101 Vitest, 7 Playwright tests.
- Author and top words (2026-12-05, at the user's request): each work records its author (Shakespeare for his
  works, a book's Gutenberg `Author:` line; `corpus.bin` format version 5) and the summary carries the 5 most frequent
  words per mode, without the function words "Often near" also leaves out (`STOPWORDS`, also at the user's request,
  with modern English function words added for other texts; Shakespeare's are lord, love, like, man, know, and
  Frankenstein's man, life, father, first, eyes). Before a search the line above the trie names the author ("44 works
  by William Shakespeare", "Frankenstein by Mary Wollstonecraft Shelley"), as does an opened file's status line, and
  the dashboard shows "Most frequent words" with their occurrences and rate per 10,000 words (click one to search
  it). Then the translator too (a book's `Translator:` line, `corpus.bin` format version 6): "The Iliad by Homer,
  translated by Samuel Butler". Fixed: below 1100px the trie area had a fixed 72vh height, so in short windows the
  legend spilled under the dashboard; 72vh is now a minimum (Playwright checks three window sizes). "Most frequent
  words" first showed only with an empty search, and the page opens on "love", so it went unseen; it is now always
  shown, below the places. 180 Rust (incl. 31 for `ingest`), 9 WASM, 105 Vitest, 11 Playwright tests.
- Issue #11 (2026-12-05, the user's GitHub issue): the word list has a Most / Least switch. Most words occur once, so
  "least frequent" is a tie; the user chose the first 5 words seen once in reading order (`rare_words`, ties in
  first-seen order) and a note with how many more occur once (`once`; 12,608 in Shakespeare's spoken text). Rare
  rates show two significant digits (`fmtRate`, "0.011") and the bars share the most frequent word's scale. 181 Rust
  (incl. 31 for `ingest`), 9 WASM, 108 Vitest, 12 Playwright tests.
- Issue #10 (2026-12-05, the user's GitHub issue): "Word frequencies" in More statistics is a histogram of distinct
  words per doubling bin of occurrences (1, 2, 3–4, 5–8, …; the user chose doubling bins over linear ones), without
  function words, with a table view. The user wants it easy to remove, so it lives in
  `crates/corpus/src/freq_hist.rs` and `web/src/freq-histogram.ts`, whose header lists every line to delete. 183 Rust
  (incl. 31 for `ingest`), 9 WASM, 111 Vitest, 13 Playwright tests.
- Next: see "Later" (deploy job when going public).

## Generalizing to any text

Decided with the user (2026-12-04): uploads are plain UTF-8 `.txt` only (other formats need parsers that are classic
attack vectors); everything runs in the browser, so an uploaded text never leaves the device and lives only in its tab
(gone on reload, not in the URL); Shakespeare stays the built-in text. The test texts are Project Gutenberg's Samuel
Butler prose translations of the *Iliad* and the *Odyssey*, and *Frankenstein*, downloaded and pinned by SHA-256 like
eBook #100 (not committed). Security is the top priority: untrusted text is checked and bounded before it is indexed,
and never rendered as HTML.

Steps, one commit each:

1. `Profile` in front of the segmentation, recorded in `corpus.bin` (done).
2. A generic profile: Gutenberg START/END markers; sections from headings ("BOOK I", "CHAPTER 1", "Letter 1", Roman
   numerals), else equal parts; everything else counted as text (done). The whole text is one work of the new kind
   `book`; sections are numbered in reading order in `Chunk::scene` (a `u32` since format version 4, so there
   is no limit), and each section's heading chunk names it. Front matter (before the first section) and back matter
   (`FOOTNOTES`, `NOTES`, `INDEX`… after the last) are not counted, nor are `[Illustration]` lines.
   - Shakespeare must work whatever form it comes in (user, 2026-12-04). `Profile::segment_any` (`Corpus::build_any`)
     picks the profile: Shakespeare when the Shakespeare profile finds works and the text is Shakespeare's (the
     Gutenberg header's `Author:`, the 1994 notices, or a play from the works table with at least three speakers,
     or the Sonnets with at least 100 numbered sonnets); otherwise generic. The Shakespeare profile also reads a
     single play's file (only the play's own contents list): Gutenberg's Hamlet (#1524) segments exactly like Hamlet
     in the complete works. Checked on both complete editions, Hamlet and the Sonnets (#1041) with and without
     their header (all Shakespeare), and the Iliad, Odyssey, Frankenstein, plain and empty text (all generic).
3. Input checks and limits with typed errors: valid UTF-8, no NUL or other control bytes, at most 15 MB, lines of at
   most 100k characters, caps on tokens and distinct words; BOMs, zero-width characters and bidi overrides removed.
   Hostile-input tests (renamed binaries, zip, PDF, script tags, huge lines, deep combining marks) and a fuzz-style
   test. Done: `input::clean_text` (15 MB checked first; UTF-8; no control characters but tab, form feed and line
   breaks; lines up to 100,000 characters; at most 8 combining marks in a row; BOM, zero-width, soft hyphen and bidi
   controls removed; CR and CRLF become LF) and `input::build_checked` (then `Corpus::build_any`, and before the
   index: some counted word, at most 4 million words, 200,000 distinct words and 1 million vocabulary characters;
   words over 100 characters are skipped with a warning, at the user's request, rather than refusing the text; the
   trie view recurses once per character, so this bounds its depth). Two
   quadratic scans on crafted text were fixed (contents check, bracket look-ahead now 40 lines), outputs unchanged.
   `tests/input_hostile.rs` and `tests/input_fuzz.rs` (1,300 seeded random, structural and mutated-fixture inputs
   through build, index and every query, no panic). Timed by hand on 14 MB adversarial texts (brackets, acts,
   speakers, titles, contents, chapters, numerals, markers, hyphens, apostrophes, with and without a Shakespeare
   header): each is built and queried in under 4 s natively, or refused.
4. `ingest --text iliad|odyssey|frankenstein` with pinned hashes, in CI too; real-text tests (24 books each for Homer;
   Frankenstein's letters and chapters; no warnings; spot counts). Also pin Hamlet (#1524) and the Sonnets (#1041)
   and test that `segment_any` reads every pinned Shakespeare file with the Shakespeare profile. Done:
   `ingest --text NAME|all` (pins in `crates/ingest/src/texts.rs`; SHA-256 with the `sha2` crate, checked on download
   and on every run) builds each text with `build_checked`, writes `data/debug/NAME/` and leaves `corpus.bin` alone;
   `npm run build:data` runs it. `crates/corpus/tests/real_texts.rs`: section headings, counted words and spot counts
   for Homer and Frankenstein; Hamlet alone matches the complete works' Hamlet piece for piece (but for its byline);
   154 sonnets. CI caches the files keyed on the pins and checks them.
5. WASM `Explorer::from_text` (through `Corpus::build_any`) with the limits; the worker checks its messages with Zod.
   Done: `from_text` runs `build_checked`; a refusal is a `JsError` with the `InputError` text. The summary JSON
   names the `profile` and carries the `warnings`. The worker keeps Shakespeare's explorer and a current one:
   `load_text` (Zod: one `Uint8Array` of at most 15 MB) makes an upload current and frees the one it replaces, a
   refused text leaves the current corpus as it was, and `use_shakespeare` goes back. `api.loadText` transfers the
   buffer instead of copying it. Checked from the browser console as well.
6. The upload button: `.txt` only, `File.size` checked first, the first bytes sniffed, fatal `TextDecoder`; errors
   shown as text; "Back to Shakespeare". Vitest and Playwright tests with a good and a malicious file. Done:
   `web/src/upload.ts` checks the name (`.txt`), `File.size` (empty, over 15 MB) before reading, the first bytes
   (ZIP/.docx/.epub, PDF, RTF, old Office, images, programs, archives, UTF-16) and a NUL in the first 8 kB, then
   UTF-8 with a fatal `TextDecoder`. The page shows what was opened (title, words, warnings) or "NAME was not
   opened. REASON" in a status line, always as `textContent`; a refusal leaves the corpus as it was. The heading and
   tab title name the text, the current search runs on it, and `TrieChart.reset()` redraws the trie from scratch
   (node ids of two corpora are unrelated). `e2e/upload.spec.ts`: the pinned Frankenstein opens and is searched,
   then Back; a ZIP and an EXE renamed `.txt`, Latin-1, a 15.7 MB file and a BEL character are refused; a text whose
   title and body hold `<img onerror>` and `<script>` shows them as text, with no element, dialog or error. Until
   step 7 the dashboard still offers the play panels (speakers, position in the play) for any text.
7. Dashboard panels per profile: "By section" and "Position in the text" instead of speakers, position in the play
   and genres. Done: `corpus::sections` names each section of a generic text (its heading, or "Part N") and counts
   its tokens; `Stats::by_section` gives the word's rate per section. The histogram covers books, measured on the
   counted text (a long preface doesn't empty the first bins), and DP is taken across a book's sections (across a
   single work it is always 0). Shakespeare's stats are unchanged. The dashboard picks its panels by
   `summary.profile`: "By section" in the order of the text (more than 30 sections: the top 10 by rate, then "Show
   all"), lines placed by section name, and in "More statistics" "Position in the text" without "Who says it" or
   "Over time". A zero rate draws no bar.
8. A strict Content-Security-Policy (`<meta>`; no inline script or `eval`, `wasm-unsafe-eval` for the module) and a
   check that nothing renders uploaded text as HTML. Done: `index.html` sets `default-src 'none'; script-src 'self';
   style-src 'self' 'unsafe-inline'; img-src 'self'; connect-src 'self'; worker-src 'self'; base-uri 'none';
   form-action 'none'`. Inline styles stay (Vite's dev CSS, bar widths, Observable Plot); no file text goes into a
   style. `wasm-unsafe-eval` turned out not to be needed: the worker, which compiles the WASM, takes its policy from
   its own response, not from the page's `<meta>`; a host that sends a CSP header for the worker must allow it.
   `e2e/csp.spec.ts`: the app (charts, radial layout, opening Frankenstein) runs with no violation in dev; an
   injected inline script and an outside image are blocked; the build was checked the same way with `vite preview`
   (launch entry "web-build"). `test/no-html.test.ts` puts markup in every string of the results and renders every
   view that builds HTML; it found the search text unescaped in two "More statistics" subtitles (fixed).
9. Docs: README, this plan, CLAUDE.md. Done: the README describes opening a text, its counting rules and the six
   layers that keep an opened file safe; `CLAUDE.md` adds "Opened files are hostile" (show file text only as text,
   never loosen the CSP, keep the three layers of checks and the limits, never send or store an opened text) and the
   new tests.

Assumed: English texts (the tokenizer's elision rules stay; other scripts are counted but not specially handled).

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
| Source text | gutenberg.org first, the MIT OpenCourseWare copy (1994 edition) as fallback; currently **gutenberg.org** (the modern edition, pinned by hash in CI) |
| Editions | Both supported. The 1994 edition has 38 works (no Pericles, Two Noble Kinsmen, Venus and Adonis, Lucrece, Passionate Pilgrim, Phoenix and the Turtle) and allows personal, non-commercial use only, so the app uses the **modern edition** (since 2026-12-04) |
| Speaker names | Kept as the edition writes them (the 1994 edition abbreviates some: `Ham`, `Rom`, `Jul`); mapping them to full names is an optional follow-up |
| Serialization | **serde**: `corpus.bin` is encoded with **postcard** (compact varints, strings borrowed on load) and the answers with **serde_json** (`json::num` rounds floats to 6 significant digits). Replaced the hand-rolled format and JSON writer (2026-12-03): less code to maintain for +35 KB of WASM (+5 KB gzipped) |
| WASM boundary | Query functions return **JSON strings** (parsed with `JSON.parse`), not serde-wasm-bindgen objects |
| Schema checks | **Zod** (`zod/mini`, for size): the worker checks requests, the API client checks every message and answer; the TypeScript types in `types.ts` are derived from the schemas |
| Errors | `corpus` returns a typed `FormatError` (messages derived with `thiserror`); `ingest` uses **anyhow** with context ("reading X"), the WASM wrapper turns errors into text |
| Command line | `ingest` parses its arguments with **bpaf** (combinators, no derive macros; no dependencies of its own) |
| Test helpers | **tempfile** for the `ingest` tests' temporary folders, **expect-test** for the real-corpus snapshots (`UPDATE_EXPECT=1`) |
| Download | `ingest` downloads the text with **ureq** (rustls, no default features; 21 crates), replacing a `curl` subprocess (2026-12-03): typed errors and no need for curl on the machine. Only `ingest` does IO |
| Formatting | **rustfmt** and **Prettier**, both at 120 columns (like the Markdown limit); `npm run fmt` checks both first in `npm run check` and in CI, `npm run format` applies them. `index.html` is left to html-validate |
| Dev machine | Windows; Rust, wasm-pack and Node.js installed |

## Architecture

1. **`corpus` crate** (pure Rust, no IO; serde, serde_json, postcard, thiserror): segmentation, tokenizer, `corpus.bin`
   format, index, trie, stats, JSON.
2. **`ingest` CLI**: downloads the text once; segments it; writes the debug dump and `web/public/corpus.bin`. `stats
   WORD` and `complete PREFIX` read that same file.
3. **`wasm` crate**: a `wasm-bindgen` wrapper around `corpus` (`Explorer`), loaded in a Web Worker.
4. **`web`** (Vite + TypeScript): WASM in a Web Worker; D3 for the trie, Observable Plot for the charts.

### Repo layout

```text
crates/corpus/src   profile.rs segment.rs generic.rs input.rs tokenize.rs works.rs normalize.rs corpus.rs
                    binfmt.rs index.rs sections.rs trie.rs stats.rs json.rs view.rs
crates/corpus/tests segment_fixture.rs (modern) segment_modern.rs segment_1994.rs segment_fallbacks.rs
                    segment_generic.rs profile_detect.rs input_hostile.rs input_fuzz.rs real_texts.rs
                    index_stats.rs index_sections.rs real_corpus.rs + fixtures, snapshots
crates/ingest/src   main.rs download.rs texts.rs report.rs stats_cmd.rs   (examples/hyphens.rs)
crates/wasm/src     lib.rs (Explorer: JSON-string exports)
web/src             main.ts state.ts format.ts summary-line.ts trie-chart.ts dashboard.ts more-stats.ts widgets.ts
                    upload.ts worker.ts api.ts types.ts style.css; wasm/ generated
web/test, web/e2e    Vitest unit tests; Playwright tests (smoke, upload, csp)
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

- **`corpus.bin`** (encoded with postcard) holds, in order:
  - a magic string and version number, then the edition
  - the source lines, joined
  - works and speakers
  - chunks: work, act, scene, speaker, kind, line delta, start, length, token count
  - the vocabulary and the tokens

  Loading re-tokenizes every chunk to check that the file matches the tokenizer. The file is 9.0 MB for the modern text
  (8.6 MB for the 1994 text), about 5 MB of which is the source lines.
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
  - love: 2,285 occurrences, rank 63; highest rates in The Phoenix and the Turtle, The Passionate Pilgrim, Two
    Gentlemen and the Sonnets; top collocates dear, hate, ding, true (1994 edition: 2,039, rank 65)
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
- Horizontal / radial toggle, kept in the URL as `layout=h|r`. Labels are never rotated (changed 2026-12-03; they used
  to follow their branch's angle): in radial mode every label reads left to right like the search word (see below).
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
- Horizontal radial labels (2026-12-03), so every label reads left to right like the search word (`radialSpot`):
  - Outward labels (leaves, stubs) start right of their node on the right half, end left of it on the left half, and
    are centered above or below it near 12 and 6 o'clock. Labels of open nodes are centered on the incoming link just
    inside the node (their halo cuts the link), off the ring where the neighbors' labels are.
  - Ring spacing now compares **every** node on a ring, open ones too (a horizontal label can reach sideways into a
    neighbor), and `radialGap` asks for the line box at 3 and 9 o'clock and the wider label's width at 12 and 6
    (measured, `textWidth`); in between, whichever direction clears first.
  - Measured as before (zoomed in) for the same 17 searches: no overlaps; hidden labels at most 16 of 415 ("s").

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

1. **Summary line** — one sentence, no tiles: `love · 2,285 occurrences · rank 63 (top 0.22%) · in 44 of 44 works`, plus
   "only in *Hamlet*" or "occurs once" when true. For a prefix: `lov… · 56 words · 3,248 occurrences · most often love,
   loves, loving`. This is the existing info line above the trie, extended; the dashboard does not repeat it.
2. **Often near** — one row of 6–8 collocate chips (function words excluded), each a button that searches the word:
   `Often near: dear · hate · ding · true · …`. Hidden when there are none.
3. **Sample lines** — 5 lines from *different* works, spread across the corpus, match highlighted, each with `Work
   act.scene · SPEAKER`. Below: **Show all 2,285 lines**, which expands the full paged concordance (20 per page) in
   place.
4. **Where it's used** — the 10 works with the highest rate per 10,000 words, as an HTML bar list: work name, bar
   colored by genre, count. A one-line genre legend above it. **Show all 44 works** expands the list. The separate genre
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

No overview panels: one line of corpus totals (`884,846 words · 29,232 distinct · 44 works`) and the did-you-mean links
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
8. Any text: open a `.txt` file, checked and shown safely ("Generalizing to any text") — done

## Later

- When going public: a deploy job that builds the static site from `main` and publishes it (e.g. GitHub Pages).
- When going public, maybe: a bundle-size check in CI that fails when the page's JS or the `.wasm` grows past a set
  limit (gzipped). When it fails, either find what grew (often a new import pulling in a large library: import less
  or load it on demand, as with Observable Plot) or raise the limit on purpose in the same PR, so growth is a reviewed
  decision. For the `.wasm`, `opt-level = "s"` is the fallback. Today: 41 KB of JS and 115 KB of WASM, gzipped.
- Optional: map the 1994 speaker abbreviations (`Ham` → HAMLET) using each play's Dramatis Personæ.
- Optional: gzip `corpus.bin` for hosting (local dev serves it uncompressed).
- Generalizing the explorer to any text: done (see "Generalizing to any text"). The original notes, kept for the
  record:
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
