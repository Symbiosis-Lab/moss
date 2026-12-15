import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { HarnessWindow, SetupLinkAnswer } from './harness/domain-row-harness';

/**
 * Render gate for the Domain row (`app/workflows/domain/`).
 *
 * Each fact is here because no other level of the suite can
 * answer it. The Rust side emits none of this markup; jsdom implements no
 * cascade, resolves no `align-items: baseline`, gives every rect a height of
 * zero and cannot see a `::before` at all. So these are engine questions, and
 * they are asked of BOTH engines — moss's own windows are WebKit
 * (WKWebView / WebKitGTK), and chromium is where the same CSS is authored.
 *
 * The subject is the SHIPPED code: `harness/domain-row-harness.ts` builds its
 * panels with `derivePanel()` and paints them with `DomainPanelController`, so
 * a renderer that stops emitting a class, or a stylesheet that stops styling
 * one, fails here.
 *
 * No dev server: the harness is bundled to an IIFE by esbuild and the three
 * stylesheets are read off disk, which is a second of startup instead of a
 * vite boot, and leaves nothing on a port for a sibling worktree to collide
 * with.
 *
 *   npx playwright test -c playwright/domain-row.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const tokensCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css');
const primitivesCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css');
const appCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css");
const ctxMenuCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/ctx-menu.css');

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'domain-row-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

async function mount(page: Page): Promise<void> {
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>');
  for (const content of [tokensCss, primitivesCss, ctxMenuCss, appCss]) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  // Every panel painted before anything is measured.
  await expect(page.locator('[data-panel]')).toHaveCount(9);
}

const panel = (page: Page, name: string) => page.locator(`[data-panel="${name}"]`);

test.beforeEach(async ({ page }) => {
  await mount(page);
});

/**
 * THE LABEL SITS ON THE PILL'S LINE, WHATEVER THE BODY HEIGHT.
 *
 * `.moss-field--inline` centres its label, which is right for a one-line body
 * and wrong the moment a ledger and a records block make the body tall: "Domain"
 * drifts to the vertical middle and stops reading as the pill's label. What
 * `align-items: baseline` buys is that the label's position RELATIVE TO THE
 * PILL does not depend on what is underneath it — so the tall panel and the
 * one-line panel are measured against each other.
 */
test('the label rides the pill\'s line even when the body is tall', async ({ page }) => {
  const offset = async (name: string): Promise<{ delta: number; bodyHeight: number }> => {
    const scope = panel(page, name);
    const label = (await scope.locator('.moss-label').boundingBox())!;
    const input = (await scope.locator('.moss-domain-pill-input').boundingBox())!;
    const body = (await scope.locator('.moss-field-body').boundingBox())!;
    return { delta: label.y - input.y, bodyHeight: body.height };
  };

  const tall = await offset('busy');
  const short = await offset('resting');

  // The premise: the busy panel really is the tall one — pill row, ledger,
  // stamp, records table and caption.
  expect(tall.bodyHeight).toBeGreaterThan(short.bodyHeight * 3);

  // The rule: the label's offset from the pill is the same in both.
  expect(Math.abs(tall.delta - short.delta)).toBeLessThanOrEqual(1);

  // And it is the pill's line, not the body's middle — which is where a
  // centring rule would have put it.
  const scope = panel(page, 'busy');
  const label = (await scope.locator('.moss-label').boundingBox())!;
  const body = (await scope.locator('.moss-field-body').boundingBox())!;
  expect(label.y + label.height).toBeLessThan(body.y + body.height / 2);
});

/**
 * THE RAIL IS CONTINUOUS UNDER THE STEP THAT CARRIES A DETAIL LINE.
 *
 * The active step is the tall one, because it is the one carrying the probe's
 * observation. An earlier design hung a fixed 12px segment off each glyph,
 * which left a visible gap under exactly that step. The rail is now a `::before`
 * spanning the step's full height with the glyph painted on top — and a
 * `::before`'s geometry is not observable anywhere but in an engine.
 */
test('the ledger rail is continuous under a step that carries a detail line', async ({ page }) => {
  const rails = await page.evaluate(() => {
    const ledger = document.querySelector('[data-panel="busy"] .moss-domain-ledger')!;
    const steps = Array.from(ledger.querySelectorAll<HTMLElement>('.moss-domain-step'));

    const railOf = (el: HTMLElement) => {
      const rect = el.getBoundingClientRect();
      const cs = getComputedStyle(el, '::before');
      const top = rect.top + parseFloat(cs.top);
      const bottom =
        cs.bottom !== 'auto' ? rect.bottom - parseFloat(cs.bottom) : top + parseFloat(cs.height);
      return { top, bottom, width: parseFloat(cs.width), color: cs.backgroundColor };
    };

    const i = steps.findIndex(
      (s) =>
        s.classList.contains('moss-domain-step--active') &&
        s.querySelector('.moss-domain-step-detail') !== null,
    );
    if (i < 0 || i + 1 >= steps.length) return null;

    return {
      detail: { ...railOf(steps[i]), height: steps[i].getBoundingClientRect().height },
      next: railOf(steps[i + 1]),
      plainHeight: steps[0].getBoundingClientRect().height,
    };
  });

  // The premise: an active step carrying an observation, with a step after it.
  expect(rails).not.toBeNull();
  // ...and it IS the tall one. That is why the old fixed segment came up short.
  expect(rails!.detail.height).toBeGreaterThan(rails!.plainHeight);

  // The rail paints at all.
  expect(rails!.detail.width).toBeGreaterThan(0);
  expect(rails!.detail.color).not.toBe('rgba(0, 0, 0, 0)');

  // The rule: it spans the whole of the tall step, and meets the next one's.
  expect(rails!.detail.bottom - rails!.detail.top).toBeGreaterThanOrEqual(rails!.detail.height - 0.5);
  expect(rails!.detail.bottom).toBeGreaterThanOrEqual(rails!.next.top - 0.5);
});

