// Every kind of moss form, pressed with nothing filled in, says why in a
// browser: the first field to fix takes focus and is marked, its reason is
// tied to it and visible, the form's live status line names what is missing,
// and nothing is sent. A form a plugin draws after the page loads gets the
// same answer instead of the browser's bubble.
import { test, expect, type Page } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';

const base = `http://localhost:${gatePort('refused-submit')}`;

const FORMS = [
  { kind: 'request form', path: '/', form: 'form[data-moss-form]', first: 'your_name', missing: /Your name.*Phone.*Session/ },
  { kind: 'subscribe form with questions', path: '/questions/', form: '.moss-subscribe.moss-form form', first: 'email', missing: /Email.*Your name.*Where did you hear about us/ },
  { kind: 'one-line subscribe form', path: '/one-line/', form: 'form.moss-subscribe-form[data-position="inline"]', first: 'email', missing: /Email address/ },
  { kind: 'comment form', path: '/notes/hello/', form: '#moss-comment-form', first: 'content', missing: /Leave your thoughts.*Name.*Email/ },
];

/** Counts every request but a page load and the page-view beacon from here on, and sends none of them. */
async function holdPosts(page: Page): Promise<() => number> {
  let sent = 0;
  await page.route('**/*', (route) => {
    if (route.request().method() === 'GET') return route.continue();
    if (!new URL(route.request().url()).pathname.endsWith('/beacon')) sent++;
    return route.abort();
  });
  return () => sent;
}

/** What a person sees and hears once the press is answered. */
function answer(page: Page, formSelector: string) {
  return page.evaluate((sel) => {
    const form = document.querySelector<HTMLFormElement>(sel)!;
    const inView = (el: Element | null) => {
      if (!el) return false;
      const r = el.getBoundingClientRect();
      const cs = getComputedStyle(el);
      return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none' && r.bottom > 0 && r.top < innerHeight;
    };
    const status = form.querySelector('.moss-form__status');
    const focused = document.activeElement as HTMLInputElement;
    const reasons = (focused.getAttribute('aria-describedby') ?? '').split(' ').map((id) => document.getElementById(id)).filter((el) => el && el.textContent?.trim());
    return {
      focused: focused.name,
      invalid: focused.getAttribute('aria-invalid'),
      focusedInView: inView(focused),
      reasonShown: reasons.some(inView),
      status: status?.textContent?.trim() ?? '',
      statusLive: !!status?.closest('[aria-live]'),
      statusInView: inView(status),
      noBubble: form.noValidate,
    };
  }, formSelector);
}

for (const width of [390, 1280]) {
  test.describe(`at ${width}px`, () => {
    test.use({ viewport: { width, height: 800 } });

    for (const f of FORMS) {
      test(`a ${f.kind} pressed empty says why`, async ({ page }) => {
        const sent = await holdPosts(page);
        await page.goto(base + f.path, { waitUntil: 'load' });
        await page.evaluate(() => document.querySelector('#moss-comment-form')?.closest('details')?.setAttribute('open', ''));
        await page.locator(`${f.form} button[type=submit]`).click();
        const a = await answer(page, f.form);
        expect(a.focused).toBe(f.first);
        expect(a.invalid).toBe('true');
        expect(a.focusedInView).toBe(true);
        expect(a.reasonShown).toBe(true);
        expect(a.status).toMatch(f.missing);
        expect(a.statusLive).toBe(true);
        expect(a.noBubble).toBe(true);
        await page.locator(`${f.form} .moss-form__status`).scrollIntoViewIfNeeded();
        expect((await answer(page, f.form)).statusInView).toBe(true);
        expect(sent()).toBe(0);
        await page.screenshot({ path: `target/test-tmp/refused-submit-${f.path.replace(/\W+/g, '-')}-${width}.png` });
      });
    }

    test('a form a plugin draws after load is checked by moss before its own handler, not by the bubble', async ({ page }) => {
      const sent = await holdPosts(page);
      await page.goto(base + '/', { waitUntil: 'load' });
      await page.evaluate(() => {
        const host = document.createElement('div');
        host.innerHTML = `<form class="plugin" data-moss-check>
          <label data-field="mobile" for="p-mobile"><span data-field-name>Mobile</span><input id="p-mobile" name="mobile" type="tel" required><span class="moss-form__error" id="p-mobile-error" hidden></span></label>
          <button type="submit">Pay</button><p class="moss-form__status" aria-live="polite"></p>
          <div hidden><span data-copy="required">Fill this in.</span><span data-copy="left">Still to fill in:</span><span data-copy="sep">, </span></div></form>`;
        document.querySelector('main')!.prepend(host);
        (window as unknown as { ownHandler: number }).ownHandler = 0;
        host.querySelector('form')!.addEventListener('submit', (e) => {
          e.preventDefault();
          (window as unknown as { ownHandler: number }).ownHandler++;
        });
      });
      await page.locator('form.plugin button').click();
      const a = await answer(page, 'form.plugin');
      expect(a.focused).toBe('mobile');
      expect(a.reasonShown).toBe(true);
      expect(a.status).toBe('Still to fill in: Mobile');
      expect(a.noBubble).toBe(true);
      expect(await page.evaluate(() => (window as unknown as { ownHandler: number }).ownHandler)).toBe(0);
      expect(sent()).toBe(0);
    });
  });
}
