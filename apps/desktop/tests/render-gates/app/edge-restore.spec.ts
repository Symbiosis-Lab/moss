import { test, expect, type Page } from "../../support/browser-test";
import { buildSync } from "esbuild";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { crateDir } from "../../../../../scripts/asset-aliases.mjs";

/**
 * RENDER GATE: the collapsed-pane edge affordance.
 *
 * Why this has to be a render gate. The affordance paints NOTHING at rest and
 * everything on hover — which jsdom cannot test because it implements no cascade. A hover-revealed tab that stays at
 * opacity 0 forever, or one whose fill silently falls back to `initial`
 * because a token was renamed, fails nothing anywhere else in the suite.
 *
 * What it asserts, in BOTH themes and BOTH engines:
 *   1. opacity 0 at rest, 1 after hover plus the 150ms dwell;
 *   2. the mark is a 2px capsule (`::before`) whose fill resolves to the app's
 *      `--moss-color-muted` — the one mid-tone token that clears WCAG 1.4.11's
 *      3:1 against both white and black in both themes, since it paints over
 *      the user's own site — and the chevron is the SECOND tier: hidden while
 *      the just-in-time reveal is merely marking a place, shown only under a
 *      real pointer or focus. Both tiers are pseudo/child paint inside a box
 *      that never moves, which is what keeps the Fitts rule below intact;
 *   3. the strip never grows on hover (the Fitts violation the vocabulary
 *      bans), and stays at SC 2.5.8's 24px floor;
 *   4. under `prefers-reduced-motion` the FADE is dropped but the DWELL
 *      survives — `transition: none` would kill the delay too and pop the tab
 *      the instant the pointer crossed the edge, for exactly the users most
 *      sensitive to flicker. The same defect in `.moss-webview-divider` is
 *      pinned here too.
 *   5. the right-edge mirror hands pointer events to the tab only once it is
 *      visible, so the editor's 6px scrollbar at that edge stays grabbable;
 *   6. neither tab wears the engine's own button chrome. The two edges are
 *      different ELEMENT TYPES — the left strip is the `<button>`, the right
 *      TAB is — so "one shared sheet, so they cannot drift" only holds if the
 *      sheet resets both (else the right tab paints a 2px `outset` bevel with an
 *      arrow cursor);
 *   7. keyboard focus reveals the tab and rings it in accent on BOTH edges.
 *      A single `:focus-visible` selector would match the left
 *      strip and never the right one, leaving a tab stop that paints nothing
 *      while focused.
 *
 * Self-contained: no MOSS_BIN, no site build, no dev server — the branch's real
 * stylesheets are injected into `page.setContent`, and the left strip's markup
 * is read out of `index.html` rather than retyped. Which sheets depends on the
 * edge: the shell's `style.css` for the left, the editor's `editor.css` for the
 * right, because the editor never loads `style.css`.
 *
 *   npx playwright test -c playwright/edge-restore.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../.."); // -> moss repo root

type DividerCall = { command: string; args: Record<string, unknown> };
declare global {
  interface Window { dividerCalls: DividerCall[]; }
}

// Exercise the shipped divider handlers, with only native IPC substituted.
const dividerBundle = buildSync({
  stdin: {
    contents: `import { initializeDivider, showDivider, updateDividerPosition } from './app/divider';
      initializeDivider(); showDivider(); updateDividerPosition(500);`,
    resolveDir: ROOT,
  },
  bundle: true,
  format: "iife",
  platform: "browser",
  target: "safari15",
  write: false,
}).outputFiles[0].text;

const stripImports = (css: string): string =>
  css.replace(/@import\s+(?:url\()?['"][^'"]+['"]\)?\s*;/g, "");

const tokensCss = readFileSync(
  resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"),
  "utf8",
);
const edgeCss = readFileSync(
  resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/edge-restore.css"),
  "utf8",
);
const appCss = stripImports(
  readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8"),
);
// The EDITOR's cascade, for the right-edge half. The two edges are different
// element types, so measuring the right one under the shell's sheets is
// measuring the wrong page: the editor loads no `style.css`, and it was the
// absence of any `button` rule there that let the right tab keep the engine's
// own 2px `outset` bevel.
const editorTokensCss = readFileSync(
  resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css"),
  "utf8",
);
const editorCss = stripImports(
  readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"), "utf8"),
);

// Native IPC, recorded: every invoke lands in window.dividerCalls.
const mockIpc = (page: Page) => page.evaluate(() => {
  const calls: DividerCall[] = [];
  Object.assign(window, {
    dividerCalls: calls,
    __TAURI__: { core: {} },
    __TAURI_INTERNALS__: {
      invoke: async (command: string, args: Record<string, unknown>) => {
        calls.push({ command, args });
        return command === "get_divider_info" ? [500, 1400] : null;
      },
    },
  });
});

test("the split divider is grabbed only within its 8px preview-side target", async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 800 });
  const index = readFileSync(resolve(ROOT, "app/index.html"), "utf8");
  const divider = index.match(/<div class="moss-webview-divider"[^>]*><\/div>/)![0];
  const iframe = index.match(/<iframe\s+id="moss-preview-iframe"[\s\S]*?<\/iframe>/)![0];
  await page.setContent(`<!doctype html><html><head></head><body>${iframe}${divider}</body></html>`);
  for (const content of [tokensCss, appCss]) await page.addStyleTag({ content });
  await mockIpc(page);
  await page.evaluate(() => {
    (document.getElementById("moss-preview-iframe") as HTMLIFrameElement).srcdoc =
      '<body style="margin:0"><button style="width:100%;height:100vh" onclick="this.dataset.clicked=\'yes\'">Preview content</button></body>';
  });
  await page.addScriptTag({ content: dividerBundle });
  const target = page.locator("#moss-webview-divider");
  await expect(target).toHaveCSS("left", "0px");
  await expect(target).toHaveCSS("width", "8px");
  for (const [x, y] of [[1, 100], [3, 400], [6, 700]]) {
    await page.evaluate(() => { window.dividerCalls.length = 0; });
    await page.mouse.move(x, y);
    await expect(target).toHaveCSS("cursor", "col-resize");
    await page.mouse.down();
    await expect(target).toHaveClass(/dragging/);
    await page.mouse.move(x + 60, y, { steps: 6 });
    await page.mouse.up();
    await expect.poll(() => page.evaluate(() =>
      window.dividerCalls.filter(c => c.command === "set_divider_position" && c.args.commit),
    )).toEqual([{ command: "set_divider_position", args: { position: 560, commit: true } }]);
    await expect(target).not.toHaveClass(/dragging/);
    await expect(target).toHaveCSS("width", "8px");
  }
  // A drag pressed 29pt right of the line belongs to the preview.
  await page.evaluate(() => { window.dividerCalls.length = 0; });
  await page.mouse.move(29, 400);
  await page.mouse.down();
  await page.mouse.move(89, 400, { steps: 6 });
  await page.mouse.up();
  expect(await page.evaluate(() => window.dividerCalls.filter(c => c.command === "set_divider_position"))).toEqual([]);
  await page.mouse.click(8, 400);
  await expect(page.frameLocator("#moss-preview-iframe").locator("button")).toHaveAttribute("data-clicked", "yes");
});

// Every modal shares BaseModal's scrim; this one carries no class of its own.
const modalBundle = buildSync({
  stdin: {
    contents: `import { BaseModal } from '@symbiosis-lab/moss-ui/ui/shared/ui/base-modal';
      class Plain extends BaseModal { renderContent() {
        const b = document.createElement('button');
        b.textContent = 'OK'; b.style.cssText = 'display:block;width:900px;max-width:100%;height:200px';
        b.onclick = () => { b.dataset.clicked = 'yes'; };
        return b;
      } }
      new Plain().open();`,
    resolveDir: ROOT,
  },
  bundle: true, format: "iife", platform: "browser", target: "safari15", write: false,
}).outputFiles[0].text;

test("with any modal open the divider still drags, and the dialog box keeps its own presses", async ({ page }) => {
  // A 420px preview: the shell insets its body by the 500px panel.
  await page.setViewportSize({ width: 920, height: 800 });
  const index = readFileSync(resolve(ROOT, "app/index.html"), "utf8");
  const divider = index.match(/<div class="moss-webview-divider"[^>]*><\/div>/)![0];
  await page.setContent(`<!doctype html><html><head></head><body>${divider}</body></html>`);
  const modalCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css"), "utf8");
  const shellCss = readFileSync(resolve(ROOT, "app/style.css"), "utf8");
  for (const content of [tokensCss, appCss, stripImports(modalCss), stripImports(shellCss)]) await page.addStyleTag({ content });
  await mockIpc(page);
  await page.addScriptTag({ content: dividerBundle });
  await page.addScriptTag({ content: modalBundle });
  const dialog = page.locator(".moss-modal.visible");
  await expect(dialog).toBeVisible();
  // The seam is the band's left edge. The band is under 480px, so the dialog spares no margin except on the seam side: it keeps the
  // divider's grab zone clear there and may touch the window's far edge.
  const grab = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--moss-divider-width")));
  expect(grab).toBeGreaterThan(0);
  await expect.poll(async () => Math.round((await dialog.boundingBox())!.x)).toBe(grab);
  const box = (await dialog.boundingBox())!;
  expect(Math.round(box.x + box.width)).toBe(420);

  await page.evaluate(() => { window.dividerCalls.length = 0; });
  await page.mouse.move(3, 400);
  await expect(page.locator("#moss-webview-divider")).toHaveCSS("cursor", "col-resize");
  await page.mouse.down();
  await page.mouse.move(63, 400, { steps: 6 });
  await page.mouse.up();
  await expect.poll(() => page.evaluate(() =>
    window.dividerCalls.filter(c => c.command === "set_divider_position" && c.args.commit).length)).toBe(1);
  await expect(dialog).toBeVisible();

  await page.evaluate(() => { window.dividerCalls.length = 0; });
  await page.mouse.click(24, 400);
  await expect(dialog.locator("button")).toHaveAttribute("data-clicked", "yes");
  expect(await page.evaluate(() => window.dividerCalls.filter(c => c.command === "get_divider_info").length)).toBe(0);
});

// The panel half of the same seam: the strip the native panel webview carries.
const panelScript = readFileSync(resolve(ROOT, "../../crates/moss-desktop/src/plugins/commands.rs"), "utf8")
  .match(/pub const DIVIDER_EDGE_SCRIPT: &str = r#"([\s\S]*?)"#;/)![1];

test("the panel side of the divider takes a press just left of the line and leaves the editor's scrollbar alone", async ({ page, browserName }) => {
  await page.setViewportSize({ width: 500, height: 600 });
  const lines = Array.from({ length: 200 }, (_, i) => `<p>Line ${i} of the editor text.</p>`).join("");
  // In the head, not added later: WebKit styles a scrollbar when its scroller first lays out.
  await page.setContent(`<!doctype html><html><head><style>${editorTokensCss}${editorCss}</style></head>
    <body style="margin:0"><div id="scroller" style="height:100vh;overflow-y:auto">${lines}</div></body></html>`);
  await mockIpc(page);
  await page.addScriptTag({ content: panelScript });
  await page.evaluate(() => (window as unknown as { __moss_divider_enabled(on: boolean): void }).__moss_divider_enabled(true));
  const downs = () => page.evaluate(() =>
    window.dividerCalls.filter(c => (c.args.input as { phase: string }).phase === "down").length);

  // The line a person sees is the panel's own 2px edge, inside the strip: offsets
  // count from its left side, as the cursor was measured in the built app.
  const line = await page.evaluate(() => document.getElementById("__moss_edge")!.getBoundingClientRect().left);
  expect(line).toBe(498);
  for (const offset of [1, 3, 5, 6]) {
    await page.evaluate(() => { window.dividerCalls.length = 0; });
    await page.mouse.move(line - offset, 300);
    await expect(page.locator("#__moss_divider_input")).toHaveCSS("cursor", "col-resize");
    await page.mouse.down();
    await page.mouse.up();
    expect(await downs(), `press ${offset}px left of the line`).toBe(1);
  }
  // Past the strip a press is the editor's.
  await page.evaluate(() => { window.dividerCalls.length = 0; });
  await page.mouse.click(line - 7, 300);
  expect(await downs(), "press 7px left of the line").toBe(0);

  // The scrollbar sits clear of the strip: a press on it reaches the scroller.
  const bar = await page.evaluate(() => {
    const s = document.getElementById("scroller")!;
    const r = s.getBoundingClientRect();
    return { left: r.left + s.clientLeft + s.clientWidth, right: r.right - s.clientLeft };
  });
  expect(bar.right).toBeLessThanOrEqual(line - 6);
  // Chromium gives the bar no width here; WebKit, the real engine, draws it.
  if (browserName === "webkit") expect(bar.right - bar.left).toBeGreaterThan(0);
  const x = bar.right - 1;
  expect(await page.evaluate(([px]) => !!document.elementFromPoint(px, 20)?.closest("#scroller"), [x])).toBe(true);
  await page.evaluate(() => { window.dividerCalls.length = 0; });
  await page.mouse.click(x, 20);
  expect(await downs()).toBe(0);
});

// The contract token this affordance is specified against. Read from the SSOT
// so a rename or a value change lands here rather than in a stale literal.
const contractTokens = JSON.parse(
  readFileSync(
    resolve(crateDir("moss-core"), "src/contract/tokens.json"),
    "utf8",
  ),
) as { color: Record<string, { $value: { light: string; dark: string } }> };

// The site contract's light and dark pair.
const CONTRACT_MUTED = contractTokens.color["moss-color-muted"].$value;

/** #rrggbb -> "rgb(r, g, b)", the form getComputedStyle returns. */
function toRgb(hex: string): string {
  const n = parseInt(hex.slice(1), 16);
  return `rgb(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255})`;
}

