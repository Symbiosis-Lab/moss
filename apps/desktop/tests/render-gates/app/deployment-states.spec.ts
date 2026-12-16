import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect } from '../../support/browser-test';
import { openSettings } from './harness/stable-layout-page';

/**
 * The Publishing page in each state a site can be in. The built-in host is named moss hosting, and the time a
 * site last updated follows its state word ("Live · Updated 3 days ago"). `SETTINGS_SHOTS=<dir>` writes a
 * picture of each.
 */
const DAY = 864e5;
const ago = (ms: number) => new Date(Date.now() - ms).toISOString();
const mossHosting = { targets: [{ id: 'moss', name: 'moss hosting' }], current: 'moss' };
const record = { record_type: 'A', name: '@', value: '192.0.2.1', ttl: null };
const live = (deployed_at: string | null) => ({
  // No domain setup running: the harness's default is a failed one.
  deployment_setup_get_snapshot: null,
  get_identity: { pubkey: 'p', email: 'mira@mail.example' },
  get_deploy_targets: mossHosting,
  get_deployment_status: { has_deployment: true, url: 'https://a-sitename.mosspub.page', deployed_at, dns_target: null },
  get_domain_status: {
    domain: 'example.com', dns_configured: true, dns_configured_at: '2026-11-01T00:00:00Z', deploy_method: 'moss',
    site_id: 'gate', dns_target: { records: [record] }, cdn_status: 'active',
  },
  probe_domain: { host: 'example.com', checked_at: 1, https: { kind: 'answered', status: 200 }, records: [{ status: 'found', expected: record }] },
  get_domain_status_for_host: { dns_ok: true, cert_ok: true, last_checked: 0, first_configured_at: Math.floor(Date.now() / 1000) - 40 * 86400 },
});
const noDomain = (deployed_at: string | null) => ({
  ...live(deployed_at),
  get_domain_status: { domain: null, dns_configured: false, deploy_method: 'moss', site_id: 'gate', dns_target: null },
});
const pending = () => ({
  ...live(ago(3 * DAY)),
  probe_domain: {
    host: 'example.com', checked_at: Math.floor(Date.now() / 1000) - 30, https: { kind: 'silent', reason: 'connection refused' },
    records: [{ status: 'missing', expected: record }],
  },
  get_domain_status: { domain: 'example.com', deploy_method: 'moss', site_id: 'gate', dns_target: { records: [record] } },
  get_domain_status_for_host: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: Math.floor(Date.now() / 1000) - 3600 },
});

type State = {
  answers: Record<string, unknown>;
  locale?: string;
  publish?: { isDeploying: boolean; status?: string };
  host?: string;
  /** The state word and what follows it, in English. */
  text?: string;
  /** The caption under the domain, in English, when there is no state word. */
  caption?: string;
};
const STATES: Array<[string, State]> = [
  ['live-3-days', { answers: live(ago(3 * DAY)), text: 'Live· Updated 3 days ago' }],
  ['never-published', { answers: { ...noDomain(null), get_deployment_status: { has_deployment: false, url: null, deployed_at: null } } }],
  ['publishing-now', { answers: live(ago(3 * DAY)), publish: { isDeploying: true } }],
  ['just-published', { answers: live(ago(10_000)), text: 'Live· Updated just now' }],
  ['publish-failed-older-live', { answers: live(ago(3 * DAY)), publish: { isDeploying: false, status: 'error' } }],
  ['domain-waiting-for-dns', { answers: pending() }],
  ['no-custom-domain', { answers: noDomain(ago(3 * DAY)), caption: 'a-sitename.mosspub.page · Updated 3 days ago' }],
  ['other-host', {
    answers: { ...noDomain(ago(3 * DAY)), get_deploy_targets: { targets: [mossHosting.targets[0], { id: 'github', name: 'GitHub Pages' }], current: 'github' } },
    host: 'GitHub Pages',
  }],
  ['time-unknown', { answers: live(null), text: 'Live' }],
  ['minutes', { answers: live(ago(20 * 60_000)), text: 'Live· Updated 20 minutes ago' }],
  ['hours', { answers: live(ago(12 * 3600_000)), text: 'Live· Updated 12 hours ago' }],
  ['weeks', { answers: live(ago(45 * DAY)) }],
  ['de', { answers: live(ago(3 * DAY)), locale: 'de' }],
  ['zh-hans', { answers: live(ago(3 * DAY)), locale: 'zh-hans' }],
  ['zh-hant', { answers: live(ago(3 * DAY)), locale: 'zh-hant' }],
  ['de-no-domain', { answers: noDomain(ago(3 * DAY)), locale: 'de' }],
  ['zh-hans-no-domain', { answers: noDomain(ago(3 * DAY)), locale: 'zh-hans' }],
];
// Beside the editor: the default split, and the narrowest preview for the owner's case.
const LAYOUTS = [['default', 532], ['narrowest', 390]] as const;

for (const [name, state] of STATES)
  for (const [layout, band] of LAYOUTS) {
    if (layout === 'narrowest' && !['live-3-days', 'no-custom-domain', 'de', 'publish-failed-older-live'].includes(name)) continue;
    test(`Publishing shows ${name} at the ${layout} split`, async ({ page }, info) => {
      // A state with no words of its own to check runs only to be pictured.
      test.skip(!(state.text ?? state.caption ?? state.host) && !process.env.SETTINGS_SHOTS);
      await page.setViewportSize({ width: band + 390, height: 760 });
      await openSettings(page, 'deployment', { locale: state.locale ?? 'en', inset: 390, answers: state.answers });
      if (state.publish)
        await page.evaluate((event) => (window as any).layoutGate.reportPublishProgress(event), state.publish);
      await expect(page.locator('.moss-modal--settings')).toHaveCSS('opacity', '1');
      await expect(page.locator('[data-field="host"] [data-action="host-trigger"] span').first()).toHaveText(state.host ?? 'moss hosting');
      const domain = page.locator('[data-field="domain"]');
      if (state.text) await expect(domain.locator('.moss-domain-state')).toHaveText(state.text);
      if (state.caption) await expect(domain.locator('.moss-field-caption').first()).toHaveText(state.caption);
      if (process.env.SETTINGS_SHOTS) {
        mkdirSync(process.env.SETTINGS_SHOTS, { recursive: true });
        await page.screenshot({ path: join(process.env.SETTINGS_SHOTS, `${info.project.name}-${layout}-${name}.png`) });
      }
    });
  }
