import { describe, expect, it } from "vitest";
import { radialGap, radialSpot } from "../src/trie-chart";

const deg = (d: number) => (d * Math.PI) / 180;

describe("radialSpot", () => {
  it("continues outward labels along the branch, reading left to right", () => {
    const right = radialSpot(deg(90), 10, 30, 12, true);
    expect(right.anchor).toBe("start");
    expect(right.x).toBeCloseTo(10);
    expect(right.y).toBeCloseTo(0);
    expect(right.dy).toBe("0.32em");
    const left = radialSpot(deg(270), 10, 30, 12, true);
    expect(left.anchor).toBe("end");
    expect(left.x).toBeCloseTo(-10);
  });

  it("centers outward labels above a node at the top and below one at the bottom", () => {
    const top = radialSpot(0, 10, 30, 12, true);
    expect([top.anchor, top.y, top.dy]).toEqual(["middle", -10, "-0.18em"]);
    const bottom = radialSpot(deg(180), 10, 30, 12, true);
    expect(bottom.anchor).toBe("middle");
    expect(bottom.y).toBeCloseTo(10);
    expect(bottom.dy).toBe("0.82em");
  });

  it("centers labels of open nodes on the link coming in, just inside the node", () => {
    // 3 o'clock: the link comes in from the left; half of the 20 px width clears the node.
    const right = radialSpot(deg(90), 10, 20, 12, false);
    expect(right.anchor).toBe("middle");
    expect(right.x).toBeCloseTo(-18); // r - 2 + 20 / 2
    expect(right.y).toBeCloseTo(0);
    expect(right.dy).toBe("0.32em");
    expect(radialSpot(deg(270), 10, 20, 12, false).x).toBeCloseTo(18);
    // 12 o'clock: the link comes in from below; half of the 12 px height clears the node.
    const top = radialSpot(0, 10, 20, 12, false);
    expect(top.x).toBeCloseTo(0);
    expect(top.y).toBeCloseTo(14); // r - 2 + 12 / 2
  });
});

describe("radialGap", () => {
  it("needs the line height at the sides and the width at the top and bottom", () => {
    expect(radialGap(deg(90), 40, 15)).toBeCloseTo(16);
    expect(radialGap(deg(270), 40, 15)).toBeCloseTo(16);
    expect(radialGap(0, 40, 15)).toBeCloseTo(41);
    expect(radialGap(deg(180), 40, 15)).toBeCloseTo(41);
  });

  it("in between, needs whichever direction clears first", () => {
    // At 45° the labels clear vertically after 15 / sin 45° px of arc, before they clear sideways.
    expect(radialGap(deg(45), 40, 15)).toBeCloseTo(15 / Math.SQRT1_2 + 1);
    // Near the top a short label clears sideways first.
    expect(radialGap(deg(10), 4, 15)).toBeCloseTo(4 / Math.cos(deg(10)) + 1);
  });
});