/** What a `--moss-*` colour token resolves to in THIS page, as `rgb(...)`. */
async function tokenRgb(page: Page, name: string): Promise<string> {
  const raw = await page.evaluate(
    (n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(),
    name,
  );
  return toRgb(raw);
}

/**
 * What the tab is actually filled with, per theme, in moss's OWN windows.
 *
 * The app shell deliberately diverges from the site contract in dark: it has a
 * dark value of its own, read here from tokens.css, because app chrome sits on a
 * lighter background than a dark site does. That divergence is declared in
 * tokens.css and guarded by `app_shell_token_guard_test.rs`
 * (INTENTIONALLY_DIVERGENT), so this gate asserts what the app resolves, and
 * the contract check below pins that we are still spending the same token.
 * Both values clear 3:1 against white and black, which is the property the
 * decision actually required.
 */
const APP_DARK_MUTED = /\[data-theme="dark"\]\s*\{[^}]*?--moss-color-muted:\s*(#[0-9a-f]{6})/.exec(
  tokensCss.replace(/\/\*[\s\S]*?\*\//g, ""),
)![1];
const EXPECTED_FILL = {
  light: toRgb(CONTRACT_MUTED.light),
  dark: toRgb(APP_DARK_MUTED),
} as const;

/**
 * The shell's left strip, READ OUT OF index.html rather than retyped.
 *
 * A hand-copied fixture measures the fixture. Rename `moss-edge-restore--left`
 * (or drop the class entirely) in index.html and a retyped copy stays green
 * while the shipped strip paints nothing — the failure moss's own conventions
 * name: "a selector that matches nothing does not throw". `id` is rewritten to
 * `left` only so the selectors below read as a pair with `right`; everything
 * that gets measured — tag, classes, structure — is the shipped markup.
 */
const LEFT_STRIP = (() => {
  const html = readFileSync(resolve(ROOT, "app/index.html"), "utf8");
  const m = html.match(
    /<button[^>]*class="moss-edge-restore[^"]*"[\s\S]*?<\/button>/,
  );
  if (!m) throw new Error("index.html no longer contains a .moss-edge-restore button");
  // Drop `hidden` — the shell arms the strip at runtime; a display:none element
  // has no computed geometry to assert on.
  return m[0].replace(/\sid="[^"]*"/, ' id="left"').replace(/\shidden/, "");
})();

/**
 * The editor's right strip. Still written out here, because `mount()` cannot be
 * imported into a playwright page (it pulls the Tauri event API). What keeps it
 * honest is a jsdom test rather than a comment: `app/editor/__tests__/
 * edge-restore.test.ts` asserts the real mount() emits exactly this tag, class
 * and nesting, so a drift fails there instead of passing quietly here.
 */
const RIGHT_STRIP = /* html */ `
  <div class="moss-edge-restore moss-edge-restore--right" id="right">
    <button class="moss-edge-restore__tab" type="button" aria-label="Back to split view">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor"
           stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6"/></svg>
    </button>
  </div>`;

const FIXTURE = /* html */ `<!doctype html><html><head><meta charset="utf-8">
<style>html,body{height:100%;margin:0;background:#fff}</style>
</head><body>
  <button id="before" type="button">focus starts here</button>
  ${LEFT_STRIP}
  ${RIGHT_STRIP}
  <!-- The shell divider, for the reduced-motion half of this gate. -->
  <div class="moss-webview-divider" id="divider"></div>
</body></html>`;

/**
 * Which webview's sheets to load. The affordance is shared byte-for-byte, but
 * the two webviews are not: the shell loads `style.css`, the editor loads
 * `editor.css` and never sees `style.css` at all. Measuring the right edge
 * under the shell's cascade is measuring a page that does not exist.
 */
type Cascade = "shell" | "editor";

async function mount(
  page: Page,
  theme: "light" | "dark",
  motion: "no-preference" | "reduce" = "no-preference",
  cascade: Cascade = "shell",
): Promise<void> {
  // `page.emulateMedia`, not the `reducedMotion` fixture option: measured on
  // playwright 1.61, a describe-level `test.use({ reducedMotion: 'reduce' })`
  // leaves `matchMedia('(prefers-reduced-motion: reduce)')` FALSE in the page,
  // so the media block under test would never be entered and the gate would
  // pass by not looking.
  await page.emulateMedia({ reducedMotion: motion });
  await page.setViewportSize({ width: 900, height: 700 });
  await page.setContent(FIXTURE);
  await page.addStyleTag({ content: tokensCss });
  if (cascade === "editor") await page.addStyleTag({ content: editorTokensCss });
  await page.addStyleTag({ content: edgeCss });
  await page.addStyleTag({
    content: cascade === "editor" ? editorCss : appCss,
  });
  await page.evaluate((t) => {
    document.documentElement.setAttribute("data-theme", t);
  }, theme);
}

const TAB_LEFT = "#left .moss-edge-restore__tab";
const TAB_RIGHT = "#right .moss-edge-restore__tab";

/**
 * A computed property of the tab's `::before` — the 2px capsule that IS the
 * mark. `toHaveCSS` cannot address a pseudo-element, and the paint moved into
 * one deliberately: the tab's own box stays 24px wide because it is the right
 * edge's click target, while what is drawn shrank to a hairline.
 */
async function markStyle(
  page: Page,
  tabSelector: string,
  prop: string,
): Promise<string> {
  return await page.evaluate(
    ([sel, p]) =>
      getComputedStyle(document.querySelector(sel)!, "::before").getPropertyValue(p),
    [tabSelector, prop] as const,
  );
}

for (const theme of ["light", "dark"] as const) {
  test.describe(`collapsed-pane edge — ${theme}`, () => {
    test("paints nothing at rest, and the strip's cursor is the only signal", async ({
      page,
    }) => {
      await mount(page, theme);
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "0");
      await expect(page.locator(TAB_RIGHT)).toHaveCSS("opacity", "0");
      // `cursor: pointer` carries the resting state, with no dwell at all.
      await expect(page.locator("#left")).toHaveCSS("cursor", "pointer");
    });

    test("hover plus the 150ms dwell fades the tab in", async ({ page }) => {
      await mount(page, theme);
      await page.mouse.move(12, 400); // inside the 24px strip, below the 48px band
      // Dwell (150ms) + fade (120ms), with slack for a loaded CI runner.
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1", {
        timeout: 2000,
      });
    });

    test("the reveal carries the 150ms dwell, so a pass-through never strobes", async ({
      page,
    }) => {
      await mount(page, theme);
      const tab = page.locator(TAB_LEFT);
      // The dwell is a transition-DELAY, which is why it survives a pointer
      // crossing the band: the fade never starts. Asserted as computed style
      // rather than by sampling opacity mid-flight — a CDP round trip is
      // slower than the 270ms the whole reveal takes, so a timing sample would
      // measure the harness.
      await expect(tab).toHaveCSS("transition-delay", "0.15s");
      await expect(tab).toHaveCSS("transition-duration", "0.12s");
      await expect(tab).toHaveCSS("transition-property", "opacity");
    });

    test("the mark is a 2px --moss-color-muted capsule, not a filled plate", async ({
      page,
    }) => {
      await mount(page, theme);
      await page.mouse.move(12, 400);
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1", {
        timeout: 2000,
      });
      // The paint lives in `::before` and is a hairline. The tab's own box is
      // transparent — it is a hit target, not a plate. A 24×48 slab of solid
      // colour was the only block of flat fill moss put over the user's page.
      expect(await markStyle(page, TAB_LEFT, "width")).toBe("2px");
      expect(await markStyle(page, TAB_LEFT, "background-color")).toBe(
        EXPECTED_FILL[theme],
      );
      await expect(page.locator(TAB_LEFT)).toHaveCSS(
        "background-color",
        "rgba(0, 0, 0, 0)",
      );
      // …and it is that token, not a literal that happens to match today.
      const tokenValue = await page.evaluate(() =>
        getComputedStyle(document.documentElement)
          .getPropertyValue("--moss-color-muted")
          .trim(),
      );
      expect(toRgb(tokenValue)).toBe(EXPECTED_FILL[theme]);
    });

    test("the chevron rides the mark — painted on the reveal as well as on hover", async ({
      page,
    }) => {
      await mount(page, theme);
      const chevron = page.locator(`${TAB_LEFT} > svg`);
      // The collapse-time reveal is the one moment the user's attention is at
      // this edge, so it carries BOTH tiers: a bare capsule can mark a place,
      // but only the chevron says the thing is interactive and which way the
      // pane opens. The glyph has no opacity rule of its own — it rides the
      // tab's — so an added gating selector would silently break this.
      await page.locator("#left").evaluate((el) => el.classList.add("is-revealed"));
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1", {
        timeout: 2000,
      });
      await expect(chevron).toHaveCSS("opacity", "1");
      // …and on an ordinary hover too.
      await page.locator("#left").evaluate((el) => el.classList.remove("is-revealed"));
      await page.mouse.move(12, 400);
      await expect(chevron).toHaveCSS("opacity", "1", { timeout: 2000 });
      // Stroked in the same token as the capsule: with the plate gone there is
      // nothing behind the glyph to carry its contrast, so it has to clear the
      // backdrop on its own.
      await expect(chevron).toHaveCSS("color", EXPECTED_FILL[theme]);
    });

    test("a real pointer keeps the mark painted once the hold's class comes off", async ({
      page,
    }) => {
      // The exact substitution the bounded-hold fix made. The JS timer now drops
      // `.is-revealed` unconditionally at 1.2s, and "never fades out from under
      // the cursor" is `:hover`'s job instead — so this is the assertion that
      // says the promise survived the deletion. It needs an engine: jsdom has no
      // `:hover` at all, which is exactly why the old code tried to hand-roll
      // one out of remembered coordinates.
      await mount(page, theme);
      const strip = page.locator("#left");
      await strip.evaluate((el) => el.classList.add("is-revealed"));
      await page.mouse.move(12, 400);
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1", {
        timeout: 2000,
      });
      await strip.evaluate((el) => el.classList.remove("is-revealed"));
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1");
      expect(await markStyle(page, TAB_LEFT, "background-color")).toBe(
        EXPECTED_FILL[theme],
      );
    });

    test("the tab is 24×64 and the strip never grows on hover", async ({
      page,
    }) => {
      await mount(page, theme);
      const strip = page.locator("#left");
      await expect(strip).toHaveCSS("width", "24px"); // SC 2.5.8's floor
      await page.mouse.move(12, 400);
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1", {
        timeout: 2000,
      });
      // A target that changes size mid-approach is a Fitts violation.
      // Revealing the chevron is not that: it is paint
      // inside a box that does not move, which is why BOTH boxes are pinned
      // here after the hover, not just the strip's.
      await expect(strip).toHaveCSS("width", "24px");
      const tab = page.locator(TAB_LEFT);
      await expect(tab).toHaveCSS("width", "24px");
      await expect(tab).toHaveCSS("height", "64px");
    });

    test("the just-in-time reveal shows the tab with no pointer at all", async ({
      page,
    }) => {
      await mount(page, theme);
      await page.locator("#left").evaluate((el) => el.classList.add("is-revealed"));
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1", {
        timeout: 2000,
      });
      // No dwell on a reveal — the collapse just happened.
      await expect(page.locator(TAB_LEFT)).toHaveCSS("transition-delay", "0s");
    });

    test("both edges clear the 48px chrome band", async ({ page }) => {
      await mount(page, theme);
      for (const id of ["#left", "#right"]) {
        const box = await page.locator(id).boundingBox();
        expect(box!.y).toBe(48);
      }
    });

    test("the left tab is inert — the strip is the click target", async ({
      page,
    }) => {
      await mount(page, theme);
      // If the span ever took pointer events, crossing its 24×48 box would
      // retarget hover and press away from the button that actually opens.
      await expect(page.locator(TAB_LEFT)).toHaveCSS("pointer-events", "none");
    });

    test("pressing the strip darkens both tiers of the mark", async ({ page }) => {
      await mount(page, theme);
      const pressed = await tokenRgb(page, "--moss-color-text-secondary");
      await page.mouse.move(12, 400);
      await expect(page.locator(TAB_LEFT)).toHaveCSS("opacity", "1", {
        timeout: 2000,
      });
      await page.mouse.down();
      // `:active` on the strip, not the tab — the span is inert. The capsule
      // and the chevron move together, or a press would half-register.
      expect(await markStyle(page, TAB_LEFT, "background-color")).toBe(pressed);
      await expect(page.locator(TAB_LEFT)).toHaveCSS("color", pressed);
      await page.mouse.up();
    });
  });
}