/**
 * A CHIP AND ITS BARE-TEXT NEIGHBOUR DIFFER WITHOUT BEING HOVERED.
 *
 * Chips are copyable and bare text is not, and that contrast IS the instruction
 * — it is why there are no "Copy" buttons in the block. A hover-only difference
 * would not exist on a first look, so the difference has to be in the resting
 * paint, which only an engine resolves (both are token-valued, and one of them
 * is a `<button>` carrying user-agent chrome underneath).
 */
test('a chip and a bare-text name differ in computed background', async ({ page }) => {
  const scope = panel(page, 'busy').locator('.moss-domain-dns');
  const chip = scope.locator('.moss-domain-chip').first();
  const bare = scope.locator('.moss-domain-dns-name').first();

  // The premise: both kinds are in the same table, one glance apart.
  await expect(chip).toBeVisible();
  await expect(bare).toBeVisible();

  const bg = (loc: typeof chip) =>
    loc.evaluate((el) => getComputedStyle(el).backgroundColor);
  const chipBg = await bg(chip);
  const bareBg = await bg(bare);

  expect(chipBg).not.toBe(bareBg);
  // The chip is the one with a surface: it must read as an object, not as prose.
  expect(chipBg).not.toBe('rgba(0, 0, 0, 0)');
  expect(chipBg).not.toBe('transparent');
});

/**
 * A SETTLED STATE RESTS.
 *
 * "Connected · HTTPS certificate issued" answers a question the user is
 * actively asking; a fortnight later it is furniture. So a terminal state that
 * is no longer news keeps the same pill row and drops everything under it — no
 * ledger, no stamp — which is why the eye finds the state in the same place
 * either way. `derivePanel` decides it and `DomainPanelController` enforces it;
 * this checks nothing arrives anyway.
 */
test('a resting panel renders no ledger and no stamp, and keeps its pill row', async ({ page }) => {
  const scope = panel(page, 'resting');

  await expect(scope.locator('.moss-domain-ledger')).toHaveCount(0);
  await expect(scope.locator('.moss-domain-stamp')).toHaveCount(0);

  // Same construction, less of it: the pill row and the state are still there.
  await expect(scope.locator('.moss-domain-pill-row')).toHaveCount(1);
  await expect(scope.locator('.moss-domain-state')).toBeVisible();

  // The busy panel is the control — it has both, so their absence above is the
  // resting rule and not a harness that failed to draw them.
  const busy = panel(page, 'busy');
  await expect(busy.locator('.moss-domain-ledger')).toHaveCount(1);
  await expect(busy.locator('.moss-domain-stamp')).toHaveCount(1);
});

/**
 * THE SITE'S STATUS IS NEVER CUT OFF.
 *
 * "Updated 3 days ago · Publish failed" follows the state word. At the Settings
 * panel's width it does not fit beside the pill, so the state moves under the
 * pill whole instead of breaking the line or cutting the time; a failed publish is drawn in the
 * danger colour, not the detail grey the same span also carries.
 */
async function statusFacts(page: Page, name: string) {
  const scope = panel(page, name);
  const spans = scope.locator('.moss-domain-state-detail');
  await expect(spans).toHaveCount(2);
  const facts = await spans.evaluateAll((els) => els.map((el) => ({
    lines: el.getClientRects().length,
    color: getComputedStyle(el).color,
  })));
  const [pill, state] = await Promise.all([
    scope.locator('.moss-pill-input').boundingBox(),
    scope.locator('.moss-domain-state').boundingBox(),
  ]);
  return { facts, below: state!.y >= pill!.y + pill!.height - 0.5 };
}

test('the status after the state word moves under the pill whole, and a failure reads as one', async ({ page }) => {
  const { facts, below } = await statusFacts(page, 'published');
  expect(facts.map((f) => f.lines)).toEqual([1, 1]);
  expect(facts[1].color).not.toBe(facts[0].color);
  expect(below).toBe(true);
});

test('where the line has room, the state and its status stay beside the pill', async ({ page }) => {
  const { facts, below } = await statusFacts(page, 'published-wide');
  expect(facts.map((f) => f.lines)).toEqual([1, 1]);
  expect(below).toBe(false);
});

