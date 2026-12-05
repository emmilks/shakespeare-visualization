// The streamlined dashboard beside the trie (Phase 8): the words a search
// travels with, a few real lines, and where it is used. Everything else sits in
// a closed "More statistics" area whose charts (and Observable Plot) load the
// first time it is opened.

import type { Api } from "./api";
import { cap, esc, fmt, fmt1, fmtRate, place, plural } from "./format";
import type { Genre, Kwic, KwicEntry, NotFound, SectionCount, Stats, Summary, TopWord, WorkInfo } from "./types";
import { barList, panel, type BarItem } from "./widgets";

export interface DashboardEvents {
  search(word: string): void;
}

export const GENRES: Genre[] = ["comedy", "history", "tragedy", "romance", "poetry"];
export const genreColor = (g: Genre) => {
  const i = GENRES.indexOf(g);
  return i < 0 ? "var(--muted)" : `var(--series-${i + 1})`;
};

const SAMPLE = 5;
const PAGE = 20;
const TOP_WORKS = 10;
/** An uploaded text with more sections than this lists its top 10 first, like the works. */
const MAX_SECTIONS = 30;
const CHIPS = 8;
const MORE_KEY = "dash.moreOpen";

export interface WorkRow {
  work: WorkInfo;
  count: number;
  per10k: number;
}

/** Sections that contain the query, highest rate first (ties: in reading order), at most `n`. */
export function topSections(rows: SectionCount[], n: number): SectionCount[] {
  return rows
    .filter((r) => r.count > 0)
    .sort((a, b) => b.per_10k - a.per_10k || a.section - b.section)
    .slice(0, n);
}

/** Works that contain the query, highest rate first (ties: more occurrences first). */
export function worksByRate(s: Stats, works: WorkInfo[]): WorkRow[] {
  return s.by_work
    .filter((d) => d.count > 0 && works[d.work])
    .map((d) => ({ work: works[d.work], count: d.count, per10k: d.per_10k }))
    .sort((a, b) => b.per10k - a.per10k || b.count - a.count);
}

type MoreModule = typeof import("./more-stats");

function readMoreOpen(): boolean {
  try {
    return sessionStorage.getItem(MORE_KEY) === "1";
  } catch {
    return false;
  }
}

function writeMoreOpen(open: boolean): void {
  try {
    sessionStorage.setItem(MORE_KEY, open ? "1" : "0");
  } catch {
    /* storage unavailable: the area just starts closed next time */
  }
}

export class Dashboard {
  private summary: Summary | null = null;
  private stats: Stats | null = null;
  private stage = false;
  private seq = 0;
  private allLines = false;
  private allWorks = false;
  private kwicOffset = 0;
  private more: MoreModule | null = null;
  /** The word list shows the least frequent words instead of the most frequent. */
  private rare = false;
  private width = 0;

  constructor(
    private el: HTMLElement,
    private api: Api,
    private events: DashboardEvents,
  ) {
    el.addEventListener("click", (ev) => this.onClick(ev));
    el.addEventListener("change", (ev) => this.onChange(ev));
    new ResizeObserver(() => {
      const w = this.el.clientWidth;
      if (this.width && Math.abs(w - this.width) > 24) this.drawMore();
      this.width = w;
    }).observe(el);
  }

  setSummary(s: Summary): void {
    this.summary = s;
  }

  /** Shows the dashboard for a search result (`null` = no search). */
  show(result: Stats | NotFound | null, stage: boolean): void {
    this.seq++;
    this.stage = stage;
    this.allLines = false;
    this.allWorks = false;
    this.kwicOffset = 0;
    this.stats = result?.found ? result : null;
    this.el.scrollTop = 0;
    if (this.stats) this.showStats(this.stats);
    else this.el.innerHTML = emptyNotice(this.isBook()) + this.topWords();
  }

  /**
   * The corpus's most (or, switched, least) frequent words without function words, with their count and rate; a click
   * searches one. Shown with or without a search.
   */
  private topWords(): string {
    const s = this.summary;
    if (!s) return "";
    const m = Number(this.stage);
    const words = (this.rare ? s.rare_words : s.top_words)[m];
    if (!words.length) return "";
    const sub = `Occurrences per 10,000 words (${["spoken text", "all text"][m]}), leaving out words like “the” and “and”`;
    const body = orderSwitch(this.rare) + wordBars(words, s.top_words[m]) + onceNote(this.rare, s.once[m], words);
    return panel("top", this.rare ? "Least frequent words" : "Most frequent words", sub, body);
  }

