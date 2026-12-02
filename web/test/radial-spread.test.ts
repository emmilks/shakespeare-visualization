import * as d3 from "d3";
import { describe, expect, it } from "vitest";
import { radialSpread } from "../src/trie-chart";

interface T {
  children?: T[];
}

/** A radial tree of `n` leaves on one ring of `radius` px, spread over `angle` radians. */
function ring(n: number, radius: number, angle: number): d3.HierarchyPointNode<T> {
  const root = d3.hierarchy<T>({ children: Array.from({ length: n }, () => ({})) });
  return d3.tree<T>().size([angle, radius])(root);
}

describe("radialSpread", () => {
  it("leaves a roomy layout alone", () => {
    // 10 leaves on a 200 px ring over a full turn: about 125 px apart.
    expect(radialSpread(ring(10, 200, 2 * Math.PI))).toBe(1);
  });

  it("pushes crowded leaves apart to about one label line", () => {
    // 40 leaves on a 100 px ring within 1 radian: about 2.5 px apart.
    const t = ring(40, 100, 1);
    const f = radialSpread(t);
    expect(f).toBeGreaterThan(1);
    expect(f).toBeLessThanOrEqual(2.5);
  });

  it("scales by just enough when a moderate push suffices", () => {
    // 20 leaves on a 100 px ring within 2 radians: gaps of 2/20 rad × 100 px ≈ 10 px.
    const f = radialSpread(ring(20, 100, 2));
    expect(f).toBeCloseTo(1.3, 1);
  });

  it("ignores trees with fewer than three leaves", () => {
    expect(radialSpread(ring(2, 10, 0.01))).toBe(1);
  });
});
