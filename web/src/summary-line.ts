// The one-sentence summary above the trie (Phase 8): the only place the
// headline numbers appear.

import { esc, fmt, fmt1, fmt2, plural } from "./format";
import type { NotFound, Stats, Summary } from "./types";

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
  if (!s.is_word) return prefixLine(s);
  const parts = [`<b>${esc(s.query)}</b>`, plural(s.frequency, "occurrence")];
  if (s.rank) parts.push(rankText(s.rank, s.top_percent));
  parts.push(s.unique_work ? `only in <i>${esc(s.unique_work)}</i>` : `in ${s.works_containing} of ${nWorks} works`);
  if (s.hapax) parts.push("occurs once");
  return parts.join(" · ");
}

/** The line for a prefix: its words, occurrences and most frequent words. */
function prefixLine(s: Stats): string {
  const top = s.words
    .slice(0, 3)
    .map(([w]) => wordButton(w))
    .join(", ");
  return `<b>${esc(s.query)}…</b> · ${plural(s.distinct_words, "word")} · ${plural(s.frequency, "occurrence")}${top ? ` · most often ${top}` : ""}`;
}

/** "rank 131 (top 0.47%)". */
function rankText(rank: number, topPercentage: Stats["top_percent"]): string {
  return `rank ${fmt(rank)}${topPercentage != null ? ` (${topPercent(topPercentage)})` : ""}`;
}

/**
 * The line for a search that found nothing: a note when the word only occurs in stage text,
 * "did you mean" links, and the longest matching prefix the trie shows instead.
 */
export function notFoundLine(s: NotFound, stage: boolean, targetPrefix: string): string {
  const mode = stage ? "all text" : "spoken text";
  const stageOnly = s.stage_only
    ? `; it only occurs in speaker names or stage directions — <button type="button" class="link-button" data-stage="1">include stage text</button>`
    : "";
  const suggest = s.suggestions.length ? ` Did you mean ${s.suggestions.map(wordButton).join(", ")}?` : "";
  const prefix = targetPrefix ? ` The trie shows the longest matching prefix, <b>“${esc(targetPrefix)}”</b>.` : "";
  return `<b>“${esc(s.query)}”</b> is not in the corpus (${mode})${stageOnly}.${suggest}${prefix}`;
}

type Works = Summary["works"];

/** The value of `field` all the works share, if it is known. */
function shared(works: Works, field: "author" | "translator"): string | null {
  const first = works[0]?.[field];
  return first && works.every((w) => w[field] === first) ? first : null;
}

/** " by Homer, translated by Samuel Butler", " by William Shakespeare", or "" when neither is known. Plain text. */
export function credit(works: Works): string {
  const [author, translator] = [shared(works, "author"), shared(works, "translator")];
  const by = author ? ` by ${author}` : "";
  return translator ? `${by}${by ? "," : ""} translated by ${translator}` : by;
}

/** The status line for an opened file: its title, author, size and anything segmentation noticed. Plain text. */
export function uploadLine(s: Summary, fileName: string): string {
  const title = `${s.works.length === 1 ? s.works[0].title : fileName}”${credit(s.works)}`;
  const words = `${plural(s.tokens[0], "word")}, ${fmt(s.vocab_size[0])} distinct`;
  const shakespeare = s.profile === "shakespeare" ? " Read as Shakespeare: acts, scenes and speakers." : "";
  return [`Exploring “${title} (${fileName}): ${words}.${shakespeare}`, ...s.warnings].join(" ");
}

/** The line shown when nothing is searched: corpus totals, and the author and translator when known. */
export function corpusLine(summary: Summary | null, stage: boolean): string {
  const mode = stage ? "all text" : "spoken text";
  if (!summary) return `Type a word or prefix, or click a branch.`;
  const m = stage ? 1 : 0;
  return `${fmt(summary.tokens[m])} words · ${fmt(summary.vocab_size[m])} distinct · ${worksPhrase(summary.works)} (${mode}). Type a word or prefix, or click a branch.`;
}

/** "44 works by William Shakespeare", or one text by its short title: "<i>The Iliad</i> by Homer, translated by …". */
function worksPhrase(works: Works): string {
  const what = works.length === 1 ? `<i>${esc(works[0].short)}</i>` : `${works.length} works`;
  return `${what}${esc(credit(works))}`;
}
