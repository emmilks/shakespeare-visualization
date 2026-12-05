// The trie view: a focused subtree drawn with d3-hierarchy, in a horizontal
// (tidy tree) or radial layout, with zoom and keyed transitions.

import * as d3 from "d3";
import { fmt, plural } from "./format";
import type { Layout } from "./state";
import type { More, Role, TrieNode, TrieView } from "./types";

/** A "+N more" stub standing for a node's hidden child branches. */
interface Stub {
  stub: true;
  key: string;
  parent: TrieNode;
  more: More;
  focus: number;
}

type Datum = TrieNode | Stub;
type Node = d3.HierarchyPointNode<Datum>;
type Link = d3.HierarchyPointLink<Datum>;
type XY = [number, number];
type NodeSelection = d3.Selection<SVGGElement, Node, SVGGElement, unknown>;
type Transition = d3.Transition<d3.BaseType, unknown, null, undefined>;

export interface TrieChartEvents {
  /** A node was activated: search for its prefix. */
  search(prefix: string): void;
  /** A "+N more" stub was activated under `node`. */
  expand(node: TrieNode): void;
}

const ROW = 18; // px between neighboring rows (horizontal layout)
const COL = 64; // px between trie levels (horizontal layout)
const DURATION = 450;
const RADIAL_OFFSET = 60; // px added to every non-root ring in radial mode
const TARGET_ROOM = 2; // separation factor next to the target and its parent

const isStub = (d: Datum): d is Stub => "stub" in d;
const keyOf = (d: Datum): string => (isStub(d) ? d.key : String(d.id));
const round = (v: number) => Math.round(v * 10) / 10;

function radius(d: Datum): number {
  return isStub(d) ? 3 : 2.5 + 1.9 * Math.log10(1 + d.subtree_count);
}

function role(d: Datum): Role | "stub" {
  return isStub(d) ? "stub" : d.role;
}

/** "x,y" for SVG path data and translate(). */
const xyStr = (p: XY) => `${p[0]},${p[1]}`;

/** Layout coordinates (x = breadth, y = depth) to screen coordinates. */
function cart(x: number, y: number, layout: Layout): XY {
  if (layout === "h") return [round(y), round(x)];
  return [round(y * Math.sin(x)), round(-y * Math.cos(x))];
}

function linkPath(s: Node, t: Node, layout: Layout): string {
  const a = cart(s.x, s.y, layout);
  const e = cart(t.x, t.y, layout);
  if (layout === "h") {
    const mx = round((a[0] + e[0]) / 2);
    return `M${xyStr(a)}C${mx},${a[1]} ${mx},${e[1]} ${xyStr(e)}`;
  }
  const mid = (s.y + t.y) / 2;
  return `M${xyStr(a)}C${xyStr(cart(s.x, mid, layout))} ${xyStr(cart(t.x, mid, layout))} ${xyStr(e)}`;
}

/** A zero-length link at `p`, so links grow out of / shrink into a node. */
function pointPath(p: XY): string {
  const q = xyStr(p);
  return `M${q}C${q} ${q} ${q}`;
}

/** Tooltip and ARIA text for a node or stub (lines separated by "\n"). */
function describeStub(d: Stub): string {
  const m = d.more;
  return `${fmt(m.nodes)} more branch${m.nodes === 1 ? "" : "es"} under “${d.parent.prefix}”: ${plural(m.words, "word")}, ${plural(m.count, "occurrence")}. Activate to show more.`;
}

function describe(d: Datum): string {
  if (isStub(d)) return describeStub(d);
  const lines = [d.prefix || "(all words)"];
  if (d.word) lines.push(`“${d.prefix}”: ${plural(d.count, "occurrence")}`);
  const under = `${plural(d.subtree_words, "word")}, ${plural(d.subtree_count, "occurrence")}`;
  lines.push(d.prefix ? `Starting with “${d.prefix}”: ${under}` : under);
  return lines.join("\n");
}

/** No real children drawn (at most a "+N more" stub). */
function isCollapsed(n: Node): boolean {
  return !n.children || n.children.every((c) => isStub(c.data));
}

