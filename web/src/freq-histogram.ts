// The word-frequency histogram in "More statistics" (issue #10): how many different words occur once, twice, 3–4
// times, 5–8 times and so on. It is self-contained; to remove it, delete this file and test/freq-histogram.test.ts,
// the two lines that use it in more-stats.ts, and `freq_bins` (FreqBinSchema and the Summary field in types.ts, the
// fixtures, and crates/corpus/src/freq_hist.rs with its summary field in stats.rs).

import * as Plot from "@observablehq/plot";
import { fmt, plural } from "./format";
import type { FreqBin, Summary } from "./types";
import { panel, table } from "./widgets";

/** The same chart style as the rest of "More statistics". */
const style = { background: "transparent", fontSize: "11px", color: "var(--fg-2)" };

interface BinRow {
  label: string;
  bin: FreqBin;
}

/** "1", "2", "3–4", "2,049–4,096". */
export function binLabel(b: FreqBin): string {
  return b.lo === b.hi ? fmt(b.lo) : `${fmt(b.lo)}–${fmt(b.hi)}`;
}

/** "12,608 words occur once", "1 word occurs 2,049–4,096 times". */
export function binText(b: FreqBin): string {
  const times = b.hi === 1 ? "once" : `${binLabel(b)} times`;
  return `${plural(b.words, "word")} ${b.words === 1 ? "occurs" : "occur"} ${times}`;
}

/** The panel, its chart still empty, with the numbers as a table. */
export function freqPanel(summary: Summary, stage: boolean): string {
  const rows = summary.freq_bins[Number(stage)].map((b) => [binLabel(b), b.words]);
  const tableView = `<details class="table-view"><summary>Show as table</summary>${table(["Occurrences", "Words"], rows)}</details>`;
  const sub = `How many different words occur once, twice, 3–4 times and so on (${stage ? "all text" : "spoken text"}), leaving out words like “the” and “and”`;
  return panel("freq", "Word frequencies", sub, `<div class="plot"></div>${tableView}`);
}

/** Bars of distinct words per doubling bin of occurrences. */
export function freqChart(summary: Summary, stage: boolean, width: number) {
  const data: BinRow[] = summary.freq_bins[Number(stage)].map((bin) => ({ label: binLabel(bin), bin }));
  return Plot.plot({
    width,
    style,
    height: 200,
    marginLeft: 52,
    marginBottom: 52,
    x: { type: "band", domain: data.map((d) => d.label), label: "occurrences per word →", tickRotate: -40 },
    y: { label: "↑ words", grid: true, nice: true },
    marks: [
      Plot.barY(data, { x: "label", y: (d: BinRow) => d.bin.words, fill: "var(--series-1)", inset: 1, ry2: 4 }),
      Plot.ruleY([0], { stroke: "var(--axis)" }),
      Plot.tip(
        data,
        Plot.pointerX({ x: "label", y: (d: BinRow) => d.bin.words, title: (d: BinRow) => binText(d.bin) }),
      ),
    ],
  });
}
