// URL state: ?w=love&stage=0&layout=h

export type Layout = "h" | "r";

export interface AppState {
  /** The search text (a word or a prefix). */
  w: string;
  /** Count speaker names and stage directions too. */
  stage: boolean;
  layout: Layout;
}

export const DEFAULT_WORD = "love";

/** "r" is the radial layout; anything else is horizontal. */
export function parseLayout(v: string | null): Layout {
  return v === "r" ? "r" : "h";
}

export function readState(): AppState {
  const p = new URLSearchParams(location.search);
  return {
    w: p.get("w") ?? DEFAULT_WORD,
    stage: p.get("stage") === "1",
    layout: parseLayout(p.get("layout")),
  };
}

/** Updates the URL; `push` adds a history entry (for clicks), otherwise it replaces the current one (for typing). */
export function writeState(s: AppState, push: boolean): void {
  const p = new URLSearchParams();
  p.set("w", s.w);
  p.set("stage", s.stage ? "1" : "0");
  p.set("layout", s.layout);
  const url = `${location.pathname}?${p}`;
  if (url === location.pathname + location.search) return;
  if (push) history.pushState(null, "", url);
  else history.replaceState(null, "", url);
}
