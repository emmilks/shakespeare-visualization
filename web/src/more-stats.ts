// "More statistics" (Phase 8): the secondary numbers and charts, loaded with
// Observable Plot only when the reader opens the area.

import * as Plot from "@observablehq/plot";
import { esc, fmt, fmt1, fmt2, plural } from "./format";
import { freqChart, freqPanel } from "./freq-histogram";
import type { Genre, SpeakerCount, Stats, Summary, WorkCount } from "./types";
import { barList, panel, table } from "./widgets";

const style = { background: "transparent", fontSize: "11px", color: "var(--fg-2)" };

// Row types for the chart data, so the tooltip callbacks are typed.
interface PositionRow {
  x1: number;
  x2: number;
  count: number;
}
type TimeRow = WorkCount & { title: string; genre: Genre; year: number };
interface ZipfMark {
  rank: number;
  count: number;
  word: string;
}

/**
 * Fills `el` with the rate sentence, the speakers list and four charts; for an uploaded text (one book, without
 * speakers or years), the rate sentence and three charts.
 */
export function renderMore(el: HTMLElement, s: Stats, summary: Summary, stage: boolean): void {
  const book = summary.profile === "generic";
  el.innerHTML = [`<p class="rate">${rateLine(s, book)}</p>`, ...panels(s, book), freqPanel(summary, stage)].join("");
  const width = (id: string) => el.querySelector<HTMLElement>(`#p-${id} .body`)?.clientWidth || 420;
  const put = (id: string, chart: Element) => el.querySelector(`#p-${id} .plot`)?.replaceChildren(chart);
  put("position", positionChart(s, width("position"), book ? "text" : "play"));
  if (!book) put("time", timeChart(s, summary, width("time")));
  put("zipf", zipfChart(s, summary, stage, width("zipf")));
  put("freq", freqChart(summary, stage, width("freq")));
}

/** The panels, charts still empty: Shakespeare's speakers and years only for Shakespeare. */
function panels(s: Stats, book: boolean): string[] {
  // Panel subtitles are HTML: the search text is escaped.
  const name = esc(s.is_word ? `“${s.query}”` : `words starting with “${s.query}”`);
  const rank = s.rank ? `; ${name} is number ${fmt(s.rank)}` : "";
  const zipf = panel("zipf", "Rank and frequency", `Every word in the corpus by rank (log–log)${rank}`, PLOT);
  if (book) return [positionPanel(s, name, book), zipf];
  return [
    panel("speakers", "Who says it", "Characters who say it most often", speakerList(s)),
    positionPanel(s, name, book),
    panel("time", "Over time", "Rate per 10,000 words in each work, by approximate year of composition", PLOT),
    zipf,
  ];
}

const PLOT = `<div class="plot"></div>`;

/** The rate, and how evenly the occurrences spread across the works (a book: its sections). */
function rateLine(s: Stats, book: boolean): string {
  const parts = book ? "sections" : "works";
  return `${fmt1(s.per_million)} per million words · dispersion ${fmt2(s.dispersion_dp)} <span class="muted">(0 = spread evenly across the ${parts}, 1 = concentrated in a few)</span>`;
}

function speakerList(s: Stats): string {
  const bar = (d: SpeakerCount) => ({
    label: d.name,
    sub: d.work_short,
    value: d.count,
    display: fmt(d.count),
    title: `${d.name} (${d.work_short}): ${plural(d.count, "time")} in ${fmt(d.speaker_words)} words spoken`,
  });
  return barList(s.top_speakers.map(bar), "No speakers.");
}

/** "Position in the play" (each play's first to last line), or in an uploaded text (its first to last counted line). */
function positionPanel(s: Stats, name: string, book: boolean): string {
  const unit = book ? "text" : "play";
  const between = book ? "the first and last line of the text" : "the first and last line of each play";
  const n = s.position_histogram.length;
  const rows = s.position_histogram.map((c, i) => [`${fmt((100 * i) / n)}–${fmt((100 * (i + 1)) / n)}%`, c]);
  const tableView = `<details class="table-view"><summary>Show as table</summary>${table([`Part of the ${unit}`, "Occurrences"], rows)}</details>`;
  return panel("position", `Position in the ${unit}`, `Where ${name} falls between ${between}`, PLOT + tableView);
}

