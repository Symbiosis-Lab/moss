import { test, expect } from "../../support/browser-test";
import { ARTICLE, ARTICLE_URL, pageName, PICTURES } from "../mock-site";

const SEGMENTS = ARTICLE.split("/").slice(2);
const FOLDER = SEGMENTS.at(-2)!;

test.beforeEach(async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForSelector("#moss-editor-root");
});

test("Breadcrumb shows path segments, from the site to the page", async ({
  page,
}) => {
  // Identity comes from data-full-name (visible text strips the .md extension).
  const fullNames = await page.evaluate(() =>
    Array.from(document.querySelectorAll('.nav-grid .seg'))
      .map(s => (s as HTMLElement).dataset.fullName ?? s.textContent?.trim() ?? '')
  );

  for (const name of SEGMENTS) {
    expect(
      fullNames.some(t => t.includes(name)),
      `Expected segment with full name containing "${name}"`,
    ).toBe(true);
  }

  // Verify .md is NOT in the visible breadcrumb text (extension hidden).
  const visibleBc = await page.evaluate(() =>
    Array.from(document.querySelectorAll('.nav-bc-strip .seg.bc'))
      .map(s => s.textContent?.trim() ?? '').join('|')
  );
  expect(visibleBc).not.toContain('.md');
});

test("File tree has no horizontal overflow at narrow widths", async ({ page }) => {
  // Resize the editor pane container to a narrow width.
  await page.evaluate(() => {
    const navBody = document.querySelector('.nav-body') as HTMLElement | null;
    if (navBody) navBody.style.width = '200px';
  });

  const overflow = await page.evaluate(() => {
    const navBody = document.querySelector('.nav-body') as HTMLElement;
    const navGrid = document.querySelector('.nav-grid') as HTMLElement | null;
    return {
      navOverflow: navBody.scrollWidth > navBody.clientWidth,
      gridOverflow: navGrid ? navGrid.scrollWidth > navGrid.clientWidth : false,
    };
  });

  expect(overflow.navOverflow, '.nav-body must not overflow horizontally').toBe(false);
  expect(overflow.gridOverflow, '.nav-grid must not overflow horizontally').toBe(false);
});

test("Each breadcrumb segment has class .seg", async ({ page }) => {
  const segments = page.locator(".nav-grid .seg");
  const count = await segments.count();
  expect(count).toBeGreaterThanOrEqual(4);

  for (let i = 0; i < count; i++) {
    await expect(segments.nth(i)).toHaveClass(/\bseg\b/);
  }
});

test("Folder segments have a .chev (chevron) child", async ({ page }) => {
  // All segments except the last (leaf) should have a chevron
  const folderSegments = page.locator(".nav-grid .seg:not(.leaf)");
  const count = await folderSegments.count();
  expect(count).toBeGreaterThanOrEqual(3);

  for (let i = 0; i < count; i++) {
    const chev = folderSegments.nth(i).locator(".chev");
    await expect(chev).toBeAttached();
  }
});

test("File segment (last) has class .leaf", async ({ page }) => {
  const segments = page.locator(".nav-grid .seg");
  const count = await segments.count();
  const lastSegment = segments.nth(count - 1);
  await expect(lastSegment).toHaveClass(/\bleaf\b/);
});

test("Clicking a folder segment in breadcrumb expands sibling group below", async ({
  page,
}) => {
  // Click the page's folder segment to expand its siblings
  const folderSeg = page.locator(".nav-grid .seg", {
    hasText: FOLDER,
  });
  await folderSeg.click();

  // The segment or its parent should gain the .open class
  await expect(folderSeg).toHaveClass(/\bopen\b/);

  // Sibling files/folders should appear in the nav-grid below the breadcrumb
  const treeItems = page.locator(".nav-grid .dot, .nav-grid .leaf");
  const count = await treeItems.count();
  expect(count).toBeGreaterThan(0);
});

test("Clicking same folder again collapses it", async ({ page }) => {
  const folderSeg = page.locator(".nav-grid .seg", {
    hasText: FOLDER,
  });

  // Open
  await folderSeg.click();
  await expect(folderSeg).toHaveClass(/\bopen\b/);

  // Close
  await folderSeg.click();
  await expect(folderSeg).not.toHaveClass(/\bopen\b/);
});

test("Clicking a sibling file in the tree loads it (file-selected event triggers content update)", async ({
  page,
}) => {
  // Expand a folder to see sibling files
  const folderSeg = page.locator(".nav-grid .seg", {
    hasText: FOLDER,
  });
  await folderSeg.click();

  // Click a sibling file (not the breadcrumb leaf — pick one with known text)
  const siblingFile = page.locator(".nav-body .seg.leaf", {
    hasText: pageName(PICTURES),
  });
  await siblingFile.click();

  // CM6 editor content should update (non-empty)
  const cmContent = page.locator(".moss-editor-cm .cm-content");
  await expect(cmContent).not.toBeEmpty();
});


test("The divider below the breadcrumb starts a resize from a press a few px off its line", async ({ page }) => {
  const handle = page.locator("#divider");
  const box = (await handle.boundingBox())!;
  const x = box.x + box.width / 2;
  const line = box.y + box.height / 2;
  for (const dy of [-5, -3, 3, 5]) {
    await page.mouse.move(x, line + dy);
    await expect(handle, `${dy}px from the line`).toHaveCSS("cursor", "ns-resize");
    await page.mouse.down();
    await expect(handle, `${dy}px from the line`).toHaveClass(/dragging/);
    await page.mouse.up();
    await expect(handle).not.toHaveClass(/dragging/);
  }
});
