import { test, expect, type Page } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../.."); // -> moss repo root
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
// Drop relative @imports (can't resolve under setContent); tokens injected separately.
const appCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8").replace(
  /@import\s+['"][^'"]+['"];/g,
  "",
);

// We measure the cascade on NON-button elements: a <div class="moss-icon-button">
// (color), an SVG icon (stroke), and a <div class="moss-glass-pill"> (background).
// Native <button> rendering forces its own color/bg in headless Chromium/WebKit
// (overriding even inline !important) — a harness artifact, not a real-app issue
// (real chrome uses SVG glyphs; the live MCP-bridge check covers the real button).
const FIXTURE = `<!doctype html><html><body>
  <div class="moss-control-panel">
    <div class="moss-icon-button" id="ib"></div>
    <button class="moss-syndication-button"><div class="channel-icon-glyph"><svg class="channel-icon-svg" id="synicon" viewBox="0 0 18 18" stroke="currentColor"><line x1="0" y1="0" x2="18" y2="18"/></svg></div></button>
  </div>
  <div class="moss-icon-button moss-glass-pill" id="pill"></div>
  <div class="moss-progress-panel" data-anchor="nav-pill" id="panel">
    <div class="moss-status-line" id="statusline">Building</div>
    <div class="moss-status-detail" id="statusdetail">12 of 40 pages</div>
    <div class="moss-notice-reason" id="reason">This sentence has to stay readable.</div>
  </div>
  <div id="bare-chrome" style="box-shadow: var(--moss-chrome-elevation-1)"></div>
  <div id="bare-app" style="box-shadow: var(--moss-elevation-1)"></div>
</body></html>`;

async function mount(page: Page, chromeTheme: string | null, dataTheme: string) {
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  await page.addStyleTag({ content: appCss });
  // Disable transitions/animations: .moss-icon-button has `transition: all` and
  // .moss-glass-pill transitions background — without this, a synchronous
  // getComputedStyle read after a data-chrome-theme flip captures the value
  // mid-transition (still at the start) rather than the settled value.
  await page.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
  await page.evaluate(
    ([ct, dt]: [string | null, string]) => {
      document.documentElement.setAttribute("data-theme", dt);
      if (ct) document.documentElement.setAttribute("data-chrome-theme", ct);
      else document.documentElement.removeAttribute("data-chrome-theme");
    },
    [chromeTheme, dataTheme] as [string | null, string],
  );
}

const prop = (page: Page, sel: string, p: string) =>
  page.locator(sel).evaluate((el: Element, name: string) => getComputedStyle(el).getPropertyValue(name), p);

// Alpha channel of an rgb/rgba string (opaque -> 1, unparseable -> -1).
const alphaOf = (page: Page, sel: string) =>
  page.locator(sel).evaluate((el: Element) => {
    const s = getComputedStyle(el).backgroundColor;
    const m = s.match(/rgba?\([\d.]+,\s*[\d.]+,\s*[\d.]+(?:,\s*([\d.]+))?\)/);
    return m ? parseFloat(m[1] ?? "1") : -1;
  });

// THE BUG: OS dark (data-theme=dark) but a LIGHT backdrop (chrome-theme=light)
// must yield DARK glyphs + an opaque-ish pill, not light-gray on a near-invisible pill.
test("light chrome = dark glyph color (icon + svg stroke) + opaque-ish pill", async ({ page }) => {
  await mount(page, "light", "dark");
  expect(await prop(page, "#ib", "color")).toBe("rgb(93, 88, 83)"); // #5d5853
  expect(await prop(page, "#synicon", "stroke")).toBe("rgb(93, 88, 83)");
  expect(await alphaOf(page, "#pill")).toBeGreaterThan(0.5); // light pill ~0.9, not 0.08/0.14
});

test("dark chrome = light glyph color (icon + svg stroke)", async ({ page }) => {
  await mount(page, "dark", "dark");
  expect(await prop(page, "#ib", "color")).toBe("rgb(200, 195, 188)"); // #c8c3bc
  expect(await prop(page, "#synicon", "stroke")).toBe("rgb(200, 195, 188)");
});

