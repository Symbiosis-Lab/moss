/**
 * Harness for the Subscribers panel gate: the shipped SubscribersSection over a
 * bridge that answers from a table, keeps every call on `__mossCalls`, and holds
 * a command's answer between `__mossHold(cmd)` and `__mossRelease()`.
 */
import '../../../../app/platform/desktop-host';
import { SubscribersSection } from '../../../../app/settings/sections/subscribers';

type Call = { cmd: string; args?: Record<string, unknown> };
const calls: Call[] = [];
const answers: Record<string, unknown> = {
  email_site_langs: [],
  email_list_subscribers: [{ email: 'reader@example.com', scope: '', status: 'confirmed', subscribedAt: '2026-06-01', legacyPreScope: false }],
  readers_to_add: { count: 0, when: 'daily_limit', not_added: [] },
  email_sync_subscribers: true,
  get_deployment_status: { has_deployment: true, url: 'https://gate.mosspub.com' },
  email_subscribers_cache_age: null,
  email_get_reply_to: null,
  email_set_reply_to: null,
  get_identity: { pubkey: 'p', email: 'owner@harbor-mail.example' },
};

const held = new Set<string>();
const releases: (() => void)[] = [];

Object.assign(globalThis, {
  __mossCalls: calls,
  __mossHold: (cmd: string) => held.add(cmd),
  __mossRelease: () => { held.clear(); releases.splice(0).forEach((r) => r()); },
  __TAURI__: { core: {} },
  __TAURI_INTERNALS__: {
    invoke: async (cmd: string, args?: Record<string, unknown>): Promise<unknown> => {
      calls.push({ cmd, args });
      if (held.has(cmd)) await new Promise<void>((r) => { releases.push(r); });
      return answers[cmd] ?? null;
    },
    transformCallback: () => 0,
  },
});

const host = document.createElement('div');
host.className = 'moss-modal moss-modal--settings visible';
host.style.cssText = 'position:static;transform:none;box-shadow:none;width:640px;padding:16px;';
document.body.appendChild(host);
void new SubscribersSection({ projectPath: '/gate/folder' }).mount(host);
