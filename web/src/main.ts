import "./style.css";
import { Api } from "./api";
import { parseLayout, readState, writeState, type AppState } from "./state";
import { Dashboard } from "./dashboard";
import { fmt } from "./format";
import { corpusLine, notFoundLine, statsLine, uploadLine } from "./summary-line";
import { describeView, mergeExpansion, TrieChart } from "./trie-chart";
import type { NotFound, Stats, Summary, TrieNode, TrieView } from "./types";
import { readUpload } from "./upload";

const api = new Api();
declare global {
  interface Window {
    /** Kept on window for trying queries from the console, e.g. `await api.stats("love")`. */
    api: Api;
  }
}
window.api = api;

/** The page element matching `sel`; index.html always has it. */
function $<T extends HTMLElement>(sel: string): T {
  const el = document.querySelector<T>(sel);
  if (!el) throw new Error(`index.html has no ${sel}`);
  return el;
}
const form = $<HTMLFormElement>("#search");
const input = $<HTMLInputElement>("#q");
const datalist = $<HTMLDataListElement>("#completions");
const stageBox = $<HTMLInputElement>("#stage");
const info = $<HTMLElement>("#info");
const trieText = $<HTMLElement>("#trie-text");
const layoutRadios = [...document.querySelectorAll<HTMLInputElement>("input[name='layout']")];
const heading = $<HTMLElement>("h1");
const uploadInput = $<HTMLInputElement>("#upload");
const backButton = $<HTMLButtonElement>("#back");
const status = $<HTMLElement>("#corpus-status");
const SHAKESPEARE = "Shakespeare Trie Explorer";
let state: AppState = readState();
let view: TrieView | null = null;
let summary: Summary | null = null;
let seq = 0;

const chart = new TrieChart($("#chart"), {
  search: (prefix) => search(prefix, true),
  expand: (node) => void expand(node),
});

// The dashboard is plain HTML; only its "More statistics" charts load Observable Plot, on demand.
const dashboard = new Dashboard($("#dash"), api, {
  search: (word) => {
    search(word, true);
    window.scrollTo({ top: 0, behavior: "smooth" });
  },
});

/** Keeps the text version of the trie (also the SVG's description) in step with the drawing. */
function describeTrie(v: TrieView): void {
  trieText.replaceChildren(
    ...describeView(v).map((line) => Object.assign(document.createElement("p"), { textContent: line })),
  );
}

function syncControls(): void {
  if (document.activeElement !== input) input.value = state.w;
  stageBox.checked = state.stage;
  for (const r of layoutRadios) r.checked = r.value === state.layout;
}

/** Fetches the trie view and stats for the current state and draws them. */
async function update(push: boolean): Promise<void> {
  const my = ++seq;
  const w = state.w;
  const [v, s] = await Promise.all([
    api.trieView(w, state.stage),
    w.trim() ? api.stats(w, state.stage) : Promise.resolve(null),
  ]);
  if (my !== seq) return; // a newer search is on its way
  view = v;
  chart.render(v, state.layout, true);
  describeTrie(v);
  renderInfo(v, s);

  dashboard.show(s, state.stage);
  writeState(state, push);
  document.title = w.trim() ? `${w.trim()} — ${heading.textContent}` : (heading.textContent ?? SHAKESPEARE);
}

function search(w: string, push: boolean): void {
  state = { ...state, w };
  input.value = w;
  void update(push);
}

async function expand(node: TrieNode): Promise<void> {
  if (!view) return;
  const shown = node.children.length;
  const ex = await api.expand(node.id, state.stage, shown + 8, view.target);
  if (!view || "error" in ex) return;
  mergeExpansion(view, ex);
  chart.render(view, state.layout, false);
  describeTrie(view);
}

/** Corpus totals for no search, "not found" with suggestions, or the search's headline numbers. */
function renderInfo(v: TrieView, s: Stats | NotFound | null): void {
  if (!s) info.innerHTML = corpusLine(summary, state.stage);
  else if (!s.found) info.innerHTML = notFoundLine(s, state.stage, v.target_prefix);
  else info.innerHTML = statsLine(s, summary?.works.length ?? s.by_work.length);
}