function label(n: Node): string {
  const d = n.data;
  if (isStub(d)) return `+${fmt(d.more.nodes)}`;
  if (d.id === 0) return "";
  // Collapsed nodes and the target show their whole prefix; open nodes their letter.
  return isCollapsed(n) || d.role === "target" ? d.prefix : d.ch;
}

function isWord(d: Datum): boolean {
  return !isStub(d) && d.word;
}

function parentKey(n: Node): string {
  return n.parent ? keyOf(n.parent.data) : "";
}

/** Node class, tab stop, role, labels, sizes and label placement for every drawn node. */
function updateNodes(all: NodeSelection, hidden: Set<Node>, layout: Layout): void {
  all
    .attr("class", (n) => `node role-${role(n.data)}${isWord(n.data) ? " word" : ""}`)
    .attr("tabindex", (n) => (keyOf(n.data) === "0" ? null : 0))
    .attr("role", (n) => (keyOf(n.data) === "0" ? null : "button"))
    .attr("aria-label", (n) => describe(n.data).replace(/\n/g, "; "));
  all.select("title").text((n) => describe(n.data));
  all.select<SVGCircleElement>("circle.dot").attr("r", (n) => radius(n.data));
  all
    .select<SVGCircleElement>("circle.ring")
    .attr("r", (n) => radius(n.data) + RING_GAP)
    .attr("display", (n) => (isWord(n.data) ? null : "none"));
  all
    .select<SVGTextElement>("text")
    .text((n) => (hidden.has(n) ? "" : label(n)))
    .attr("font-size", (n) => `${fontSize(n.data.focus).toFixed(1)}px`)
    .each(function (n) {
      placeLabel(d3.select(this), n, layout);
    });
}

/** The view as a laid-out tree, with a "+N more" stub under every node that has hidden branches. */
function layoutTree(view: TrieView, layout: Layout): Node {
  const root = d3.hierarchy<Datum>(view.root, withStub);
  const room = roomNear(view.target);
  return layout === "h" ? horizontalTree(root, room) : radialTree(root, room, view.target);
}

function withStub(d: Datum): Datum[] | null {
  if (isStub(d)) return null;
  const kids: Datum[] = [...d.children];
  if (d.more) kids.push({ stub: true, key: `more-${d.id}`, parent: d, more: d.more, focus: d.focus * 0.85 });
  return kids;
}

type Room = (a: d3.HierarchyNode<Datum>, b: d3.HierarchyNode<Datum>) => number;

const isTargetOf = (target: number) => (n: d3.HierarchyNode<Datum>) => !isStub(n.data) && n.data.id === target;

/**
 * The target shows its whole word in a larger bold label beside its node, reaching into
 * the rows of its neighbors and of its parent's neighbors; give those rows extra room.
 */
function roomNear(target: number): Room {
  const isTarget = isTargetOf(target);
  const nearTarget = (n: d3.HierarchyNode<Datum>) => isTarget(n) || (n.children?.some(isTarget) ?? false);
  return (a, b) => (nearTarget(a) || nearTarget(b) ? TARGET_ROOM : 1);
}

function horizontalTree(root: d3.HierarchyNode<Datum>, room: Room): Node {
  return (
    d3
      .tree<Datum>()
      .nodeSize([ROW, COL])
      // Rows are ROW px apart; labels near the target are larger, so give them at least a line.
      .separation(
        (a, b) => (a.parent === b.parent ? 1 : 1.3) * Math.max(room(a, b), labelGap(a.data.focus, b.data.focus) / ROW),
      )(root)
  );
}

function radialTree(root: d3.HierarchyNode<Datum>, room: Room, target: number): Node {
  const depth = Math.max(1, root.height);
  const leaves = root.leaves().length;
  const step = Math.max(72, (leaves * 15) / (2 * Math.PI * depth));
  const tree = d3
    .tree<Datum>()
    .size([2 * Math.PI, depth * step])
    .separation((a, b) => ((a.parent === b.parent ? 1 : 2) * room(a, b)) / Math.max(1, a.depth))(root);
  // Push every level out by one ring so the crowded first levels get more arc.
  tree.each((n) => {
    if (n.depth) n.y += RADIAL_OFFSET;
  });
  // Labels are horizontal, so on a ring they can reach sideways into a neighbor (an open
  // node's too); if neighbors on a ring are closer than their labels need, push every ring
  // outward (by one factor, so the shape is kept).
  const spread = radialSpread(tree, radialNeed, always);
  tree.each((n) => {
    n.y *= spread;
  });
  turnToTarget(tree, target);
  return tree;
}

