import * as d3 from "d3";
import { describe, expect, it } from "vitest";
import { crowdedLabels, radialSpread } from "../src/trie-chart";

interface T {
  name: string;
  weight?: number;
  children?: T[];
}

/** Places nodes by hand: x = angle (radians), y = radius (px), like a radial d3.tree. */
function place(root: d3.HierarchyNode<T>, at: Record<string, [number, number]>): d3.HierarchyPointNode<T> {
  const p = root as d3.HierarchyPointNode<T>;
  p.each((n) => {
    const [x, y] = at[n.data.name] ?? [0, 0];
    n.x = x;
    n.y = y;
  });
  return p;
}

const need = () => 10;
const names = (s: Set<d3.HierarchyPointNode<T>>) => [...s].map((n) => n.data.name).sort();

describe("radialSpread compares labels on the same ring only", () => {
  it("ignores leaves on different rings at nearly the same angle", () => {
    // "inner" (depth 1) and "deep" (depth 3) sit 0.01 rad apart but two rings apart.
    const root = d3.hierarchy<T>({
      name: "root",
      children: [
        { name: "inner" },
        { name: "mid", children: [{ name: "mid2", children: [{ name: "deep" }] }] },
        { name: "far" },
      ],
    });
    const t = place(root, {
      inner: [1, 100],
      mid: [1.01, 100],
      mid2: [1.01, 200],
      deep: [1.01, 300],
      far: [3, 100],
    });
    expect(radialSpread(t, need)).toBe(1);
  });
});

describe("crowdedLabels", () => {
  const ring = (weights: number[], step: number) => {
    const root = d3.hierarchy<T>({ name: "root", children: weights.map((w, i) => ({ name: `n${i}`, weight: w })) });
    const at: Record<string, [number, number]> = {};
    weights.forEach((_, i) => (at[`n${i}`] = [i * step, 100]));
    return place(root, at);
  };
  const leaf = (n: d3.HierarchyPointNode<T>) => !n.children;
  const weight = (n: d3.HierarchyPointNode<T>) => n.data.weight ?? 0;

  it("hides nothing when labels have room", () => {
    // 0.2 rad × 100 px = 20 px apart; 10 px needed.
    expect(crowdedLabels(ring([1, 2, 3], 0.2), need, leaf, weight).size).toBe(0);
  });

  it("hides the weaker of two colliding labels", () => {
    // n0–n1 are 5 px apart, n1–n2 20 px.
    const root = d3.hierarchy<T>({
      name: "root",
      children: [
        { name: "n0", weight: 5 },
        { name: "n1", weight: 9 },
        { name: "n2", weight: 1 },
      ],
    });
    const t = place(root, { n0: [0, 100], n1: [0.05, 100], n2: [0.25, 100] });
    expect(names(crowdedLabels(t, need, leaf, weight))).toEqual(["n0"]);
  });

  it("never hides kept labels", () => {
    const t = ring([1, 100], 0.05);
    const keepWeak = (n: d3.HierarchyPointNode<T>) => n.data.name === "n0";
    expect(names(crowdedLabels(t, need, leaf, weight, keepWeak))).toEqual(["n1"]);
  });

  it("checks the pair that wraps around the circle", () => {
    // n0 at 0 rad and n1 just below 2π: 5 px apart across the wrap.
    const root = d3.hierarchy<T>({
      name: "root",
      children: [
        { name: "n0", weight: 3 },
        { name: "mid", weight: 9 },
        { name: "n1", weight: 1 },
      ],
    });
    const t = place(root, { n0: [0, 100], mid: [Math.PI, 100], n1: [2 * Math.PI - 0.05, 100] });
    expect(names(crowdedLabels(t, need, leaf, weight))).toEqual(["n1"]);
  });
});
