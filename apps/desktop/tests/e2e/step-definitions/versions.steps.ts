/**
 * Step definitions for versions.feature.
 *
 * The right-click and "I choose …" steps are page-templates.steps.ts's; what
 * is added here reads the editor body after the menu item fires. Versions
 * mounts into `#moss-editor-cm` inside the editor webview, so every step
 * switches there first. The screenshot steps write PNGs only when
 * `MOSS_E2E_SHOTS` names a directory; the scenario that uses them skips
 * itself otherwise, so a gate run never depends on them.
 */
import { Given, When, Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import * as fs from 'fs';
import * as path from 'path';
import { switchToEditorWindow, switchToMainWindow } from './file-tree-sash.steps.js';

const VERSIONS_SLOT = '#moss-editor-cm[data-editor-surface="versions"] .moss-versions';

async function waitForVersions(): Promise<void> {
  await switchToEditorWindow();
  await browser.$(VERSIONS_SLOT).waitForExist({ timeout: 10000 });
  // The list is fetched after mount; wait for it (or the empty state) to land.
  await browser.$('.moss-versions__list, .moss-versions__empty').waitForExist({ timeout: 10000 });
}

/**
 * The subject name and "Versions"/"Site versions" caption. Versions replaces
 * the ordinary breadcrumb with its mode title bar; read that layer so a stale
 * hidden breadcrumb cannot supply the title.
 */
async function heading(): Promise<{ title: string; caption: string }> {
  return await browser.execute(() => ({
    // Versions replaces the ordinary breadcrumb with the mode title bar. The
    // hidden breadcrumb can still retain the page that was open before the
    // right-click, so scope this read to the visible mode layer.
    title: document.querySelector('.nav-bc-strip.is-mode .nav-bc-strip__mode .mode-subject-name')?.textContent ?? '',
    caption: document.querySelector('.moss-versions__caption')?.textContent ?? '',
  }));
}

Then('the editor body should show the Versions list headed {string}', async function (name: string) {
  await waitForVersions();
  await browser.$('.nav-bc-strip.is-mode .nav-bc-strip__mode .mode-subject-name')
    .waitForDisplayed({ timeout: 10000 });
  expect(await heading()).toEqual({ title: name, caption: 'Versions' });
});

Then('the editor body should show the Site versions list', async function () {
  await waitForVersions();
  expect((await heading()).caption).toBe('Site versions');
});

Then('the tree row {string} should be hidden by Versions mode', async function (relPath: string) {
  await switchToEditorWindow();
  const row = await browser.$(`#nav-surface .seg[data-path="${relPath}"]`);
  await row.waitForExist({ timeout: 10000 });
  expect(await row.isDisplayed()).toBe(false);
});

When('I go back to the editor from Versions', async function () {
  await switchToEditorWindow();
  // The mode title bar owns the visible "‹ Editor" control. The ordinary
  // breadcrumb remains mounted underneath it and may point at an older page.
  await browser.$('.nav-bc-strip.is-mode .nav-bc-strip__mode [role="button"][aria-label="Editor"]').click();
  await browser.waitUntil(
    async () => !(await browser.$('#moss-editor-cm[data-editor-surface="versions"]').isExisting()),
    { timeout: 10000, timeoutMsg: 'Versions mode never left' },
  );
});

Then('the editor body should show the document again', async function () {
  await switchToEditorWindow();
  await browser.$('#moss-editor-cm .cm-editor').waitForExist({ timeout: 10000 });
  expect(await browser.$('.moss-versions').isExisting()).toBe(false);
});

// ── Screenshots (opt-in) ───────────────────────────────────────────────────

const SHOTS_DIR = process.env.MOSS_E2E_SHOTS;

Given('screenshots are wanted', function () {
  if (!SHOTS_DIR) return 'skipped';
  fs.mkdirSync(SHOTS_DIR, { recursive: true });
});

/** Drag the main window's webview divider so the action panel is `width`
 *  wide. The divider's left edge is the panel's right edge. */
When('I set the action panel width to {int} pixels', async function (width: number) {
  await switchToMainWindow();
  const rect = await browser.execute(() => {
    const r = document.getElementById('moss-webview-divider')!.getBoundingClientRect();
    return { left: r.left, width: r.width, centerY: r.top + r.height / 2 };
  });
  await browser.action('pointer')
    .move({ duration: 0, x: Math.round(rect.left + rect.width / 2), y: Math.round(rect.centerY) })
    .down({ button: 0 })
    .pause(50)
    .move({ duration: 150, x: Math.round(width + rect.width / 2), y: Math.round(rect.centerY) })
    .pause(50)
    .up({ button: 0 })
    .perform();
  await browser.pause(600);
});

When('I save a screenshot of the editor as {string}', async function (name: string) {
  await switchToEditorWindow();
  await browser.pause(400);
  await browser.saveScreenshot(path.join(SHOTS_DIR!, `${name}.png`));
});

When('I save a version named {string}', async function (label: string) {
  await switchToEditorWindow();
  const field = await browser.$('.moss-versions__save-field');
  await field.waitForExist({ timeout: 5000 });
  await field.setValue(label);
  await browser.$('.moss-versions__save').click();
  await browser.$('.moss-versions__row--link').waitForExist({ timeout: 15000 });
});

When('I open the first version in the list', async function () {
  await switchToEditorWindow();
  await browser.$('.moss-versions__row--link').click();
  await browser.$('.moss-versions__restore').waitForExist({ timeout: 10000 });
  // The version's bytes are read after the screen mounts.
  await browser.$('.moss-versions__source, .moss-versions__not-kept').waitForExist({ timeout: 10000 });
});
