// The statistics dashboard beside the trie: KPI tiles, Observable Plot charts,
// clickable bar lists and the paged concordance.

import * as Plot from "@observablehq/plot";
import type { Api } from "./api";
import { cap, clip, esc, fmt, fmt1, fmt2, place, plural } from "./format";
import type { Collocate, Genre, Kwic, NotFound, SpeakerCount, Stats, Summary } from "./types";

export interface DashboardEvents {
  search(word: string): void;
}

const GENRES: Genre[] = ["comedy", "history", "tragedy", "romance", "poetry"];
const GENRE_COLORS = GENRES.map((_, i) => `var(--series-${i + 1})`);
const PAGE = 20;


interface BarItem {
  label: string;
  sub?: string;
  value: number;
  display: string;
  title: string;
  /** Clicking the label searches this word. */
  word?: string;
}

function barList(items: BarItem[], empty: string): string {
  if (!items.length) return `<p class="empty">${esc(empty)}</p>`;
  const max = Math.max(...items.map((d) => d.value)) || 1;
  const rows = items
    .map((d) => {
      const name = `${esc(d.label)}${d.sub ? ` <small>${esc(d.sub)}</small>` : ""}`;
      const label = d.word
        ? `<button type="button" class="bl-label" data-word="${esc(d.word)}">${name}</button>`
        : `<span class="bl-label">${name}</span>`;
      const w = Math.max(0.5, (100 * d.value) / max).toFixed(1);
      return `<li title="${esc(d.title)}">${label}<span class="bl-track"><span class="bl-bar" style="width:${w}%"></span></span><span class="bl-val">${esc(d.display)}</span></li>`;
    })
    .join("");
  return `<ol class="bar-list">${rows}</ol>`;
}

function tile(label: string, value: string, note = ""): string {
  return `<div class="tile"><div class="tile-label">${esc(label)}</div><div class="tile-value">${value}</div>${note ? `<div class="tile-note">${note}</div>` : ""}</div>`;
}

function panel(id: string, title: string, sub: string, body = ""): string {
  return `<section class="panel" id="p-${id}"><header><h2>${esc(title)}</h2>${sub ? `<p class="sub">${sub}</p>` : ""}</header><div class="body">${body}</div></section>`;
}

/** A chart slot plus a collapsible table with the same numbers. */
function chartPanel(id: string, title: string, sub: string, tableHtml = ""): string {
  const t = tableHtml ? `<details class="table-view"><summary>Show as table</summary>${tableHtml}</details>` : "";
  return panel(id, title, sub, `<div class="plot"></div>${t}`);
}