/**
 * A SENTENCE ROW WRAPS INSTEAD OF ELLIPSIZING.
 *
 * The picker's verify prompt is a sentence, its connect row carries a name of
 * any length, and `.ctx-label` is `nowrap` + ellipsis. Under `.ctx-menu--wrap`
 * the prompt must grow past one line, and neither row may be clipped. jsdom has no layout,
 * so only an engine can answer this.
 */
test('a sentence row in the picker wraps rather than clipping', async ({ page }) => {
  await page.evaluate(() => (window as unknown as { openPickerMenu(): void }).openPickerMenu());
  const verify = page.locator('.ctx-menu [data-action="focus-email"]');
  await expect(verify).toBeVisible();

  const m = await verify.evaluate((row) => {
    const label = row.querySelector('.ctx-label') as HTMLElement;
    const lineHeight = parseFloat(getComputedStyle(label).lineHeight) || parseFloat(getComputedStyle(label).fontSize) * 1.2;
    return {
      lines: label.getBoundingClientRect().height / lineHeight,
      whiteSpace: getComputedStyle(label).whiteSpace,
      clipped: label.scrollWidth > label.clientWidth + 1,
    };
  });
  expect(m.whiteSpace).toBe('normal');
  expect(m.lines).toBeGreaterThan(1.5);
  expect(m.clipped).toBe(false);

  const connect = await page.locator('.ctx-menu [data-action^="connect:"]').first().evaluate((row) => {
    const label = row.querySelector('.ctx-label') as HTMLElement;
    const menu = row.closest('.ctx-menu') as HTMLElement;
    return {
      clipped: label.scrollWidth > label.clientWidth + 1,
      inside: label.getBoundingClientRect().right <= menu.getBoundingClientRect().right,
    };
  });
  expect(connect).toEqual({ clipped: false, inside: true });
});

/**
 * THE SETUP BUTTON IS THE COMMAND'S ANSWER.
 *
 * The button sends a person to their DNS provider to approve records, so it is
 * drawn only from a link seta signed. "No link" takes it away; a command that
 * failed says nothing about the link and must leave the button alone.
 */
test('the setup button follows the command: drawn from its link, kept through an error, gone on "no link"', async ({ page }) => {
  const LINK = 'https://dash.cloudflare.com/v2/domainTemplates/providers/mosspub.com/services/website/apply?domain=example.com&sig=abc';
  const answer = (next: SetupLinkAnswer) =>
    page.evaluate((a) => (window as unknown as HarnessWindow).answerSetupLink(a), next);
  const button = panel(page, 'link').locator('[data-domain-action="auto-setup"]');

  await expect(panel(page, 'link').locator('.moss-domain-dns-row').first()).toBeVisible();
  await expect(button).toHaveCount(0);

  await answer({ status: 'ok', data: LINK });
  await expect(button).toBeVisible();
  await expect(button).toHaveAttribute('data-domain-apply', LINK);

  await answer({ status: 'error', error: 'seta did not answer in 10s' });
  await expect(button).toBeVisible();
  await expect(button).toHaveAttribute('data-domain-apply', LINK);

  await answer({ status: 'ok', data: null });
  await expect(button).toHaveCount(0);
  await expect(panel(page, 'link').locator('.moss-domain-dns-row').first()).toBeVisible();
});

test('finishing acceleration answers the press at once and keeps its error beside the link', async ({ page }) => {
  const scope = panel(page, 'finish');
  const link = scope.locator('[data-domain-action="quiet"]');
  await expect(link).toHaveText('Finish setting up acceleration');
  await expect(scope.locator('.moss-domain-dns-row')).toHaveCount(0);

  await link.click();
  await expect(link).toBeDisabled();
  await expect(link).toHaveText('Setting up acceleration…');

  await page.evaluate(() => (window as unknown as HarnessWindow).answerStart(false));
  await expect(link).toBeEnabled();
  const error = scope.locator('.moss-domain-quiet .moss-caption-warn');
  await expect(error).toHaveText("Couldn't start. Try again later.");
  const [l, e] = [(await link.boundingBox())!, (await error.boundingBox())!];
  expect(e.x).toBeGreaterThan(l.x + l.width - 1);
  expect(Math.abs(e.y + e.height / 2 - (l.y + l.height / 2))).toBeLessThanOrEqual(3);
});

test('a name of three labels lists no records until its zone is known, then the ones for that name', async ({ page }) => {
  const rows = (name: string) => panel(page, name).locator('.moss-domain-dns-row');
  for (const name of ['blog', 'co-uk']) {
    await expect(panel(page, name)).toContainText('Checking');
    await expect(rows(name)).toHaveCount(0);
  }

  await page.evaluate(() => (window as unknown as HarnessWindow).answerZones());
  await expect(rows('blog')).toHaveCount(1);
  await expect(rows('blog')).toContainText(['owner.github.io']);
  await expect(rows('blog')).not.toContainText(['@']);
  await expect(rows('co-uk')).toHaveCount(2);
  await expect(rows('co-uk').first()).toContainText('@');
});
