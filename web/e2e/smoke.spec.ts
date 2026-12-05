import { expect, test } from "@playwright/test";

// One pass through the main features on the real corpus (numbers from the current Gutenberg edition of eBook #100).

test("search, trie, expand, layouts and the streamlined dashboard", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  const plotRequests: string[] = [];
  page.on("request", (r) => /more-stats|observablehq/.test(r.url()) && plotRequests.push(r.url()));

  await page.goto("/?w=love");
  const info = page.locator("#info");
  await expect(info).toHaveText("love · 2,285 occurrences · rank 63 (top 0.22%) · in 44 of 44 works");

  // Trie: the target node is drawn and described as text.
  await expect(page.locator("g.node.role-target")).toHaveCount(1);
  await expect(page.locator("#trie-text")).toContainText(
    "Path from the root: l (word) → lo (word) → lov → love (word).",
  );

  // Often near, sample lines from five different works, top 10 works.
  await expect(page.locator(".near .chip").first()).toHaveText("dear");
  const samples = page.locator("#p-lines .sample");
  await expect(samples).toHaveCount(5);
  const where = await page.locator("#p-lines .sample-where").allInnerTexts();
  expect(new Set(where.map((w) => w.split(/ \d| ·/)[0])).size).toBe(5);
  await expect(page.locator("#p-works .bar-list li")).toHaveCount(10);
  await page.getByRole("button", { name: "Show all 44 works" }).click();
  await expect(page.locator("#p-works .bar-list li")).toHaveCount(44);

  // No tiles, and Observable Plot is not loaded until "More statistics" opens.
  await expect(page.locator(".tiles")).toHaveCount(0);
  expect(plotRequests).toEqual([]);
  await page.locator("#more > summary").click();
  await expect(page.locator("#more .plot svg").first()).toBeVisible();
  await expect(page.locator("#more")).toContainText("Who says it");
  expect(plotRequests.length).toBeGreaterThan(0);

  // All lines, paged.
  await page.getByRole("button", { name: "Show all 2,285 lines" }).click();
  const pager = page.locator("#p-lines .pager span").first();
  await expect(pager).toHaveText("1–20 of 2,285");
  await page.locator("#p-lines [data-page='1']").first().click();
  await expect(pager).toHaveText("21–40 of 2,285");

  // A "+N" stub opens more branches.
  const stub = page.getByRole("button", { name: /more branches under “lo”/ });
  const before = await stub.getAttribute("aria-label");
  await stub.click();
  await expect(stub).not.toHaveAttribute("aria-label", before!);

  // Layout toggle keeps the URL in step.
  await page.getByRole("radio", { name: "Radial" }).click();
  await expect(page).toHaveURL(/layout=r/);
  await page.getByRole("radio", { name: "Horizontal" }).click();
  await expect(page).toHaveURL(/layout=h/);

  // Clicking a collocate chip searches it; the back button returns.
  await page.locator(".near [data-word='hate']").click();
  await expect(page).toHaveURL(/w=hate/);
  await expect(info).toContainText("186 occurrences");
  await page.goBack();
  await expect(info).toContainText("2,285 occurrences");

  // Typing a word that only occurs in stage directions, then turning stage text on.
  await page.locator("#q").fill("exeunt");
  await page.locator("#q").press("Enter");
  await expect(info).toContainText("only occurs in speaker names or stage directions");
  await expect(page.locator("#dash .notice")).toBeVisible();
  await page.getByRole("button", { name: "include stage text" }).click();
  await expect(info).toContainText("1,095 occurrences");
  await expect(page).toHaveURL(/stage=1/);

  expect(errors).toEqual([]);
});

test("keyboard: / focuses search, Enter on a trie node searches it", async ({ page }) => {
  await page.goto("/?w=love");
  await expect(page.locator("#info")).toContainText("2,285");
  await page.locator("body").press("/");
  await expect(page.locator("#q")).toBeFocused();
  const lovely = page.getByRole("button", { name: /^lovely;/ });
  await lovely.focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/w=lovely/);
});

test("the trie's legend stays above the dashboard in short and narrow windows", async ({ page }) => {
  await page.goto("/?w=");
  await expect(page.locator("#p-top")).toBeVisible();
  const box = async (selector: string) => {
    const b = await page.locator(selector).boundingBox();
    if (!b) throw new Error(`${selector} is not shown`);
    return b;
  };
  for (const size of [
    { width: 1015, height: 504 },
    { width: 800, height: 450 },
    { width: 768, height: 1024 },
  ]) {
    await page.setViewportSize(size);
    const [legend, viz, dash] = [await box(".legend"), await box(".viz"), await box("#dash")];
    // The legend ends inside the trie area, and the dashboard starts below it.
    expect(legend.y + legend.height, `${size.width}×${size.height}`).toBeLessThanOrEqual(viz.y + viz.height + 0.5);
    expect(dash.y, `${size.width}×${size.height}`).toBeGreaterThanOrEqual(legend.y + legend.height - 0.5);
  }
});

test("the corpus's most frequent words are on the dashboard with a word searched", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#info")).toContainText("love · ");
  const top = page.locator("#p-top li");
  await expect(top).toHaveCount(5);
  await expect(top.first()).toHaveAttribute("title", "lord: 2,745 occurrences, 31 per 10,000 words");
  await top.first().getByRole("button").click();
  await expect(page.locator("#info")).toContainText("lord · 2,745 occurrences");
});

test("the word list switches to the least frequent words", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#info")).toContainText("love · ");
  await page.locator("#p-top").getByLabel("Least").check();
  await expect(page.locator("#p-top h2")).toHaveText("Least frequent words");
  const rows = page.locator("#p-top li");
  await expect(rows).toHaveCount(5);
  for (const title of await rows.evaluateAll((li) => li.map((r) => r.getAttribute("title") ?? ""))) {
    expect(title).toMatch(/^[a-z'-]+: 1 occurrence, /);
  }
  await expect(page.locator("#p-top .once")).toHaveText(/^[\d,]+ more words occur only once\.$/);
  await page.locator("#p-top").getByLabel("Most").check();
  await expect(rows.first()).toHaveAttribute("title", "lord: 2,745 occurrences, 31 per 10,000 words");
});

test("More statistics shows the word-frequency histogram", async ({ page }) => {
  await page.goto("/?w=love");
  await expect(page.locator("#info")).toContainText("love · ");
  await page.getByText("More statistics").click();
  await expect(page.locator("#p-freq svg").first()).toBeVisible();
  const rows = page.locator("#p-freq tbody tr");
  await expect(rows.first()).toHaveText("112,608");
  await expect(rows.last()).toHaveText("2,049–4,0962");
});