/** Turns the tree so the target points right (3 o'clock): its label then reads on along the branch, into open space. */
function turnToTarget(tree: Node, target: number): void {
  const t = tree.descendants().find(isTargetOf(target));
  if (!t || t.depth === 0) return;
  const turn = Math.PI / 2 - t.x;
  const tau = 2 * Math.PI;
  tree.each((n) => {
    n.x = (((n.x + turn) % tau) + tau) % tau;
  });
}

function crowdedRadialLabels(tree: Node): Set<Node> {
  return crowdedLabels(
    tree,
    radialNeed,
    always,
    (n) => (isStub(n.data) ? n.data.more.count : n.data.subtree_count),
    (n) => !isStub(n.data) && (n.data.role === "target" || n.data.role === "path"),
  );
}

export class TrieChart {
  private svg: d3.Selection<SVGSVGElement, unknown, null, undefined>;
  private zoomG: d3.Selection<SVGGElement, unknown, null, undefined>;
  private linkG: d3.Selection<SVGGElement, unknown, null, undefined>;
  private nodeG: d3.Selection<SVGGElement, unknown, null, undefined>;
  private zoom: d3.ZoomBehavior<SVGSVGElement, unknown>;
  /** Screen positions from the previous render, keyed like the data. */
  private prev = new Map<string, XY>();
  private nodes: Node[] = [];
  private layout: Layout = "h";

  constructor(
    private el: HTMLElement,
    private events: TrieChartEvents,
  ) {
    this.svg = d3
      .select(el)
      .append("svg")
      .attr("class", "trie")
      .attr("role", "group")
      .attr("aria-describedby", "trie-text");
    this.zoomG = this.svg.append("g");
    this.linkG = this.zoomG.append("g").attr("class", "links");
    this.nodeG = this.zoomG.append("g").attr("class", "nodes");
    this.zoom = d3
      .zoom<SVGSVGElement, unknown>()
      .scaleExtent([0.08, 4])
      .on("zoom", (ev: d3.D3ZoomEvent<SVGSVGElement, unknown>) =>
        this.zoomG.attr("transform", ev.transform.toString()),
      );
    this.svg.call(this.zoom).on("dblclick.zoom", null);

    // Measure label line boxes with a hidden text in the same SVG (same font), once per size.
    const probe = this.svg.append("text").attr("visibility", "hidden").attr("aria-hidden", "true").text("Mg+");
    const measured = new Map<number, number>();
    lineBox = (size) => {
      let h = measured.get(size);
      if (h === undefined) {
        probe.attr("font-size", `${size}px`);
        h = probe.node()?.getBBox().height || 1.7 * size;
        measured.set(size, h);
      }
      return h;
    };
    const widthProbe = this.svg.append("text").attr("visibility", "hidden").attr("aria-hidden", "true");
    const widths = new Map<string, number>();
    textWidth = (text, size, bold) => {
      const key = `${size} ${bold ? "b" : ""} ${text}`;
      let w = widths.get(key);
      if (w === undefined) {
        widthProbe
          .attr("font-size", `${size}px`)
          .attr("font-weight", bold ? BOLD : null)
          .text(text);
        w = widthProbe.node()?.getBBox().width || estimateWidth(text, size, bold);
        widths.set(key, w);
      }
      return w;
    };
  }

