// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mergeExpansion, TrieChart } from "../src/trie-chart";
import { expansion, settle, view } from "./fixtures";

// jsdom does no layout: give SVG text a line box so label spacing can be measured, and
// let d3 read transforms (it interpolates them through the SVG DOM, which jsdom lacks).
beforeEach(() => {
  (SVGElement.prototype as unknown as { getBBox: () => DOMRect }).getBBox = () => ({ height: 15 }) as DOMRect;
  Object.defineProperty(SVGElement.prototype, "transform", {
    configurable: true,
    get: () => ({ baseVal: { consolidate: () => null } }),
  });
  for (const size of ["width", "height"]) {
    Object.defineProperty(SVGElement.prototype, size, { configurable: true, get: () => ({ baseVal: { value: 800 } }) });
  }
});
afterEach(() => vi.restoreAllMocks());

function setup() {
  const el = document.createElement("div");
  document.body.replaceChildren(el);
  const events = { search: vi.fn(), expand: vi.fn() };
  const chart = new TrieChart(el, events);
  const nodes = () => [...el.querySelectorAll<SVGGElement>("g.node")];
  const byLabel = (text: string) => nodes().find((g) => g.querySelector("text")!.textContent === text)!;
  return { el, events, chart, nodes, byLabel };
}

describe("TrieChart", () => {
  it("forgets its drawing on reset, so a new corpus is drawn afresh", () => {
    const { chart, nodes, el } = setup();
    chart.render(view(), "h", true);
    expect(nodes()).toHaveLength(10);
    chart.reset();
    expect(nodes()).toHaveLength(0);
    expect(el.querySelectorAll("path")).toHaveLength(0);
    chart.fit();
    chart.render(view(), "r", true);
    expect(nodes()).toHaveLength(10);
  });

  it("draws every node with its label, role, ring and description", () => {
    const { el, chart, nodes, byLabel } = setup();
    const v = view();
    chart.render(v, "h", true);
    // 8 nodes plus the "+N more" stubs under "love" and "la".
    expect(nodes()).toHaveLength(10);
    expect(el.querySelector("svg")!.getAttribute("aria-label")).toBe("Trie of words around “lov”: 8 nodes");
    expect(el.querySelectorAll("path")).toHaveLength(9);

    const target = byLabel("lov");
    expect(target.getAttribute("class")).toBe("node role-target");
    expect(target.getAttribute("aria-label")).toBe("lov; Starting with “lov”: 5 words, 20 occurrences");
    // Open nodes show their letter above-left; leaves their whole prefix to the right.
    expect(byLabel("o").querySelector("text")!.getAttribute("text-anchor")).toBe("end");
    const lover = byLabel("lover");
    expect(lover.getAttribute("class")).toBe("node role-descendant word");
    expect(lover.querySelector("text")!.getAttribute("text-anchor")).toBe("start");
    expect(lover.querySelector("circle.ring")!.getAttribute("display")).toBeNull();
    expect(target.querySelector("circle.ring")!.getAttribute("display")).toBe("none");
    expect(lover.querySelector("title")!.textContent).toBe(
      "lover\n“lover”: 4 occurrences\nStarting with “lover”: 1 word, 4 occurrences",
    );

    const stub = byLabel("+3");
    expect(stub.getAttribute("aria-label")).toBe(
      "3 more branches under “love”: 3 words, 6 occurrences. Activate to show more.",
    );
    expect(byLabel("+2").getAttribute("aria-label")).toContain("2 more branches under “la”");

    const root = nodes()[0];
    expect(root.getAttribute("tabindex")).toBeNull();
    expect(root.getAttribute("aria-label")).toBe("(all words); 100 words, 900 occurrences");
  });

  it("searches a node's prefix and expands a stub, by click or keyboard", () => {
    const { events, chart, nodes, byLabel } = setup();
    chart.render(view(), "h", false);
    byLabel("lover").dispatchEvent(new MouseEvent("click"));
    expect(events.search).toHaveBeenCalledWith("lover");
    byLabel("+3").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    expect(events.expand).toHaveBeenCalledWith(expect.objectContaining({ prefix: "love" }));
    byLabel("lu").dispatchEvent(new KeyboardEvent("keydown", { key: " " }));
    expect(events.search).toHaveBeenLastCalledWith("lu");
    byLabel("lu").dispatchEvent(new KeyboardEvent("keydown", { key: "a" }));
    nodes()[0].dispatchEvent(new MouseEvent("click"));
    expect(events.search).toHaveBeenCalledTimes(2);
  });

  it("draws radial labels unrotated, with the tree turned so the target points right", () => {
    const { el, chart, byLabel } = setup();
    chart.render(view(), "r", true);
    expect(el.querySelectorAll("g.node text[transform]")).toHaveLength(0);
    // The target points right, and the label of its open node sits on the link coming in from the left.
    const target = byLabel("lov").querySelector("text")!;
    expect(target.getAttribute("text-anchor")).toBe("middle");
    expect(Number(target.getAttribute("x"))).toBeLessThan(0);
    expect(Number(target.getAttribute("y"))).toBeCloseTo(0);
  });

  it("keeps a radial label off its node: measured in bold for the target, and past a word's ring", () => {
    // Text measures 20 px wide, or 30 px in bold.
    const measure = (bold: boolean) =>
      ((SVGElement.prototype as unknown as { getBBox: () => DOMRect }).getBBox = function (this: SVGElement) {
        const wide = bold && this.getAttribute("font-weight") === "700";
        return { height: 15, width: wide ? 30 : 20 } as DOMRect;
      });
    const targetX = (v: ReturnType<typeof view>, bold: boolean) => {
      measure(bold);
      const { chart, byLabel } = setup();
      chart.render(v, "r", true);
      return Number(byLabel("lov").querySelector("text")!.getAttribute("x"));
    };
    const plain = targetX(view(), false);
    // The bold label is 10 px wider; centered on the link, it moves out by half of that.
    expect(targetX(view(), true)).toBeCloseTo(plain - 5, 1);
    // A word's ring reaches 2.7 px past its dot (ring 2.5 px out, strokes 1.4 vs 1 px): its label clears that too.
    const v = view();
    const lov = v.root.children[0].children[1].children[0];
    expect(lov.prefix).toBe("lov");
    lov.word = true;
    expect(targetX(v, false)).toBeCloseTo(plain - 2.7, 1);
  });

  it("leaves the radial tree unturned when the target is the root", () => {
    const { chart, nodes } = setup();
    const v = view();
    chart.render({ ...v, target: 0, target_prefix: "" }, "r", false);
    expect(nodes().length).toBeGreaterThan(0);
  });

  it("redraws after an expansion and on a layout switch", async () => {
    const { el, chart, nodes, byLabel } = setup();
    const v = view();
    chart.render(v, "h", false);
    const love = v.root.children[0].children[1].children[0].children[0];
    mergeExpansion(v, expansion(love));
    chart.render(v, "h", false);
    expect(byLabel("loved")).toBeDefined();
    expect(byLabel("+2")).toBeDefined();
    chart.render(view({ root: { ...v.root, children: [] } }), "r", false);
    await settle(600);
    expect(nodes()).toHaveLength(1);
    expect(el.querySelectorAll("path")).toHaveLength(0);
  });

  it("zooms to fit, and does nothing before the first drawing", () => {
    const { el, chart } = setup();
    expect(() => chart.fit()).not.toThrow();
    chart.render(view(), "h", false);
    Object.defineProperty(el, "clientWidth", { configurable: true, value: 1000 });
    expect(() => chart.fit(0.5)).not.toThrow();
  });
});