/** An HTML table: the first cell of each row is its header; numbers are right-aligned. */
export function table(headers: string[], rows: (string | number)[][]): string {
  const cell = (v: string | number, i: number) => {
    const text = esc(typeof v === "number" ? fmt2(v) : v);
    const cls = typeof v === "number" ? ` class="num"` : "";
    return i === 0 ? `<th scope="row"${cls}>${text}</th>` : `<td${cls}>${text}</td>`;
  };
  const head = headers.map((h) => `<th scope="col">${esc(h)}</th>`).join("");
  const body = rows.map((r) => `<tr>${r.map(cell).join("")}</tr>`).join("");
  return `<div class="table-scroll"><table class="data"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
}

export class Dashboard {
  private summary: Summary | null = null;
  private stats: Stats | null = null;
  private stage = false;
  private showFunctionWords = false;
  private kwicOffset = 0;
  private seq = 0;
  private width = 0;

  constructor(
    private el: HTMLElement,
    private api: Api,
    private events: DashboardEvents,
  ) {
    el.addEventListener("click", (ev) => this.onClick(ev));
    new ResizeObserver(() => {
      const w = this.el.clientWidth;
      if (Math.abs(w - this.width) > 24 && this.width) this.drawCharts();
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
    this.kwicOffset = 0;
    this.stats = result && result.found ? result : null;
    this.el.scrollTop = 0;
    if (!this.stats) return this.showOverview(result && !result.found ? result : null);
    const s = this.stats;
    const name = s.is_word ? `“${esc(s.query)}”` : `words starting with “${esc(s.query)}”`;
    this.el.innerHTML = [
      `<div class="tiles">${this.tiles(s)}</div>`,
      chartPanel("genre", "By genre", `Occurrences per 10,000 words of ${this.modeName()}`, this.genreTable(s)),
      chartPanel("works", "By work", `Occurrences per 10,000 words, highest first; bars colored by genre`, this.worksTable(s)),
      chartPanel("time", "Over time", `Rate per 10,000 words by approximate year of composition (numbers in the By work table)`),
      chartPanel("position", "Position in the play", `Where ${name} falls between the first and last line of each play`, this.positionTable(s)),
      panel("speakers", "Speakers", `Who says it most, and most often for how much they speak (speakers with ≥ 1,000 words)`, this.speakers(s)),
      panel("colloc", "Collocates", `Words within 4 words of it more often than chance (log-likelihood)`, this.collocates()),
      panel("words", s.is_word ? `Words starting with “${s.query}”` : `Words under “${s.query}”`, "Most frequent first; click to search", `<p class="empty">Loading…</p>`),
      chartPanel("zipf", "Rank and frequency", `Every word in the corpus by rank (log–log)${s.rank ? `; ${name} is number ${fmt(s.rank)} with ${plural(s.frequency, "occurrence")}` : ""}`),
      panel("kwic", "Concordance", "Each occurrence in its line", `<p class="empty">Loading…</p>`),
    ].join("");
    this.width = this.el.clientWidth;
    this.drawCharts();
    void this.loadWords(s);
    void this.loadKwic();
  }

  private modeName(): string {
    return this.stage ? "all text" : "spoken text";
  }

  private showOverview(nf: NotFound | null): void {
    const s = this.summary;
    if (!s) return;
    const m = this.stage ? 1 : 0;
    const msg = nf
      ? `<p class="notice">No statistics: “${esc(nf.query)}” is not in the corpus (${this.modeName()}). Corpus overview:</p>`
      : `<p class="notice">Search a word or prefix to see its statistics. Corpus overview:</p>`;
    this.el.innerHTML = [
      msg,
      `<div class="tiles">${tile("Counted words", fmt(s.tokens[m]))}${tile("Distinct words", fmt(s.vocab_size[m]))}${tile("Works", fmt(s.works.length))}</div>`,
      chartPanel("zipf", "Rank and frequency", "Every word in the corpus by rank (log–log)"),
    ].join("");
    this.width = this.el.clientWidth;
    this.drawCharts();
  }

  private tiles(s: Stats): string {
    const nWorks = this.summary?.works.length ?? s.by_work.length;
    const rank = s.rank
      ? tile("Frequency rank", fmt(s.rank), `top ${s.top_percent! < 1 ? fmt2(s.top_percent!) : fmt1(s.top_percent!)}% of ${fmt(s.vocab_size)} words`)
      : tile("Distinct words", fmt(s.distinct_words), `under the prefix “${esc(s.query)}”`);
    const flags = [
      s.hapax ? "occurs only once (hapax)" : "",
      s.unique_work ? `only in ${esc(s.unique_work)}` : "",
    ].filter(Boolean);
    const loc = (l: Stats["first"]) => (l ? esc(this.place(l)) : "—");
    return [
      tile("Occurrences", fmt(s.frequency), `${fmt1(s.per_million)} per million words`),
      rank,
      tile("Works", `${s.works_containing} <small>of ${nWorks}</small>`, flags.join(" · ")),
      tile("Dispersion (DP)", fmt2(s.dispersion_dp), "0 = even across works, 1 = concentrated"),
      `<p class="firstlast"><b>First</b> ${loc(s.first)} · <b>Last</b> ${loc(s.last)}</p>`,
    ].join("");
  }

  private place(l: NonNullable<Stats["first"]>): string {
    return place(l, this.summary?.works[l.work]);
  }

  private genreTable(s: Stats): string {
    const rows = GENRES.map((g) => s.by_genre.find((d) => d.genre === g))
      .filter((d) => d && d.tokens > 0)
      .map((d) => [cap(d!.genre), d!.count, d!.tokens, d!.per_10k]);
    return table(["Genre", "Occurrences", "Words of text", "Per 10,000"], rows);
  }

  private worksTable(s: Stats): string {
    const works = this.summary?.works ?? [];
    const rows = s.by_work
      .filter((d) => d.tokens > 0)
      .sort((a, b) => b.per_10k - a.per_10k || b.count - a.count)
      .map((d) => {
        const w = works[d.work];
        return [w?.short ?? String(d.work), cap(w?.genre ?? ""), w?.year ? String(w.year) : "—", d.count, d.per_10k];
      });
    return table(["Work", "Genre", "Year", "Occurrences", "Per 10,000"], rows);
  }

  private positionTable(s: Stats): string {
    const n = s.position_histogram.length;
    const rows = s.position_histogram.map((c, i) => [`${fmt((100 * i) / n)}–${fmt((100 * (i + 1)) / n)}%`, c]);
    return table(["Part of the play", "Occurrences"], rows);
  }

  private speakers(s: Stats): string {
    const item = (d: SpeakerCount, byRate: boolean): BarItem => ({
      label: d.name,
      sub: d.work_short,
      value: byRate ? d.per_1k : d.count,
      display: byRate ? fmt1(d.per_1k) : fmt(d.count),
      title: `${d.name} (${d.work_short}): ${plural(d.count, "time")} in ${fmt(d.speaker_words)} words spoken, ${fmt1(d.per_1k)} per 1,000`,
    });
    return `<div class="two-col">
      <div><h3>Most times</h3>${barList(s.top_speakers.map((d) => item(d, false)), "No speakers.")}</div>
      <div><h3>Per 1,000 words they speak</h3>${barList(s.top_speakers_by_rate.map((d) => item(d, true)), "No speakers with 1,000 words or more.")}</div>
    </div>`;
  }

  private collocates(): string {
    const s = this.stats!;
    const list: Collocate[] = (this.showFunctionWords ? s.collocates_all : s.collocates).slice(0, 15);
    const toggle = `<label class="toggle small"><input type="checkbox" data-fw ${this.showFunctionWords ? "checked" : ""}/> Include function words (the, and, of…)</label>`;
    const items = list.map((c) => ({
      label: c.word,
      value: c.ll,
      display: fmt1(c.ll),
      title: `${c.word}: ${plural(c.together, "time")} nearby, ${fmt(c.total)} in all; log-likelihood ${fmt1(c.ll)}`,
      word: c.word,
    }));
    return `${toggle}${barList(items, "No collocates (too few occurrences).")}`;
  }

  private async loadWords(s: Stats): Promise<void> {
    const my = this.seq;
    let items: [string, number][];
    if (s.is_word) {
      const c = await this.api.complete(s.query, 16, this.stage);
      items = c.map((d) => [d.word, d.count]);
    } else items = s.words.slice(0, 16);
    if (my !== this.seq) return;
    const body = this.el.querySelector("#p-words .body");
    if (!body) return;
    body.innerHTML = barList(
      items.map(([w, c]) => ({ label: w, value: c, display: fmt(c), title: `${w}: ${plural(c, "occurrence")}`, word: w })),
      "No words.",
    );
  }

  private async loadKwic(): Promise<void> {
    const s = this.stats;
    if (!s) return;
    const my = this.seq;
    const offset = this.kwicOffset;
    const k = await this.api.kwic(s.query, this.stage, offset, PAGE);
    if (my !== this.seq || offset !== this.kwicOffset || !("entries" in k)) return;
    const body = this.el.querySelector("#p-kwic .body");
    if (body) body.innerHTML = this.kwicHtml(k);
  }

  private kwicHtml(k: Kwic): string {
    if (!k.total) return `<p class="empty">No occurrences.</p>`;
    const rows = k.entries
      .map((e) => {
        const where = esc(this.place({ ...e.location, speaker: null }));
        return `<tr><td class="k-where">${where}${e.location.speaker ? `<br><span class="k-speaker">${esc(e.location.speaker)}</span>` : ""}</td>
          <td class="k-before">${esc(e.before)}</td><td class="k-match"><mark>${esc(e.matched)}</mark></td><td class="k-after">${esc(e.after)}</td></tr>`;
      })
      .join("");
    const last = Math.min(k.total, k.offset + k.entries.length);
    const pager = `<div class="pager">
      <button type="button" data-page="-1" ${k.offset === 0 ? "disabled" : ""}>‹ Previous</button>
      <span>${fmt(k.offset + 1)}–${fmt(last)} of ${fmt(k.total)}</span>
      <button type="button" data-page="1" ${last >= k.total ? "disabled" : ""}>Next ›</button></div>`;
    return `${pager}<div class="kwic-scroll"><table class="kwic"><thead><tr><th>Where</th><th class="k-before">Before</th><th>Match</th><th>After</th></tr></thead><tbody>${rows}</tbody></table></div>${pager}`;
  }

  private onClick(ev: MouseEvent): void {
    const t = ev.target as HTMLElement;
    const word = t.closest<HTMLElement>("[data-word]");
    if (word) return this.events.search(word.dataset.word!);
    const page = t.closest<HTMLButtonElement>("[data-page]");
    if (page && this.stats) {
      this.kwicOffset = Math.max(0, this.kwicOffset + Number(page.dataset.page) * PAGE);
      void this.loadKwic();
      return;
    }
    const fw = t.closest<HTMLInputElement>("input[data-fw]");
    if (fw && this.stats) {
      this.showFunctionWords = fw.checked;
      const body = this.el.querySelector("#p-colloc .body");
      if (body) body.innerHTML = this.collocates();
      body?.querySelector<HTMLInputElement>("input[data-fw]")?.focus();
    }
  }

  // --- Plot charts ---------------------------------------------------------

  private drawCharts(): void {
    const put = (id: string, chart: (Element & { tagName: string }) | null) => {
      const slot = this.el.querySelector(`#p-${id} .plot`);
      if (slot) slot.replaceChildren(...(chart ? [chart] : []));
    };
    const width = (id: string) => this.el.querySelector<HTMLElement>(`#p-${id} .body`)?.clientWidth || 480;
    put("zipf", this.zipf(width("zipf")));
    const s = this.stats;
    if (!s || !this.summary) return;
    put("genre", this.genreChart(s, width("genre")));
    put("works", this.worksChart(s, width("works")));
    put("time", this.timeChart(s, width("time")));
    put("position", this.positionChart(s, width("position")));
  }

  private base(width: number): Plot.PlotOptions {
    return {
      width,
      style: { background: "transparent", fontSize: "11px", color: "var(--fg-2)" },
      color: { domain: GENRES, range: GENRE_COLORS, type: "ordinal" },
    };
  }

  private genreChart(s: Stats, width: number) {
    const data = GENRES.map((g) => s.by_genre.find((d) => d.genre === g)).filter((d) => d && d.tokens > 0);
    return Plot.plot({
      ...this.base(width),
      height: 26 * data.length + 34,
      marginLeft: 70,
      marginRight: 56,
      x: { label: "per 10,000 words", grid: true, nice: true },
      y: { label: null, domain: data.map((d) => d!.genre), tickFormat: cap },
      marks: [
        Plot.barX(data, { x: "per_10k", y: "genre", fill: "genre", rx2: 4, insetTop: 4, insetBottom: 4 }),
        Plot.ruleX([0], { stroke: "var(--axis)" }),
        Plot.text(data, {
          x: "per_10k",
          y: "genre",
          text: (d) => `${fmt1(d.per_10k)} (${fmt(d.count)})`,
          textAnchor: "start",
          dx: 5,
          fill: "var(--fg-2)",
        }),
        Plot.tip(data, Plot.pointerY({
          x: "per_10k",
          y: "genre",
          channels: { Genre: (d) => cap(d.genre), Occurrences: "count", "Words of text": "tokens" },
          format: { Genre: true, y: false, x: (v: number) => fmt2(v), fill: false },
        })),
      ],
    });
  }

  private worksChart(s: Stats, width: number) {
    const works = this.summary!.works;
    const data = s.by_work
      .filter((d) => d.tokens > 0)
      .map((d) => ({ ...d, title: works[d.work].short, genre: works[d.work].genre, year: works[d.work].year }))
      .sort((a, b) => b.per_10k - a.per_10k || b.count - a.count);
    const narrow = width < 480;
    const short = (t: string) => clip(t, narrow ? 16 : 26);
    return Plot.plot({
      ...this.base(width),
      height: 15 * data.length + 60,
      marginLeft: narrow ? 104 : 168,
      marginRight: 40,
      x: { label: "per 10,000 words", grid: true, nice: true, axis: "top" },
      y: { label: null, domain: data.map((d) => d.title), tickFormat: short },
      color: { ...this.base(width).color, legend: true, tickFormat: cap },
      marks: [
        Plot.barX(data, { x: "per_10k", y: "title", fill: "genre", rx2: 4, insetTop: 2, insetBottom: 2 }),
        Plot.ruleX([0], { stroke: "var(--axis)" }),
        Plot.text(data.filter((d) => d.count > 0), {
          x: "per_10k",
          y: "title",
          text: (d) => fmt(d.count),
          textAnchor: "start",
          dx: 4,
          fill: "var(--muted)",
          fontSize: 10,
        }),
        Plot.tip(data, Plot.pointerY({
          x: "per_10k",
          y: "title",
          fill: "genre",
          channels: { Work: "title", Occurrences: "count", Year: "year" },
          format: { Work: true, y: false, x: (v: number) => fmt2(v), fill: cap, Year: (v: number | null) => (v ? String(v) : "—") },
        })),
      ],
    });
  }

  private timeChart(s: Stats, width: number) {
    const works = this.summary!.works;
    const data = s.by_work
      .filter((d) => works[d.work].year && d.tokens > 0)
      .map((d) => ({ ...d, title: works[d.work].short, genre: works[d.work].genre, year: works[d.work].year! }));
    return Plot.plot({
      ...this.base(width),
      height: 200,
      marginLeft: 44,
      x: { label: "year", tickFormat: "d", nice: true },
      y: { label: "per 10,000 words", grid: true, nice: true },
      marks: [
        Plot.ruleY([0], { stroke: "var(--axis)" }),
        Plot.dot(data, { x: "year", y: "per_10k", r: 4, fill: "var(--series-1)", stroke: "var(--surface)", strokeWidth: 1.5 }),
        Plot.tip(data, Plot.pointer({
          x: "year",
          y: "per_10k",
          title: (d) => `${d.title} (${d.year}, ${d.genre})\n${fmt2(d.per_10k)} per 10,000 words · ${plural(d.count, "occurrence")}`,
        })),
      ],
    });
  }

  private positionChart(s: Stats, width: number) {
    const n = s.position_histogram.length;
    const data = s.position_histogram.map((count, i) => ({ x1: (100 * i) / n, x2: (100 * (i + 1)) / n, count }));
    return Plot.plot({
      ...this.base(width),
      height: 180,
      marginLeft: 44,
      x: { label: "position in play (%) →", domain: [0, 100], ticks: [0, 25, 50, 75, 100] },
      y: { label: "occurrences", grid: true, nice: true },
      marks: [
        Plot.rectY(data, { x1: "x1", x2: "x2", y: "count", fill: "var(--series-1)", insetLeft: 1, insetRight: 1, ry2: 4 }),
        Plot.ruleY([0], { stroke: "var(--axis)" }),
        Plot.tip(data, Plot.pointerX({
          x1: "x1",
          x2: "x2",
          y: "count",
          title: (d) => `${fmt(d.x1)}–${fmt(d.x2)}% of the way through: ${plural(d.count, "occurrence")}`,
        })),
      ],
    });
  }

  private zipf(width: number) {
    if (!this.summary) return null;
    const curve = this.summary.zipf[this.stage ? 1 : 0].map(([rank, count]) => ({ rank, count }));
    const s = this.stats;
    const mark = s && s.rank ? [{ rank: s.rank, count: s.frequency, word: s.query }] : [];
    return Plot.plot({
      ...this.base(width),
      height: 220,
      marginLeft: 52,
      x: { type: "log", label: "rank →", grid: true },
      y: { type: "log", label: "↑ occurrences", grid: true },
      marks: [
        Plot.line(curve, { x: "rank", y: "count", stroke: "var(--series-1)", strokeWidth: 2 }),
        Plot.dot(mark, { x: "rank", y: "count", r: 5, fill: "var(--series-2)", stroke: "var(--surface)", strokeWidth: 2 }),
        Plot.text(mark, { x: "rank", y: "count", text: (d) => `${d.word} (#${fmt(d.rank)})`, dx: 8, textAnchor: "start", fill: "var(--fg)", fontWeight: 600 }),
        Plot.tip(curve, Plot.pointerX({ x: "rank", y: "count", format: { x: (v: number) => fmt(v), y: (v: number) => fmt(v) } })),
      ],
    });
  }
}
