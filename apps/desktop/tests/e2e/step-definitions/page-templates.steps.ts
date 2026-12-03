/**
 * Step definitions for page-templates.feature.
 *
 * Right-clicks on tree rows and the titlebar create caret are driven inside
 * the editor webview; the create menu's levels (template rows at the root,
 * Manage Templates… → a template → Rename / Delete) and the name popover are
 * then driven by clicking their rendered rows. The menu stays one `.ctx-menu`
 * at every level, so "I choose …" works at any depth; the back row a nested
 * level prepends is excluded so a template's name matches its row, not the
 * way back. Files are read straight from the fixture site to assert what
 * instantiation wrote.
 *
 * Template deletion is not covered here: its confirm step is a native dialog
 * WebDriver cannot reach, so it stays under unit coverage
 * (node_modules/@symbiosis-lab/moss-ui/src/ui/editor/__tests__/template-menu.test.ts).
 */
import { Given, When, Then, After } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import * as fs from 'fs';
import * as path from 'path';
import { TEST_SITE, ABOUT_FILE } from './common.steps.js';
import { switchToEditorWindow } from './file-tree-sash.steps.js';

const TEMPLATES_DIR = path.join(TEST_SITE, '.moss', 'templates');
const CREATED: string[] = [];

const ABOUT_WITH_FRONTMATTER = '---\ntitle: About\ndate: 2020-01-02\nlayout: page\ntags:\n  - essays\n---\n\n# About\n\nSeeded body.\n';
// Carries a uid: the build mints one into any page without, which is not the translation's doing.
const GLASS_HARBORS = '---\ntitle: Glass Harbors\nuid: "5eedb41d"\ndate: 2026-05-01\n---\n\nSeeded production.\n';
const NEWS_HOME = '---\ntitle: News\nnav: true\n---\n\nSection body.\n';

function frontmatterOf(file: string): Record<string, string> {
  const raw = fs.readFileSync(file, 'utf8');
  const m = raw.match(/^---\n([\s\S]*?)\n---\n/);
  if (!m) throw new Error(`${file} has no frontmatter:\n${raw}`);
  const out: Record<string, string> = {};
  for (const line of m[1].split('\n')) {
    const kv = line.match(/^([A-Za-z_][\w-]*):\s*(.*)$/);
    if (kv) out[kv[1]] = kv[2];
  }
  return out;
}

function bodyOf(file: string): string {
  return fs.readFileSync(file, 'utf8').replace(/^---\n[\s\S]*?\n---\n/, '');
}

function templateFiles(): string[] {
  if (!fs.existsSync(TEMPLATES_DIR)) return [];
  return fs.readdirSync(TEMPLATES_DIR).filter((f) => f.endsWith('.md')).map((f) => path.join(TEMPLATES_DIR, f));
}

function localToday(): string {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Rows of the open menu's current level, back row excluded. */
const MENU_ROWS = '.ctx-menu .ctx-item:not(.ctx-back)';

async function menuLabels(): Promise<string[]> {
  return await browser.execute((sel: string) =>
    Array.from(document.querySelectorAll<HTMLElement>(sel))
      .map((el) => el.querySelector('.ctx-label')?.textContent ?? el.textContent ?? ''),
  MENU_ROWS);
}

async function waitForMenu(): Promise<void> {
  await browser.waitUntil(async () => await browser.$(MENU_ROWS).isExisting(), {
    timeout: 5000,
    timeoutMsg: 'context menu never appeared',
  });
}

async function clickMenuItem(label: string): Promise<void> {
  await waitForMenu();
  const labels = await menuLabels();
  const idx = labels.indexOf(label);
  if (idx < 0) throw new Error(`menu item "${label}" not found among: ${labels.join(' | ')}`);
  const items = await browser.$$(MENU_ROWS);
  await items[idx].click();
  // A submenu row swaps the level in place; an action row closes the menu.
  await browser.pause(300);
}

async function typeIntoPopover(value: string): Promise<void> {
  const input = await browser.$('.input-popover input.pop-input');
  await input.waitForExist({ timeout: 5000 });
  await input.setValue(value);
  await browser.keys(['Enter']);
  await browser.pause(500);
}

async function waitForFile(file: string): Promise<void> {
  await browser.waitUntil(() => fs.existsSync(file), {
    timeout: 10000,
    timeoutMsg: `${file} was never created`,
  });
  // The seeded content is written after the entry exists.
  await browser.waitUntil(() => fs.readFileSync(file, 'utf8').length > 0, {
    timeout: 5000,
    timeoutMsg: `${file} stayed empty`,
  });
}

Given('the about page carries frontmatter and a body', async function () {
  fs.writeFileSync(ABOUT_FILE, ABOUT_WITH_FRONTMATTER);
  await browser.pause(500);
});

Given('a folder {string} with a home file exists in the site', async function (name: string) {
  const dir = path.join(TEST_SITE, name);
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, `${name}.md`), NEWS_HOME);
  CREATED.push(dir);
  await browser.pause(500);
});

