// Number and text formatting shared by the page, the trie and the dashboard.

import type { Location, WorkInfo } from "./types";

export const fmt = (n: number) => n.toLocaleString("en-US");
export const fmt1 = (n: number) => n.toLocaleString("en-US", { maximumFractionDigits: 1 });
export const fmt2 = (n: number) => n.toLocaleString("en-US", { maximumFractionDigits: 2 });

/** A rate like `fmt1`, but one below 0.1 keeps two significant digits instead of showing as 0: "0.012". */
export function fmtRate(n: number): string {
  return n > 0 && n < 0.1 ? n.toLocaleString("en-US", { maximumSignificantDigits: 2 }) : fmt1(n);
}

/** "1 word", "2 words", "1,035 occurrences". */
export const plural = (n: number, word: string) => `${fmt(n)} ${word}${n === 1 ? "" : "s"}`;

export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Escapes text for use in HTML content and quoted attributes. */
export const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** "Hamlet 3.1, HAMLET (line 1,234)", "Sonnets 18 (line 600)". */
export function place(l: Location, work: WorkInfo | undefined): string {
  const speaker = l.speaker ? `, ${l.speaker}` : "";
  return `${l.work_short}${section(l, work?.kind)}${speaker} (line ${fmt(l.line_number)})`;
}

/** " 3.1" (act and scene) in a play, " 18" (the sonnet) in the sonnets, nothing elsewhere. */
function section(l: Location, kind: WorkInfo["kind"] | undefined): string {
  if (kind === "play" && l.act > 0) return ` ${l.act}.${l.scene}`;
  if (kind === "sonnets" && l.scene > 0) return ` ${l.scene}`;
  return "";
}

/** Shortens a label to `max` characters with an ellipsis. */
export const clip = (s: string, max: number) => (s.length > max ? `${s.slice(0, max - 1)}…` : s);