  /** Draws `view`; `fit` zooms to the target's neighborhood afterwards. */
  render(view: TrieView, layout: Layout, fit: boolean): void {
    this.layout = layout;
    const tree = layoutTree(view, layout);
    // Radial mode: where spreading wasn't enough, hide the weaker of two colliding labels.
    const hidden = layout === "r" ? crowdedRadialLabels(tree) : new Set<Node>();

    const nodes: Node[] = [];
    tree.eachBefore((n) => void nodes.push(n));
    const pos = new Map<string, XY>(nodes.map((n) => [keyOf(n.data), cart(n.x, n.y, layout)]));
    // The links and nodes inherit this transition's timing, so they move together.
    const t: Transition = d3.transition().duration(DURATION);

    this.svg.attr("aria-label", `Trie of words around “${view.target_prefix}”: ${view.node_count} nodes`);
    this.drawLinks(tree.links(), pos, t);
    this.drawNodes(nodes, pos, t, hidden);

    this.prev = pos;
    this.nodes = nodes;
    if (fit) this.fit(0.3);
  }

  /** Forgets the drawing, so the next render starts afresh: after the corpus changes, node ids mean other nodes. */
  reset(): void {
    this.svg.interrupt();
    this.linkG.selectAll("*").interrupt().remove();
    this.nodeG.selectAll("*").interrupt().remove();
    this.prev = new Map();
    this.nodes = [];
  }

  /** Where a new node or link starts its transition: its parent's old (or new) position. */
  private startOf(n: Node, pos: Map<string, XY>): XY {
    const pk = parentKey(n);
    return this.prev.get(pk) ?? pos.get(pk) ?? pos.get(keyOf(n.data)) ?? [0, 0];
  }

  private drawLinks(links: Link[], pos: Map<string, XY>, t: Transition): void {
    const layout = this.layout;
    const linkSel = this.linkG.selectAll<SVGPathElement, Link>("path").data(links, (l) => keyOf(l.target.data));
    linkSel
      .exit<Link>()
      .transition(t)
      .attr("d", (l) => pointPath(pos.get(keyOf(l.source.data)) ?? this.prev.get(keyOf(l.source.data)) ?? [0, 0]))
      .attr("opacity", 0)
      .remove();
    linkSel
      .enter()
      .append("path")
      .attr("d", (l) => pointPath(this.startOf(l.target, pos)))
      .attr("opacity", 0)
      .merge(linkSel)
      .attr("class", (l) => `link role-${role(l.target.data)}`)
      .transition(t)
      .attr("d", (l) => linkPath(l.source, l.target, layout))
      .attr("opacity", (l) => 0.2 + 0.8 * l.target.data.focus)
      .attr("stroke-width", (l) => (isStub(l.target.data) ? 1 : 0.75 + 2.25 * l.target.data.focus));
  }

  private drawNodes(nodes: Node[], pos: Map<string, XY>, t: Transition, hidden: Set<Node>): void {
    const nodeSel = this.nodeG.selectAll<SVGGElement, Node>("g.node").data(nodes, (n) => keyOf(n.data));
    nodeSel
      .exit<Node>()
      .transition(t)
      .attr("opacity", 0)
      .attr("transform", (n) => `translate(${xyStr(pos.get(parentKey(n)) ?? this.prev.get(keyOf(n.data)) ?? [0, 0])})`)
      .remove();

    const all = this.enterNodes(nodeSel, pos).merge(nodeSel);
    updateNodes(all, hidden, this.layout);
    all.order();
    all
      .transition(t)
      .attr("transform", (n) => `translate(${xyStr(pos.get(keyOf(n.data)) ?? [0, 0])})`)
      .attr("opacity", (n) => 0.25 + 0.75 * n.data.focus);
  }

  /** New nodes: a ring, a dot, a label and a tooltip, starting at their parent. */
  private enterNodes(nodeSel: NodeSelection, pos: Map<string, XY>): NodeSelection {
    const enter = nodeSel
      .enter()
      .append("g")
      .attr("transform", (n) => `translate(${xyStr(this.startOf(n, pos))})`)
      .attr("opacity", 0);
    enter.append("circle").attr("class", "ring");
    enter.append("circle").attr("class", "dot");
    enter.append("text");
    enter.append("title");
    enter
      .on("click", (_ev, n) => this.activate(n))
      .on("keydown", (ev: KeyboardEvent, n) => {
        if (ev.key === "Enter" || ev.key === " ") {
          ev.preventDefault();
          this.activate(n);
        }
      });
    return enter;
  }