/** A lone page would be its folder's home (the first document elects), and a home saves as a folder template. */
Given('a folder {string} with a home and a page {string} exists in the site', async function (folder: string, name: string) {
  const dir = path.join(TEST_SITE, folder);
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'index.md'), NEWS_HOME);
  fs.writeFileSync(path.join(dir, name), ABOUT_WITH_FRONTMATTER);
  CREATED.push(dir);
  await browser.pause(500);
});

/** The fixture is `lang = "en"`; a folder named for a language code holding a page makes the second tree. */
Given('a two-language site with the page {string}', async function (rel: string) {
  const file = path.join(TEST_SITE, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, GLASS_HARBORS);
  const tree = path.join(TEST_SITE, 'zh-hans');
  fs.mkdirSync(tree, { recursive: true });
  fs.writeFileSync(path.join(tree, 'about.md'), '---\ntitle: 关于\n---\n\n关于我们。\n');
  CREATED.push(path.join(TEST_SITE, rel.split('/')[0]), tree);
  await browser.pause(500);
});

Given('a template named {string} exists', async function (name: string) {
  fs.mkdirSync(TEMPLATES_DIR, { recursive: true });
  fs.writeFileSync(
    path.join(TEMPLATES_DIR, '11111111-2222-4333-8444-555555555555.md'),
    `---\n_template_name: ${name}\n_template_kind: page\n_template_created_at: ${localToday()}\nlayout: page\n---\n\nDraft body.\n`,
  );
});

/**
 * Right-click as a synthetic `contextmenu` at the element's centre. A real
 * WebDriver right-button press never reached the tree's handler under
 * WebKitGTK here, and what these scenarios assert is which menu a target
 * owns and what its items do — not focus, which is the one thing a
 * synthesized event cannot carry (preview-context-menu.steps.ts is the
 * spec that needs the real press).
 */
async function rightClick(selector: string): Promise<void> {
  await switchToEditorWindow();
  await browser.$(selector).waitForExist({ timeout: 10000 });
  await browser.execute((sel: string) => {
    const el = document.querySelector<HTMLElement>(sel);
    if (!el) throw new Error(`${sel} missing`);
    const r = el.getBoundingClientRect();
    el.dispatchEvent(new MouseEvent('contextmenu', {
      bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2,
    }));
  }, selector);
  await waitForMenu();
}

When('I right-click the tree row {string}', async function (relPath: string) {
  await rightClick(`#nav-surface .seg[data-path="${relPath}"]`);
});

/** The titlebar ＋▾ caret. Its menu reads the template store before it
 *  opens, so wait for the rows rather than the click. */
When('I open the create menu', async function () {
  await switchToEditorWindow();
  const caret = await browser.$('#editor-create-caret');
  await caret.waitForExist({ timeout: 10000 });
  await caret.click();
  await waitForMenu();
});

When('I open the tree folder {string}', async function (relPath: string) {
  await switchToEditorWindow();
  // The watcher adds the row once it sees the new folder on disk.
  const row = await browser.$(`.nav-body .seg[data-path="${relPath}"]`);
  await row.waitForExist({ timeout: 15000 });
  await row.click();
  await browser.pause(500);
});

/** Opens the row's page (or selects its folder), which moves the create menu's anchor there. */
When('I select the tree row {string}', async function (relPath: string) {
  await switchToEditorWindow();
  const row = await browser.$(`.nav-body .seg[data-path="${relPath}"]`);
  await row.waitForExist({ timeout: 15000 });
  await row.click();
  await browser.pause(500);
});

When('I choose {string}', async function (label: string) {
  await clickMenuItem(label);
});

When('I choose {string} and name it {string}', async function (label: string, name: string) {
  await clickMenuItem(label);
  await typeIntoPopover(name);
});

