/**
 * The "could not open" screen for a preview server that did not start.
 *
 * The two events under playwright/fixtures/waiting-screen/ are what the app
 * sent in a real refused start (../../crates/moss-desktop/tests/owner_takeover_test.rs fails
 * when a real start stops sending them). Here each goes through the real
 * PreviewState and FullWindowScreen, in both engines.
 */
import { readFileSync } from "node:fs";
import { test, expect, type Page } from "../../support/browser-test";

const HARNESS = "/playwright/fixtures/waiting-screen/index.html";
const event = (name: string) =>
  JSON.parse(readFileSync(new URL(`../../../playwright/fixtures/waiting-screen/${name}.json`, import.meta.url), "utf8"));

async function render(page: Page, name: string, look: Record<string, unknown> = {}): Promise<void> {
  await page.goto(HARNESS);
  await page.waitForFunction(() => (window as any).__harnessReady === true);
  await page.evaluate(([e, l]) => (window as any).renderFailure(e, l), [event(name), { folderName: "Field Notes", ...look }] as const);
  await page.evaluate(() => new Promise(requestAnimationFrame));
}

const hint = (page: Page) => page.locator(".moss-waiting-screen__hint");

test("a folder open in another moss app says so and what to close", async ({ page }, testInfo) => {
  await render(page, "failed-other-app");
  await expect(page.locator("[data-title]")).toHaveText("moss could not open Field Notes");
  await expect(hint(page)).toHaveText("Field Notes is open in another moss app. Close it, then try again.");
  await expect(page.locator(".moss-waiting-screen button")).toHaveText(["Try again", "Choose a different folder"]);
  await page.screenshot({ path: testInfo.outputPath("other-app.png") });

  // The server's own line stays folded until asked for.
  await expect(page.locator("details")).not.toHaveAttribute("open", "");
  await page.locator("details summary").click();
  await expect(page.locator("details")).toContainText(event("failed-other-app").payload.message);
  await page.screenshot({ path: testInfo.outputPath("other-app-details.png") });
});

test("a preview that could not start for another reason says that, not that the build stopped", async ({ page }, testInfo) => {
  await render(page, "failed-server");
  await expect(hint(page)).toHaveText("The preview could not start.");
  await expect(page.locator("#moss-waiting-send-logs")).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath("server.png") });
});

test("the other-app line is translated", async ({ page }, testInfo) => {
  await render(page, "failed-other-app", { locale: "zh-hans" });
  await expect(hint(page)).toHaveText("Field Notes 已在另一个青苔应用中打开。请关闭它，然后重试。");
  await page.screenshot({ path: testInfo.outputPath("other-app-zh-hans.png") });
});
