/**
 * Harness for the Newsletter service row gate: the shipped row
 * (`mountNewsletterService`) over fake deps that answer one scene each.
 * `mountScene(name)` mounts once per page, since the row's key field and error
 * line carry fixed ids. Scenes the row reaches only from a press (a refused
 * key, the list pick, the key left behind) start at the key scene, and the
 * spec presses Connect; `connect` answers from the scene's table and moves
 * the status on where a connection would.
 */
import type { ConnectAnswer } from '../../../../app/platform/newsletter';
import {
  mountNewsletterService, type Connection, type NewsletterStatus, type ServicePlugin,
} from '../../../../app/settings/sections/subscribers/newsletter-service';

// SendGrid-shaped, written for this gate: no plugin manifest is checked in.
const SERVICE: ServicePlugin = {
  id: 'sendgrid',
  name: 'SendGrid',
  key: { env: 'SENDGRID_API_KEY', url: 'https://app.sendgrid.com/settings/api_keys', prefix: 'SG.', length: 69 },
  needs: 'Full Access',
  newsletter: {
    steps: ['Open API Keys in SendGrid', 'Create a key named {name} with {permission}', 'Paste it here'],
    webhooks_url: 'https://app.sendgrid.com/settings/mail_settings/webhook_settings',
    senders_url: 'https://app.sendgrid.com/settings/sender_auth',
  },
  translations: {},
};
export const KEY = 'SG.' + 'a'.repeat(66);

const connection = (over: Partial<Connection> = {}): Connection => ({
  state: 'connected', pausedFor: null, account: 'newsletter@harbor-mail.example', list: 'Harbor readers', canSend: true,
  sender: { email: 'letters@harbor-mail.example', name: 'Harbor Mail' },
  senders: [{ email: 'letters@harbor-mail.example', name: 'Harbor Mail' }, { domain: 'harbor-mail.example' }],
  fromMoss: null, ...over,
});
const at = (service: string | null, conn: Connection | null, waiting = 0): NewsletterStatus => ({ service, seta: { connection: conn, waiting } });
const CONNECTED: ConnectAnswer = {
  kind: 'connected', account: 'newsletter@harbor-mail.example', list: { id: 'l1', name: 'Harbor readers', count: 1204 },
  keyLeft: null, replacedKeyLeft: { account: 'old-newsletter@harbor-mail.example', keyId: 'Kx9QpL2mR7vT' }, senders: [], sender: null,
};

interface Setup { status: NewsletterStatus; answer?: ConnectAnswer; after?: NewsletterStatus }
const SCENES: Record<string, Setup> = {
  seta: { status: at(null, null) },
  stillConnected: { status: at(null, connection()) },
  offline: { status: { service: 'sendgrid', seta: null } },
  key: { status: at('sendgrid', null, 12) },
  keyError: { status: at('sendgrid', null, 12), answer: { kind: 'refused', refused: 'scopes' } },
  keyAlert: { status: at('sendgrid', null, 12), answer: { kind: 'refused', refused: 'webhooks_full' } },
  list: { status: at('sendgrid', null, 12), answer: { kind: 'lists', account: 'newsletter@harbor-mail.example', lists: [
    { id: 'l1', name: 'Harbor readers', count: 1204 }, { id: 'l2', name: 'Workshop announcements and the yearly programme', count: 38 }] } },
  connected: { status: at('sendgrid', connection(), 1204) },
  paused: { status: at('sendgrid', connection({ pausedFor: 'list' }), 12) },
  keyLeft: { status: at('sendgrid', null, 12), answer: CONNECTED, after: at('sendgrid', connection()) },
  sendFrom: { status: at('sendgrid', connection()) },
  noSender: { status: at('sendgrid', connection({ senders: [], sender: null })) },
  cannotSend: { status: at('sendgrid', connection({ canSend: false })) },
  senderRefused: { status: at('sendgrid', connection({ fromMoss: { about: 'sender' } })) },
  fromMoss: { status: at('sendgrid', connection({ fromMoss: { about: null } })) },
};

const attention: boolean[] = [];

function mountScene(name: string): void {
  const setup = SCENES[name];
  if (!setup) throw new Error(`no scene ${name}`);
  let status = setup.status;
  const host = document.createElement('div');
  host.className = 'moss-modal moss-modal--settings visible';
  host.style.cssText = 'position:static;transform:none;box-shadow:none;max-width:640px;padding:16px;box-sizing:border-box;';
  const row = document.createElement('div');
  row.className = 'moss-newsletter-service';
  const page = document.createElement('div');
  page.className = 'moss-settings-content';
  page.style.padding = '0';
  page.append(row);
  host.append(page);
  document.body.append(host);
  mountNewsletterService(row, {
    locale: 'en',
    status: async () => ({ status: 'ok', data: status }),
    plugins: async () => [SERVICE],
    setService: async () => ({ status: 'ok', data: null }),
    connect: async () => {
      if (setup.after) status = setup.after;
      return { status: 'ok', data: setup.answer ?? { kind: 'refused', refused: 'auth' } };
    },
    pickSender: async (sender) => ({ status: 'ok', data: { kind: 'saved', sender } }),
    disconnect: async () => ({ status: 'ok', data: null }),
    moreServices: () => {},
    confirmDisconnect: async () => false,
    // The words the shared filler writes, without the catalog it asks.
    version: (el) => {
      const words = document.createElement('span');
      words.className = 'moss-settings-version-status';
      words.textContent = 'Version 0.1.0';
      el.append(words);
    },
    confirmRemove: async () => false,
    remove: async () => false,
    toast: () => {},
    onAttention: (lit) => attention.push(lit),
  });
}

Object.assign(globalThis, { mountScene, __attention: attention, __key: KEY });
