import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { crateDir } from "../../../../../scripts/asset-aliases.mjs";

const OWNER_STYLE = `
li.comment-item{position:relative}
li.comment-item [data-moss-hide-comment]{position:absolute;top:.25rem;inset-inline-end:.25rem;
opacity:0;transition:opacity .12s ease;font-size:.75rem;padding:.2rem .45rem;cursor:pointer;
border:1px solid #ddd;border-radius:4px;background:#fff;color:#666}
li.comment-item:hover [data-moss-hide-comment],
li.comment-item [data-moss-hide-comment]:focus-visible{opacity:1}`;

const FIXTURE = `<!doctype html><html><head><meta charset="utf-8"></head><body>
  <ol class="comment-list">
    <li class="comment-item" id="comment-artalk-1" data-comment-source="artalk" data-comment-id="1">
      <div class="comment-body">A nice long comment that fills the row so we can check clipping.</div>
      <button type="button" data-moss-hide-comment aria-label="Hide comment">Hide</button>
    </li>
  </ol>
</body></html>`;

test.beforeEach(async ({ page }) => {
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: OWNER_STYLE });
  await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
});

test("Hide control is hidden until hover", async ({ page }) => {
  const btn = page.locator("[data-moss-hide-comment]");
  await expect(btn).toHaveCSS("opacity", "0");
  await page.locator("#comment-artalk-1").hover();
  await expect(btn).toHaveCSS("opacity", "1");
});

test("Hide control stays inside the comment box (not clipped)", async ({ page }) => {
  await page.locator("#comment-artalk-1").hover();
  const li = await page.locator("#comment-artalk-1").boundingBox();
  const btn = await page.locator("[data-moss-hide-comment]").boundingBox();
  expect(li).not.toBeNull();
  expect(btn).not.toBeNull();
  // button fully within the li horizontally and vertically
  expect(btn!.x).toBeGreaterThanOrEqual(li!.x);
  expect(btn!.x + btn!.width).toBeLessThanOrEqual(li!.x + li!.width + 1);
  expect(btn!.y).toBeGreaterThanOrEqual(li!.y - 1);
});

test("injected script creates a Hide button at runtime", async ({ page }) => {
  // No inline button this time — load the REAL injected asset and let it decorate.
  const script = readFileSync(
    resolve(crateDir("moss-build"), "src/ops/serve/js/comment-owner-controls.js"),
    "utf8",
  );
  await page.setContent(`<!doctype html><html><body>
    <ol class="comment-list">
      <li class="comment-item" id="comment-artalk-1" data-comment-source="artalk" data-comment-id="1">
        <div class="comment-body">hi</div>
      </li>
    </ol></body></html>`);
  await page.addScriptTag({ content: script });
  await expect(page.locator('#comment-artalk-1 [data-moss-hide-comment]')).toHaveCount(1);
});
