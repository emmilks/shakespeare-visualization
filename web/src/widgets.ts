// Small HTML building blocks shared by the dashboard and "More statistics".

import { esc, fmt2 } from "./format";

export interface BarItem {
  label: string;
  /** Second, muted line under the label. */
  sub?: string;
  value: number;
  display: string;
  /** Tooltip with the full numbers. */
  title: string;
  /** Clicking the label searches this word. */
  word?: string;
  /** Bar color (a CSS color or var()); defaults to the first series color. */
  color?: string;
}

/**
 * A ranked list of labeled horizontal bars (plain HTML, so labels can be buttons). Bars are scaled to `scale` when
 * given, else to the largest value.
 */
export function barList(items: BarItem[], empty: string, scale?: number): string {
  if (!items.length) return `<p class="empty">${esc(empty)}</p>`;
  const max = scale || Math.max(...items.map((d) => d.value)) || 1;
  const rows = items
    .map((d) => {
      const name = `${esc(d.label)}${d.sub ? ` <small>${esc(d.sub)}</small>` : ""}`;
      const label = d.word
        ? `<button type="button" class="bl-label" data-word="${esc(d.word)}">${name}</button>`
        : `<span class="bl-label">${name}</span>`;
      // A sliver keeps a tiny value visible; zero draws no bar.
      const w = (d.value > 0 ? Math.max(0.5, (100 * d.value) / max) : 0).toFixed(1);
      const color = d.color ? `;background:${d.color}` : "";
      return `<li title="${esc(d.title)}">${label}<span class="bl-track"><span class="bl-bar" style="width:${w}%${color}"></span></span><span class="bl-val">${esc(d.display)}</span></li>`;
    })
    .join("");
  return `<ol class="bar-list">${rows}</ol>`;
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

/** A titled section; `sub` is trusted HTML. */
export function panel(id: string, title: string, sub: string, body = ""): string {
  return `<section class="panel" id="p-${id}"><header><h2>${esc(title)}</h2>${sub ? `<p class="sub">${sub}</p>` : ""}</header><div class="body">${body}</div></section>`;
}
