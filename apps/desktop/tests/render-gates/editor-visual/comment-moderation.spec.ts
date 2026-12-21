import { test, expect, type Page } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

/**
 * The open page's comments under the article: Hide then Show, Spam then
 * Undo, through the app's own host (`desktop-host.ts`) over mock commands
 * that keep the folder's moderation state. Every name and host is invented.
 * With SHOTS_OUT set it also writes the screenshots a design review reads.
 */

const INIT = (): void => {
  const comments = [
    { source: 'artalk', id: '14', author: 'Bonus Club', website: 'cheap-meds.example', createdAt: '2026-11-22T09:00:00Z',
      text: 'Great article! Register at https://win-big.example/register?aff=77 for a welcome bonus.', hidden: false, directlyHidden: false },
    { source: 'artalk', id: '13', author: 'Tom Reyes', website: 'tomreyes.example', createdAt: '2026-11-21T09:00:00Z',
      text: 'Lazy writing. You have clearly never sailed a day in your life.', hidden: false, directlyHidden: false },
    { source: 'artalk', id: '11', author: 'Mira Okafor', website: 'mira-okafor.example', createdAt: '2026-11-20T09:00:00Z',
      text: 'I walked this pier last spring. The light at six is exactly as you describe.', hidden: false, directlyHidden: false },
  ];
  const set = (id: string, hidden: boolean) => {
    const c = comments.find((x) => x.id === id)!;
    c.hidden = hidden;
    c.directlyHidden = hidden;
  };
  const ok = (data: unknown) => ({ status: 'ok', data });
  (window as unknown as { __calls: string[] }).__calls = [];
  const calls = (window as unknown as { __calls: string[] }).__calls;
  (window as unknown as { __patchCommands: (c: Record<string, unknown>) => void }).__patchCommands = (c) => {
    c.pageComments = async () => ok({ comments: comments.map((x) => ({ ...x })) });
    c.hideComment = async (_f: string, _s: string, id: string) => { calls.push(`hide ${id}`); set(id, true); return ok(null); };
    c.unhideComment = async (_f: string, _s: string, id: string) => { calls.push(`unhide ${id}`); set(id, false); return ok(null); };
    c.spamComment = async (_f: string, _s: string, id: string) => {
      calls.push(`spam ${id}`);
      set(id, true);
      return ok({ hidden: [['artalk', id]], blocked: ['cheap-meds.example', 'win-big.example'], notBlocked: [], alsoHidden: 2 });
    };
    c.undoSpamComment = async (_f: string, o: { hidden: [string, string][] }) => {
      const id = o.hidden[0][1];
      calls.push(`undoSpam ${id}`);
      set(id, false);
      return ok(null);
    };
  };
};

async function open(page: Page): Promise<void> {
  await page.addInitScript(INIT);
  await page.goto(ARTICLE_URL);
  await expect(page.locator('.pc-toggle')).toHaveText('3 comments');
}
const row = (page: Page, author: string) => page.locator('.pc-row', { hasText: author });
const calls = (page: Page) => page.evaluate(() => (window as unknown as { __calls: string[] }).__calls);

test('Hide hides one comment and Show brings it back, focus staying on the row', async ({ page }) => {
  await open(page);
  await page.locator('.pc-toggle').click();
  await expect(page.locator('.pc-toggle')).toHaveAttribute('aria-expanded', 'true');
  const tom = row(page, 'Tom Reyes');
  await tom.getByRole('button', { name: 'Hide comment by Tom Reyes' }).click();
  await expect(tom).toHaveClass(/is-hidden/);
  await expect(tom.getByRole('button', { name: 'Show comment by Tom Reyes' })).toBeFocused();
  await expect(page.locator('.moss-toast')).toContainText('Comment hidden');
  await tom.getByRole('button', { name: 'Show comment by Tom Reyes' }).click();
  await expect(tom).not.toHaveClass(/is-hidden/);
  await expect(tom.getByRole('button', { name: 'Hide comment by Tom Reyes' })).toBeFocused();
  expect(await calls(page)).toEqual(['hide 13', 'unhide 13']);
});

test('Spam names what it blocked and how many more it hid, and Undo reverses it, focus staying on the row', async ({ page }) => {
  await open(page);
  await page.locator('.pc-toggle').click();
  const spam = row(page, 'Bonus Club');
  await spam.getByRole('button', { name: 'Mark comment by Bonus Club as spam' }).click();
  const toast = page.locator('.moss-toast');
  await expect(toast).toContainText('Marked as spam · cheap-meds.example and win-big.example blocked · 2 more comments hidden');
  await expect(spam).toHaveClass(/is-hidden/);
  await expect(spam.getByRole('button', { name: 'Show comment by Bonus Club' })).toBeFocused();
  await toast.getByRole('button', { name: 'Undo' }).click();
  await expect(spam).not.toHaveClass(/is-hidden/);
  await expect(spam.getByRole('button', { name: 'Hide comment by Bonus Club' })).toBeFocused();
  expect(await calls(page)).toEqual(['spam 14', 'undoSpam 14']);
});

test('each control is at least 24 by 24 and reachable by keyboard', async ({ page, browserName }) => {
  await open(page);
  await page.locator('.pc-toggle').focus();
  await page.keyboard.press('Enter');
  for (const b of await page.locator('.pc-row button').all()) {
    const box = (await b.boundingBox())!;
    expect(box.width).toBeGreaterThanOrEqual(24);
    expect(box.height).toBeGreaterThanOrEqual(24);
  }
  // WebKit moves focus to a button on Option-Tab, as Safari does by default.
  await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
  await expect(page.getByRole('button', { name: 'Hide comment by Bonus Club' })).toBeFocused();
});

const OUT = process.env.SHOTS_OUT;
for (const theme of ['light', 'dark'] as const) {
  test(`screenshots, ${theme}`, async ({ page, browserName }) => {
    test.skip(!OUT || browserName !== 'chromium', 'screenshots only on request');
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.emulateMedia({ colorScheme: theme });
    await open(page);
    await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
    await page.screenshot({ path: `${OUT}/editor-closed-${theme}.png`, animations: 'disabled' });
    await page.locator('.pc-toggle').click();
    await page.screenshot({ path: `${OUT}/editor-open-${theme}.png`, animations: 'disabled' });
    if (theme === 'light') {
      await page.keyboard.press('Tab');
      await page.keyboard.press('Tab');
      await page.screenshot({ path: `${OUT}/editor-focus-spam.png`, animations: 'disabled' });
      await page.keyboard.press('Enter');
      await expect(page.locator('.moss-toast')).toBeVisible();
      await page.screenshot({ path: `${OUT}/editor-spam-toast.png`, animations: 'disabled' });
    }
  });
}
