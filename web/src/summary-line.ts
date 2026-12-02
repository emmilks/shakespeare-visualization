// The one-sentence summary above the trie (Phase 8): the only place the
// headline numbers appear.

import { esc, fmt, fmt1, fmt2, plural } from "./format";
import type { Stats, Summary } from "./types";

/** A word rendered as a button that searches it (handled by the page's click delegation). */
export function wordButton(w: string): string {
  return `<button type="button" class="link-button" data-word="${esc(w)}">${esc(w)}</button>`;
}

/** "top 0.23%", "top 1.8%", "top 12%". */
export function topPercent(p: number): string {
  return `top ${p < 1 ? fmt2(p) : p < 10 ? fmt1(p) : fmt(Math.round(p))}%`;
}

/** `love · 2,039 occurrences · rank 65 (top 0.23%) · in 38 of 38 works`, or the prefix version. */
export function statsLine(s: Stats, nWorks: number): string {
  if (!s.is_word) {
    const top = s.words.slice(0, 3).map(([w]) => wordButton(w)).join(", ");
    return `<b>${esc(s.query)}…</b> · ${plural(s.distinct_words, "word")} · ${plural(s.frequency, "occurrence")}${top ? ` · most often ${top}` : ""}`;
  }
  const parts = [`<b>${esc(s.query)}</b>`, plural(s.frequency, "occurrence")];
  if (s.rank) parts.push(`rank ${fmt(s.rank)}${s.top_percent != null ? ` (${topPercent(s.top_percent)})` : ""}`);
  if (s.unique_work) parts.push(`only in <i>${esc(s.unique_work)}</i>`);
  else parts.push(`in ${s.works_containing} of ${nWorks} works`);
  if (s.hapax) parts.push("occurs once");
  return parts.join(" · ");
}

/** The line shown when nothing is searched: corpus totals. */
export function corpusLine(summary: Summary | null, stage: boolean): string {
  const mode = stage ? "all text" : "spoken text";
  if (!summary) return `Type a word or prefix, or click a branch.`;
  const m = stage ? 1 : 0;
  return `${fmt(summary.tokens[m])} words · ${fmt(summary.vocab_size[m])} distinct · ${summary.works.length} works (${mode}). Type a word or prefix, or click a branch.`;
}
