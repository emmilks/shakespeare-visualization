// Number and text formatting shared by the page, the trie and the dashboard.

import type { Location, WorkInfo } from "./types";

export const fmt = (n: number) => n.toLocaleString("en-US");
export const fmt1 = (n: number) => n.toLocaleString("en-US", { maximumFractionDigits: 1 });
export const fmt2 = (n: number) => n.toLocaleString("en-US", { maximumFractionDigits: 2 });

/** "1 word", "2 words", "1,035 occurrences". */
export const plural = (n: number, word: string) => `${fmt(n)} ${word}${n === 1 ? "" : "s"}`;

export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Escapes text for use in HTML content and quoted attributes. */
export const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** "Hamlet 3.1, HAMLET (line 1,234)", "Sonnets 18 (line 600)". */
export function place(l: Location, work: WorkInfo | undefined): string {
  let s = l.work_short;
  if (work?.kind === "play" && l.act > 0) s += ` ${l.act}.${l.scene}`;
  else if (work?.kind === "sonnets" && l.scene > 0) s += ` ${l.scene}`;
  if (l.speaker) s += `, ${l.speaker}`;
  return `${s} (line ${fmt(l.line_number)})`;
}

/** Shortens a label to `max` characters with an ellipsis. */
export const clip = (s: string, max: number) => (s.length > max ? `${s.slice(0, max - 1)}…` : s);