  /** Switches the word list between the most and least frequent words, keeping the focus on the switch. */
  private setRare(rare: boolean): void {
    const el = this.el.querySelector("#p-top");
    if (rare === this.rare || !el) return;
    this.rare = rare;
    el.outerHTML = this.topWords();
    this.el.querySelector<HTMLInputElement>("#p-top input:checked")?.focus();
  }

  /** An uploaded text: one work, counted section by section, without speakers or genres. */
  private isBook(): boolean {
    return this.summary?.profile === "generic";
  }

  private showStats(s: Stats): void {
    const open = readMoreOpen();
    this.el.innerHTML = [
      this.chips(s),
      panel("lines", "In context", "", `<div class="lines"><p class="empty">Loading lines…</p></div>`),
      panel("works", this.isBook() ? "By section" : "Where it’s used", this.placesSub(s), this.places(s)),
      this.topWords(),
      moreArea(open),
    ].join("");
    const more = this.el.querySelector<HTMLDetailsElement>("#more");
    more?.addEventListener("toggle", () => this.onToggleMore(more.open));
    this.width = this.el.clientWidth;
    void this.loadLines();
    if (open) void this.loadMore();
  }

  private onToggleMore(isOpen: boolean): void {
    writeMoreOpen(isOpen);
    if (isOpen) void this.loadMore();
  }

  // --- Often near -------------------------------------------------------------

  private chips(s: Stats): string {
    const list = s.collocates.slice(0, CHIPS);
    if (!list.length) return "";
    const chips = list
      .map(
        (c) =>
          `<li><button type="button" class="chip" data-word="${esc(c.word)}" title="${esc(`${c.word}: ${plural(c.together, "time")} within 4 words of “${s.query}”`)}">${esc(c.word)}</button></li>`,
      )
      .join("");
    return `<section class="near" aria-labelledby="near-h"><h2 id="near-h">Often near</h2><ul class="chips">${chips}</ul></section>`;
  }

  // --- In context ---------------------------------------------------------------

  /** A few sample lines, or all lines a page at a time. */
  private async loadLines(): Promise<void> {
    const s = this.stats;
    if (!s) return;
    const asked = this.linesKey();
    const all = this.allLines;
    const k = await this.fetchLines(s.query, all);
    // A newer search, toggle or page may have asked for other lines meanwhile.
    if (asked !== this.linesKey() || !("entries" in k)) return;
    this.showLines(k, all);
  }

  /** The current page of all lines, or a sample. */
  private fetchLines(query: string, all: boolean): Promise<Kwic | NotFound> {
    if (all) return this.api.kwic(query, this.stage, this.kwicOffset, PAGE);
    return this.api.kwicSample(query, this.stage, SAMPLE);
  }

  private showLines(k: Kwic, all: boolean): void {
    const body = this.el.querySelector("#p-lines .body");
    if (body) body.innerHTML = all ? this.fullLines(k) : this.sampleLines(k);
  }

  /** Which lines are wanted now: the search, all or a sample, and the page. */
  private linesKey(): string {
    return `${this.seq}:${this.allLines}:${this.kwicOffset}`;
  }

  /** "Hamlet 3.1", "Sonnets 18"; in an uploaded text, the section's name ("Chapter 3"). */
  private where(e: KwicEntry): string {
    const section = this.isBook() && this.stats?.by_section.find((r) => r.section === e.location.scene);
    if (section) return section.name;
    return place({ ...e.location, speaker: null }, this.summary?.works[e.location.work]).replace(
      / \(line [\d,]+\)$/,
      "",
    );
  }

  private line(e: KwicEntry): string {
    const speaker = e.location.speaker ? ` · <span class="speaker">${esc(e.location.speaker)}</span>` : "";
    return `<li class="sample">
      <p class="sample-text">${esc(e.before)}<mark>${esc(e.matched)}</mark>${esc(e.after)}</p>
      <p class="sample-where">${esc(this.where(e))}${speaker} <span class="line-no">line ${fmt(e.location.line_number)}</span></p>
    </li>`;
  }