test.describe("collapsed-pane edge — right-edge mirror", () => {
  test("the tab takes pointer events only once it is visible", async ({ page }) => {
    await mount(page, "light");
    // At rest the whole strip is inert, so the editor's 6px scrollbar at this
    // same edge stays grabbable.
    await expect(page.locator("#right")).toHaveCSS("pointer-events", "none");
    await expect(page.locator(TAB_RIGHT)).toHaveCSS("pointer-events", "none");

    // During the dwell the tracker has set `.is-hot` but not `.is-armed`: the
    // tab is fading in and STILL must not intercept a scrollbar grab.
    await page.locator("#right").evaluate((el) => el.classList.add("is-hot"));
    await expect(page.locator(TAB_RIGHT)).toHaveCSS("pointer-events", "none");

    await page.locator("#right").evaluate((el) => el.classList.add("is-armed"));
    await expect(page.locator(TAB_RIGHT)).toHaveCSS("pointer-events", "auto");
    await expect(page.locator(TAB_RIGHT)).toHaveCSS("opacity", "1", {
      timeout: 2000,
    });
  });

  test("the mirror sits at the right edge, the left one at the left", async ({
    page,
  }) => {
    await mount(page, "light");
    const left = (await page.locator("#left").boundingBox())!;
    const right = (await page.locator("#right").boundingBox())!;
    expect(left.x).toBe(0);
    expect(Math.round(right.x + right.width)).toBe(900);
  });

  test("the tab wears no browser chrome, under the EDITOR's own sheets", async ({
    page,
  }) => {
    // The right tab is a `<button>` (the strip there is an inert `<div>`), and
    // the editor loads no sheet that resets one. Left unreset it painted a 2px
    // `outset` bevel — which border-box squeezed the chevron inside, following
    // the 8px radius — and an arrow cursor where the left tab shows a hand.
    // Measured in chromium AND webkit. None of the properties the rest of this
    // gate asserts move under a border-box border, so no other test sees it.
    await mount(page, "light", "no-preference", "editor");
    const tab = page.locator(TAB_RIGHT);
    for (const side of ["top", "right", "bottom", "left"] as const) {
      await expect(tab).toHaveCSS(`border-${side}-width`, "0px");
    }
    await expect(tab).toHaveCSS("padding-top", "0px");
    await expect(tab).toHaveCSS("cursor", "pointer");
    // The chevron's box is the tab's box — no border eating 4px of it. And it
    // stays 24px wide even though the mark inside it is 2px: this box IS the
    // click target on the right edge, where the strip itself is inert, so
    // shrinking it to fit the paint would drop it under SC 2.5.8's floor.
    const box = (await tab.boundingBox())!;
    expect(box.width).toBe(24);
    expect(box.height).toBe(64);
  });

  test("the mark is the same 2px muted capsule in the editor too", async ({
    page,
  }) => {
    await mount(page, "light", "no-preference", "editor");
    await page.locator("#right").evaluate((el) => el.classList.add("is-hot"));
    const muted = await tokenRgb(page, "--moss-color-muted");
    expect(await markStyle(page, TAB_RIGHT, "background-color")).toBe(muted);
    expect(await markStyle(page, TAB_RIGHT, "width")).toBe("2px");
    // `.is-hot` is the right edge's `:hover` — it reveals the chevron there.
    await expect(page.locator(`${TAB_RIGHT} > svg`)).toHaveCSS("opacity", "1", {
      timeout: 2000,
    });
  });
});

