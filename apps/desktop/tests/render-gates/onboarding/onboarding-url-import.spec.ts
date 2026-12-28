/**
 * Playwright e2e spec for the "URL" onboarding card.
 *
 * Drives the onboarding harness at
 * `app/editor/onboarding-harness.html` (Vite port 5202).
 *
 * Flow under test:
 *
 *   Happy path:
 *     1. Empty folder → click "URL" card
 *     2. Inline URL input appears
 *     3. Enter a URL → click Import
 *     4. Assert import begins (startNativeImportTask IPC fires)
 *     5. Assert files materialize
 *     6. Assert editor lands in file mode on a picked landing file
 *
 *   Zero-result variant:
 *     1-3 as above, but configure the harness to return total_pages: 0
 *     4. Assert "Nothing to import" inline label surfaces on the re-expanded URL card
 *     5. Assert cards re-render with the URL as ghost-text in the input
 *
 * Configuration of the underlying `scrape-website` mock happens through
 * `window.__onbHarness.scrapeBehavior` — set before clicking Import.
 */
import { test, expect } from "../../support/browser-test";
import { recordTimingSample } from "../../e2e/helpers/timing-report";

test.describe("Onboarding: URL import card", () => {
  test.beforeEach(async ({ page }) => {
    page.on("pageerror", (err) => console.log(`[browser:error]`, err.message));
    await page.goto("/app/editor/onboarding-harness.html");
    await page.waitForFunction(
      () => (window as unknown as { __onbHarness?: { ready?: boolean } }).__onbHarness?.ready === true,
    );
    await page.evaluate(() => (window as unknown as { __onbHarness: { reset(): void; mountEmpty(): void } }).__onbHarness.reset());
    await page.evaluate(() => (window as unknown as { __onbHarness: { mountEmpty(): void } }).__onbHarness.mountEmpty());
  });

  test("click URL → card expands inline with input + placeholder; other cards remain", async ({ page }) => {
    await page.locator('[data-folder-mode-card="import-url"]').click();
    const input = page.locator("[data-folder-mode-url-input]");
    await expect(input).toBeVisible();
    await expect(input).toHaveAttribute("placeholder", /https:\/\//);
    // Inline-expand (not a full-grid swap): the URL card morphs in place
    // and the other three cards stay present.
    await expect(
      page.locator('[data-folder-mode-card="import-url"].moss-folder-mode__card--url-expanded'),
    ).toBeVisible();
    await expect(page.locator("[data-folder-mode-card]")).toHaveCount(4);
  });

  test("happy path: enter URL → scrape → file materializes → loadFile", async ({ page }) => {
    // Configure the harness mock to return one successful page.
    await page.evaluate(() => {
      (window as unknown as {
        __onbHarness: {
          scrapeBehavior: {
            total_pages: number;
            pages_to_emit: { url: string; body: string }[];
            delay_ms: number;
            result_status: string;
            error_message: string | null;
          };
        };
      }).__onbHarness.scrapeBehavior = {
        total_pages: 1,
        pages_to_emit: [
          { url: "https://example.com/post", body: "# Imported\n\nHappy path body.\n" },
        ],
        delay_ms: 0,
        result_status: "ok",
        error_message: null,
      };
    });

    await page.locator('[data-folder-mode-card="import-url"]').click();
    await page.locator("[data-folder-mode-url-input]").fill("https://example.com/post");
    const t0 = Date.now();
    await page.locator("[data-folder-mode-url-submit]").click();

    // Wait for file to land + loadFile to fire.
    await page.waitForFunction(() => {
      const h = (window as unknown as {
        __onbHarness: {
          fs: Map<string, unknown>;
          currentLoadedFile: string | null;
        };
      }).__onbHarness;
      return h.fs.size > 0 && h.currentLoadedFile !== null;
    }, undefined, { timeout: 10_000 });

    // Step 5: file is on disk.
    const files = await page.evaluate(() => {
      const h = (window as unknown as { __onbHarness: { fs: Map<string, { body: string }> } }).__onbHarness;
      return Array.from(h.fs.entries()).map(([p, e]) => ({ path: p, body: e.body }));
    });
    expect(files.length).toBe(1);
    expect(files[0].path).toBe("/Users/test/my-blog/imported-1.md");
    expect(files[0].body).toContain("Happy path body");

    // Step 4: startNativeImportTask IPC was made.
    const importCall = await page.evaluate(() => {
      const h = (window as unknown as { __onbHarness: { invokes: { command: string; args: unknown[] }[] } }).__onbHarness;
      return h.invokes.find((i) => i.command === "startNativeImportTask") ?? null;
    });
    expect(importCall).not.toBeNull();
    // The native entry receives the source and typed destination.
    expect((importCall as { args: unknown[] }).args[0]).toBe("https://example.com/post");
    expect((importCall as { args: unknown[] }).args[1]).toEqual({ kind: "folder", path: "/Users/test/my-blog" });
    // The site is still empty, so it takes the whole source.
    expect((importCall as { args: unknown[] }).args[2]).toBe(true);
    // The person typed it, so it is their own site.
    expect((importCall as { args: unknown[] }).args[3]).toBe(true);
    const recognised = await page.evaluate(() => (window as unknown as { __onbHarness: { invokes: { command: string; args: unknown[] }[] } }).__onbHarness.invokes.find((i) => i.command === "recogniseImportSource"));
    expect(recognised?.args).toEqual(["https://example.com/post", true]);

    // Step 6: loadFile picked the imported file (no frontmatter, no
    // index.md, so falls through to alphabetical first .md).
    const loaded = await page.evaluate(() => {
      return (window as unknown as { __onbHarness: { currentLoadedFile: string | null } }).__onbHarness.currentLoadedFile;
    });
    expect(loaded).toBe("imported-1.md");

    recordTimingSample({
      phase: "url-import.scrape-complete",
      spec: "onboarding-url-import.spec.ts",
      durationMs: Date.now() - t0,
    });
  });

  test("zero-result variant: total_pages=0 → 'Nothing to import' → URL re-rendered as ghost-text", async ({ page }) => {
    // Configure the harness mock to return zero pages — simulating a
    // URL whose content doesn't match any scrapeable shape.
    await page.evaluate(() => {
      (window as unknown as {
        __onbHarness: {
          scrapeBehavior: {
            total_pages: number;
            pages_to_emit: { url: string; body: string }[];
            delay_ms: number;
            result_status: string;
            error_message: string | null;
          };
        };
      }).__onbHarness.scrapeBehavior = {
        total_pages: 0,
        pages_to_emit: [],
        delay_ms: 0,
        result_status: "ok",
        error_message: null,
      };
    });

    await page.locator('[data-folder-mode-card="import-url"]').click();
    await page.locator("[data-folder-mode-url-input]").fill("https://nowhere.example/empty");
    await page.locator("[data-folder-mode-url-submit]").click();

    // Wait for the handler to re-render the input with the URL as
    // ghost-text. The handler's zero-result branch calls
    // `renderUrlInput(url)` and reattaches the wiring.
    await page.waitForFunction(() => {
      const input = document.querySelector<HTMLInputElement>("[data-folder-mode-url-input]");
      return input?.getAttribute("placeholder") === "https://nowhere.example/empty";
    }, undefined, { timeout: 10_000 });

    // Inline label on the card, not a showToast.
    const inlineLabel = page.locator('[data-folder-mode-card="import-url"] [data-folder-mode-url-status]');
    await expect(inlineLabel).toBeVisible();
    await expect(inlineLabel).toContainText("Nothing to import");

    // No files materialized.
    const fileCount = await page.evaluate(() => {
      const h = (window as unknown as { __onbHarness: { fs: Map<string, unknown> } }).__onbHarness;
      return h.fs.size;
    });
    expect(fileCount).toBe(0);

    // loadFile was NOT called (no file to land on).
    const loaded = await page.evaluate(() => {
      return (window as unknown as { __onbHarness: { currentLoadedFile: string | null } }).__onbHarness.currentLoadedFile;
    });
    expect(loaded).toBeNull();

    // startNativeImportTask IPC was still made (the handler exercised the
    // production path — we're testing the zero-result *response*, not
    // a pre-flight bail-out).
    const importCallsCount = await page.evaluate(() => {
      const h = (window as unknown as { __onbHarness: { invokes: { command: string }[] } }).__onbHarness;
      return h.invokes.filter((i) => i.command === "startNativeImportTask").length;
    });
    expect(importCallsCount).toBe(1);
  });

  test("a folder that already has every page: the card says so, not 'Nothing to import'", async ({ page }) => {
    // The import wrote nothing because the folder's pages were kept; none of
    // them is a page the card can land on.
    await page.evaluate(() => {
      (window as unknown as { __onbHarness: { scrapeBehavior: object } }).__onbHarness.scrapeBehavior = {
        total_pages: 0,
        kept_pages: 47,
        pages_to_emit: [],
        delay_ms: 0,
        result_status: "ok",
        error_message: null,
      };
    });

    await page.locator('[data-folder-mode-card="import-url"]').click();
    await page.locator("[data-folder-mode-url-input]").fill("https://writer.example/");
    await page.locator("[data-folder-mode-url-submit]").click();

    await expect(page.locator("#moss-toast-container .moss-toast")).toContainText("The folder already has all 47 pages");
    await expect(page.locator("[data-folder-mode-url-status]")).toHaveCount(0);
  });

  test("Esc collapses the expanded URL card back to its button face", async ({ page }) => {
    await page.locator('[data-folder-mode-card="import-url"]').click();
    const input = page.locator("[data-folder-mode-url-input]");
    await expect(input).toBeVisible();
    await input.focus();
    await page.keyboard.press("Escape");
    // Collapsed: input gone, card back to plain button face, all 4 cards present.
    await expect(page.locator("[data-folder-mode-url-input]")).toHaveCount(0);
    await expect(
      page.locator('[data-folder-mode-card="import-url"].moss-folder-mode__card--url-expanded'),
    ).toHaveCount(0);
    await expect(page.locator("[data-folder-mode-card]")).toHaveCount(4);
  });

  test("click outside collapses the expanded URL card", async ({ page }) => {
    await page.locator('[data-folder-mode-card="import-url"]').click();
    await expect(page.locator("[data-folder-mode-url-input]")).toBeVisible();
    // Click the "or start with" separator — a stable non-card element outside
    // the card. (The empty state is deliberately bare: no site-header heading
    // band, so the old `.moss-folder-mode__heading` target no longer exists.)
    await page.locator(".moss-folder-mode__cards-or").click();
    await expect(page.locator("[data-folder-mode-url-input]")).toHaveCount(0);
    await expect(page.locator("[data-folder-mode-card]")).toHaveCount(4);
  });
});
