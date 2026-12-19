import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { existsSync, readFileSync, mkdirSync, writeFileSync, appendFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { detect, type Finding } from './harness/layout-audit';

/**
 * Prototype scenes for publishing one post to many channels.
 * The shell is index.html's own markup with style.css bundled; the receipts are
 * the shipped PublishReceiptModal. The checks pin what the design promises; the
 * screenshots are written only when SHOTS names a directory.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const SITE = process.env.PROTO_SITE ?? 'http://127.0.0.1:8771';
const COMPOSER = process.env.PROTO_COMPOSER ?? 'http://127.0.0.1:5237';
const SHOTS = process.env.SHOTS;

const cssBundle = (entry: string): string =>
  buildSync({ entryPoints: [resolve(ROOT, entry)], bundle: true, write: false, external: ['@moss-syntax-src/*'], loader: { '.woff2': 'empty', '.woff': 'empty', '.ttf': 'empty', '.png': 'empty', '.svg': 'empty', '.jpg': 'empty' } }).outputFiles[0].text;

const appCss = cssBundle('app/style.css');
const editorCss = cssBundle('app/editor/editor.css');
const shellBody = readFileSync(resolve(ROOT, 'app/index.html'), 'utf8')
  .replace(/^[\s\S]*<body[^>]*>/, '')
  .replace(/<\/body>[\s\S]*$/, '')
  .replace(/<script[\s\S]*?<\/script>/g, '');
const mattersIcon = readFileSync(resolve(ROOT, '../../crates/moss-build/tests/fixtures/bundled-plugins/matters/icon.svg'), 'utf8');
// The channel-settings scenes draw the real manifest; PROTO_REGISTRY names a moss-registry checkout.
const blueskyManifestPath = resolve(process.env.PROTO_REGISTRY ?? resolve(ROOT, '../../../moss-registry'), 'plugins/bluesky/assets/manifest.json');
const blueskyManifest = existsSync(blueskyManifestPath) ? readFileSync(blueskyManifestPath, 'utf8') : 'null';
const channelIcons = Object.fromEntries(['bluesky', 'mastodon', 'xcom'].flatMap((id) => {
  const icon = resolve(blueskyManifestPath, '../../..', id, 'assets/icon.svg');
  return existsSync(icon) ? [[id, readFileSync(icon, 'utf8')]] : [];
}));

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'publish-to-channels-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
  define: { MATTERS_ICON: JSON.stringify(mattersIcon), EDITOR_CSS: JSON.stringify(editorCss), BLUESKY_MANIFEST: blueskyManifest, CHANNEL_ICONS: JSON.stringify(channelIcons) },
}).outputFiles[0].text;

type Theme = 'light' | 'dark';

async function mount(page: Page, theme: Theme, name: string, site = SITE, settle = 900): Promise<void> {
  await page.emulateMedia({ colorScheme: theme });
  await page.setContent(`<!doctype html><html data-theme="${theme}" data-chrome-theme="${theme}"><head><meta charset="utf-8"><style>${appCss}</style></head><body>${shellBody}</body></html>`);
  await page.addScriptTag({ content: bundle });
  await page.evaluate(([n, o, c]) => (window as never as { proto: { scene(n: string, o: string, c: string): void } }).proto.scene(n, o, c), [name, site, COMPOSER]);
  await page.waitForTimeout(settle);
  if (/composer/.test(name)) {
    await page.frameLocator('#proto-editor').locator('.moss-composer__to-pill').waitFor({ timeout: 20_000 });
    await page.waitForTimeout(600);
  }
}

/** The hover target is on top where a person would point (below 780 px the panel covers the rail). */
async function hoverable(page: Page, sel: string): Promise<boolean> {
  return page.evaluate((s) => {
    const el = document.querySelector(s);
    if (!el) return false;
    const r = el.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return !!hit && (hit === el || el.contains(hit));
  }, sel);
}

const HOVER: Record<string, string> = {
  'post-note': '[data-platform="bluesky"]',
  afterwards: '[data-platform="bluesky"]',
  'c-background': '[data-platform="x"]',
  'j0-before': '[data-platform="bluesky"]',
  'p2-rest': '.moss-publish-button',
  'p4-changed': '.moss-publish-button',
  'k1-from-folder': '[data-platform="bluesky"]',
  'k2-left-out': '[data-platform="bluesky"]',
  'k3-this-post': '[data-platform="bluesky"]',
  'k4-live-before': '[data-platform="bluesky"]',
};

/** What each scene is about, for a crop that stays legible on a phone. */
const SUBJECT: Record<string, string[]> = {
  'post-note': ['#proto-editor'],
  'copy-preview': ['#proto-editor'],
  afterwards: ['#moss-panel', '.moss-tooltip'],
  'quiet-toast': ['#moss-toast-container'],
  edited: ['#moss-toast-container'],
  'c-background': ['#moss-toast-container', '#moss-panel', '.moss-tooltip'],
  'j0-before': ['#proto-editor', '#moss-panel', '.moss-tooltip'],
  'j3-composer': ['#proto-editor'],
  'g2-composer': ['#proto-editor'],
  'g3-sent': ['#moss-toast-container', '#moss-panel'],
  'j6-done': ['#moss-toast-container', '#moss-panel'],
  'p1-phone': ['.proto-phone-screen'],
  'p2-rest': ['#moss-panel', '.moss-tooltip'],
  'p4-changed': ['#moss-panel', '.moss-tooltip'],
  'k1-from-folder': ['#moss-panel', '.moss-tooltip'],
  'k2-left-out': ['#moss-panel', '.moss-tooltip'],
  'k3-this-post': ['#moss-panel', '.moss-tooltip'],
  'k4-live-before': ['#moss-panel', '.moss-tooltip'],
  's1-account': ['.proto-settings'],
  'k7-states': ['#moss-panel'],
};

// The journey on a sample site, option A; JOURNEY=1 shoots only these.
const JOURNEY = ['j0-before', 'j1-checking', 'j2-email-question', 'j3-composer', 'j4-networks', 'j6-done', 'j6b-every-step', 'j7-one-fails', 'j7b-refused', 'g1-email-question', 'g2-composer', 'g3-sent', 'p1-phone', 'p2-rest', 'p3-rest-question', 'p4-changed'];
const FIRST_ROUND = ['post-note', 'copy-preview', 'sending', 'failed', 'uncertain', 'essay-email', 'quiet-toast', 'afterwards', 'edited', 'b-review-sheet', 'c-background'];
// Choosing channels: the chips' reasons, the folder's default, a copy's recovery. CHOICE=1 shoots only these.
const CHOICE = ['k1-from-folder', 'k2-left-out', 'k3-this-post', 'k4-live-before', 'k7-states', 's1-account', 'r1-refusal', 'r2-adopt', 'r3-wrong-host', 'r4-skipped', 'r5-other-account'];
const SCENES = process.env.CHOICE ? CHOICE : process.env.JOURNEY ? JOURNEY : [...JOURNEY, ...FIRST_ROUND, ...CHOICE];
// The app's sizes: two desktop windows, the width below which the editor fills the
// window (geometry.rs TWO_PANE_MIN_WIDTH), and the window's minimum.
const SIZES = [
  { w: 1600, h: 1000 },
  { w: 1280, h: 800 },
  { w: 780, h: 700 },
  { w: 640, h: 600 },
];

test('a failed place shows its cause and its fixes, and the Copies line opens itself', async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await mount(page, 'light', 'failed');
  const copies = page.locator('[data-row="copies"]');
  await expect(copies.locator('.receipt-copies-summary')).toHaveText('3 of 4 sent · X needs you');
  await expect(copies.locator('.receipt-copies')).toBeVisible();
  await expect(page.locator('[data-row="copy-x"] [data-action]')).toHaveText(['Reconnect', 'Try again', 'Skip']);
});

