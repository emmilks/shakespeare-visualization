import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";

// Opening a text of one's own: a real book (the pinned Frankenstein, downloaded by `npm run build:data`) and files
// that must be refused or shown only as text.

const FRANKENSTEIN = new URL("../../data/raw/pg84.txt", import.meta.url);
const ILIAD = new URL("../../data/raw/pg2199.txt", import.meta.url);

/** Chooses a file named `name` holding `content` in "Open a text…". */
async function open(page: Page, name: string, content: string | Buffer) {
  const buffer = typeof content === "string" ? Buffer.from(content) : content;
  await page.locator("#upload").setInputFiles({ name, mimeType: "text/plain", buffer });
}

/** Fails the test on any page error, console error or dialog (an `alert` from injected markup). */
function watchErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  page.on("dialog", (d) => {
    errors.push(`dialog: ${d.message()}`);
    void d.dismiss();
  });
  return errors;
}

test("opens Frankenstein, searches it, and goes back to Shakespeare", async ({ page }) => {
  const errors = watchErrors(page);
  await page.goto("/?w=monster");
  const info = page.locator("#info");
  await expect(info).toContainText("monster · ");
  await expect(page.locator("#back")).toBeHidden();

  await open(page, "pg84.txt", readFileSync(FRANKENSTEIN));
  const status = page.locator("#corpus-status");
  await expect(status).toHaveText(
    "Exploring “Frankenstein; or, The modern Prometheus” by Mary Wollstonecraft Shelley (pg84.txt): 75,012 words, 7,072 distinct.",
  );
  await expect(page.locator("h1")).toHaveText("Trie Explorer: Frankenstein");
  await expect(info).toHaveText("monster · 31 occurrences · rank 262 (top 3.7%) · only in Frankenstein");
  await expect(page.locator("g.node.role-target")).toHaveCount(1);
  await expect(page).toHaveTitle("monster — Trie Explorer: Frankenstein");

  await page.locator("#q").fill("elizabeth");
  await page.locator("#q").press("Enter");
  await expect(info).toContainText("elizabeth · 88 occurrences");
  // The dashboard counts it by section, in the order of the book, and has no speakers or years.
  const places = page.locator("#p-works");
  await expect(places.locator("h2")).toHaveText("By section");
  await expect(places.locator(".bl-label")).toHaveCount(28);
  await expect(places.locator(".bl-label").first()).toContainText("Letter 1");
  await expect(places.locator(".bl-label").last()).toContainText("Chapter 24");
  await page.getByText("More statistics").click();
  await expect(page.locator("#p-position h2")).toHaveText("Position in the text");
  await expect(page.locator("#p-position svg").first()).toBeVisible();
  await expect(page.locator("#p-speakers, #p-time")).toHaveCount(0);

  await page.getByRole("button", { name: "Back to Shakespeare" }).click();
  await expect(page.locator("h1")).toHaveText("Shakespeare Trie Explorer");
  await expect(status).toBeHidden();
  // The search stays, now on Shakespeare's works.
  await expect(info).toHaveText("elizabeth · 6 occurrences · rank 7,093 (top 24%) · in 2 of 44 works");
  await expect(page.locator("#p-works h2")).toHaveText("Where it’s used");
  await expect(page.locator("#p-position h2")).toHaveText("Position in the play");
  await expect(page.locator("#p-speakers h2")).toHaveText("Who says it");
  expect(errors).toEqual([]);
});

test("names Frankenstein's author and its most frequent words before a search", async ({ page }) => {
  const errors = watchErrors(page);
  await page.goto("/?w=");
  const top = page.locator("#p-top li");
  // Function words ("the", "and") are left out.
  await expect(top.first()).toHaveAttribute("title", "lord: 2,745 occurrences, 31 per 10,000 words");
  await open(page, "pg84.txt", readFileSync(FRANKENSTEIN));
  await expect(page.locator("#info")).toHaveText(
    "75,012 words · 7,072 distinct · Frankenstein by Mary Wollstonecraft Shelley (spoken text). " +
      "Type a word or prefix, or click a branch.",
  );
  await expect(top).toHaveCount(5);
  await expect(top.first()).toHaveAttribute("title", "man: 131 occurrences, 17.5 per 10,000 words");
  await top.nth(1).getByRole("button").click();
  await expect(page.locator("#info")).toContainText("life · 115 occurrences");
  expect(errors).toEqual([]);
});

