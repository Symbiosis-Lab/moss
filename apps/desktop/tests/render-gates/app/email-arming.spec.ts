import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * A publish with the newsletter on opens the email composer for a page the
 * site shows, and leaves it shut for a page whose file says `draft: true`.
 * The subject is the shipped publish button's handler in both engines
 * (`harness/email-arming-harness.ts`), over a bridge that answers from a table.
 *
 *   npx playwright test -c playwright/email-arming.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'email-arming-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  define: { 'import.meta.env.DEV': 'false' },
  write: false,
}).outputFiles[0].text;

type Call = { cmd: string; args?: Record<string, unknown> };

async function publish(page: Page, draft: boolean): Promise<void> {
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>');
  await page.addScriptTag({ content: bundle });
  await page.evaluate((d) => (window as never as { emailArming: { publish(d: boolean): void } }).emailArming.publish(d), draft);
}

const calls = (page: Page, cmd: string): Promise<Call[]> =>
  page.evaluate((c) => ((globalThis as { __mossCalls?: Call[] }).__mossCalls ?? []).filter((call) => call.cmd === c), cmd);

test('a post the site shows: the composer opens on it', async ({ page }) => {
  await publish(page, false);
  await expect.poll(() => calls(page, 'open_email_composer')).toHaveLength(1);
  expect((await calls(page, 'open_email_composer'))[0].args).toEqual({ articleId: 'posts/hello.md', deployedUrl: 'https://gate.mosspub.com' });
});

test('a page whose file says draft: a notice says so and the composer stays shut', async ({ page }) => {
  await publish(page, true);
  // The handler stops at the notice, so nothing it would open comes after it.
  await expect.poll(() => page.evaluate(() => (globalThis as { __mossNotices?: string[] }).__mossNotices)).toEqual(['Newsletter skipped: this post is a draft.']);
  expect(await calls(page, 'open_email_composer')).toEqual([]);
  expect(await calls(page, 'email_list_subscribers')).toEqual([]);
});