test('a copy held for another account says which account to sign in to', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'r5-other-account');
  const row = page.locator('[data-row="copy-bluesky"]');
  await expect(row).toContainText('Posted from another Bluesky account · sign in to that account');
  await expect(row.locator('[data-action]')).toHaveText(['Try again', 'Skip']);
});

test('the email waits for the author: Send email is the primary, with the count', async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await mount(page, 'light', 'essay-email');
  await expect(page.locator('.moss-modal-actions .moss-btn-primary')).toHaveAttribute('data-action', 'send-email');
  await expect(page.locator('.receipt')).toContainText('128');
});


test('one order: site, email, then each network; the email is the one question, in its turn', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'j2-email-question');
  const rows = page.locator('.proto-run-row');
  expect(await rows.evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset.row))).toEqual(['website', 'email', 'bluesky', 'matters']);
  await expect(page.locator('[data-row="email"]')).toHaveAttribute('data-state', 'you');
  await expect(page.locator('.moss-modal-actions button')).toHaveText(['Skip email', 'Review email']);
  await expect(page.locator('[data-action="review-email"]')).toBeFocused();
  await expect(page.locator('.moss-ship-ring__segment')).toHaveCount(4);
  await expect(page.locator('#moss-publish-status')).toHaveText('Site live. Newsletter ready to send to 300 subscribers.');
});

