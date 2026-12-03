import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect } from '@playwright/test';
import { openSettings } from './harness/stable-layout-page';

/**
 * Settings beside the open editor: the window is wide but the modal is not, so
 * nothing on any page may reach past the page's own edge or be cut inside its own box. `SETTINGS_SHOTS=<dir>`
 * writes a picture of each.
 */
const SECTIONS = ['deployment', 'services', 'ai', 'analytics', 'email', 'forms', 'channel-accounts', 'booking'];
const LOCALES = ['en', 'de', 'zh-hant'];
// A signed-in seta site with a long account address and a long site address.
const answers = {
  get_deployment_status: { has_deployment: true, url: 'https://a-long-sitename.mosspub.page', deployed_at: '2026-12-03T07:00:00Z' },
  get_site_header: 'brand',
  get_identity: { pubkey: 'p', email: 'mira.vale.newsletters@mail.example' },
  read_analytics_visits: Array.from({ length: 20 }, (_, i) => ({ date: new Date(Date.now() - i * 864e5).toLocaleDateString('sv'), path: `/a-page-with-a-long-address-${i}/`, visits: 10 + i })),
  email_list_forms: [{ scope: 'en', pages: ['en/subscribe-to-the-newsletter.md'], responses: 46, notSent: 2, questions: null, sentTo: null }],
  get_domain_status: { domain: null, dns_configured: false, deploy_method: 'moss', site_id: 'gate', dns_target: null },
};

// The last two stand on either side of the step where the rail leaves the page's side.
for (const [region, band] of [['the narrowest preview', 390], ['the default split', 532], ['a wider split', 701], ['the widest band with the rail above', 920], ['the narrowest with it beside', 921]] as const)
  for (const locale of LOCALES)
    for (const section of SECTIONS)
      test(`${section} in ${locale} fits the modal at ${region}`, async ({ page }, info) => {
        await page.setViewportSize({ width: band + 390, height: 760 });
        await openSettings(page, section, { locale, inset: 390, answers });
        const content = page.locator('.moss-settings-content');
        await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
        if (process.env.SETTINGS_SHOTS) {
          mkdirSync(process.env.SETTINGS_SHOTS, { recursive: true });
          await page.screenshot({ path: join(process.env.SETTINGS_SHOTS, `${info.project.name}-${band}-${section}-${locale}.png`) });
        }
        const past = await content.evaluate((el) => {
          const edge = el.getBoundingClientRect().right - parseFloat(getComputedStyle(el).paddingRight);
          return [...el.querySelectorAll<HTMLElement>('*')]
            .filter((c) => c.checkVisibility({ visibilityProperty: true }) && c.getBoundingClientRect().right > edge + 1)
            .map((c) => `${c.tagName.toLowerCase()}.${c.className} +${Math.round(c.getBoundingClientRect().right - edge)}`);
        });
        const cut = await page.locator('.moss-modal--settings').evaluate((el) =>
          [...el.querySelectorAll<HTMLElement>('*')]
            .filter((c) => c.clientWidth > 1 && c.checkVisibility({ visibilityProperty: true }) && getComputedStyle(c).overflowX !== 'visible' && c.scrollWidth > c.clientWidth + 1)
            .map((c) => `${c.tagName.toLowerCase()}.${c.className} cut by ${c.scrollWidth - c.clientWidth}: ${c.textContent?.trim().slice(0, 40)}`));
        expect(cut).toEqual([]);
        expect(await content.evaluate((el) => el.childElementCount)).toBeGreaterThan(0);
        expect(past).toEqual([]);
      });
