/**
 * Site Search Step Definitions
 *
 * Browser-level gate for the search palette against the search-site fixture
 * (Chinese content, nested path). Covers two bugs:
 * Pagefind result URLs must not be prefixed with /_moss/, and jieba
 * segmentation spaces must not leak into displayed titles/excerpts.
 */

import { Given, When, Then } from '@wdio/cucumber-framework';
import * as path from 'path';
import { fileURLToPath } from 'url';
import { inPreviewFrame, showInPreview } from '../helpers/preview-switch';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const SEARCH_SITE = path.resolve(__dirname, '../../fixtures/search-site/input');

// A single space between two Han characters is the segmentation artifact the
// client's joinSegmentedHan removes. The fixture text is pure Chinese with
// fullwidth punctuation, so any surviving Han-space-Han pair is a regression.
const HAN_SPACE_HAN = /[㐀-䶿一-鿿] [㐀-䶿一-鿿]/u;

Given('the search fixture site is open in the preview', async function () {
  // The fixture homepage is 搜尋測試站; wait until the iframe serves it.
  await showInPreview(SEARCH_SITE, '搜尋測試站');

  // The index is built by a background worker after the blocking phase, so
  // the nav button can exist before the bundle does. Wait for the bundle —
  // opening the palette earlier would exercise the retry path, not search.
  await browser.waitUntil(
    async () =>
      inPreviewFrame(() =>
        browser.execute(async () => {
          try {
            const res = await fetch('/_moss/pagefind/pagefind.js', { method: 'HEAD' });
            return res.ok;
          } catch {
            return false;
          }
        })
      ).catch(() => false),
    {
      // 45s, not 60: the whole Given step must finish inside cucumber's 120s
      // step timeout (3 × 20s dispatch waits + this) or its diagnostic
      // messages are swallowed by a generic step-timeout error.
      timeout: 45000,
      timeoutMsg: 'Search index bundle never appeared at /_moss/pagefind/',
    }
  );
  console.log('[Search] Fixture site loaded and index bundle is live');
});

When('I open the site search palette', async function () {
  await inPreviewFrame(async () => {
    const trigger = await browser.$('.nav-search-btn');
    await trigger.waitForExist({ timeout: 10000 });
    // Synthetic click: wdio's clickability middleware (elementFromPoint) is
    // unreliable inside the preview iframe under WebKitWebDriver; the palette
    // opens via a delegated document-level click handler, which this reaches.
    await browser.execute(() => {
      document.querySelector<HTMLElement>('.nav-search-btn')?.click();
    });
    const input = await browser.$('#moss-search .moss-search__input');
    await input.waitForDisplayed({ timeout: 10000 });
  });
});

When('I search the site for {string}', async function (query: string) {
  // Set the value via JS and dispatch a real input event: WebDriver key
  // input of CJK text is unreliable on WebKitGTK, and the palette listens
  // for 'input' (IME composition gating only suppresses mid-composition).
  await inPreviewFrame(async () => {
    await browser.execute((q: string) => {
      const input = document.querySelector<HTMLInputElement>(
        '#moss-search .moss-search__input'
      );
      if (!input) throw new Error('search input not found');
      input.value = q;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }, query);

    await browser.waitUntil(
      async () =>
        browser.execute(
          () => document.querySelectorAll('#moss-search .moss-search__link').length > 0
        ),
      {
        timeout: 30000,
        timeoutMsg: `No search results appeared for "${query}"`,
      }
    );
  });
});

Then(
  'every search result links to a site page, not under {string}',
  async function (forbiddenPrefix: string) {
    const hrefs = await inPreviewFrame(() =>
      browser.execute(() =>
        Array.from(
          document.querySelectorAll<HTMLAnchorElement>('#moss-search .moss-search__link')
        ).map((a) => a.getAttribute('href') || '')
      )
    );
    if (hrefs.length === 0) throw new Error('No search results to check');
    for (const href of hrefs) {
      if (!href.startsWith('/')) {
        throw new Error(`Result href is not site-absolute: ${href}`);
      }
      if (href.startsWith(forbiddenPrefix)) {
        throw new Error(`Result href points into the bundle mount: ${href}`);
      }
    }
    console.log(`[Search] ${hrefs.length} result href(s) OK: ${hrefs.join(', ')}`);
  }
);

Then(
  'no search result text contains segmentation spaces between Han characters',
  async function () {
    const texts = await inPreviewFrame(() =>
      browser.execute(() =>
        Array.from(
          document.querySelectorAll<HTMLElement>(
            '#moss-search .moss-search__title, #moss-search .moss-search__excerpt'
          )
        ).map((el) => el.textContent || '')
      )
    );
    if (texts.length === 0) throw new Error('No result text to check');
    for (const text of texts) {
      if (HAN_SPACE_HAN.test(text)) {
        throw new Error(`Segmentation space leaked into result text: "${text}"`);
      }
    }
    console.log(`[Search] ${texts.length} result text block(s) free of Han-Han spaces`);
  }
);

When('I follow the search result for the memo page', async function () {
  await inPreviewFrame(async () => {
    // href$="/memo/": results also include the low-tide FOLDER page, which a
    // looser [href*="low-tide"] would match first and land one level up.
    const link = await browser.$('#moss-search .moss-search__link[href$="/memo/"]');
    await link.waitForExist({ timeout: 10000 });
    // Synthetic click for the same middleware reason as the palette trigger.
    await browser.execute(() => {
      document
        .querySelector<HTMLAnchorElement>('#moss-search .moss-search__link[href$="/memo/"]')
        ?.click();
    });
  });
});

Then('the preview shows the memo page', async function () {
  await browser.waitUntil(
    async () =>
      inPreviewFrame(() =>
        browser.execute(
          () =>
            window.location.pathname.includes('/collections/comics/low-tide/memo') &&
            (document.body?.textContent?.includes('退潮之後的備忘') ?? false)
        )
      ).catch(() => false),
    {
      timeout: 30000,
      timeoutMsg: 'Clicking the search result did not land on the memo page',
    }
  );
  console.log('[Search] Click-through landed on the memo page');
});