test('after the email the sheet only reports, and the run carries on', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'j4-networks');
  await expect(page.locator('[data-row="email"] .proto-run-note')).toHaveText('300');
  await expect(page.locator('[data-action="review-email"]')).toHaveCount(0);
  await expect(page.locator('.moss-modal-actions button')).toHaveText(['Close']);
  await expect(page.locator('[data-row="bluesky"]')).toHaveAttribute('data-state', 'busy');
});

test('waiting rows say nothing; a failed row names its cause and its fixes', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'j7-one-fails');
  await expect(page.locator('[data-row="bluesky"] [data-action]')).toHaveText(['Reconnect', 'Skip']);
  await expect(page.locator('[data-row="bluesky"] .proto-run-note')).toHaveText('Sign-in expired');
  await expect(page.locator('[data-row="matters"] .proto-run-end')).toHaveText('');
  // The state is in words for screen readers even where the screen shows only the mark.
  await expect(page.locator('[data-row="matters"] .visually-hidden')).toHaveText(', waiting');
});

test('a channel moss refuses is skipped before anything uploads, with its fix; the rest go ahead', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'j7b-refused');
  await expect(page.locator('[data-row="matters"]')).toHaveAttribute('data-state', 'attention');
  await expect(page.locator('[data-row="matters"] [data-action]')).toHaveText(['Update']);
  await expect(page.locator('[data-row="website"]')).toHaveAttribute('data-state', 'busy');
  await expect(page.locator('.moss-ship-ring__segment')).toHaveCount(3);
});

test('across devices: the phone publishes the site, the computer runs exactly the rest, a changed post goes to the site first', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'p1-phone');
  await expect(page.locator('#proto-phone input:checked')).toHaveCount(1);
  await expect(page.locator('#proto-phone [data-state="elsewhere"]')).toHaveCount(3);
  await expect(page.locator('#proto-phone [data-row="email"] .proto-run-note')).toHaveText('On a computer');

  await mount(page, 'light', 'p3-rest-question');
  await expect(page.locator('[data-row="website"]')).toHaveAttribute('data-state', 'done');
  await expect(page.locator('[data-row="website"] .proto-run-note')).toHaveText('iPhone · 10:02');
  await expect(page.locator('[data-action="review-email"]')).toBeFocused();

  await mount(page, 'light', 'p4-changed');
  await expect(page.locator('[data-platform="website"]')).toHaveAttribute('data-tooltip', /changed since/);
  await expect(page.locator('.moss-publish-button')).toHaveAttribute('data-tooltip', /site again first/);
});