// --- Uploaded texts -----------------------------------------------------------

/** Shows `text` under the controls, as text (it can quote a file name or title); `error` marks a refusal. */
function showStatus(text: string, error = false): void {
  status.textContent = text;
  status.hidden = !text;
  status.classList.toggle("error", error);
}

/** Puts the page on the corpus `s` describes, an uploaded text or Shakespeare's, and searches again. */
function useCorpus(s: Summary, uploaded: boolean): void {
  summary = s;
  dashboard.setSummary(s);
  backButton.hidden = !uploaded;
  heading.textContent = uploaded ? `Trie Explorer: ${s.works[0]?.short ?? "your text"}` : SHAKESPEARE;
  view = null;
  chart.reset();
  void update(false);
}

/** Checks `file` here, has the worker check and build it, and switches to it; a refusal leaves the page as it was. */
async function openFile(file: File): Promise<void> {
  uploadInput.disabled = true;
  showStatus(`Reading ${file.name}…`);
  try {
    const s = await api.loadText(await readUpload(file));
    useCorpus(s, true);
    showStatus(uploadLine(s, file.name));
  } catch (e) {
    showStatus(`${file.name} was not opened. ${e instanceof Error ? e.message : String(e)}`, true);
  } finally {
    uploadInput.disabled = false;
  }
}

uploadInput.addEventListener("change", () => {
  const file = uploadInput.files?.[0];
  uploadInput.value = ""; // so choosing the same file again opens it again
  if (file) void openFile(file);
});

backButton.addEventListener("click", () => {
  api
    .useShakespeare()
    .then((s) => {
      useCorpus(s, false);
      showStatus("");
    })
    .catch((e: unknown) => showStatus(`Could not go back to Shakespeare: ${String(e)}`, true));
});

// --- Controls ---------------------------------------------------------------

let typing: number | undefined;
input.addEventListener("input", () => {
  clearTimeout(typing);
  typing = window.setTimeout(async () => {
    state = { ...state, w: input.value };
    void update(false);
    const items = input.value.trim() ? await api.complete(input.value, 8, state.stage) : [];
    datalist.replaceChildren(
      ...items.map((c) => Object.assign(document.createElement("option"), { value: c.word, label: fmt(c.count) })),
    );
  }, 120);
});

form.addEventListener("submit", (ev) => {
  ev.preventDefault();
  clearTimeout(typing);
  search(input.value, true);
});

stageBox.addEventListener("change", () => {
  state = { ...state, stage: stageBox.checked };
  void update(true);
});

for (const r of layoutRadios) {
  r.addEventListener("change", () => {
    if (!r.checked) return;
    state = { ...state, layout: parseLayout(r.value) };
    syncControls();
    if (view) chart.render(view, state.layout, true);
    writeState(state, true);
  });
}

$("#fit").addEventListener("click", () => chart.fit(0));

info.addEventListener("click", (ev) => {
  const b = ev.target instanceof Element ? ev.target.closest<HTMLButtonElement>("button") : null;
  if (!b) return;
  if (b.dataset.word) search(b.dataset.word, true);
  if (b.dataset.stage) {
    state = { ...state, stage: true };
    syncControls();
    void update(true);
  }
});

document.addEventListener("keydown", (ev) => {
  if (ev.key === "/" && document.activeElement !== input) {
    ev.preventDefault();
    input.focus();
    input.select();
  }
});

window.addEventListener("popstate", () => {
  state = readState();
  syncControls();
  void update(false);
});

// --- Start ------------------------------------------------------------------

syncControls();
const t0 = performance.now();
api.ready
  .then(async (load) => {
    summary = await api.summary();
    dashboard.setSummary(summary);
    console.info("corpus loaded", { totalMs: Math.round(performance.now() - t0), ...load });
    await update(false);
  })
  .catch((e: unknown) => {
    const message = e instanceof Error ? e.message : String(e);
    info.textContent = `Failed to load the corpus: ${message}. Run "npm run build:data" in web/ first.`;
  });
