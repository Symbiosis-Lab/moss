import { test, expect } from "../../support/browser-test";
import { importBundled } from '../../../scripts/node-bundle.mjs';
import { ARTICLE_URL } from "../mock-site";
const { TITLEBAR_H } = await importBundled<typeof import('@symbiosis-lab/moss-ui/ui/editor/tree/spine-projection')>(
  "export { TITLEBAR_H } from '@symbiosis-lab/moss-ui/ui/editor/tree/spine-projection';",
);

test.beforeEach(async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForSelector("#moss-editor-root");
});

test("Editor has correct zone order: nav-surface → divider → moss-editor-cm", async ({
  page,
}) => {
  // The chip bar is NOT a pane zone: on a mounted markdown file it lives
  // inside the CM scroller as document content — asserted
  // separately below.
  const root = page.locator("#moss-editor-root");
  const expectedOrder = [
    "nav-surface",
    "divider",
    "moss-editor-cm",
  ];

  const actualOrder = await root.evaluate((el, classes) => {
    const children = Array.from(el.children);
    return classes.filter((cls) =>
      children.some((child) => child.classList.contains(cls))
    );
  }, expectedOrder);

  // Verify all zones are present and in correct order
  expect(actualOrder).toEqual(expectedOrder);

  // Verify DOM order by checking indices
  const indices = await root.evaluate((el, classes) => {
    const children = Array.from(el.children);
    return classes.map((cls) =>
      children.findIndex((child) => child.classList.contains(cls))
    );
  }, expectedOrder);

  for (let i = 1; i < indices.length; i++) {
    expect(indices[i]).toBeGreaterThan(indices[i - 1]);
  }
});

test("Nav surface contains nav-grid and nav-right (no fake traffic lights)", async ({
  page,
}) => {
  const nav = page.locator(".nav-surface");
  await expect(nav).toBeVisible();
  await expect(nav.locator(".nav-grid")).toBeAttached();
  await expect(nav.locator(".nav-right")).toBeAttached();
  // Fake traffic lights should NOT be in the editor HTML —
  // real macOS traffic lights are overlaid by the window manager
  await expect(nav.locator(".traffic-lights")).not.toBeAttached();
});

test("Nav surface at rest is exactly the titlebar the tree's height math assumes", async ({
  page,
}) => {
  const box = await page.locator(".nav-surface").boundingBox();
  expect(box).not.toBeNull();
  expect(box!.height).toBe(TITLEBAR_H);
});

test("Import button removed from nav-right (moved to context menu)", async ({ page }) => {
  const navRight = page.locator(".nav-right");
  await expect(navRight).toBeVisible();

  // Import button no longer exists in nav-right — it's now in the folder context menu
  const importBtn = navRight.locator("#imp-btn");
  await expect(importBtn).not.toBeAttached();
});

test("Internal-files toggle button removed from nav-right (moved to root context menu)", async ({ page }) => {
  const navRight = page.locator(".nav-right");
  await expect(navRight).toBeVisible();

  // Hammer button no longer exists in nav-right — toggle is now in the root folder context menu
  const internalBtn = navRight.locator("#editor-internal-btn");
  await expect(internalBtn).not.toBeAttached();
});

test("CM6 editor is mounted and editable", async ({ page }) => {
  const editor = page.locator(".moss-editor-cm");
  await expect(editor).toBeVisible();

  // CM6 creates a .cm-editor inside the mount point
  const cmEditor = editor.locator(".cm-editor");
  await expect(cmEditor).toBeVisible();

  // The content area should be editable
  const cmContent = editor.locator(".cm-content");
  await expect(cmContent).toHaveAttribute("contenteditable", "true");
});

test("Chip bar is document content: inside the CM scroller, above the heading", async ({ page }) => {
  const chipBar = page.locator(".cm-scroller > .chip-bar");
  await expect(chipBar).toBeVisible();

  // Source order inside the scroller: frontmatter chips → inline title →
  // markdown body.
  const order = await page.locator(".cm-scroller").evaluate((el) => {
    const children = Array.from(el.children);
    return {
      chipBar: children.findIndex((c) => c.classList.contains("chip-bar")),
      heading: children.findIndex((c) => c.classList.contains("editor-heading")),
      content: children.findIndex((c) => c.classList.contains("cm-content")),
    };
  });
  expect(order.chipBar).toBeGreaterThanOrEqual(0);
  expect(order.chipBar).toBeLessThan(order.heading);
  expect(order.heading).toBeLessThan(order.content);
});
