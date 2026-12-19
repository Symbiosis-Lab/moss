import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — the focus probe reports a stuck editor and nothing else.
 *
 * `installEditorFocusProbe` logs when a click inside `#moss-editor-cm` fails to
 * place the caret. Whether a given click SHOULD have placed one is a hit-testing
 * question — it depends on which element the engine finds under the point, in a
 * pane where the inline title has been re-parented into `.cm-scroller` and the
 * undo/redo cluster is a sibling of the scroller. jsdom answers none of that:
 * `elementFromPoint` there is not backed by layout, so every arrangement below
 * looks the same to it and the gate would pass with the probe deleted.
 *
 * The first two tests click real controls (`editor-heading`, `doc-state-btn`, a
 * bare `<svg>`) while the editor is working: the probe must stay silent. The rest
 * are the failures the probe exists to catch (a stuck caret, an overlay eating
 * the click), plus the two ways the classifier could go mute without any of them
 * going red.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts focus-probe
 */

/**
 * The probe waits 60ms before it judges, and how long the page takes to get there depends on load, so a report is
 * waited for. Then a further 200ms, the window in which a second line would show; a case that expects no report
 * waits only that long, which is what its silence is measured over.
 */
async function probeLog(page: Page, reported = false): Promise<string[]> {
  if (reported) await page.waitForFunction(() => window.__chrome.probeLog.length > 0, undefined, { timeout: 5000 }).catch(() => {});
  await page.waitForTimeout(200);
  return page.evaluate(() => window.__chrome.probeLog.slice());
}

/** Blur the view — the probe only speaks when the caret did NOT land. */
async function arm(page: Page, opts: { overlay?: boolean } = {}): Promise<void> {
  await page.evaluate((overlay) => {
    window.__chrome.reparentHeading('A Real Title');
    window.__chrome.mountCluster('Saved');
    if (overlay) window.__chrome.mountUnknownOverlay();
    window.__chrome.installProbe();
    window.__chrome.clearProbeLog();
  }, opts.overlay ?? false);
}

/**
 * Make the pane genuinely unable to take the caret, without touching the probe:
 * a capture-phase `mousedown` that preventDefault()s is what a stuck editor
 * looks like from the outside — the click reaches the text surface, and focus
 * never follows it.
 */
async function jamFocus(page: Page): Promise<void> {
  await page.evaluate(() => {
    // The harness focuses the view at mount (the insert bar only paints for a
    // focused editor), so drop that first — preventDefault stops focus MOVING,
    // it cannot take focus away.
    (document.activeElement as HTMLElement | null)?.blur();
    document.addEventListener('mousedown', (e) => e.preventDefault(), true);
  });
}

test.beforeEach(async ({ page }) => {
  await mountEditorChrome(page);
});

test('a click on the inline title is silent — the title is a real control', async ({ page }) => {
  await arm(page);
  await page.locator('#editor-heading').click();
  // The title took the click; the CodeMirror view is correctly unfocused.
  expect(await page.evaluate(() => window.__chrome.view.hasFocus)).toBe(false);
  expect(await probeLog(page)).toEqual([]);
});

test('a click on undo — and on the svg inside it — is silent', async ({ page }) => {
  await arm(page);
  // The caret is in the TITLE (the page was just renamed) and the next click
  // is undo. The buttons deliberately keep focus where it
  // is, so the view stays unfocused and the probe gets its chance to misfire.
  await page.locator('#editor-heading').click();
  await page.evaluate(() => window.__chrome.clearProbeLog());
  await page.locator('.doc-state-btn').first().click();
  // A bare `<svg>`: the icon is what elementFromPoint
  // returns, and it is not an HTMLElement, so it must not log as
  // "[object SVGSVGElement]".
  await page.locator('.doc-state-btn svg').first().click({ force: true });
  expect(await probeLog(page)).toEqual([]);
});

test('an unrecognized overlay over the editor is reported', async ({ page }) => {
  await arm(page, { overlay: true });
  // The overlay is over the text, the editor is editable underneath, and the
  // click never reaches it — the "editor cannot be edited" class of bug, with
  // nothing else in the log.
  await page.locator('.plugin-panel-overlay').click({ position: { x: 120, y: 160 } });
  const log = await probeLog(page, true);
  expect(log).toHaveLength(1);
  expect(log[0]).toContain('did NOT place the cursor');
  expect(log[0]).toContain('plugin-panel-overlay');
});

test('a click on the text itself still focuses the editor, so nothing is logged', async ({
  page,
}) => {
  await arm(page);
  await page.locator('.cm-line').first().click();
  expect(await page.evaluate(() => window.__chrome.view.hasFocus)).toBe(true);
  expect(await probeLog(page)).toEqual([]);
});

test('a click on the text that does not place the caret is reported as stuck', async ({ page }) => {
  await arm(page);
  await jamFocus(page);
  await page.locator('.cm-line').first().click();
  expect(await page.evaluate(() => window.__chrome.view.hasFocus)).toBe(false);
  const log = await probeLog(page, true);
  // The probe's primary output. Without this the classifier could return
  // 'chrome' for the document itself and the whole gate would stay green.
  expect(log).toHaveLength(1);
  expect(log[0]).toContain('the caret is stuck');
  expect(log[0]).toContain('cm-line');
});

test('a stuck editor clicked repeatedly logs once, not once per click', async ({ page }) => {
  await arm(page);
  await jamFocus(page);
  const line = page.locator('.cm-line').first();
  for (let i = 0; i < 4; i++) await line.click();
  const log = await probeLog(page, true);
  // A stuck editor is stuck for as long as the user keeps clicking it.
  // The suppressed tally rides on the NEXT line that speaks — asserting it here
  // would cost the gate a real 5s wait for a count the limiter already carries.
  expect(log).toHaveLength(1);
  expect(log[0]).toContain('the caret is stuck');
});

test('chrome selectors matched on an ancestor do not silence the probe', async ({ page }) => {
  await arm(page);
  await jamFocus(page);
  // The classifier matches with closest(), which walks to <html>. Both entries
  // that could match something ABOVE the pane are scoped; unscoped, either of
  // these arrangements turns the instrument off for the whole webview.
  await page.evaluate(() => {
    const root = document.getElementById('moss-editor-root')!;
    root.setAttribute('contenteditable', 'false');
    const shell = document.createElement('button');
    shell.id = 'outer-shell';
    root.replaceWith(shell);
    shell.appendChild(root);
  });
  await page.locator('.cm-line').first().click();
  const log = await probeLog(page, true);
  expect(log).toHaveLength(1);
  expect(log[0]).toContain('the caret is stuck');
});