  /** Zooms to the nodes with at least `minFocus` (0 = everything). */
  fit(minFocus = 0): void {
    const pts = this.nodes.filter((n) => !isStub(n.data) && n.data.focus >= minFocus);
    if (!pts.length) return;
    const xy = pts.map((n) => cart(n.x, n.y, this.layout));
    // `pts` isn't empty, so the extents are defined; the defaults only satisfy the types.
    const [x0 = 0, x1 = 0] = d3.extent(xy, (p) => p[0]);
    const [y0 = 0, y1 = 0] = d3.extent(xy, (p) => p[1]);
    const pad = 70; // room for labels
    const w = this.el.clientWidth || 800;
    const h = this.el.clientHeight || 600;
    const s = Math.max(0.15, Math.min(1.6, w / (x1 - x0 + 2 * pad), h / (y1 - y0 + 2 * pad)));
    const tr = d3.zoomIdentity.translate(w / 2 - (s * (x0 + x1)) / 2, h / 2 - (s * (y0 + y1)) / 2).scale(s);
    this.svg
      .transition()
      .duration(DURATION)
      .call((tn) => this.zoom.transform(tn, tr));
  }

  private activate(n: Node): void {
    const d = n.data;
    if (isStub(d)) this.events.expand(d.parent);
    else if (d.id !== 0) this.events.search(d.prefix);
  }
}

const RING_GAP = 2.5; // a word's ring, px beyond its dot
// How much further a word's ring reaches than a bare dot (strokes 1.4 and 1 px wide, half outside each circle).
// Radial labels of words move out by this much, so they keep the gap a bare dot's label has, to the ring instead.
const RING_REACH = RING_GAP + 0.7 - 0.5;
const LEAF_GAP = 13; // default px of arc wanted between neighboring leaves (about one small label line)
const MAX_SPREAD = 2.5;

/** Label font size in px (rounded to 0.1 px, as written to the SVG): larger near the target. */
export function fontSize(focus: number): number {
  return Math.round((9 + 4 * focus) * 10) / 10;
}

/**
 * Height of a label's line box at a font size. The chart replaces this estimate with a
 * measurement of its own SVG text (see TrieChart): browsers round line boxes to whole
 * pixels, so the ratio isn't constant (e.g. 15 px for 11.5 px text, 20 px for 11.9 px).
 */
let lineBox: (size: number) => number = (size) => 1.7 * size;

/** Font weight of the target's label (`.node.role-target text` in style.css); the others are normal. */
const BOLD = 700;

/** A rough width for text at a font size, before the chart can measure it. */
function estimateWidth(text: string, size: number, bold: boolean): number {
  return (bold ? 0.66 : 0.6) * size * text.length;
}

/** Width of a label's text at a font size; like lineBox, the chart replaces this estimate with a measurement. */
let textWidth: (text: string, size: number, bold: boolean) => number = estimateWidth;

/** Width of a node's label as drawn: the target's label is bold, so it is wider. */
function labelWidth(n: Node): number {
  return textWidth(label(n), fontSize(n.data.focus), !isStub(n.data) && n.data.role === "target");
}

/**
 * Arc length wanted between two neighboring radial labels `width` px wide (the wider) and
 * `height` px tall (the taller line box), on a ring at angle `x`. Labels are horizontal, so
 * along the ring they need their height at 3 and 9 o'clock and their width at 12 and 6;
 * in between, two labels clear each other once they clear in either direction.
 */
export function radialGap(x: number, width: number, height: number): number {
  const across = Math.abs(Math.cos(x)); // the ring's horizontal part here
  const along = Math.abs(Math.sin(x)); // and its vertical part
  return Math.min(across > 1e-6 ? width / across : Infinity, along > 1e-6 ? height / along : Infinity) + 1;
}

/** Space wanted between two neighboring radial labels (`a` comes first going clockwise). */
function radialNeed(a: Node, b: Node): number {
  const size = Math.max(fontSize(a.data.focus), fontSize(b.data.focus));
  return radialGap(a.x, Math.max(labelWidth(a), labelWidth(b)), lineBox(size));
}

/** Space wanted between two neighboring labels: the taller one's line box plus a pixel. */
export function labelGap(focusA: number, focusB: number): number {
  return lineBox(fontSize(Math.max(focusA, focusB))) + 1;
}