test("credits the Iliad's author and translator", async ({ page }) => {
  const errors = watchErrors(page);
  await page.goto("/?w=");
  await open(page, "pg2199.txt", readFileSync(ILIAD));
  await expect(page.locator("#corpus-status")).toHaveText(
    /^Exploring “The Iliad” by Homer, translated by Samuel Butler \(pg2199\.txt\): 153,235 words, /,
  );
  await expect(page.locator("#info")).toContainText("· The Iliad by Homer, translated by Samuel Butler (spoken text).");
  expect(errors).toEqual([]);
});

test("refuses files that aren't plain text and shows markup only as text", async ({ page }) => {
  const errors = watchErrors(page);
  await page.goto("/?w=love");
  const status = page.locator("#corpus-status");
  const info = page.locator("#info");
  await expect(info).toContainText("2,285 occurrences");

  // Another format renamed .txt: caught by its first bytes, never sent to the worker.
  await open(page, "report.txt", Buffer.from([0x50, 0x4b, 0x03, 0x04, 0x14, 0x00, 0x06, 0x00]));
  await expect(status).toHaveText(/^report\.txt was not opened\. This file is a ZIP archive/);
  await expect(status).toHaveClass(/error/);
  await open(page, "setup.txt", Buffer.concat([Buffer.from("MZ"), Buffer.alloc(64)]));
  await expect(status).toHaveText(/^setup\.txt was not opened\. This file is a Windows program/);
  await open(page, "latin1.txt", Buffer.from([0x63, 0x61, 0x66, 0xe9]));
  await expect(status).toHaveText(
    "latin1.txt was not opened. The file is not UTF-8 text. Save it with UTF-8 encoding and try again.",
  );
  // Too large: refused by its size before it is read.
  await open(page, "huge.txt", Buffer.alloc(15 * 1024 * 1024 + 1, 0x61));
  await expect(status).toHaveText("huge.txt was not opened. The file is 15.7 MB; the limit is 15 MB.");
  // A control character the page lets through: refused by the Rust checks in the worker.
  await open(page, "bell.txt", "Ring the bell\u0007 twice.");
  await expect(status).toHaveText(
    "bell.txt was not opened. Line 1 contains the control character U+0007: this is not a plain text file.",
  );
  // Nothing switched.
  await expect(page.locator("h1")).toHaveText("Shakespeare Trie Explorer");
  await expect(info).toContainText("2,285 occurrences");

  // Markup is text: the title, the status line and the dashboard show it, nothing runs or loads.
  const title = `<img src=x onerror="alert('title')"><script>alert('script')</script>`;
  const body = `Title: ${title}\n\n*** START OF THE PROJECT GUTENBERG EBOOK X ***\n\nCHAPTER 1.\n\nlove <b>bold</b> <img src=y onerror=alert(2)>\n\nCHAPTER 2.\n\nlove again\n`;
  await open(page, "markup.txt", body);
  await expect(status).toHaveText(
    new RegExp(`^Exploring “${title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}” \\(markup\\.txt\\)`),
  );
  // The heading uses the short title, cut at 60 characters.
  await expect(page.locator("h1")).toHaveText(`Trie Explorer: ${title.slice(0, 60)}`);
  await expect(info).toContainText("love · 2 occurrences");
  await expect(page.locator("#dash")).toContainText("onerror");
  await expect(page.locator("img, script:not([src]):not([type='module'])")).toHaveCount(0);
  expect(errors).toEqual([]);
});