// On a Mac, plain Tab skips buttons and links unless the user has turned on
// System Settings' "Keyboard navigation" — Option+Tab always reaches them
// regardless of that setting, same as it does in real Safari/WKWebView.
// Everywhere else (this gate also runs on Linux CI) that convention doesn't
// exist: Blink's default Tab handler bails out when the Alt key is held on
// every platform except macOS, so `Alt+Tab` would be a no-op there and plain
// `Tab` is what actually advances focus.
const TAB = process.platform === "darwin" ? "Alt+Tab" : "Tab";

test.describe("collapsed-pane edge — keyboard focus", () => {
  // The accent green survives in exactly one place, and it has to survive on
  // BOTH edges. The focusable element differs by edge — strip on the left, tab
  // on the right — so a single `:focus-visible` selector covers one of them and
  // leaves the other a phantom tab stop: focused, opacity 0, its outline
  // suppressed along with it, firing `editor:request-split` on Enter with no
  // feedback at all (WCAG 2.4.7). Tab order in the fixture: #before → left
  // strip → right tab.
  for (const [label, cascade, sel, presses] of [
    ["left (the strip is the button)", "shell", TAB_LEFT, 1],
    ["right (the tab is the button)", "editor", TAB_RIGHT, 2],
  ] as const) {
    test(`${label} — focus reveals the tab and rings it in accent`, async ({
      page,
    }) => {
      await mount(page, "light", "no-preference", cascade);
      const accent = await tokenRgb(page, "--moss-color-accent");
      await page.locator("#before").focus();
      for (let i = 0; i < presses; i++) await page.keyboard.press(TAB);

      const tab = page.locator(sel);
      // Visible — an outline on an opacity-0 box is not a focus indicator.
      await expect(tab).toHaveCSS("opacity", "1", { timeout: 2000 });
      await expect(tab).toHaveCSS("outline-color", accent);
      await expect(tab).toHaveCSS("outline-style", "solid");
      await expect(tab).toHaveCSS("outline-width", "2px");
      // No dwell for the keyboard: a Tab press is deliberate, and there is no
      // pass-through to protect a keyboard user from.
      await expect(tab).toHaveCSS("transition-delay", "0s");
      // …and the chevron comes with it. Focus is a deliberate arrival, so a
      // keyboard user gets BOTH tiers — the place and the action — not just the
      // capsule the reveal shows. `:focus-visible` is a thing jsdom cannot
      // answer, and the selector is spelled twice (the focusable element
      // differs by edge), so an untested half would paint nothing here.
      await expect(page.locator(`${sel} > svg`)).toHaveCSS("opacity", "1");
    });
  }

  test("the focused right tab is clickable, not an invisible target", async ({
    page,
  }) => {
    await mount(page, "light", "no-preference", "editor");
    await page.locator("#before").focus();
    await page.keyboard.press(TAB);
    await page.keyboard.press(TAB);
    // Focus makes it visible, and anything visible here must take the click
    // that follows — the `.is-armed` grant is keyed on the pointer tracker,
    // which knows nothing about a tab stop.
    await expect(page.locator(TAB_RIGHT)).toHaveCSS("pointer-events", "auto");
  });
});

