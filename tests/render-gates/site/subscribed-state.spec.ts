// A browser signed in to the site sees "Subscribed" in place of the subscribe
// form, from the first frame. The host sets a readable hint cookie beside its
// session; the form's inline script reads it before the body paints, sets
// `data-moss-subscribed` on the root, then asks /_moss/account/session, and
// only a 401 brings the form back. With no hint nothing is asked. On a host
// that keeps no session, the mailed link opens the page with its token and the
// form confirms it there. A list page's sign-in box, once sent, waits for the
// mailed link, and reloads when the link signs in another tab of the browser.
import { test, expect, type BrowserContext, type Page } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { buildScratchSite } from '../../e2e/helpers/scratch-site';
import { SIGNED_IN_WORDS, SUBSCRIBED_STATE_GATE } from '../../e2e/helpers/subscribed-state-site';

const root = buildScratchSite(SUBSCRIBED_STATE_GATE);
// The members-only versions stay out of the folder served to everyone; the build keeps them in its generation.
const GATED = path.join(root, '../../generations', path.basename(root), '_gated');
const ORIGIN = 'https://notes.test';
const HINT = { name: '__Host-moss_subscribed', value: '1', domain: 'notes.test', path: '/', secure: true, sameSite: 'Lax' as const };
const TYPES: Record<string, string> = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.json': 'application/json', '.svg': 'image/svg+xml' };

/**
 * Serves the built site at ORIGIN as the host does: a page's members-only
 * version once `reader.signedIn` (WebKit hands a route no cookies to read), the
 * public one otherwise. Answers the session question with `session` and a
 * sign-in with 202; returns the session requests seen.
 */
async function serve(context: BrowserContext, session: 200 | 401 = 200, reader = { signedIn: false }): Promise<string[]> {
  const asked: string[] = [];
  await context.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== ORIGIN) return route.abort();
    if (url.pathname === '/_moss/account/session') {
      asked.push(url.pathname);
      const headers: Record<string, string> = { 'content-type': 'application/json' };
      if (session === 401) headers['set-cookie'] = '__Host-moss_subscribed=; Max-Age=0; Path=/; Secure';
      return route.fulfill({ status: session, headers, body: JSON.stringify({ signed_in: session === 200 }) });
    }
    if (url.pathname === '/_moss/account/start') return route.fulfill({ status: 202, contentType: 'application/json', body: '{"sent":true,"match":42}' });
    if (url.pathname === '/_moss/account/pending') return route.fulfill(reader.signedIn ? { status: 200, contentType: 'application/json', body: '{"signed_in":true}' } : { status: 204 });
    let rel = decodeURIComponent(url.pathname);
    if (rel.endsWith('/')) rel += 'index.html';
    const gated = path.join(GATED, rel);
    const file = reader.signedIn && fs.existsSync(gated) ? gated : path.join(root, rel);
    if (!fs.existsSync(file)) return route.fulfill({ status: 404, body: '' });
    return route.fulfill({ status: 200, headers: { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' }, body: fs.readFileSync(file) });
  });
  return asked;
}

/** Records, on the first frame, whether the root is marked and how the field is drawn. */
async function watchFirstFrame(page: Page): Promise<void> {
  await page.addInitScript(() => {
    requestAnimationFrame(() => {
      const field = document.querySelector('.moss-subscribe-form input[type="email"]');
      (window as unknown as { firstFrame: unknown }).firstFrame = {
        root: document.documentElement.hasAttribute('data-moss-subscribed'),
        field: field ? getComputedStyle(field).display : 'absent',
      };
    });
  });
}

/** Answers the confirm with `status`; returns the tokens posted. */
async function answerConfirm(context: BrowserContext, status: 200 | 410): Promise<string[]> {
  const tokens: string[] = [];
  await context.route('**/subscribe/confirm', (route) => {
    tokens.push(route.request().postDataJSON().token);
    return route.fulfill({ status, headers: { 'content-type': 'application/json', 'access-control-allow-origin': '*' }, body: JSON.stringify({ subscribed: status === 200 }) });
  });
  return tokens;
}

const state = (page: Page) =>
  page.evaluate(() => {
    const form = document.querySelector('.moss-subscribe-form')!;
    const shown = (el: Element | null) => !!el && getComputedStyle(el).display !== 'none' && el.getBoundingClientRect().height > 0;
    return {
      root: document.documentElement.hasAttribute('data-moss-subscribed'),
      field: shown(form.querySelector('input[type="email"]')),
      button: shown(form.querySelector('.moss-btn-slot')),
      subscribed: shown(form.querySelector('.moss-subscribe-subscribed')),
      text: form.querySelector('.moss-subscribe-subscribed')!.textContent,
      hint: document.cookie.includes('__Host-moss_subscribed=1'),
    };
  });

