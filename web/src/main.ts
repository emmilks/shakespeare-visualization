import "./style.css";
import { Api } from "./api";
import { readState, writeState, type AppState, type Layout } from "./state";
import type { Dashboard } from "./dashboard";
import { esc, fmt } from "./format";
import { describeView, mergeExpansion, TrieChart } from "./trie-chart";
import type { NotFound, Stats, Summary, TrieNode, TrieView } from "./types";

const api = new Api();
// Kept on window for trying queries from the console, e.g. `await api.stats("love")`.
(window as unknown as { api: Api }).api = api;

const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const form = $<HTMLFormElement>("#search");
const input = $<HTMLInputElement>("#q");
const datalist = $<HTMLDataListElement>("#completions");
const stageBox = $<HTMLInputElement>("#stage");
const info = $<HTMLElement>("#info");
const trieText = $<HTMLElement>("#trie-text");
const layoutButtons = [...document.querySelectorAll<HTMLButtonElement>("[data-layout]")];


let state: AppState = readState();
let view: TrieView | null = null;
let summary: Summary | null = null;
let seq = 0;

const chart = new TrieChart($("#chart"), {
  search: (prefix) => search(prefix, true),
  expand: (node) => void expand(node),
});

// The dashboard (and Observable Plot) loads in its own chunk, after the trie.
let dashboard: Dashboard | null = null;
let lastStats: Stats | NotFound | null = null;
const dashboardReady = import("./dashboard").then(({ Dashboard }) => {
  dashboard = new Dashboard($("#dash"), api, {
    search: (word) => {
      search(word, true);
      window.scrollTo({ top: 0, behavior: "smooth" });
    },
  });
  return dashboard;
});

/** Keeps the text version of the trie (also the SVG's description) in step with the drawing. */
function describeTrie(v: TrieView): void {
  trieText.replaceChildren(...describeView(v).map((line) => Object.assign(document.createElement("p"), { textContent: line })));
}

function syncControls(): void {
  if (document.activeElement !== input) input.value = state.w;
  stageBox.checked = state.stage;
  for (const b of layoutButtons) b.setAttribute("aria-checked", String(b.dataset.layout === state.layout));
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
  lastStats = s;
  dashboard?.show(s, state.stage);
  writeState(state, push);
  document.title = w.trim() ? `${w.trim()} — Shakespeare Trie Explorer` : "Shakespeare Trie Explorer";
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

function wordButton(w: string): string {
  return `<button type="button" class="link-button" data-word="${esc(w)}">${esc(w)}</button>`;
}

function renderInfo(v: TrieView, s: Stats | NotFound | null): void {
  const mode = state.stage ? "all text" : "spoken text";
  if (!s) {
    const total = summary ? fmt(summary.vocab_size[state.stage ? 1 : 0]) : "";
    info.innerHTML = `All ${total} words (${mode}). Type a word or prefix, or click a branch.`;
    return;
  }
  if (!s.found) {
    let html = `<b>“${esc(s.query)}”</b> is not in the corpus (${mode})`;
    if (s.stage_only) html += `; it only occurs in speaker names or stage directions — <button type="button" class="link-button" data-stage="1">include stage text</button>`;
    html += ".";
    if (s.suggestions.length) html += ` Did you mean ${s.suggestions.map(wordButton).join(", ")}?`;
    if (v.target_prefix) html += ` The trie shows the longest matching prefix, <b>“${esc(v.target_prefix)}”</b>.`;
    info.innerHTML = html;
    return;
  }
  const words = s.trie.words_with_prefix;
  if (s.is_word) {
    const rank = s.rank ? ` · rank ${fmt(s.rank)} of ${fmt(s.vocab_size)}` : "";
    const ext = words > 1 ? ` · ${fmt(words - 1)} longer word${words === 2 ? "" : "s"} start with it` : "";
    info.innerHTML = `<b>${esc(s.query)}</b> · ${fmt(s.frequency)} occurrence${s.frequency === 1 ? "" : "s"}${rank} · in ${s.works_containing} of ${summary?.works.length ?? "?"} works${ext}`;
  } else {
    const top = s.words.slice(0, 6).map(([w]) => wordButton(w)).join(", ");
    info.innerHTML = `<b>${esc(s.query)}…</b> · prefix of ${fmt(s.distinct_words)} words · ${fmt(s.frequency)} occurrences · most frequent: ${top}`;
  }
}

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

for (const b of layoutButtons) {
  b.addEventListener("click", () => {
    state = { ...state, layout: b.dataset.layout as Layout };
    syncControls();
    if (view) chart.render(view, state.layout, true);
    writeState(state, true);
  });
}

$("#fit").addEventListener("click", () => chart.fit(0));

info.addEventListener("click", (ev) => {
  const b = (ev.target as HTMLElement).closest<HTMLButtonElement>("button");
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
    console.info("corpus loaded", { totalMs: Math.round(performance.now() - t0), ...load });
    await update(false);
    const d = await dashboardReady;
    d.setSummary(summary);
    d.show(lastStats, state.stage);
  })
  .catch((e: Error) => {
    info.textContent = `Failed to load the corpus: ${e.message}. Run "npm run build:data" in web/ first.`;
  });