  private sampleLines(k: Kwic): string {
    const more =
      k.total > k.entries.length
        ? `<button type="button" class="text-button" data-all-lines>Show all ${plural(k.total, "line")}</button>`
        : "";
    return `<ol class="samples">${k.entries.map((e) => this.line(e)).join("")}</ol>${more}`;
  }

  private fullLines(k: Kwic): string {
    const last = Math.min(k.total, k.offset + k.entries.length);
    const pager = `<div class="pager">
      <button type="button" data-page="-1" ${k.offset === 0 ? "disabled" : ""}>‹ Previous</button>
      <span>${fmt(k.offset + 1)}–${fmt(last)} of ${fmt(k.total)}</span>
      <button type="button" data-page="1" ${last >= k.total ? "disabled" : ""}>Next ›</button></div>`;
    return `${pager}<ol class="samples" start="${k.offset + 1}">${k.entries.map((e) => this.line(e)).join("")}</ol>${pager}
      <button type="button" class="text-button" data-all-lines>Show fewer lines</button>`;
  }

  // --- Where it's used / By section -------------------------------------------------

  /** Shakespeare's works by rate, or an uploaded text's sections. */
  private places(s: Stats): string {
    return this.isBook() ? this.sections(s) : this.works(s);
  }

  private placesSub(s: Stats): string {
    const per = "Occurrences per 10,000 words";
    if (!this.isBook()) return `${per}, highest first`;
    return this.sectionsInOrder(s) ? `${per}, in the order of the text` : `${per}, the ${TOP_WORKS} highest first`;
  }

  private works(s: Stats): string {
    const rows = worksByRate(s, this.summary?.works ?? []);
    const shown = this.allWorks ? rows : rows.slice(0, TOP_WORKS);
    return `${genreLegend(shown)}${barList(shown.map(workBar), "Not in any work.")}${this.toggle(rows.length, TOP_WORKS, "works")}`;
  }

  /** Every section in reading order, unless there are many: then the top 10 until "Show all". */
  private sectionsInOrder(s: Stats): boolean {
    return this.allWorks || s.by_section.length <= MAX_SECTIONS;
  }

  private sections(s: Stats): string {
    const rows = this.sectionsInOrder(s) ? s.by_section : topSections(s.by_section, TOP_WORKS);
    const list = barList(rows.map(sectionBar), "This text has no sections.");
    return `${list}${this.toggle(s.by_section.length, MAX_SECTIONS, "sections")}`;
  }

  /** "Show all N works" / "Show top 10", when there are more than `limit` rows. */
  private toggle(n: number, limit: number, noun: string): string {
    if (n <= limit) return "";
    const text = this.allWorks ? `Show top ${TOP_WORKS}` : `Show all ${n} ${noun}`;
    return `<button type="button" class="text-button" data-all-works>${text}</button>`;
  }

  // --- More statistics ------------------------------------------------------------

  private async loadMore(): Promise<void> {
    if (!this.more) this.more = await import("./more-stats");
    this.drawMore();
  }

  private drawMore(): void {
    const body = this.el.querySelector<HTMLElement>("#more[open] .more-body");
    if (body && this.more && this.stats && this.summary)
      this.more.renderMore(body, this.stats, this.summary, this.stage);
  }

  // --- Events -----------------------------------------------------------------------

  private onClick(ev: MouseEvent): void {
    const t = ev.target;
    if (!(t instanceof Element)) return;
    const word = t.closest<HTMLElement>("[data-word]")?.dataset.word;
    if (word !== undefined) return this.events.search(word);
    if (this.stats) this.onControl(t, this.stats);
  }

  /** The word list's Most / Least switch (radio buttons change on a click or an arrow key). */
  private onChange(ev: Event): void {
    const t = ev.target;
    if (t instanceof HTMLInputElement && t.name === "word-order") this.setRare(t.value === "least");
  }

  /** The buttons that change what the dashboard shows. */
  private onControl(t: Element, s: Stats): void {
    const controls: [string, (el: HTMLElement) => void][] = [
      ["[data-all-lines]", () => this.toggleAllLines()],
      ["[data-page]", (el) => this.turnPage(Number(el.dataset.page))],
      ["[data-all-works]", () => this.toggleAllWorks(s)],
    ];
    for (const [selector, act] of controls) {
      const el = t.closest<HTMLElement>(selector);
      if (el) return act(el);
    }
  }

