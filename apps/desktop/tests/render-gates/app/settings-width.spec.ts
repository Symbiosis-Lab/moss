import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect, type Page } from '../../support/browser-test';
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
  request_forms: [],
  email_list_forms: [{ scope: 'en', pages: ['en/subscribe-to-the-newsletter.md'], responses: 46, notSent: 2, questions: null, sentTo: null }],
  get_domain_status: { domain: null, dns_configured: false, deploy_method: 'moss', site_id: 'gate', dns_target: null },
};

/** What reaches past the page's edge, and what is cut inside its own box. */
async function misfits(page: Page): Promise<{ past: string[]; cut: string[] }> {
  const past = await page.locator('.moss-settings-content').evaluate((el) => {
    const edge = el.getBoundingClientRect().right - parseFloat(getComputedStyle(el).paddingRight);
    return [...el.querySelectorAll<HTMLElement>('*')]
      .filter((c) => c.checkVisibility({ visibilityProperty: true }) && c.getBoundingClientRect().right > edge + 1)
      .map((c) => `${c.tagName.toLowerCase()}.${c.className} +${Math.round(c.getBoundingClientRect().right - edge)}`);
  });
  const cut = await page.locator('.moss-modal--settings').evaluate((el) =>
    [...el.querySelectorAll<HTMLElement>('*')]
      .filter((c) => c.clientWidth > 1 && c.checkVisibility({ visibilityProperty: true }) && getComputedStyle(c).overflowX !== 'visible' && c.scrollWidth > c.clientWidth + 1)
      .map((c) => `${c.tagName.toLowerCase()}.${c.className} cut by ${c.scrollWidth - c.clientWidth}: ${c.textContent?.trim().slice(0, 40)}`));
  return { past, cut };
}

// Beside the editor, the last two stand on either side of the step where the rail leaves the page's side.
const editor = (band: number) => ({ window: band + 390, inset: 390 });
// A sign-in page opens at the window over 1 + φ, never under 390.
const signIn = (window: number) => ({ window, panel: Math.max(390, Math.round(window / 2.618)) });
const LAYOUTS = [
  ['the narrowest preview', editor(390)], ['the default split', editor(532)], ['a wider split', editor(701)],
  ['the widest band with the rail above', editor(920)], ['the narrowest with it beside', editor(921)],
  ['the smallest window beside a sign-in page', signIn(640)], ['a window just past the step beside a sign-in page', signIn(922)],
  ['a 1280 window beside a sign-in page', signIn(1280)],
] as const;
for (const [region, { window, ...layout }] of LAYOUTS)
  for (const locale of LOCALES)
    for (const section of SECTIONS)
      test(`${section} in ${locale} fits the modal at ${region}`, async ({ page }, info) => {
        await page.setViewportSize({ width: window, height: 760 });
        await openSettings(page, section, { locale, ...layout, answers });
        const content = page.locator('.moss-settings-content');
        await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
        if (process.env.SETTINGS_SHOTS) {
          mkdirSync(process.env.SETTINGS_SHOTS, { recursive: true });
          await page.screenshot({ path: join(process.env.SETTINGS_SHOTS, `${info.project.name}-${window}-${section}-${locale}.png`) });
        }
        const { past, cut } = await misfits(page);
        expect(cut).toEqual([]);
        expect(await content.evaluate((el) => el.childElementCount)).toBeGreaterThan(0);
        expect(past).toEqual([]);
      });

// The modal's own width decides where the rail stands and how wide the page's margins are. With no panel
// those steps fall where they always have, at 920 and 480 windows; a sign-in page narrows the modal past them.
const STEPS = [
  ['a 920 window', { window: 920 }, 'above', 32], ['a 921 window', { window: 921 }, 'beside', 32],
  ['a 480 window', { window: 480 }, 'above', 16], ['a 481 window', { window: 481 }, 'above', 32],
  ['a 922 window beside a sign-in page', signIn(922), 'above', 32],
] as const;
for (const [region, { window, ...layout }, rail, margin] of STEPS)
  test(`the rail stands ${rail} the page, with ${margin}px margins, at ${region}`, async ({ page }) => {
    await page.setViewportSize({ width: window, height: 760 });
    await openSettings(page, 'deployment', { locale: 'en', ...layout, answers });
    await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
    const railBox = (await page.locator('.moss-settings-rail').boundingBox())!;
    const pageBox = (await page.locator('.moss-settings-content').boundingBox())!;
    expect(railBox.y + railBox.height <= pageBox.y + 1 ? 'above' : 'beside').toBe(rail);
    await expect(page.locator('.moss-settings-content')).toHaveCSS('padding-left', `${margin}px`);
  });