test("data-chrome-theme overrides data-theme for chrome tokens", async ({ page }) => {
  // data-theme=dark alone would have given light-gray icons; chrome-theme=light must win.
  await mount(page, "light", "dark");
  expect(await prop(page, "#ib", "color")).toBe("rgb(93, 88, 83)");
  // And the inverse: data-theme=light shell, but a DARK previewed page -> dark chrome.
  await mount(page, "dark", "light");
  expect(await prop(page, "#ib", "color")).toBe("rgb(200, 195, 188)");
});

test("absent data-chrome-theme falls back to a defined floor (no flash to transparent)", async ({ page }) => {
  await mount(page, null, "dark");
  // :root light base applies; pill must have a real (floor) opacity, not transparent.
  expect(await alphaOf(page, "#pill")).toBeGreaterThan(0.3);
  // And the icon resolves to the light base, not an empty/inherited value.
  expect(await prop(page, "#ib", "color")).toBe("rgb(93, 88, 83)");
});

// The advisory panel is a READING surface, and its ink must not sit on a
// different axis from its material: background on [data-chrome-theme] (the
// page), every text rule on [data-theme] (the app). When the two disagreed —
// which is the only case the page axis exists for — body text measured 1.02:1.
//
// Only an engine can answer this. The fix is a local custom-property re-binding
// on the panel scope, so what the children resolve depends on a var() chain
// through an attribute-selected block; jsdom resolves neither half, and the
// jsdom test that claimed to cover the panel's background was asserting a
// literal it had injected itself.
test("panel ink follows the BACKDROP axis, not the app theme", async ({ page }) => {
  await mount(page, "light", "dark"); // OS dark, light site
  expect(await prop(page, "#statusline", "color")).toBe("rgb(44, 40, 37)"); // #2c2825
  expect(await prop(page, "#reason", "color")).toBe("rgb(44, 40, 37)");
  expect(await prop(page, "#statusdetail", "color")).toBe("rgb(102, 98, 94)"); // #66625e

  await mount(page, "dark", "light"); // OS light, dark site
  expect(await prop(page, "#statusline", "color")).toBe("rgb(200, 195, 188)"); // #c8c3bc
  expect(await prop(page, "#reason", "color")).toBe("rgb(200, 195, 188)");
  expect(await prop(page, "#statusdetail", "color")).toBe("rgb(154, 149, 142)"); // #9a958e
});

// The material half: the panel hangs over the preview iframe, where
// backdrop-filter cannot reach, so alpha is the only thing keeping
// the text legible. The pill is near-opaque on a dark page too: a white wash
// there made a mid grey that channel logos could not clear.
test("panel and pill are near-opaque at both poles", async ({ page }) => {
  for (const pole of ["light", "dark"] as const) {
    await mount(page, pole, pole === "light" ? "dark" : "light");
    expect(await alphaOf(page, "#panel")).toBeGreaterThan(0.9);
  }
  await mount(page, "dark", "dark");
  expect(await prop(page, "#pill", "background-color")).toBe("rgba(36, 32, 24, 0.94)");
});

// Depth is on the same axis as the material. The pill's shadow reads the
// chrome pole (--moss-chrome-elevation-N, declared per [data-chrome-theme]),
// not the app's --moss-elevation-N, so a dark page under a light OS casts a
// dark-pole shadow — and vice versa. The bare divs are the two poles' own
// readings; the pill must match the chrome one and differ from the app one
// exactly when the two axes disagree.
test("pill shadow follows the BACKDROP axis, not the app theme", async ({ page }) => {
  for (const [chrome, app] of [
    ["dark", "light"],
    ["light", "dark"],
  ] as const) {
    await mount(page, chrome, app);
    const pill = await prop(page, "#pill", "box-shadow");
    expect(pill).not.toBe("none");
    expect(pill).toBe(await prop(page, "#bare-chrome", "box-shadow"));
    expect(pill).not.toBe(await prop(page, "#bare-app", "box-shadow"));
  }
});
