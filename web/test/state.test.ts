// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from "vitest";
import { DEFAULT_WORD, readState, writeState } from "../src/state";

describe("URL state", () => {
  beforeEach(() => history.replaceState(null, "", "/"));

  it("has defaults", () => {
    expect(readState()).toEqual({ w: DEFAULT_WORD, stage: false, layout: "h" });
  });

  it("reads the query string", () => {
    history.replaceState(null, "", "/?w=self-&stage=1&layout=r");
    expect(readState()).toEqual({ w: "self-", stage: true, layout: "r" });
    history.replaceState(null, "", "/?w=&layout=x");
    expect(readState()).toEqual({ w: "", stage: false, layout: "h" });
  });

  it("round-trips, pushing or replacing history entries", () => {
    const before = history.length;
    writeState({ w: "o'er", stage: true, layout: "r" }, true);
    expect(history.length).toBe(before + 1);
    expect(readState()).toEqual({ w: "o'er", stage: true, layout: "r" });
    writeState({ w: "love", stage: false, layout: "h" }, false);
    expect(history.length).toBe(before + 1);
    expect(location.search).toBe("?w=love&stage=0&layout=h");
    // Writing the same state again adds nothing.
    writeState({ w: "love", stage: false, layout: "h" }, true);
    expect(history.length).toBe(before + 1);
  });
});