  private toggleAllLines(): void {
    this.allLines = !this.allLines;
    this.kwicOffset = 0;
    void this.loadLines().then(() =>
      this.el.querySelector<HTMLElement>("#p-lines h2")?.scrollIntoView({ block: "nearest" }),
    );
  }

  /** `direction` 1 for the next page, -1 for the previous one. */
  private turnPage(direction: number): void {
    this.kwicOffset = Math.max(0, this.kwicOffset + direction * PAGE);
    void this.loadLines();
  }

  private toggleAllWorks(s: Stats): void {
    this.allWorks = !this.allWorks;
    const body = this.el.querySelector("#p-works .body");
    if (body) body.innerHTML = this.places(s);
    const sub = this.el.querySelector("#p-works .sub");
    if (sub) sub.textContent = this.placesSub(s);
    this.el.querySelector<HTMLElement>("#p-works [data-all-works]")?.focus();
  }
}

function emptyNotice(book: boolean): string {
  const where = book ? "where the text uses it" : "where Shakespeare uses it";
  return `<p class="notice">Search a word to see the lines it appears in, the words it keeps company with, and ${where}.</p>`;
}

/** The closed (or remembered open) "More statistics" area; its charts load on first open. */
function moreArea(open: boolean): string {
  return `<details class="more" id="more"${open ? " open" : ""}><summary>More statistics</summary><div class="more-body"><p class="empty">Loading…</p></div></details>`;
}

function workBar(r: WorkRow): BarItem {
  return {
    label: r.work.short,
    sub: plural(r.count, "time"),
    value: r.per10k,
    display: fmt1(r.per10k),
    title: `${r.work.title} (${cap(r.work.genre)}${r.work.year ? `, ${r.work.year}` : ""}): ${plural(r.count, "occurrence")}, ${fmt1(r.per10k)} per 10,000 words`,
    color: genreColor(r.work.genre),
  };
}

/** The word list's bars, on the most frequent word's scale, so the least frequent words show as slivers. */
function wordBars(words: TopWord[], top: TopWord[]): string {
  return barList(words.map(topWordBar), "", top.at(0)?.per_10k);
}

function topWordBar(t: TopWord): BarItem {
  return {
    label: t.word,
    sub: plural(t.count, "time"),
    value: t.per_10k,
    display: fmtRate(t.per_10k),
    title: `${t.word}: ${plural(t.count, "occurrence")}, ${fmtRate(t.per_10k)} per 10,000 words`,
    word: t.word,
  };
}

/** The Most / Least switch of the word list: radio buttons styled like the trie's layout switch. */
function orderSwitch(rare: boolean): string {
  const option = (value: string, on: boolean) =>
    `<label><input type="radio" name="word-order" value="${value}"${on ? " checked" : ""}> ${cap(value)}</label>`;
  return `<fieldset class="segmented word-order"><legend class="visually-hidden">Show the</legend>${option("most", !rare)}${option("least", rare)}</fieldset>`;
}

/** Under the least frequent words: how many other words also occur only once. */
function onceNote(rare: boolean, once: number, shown: TopWord[]): string {
  const more = once - shown.filter((t) => t.count === 1).length;
  if (!rare || more <= 0) return "";
  return `<p class="once">${plural(more, "more word")} ${more === 1 ? "occurs" : "occur"} only once.</p>`;
}

function sectionBar(r: SectionCount): BarItem {
  return {
    label: r.name,
    sub: plural(r.count, "time"),
    value: r.per_10k,
    display: fmt1(r.per_10k),
    title: `${r.name}: ${plural(r.count, "occurrence")} in ${plural(r.tokens, "word")}, ${fmt1(r.per_10k)} per 10,000 words`,
  };
}

/** The genres among the shown works, with their bar colors. */
function genreLegend(shown: WorkRow[]): string {
  const present = GENRES.filter((g) => shown.some((r) => r.work.genre === g));
  const items = present.map((g) => `<li><span class="swatch" style="--c:${genreColor(g)}"></span>${cap(g)}</li>`);
  return `<ul class="genre-legend" aria-label="Bar colors">${items.join("")}</ul>`;
}