for (const width of [390, 1280]) {
  test.describe(`at ${width}px`, () => {
    test.use({ viewport: { width, height: 900 } });

    test('with the hint, the first frame already shows "Subscribed" in place of the field and button', async ({ page, context }) => {
      await context.addCookies([HINT]);
      const asked = await serve(context);
      await watchFirstFrame(page);
      await page.goto(ORIGIN + '/', { waitUntil: 'load' });
      // Recorded once, at the first frame, which can come after `load`.
      await expect.poll(() => page.evaluate(() => (window as unknown as { firstFrame: unknown }).firstFrame)).toEqual({ root: true, field: 'none' });
      await expect.poll(() => asked.length).toBe(1);
      expect(await state(page)).toMatchObject({ root: true, field: false, button: false, subscribed: true, text: 'Subscribed' });
    });

    test('a 401 brings the form back and the hint is gone', async ({ page, context }) => {
      await context.addCookies([HINT]);
      await serve(context, 401);
      await page.goto(ORIGIN + '/', { waitUntil: 'load' });
      // The whole state, so a page that never showed "Subscribed" cannot pass before the 401 arrives.
      await expect.poll(() => state(page)).toMatchObject({ root: false, field: true, button: true, subscribed: false, hint: false });
    });

    test('no hint, no request, and the form; a tab coming back after a sign-in elsewhere turns to "Subscribed"', async ({ page, context }) => {
      const asked = await serve(context);
      await page.goto(ORIGIN + '/', { waitUntil: 'load' });
      await page.waitForTimeout(300);
      expect(asked).toEqual([]);
      expect(await state(page)).toMatchObject({ root: false, field: true, subscribed: false });
      await context.addCookies([HINT]);
      await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
      expect(await state(page)).toMatchObject({ root: true, field: false, subscribed: true });
      await expect.poll(() => asked.length).toBe(1);
    });

    test('a mailed link asks beside the button, above it on a phone, and the press turns it to "Subscribed"', async ({ page, context }) => {
      const asked = await serve(context);
      const tokens = await answerConfirm(context, 200);
      await page.goto(ORIGIN + '/#moss-subscribe=tok', { waitUntil: 'load' });
      const form = page.locator('.moss-subscribe-form');
      const line = form.getByText('Confirm your subscription.');
      await expect(line).toBeInViewport();
      expect(page.url()).toBe(ORIGIN + '/');
      expect(await state(page)).toMatchObject({ field: false, button: true, subscribed: false });
      const [text, button, box] = await Promise.all([line.boundingBox(), form.getByRole('button').boundingBox(), form.boundingBox()]);
      if (page.viewportSize()!.width < 512) {
        expect(text!.y + text!.height).toBeLessThanOrEqual(button!.y);
        expect(button!.width).toBeCloseTo(box!.width, 0);
      } else {
        expect(text!.x + text!.width).toBeLessThanOrEqual(button!.x);
        expect(Math.abs(text!.y + text!.height / 2 - button!.y - button!.height / 2)).toBeLessThan(6);
      }
      expect(button!.x + button!.width).toBeLessThanOrEqual(box!.x + box!.width + 0.5);
      expect(tokens).toEqual([]);
      await form.getByRole('button').click();
      await expect.poll(() => state(page)).toMatchObject({ root: true, field: false, button: false, subscribed: true });
      expect(tokens).toEqual(['tok']);
      expect(asked).toEqual([]);
    });

    test('a spent link says so and gives the field back', async ({ page, context }) => {
      await serve(context);
      await answerConfirm(context, 410);
      await page.goto(ORIGIN + '/#moss-subscribe=old', { waitUntil: 'load' });
      const form = page.locator('.moss-subscribe-form');
      await form.getByRole('button').click();
      await expect(form.getByText('This link no longer works. Enter your email again.')).toBeInViewport();
      expect(await state(page)).toMatchObject({ root: false, field: true, button: true, subscribed: false });
    });
  });
}

test('a tab waiting for the sign-in link shows the members-only page once the host signs it in', async ({ page, context }) => {
  expect(fs.existsSync(path.join(GATED, 'apply/index.html'))).toBe(true);
  const reader = { signedIn: false };
  await serve(context, 200, reader);
  await page.goto(ORIGIN + '/apply/', { waitUntil: 'load' });
  const form = page.locator('form[data-door="list"]');
  await form.locator('input[type="email"]').fill('reader@example.org');
  await form.getByRole('button').click();
  await expect(form.getByText('Check your email.')).toBeVisible();
  // The mailed link is pressed somewhere this page cannot see, and the host answers its next ask.
  reader.signedIn = true;
  await expect(page.getByText(SIGNED_IN_WORDS)).toBeVisible({ timeout: 10_000 });
});

test('a signed-in reader not on the list is told so and can sign in with another email', async ({ page, context }) => {
  await context.addCookies([HINT]);
  await serve(context, 200);
  await page.goto(ORIGIN + '/apply/', { waitUntil: 'load' });
  await expect(page.getByText('The email you signed in with isn’t on the list. Sign in with another.')).toBeVisible();
  await expect(page.getByText('Only people on the list can read this. Sign in with your email.')).toBeHidden();
  const form = page.locator('form[data-door="list"]');
  await expect(form.getByText('Subscribed')).toBeHidden();
  await expect(form.locator('input[type="email"]')).toBeVisible();
  await form.locator('input[type="email"]').fill('other@example.org');
  await form.getByRole('button').click();
  await expect(form.getByText('Check your email.')).toBeVisible();
});
