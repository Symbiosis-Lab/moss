/**
 * Locked-layout regression guard for the toast notification system.
 *
 * The update toast's two long action links (`.moss-toast-actions`, white-space:nowrap,
 * unshrinkable) must not share a flex row with the `flex:1` message, or they squeeze it
 * to min-content (one word per line).
 *
 * The layout is a locked 3-column grid (styles/shared/toast.css):
 *   icon | message (minmax(0,1fr)) | close       — row 1
 *        | actions (own row, flex-wrap)          — row 2
 *        | progress (col 2 → end)                — row 3
 * The message's width is pure track arithmetic — toast content width minus the
 * two fixed chrome columns — so NO sibling can compress it. That guarantee is a
 * CSS layout property jsdom can't see; this suite measures real geometry in
 * Chromium AND WebKit (moss ships on WKWebView) against the production
 * toast.css, across every element configuration and at launcher-narrow and
 * desktop-wide viewports.
 *
 * Harness: playwright/fixtures/toast-layout/live-css.html (exact toast-manager DOM)
 * Config:  playwright/toast-layout.config.ts
 * Run via: pnpm run test:toast-layout
 */
import { test, expect, type Page } from '../../support/browser-test';

const URL = '/playwright/fixtures/toast-layout/live-css.html';

// Launcher-narrow and desktop-wide. Every invariant must hold at both.
const VIEWPORTS = [
  { width: 360, height: 720 },
  { width: 1200, height: 800 },
];

const TOASTS = ['min', 'close', 'bug', 'primary', 'one-action', 'success', 'inline-copy', 'inline-link', 'cjk-progress', 'full'];

interface Box { x: number; y: number; width: number; height: number }
interface Metrics {
  toast: Box;
  contentLeft: number;   // toast padding-box left edge
  contentWidth: number;  // toast width minus horizontal padding + borders
  lineHeight: number;
  padTop: number;
  padBottom: number;
  scrollOverflow: boolean; // scrollWidth exceeded clientWidth
  message: Box;
  icon: Box | null;
  close: Box | null;
  actions: Box | null;
  actionItems: Box[];
  progress: Box | null;
  inlineCopy: Box | null;  // .moss-copy-btn INSIDE the message
  inlineLink: Box | null;  // .moss-toast-inline-link INSIDE the message
}

async function measure(page: Page, id: string): Promise<Metrics> {
  return page.evaluate((testId) => {
    const box = (el: Element | null) => {
      if (!el) return null;
      const r = (el as HTMLElement).getBoundingClientRect();
      return { x: r.x, y: r.y, width: r.width, height: r.height };
    };
    const toast = document.querySelector(`[data-test="${testId}"]`) as HTMLElement;
    const cs = getComputedStyle(toast);
    const msg = toast.querySelector('.moss-toast-message') as HTMLElement;
    const tb = box(toast)!;
    const padL = parseFloat(cs.paddingLeft);
    const padR = parseFloat(cs.paddingRight);
    const bL = parseFloat(cs.borderLeftWidth);
    const bR = parseFloat(cs.borderRightWidth);
    return {
      toast: tb,
      contentLeft: tb.x + bL + padL,
      contentWidth: tb.width - bL - bR - padL - padR,
      lineHeight: parseFloat(getComputedStyle(msg).lineHeight),
      padTop: parseFloat(cs.paddingTop),
      padBottom: parseFloat(cs.paddingBottom),
      scrollOverflow: toast.scrollWidth > toast.clientWidth + 1,
      message: box(msg)!,
      icon: box(toast.querySelector('.moss-toast-icon')),
      close: box(toast.querySelector('.moss-toast-close')),
      actions: box(toast.querySelector('.moss-toast-actions')),
      actionItems: Array.from(toast.querySelectorAll('.moss-toast-action')).map((a) => box(a)!),
      progress: box(toast.querySelector('.moss-toast-progress')),
      inlineCopy: box(toast.querySelector('.moss-toast-message .moss-copy-btn')),
      inlineLink: box(toast.querySelector('.moss-toast-message .moss-toast-inline-link')),
    };
  }, id);
}

const intersects = (a: Box, b: Box) =>
  a.x < b.x + b.width - 1 && b.x < a.x + a.width - 1 &&
  a.y < b.y + b.height - 1 && b.y < a.y + a.height - 1;