function positionChart(s: Stats, width: number, unit: string) {
  const n = s.position_histogram.length;
  const data = s.position_histogram.map((count, i) => ({ x1: (100 * i) / n, x2: (100 * (i + 1)) / n, count }));
  return Plot.plot({
    width,
    style,
    height: 170,
    marginLeft: 44,
    x: { label: `position in ${unit} (%) →`, domain: [0, 100], ticks: [0, 25, 50, 75, 100] },
    y: { label: "occurrences", grid: true, nice: true },
    marks: [
      Plot.rectY(data, {
        x1: "x1",
        x2: "x2",
        y: "count",
        fill: "var(--series-1)",
        insetLeft: 1,
        insetRight: 1,
        ry2: 4,
      }),
      Plot.ruleY([0], { stroke: "var(--axis)" }),
      Plot.tip(
        data,
        Plot.pointerX({
          x1: "x1",
          x2: "x2",
          y: "count",
          title: (d: PositionRow) => `${fmt(d.x1)}–${fmt(d.x2)}% of the way through: ${plural(d.count, "occurrence")}`,
        }),
      ),
    ],
  });
}

function timeChart(s: Stats, summary: Summary, width: number) {
  const works = summary.works;
  const data = s.by_work.flatMap((d) => {
    const w = works[d.work];
    return w?.year && d.tokens > 0 ? [{ ...d, title: w.short, genre: w.genre, year: w.year }] : [];
  });
  return Plot.plot({
    width,
    style,
    height: 190,
    marginLeft: 44,
    x: { label: "year", tickFormat: "d", nice: true },
    y: { label: "per 10,000 words", grid: true, nice: true },
    marks: [
      Plot.ruleY([0], { stroke: "var(--axis)" }),
      Plot.dot(data, {
        x: "year",
        y: "per_10k",
        r: 4,
        fill: "var(--series-1)",
        stroke: "var(--surface)",
        strokeWidth: 1.5,
      }),
      Plot.tip(
        data,
        Plot.pointer({
          x: "year",
          y: "per_10k",
          title: (d: TimeRow) =>
            `${d.title} (${d.year}, ${d.genre})\n${fmt2(d.per_10k)} per 10,000 words · ${plural(d.count, "occurrence")}`,
        }),
      ),
    ],
  });
}

function zipfChart(s: Stats, summary: Summary, stage: boolean, width: number) {
  const curve = summary.zipf[stage ? 1 : 0].map(([rank, count]) => ({ rank, count }));
  const mark = s.rank ? [{ rank: s.rank, count: s.frequency, word: s.query }] : [];
  return Plot.plot({
    width,
    style,
    height: 210,
    marginLeft: 52,
    x: { type: "log", label: "rank →", grid: true },
    y: { type: "log", label: "↑ occurrences", grid: true },
    marks: [
      Plot.line(curve, { x: "rank", y: "count", stroke: "var(--series-1)", strokeWidth: 2 }),
      Plot.dot(mark, {
        x: "rank",
        y: "count",
        r: 5,
        fill: "var(--series-2)",
        stroke: "var(--surface)",
        strokeWidth: 2,
      }),
      Plot.text(mark, {
        x: "rank",
        y: "count",
        text: (d: ZipfMark) => `${d.word} (#${fmt(d.rank)})`,
        dx: 8,
        textAnchor: "start",
        fill: "var(--fg)",
        fontWeight: 600,
      }),
      Plot.tip(
        curve,
        Plot.pointerX({ x: "rank", y: "count", format: { x: (v: number) => fmt(v), y: (v: number) => fmt(v) } }),
      ),
    ],
  });
}