test.describe("collapsed-pane edge — reduced motion", () => {
  test("the emulation is actually in effect", async ({ page }) => {
    // Guards the gate against itself: every assertion below is vacuous if the
    // media query is not entered, and a media query that is never entered
    // fails nothing.
    await mount(page, "light", "reduce");
    expect(
      await page.evaluate(
        () => matchMedia("(prefers-reduced-motion: reduce)").matches,
      ),
    ).toBe(true);
  });

  test("the fade is dropped but the dwell survives", async ({ page }) => {
    await mount(page, "light", "reduce");
    const tab = page.locator(TAB_LEFT);
    // `transition: none` — what this used to be — would report 0s for BOTH,
    // popping the tab the instant the pointer crossed the edge.
    await expect(tab).toHaveCSS("transition-duration", "0s");
    await expect(tab).toHaveCSS("transition-delay", "0.15s");
  });

  test("the just-in-time reveal jump-cuts, keeping the hint", async ({ page }) => {
    await mount(page, "light", "reduce");
    await page.locator("#left").evaluate((el) => el.classList.add("is-revealed"));
    const tab = page.locator(TAB_LEFT);
    await expect(tab).toHaveCSS("opacity", "1");
    await expect(tab).toHaveCSS("transition-duration", "0s");
    await expect(tab).toHaveCSS("transition-delay", "0s");
  });

  test("the divider's accent line keeps its dwell too", async ({ page }) => {
    await mount(page, "light", "reduce");
    // Same latent defect, fixed in the same pass: the seam glow must not strobe
    // for a pointer merely travelling past it.
    const delay = await page.evaluate(() => {
      const el = document.getElementById("divider")!;
      return getComputedStyle(el, "::after").transitionDelay;
    });
    expect(delay).toBe("0.15s");
  });
});