for (const vp of VIEWPORTS) {
  test.describe(`viewport ${vp.width}×${vp.height}`, () => {
    test.use({ viewport: vp });

    test.beforeEach(async ({ page }) => {
      await page.goto(URL);
      await page.waitForSelector('[data-test="full"] .moss-toast-progress');
    });

    test('message width is pure track arithmetic — no sibling can starve it', async ({ page }) => {
      for (const id of TOASTS) {
        const m = await measure(page, id);
        const chrome =
          (m.icon ? m.icon.width + 12 : 0) + (m.close ? m.close.width + 12 : 0);
        expect
          .soft(m.message.width, `[${id}] message must own (content − chrome) width`)
          .toBeGreaterThanOrEqual(m.contentWidth - chrome - 1);
      }
      expect(test.info().errors).toHaveLength(0);
    });

    test('nothing overflows or escapes its toast', async ({ page }) => {
      for (const id of TOASTS) {
        const m = await measure(page, id);
        expect.soft(m.scrollOverflow, `[${id}] scroll overflow`).toBe(false);
        expect.soft(m.toast.width, `[${id}] max-width cap`).toBeLessThanOrEqual(500.5);
        expect.soft(m.toast.width, `[${id}] viewport cap`).toBeLessThanOrEqual(vp.width - 38);
        for (const [name, b] of Object.entries({
          message: m.message, icon: m.icon, close: m.close,
          actions: m.actions, progress: m.progress,
        })) {
          if (!b) continue;
          expect.soft(b.x, `[${id}] ${name} left edge`).toBeGreaterThanOrEqual(m.toast.x - 0.5);
          expect.soft(b.x + b.width, `[${id}] ${name} right edge`)
            .toBeLessThanOrEqual(m.toast.x + m.toast.width + 0.5);
        }
      }
      expect(test.info().errors).toHaveLength(0);
    });

    test('actions sit strictly below the message, left-aligned to it', async ({ page }) => {
      for (const id of ['bug', 'primary', 'one-action', 'full']) {
        const m = await measure(page, id);
        expect.soft(m.actions, `[${id}] has actions`).not.toBeNull();
        if (!m.actions) continue;
        expect
          .soft(m.actions.y, `[${id}] actions below message`)
          .toBeGreaterThanOrEqual(m.message.y + m.message.height - 1);
        expect
          .soft(intersects(m.actions, m.message), `[${id}] actions∩message`)
          .toBe(false);
        expect.soft(Math.abs(m.actions.x - m.message.x), `[${id}] left alignment`)
          .toBeLessThanOrEqual(1);
      }
      expect(test.info().errors).toHaveLength(0);
    });

    test('adjacent actions are separated (same row: ≥15px gap; wrapped: stacked)', async ({ page }) => {
      // 'primary' is intentionally excluded: its filled button and muted link
      // have different heights, so align-items:center offsets their top-y by a
      // few px — the tight <2px same-row heuristic here would misread that as
      // "stacked". Horizontal separation is the 16px column-gap; the primary
      // pair's separation + no-overflow is covered by the other invariants.
      for (const id of ['bug', 'full']) {
        const m = await measure(page, id);
        const [a1, a2] = m.actionItems;
        expect.soft(a2, `[${id}] has two actions`).toBeTruthy();
        if (!a2) continue;
        const sameRow = Math.abs(a1.y - a2.y) < 2;
        if (sameRow) {
          expect.soft(a2.x - (a1.x + a1.width), `[${id}] inter-action gap`)
            .toBeGreaterThanOrEqual(15);
        } else {
          expect.soft(a2.y, `[${id}] wrapped action stacks below`)
            .toBeGreaterThanOrEqual(a1.y + a1.height + 3);
        }
      }
      expect(test.info().errors).toHaveLength(0);
    });

    test('an inline copy button rides on the message line, not a second row', async ({ page }) => {
      const m = await measure(page, 'inline-copy');
      expect.soft(m.inlineCopy, '[inline-copy] has an inline copy button').not.toBeNull();
      if (!m.inlineCopy) return;

      // The affordance the fix exists for: same line as the text. `actions`
      // would put it in row 2 — its absence is what keeps this to one line.
      expect.soft(m.actions, '[inline-copy] no actions row').toBeNull();
      const btnMid = m.inlineCopy.y + m.inlineCopy.height / 2;
      const firstLineMid = m.message.y + m.lineHeight / 2;
      expect.soft(Math.abs(btnMid - firstLineMid), '[inline-copy] button on the first line')
        .toBeLessThanOrEqual(3);

      // And the button didn't push the text onto a second line of its own.
      expect.soft(m.message.height, '[inline-copy] message is one line')
        .toBeLessThanOrEqual(m.lineHeight + 1);
      expect.soft(m.toast.height, '[inline-copy] card is one line tall')
        .toBeLessThanOrEqual(m.padTop + m.padBottom + m.lineHeight + 3);

      expect(test.info().errors).toHaveLength(0);
    });

    test('an inline link is part of the sentence, not an action row', async ({ page }) => {
      const m = await measure(page, 'inline-link');
      expect.soft(m.inlineLink, '[inline-link] has an inline link').not.toBeNull();
      if (!m.inlineLink) return;

      // It lives inside the message box — i.e. it flows with the text rather
      // than occupying a track of its own.
      expect.soft(m.inlineLink.y, '[inline-link] inside the message, top')
        .toBeGreaterThanOrEqual(m.message.y - 1);
      expect.soft(m.inlineLink.y + m.inlineLink.height, '[inline-link] inside the message, bottom')
        .toBeLessThanOrEqual(m.message.y + m.message.height + 1);

      // `white-space: nowrap`: the host itself must never break across lines,
      // even though the SENTENCE may wrap on a narrow shelf.
      expect.soft(m.inlineLink.height, '[inline-link] label is unbroken')
        .toBeLessThanOrEqual(m.lineHeight + 1);

      // The link ends the sentence, so it sits on the sentence's LAST line —
      // which is the first line only when the message fits one. Stating it this
      // way keeps the assertion live at every viewport: on the 360px shelf the
      // sentence wraps, and a first-line-only check would silently pass by
      // never running.
      const linkMid = m.inlineLink.y + m.inlineLink.height / 2;
      const lastLineMid = m.message.y + m.message.height - m.lineHeight / 2;
      expect.soft(Math.abs(linkMid - lastLineMid), '[inline-link] link on the last line')
        .toBeLessThanOrEqual(3);

      expect(test.info().errors).toHaveLength(0);
    });

    test('close button hugs the first text line and never collides', async ({ page }) => {
      for (const id of ['close', 'bug', 'success', 'inline-copy', 'inline-link', 'cjk-progress', 'full']) {
        const m = await measure(page, id);
        if (!m.close) continue;
        const closeMid = m.close.y + m.close.height / 2;
        const firstLineMid = m.message.y + m.lineHeight / 2;
        expect.soft(Math.abs(closeMid - firstLineMid), `[${id}] close on first line`)
          .toBeLessThanOrEqual(3);
        if (m.actions) {
          expect.soft(intersects(m.close, m.actions), `[${id}] close∩actions`).toBe(false);
        }
      }
      expect(test.info().errors).toHaveLength(0);
    });

    test('progress bar spans the body row below everything else', async ({ page }) => {
      for (const id of ['cjk-progress', 'full']) {
        const m = await measure(page, id);
        expect.soft(m.progress, `[${id}] has progress`).not.toBeNull();
        if (!m.progress) continue;
        const above = m.actions ?? m.message;
        expect.soft(m.progress.y, `[${id}] progress below content`)
          .toBeGreaterThanOrEqual(above.y + above.height - 1);
        const expected =
          m.contentWidth - (m.icon ? m.icon.width + 12 : 0);
        expect.soft(Math.abs(m.progress.width - expected), `[${id}] progress spans body`)
          .toBeLessThanOrEqual(1);
      }
      expect(test.info().errors).toHaveLength(0);
    });

    test('minimal toast has zero phantom space (gap-0/margins contract)', async ({ page }) => {
      const m = await measure(page, 'min');
      expect(
        Math.abs(m.toast.height - (m.message.height + m.padTop + m.padBottom + 2 /* borders */))
      ).toBeLessThanOrEqual(2);
    });

    test('a long regression message wraps as prose, never a word column', async ({ page }) => {
      const bug = await measure(page, 'bug');
      // At desktop width the message fits ≤2 lines; even launcher-narrow it
      // must stay ≤4 (the broken layout produced 9). CJK likewise wraps as
      // full lines, not a 1-char column.
      const maxLines = vp.width >= 500 ? 2 : 4;
      expect(bug.message.height).toBeLessThanOrEqual(maxLines * bug.lineHeight + 2);
      const cjk = await measure(page, 'cjk-progress');
      expect(cjk.message.width).toBeGreaterThanOrEqual(0.8 * (cjk.contentWidth - (cjk.close ? cjk.close.width + 12 : 0)));
    });

    test('stacked toasts never intersect', async ({ page }) => {
      const boxes: Box[] = [];
      for (const id of TOASTS) boxes.push((await measure(page, id)).toast);
      for (let i = 1; i < boxes.length; i++) {
        expect.soft(intersects(boxes[i - 1], boxes[i]), `${TOASTS[i - 1]}∩${TOASTS[i]}`).toBe(false);
      }
      expect(test.info().errors).toHaveLength(0);
    });
  });
}