test('with networks off the journey is the site and the email', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'g1-email-question');
  await expect(page.locator('.proto-run-row')).toHaveCount(2);
  await expect(page.locator('.moss-ship-ring__segment')).toHaveCount(2);
  await mount(page, 'light', 'g3-sent');
  await expect(page.locator('#moss-toast-container')).toContainText('Sent to 300 subscribers');
});

test('a run where every step succeeded ends with a toast, not the sheet', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'j6-done');
  await expect(page.locator('.moss-modal')).toHaveCount(0);
  await expect(page.locator('#moss-toast-container')).toContainText('Published everywhere');
  await expect(page.locator('#moss-toast-container')).toContainText('Show steps');
});

test('the seam between the panel and the preview is drawn and holds a drag strip', async ({ page }) => {
  for (const theme of ['light', 'dark'] as Theme[]) {
    await page.setViewportSize({ width: 1280, height: 800 });
    await mount(page, theme, 'j1-checking');
    const seam = (await page.locator('#proto-seam').boundingBox())!;
    expect(seam.x + seam.width).toBe(500);
    const [line, bg] = await page.evaluate(() => {
      const css = getComputedStyle(document.documentElement);
      return [getComputedStyle(document.getElementById('proto-seam')!).backgroundColor, css.getPropertyValue('--moss-color-bg')];
    });
    expect(line).not.toBe('rgba(0, 0, 0, 0)');
    expect(line).not.toBe(bg);
    const strip = page.locator('#moss-webview-divider');
    const box = (await strip.boundingBox())!;
    expect(box.x).toBe(500);
    const grab = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--moss-divider-width')));
    expect(box.width).toBe(grab);
    expect(await strip.evaluate((e) => getComputedStyle(e).cursor)).toBe('col-resize');
  }
  // Below the two-pane width the panel fills the window and there is no seam.
  await page.setViewportSize({ width: 640, height: 600 });
  await mount(page, 'light', 'j1-checking');
  await expect(page.locator('#proto-seam')).toHaveCount(0);
});

test('a mouse click that opens the receipt leaves no focus ring on its first link', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await mount(page, 'light', 'k1-from-folder');
  await page.mouse.click(640, 400);
  await page.evaluate(() => (window as never as { proto: { scene(n: string): void } }).proto.scene('r1-refusal'));
  await page.waitForTimeout(300);
  const ring = await page.evaluate(() => {
    const el = document.activeElement as HTMLElement;
    return getComputedStyle(el).outlineStyle !== 'none' && el.matches(':focus-visible');
  });
  expect(ring).toBe(false);
});

test('screens', async ({ page }) => {
  test.skip(!SHOTS, 'set SHOTS=<dir> to write the prototype screens');
  test.setTimeout(300_000);
  mkdirSync(SHOTS!, { recursive: true });
  for (const size of SIZES) {
    await page.setViewportSize({ width: size.w, height: size.h });
    for (const theme of ['light', 'dark'] as Theme[]) {
      for (const name of SCENES) {
        await mount(page, theme, name);
        if (HOVER[name] && (await hoverable(page, HOVER[name]))) {
          await page.hover(HOVER[name]);
          await page.waitForTimeout(250);
        } else {
          await page.mouse.move(size.w / 2, size.h - 4);
        }
        await page.screenshot({ path: resolve(SHOTS!, `${name}-${theme}-${size.w}.png`) });
        if (size.w === 1280) {
          const boxes = [];
          for (const sel of SUBJECT[name] ?? ['.moss-modal']) {
            for (const el of await page.locator(sel).all()) {
              const b = await el.boundingBox();
              if (b && b.width > 0) boxes.push(b);
            }
          }
          const x0 = Math.max(0, Math.min(...boxes.map((b) => b.x)) - 24);
          const y0 = Math.max(0, Math.min(...boxes.map((b) => b.y)) - 24);
          const x1 = Math.min(size.w, Math.max(...boxes.map((b) => b.x + b.width)) + 24);
          const y1 = Math.min(size.h, Math.max(...boxes.map((b) => b.y + b.height)) + 24);
          await page.screenshot({ path: resolve(SHOTS!, `crop-${name}-${theme}.png`), clip: { x: x0, y: y0, width: x1 - x0, height: y1 - y0 } });
        }
      }
    }
  }
});

