/**
 * The preview's progress line from a save to rest, in the browser shell
 * `moss edit --serve` serves: every change of its text is recorded, an empty
 * or missing line included, and each case must read "Updating…" up to the
 * paint, then "Updated", with nothing between and never left on "Updating…".
 *
 * Cases: a save with search on, a save that adds a video, a second save
 * inside 2.5 s of the first, a save no paint follows and then one whose build
 * spans the bar's 1.5 s fallback, a save that changes only a page not on
 * screen, a refresh the person leaves for another page before it lands, a save
 * whose build changes no output (the
 * preview is not reloaded, yet the line still ends on "Updated"), and a save
 * whose rebuild fails, which must end on the failure and not on "Updating…",
 * then the save that fixes it, which ends on "Updated". Each case's record is
 * attached to the test as `lines.json`.
 *
 * Ports: playwright/gate-ports.ts, keys `progress-line:ui` /
 * `progress-line:preview`. Config: playwright/progress-line.config.ts.
 */
import { test, expect, type Frame } from '../../support/browser-test';
import { copyFileSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openShell, useEditServe } from '../../e2e/helpers/edit-serve';

const CLIP = resolve(dirname(fileURLToPath(import.meta.url)), '../../../crates/moss-build/tests/fixtures/snapshot-sites/video-embed-site/input/clip.mp4');
const CONFIG = 'schema_version = 4\n\n[site]\nsearch = true\n';

const serve = useEditServe('progress-line', (site) => {
  mkdirSync(join(site, '.moss'), { recursive: true });
  writeFileSync(join(site, '.moss', 'config.toml'), CONFIG);
  writeFileSync(join(site, 'index.md'), '---\ntitle: Garden\n---\nHello garden.\n\n[Beds](beds.md)\n');
  writeFileSync(join(site, 'beds.md'), '---\ntitle: Beds\n---\nBeds are dug in March.\n');
}, { MOSS_LOG_LEVEL: 'info' });

type Line = { t: number; text: string | null };

/** Starts recording the line in the shell; every distinct value, with its time. */
async function record(shell: Frame): Promise<void> {
  await shell.evaluate(() => {
    const w = window as unknown as { __lines: Line[] };
    w.__lines = [];
    const read = () => document.querySelector('.moss-status-line')?.textContent ?? null;
    const push = () => {
      const text = read();
      const last = w.__lines.at(-1);
      if (!last || last.text !== text) w.__lines.push({ t: Math.round(performance.now()), text });
    };
    push();
    new MutationObserver(push).observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true });
  });
}

type Hold = { armed: boolean; release?: () => void };

/**
 * While armed, the shell hears of a save up to its first progress tick and no
 * further until released, so a build of any length stays open while the panel
 * is pinned. Runs in the page.
 */
function holdableEvents(): void {
  const hold: Hold = { armed: false };
  (window as unknown as { __hold: Hold }).__hold = hold;
  const fetched = window.fetch;
  window.fetch = async (input, init) => {
    const res = await fetched(input, init);
    if (input !== '/__moss/events' || !res.body) return res;
    const decoder = new TextDecoder();
    const encoder = new TextEncoder();
    let rest = '';
    const records = new TransformStream<Uint8Array, Uint8Array>({
      async transform(chunk, out) {
        const parts = (rest + decoder.decode(chunk, { stream: true })).split('\n\n');
        rest = parts.pop()!;
        for (const record of parts) {
          out.enqueue(encoder.encode(`${record}\n\n`));
          if (hold.armed && record.includes('"BackgroundProgress"') && record.includes('"completed":false')) {
            hold.armed = false;
            await new Promise<void>((release) => (hold.release = release));
          }
        }
      },
    });
    return new Response(res.body.pipeThrough(records), res);
  };
}

test.beforeEach(({ page }) => page.addInitScript(holdableEvents));

/** Opens the panel the way a person does: hover the seam while a save is in flight. The build stays open until `release`. */
async function peekPanel(shell: Frame, site: string): Promise<void> {
  await shell.evaluate(() => { (window as unknown as { __hold: Hold }).__hold.armed = true; });
  writeFileSync(join(site, 'beds.md'), '---\ntitle: Beds\n---\nBeds are dug in March, by hand (1).\n');
  // The opening build's seam may still be showing; only a held tick is this save's.
  await shell.waitForFunction(() => (window as unknown as { __hold: Hold }).__hold.release, null, { timeout: 30_000 });
  await shell.locator('.moss-seam-hit:not(.is-hidden)').hover({ timeout: 30_000 });
  await expect(shell.locator('.moss-progress-panel')).not.toHaveClass(/closed/);
}

