// An import's row in the shipped ProgressPanel, fed the wire the desktop's
// import task sends: a top-level preview task with no title, its message
// naming the host and the pages so far.
import { expect, test, type Page } from "../../support/browser-test";
import { buildSync } from "esbuild";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../..");
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), "utf8"));
const sheets = [
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
];
const bundle = buildSync({
  entryPoints: [resolve(HERE, "harness", "hairline-hover-harness.ts")],
  bundle: true, format: "iife", platform: "browser", target: "safari15", write: false,
}).outputFiles[0].text;

async function mount(page: Page): Promise<void> {
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>`);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.waitForFunction(() => (window as unknown as { __harness?: unknown }).__harness !== undefined);
}

const pages = (n: number) => `Importing from writer.example · ${n} pages`;
const FAILURE = "Could not reach writer.example.";
const running = (n: number) => ({ state: "running", fraction: null, message: pages(n) });
const send = (page: Page, state: unknown) => page.evaluate((w) => (window as any).__harness.panel.handleJobUpdate(w), {
  id: "7", window_id: "main", scope: "preview", kind: "import", tone: "ambient", title: null, fade_after_ms: null,
  started_at_ms: Date.now(), verb: null, amount: null, elapsed_ms: null, parent: null, state,
});
const panel = (page: Page) => page.locator(".moss-progress-panel");
const shown = (page: Page) => page.locator(".moss-progress-panel:not(.closed)");

test("a running import opens the panel with the host and the page count", async ({ page }, info) => {
  await mount(page);
  await send(page, running(1));
  await send(page, running(42));
  await expect(shown(page)).toContainText(pages(42));
  await page.screenshot({ path: info.outputPath("running.png") });
});

test("a slow page leaves the row in place after 20 s with no tick", async ({ page }, info) => {
  test.setTimeout(60_000);
  await mount(page);
  await send(page, running(42));
  await page.waitForTimeout(20_000);
  await expect(shown(page)).toContainText(pages(42));
  await page.screenshot({ path: info.outputPath("quiet-20s.png") });
});

test("a finished import leaves no row; the door's own line is the result", async ({ page }) => {
  await mount(page);
  await send(page, running(42));
  await expect(shown(page)).toContainText(pages(42));
  await send(page, { state: "succeeded", receipt: null, advisories: [] });
  await page.waitForTimeout(500);
  await expect(page.getByText("Importing from writer.example")).toHaveCount(0);
  await page.waitForTimeout(5_000);
  await expect(page.getByText("Importing from writer.example")).toHaveCount(0);
});

test("a failed import is one notice in the panel", async ({ page }, info) => {
  await mount(page);
  await send(page, running(42));
  await send(page, { state: "failed", advisory: { scope: "Remote", severity: "Blocking", item: null, what: FAILURE, action: "None" } });
  await expect(shown(page)).toContainText(FAILURE);
  await expect(page.getByText(FAILURE)).toHaveCount(1);
  await expect(page.getByText("Importing from writer.example")).toHaveCount(0);
  await page.screenshot({ path: info.outputPath("failed.png") });
});

test("a panel the person minimised stays closed on the next tick", async ({ page }) => {
  await mount(page);
  await send(page, running(42));
  await expect(shown(page)).toContainText(pages(42));
  await page.evaluate(() => (window as any).__harness.panel.dismiss());
  await expect(panel(page)).toHaveClass(/closed/);
  await send(page, running(43));
  await page.waitForTimeout(1_000);
  await expect(panel(page)).toHaveClass(/closed/);
});