// Signatures stay on one line: crap4ts can't match a multi-line signature to its coverage.
type PointNode<T> = d3.HierarchyPointNode<T>;
type Need<T> = (a: PointNode<T>, b: PointNode<T>) => number;
type Test<T> = (n: PointNode<T>) => boolean;
type Score<T> = (n: PointNode<T>) => number;
function isLeaf<T>(n: PointNode<T>): boolean {
  return !n.children;
}
const never = () => false;
const always = () => true;

// crap4ts can only score a function whose signature is on one line.
// prettier-ignore
/**
 * How much to scale the radial layout's radii so that labels on the same ring are at
 * least `need(a, b)` px apart along the arc (by default LEAF_GAP), capped at MAX_SPREAD.
 *
 * Only nodes that draw their label outward on their ring (`labelled`, by default the
 * leaves) are compared, and only with their neighbors on the same ring (same depth,
 * wrapping around the circle): two labels on different rings at a similar angle are a
 * ring apart and don't collide, and counting them would inflate the whole tree.
 */
export function radialSpread<T>(tree: PointNode<T>, need: Need<T> = () => LEAF_GAP, labelled: Test<T> = isLeaf): number {
  const rings = labelRings(tree, labelled);
  if (d3.sum(rings, (r) => r.length) < 3) return 1;
  let worst = 0;
  for (const ring of rings.filter((r) => r.length > 1)) {
    ring.forEach((a, i) => {
      const b = ring[(i + 1) % ring.length];
      const gap = arcGap(a, b, i + 1 === ring.length);
      if (gap > 0) worst = Math.max(worst, need(a, b) / gap);
    });
  }
  return worst > 1 ? Math.min(MAX_SPREAD, worst) : 1;
};

// crap4ts can only score a function whose signature is on one line.
// prettier-ignore
/**
 * Labels to hide where neighbors on the same ring are still closer than `need(a, b)`
 * after spreading (the densest views, e.g. one-letter searches): walking each ring in
 * order, of two colliding labels the one with the lower `weight` is hidden. Nodes with
 * `keep` are never hidden. Hidden labels stay available as tooltips and ARIA labels.
 */
export function crowdedLabels<T>(tree: PointNode<T>, need: Need<T>, labelled: Test<T>, weight: Score<T>, keep: Test<T> = never) {
  const hidden = new Set<PointNode<T>>();
  const rank = rankBy(weight, keep);
  for (const ring of labelRings(tree, labelled)) {
    const last = hideOnRing(ring, need, rank, hidden);
    closeRing(ring, last, need, rank, hidden);
  }
  return hidden;
};

/** Ranks labels by `weight`; those to `keep` rank above all. */
function rankBy<T>(weight: Score<T>, keep: Test<T>): Score<T> {
  return (n) => (keep(n) ? Infinity : weight(n));
}

// crap4ts can only score a function whose signature is on one line.
// prettier-ignore
/** The ring closes: the last shown label may collide with the first one; hides the lower-ranked. */
function closeRing<T>(ring: PointNode<T>[], last: PointNode<T> | null, need: Need<T>, rank: Score<T>, hidden: Set<PointNode<T>>) {
  const first = ring.find((n) => !hidden.has(n));
  if (last && first && collides(last, first, need)) hidden.add(lower(first, last, rank));
}

/** Whether the last label of a ring and the first one (two different labels) are closer than they need. */
function collides<T>(last: PointNode<T>, first: PointNode<T>, need: Need<T>): boolean {
  return last !== first && arcGap(last, first, true) < need(last, first);
}

/** The lower-ranked of two labels (`b` on a tie). */
function lower<T>(a: PointNode<T>, b: PointNode<T>, rank: Score<T>): PointNode<T> {
  return rank(a) > rank(b) ? b : a;
}

