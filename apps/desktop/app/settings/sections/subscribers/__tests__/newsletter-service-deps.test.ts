import { describe, it, expect } from 'vitest';
import type { NewsletterCommands } from '../../../../platform/newsletter';
import { newsletterServiceDeps } from '../newsletter-service-deps';

const key = { kind: 'key', env: 'MAILER_KEY', url: 'https://mailer.example/keys', prefix: 'mk_', length: 12 } as const;
const newsletter = { steps: ['Paste it here'], webhooks_url: null, senders_url: null };
const config = (plugin_id: string, account: unknown, provider: unknown[]) => ({ plugin_id, plugin_name: plugin_id, account, provider, translations: {} });
const part = (body: object) => ({ part: 'newsletter', addresses: [], ...body });

function deps(configs: unknown[]) {
  const commands = { getInstalledPluginConfigs: async () => ({ status: 'ok', data: configs }) } as unknown as NewsletterCommands;
  return newsletterServiceDeps(commands, '/site', { onAttention: () => {}, moreServices: () => {} });
}

describe('newsletterServiceDeps.plugins', () => {
  it("offers a plugin that provides the newsletter, with its one key and the part's own body", async () => {
    const plugins = await deps([
      config('mailer', key, [part({ needs: 'Admin', newsletter }), { part: 'host', addresses: [] }]),
      config('theme', null, []),
    ]).plugins();
    expect(plugins).toEqual([{ id: 'mailer', name: 'mailer', key, needs: 'Admin', newsletter, translations: {} }]);
  });

  it('offers no plugin whose account is not a key, or whose part has no need or no body', async () => {
    const plugins = await deps([
      config('keyless', { kind: 'none' }, [part({ needs: 'Admin', newsletter })]),
      config('needless', key, [part({ newsletter })]),
      config('bodyless', key, [part({ needs: 'Admin' })]),
    ]).plugins();
    expect(plugins).toEqual([]);
  });
});
