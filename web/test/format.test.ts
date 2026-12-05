import { describe, expect, it } from "vitest";
import { cap, clip, esc, fmt, fmt1, fmt2, fmtRate, place, plural } from "../src/format";
import type { Location, WorkInfo } from "../src/types";

describe("format", () => {
  it("formats numbers with thousands separators", () => {
    expect(fmt(813923)).toBe("813,923");
    expect(fmt1(2505.21)).toBe("2,505.2");
    expect(fmt2(0.2821)).toBe("0.28");
  });

  it("keeps two significant digits in a rate below 0.1", () => {
    expect(fmtRate(0.012286)).toBe("0.012");
    expect(fmtRate(0.1333)).toBe("0.1");
    expect(fmtRate(30.97)).toBe("31");
    expect(fmtRate(0)).toBe("0");
  });

  it("pluralizes", () => {
    expect(plural(1, "word")).toBe("1 word");
    expect(plural(1035, "occurrence")).toBe("1,035 occurrences");
    expect(plural(0, "word")).toBe("0 words");
  });

  it("escapes HTML", () => {
    expect(esc(`<a href="x">o'er & </a>`)).toBe("&#60;a href=&#34;x&#34;&#62;o&#39;er &#38; &#60;/a&#62;");
  });

  it("capitalizes and clips", () => {
    expect(cap("comedy")).toBe("Comedy");
    expect(clip("The Two Gentlemen of Verona", 16)).toBe("The Two Gentlem…");
    expect(clip("Hamlet", 16)).toBe("Hamlet");
  });

  it("places a location", () => {
    const play: WorkInfo = {
      id: 3,
      title: "Hamlet",
      short: "Hamlet",
      genre: "tragedy",
      year: 1600,
      kind: "play",
      tokens: [1, 1],
    };
    const sonnets: WorkInfo = { ...play, short: "Sonnets", kind: "sonnets", genre: "poetry" };
    const l: Location = { work: 3, work_short: "Hamlet", act: 3, scene: 1, speaker: "Ham", line_number: 61234 };
    expect(place(l, play)).toBe("Hamlet 3.1, Ham (line 61,234)");
    expect(place({ ...l, act: 0, speaker: null }, play)).toBe("Hamlet (line 61,234)");
    expect(place({ ...l, work_short: "Sonnets", act: 0, scene: 18, speaker: null }, sonnets)).toBe(
      "Sonnets 18 (line 61,234)",
    );
  });
});
