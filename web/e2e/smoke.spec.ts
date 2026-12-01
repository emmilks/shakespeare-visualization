import { expect, test } from "@playwright/test";

// One pass through the main features on the real corpus (1994 edition numbers).

test("search, trie, expand, layouts, dashboard and concordance", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));

  await page.goto("/?w=love");
  const info = page.locator("#info");
  await expect(info).toContainText("2,039 occurrences");
  await expect(info).toContainText("rank 65");

  // Trie: the target node is drawn and described as text.
  await expect(page.locator("g.node.role-target")).toHaveCount(1);
  await expect(page.locator("#trie-text")).toContainText("Path from the root: l (word) → lo (word) → lov → love (word).");

  // Dashboard tiles and charts (loaded lazily).
  await expect(page.locator(".tiles")).toContainText("2,039");
  await expect(page.locator("#p-works .plot svg").last()).toBeVisible();
  await expect(page.locator("#p-zipf .plot svg").last()).toBeVisible();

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

  // Concordance paging.
  const pager = page.locator("#p-kwic .pager span").first();
  await expect(pager).toHaveText("1–20 of 2,039");
  await page.locator("#p-kwic [data-page='1']").first().click();
  await expect(pager).toHaveText("21–40 of 2,039");

  // Clicking a collocate searches it; the back button returns.
  await page.locator("#p-colloc [data-word='hate']").click();
  await expect(page).toHaveURL(/w=hate/);
  await expect(info).toContainText("177 occurrences");
  await page.goBack();
  await expect(info).toContainText("2,039 occurrences");

  // Typing a word that only occurs in stage directions, then turning stage text on.
  await page.locator("#q").fill("exeunt");
  await page.locator("#q").press("Enter");
  await expect(info).toContainText("only occurs in speaker names or stage directions");
  await page.getByRole("button", { name: "include stage text" }).click();
  await expect(info).toContainText("1,035 occurrences");
  await expect(page).toHaveURL(/stage=1/);

  expect(errors).toEqual([]);
});

test("keyboard: / focuses search, Enter on a trie node searches it", async ({ page }) => {
  await page.goto("/?w=love");
  await expect(page.locator("#info")).toContainText("2,039");
  await page.locator("body").press("/");
  await expect(page.locator("#q")).toBeFocused();
  const lovely = page.getByRole("button", { name: /^lovely;/ });
  await lovely.focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/w=lovely/);
});