const release = (shell: Frame) => shell.evaluate(() => (window as unknown as { __hold: Hold }).__hold.release!());

/** Keeps the panel open with its handle. The line is drawn only in an open panel; a minimized one shows the hairline alone. */
async function pinPanel(shell: Frame, site: string): Promise<void> {
  const handle = shell.locator('.moss-surface-handle');
  await peekPanel(shell, site);
  await handle.click({ timeout: 5_000 });
  await expect(handle).toHaveAttribute('aria-expanded', 'true', { timeout: 2_000 });
  await release(shell);
  await shell.page().mouse.move(0, 0); // the pin, not the hover, keeps it open
}

const lines = (shell: Frame) => shell.evaluate(() => (window as unknown as { __lines?: Line[] }).__lines ?? []);

const count = (text: string, re: RegExp) => text.match(re)?.length ?? 0;

const BUSY = 'the server is still building';

/**
 * Waits for the end of a case rather than for a quiet spell, so the gate takes
 * as long as the builds do, under load or not: the server's log since `from`
 * shows every rebuild it began ended (plus `serverDone`, for work the server
 * starts on its own, such as the rebuild after a video settles), and the line's
 * last text recorded from index `since` on says so too ("Updated", or `ends`
 * for a failure), since the line hears of a build after the log does.
 */
async function settle(shell: Frame, from: number, since: number, opts: { serverDone?: (log: string) => boolean; ends?: RegExp } = {}): Promise<Line[]> {
  const ends = opts.ends ?? /^Updated/;
  await expect.poll(async () => {
    const log = serve.output.slice(from);
    // A trigger for a save an earlier build already read is gated and logs no summary.
    const began = count(log, /Rebuild triggered by/g) - count(log, /Gated (at admission|inline):/g);
    if (began <= 0 || count(log, /build\.summary outcome=/g) < began) return BUSY;
    if (opts.serverDone && !opts.serverDone(log)) return BUSY;
    const said = (await lines(shell)).slice(since).filter((l) => l.text);
    return said.at(-1)?.text ?? '';
  }, { timeout: 120_000, intervals: [250] }).toMatch(ends);
  return lines(shell);
}

/** Pins the panel, starts the record and waits out the pin's own save; the record's index to read a case from. */
async function ready(shell: Frame): Promise<number> {
  const from = serve.output.length;
  await pinPanel(shell, serve.site);
  await record(shell);
  // The pin's "Updated" may be gone before the record starts: anything but "Updating…" is at rest, once the server is.
  return (await settle(shell, from, 0, { ends: /^(?!Updating|the server)/ })).length - 1;
}

/** A new video's poster has landed and the rebuild it asks for (its own, or one it joined) has ended; that rebuild must not re-announce itself. */
const videoSettled = (log: string) => {
  const at = log.lastIndexOf('media settle:');
  return at >= 0 && log.includes('build.summary outcome=', at);
};

/** The record from the first "Updating…": it reaches "Updated" with no blank between, and does not end on "Updating…". */
function expectUpdatingThenUpdated(seen: Line[]): void {
  const from = seen.findIndex((l) => /^Updating/.test(l.text ?? ''));
  expect(from, JSON.stringify(seen)).toBeGreaterThanOrEqual(0);
  const to = seen.findIndex((l, i) => i > from && /^Updated/.test(l.text ?? ''));
  expect(to, JSON.stringify(seen)).toBeGreaterThan(from);
  for (const l of seen.slice(from, to)) expect(l.text ?? '', JSON.stringify(seen)).toMatch(/^Updating/);
  // A re-render the user did not start (media settling) never re-announces itself.
  const said = seen.filter((l) => l.text);
  expect(said.at(-1)!.text, JSON.stringify(seen)).toMatch(/^Updated/);
}