// ── Layout audit: AUDIT=<dir> renders every journey scene at every window size,
// in both themes and (via the config) both engines, and lists what overflows and
// which row controls sit under a scroll bar (harness/layout-audit.ts).

/** A scrolling list of rows, each a name and a trailing 24px menu button. */
const scrollList = (listCss: string, rowHtml = '<span>Row</span><button>⋯</button>', dir = 'ltr'): string => `<!doctype html><html dir="${dir}"><body style="margin:0">
  <ul id="list" style="margin:0;padding:0;list-style:none;width:300px;height:120px;overflow-y:auto;${listCss}">
    ${Array.from({ length: 10 }, () => `<li style="display:grid;grid-template-columns:minmax(0,1fr) 24px;height:28px">${rowHtml}</li>`).join('')}
  </ul></body></html>`;

test.describe('layout audit: the scroll bar', () => {
  const audit = async (page: Page) => {
    const { scrollers, findings } = await page.evaluate(detect);
    return { scrollers, findings: findings.filter((f) => f.kind === 'scrollbar') };
  };

  test('a trailing button at the end of a scrolling row is under the scroll bar', async ({ page }) => {
    await page.setContent(scrollList(''));
    const found = await audit(page);
    expect(found.scrollers).toBe(1);
    expect(found.findings).toHaveLength(10);
    expect(found.findings[0].el).toBe('button “⋯”');
    expect(found.findings[0].detail).toMatch(/^ends 0px from the scroll edge of ul#list; the 15px (classic|overlay) bar needs more$/);
  });

  test('a margin wider than the bar clears it, in either direction', async ({ page }) => {
    await page.setContent(scrollList('padding-inline-end:15px'));
    expect((await audit(page)).findings).toHaveLength(10);
    await page.setContent(scrollList('padding-inline-end:16px'));
    expect((await audit(page)).findings).toEqual([]);
    await page.setContent(scrollList('padding-inline-end:16px', undefined, 'rtl'));
    expect((await audit(page)).findings).toEqual([]);
    await page.setContent(scrollList('', undefined, 'rtl'));
    expect((await audit(page)).findings).toHaveLength(10);
  });

  test('a box that does not scroll, or draws no bar, has nothing to clear', async ({ page }) => {
    await page.setContent(scrollList('height:auto'));
    expect(await audit(page)).toMatchObject({ scrollers: 0, findings: [] });
    await page.setContent(scrollList('scrollbar-width:none'));
    expect(await audit(page)).toMatchObject({ scrollers: 0, findings: [] });
  });

  test('a row-wide control counts only what it draws', async ({ page }) => {
    await page.setContent(scrollList('', '<button style="grid-column:1/3;text-align:start;background:none;border:0">Short name</button>'));
    expect((await audit(page)).findings).toEqual([]);
    await page.setContent(scrollList('', '<button style="grid-column:1/3;text-align:end;padding:0;background:none;border:0">Name set at the end</button>'));
    expect((await audit(page)).findings).toHaveLength(10);
  });

  test('an ellipsized name counts only the part it shows', async ({ page }) => {
    const long = 'A name far too long for one row of the list, cut short by an ellipsis';
    await page.setContent(scrollList('', `<button style="grid-column:1/3;text-align:start;padding:0 24px 0 0;min-width:0;background:none;border:0"><span style="display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${long}</span></button>`));
    expect((await audit(page)).findings).toEqual([]);
  });

  test('a row-wide control with its own fill or border is drawn to its edge', async ({ page }) => {
    await page.setContent(scrollList('', '<button style="grid-column:1/3;text-align:start;border:1px solid">Short name</button>'));
    expect((await audit(page)).findings).toHaveLength(10);
    await page.setContent(scrollList('', '<input style="grid-column:1/3;box-sizing:border-box;width:100%" value="Short">'));
    expect((await audit(page)).findings).toHaveLength(10);
  });

  test('a menu hidden until hover is measured, and text only a screen reader reads is not', async ({ page }) => {
    await page.setContent(scrollList('', '<span>Row</span><button style="opacity:0">⋯</button>'));
    expect((await audit(page)).findings).toHaveLength(10);
    const sr = '<span style="position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);inset-inline-end:0">Actions</span>';
    await page.setContent(scrollList('', `<button style="grid-column:1/3;text-align:start;position:relative;background:none;border:0">Short name${sr}</button>`));
    expect((await audit(page)).findings).toEqual([]);
  });
});

const AUDIT = process.env.AUDIT;
const AUDIT_SCENES = (process.env.AUDIT_SCENES ?? '').split(',').filter(Boolean);
const AUDIT_W = [640, 800, 1024, 1280, 1600];
const AUDIT_H = [600, 900];

test('layout audit', async ({ page }, info) => {
  test.skip(!AUDIT, 'set AUDIT=<dir> to audit every scene for overflow');
  test.setTimeout(3_600_000);
  const engine = info.project.name;
  // No step may stall the matrix: a hang becomes an 'error' finding for that render.
  page.setDefaultTimeout(20_000);
  page.setDefaultNavigationTimeout(20_000);
  const within = <T,>(ms: number, p: Promise<T>): Promise<T> => Promise.race([p, new Promise<T>((_, rej) => setTimeout(() => rej(new Error(`timed out after ${ms} ms`)), ms))]);
  const dir = resolve(AUDIT!, engine);
  mkdirSync(dir, { recursive: true });
  const out = resolve(dir, 'findings.jsonl');
  writeFileSync(out, '');
  const names = AUDIT_SCENES.length ? AUDIT_SCENES : JOURNEY;
  for (const w of AUDIT_W) for (const h of AUDIT_H) {
    await page.setViewportSize({ width: w, height: h });
    console.log(`[audit ${engine}] ${w}x${h}`);
    for (const theme of ['light', 'dark'] as Theme[]) for (const name of names) {
      const found: Array<Finding & { frame: string }> = [];
      let scrollers = 0;
      const id = `${name}-${w}x${h}-${theme}`;
      try {
        await within(45_000, mount(page, theme, name, 'data:text/html,', 300));
        if (HOVER[name] && (await hoverable(page, HOVER[name]))) { await page.hover(HOVER[name]); await page.waitForTimeout(250); }
        for (const frame of page.frames()) {
          if (frame.url().startsWith(SITE) || frame.url().startsWith('data:')) continue; // the site is the author's, not our chrome
          const label = frame === page.mainFrame() ? 'shell' : new URL(frame.url()).pathname.split('/').pop() || 'frame';
          try {
            const audit = await within(10_000, frame.evaluate(detect));
            scrollers += audit.scrollers;
            for (const f of audit.findings) found.push({ ...f, frame: label });
          } catch (e) {
            found.push({ kind: 'error', el: label, detail: String(e).slice(0, 160), frame: label });
          }
        }
        if (found.length) {
          for (const frame of page.frames()) {
            if (frame.url().startsWith('data:')) continue;
            await within(5_000, frame.addStyleTag({ content: '[data-audit]{outline:2px solid #e5303d !important;outline-offset:-1px}' })).catch(() => {});
          }
          await page.screenshot({ path: resolve(dir, `${id}.png`) });
        }
      } catch (e) {
        found.push({ kind: 'error', el: name, detail: String(e).slice(0, 160), frame: 'shell' });
      }
      console.log(`[audit ${engine}] ${id}: ${found.length}`);
      appendFileSync(out, JSON.stringify({ engine, scene: name, w, h, theme, scrollers, findings: found }) + '\n');
    }
  }
});
