# Shakespeare Trie Explorer

Search a word from the complete works of Shakespeare (Project Gutenberg eBook #100), see it highlighted in a trie
alongside the words that share its prefix, and explore statistics about it on a dashboard. Or open a plain text file
of your own, such as a Project Gutenberg book, and explore it the same way. Text processing is in Rust, compiled to
WASM so everything runs in the browser: an opened file never leaves the device.

## Status

| Phase | What | State |
| --- | --- | --- |
| 1 | Download and split the text into works, acts, scenes, speakers, stage directions | done |
| 2 | Tokenizer (elisions, hyphenated words kept whole) | done |
| 3 | Index, trie, stats; `corpus.bin`; `stats` command | done |
| 4 | WASM interface in a Web Worker | done |
| 5 | Trie view (horizontal / radial) | done |
| 6 | Dashboard | done |
| 7 | Tests, performance, polish | done |
| 8 | Streamlined dashboard | done |
| 9 | Any text: open a `.txt` file of your own, checked and shown safely | done |

## Prerequisites

Rust (stable), the `wasm32-unknown-unknown` target, `wasm-pack`, Node.js LTS. `ingest` downloads the text once itself
(with the `ureq` crate).

## Phase 1: build and check the corpus

From the repo root:

```powershell
cargo test                 # tokenizer and segmentation tests (both editions)
cargo run -p ingest        # downloads data/raw/pg100.txt once, then writes data/debug/
```

Options: `--refresh` re-downloads the text, `--input PATH` uses a different file, `--no-dump` skips the debug files.
If every download fails, save the text by hand as `data/raw/pg100.txt`.

### Pinned test texts

Opening a text of one's own is tested on real books: the tests read five more
Gutenberg files, each pinned by its SHA-256 in `crates/ingest/src/texts.rs`: Samuel Butler's prose translations of
the Iliad (#2199) and the Odyssey (#1727), Frankenstein (#84), and Hamlet (#1524) and the Sonnets (#1041) on their own.

```powershell
cargo run --release -p ingest -- --text all     # or --text iliad, odyssey, frankenstein, hamlet, sonnets
```

This downloads each missing file to `data/raw/pgN.txt`, checks its hash (a mismatch is an error: delete the file or
use `--refresh`; if Gutenberg revised the text, update the pin and the tests), builds it the way an upload is built
(size and content checks, then the profile that fits it) and writes its summary and `data/debug/NAME/`. It never
touches `corpus.bin`. `npm run build:data` runs it too.

### Source text and editions

`ingest` tries gutenberg.org first and falls back to the MIT OpenCourseWare copy. The URL used is saved in
`data/raw/pg100.source.txt`. The two sources are different editions, and both are supported:

| | Modern Gutenberg edition | 1994 World Library edition (MIT copy) |
| --- | --- | --- |
| Works | 44: all plays, sonnets and poems | 38: 36 plays, the Sonnets, A Lover's Complaint |
| Missing | — | Pericles, The Two Noble Kinsmen, Venus and Adonis, The Rape of Lucrece, The Passionate Pilgrim, The Phoenix and the Turtle |
| Layout | speaker on its own line, `[_Exit._]` | indented `NAME. speech` inline, right-aligned `Exit`, abbreviations like `Ham.` |
| Terms | public domain | the repeated notice allows personal, non-commercial use only |

The app uses the modern edition; the tests and CI are pinned to one copy of it by its SHA-256 (see `CORPUS_URL` in
`.github/workflows/ci.yml`). If `ingest` fell back to the 1994 edition, run `cargo run -p ingest -- --refresh` once
gutenberg.org is reachable. The 1994 edition is still segmented correctly, but the snapshot and smoke tests expect
the modern one.

Then read `data/debug/summary.txt`:

- **PER WORK**: every work should have sensible acts / scenes / speaker counts. Plays with 0 acts or very high
  `unattr` (text with no speaker) point to a segmentation problem.
- **PLAY LAYOUTS**: the indentation detected for each play (the 1994 edition varies by play).
- **WARNINGS**: titles not found, plays without a Dramatis Personæ, unclosed brackets.
- **REVIEW** sections: one-speech speakers (misdetected capitalized lines?), the first words of stage directions,
  indented lines treated as speech (missed directions?), and text with no speaker.

Each `data/debug/NN-work.txt` shows every piece of the work with its kind
(`T` text, `S` speaker, `D` direction, `H` heading, `FM` front matter), act.scene, and speaker.

## Phase 3: query from the terminal

`cargo run -p ingest` also writes `web/public/corpus.bin` (about 9 MB), the file the browser will load. The commands
below read that same file, so what they print is what the dashboard will show. Add `--release` for speed.

```powershell
cargo run --release -p ingest -- stats love            # word statistics + first 10 concordance lines
cargo run --release -p ingest -- stats lov             # not a word, so a prefix: all 54 words starting "lov"
cargo run --release -p ingest -- stats exeunt --stage  # include speaker names and stage directions
cargo run --release -p ingest -- stats love --json     # the JSON the browser will receive
cargo run --release -p ingest -- stats loev            # not found: "Did you mean: love?"
cargo run --release -p ingest -- complete self-        # most frequent words starting with "self-"
```

What `stats` reports:

- **Occurrences**: count, rate per million words, frequency rank and top-% of the vocabulary.
- **Spread**: works it appears in; Gries' DP dispersion (0 = spread like the corpus, 1 = concentrated);
  unique-to-one-work
  and hapax (occurs once) flags; first and last occurrence.
- **Trie**: depth, how many words start with it, longest extension, sibling branches, share of its parent prefix.
- **By genre / by work**: counts and rates per 10,000 words (works carry approximate composition years for a timeline).
- **Speakers**: who says it most, and who says it most often relative to how much they speak (≥ 1,000 words).
- **Collocates**: words within 4 words of it more often than chance (log-likelihood), with and without function words.
- **Position within plays**: 20-bin histogram from the start to the end of each play.
- **Concordance**: each occurrence in its source line, with work, act.scene, speaker and line number.

## Run the explorer

```powershell
cd web
npm install
npm run build:data   # ingest (corpus.bin) + wasm-pack build (web/src/wasm)
npm run dev          # http://localhost:5173
```

The page loads `corpus.bin` into the WASM module in a Web Worker (about 0.4 s) and draws the trie around the
search word. Type a word or prefix (`/` focuses the search box); click a node to search its prefix, or a **+N** stub
to show hidden branches; drag and scroll to pan and zoom. "Stage text" also counts speaker names and stage directions,
and the layout toggle switches between a horizontal and a radial tree. One line above the trie sums the search up
(occurrences, rank, works); before a search it gives the corpus's size and its author and translator when known
(from a Gutenberg header's `Author:` and `Translator:` lines). Below the places, with or without a search, the
dashboard lists the corpus's 5 most frequent words (leaving out function words such as "the" and "and", like "Often
near") with their occurrences and rate per 10,000 words; its Most / Least switch shows the 5 least frequent instead (the
first words in the text that occur only once, and how many more do). Beside it (below on narrow screens)
the dashboard shows the words it is often near, five lines from different works (with "Show all lines" for the full,
paged concordance) and the works that use it most. Speakers, position in the play, use over time, the
rank–frequency curve and a histogram of word frequencies (how many words occur once, twice, 3–4 times…) are under
"More statistics". The histogram is self-contained; `web/src/freq-histogram.ts` lists what to delete to remove it.
Click any word to search it. The URL keeps the state: `?w=love&stage=0&layout=h`.

**Open a text…** explores a plain text file of your own instead (`.txt`, UTF-8, up to 15 MB): a Project Gutenberg
book, for example. Sections are found from its headings (`CHAPTER IV.`, `BOOK I`, `Letter 2`…); a Shakespeare play or
the Sonnets are read as Shakespeare. For a book the dashboard shows the word's rate in each section ("By section", in
the order of the text) and "Position in the text" instead of the works, speakers and years. Anything that isn't plain
text, such as a .docx, PDF or program renamed `.txt`, is refused with the reason (see below). The text stays in the
page: it is not uploaded anywhere, not kept in the URL, and gone on reload. **Back to Shakespeare** returns to the
complete works.

### How an opened file is kept safe

A file from anywhere is treated as hostile. Each layer stands on its own, so one mistake doesn't open the page:

1. **The page** (`web/src/upload.ts`) refuses a file before reading it when its name isn't `.txt`, it is empty or it
   is over 15 MB; then it reads the first bytes and refuses other formats renamed `.txt` (ZIP, so also .docx and
   .epub, PDF, RTF, old Office files, images, programs, archives, UTF-16) and binary data, and requires valid UTF-8.
2. **The worker** (`web/src/worker.ts`) checks every request with Zod: a text is one byte array of at most 15 MB.
3. **Rust** (`crates/corpus/src/input.rs`) checks again and bounds the work before indexing anything: at most 15 MB,
   UTF-8, no control characters but tab and form feed, lines of at most 100,000 characters, at most 8 combining marks
   in a row, at most 4 million words, 200,000 distinct words and 1 million characters of vocabulary. It removes
   invisible and direction-changing characters (BOM, zero-width, soft hyphen, bidi controls). Words over 100
   characters are skipped with a warning. A refusal says why, and the page stays on the text it had. These checks are
   tested with hostile and randomly generated inputs (`input_hostile.rs`, `input_fuzz.rs`), and crafted 14 MB texts
   build in under 4 seconds (timed natively).
4. **Shown only as text.** Everything from a file (title, section names, lines, warnings) is set with `textContent`
   or escaped; `web/test/no-html.test.ts` puts markup in every such field and checks no element comes of it.
5. **A strict Content-Security-Policy** in `index.html`: scripts only from the site itself (no inline script, no
   `eval`), nothing loaded from or sent to another site, no `<base>`, no form submission. Even markup that got through
   could not run a script. `web/e2e/csp.spec.ts` checks the app runs under it and an injected script is blocked.
6. **Nothing is kept.** The text lives in the worker's memory for that tab only; replacing it frees the old one.

In the browser console, `window.api` is the client from `web/src/api.ts`:

```js
await api.stats("love")        // same numbers as `ingest -- stats love`
await api.kwic("love", false, 0, 10)
await api.complete("self-")
await api.trieView("love")     // the focused trie subtree for the visualization
await api.loadText(new TextEncoder().encode(text))  // explore any text instead (checked and cleaned in Rust)
await api.useShakespeare()     // back to the complete works
```

## Tests

```powershell
cargo test                          # Rust: corpus, real-corpus snapshots, pinned texts, uploads, Explorer
wasm-pack test --node crates/wasm   # Explorer compiled to WebAssembly
cd web
npm test                            # Vitest unit tests
npm run test:e2e                    # Playwright: the page, opening and refusing files, the CSP (Microsoft Edge)
npm run lint                        # ESLint, html-validate, Biome (CSS), markdownlint and actionlint
npm run crap                        # CRAP score below 6 for every Rust and TypeScript function
npm run check                       # everything: all linters incl. clippy, all tests, CRAP, the WASM and the production build
```

### CRAP analysis

CRAP (Change Risk Anti-Patterns) combines a function's complexity with how much of it the tests cover:
`complexity² × (1 − coverage)³ + complexity`. Every function must score below 6: a fully tested function scores its
complexity, so functions stay at complexity 5 or less and have tests (untested code could only be trivial).
`npm run crap:rust` measures coverage of the whole workspace with `cargo llvm-cov` and scores it with crap4rs
(cognitive complexity); `npm run crap:ts` measures `src/` with the Vitest tests and scores it with crap4ts (cyclomatic
complexity; anonymous callbacks are not scored, and a signature split over several lines isn't matched to its
coverage, so signatures stay on one line). Both print only the worst functions; extra arguments go to the tool, e.g.
`npm run crap:rust -- --top 20`. The Rust side needs two tools:

```powershell
cargo install cargo-llvm-cov crap4rs --locked
```

(`rust-toolchain.toml` already installs the `llvm-tools-preview` component they need.)

Every code change runs `npm run check` (from `web/`) and is committed only when it passes; see "Change process" in
`claude/plan.md`. GitHub Actions (`.github/workflows/ci.yml`) runs the same linters and tests on pull requests to `main`
and on pushes to `main`, with the tests on Ubuntu and Windows (and macOS on pushes to `main`; the CRAP analysis on
Ubuntu); it downloads the pinned copy of the modern edition and the pinned test texts and checks their hashes, because
the tests depend on their exact text. `audit.yml` reports npm and Cargo security advisories without blocking, and
Dependabot proposes dependency updates weekly. The Rust version is pinned in `rust-toolchain.toml`. Linting the
workflows locally needs actionlint (`winget install rhysd.actionlint`).

The real-corpus tests read `web/public/corpus.bin` (run `npm run build:data` first). After an intended change to
the trie view or the edition, accept new snapshots with `UPDATE_EXPECT=1 cargo test -p corpus --test real_corpus`.

## Counting rules

- Counted by default: spoken text in plays, and the poems.
- Toggle adds: speaker names (`HAMLET.`) and stage directions (`Enter …`, `[_Aside._]`).
- Never counted: titles, years, bylines, act/scene headings and locations, sonnet numbers, capitalized dedications and
  song titles, each play's contents list and Dramatis Personæ, and the 1994 edition's copyright notices.
- Words are lowercased. `’tis`, `o’er`, `th’` keep their apostrophes; `self-love` and `by-and-by` stay one word;
  `--` splits words. The 1994 edition writes some dashes as a single hyphen (`pity-they are virtues`); a hyphen
  followed by a clause-starting word (`they`, `and`, `the`, …) or by a capital is treated as a dash.
- Songs inside plays count as spoken text. Speaker names are kept as the edition writes them (the 1994 edition
  abbreviates some, e.g. `Ham.` in Hamlet).
- An opened text that isn't Shakespeare is one work, split into sections at headings set off by blank lines
  (`BOOK I.`, `Chapter 12`, `Letter 4`: a word such as book, chapter, letter, part, canto and a number), or into up
  to 10 equal parts when it has none. Not counted: the Gutenberg header and licence, everything before the first
  section (title page, contents, prefaces), notes or an index after the last, headings and `[Illustration]` lines.
  A Shakespeare play or the Sonnets on their own are recognized and read as Shakespeare.

## Layout

```text
crates/corpus   segmentation (profile.rs picks Shakespeare's or generic.rs), input.rs (checks for opened files),
                tokenizer, corpus.bin format, index, sections, trie, stats, JSON; no IO (serde, postcard)
crates/ingest   CLI: download, run the pipeline, debug dump, write web/public/corpus.bin; stats / complete;
                --text: the pinned test texts (texts.rs)
crates/wasm     wasm-bindgen wrapper (Explorer); built into web/src/wasm by wasm-pack
                examples/hyphens.rs: hyphenated-word report for checking the dash rule
web/            Vite + TypeScript + D3 / Observable Plot front end: main.ts, trie-chart.ts, dashboard.ts,
                more-stats.ts, summary-line.ts, widgets.ts, upload.ts, state.ts, format.ts, worker.ts, api.ts,
                types.ts; test/ (Vitest), e2e/ (Playwright)
data/raw        downloaded texts (git-ignored)
data/debug      segmentation dump (git-ignored)
web/public/corpus.bin   generated corpus for the browser (git-ignored)
web/src/wasm            generated WASM package (git-ignored)
```

Work metadata (genre, approximate year) lives in `crates/corpus/src/works.rs`.

## License

The code is under the MIT License (see `LICENSE`), as `Cargo.toml` declares. It does not cover the texts: the
Shakespeare edition and the pinned test texts (Samuel Butler's 1898 and 1900 translations of the Iliad and the
Odyssey, Frankenstein, Hamlet, the Sonnets) are public domain in the United States, from Project Gutenberg. The
repository holds only two short excerpts of them, as test fixtures in `crates/corpus/tests/fixtures/`; the full texts
and `corpus.bin` are downloaded and built locally. "Project Gutenberg" is a trademark: anyone publishing the texts
themselves should keep Project Gutenberg's license with them or remove the name.
