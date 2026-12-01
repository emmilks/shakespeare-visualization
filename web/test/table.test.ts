// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { table } from "../src/dashboard";

describe("table view", () => {
  it("builds an accessible, escaped table", () => {
    document.body.innerHTML = table(["Work", "Count"], [["Love's <Labour's>", 1234.5]]);
    const t = document.querySelector("table")!;
    expect([...t.querySelectorAll("thead th")].map((th) => th.getAttribute("scope"))).toEqual(["col", "col"]);
    const row = t.querySelector("tbody tr")!;
    expect(row.querySelector("th")!.getAttribute("scope")).toBe("row");
    expect(row.querySelector("th")!.textContent).toBe("Love's <Labour's>");
    expect(row.querySelector("td")!.textContent).toBe("1,234.5");
    expect(row.querySelector("td")!.className).toBe("num");
  });
});
