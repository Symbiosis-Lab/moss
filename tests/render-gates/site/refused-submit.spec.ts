// Every kind of moss form, pressed with nothing filled in, says why in a
// browser: the first field to fix takes focus and is marked, its reason is
// tied to it and visible, the form's live status line names what is missing,
// and nothing is sent. A form a plugin draws after the page loads gets the
// same answer instead of the browser's bubble.
import { test, expect, type Page } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';

const base = `http://localhost:${gatePort('refused-submit')}`;
const subscribeOnly = `http://localhost:${gatePort('refused-submit-subscribe-only')}`;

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
    // Entering the email field begins the bot check, which posts from its own frame. Never load the service's.
    if (new URL(route.request().url()).pathname.endsWith('/captcha/watch/')) return route.abort();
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

    for (const { where, scope, theme, scheme } of [
      { where: 'the page', scope: 'main' },
      { where: 'the footer', scope: 'footer.container' },
      { where: 'the footer in the dark', scope: 'footer.container', scheme: 'dark' as const },
      { where: 'a footer with a pale ink', scope: 'footer.container', theme: ':root { --moss-color-muted: #7a7570; --moss-color-bg: #f8f5f0 }' },
      { where: 'a dark footer with its own ink', scope: 'footer.container', theme: ':root { --moss-error: color-mix(in srgb, #c85450 90%, white) } footer.container { background: #060b26; color: #e8ebf5 } footer.container p { color: #a9b0cc }' },
    ]) {
      test(`a site with only a subscribe form draws its refusal in ${where}, and nothing before it`, async ({ page }) => {
        await holdPosts(page);
        await page.emulateMedia({ colorScheme: scheme ?? 'light' });
        await page.goto(subscribeOnly + '/', { waitUntil: 'load' });
        await expect(page.locator('html')).toHaveAttribute('data-theme', scheme ?? 'light');
        if (theme) await page.addStyleTag({ content: theme });
        const form = page.locator(`${scope} form.moss-subscribe-form[data-position="inline"]`);
        const button = form.locator('button[type=submit]');
        const status = form.locator('.moss-form__status');
        const size = () => form.evaluate((f) => [f.getBoundingClientRect().width, f.getBoundingClientRect().height]);
        const atRest = await size();
        // The button ends where its form does, and a footer's where the footer does.
        const short = await button.evaluate((b, footer) => {
          const right = (el: Element) => el.getBoundingClientRect().right;
          const box = footer ? b.closest('footer')! : b.closest('form')!;
          return right(box) - parseFloat(getComputedStyle(box).paddingInlineEnd) - right(b);
        }, scope !== 'main');
        expect(Math.abs(short)).toBeLessThan(1);
        await status.evaluate((el) => el.style.setProperty('display', 'none', 'important'));
        expect(await size()).toEqual(atRest);
        await status.evaluate((el) => el.style.removeProperty('display'));

        await button.click();
        await expect(status).toHaveText(/Email address/);
        // Focus has an edge colour of its own, so the refusal's is read once focus has left.
        const input = form.locator('.moss-input');
        await input.blur();
        await expect(input).toHaveCSS('border-block-end-color', await form.evaluate((f) => {
          const probe = f.appendChild(document.createElement('i'));
          probe.style.color = 'var(--moss-error, #c85450)';
          const color = getComputedStyle(probe).color;
          probe.remove();
          return color;
        }));
        const drawn = await status.evaluate((el) => {
          const cs = getComputedStyle(el);
          const rgba = (color: string) => {
            const ink = document.createElement('canvas').getContext('2d')!;
            ink.fillStyle = color;
            ink.fillRect(0, 0, 1, 1);
            return [...ink.getImageData(0, 0, 1, 1).data];
          };
          const luminance = (color: number[]) => {
            const [r, g, b] = color.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
            return 0.2126 * r + 0.7152 * g + 0.0722 * b;
          };
          let ground = [255, 255, 255, 255];
          for (let at: Element | null = el; at; at = at.parentElement) {
            const c = rgba(getComputedStyle(at).backgroundColor);
            if (c[3]) { ground = c; break; }
          }
          const [r, g, b] = rgba(cs.color);
          const [dark, light] = [luminance([r, g, b]), luminance(ground)].sort((x, y) => x - y);
          return {
            margin: cs.marginBlock,
            red: r - Math.max(g, b) > 40,
            linkSame: getComputedStyle(el.querySelector('a')!).color === cs.color,
            contrast: (light + 0.05) / (dark + 0.05),
          };
        });
        expect(drawn).toEqual({ margin: '0px', red: true, linkSame: true, contrast: expect.any(Number) });
        expect(drawn.contrast).toBeGreaterThanOrEqual(4.5);
      });
    }
    // The bar is a site's own on a wide window; on a phone it is as tall as the keyboard that focus opens, with its tool row.
    const bar = width === 390 ? 360 : 72;
    test('a form at the bottom of the window shows its reason, above a bar fixed there', async ({ page }) => {
      const sent = await holdPosts(page);
      await page.goto(base + '/one-line/', { waitUntil: 'load' });
      const form = 'form.moss-subscribe-form[data-position="inline"]';
      await page.evaluate(([sel, bar]) => {
        document.body.insertAdjacentHTML('beforeend', `<div style="height:2000px"></div><div id="bar" style="position:fixed;inset:auto 0 0;height:${bar}px;z-index:99;background:#fff"></div>`);
        const el = document.querySelector<HTMLElement>(sel)!;
        scrollTo(0, 0);
        el.style.marginTop = `${innerHeight - bar - el.getBoundingClientRect().bottom}px`;
      }, [form, bar] as const);
      await page.locator(`${form} button[type=submit]`).click();
      expect((await answer(page, form)).focusedInView).toBe(true);
      expect(await page.evaluate((sel) => {
        const reason = document.querySelector(`${sel} .moss-form__status`)!.getBoundingClientRect();
        return reason.height > 0 && reason.bottom <= document.querySelector('#bar')!.getBoundingClientRect().top;
      }, form)).toBe(true);
      expect(sent()).toBe(0);
    });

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

test('a failed sign-up leaves the button\'s word in the site\'s own colour', async ({ page }) => {
  await holdPosts(page);
  await page.goto(`${base}/one-line/`);
  // A theme's own fill, on which moss's error red could not be read.
  await page.addStyleTag({ content: '.moss-btn { background: rgb(178, 34, 34); color: rgb(255, 248, 238); }' });
  const form = page.locator('form.moss-subscribe-form[data-position="inline"]').first();
  const label = form.locator('.moss-btn__label');
  const colour = () => label.evaluate((el) => getComputedStyle(el).color);
  await expect.poll(colour).toBe('rgb(255, 248, 238)');
  await form.locator('input[name="email"]').fill('reader@example.com');
  await form.locator('button[type="submit"]').click();
  await expect(form).toHaveAttribute('data-state', 'error');
  await page.waitForTimeout(600); // past the button's colour transition
  expect(await colour()).toBe('rgb(255, 248, 238)');
});