/** Walks a ring in order, hiding the lower-ranked of two colliding labels. Returns the last label shown. */
function hideOnRing<T>(ring: PointNode<T>[], need: Need<T>, rank: Score<T>, hidden: Set<PointNode<T>>) {
  let last: PointNode<T> | null = null;
  for (const n of ring) {
    if (!last || arcGap(last, n, false) >= need(last, n)) {
      last = n;
      continue;
    }
    const loser: PointNode<T> = lower(n, last, rank);
    hidden.add(loser);
    if (loser === last) last = n;
  }
  return last;
}

/** The labelled nodes of each ring (depth), each ring sorted by angle. */
function labelRings<T>(tree: PointNode<T>, labelled: Test<T>): PointNode<T>[][] {
  const rings = d3.group(tree.descendants().filter(labelled), (n) => n.depth);
  return [...rings.values()].map((ring) => ring.sort((a, b) => a.x - b.x));
}

/** Arc length from `a` to the next label `b` on its ring; `wraps` for the pair across angle 0. */
function arcGap<T>(a: PointNode<T>, b: PointNode<T>, wraps: boolean): number {
  return (b.x - a.x + (wraps ? 2 * Math.PI : 0)) * Math.min(a.y, b.y);
}

type LabelText = d3.Selection<SVGTextElement, Node, null, undefined>;

/** Where a label sits relative to its node, before choosing a side. */
interface Spot {
  /** Distance from the node along the label's direction. */
  dist: number;
  y: number;
  dy: string;
}

/** Puts a node's label beside it: outward for leaves and stubs, inward otherwise. Labels are never rotated. */
function placeLabel(text: LabelText, n: Node, layout: Layout): void {
  const outward = isCollapsed(n);
  const r = radius(n.data) + (isStub(n.data) ? 3 : 4);
  // Horizontal: outward labels sit right of the node; letters of open nodes sit above-left,
  // clear of the link coming in from the left.
  if (layout === "h") return setSpot(text, spot(r, outward), outward ? 1 : -1);
  const reach = isWord(n.data) ? r + RING_REACH : r;
  const s = radialSpot(n.x, reach, labelWidth(n), fontSize(n.data.focus), outward);
  text.attr("x", round(s.x)).attr("y", round(s.y)).attr("dy", s.dy).attr("text-anchor", s.anchor);
}

/** Where a radial label goes relative to its node, and which end of the text is there. */
export interface RadialSpot {
  x: number;
  y: number;
  dy: string;
  anchor: "start" | "middle" | "end";
}

/**
 * A horizontal label for the radial node at angle `x` (radians clockwise from 12 o'clock),
 * `r` px from its center, for text `width` px wide and `size` px high. Outward labels
 * continue the branch: they start right of a node on the right half, end left of one on
 * the left half, and are centered above or below one near the top or bottom. Labels of
 * open nodes are centered on the link coming in, just inside the node (their halo cuts
 * the link), which keeps them off the ring where their neighbors' labels are.
 */
export function radialSpot(x: number, r: number, width: number, size: number, outward: boolean): RadialSpot {
  const ux = Math.sin(x);
  const uy = -Math.cos(x);
  if (outward) {
    const anchor = ux > 0.3 ? "start" : ux < -0.3 ? "end" : "middle";
    return { x: r * ux, y: r * uy, dy: `${(0.32 + 0.5 * uy).toFixed(2)}em`, anchor };
  }
  const d = r - 2 + 0.5 * (width * Math.abs(ux) + size * Math.abs(uy));
  return { x: -d * ux, y: -d * uy, dy: "0.32em", anchor: "middle" };
}

/** Outward labels are centered on the node's line; letters of open nodes sit beside the incoming link, not on it. */
function spot(r: number, outward: boolean): Spot {
  return outward ? { dist: r, y: 0, dy: "0.32em" } : { dist: r - 2, y: -(r - 1), dy: "0" };
}

/** `side` 1 puts the label after the node (reading direction), -1 before it. */
function setSpot(text: LabelText, s: Spot, side: number): void {
  text
    .attr("x", side * s.dist)
    .attr("y", s.y)
    .attr("dy", s.dy)
    .attr("text-anchor", side > 0 ? "start" : "end");
}