// Beside a sign-in page the dialog keeps the divider's grab zone clear on the seam side, even where the band is
// too narrow for any margin, and never reaches past the window's far edge.
for (const [region, { window, panel }] of [['the smallest window', signIn(640)], ['a window past the step', signIn(922)], ['a 1280 window', signIn(1280)]] as const)
  test(`Settings keep the divider's grab zone clear and stay inside the window at ${region}`, async ({ page }) => {
    await page.setViewportSize({ width: window, height: 760 });
    await openSettings(page, 'deployment', { locale: 'en', panel, answers });
    await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
    const grab = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--moss-divider-width')));
    const box = (await page.locator('.moss-modal--settings').boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(panel + grab - 0.5);
    expect(box.x + box.width).toBeLessThanOrEqual(window + 0.5);
  });

const DOMAIN = 'example.com';
const records = [
  { record_type: 'A', name: '@', value: '203.0.113.24', ttl: null },
  { record_type: 'CNAME', name: 'www', value: 'sites.mosspub.com', ttl: null },
  { record_type: 'CNAME', name: '_acme-challenge.www', value: 'a7f3c9e1b2.dcv.cloudflare.com', ttl: null },
];
const domainAnswers = (found: boolean) => ({
  ...answers,
  get_domain_status: { domain: DOMAIN, dns_configured: found, dns_configured_at: '2026-12-03T07:00:00Z', deploy_method: 'moss', site_id: 'gate', dns_target: null },
  probe_domain: {
    host: DOMAIN, checked_at: Math.floor(Date.now() / 1000) - 30,
    records: records.map(({ ttl: _, ...expected }) => ({ status: found ? 'found' : 'missing', expected })),
    https: found ? { kind: 'answered', status: 200 } : { kind: 'silent', reason: 'connection refused' },
  },
  get_domain_cdn: { cdn_status: found ? 'disabled' : 'pending_dcv', managed: false, records },
  get_domain_setup_link: found ? null : 'https://dash.cloudflare.com/apply?domain=example.com',
  link_custom_domain: { acceleration_failed: true },
});

for (const [state, found] of [['the records to add', false], ['a refused acceleration', true]] as const)
  test(`the domain panel in de fits the narrowest preview with ${state}`, async ({ page }, info) => {
    await page.setViewportSize({ width: 780, height: 760 });
    await openSettings(page, 'deployment', { locale: 'de', inset: 390, answers: domainAnswers(found) });
    await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
    if (found) {
      await page.locator('[data-domain-action="quiet"]').click();
      await expect(page.locator('.moss-domain-quiet .moss-caption-warn')).toBeVisible();
    } else {
      await expect(page.locator('.moss-domain-dns-row')).toHaveCount(3);
      await expect(page.locator('[data-domain-action="auto-setup"]')).toBeVisible();
    }
    if (process.env.SETTINGS_SHOTS) {
      mkdirSync(process.env.SETTINGS_SHOTS, { recursive: true });
      await page.locator('[data-field="domain"]').screenshot({ path: join(process.env.SETTINGS_SHOTS, `${info.project.name}-domain-${found ? 'refused' : 'records'}-de.png`) });
    }
    expect(await misfits(page)).toEqual({ past: [], cut: [] });
    if (found) expect(await textUnderNext(page, '[data-domain-region="quiet"]')).toEqual([]);
  });

// The text of `selector` ends inside its own box and above the next box drawn after it.
async function textUnderNext(page: Page, selector: string): Promise<string[]> {
  return page.locator(selector).evaluate((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    const textBottom = Math.max(...[...range.getClientRects()].map((r) => r.bottom));
    const own = el.getBoundingClientRect();
    const walker = document.createTreeWalker(document.querySelector('.moss-settings-content')!, NodeFilter.SHOW_ELEMENT);
    walker.currentNode = el;
    let next: Element | null = null;
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const e = n as HTMLElement;
      if (el.contains(e) || !e.checkVisibility({ visibilityProperty: true })) continue;
      const r = e.getBoundingClientRect();
      if (r.height > 0 && r.width > 0) { next = e; break; }
    }
    const out: string[] = [];
    if (textBottom > own.bottom + 1) out.push(`text ends ${Math.round(textBottom - own.bottom)}px below its box`);
    if (next && textBottom > next.getBoundingClientRect().top + 1)
      out.push(`text runs ${Math.round(textBottom - next.getBoundingClientRect().top)}px under ${next.tagName.toLowerCase()}.${next.className}`);
    return out;
  });
}