test.describe('progress line', () => {
  // The record and the server's log stay beside each run, pass or fail.
  test.afterEach(async ({}, testInfo) => {
    writeFileSync(testInfo.outputPath('server.log'), serve.output);
    for (const a of testInfo.attachments) if (a.name === 'lines.json' && a.body) writeFileSync(testInfo.outputPath('lines.json'), a.body);
  });

  test('the panel a hover opened stays open while the pointer rests on it, and closes once it leaves', async ({ page }) => {
    const { shell } = await openShell(page, serve, 'Hello garden.');
    const panel = shell.locator('.moss-progress-panel');
    await peekPanel(shell, serve.site);
    await panel.hover({ timeout: 5_000 });
    await page.waitForTimeout(800); // four times the delay a panel closes after
    await expect(panel).not.toHaveClass(/closed/, { timeout: 1 });
    await page.mouse.move(0, 0);
    await expect(panel).toHaveClass(/closed/);
    await release(shell);
  });

  test('a save with search on reads Updating… then Updated', async ({ page }, testInfo) => {
    const { shell, preview } = await openShell(page, serve, 'Hello garden.');
    const mark = await ready(shell);
    const from = serve.output.length;
    writeFileSync(join(serve.site, 'index.md'), '---\ntitle: Garden\n---\nHello garden, in spring.\n\n[Beds](beds.md)\n');
    await preview.waitForFunction(() => document.body?.innerText.includes('in spring'), null, { timeout: 30_000 });
    const seen = (await settle(shell, from, mark + 1)).slice(mark);
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    expectUpdatingThenUpdated(seen);
  });

  test('a save that adds a video reads Updating… then Updated', async ({ page }, testInfo) => {
    const { shell, preview } = await openShell(page, serve, 'Hello garden.');
    const mark = await ready(shell);
    const from = serve.output.length;
    copyFileSync(CLIP, join(serve.site, 'clip.mp4'));
    writeFileSync(join(serve.site, 'index.md'), '---\ntitle: Garden\n---\nHello garden, on film.\n\n![[clip.mp4]]\n\n[Beds](beds.md)\n');
    await preview.waitForFunction(() => document.body?.innerText.includes('on film'), null, { timeout: 30_000 });
    const seen = (await settle(shell, from, mark + 1, { serverDone: videoSettled })).slice(mark);
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    expectUpdatingThenUpdated(seen);
  });

  test('a second save inside 2.5 s reads Updating… until its own paint, then Updated', async ({ page }, testInfo) => {
    const { shell, preview } = await openShell(page, serve, 'Hello garden.');
    const mark = await ready(shell);
    const from = serve.output.length;
    writeFileSync(join(serve.site, 'index.md'), '---\ntitle: Garden\n---\nHello garden, once.\n\n[Beds](beds.md)\n');
    await page.waitForTimeout(1200);
    writeFileSync(join(serve.site, 'index.md'), '---\ntitle: Garden\n---\nHello garden, twice.\n\n[Beds](beds.md)\n');
    await preview.waitForFunction(() => document.body?.innerText.includes('twice'), null, { timeout: 30_000 });
    const seen = (await settle(shell, from, mark + 1)).slice(mark);
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    expectUpdatingThenUpdated(seen);
  });

  test('a save no paint follows, then a save whose build runs past 1.5 s, reads Updating… to the second paint', async ({ page }, testInfo) => {
    const { shell, preview } = await openShell(page, serve, 'Hello garden.');
    const mark = await ready(shell);
    const from = serve.output.length;
    // The preview shows the home page, so a change to another page paints nothing.
    writeFileSync(join(serve.site, 'beds.md'), '---\ntitle: Beds\n---\nBeds are dug in May.\n');
    await page.waitForTimeout(500);
    copyFileSync(CLIP, join(serve.site, 'clip.mp4'));
    writeFileSync(join(serve.site, 'index.md'), '---\ntitle: Garden\n---\nHello garden, on film.\n\n![[clip.mp4]]\n\n[Beds](beds.md)\n');
    await preview.waitForFunction(() => document.body?.innerText.includes('on film'), null, { timeout: 30_000 });
    const seen = (await settle(shell, from, mark + 1, { serverDone: videoSettled })).slice(mark);
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    expectUpdatingThenUpdated(seen);
  });

  test('a save that changes only a page not on screen ends on Updated', async ({ page }, testInfo) => {
    const { shell } = await openShell(page, serve, 'Hello garden.');
    const mark = await ready(shell);
    const from = serve.output.length;
    // Below the excerpt the home page shows.
    writeFileSync(join(serve.site, 'beds.md'), '---\ntitle: Beds\n---\nBeds are dug in March, by hand (1).\n\n## Later\n\nAnd in May.\n');
    const seen = (await settle(shell, from, mark + 1)).slice(mark);
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    expectUpdatingThenUpdated(seen);
  });

  test('a refresh left for another page before it lands does not leave the line on Updating…', async ({ page }, testInfo) => {
    const { shell, preview } = await openShell(page, serve, 'Hello garden.');
    const mark = await ready(shell);
    const from = serve.output.length;
    // The refresh fetches the page it shows; that answer never comes.
    let asked!: () => void;
    const refreshing = new Promise<void>((done) => { asked = done; });
    await page.route(preview.url(), () => asked());
    writeFileSync(join(serve.site, 'index.md'), '---\ntitle: Garden\n---\nHello garden, in spring.\n\n[Beds](beds.md)\n');
    await refreshing;
    await expect.poll(() => count(serve.output.slice(from), /build\.summary outcome=/g), { timeout: 60_000 }).toBeGreaterThan(0);
    await preview.click('article a:has-text("Beds")');
    await preview.waitForFunction(() => document.body?.innerText.includes('dug in March'), null, { timeout: 30_000 });
    await expect.poll(async () => (await lines(shell)).at(-1)!.text ?? '', { timeout: 30_000 }).not.toMatch(/^Updating/);
    const seen = (await lines(shell)).slice(mark);
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    expect(seen.some((l) => /^Updating/.test(l.text ?? '')), JSON.stringify(seen)).toBe(true);
  });

  test('a save whose build changes no output still ends on Updated', async ({ page }, testInfo) => {
    const { shell } = await openShell(page, serve, 'Hello garden.');
    let mark = await ready(shell);
    const index = join(serve.site, 'index.md');
    const body = readFileSync(index, 'utf8');
    const suppressed = () => serve.output.split('→ SUPPRESS').length - 1;
    // A trailing blank line changes the source and no page, but a build that
    // finds share cards written since the last one counts them as its changes.
    const quietSave = async (extra: string): Promise<Line[]> => {
      const from = serve.output.length;
      writeFileSync(index, body + extra);
      const all = await settle(shell, from, mark + 1);
      const seen = all.slice(mark);
      mark = all.length - 1;
      return seen;
    };
    let seen: Line[] = [];
    let quiet = false;
    for (let blank = 1; blank <= 5 && !quiet; blank++) {
      const before = suppressed();
      seen = await quietSave('\n'.repeat(blank));
      quiet = suppressed() > before;
    }
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    expect(quiet, 'a save took the no-reload path').toBe(true);
    expectUpdatingThenUpdated(seen);
  });

  test('a save whose rebuild fails does not end on Updating…', async ({ page }, testInfo) => {
    const { shell } = await openShell(page, serve, 'Hello garden.');
    const mark = await ready(shell);
    const from = serve.output.length;
    const config = join(serve.site, '.moss', 'config.toml');
    const good = readFileSync(config, 'utf8');
    writeFileSync(config, good + '\n[site\n');
    writeFileSync(join(serve.site, 'beds.md'), '---\ntitle: Beds\n---\nBeds are dug in April.\n');
    // One retry, on its own timer, must leave the failure standing.
    const seen = (await settle(shell, from, mark + 1, { ends: /^Couldn't update: /, serverDone: (log) => log.includes('Build failed (2 in a row)') })).slice(mark);
    await testInfo.attach('lines.json', { body: JSON.stringify(seen, null, 1), contentType: 'application/json' });
    // A config that fails to parse stops the build before its first tick, so the failure may replace the blank line directly.
    const failed = seen.findIndex((l) => /^Couldn't update: /.test(l.text ?? ''));
    expect(failed, JSON.stringify(seen)).toBeGreaterThan(0);
    for (const l of seen.slice(1, failed)) expect(l.text ?? '', JSON.stringify(seen)).toMatch(/^(Updating|$)/);
    expect(seen.at(-1)!.text ?? '', JSON.stringify(seen)).toMatch(/^Couldn't update: /);

    // The fix is the next save: the line leaves the failure for "Updated".
    const fixedMark = mark + seen.length;
    const fixFrom = serve.output.length;
    writeFileSync(config, good);
    writeFileSync(join(serve.site, 'beds.md'), '---\ntitle: Beds\n---\nBeds are dug in May.\n');
    const fixed = (await settle(shell, fixFrom, fixedMark, { serverDone: (log) => log.includes('build.summary outcome=ok') })).slice(fixedMark);
    await testInfo.attach('fixed.json', { body: JSON.stringify(fixed, null, 1), contentType: 'application/json' });
    expectUpdatingThenUpdated(fixed);
  });
});