/** A plain-text account of a view: the path, the strongest continuations and the neighboring branches. */
export function describeView(view: TrieView, limit = 8): string[] {
  const path = targetPath(view);
  const target = path[path.length - 1] ?? view.root;
  const lines: string[] = [];
  if (!view.found)
    lines.push(`“${view.query}” is not in the trie; showing the longest matching prefix “${view.target_prefix}”.`);
  if (path.length)
    lines.push(`Path from the root: ${path.map((p) => p.prefix + (p.word ? " (word)" : "")).join(" → ")}.`);
  const counts = `(${plural(target.subtree_count, "occurrence")})`;
  const words = plural(target.subtree_words, "word");
  lines.push(target.prefix ? `${words} start with “${target.prefix}” ${counts}.` : `${words} in all ${counts}.`);
  return [...lines, ...continuations(target, limit), ...neighborBranches(view.root, limit)];
}

/** The nodes from the root (excluded) to the target, following the path roles. */
function targetPath(view: TrieView): TrieNode[] {
  const path: TrieNode[] = [];
  let n: TrieNode | undefined = view.root;
  while (n) {
    if (n.id !== 0) path.push(n);
    if (n.id === view.target) break;
    n = n.children.find((c) => c.role === "path" || c.role === "target");
  }
  return path;
}

/** The most frequent words shown under the target. */
function continuations(target: TrieNode, limit: number): string[] {
  const desc: TrieNode[] = [];
  const walk = (x: TrieNode) => {
    for (const c of x.children) {
      if (c.word) desc.push(c);
      walk(c);
    }
  };
  walk(target);
  desc.sort((a, b) => b.count - a.count);
  const list = desc.slice(0, limit).map((d) => `${d.prefix} (${fmt(d.count)})`);
  return list.length ? [`Most frequent continuations: ${list.join(", ")}.`] : [];
}

/** Sibling branches along the path: nearest (deepest) first, then the strongest. */
function neighborBranches(root: TrieNode, limit: number): string[] {
  const neighbors: TrieNode[] = [];
  const collect = (x: TrieNode) => {
    for (const c of x.children) {
      if (c.role === "sibling") neighbors.push(c);
      else if (c.role === "path" || c.role === "target") collect(c);
    }
  };
  collect(root);
  neighbors.sort((a, b) => b.depth - a.depth || b.subtree_count - a.subtree_count);
  const list = neighbors.slice(0, limit).map((d) => `${d.prefix}… (${fmt(d.subtree_count)})`);
  return list.length ? [`Neighboring branches: ${list.join(", ")}.`] : [];
}

/** Merges an `expand` result into the view, recomputing the remaining "+N more". */
export function mergeExpansion(view: TrieView, expanded: TrieNode): void {
  const target = findNode(view.root, expanded.id);
  if (!target) return;
  const kids = mergeChildren(target.children, expanded.children);
  target.children = kids;
  target.more = hiddenSummary(target, expanded.children.length + (expanded.more?.nodes ?? 0) - kids.length);
  view.node_count = countNodes(view.root);
}

/** The children already shown plus the new ones, sorted by character. */
function mergeChildren(shown: TrieNode[], added: TrieNode[]): TrieNode[] {
  const byId = new Map(shown.map((c) => [c.id, c]));
  for (const c of added) if (!byId.has(c.id)) byId.set(c.id, c);
  return [...byId.values()].sort(byChar);
}

function byChar(a: TrieNode, b: TrieNode): number {
  return a.ch < b.ch ? -1 : a.ch > b.ch ? 1 : 0;
}

/** The "+N more" of `node` with `hidden` branches: what its subtree holds besides its word and its shown children. */
function hiddenSummary(node: TrieNode, hidden: number): More | null {
  if (hidden <= 0) return null;
  const kids = node.children;
  return {
    nodes: hidden,
    words: node.subtree_words - (node.word ? 1 : 0) - d3.sum(kids, (k) => k.subtree_words),
    count: node.subtree_count - node.count - d3.sum(kids, (k) => k.subtree_count),
  };
}

export function findNode(n: TrieNode, id: number): TrieNode | null {
  if (n.id === id) return n;
  for (const c of n.children) {
    const f = findNode(c, id);
    if (f) return f;
  }
  return null;
}

function countNodes(n: TrieNode): number {
  return 1 + d3.sum(n.children, countNodes);
}
