import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";

// The Content-Security-Policy in index.html: everything the app does runs under it, and what an attacker would
// need (an inline script, a resource from another site) is blocked.

const FRANKENSTEIN = new URL("../../data/raw/pg84.txt", import.meta.url);

/** Collects the page's CSP violations as "directive uri", from before its first script runs. */
async function watchViolations(page: Page): Promise<() => Promise<string[]>> {
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.defineProperty(window, "cspViolations", { value: seen });
    document.addEventListener("securitypolicyviolation", (e) => seen.push(`${e.violatedDirective} ${e.blockedURI}`));
  });
  return () => page.evaluate(() => (window as unknown as { cspViolations: string[] }).cspViolations);
}

test("the policy allows only the app's own scripts, and no eval", async ({ page }) => {
  await page.goto("/");
  const csp = await page.locator("meta[http-equiv='Content-Security-Policy']").getAttribute("content");
  const directives = new Map(
    (csp ?? "")
      .split(";")
      .map((d) => d.trim().split(/\s+/))
      .map(([k, ...v]) => [k, v]),
  );
  expect(directives.get("default-src")).toEqual(["'none'"]);
  expect(directives.get("script-src")).toEqual(["'self'"]);
  expect(directives.get("connect-src")).toEqual(["'self'"]);
  expect(directives.get("worker-src")).toEqual(["'self'"]);
  expect(directives.get("base-uri")).toEqual(["'none'"]);
  expect(directives.get("form-action")).toEqual(["'none'"]);
});

test("the whole app runs under the policy", async ({ page }) => {
  const violations = await watchViolations(page);
  await page.goto("/?w=love");
  await expect(page.locator("#info")).toContainText("love · ");
  await page.getByText("More statistics").click();
  await expect(page.locator("#p-zipf svg").first()).toBeVisible();
  await page.getByLabel("Radial").check();
  await page
    .locator("#upload")
    .setInputFiles({ name: "pg84.txt", mimeType: "text/plain", buffer: readFileSync(FRANKENSTEIN) });
  await expect(page.locator("h1")).toHaveText("Trie Explorer: Frankenstein");
  await expect(page.locator("#p-position svg").first()).toBeVisible();
  expect(await violations()).toEqual([]);
});

test("an injected inline script or outside image is blocked", async ({ page }) => {
  const violations = await watchViolations(page);
  await page.goto("/?w=love");
  await expect(page.locator("#info")).toContainText("love · ");
  const ran = await page.evaluate(async () => {
    const script = document.createElement("script");
    script.textContent = "window.injected = true";
    const div = document.createElement("div");
    div.innerHTML = `<img src="https://example.invalid/pixel.png">`;
    document.body.append(script, div);
    await new Promise((resolve) => setTimeout(resolve, 200));
    return "injected" in window;
  });
  expect(ran).toBe(false);
  expect(await violations()).toEqual(["script-src-elem inline", "img-src https://example.invalid/pixel.png"]);
});