When('I choose {string} and name the new folder {string}', async function (label: string, name: string) {
  await clickMenuItem(label);
  await browser.$('input.moss-tree-rename-input').waitForExist({ timeout: 5000 });
  // The inline create box cancels on blur, and WebDriver's setValue clears
  // the field through a focus round-trip that fires exactly that blur — so
  // type and commit from inside the page instead.
  await browser.execute((value: string) => {
    const input = document.querySelector<HTMLInputElement>('input.moss-tree-rename-input');
    if (!input) throw new Error('create box vanished');
    input.value = value;
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
  }, name);
  CREATED.push(path.join(TEST_SITE, name));
});

Then('the context menu should offer {string}', async function (label: string) {
  await waitForMenu();
  expect(await menuLabels()).toContain(label);
});

Then('the context menu should not offer {string}', async function (label: string) {
  await waitForMenu();
  expect(await menuLabels()).not.toContain(label);
});

Then('one template named {string} should exist', async function (name: string) {
  await browser.waitUntil(
    () => templateFiles().some((f) => frontmatterOf(f)._template_name === name),
    { timeout: 5000, timeoutMsg: `no template named "${name}" under ${TEMPLATES_DIR}` },
  );
  const named = templateFiles().filter((f) => frontmatterOf(f)._template_name === name);
  expect(named).toHaveLength(1);
});

Then(
  "a new page {string} should exist with the template's fields, no title and today's date",
  async function (fileName: string) {
    const file = path.join(TEST_SITE, fileName);
    CREATED.push(file);
    await waitForFile(file);
    const fm = frontmatterOf(file);
    expect(fm.title).toBeUndefined();
    expect(fm.date).toBe(localToday());
    expect(fm.layout).toBe('page');
    expect(fs.readFileSync(file, 'utf8')).toContain('- essays');
    expect(bodyOf(file)).toContain('Seeded body.');
  },
);

Then('a new page {string} should exist', async function (rel: string) {
  await waitForFile(path.join(TEST_SITE, rel));
});

Then('no untitled page should be at the site root', function () {
  const strays = fs.readdirSync(TEST_SITE).filter((f) => /^untitled( \d+)?\.md$/.test(f));
  expect(strays).toEqual([]);
});

Then(
  'the page {string} should exist and share a translation key with {string}',
  async function (translation: string, original: string) {
    const made = path.join(TEST_SITE, translation);
    await waitForFile(made);
    const key = frontmatterOf(made).translationKey;
    expect(key).toBeTruthy();
    expect(frontmatterOf(path.join(TEST_SITE, original)).translationKey).toBe(key);
    // Facts cross over, words do not: the date is the original's, the title is not.
    expect(frontmatterOf(made).date).toBe('2026-05-01');
    expect(frontmatterOf(made).title).toBeUndefined();
  },
);

Then('{string} should differ from its seeded text only by its translation key', async function (rel: string) {
  const lines = fs.readFileSync(path.join(TEST_SITE, rel), 'utf8').split('\n');
  const rest = lines.filter((l) => !l.startsWith('translationKey:')).join('\n');
  expect(lines.length).toBe(GLASS_HARBORS.split('\n').length + 1);
  expect(rest).toBe(GLASS_HARBORS);
});

Then(
  "a new folder {string} with home file {string} should exist with the template's fields, no title and no date",
  async function (folder: string, home: string) {
    const file = path.join(TEST_SITE, home);
    await waitForFile(file);
    expect(fs.statSync(path.join(TEST_SITE, folder)).isDirectory()).toBe(true);
    const fm = frontmatterOf(file);
    expect(fm.title).toBeUndefined();
    // NEWS_HOME carries no date, and a copy is stamped only when the
    // template does — an undated page must not gain a date by being copied.
    expect(fm.date).toBeUndefined();
    expect(fm.nav).toBe('true');
    expect(bodyOf(file)).toContain('Section body.');
  },
);

After({ tags: '@templates' }, async function () {
  fs.rmSync(TEMPLATES_DIR, { recursive: true, force: true });
  for (const p of CREATED.splice(0)) fs.rmSync(p, { recursive: true, force: true });
  // Untitled-first naming may have retried past the first name.
  for (const f of fs.readdirSync(TEST_SITE)) {
    if (/^untitled.*\.md$/.test(f)) fs.rmSync(path.join(TEST_SITE, f), { force: true });
  }
});
