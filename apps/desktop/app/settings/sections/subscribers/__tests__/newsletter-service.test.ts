import { describe, it, expect, vi } from 'vitest';
import {
  keyOf, mountNewsletterService, scene, type Connection, type Credential, type NewsletterServiceDeps,
  type NewsletterStatus, type Phase, type ServicePlugin,
} from '../newsletter-service';

/** Not SendGrid's shape, so a check that hardcodes `SG.` or 69 fails here. */
const MAILER: Credential = {
  env: null, url: 'https://mailer.example/keys', prefix: 'mk_', length: 12,
};
const PLUGIN: ServicePlugin = {
  id: 'mailer', name: 'Mailer', key: MAILER, needs: 'Admin', translations: {},
  newsletter: {
    steps: ['Open Keys in Mailer', 'Make a key named {name} with {permission}', 'Paste it here'],
    webhooks_url: 'https://mailer.example/hooks',
    senders_url: 'https://mailer.example/senders',
  },
};
const KEY = 'mk_123456789';

const connection = (over: Partial<Connection> = {}): Connection => ({
  state: 'connected', pausedFor: null, account: 'news@example.com', list: 'Readers', canSend: true,
  sender: { email: 'a@example.com', name: 'A' }, senders: [{ email: 'a@example.com', name: 'A' }], fromMoss: null, ...over,
});
const status = (service: string | null, conn: Connection | null, waiting = 0): NewsletterStatus =>
  ({ service, seta: { connection: conn, waiting } });
const rest: Phase = { at: 'rest' };
const named = (s: NewsletterStatus, phase: Phase = rest) => scene(s, phase, 'Mailer', 'Admin');

describe('keyOf', () => {
  it("takes the manifest's prefix and length, and drops a copy's spaces and line breaks", () => {
    expect(keyOf(` ${KEY}\n`, MAILER)).toBe(KEY);
    expect(keyOf('SG.' + 'x'.repeat(66), MAILER)).toBeNull();
    expect(keyOf(KEY + '0', MAILER)).toBeNull();
  });

  it('takes a key of any length in its range, with no prefix when the service has none', () => {
    const forms: Credential = { env: null, url: 'https://mailer.example/keys', length: [4, 6] };
    expect(keyOf('abcd', forms)).toBe('abcd');
    expect(keyOf('abcdef', forms)).toBe('abcdef');
    expect(keyOf('abc', forms)).toBeNull();
    expect(keyOf('abcdefg', forms)).toBeNull();
  });
});

describe('scene', () => {
  it('no line and no record is seta; a record without the line is still connected', () => {
    expect(named(status(null, null)).name).toBe('seta');
    expect(named(status(null, connection()))).toEqual({ name: 'stillConnected', service: 'Mailer' });
  });

  it("a line with seta unreached is neither connected nor waiting", () => {
    expect(named({ service: 'mailer', seta: null }).name).toBe('offline');
  });

  it('a line without a record shows the steps, with the readers waiting', () => {
    expect(named(status('mailer', null, 12))).toMatchObject({ name: 'key', waiting: 12, error: null });
    expect(named(status('mailer', connection({ state: 'connecting' })))).toMatchObject({ name: 'key', waiting: 0 });
  });

  it('each refusal is its own words or alert', () => {
    const refused = (r: Extract<Phase, { at: 'refused' }>['refused']) => named(status('mailer', null), { at: 'refused', key: KEY, refused: r });
    expect(refused('shape')).toMatchObject({ error: 'This isn’t a Mailer key.', alert: null });
    expect(refused('auth')).toMatchObject({ error: 'Mailer doesn’t know this key. Make a new one and paste it.' });
    expect(refused('scopes')).toMatchObject({ error: 'This key needs Admin. Make one, or ask the account’s admin.' });
    expect(refused('unreachable')).toMatchObject({ error: 'Can’t reach moss. Try again.' });
    expect(refused('unknown')).toMatchObject({ error: null, alert: 'no_answer' });
    expect(refused('webhooks_full')).toMatchObject({ error: null, alert: 'webhooks_full' });
  });

  it('checking and the list come from the row, whatever seta says', () => {
    expect(named({ service: 'mailer', seta: null }, { at: 'checking', key: KEY })).toMatchObject({ name: 'key', checking: true });
    const lists: Phase = { at: 'lists', key: KEY, account: 'news@example.com', lists: [], posting: true };
    expect(named(status('mailer', null), lists)).toMatchObject({ name: 'list', account: 'news@example.com', posting: true });
  });

  it('a pause names what stopped, with the count waiting', () => {
    const paused = (pausedFor: Connection['pausedFor']) => named(status('mailer', connection({ pausedFor }), 12));
    expect(paused('key')).toMatchObject({ name: 'paused', line: 'Mailer refused the key. 12 waiting.' });
    expect(paused('list')).toMatchObject({ line: 'Readers is no longer in Mailer. 12 waiting.' });
    expect(paused('service')).toMatchObject({ line: 'Mailer isn’t answering · 12 waiting' });
  });

  it('the key left behind stays until Done, naming the old account when a key was replaced', () => {
    expect(named(status('mailer', connection()), { at: 'left', keyLeft: 'K1', replaced: null }))
      .toMatchObject({ name: 'keyLeft', line: 'The key you pasted is still in Mailer: ID K1' });
    expect(named(status('mailer', connection()), { at: 'left', keyLeft: null, replaced: { account: 'old@example.com', keyId: 'K0' } }))
      .toMatchObject({ line: 'The old key is still in Mailer account old@example.com: ID K0' });
  });

  it('connected: catching up, then where reader mail goes from', () => {
    expect(named(status('mailer', connection(), 1204))).toMatchObject({ name: 'connected', sending: 1204 });
    expect(named(status('mailer', connection())).name).toBe('sendFrom');
    expect(named(status('mailer', connection({ senders: [] }))).name).toBe('noSender');
    expect(named(status('mailer', connection({ canSend: false }))).name).toBe('cannotSend');
    expect(named(status('mailer', connection({ fromMoss: { about: 'sender' } }))).name).toBe('senderRefused');
  });

  it('a value seta names that this moss does not know draws the generic scene', () => {
    expect(named(status('mailer', connection({ state: 'other' }))).name).toBe('key');
    expect(named(status('mailer', connection({ pausedFor: 'other' }), 2)))
      .toEqual(named(status('mailer', connection({ pausedFor: 'service' }), 2)));
    expect(named(status('mailer', connection({ fromMoss: { about: 'other' } }))).name).toBe('fromMoss');
  });
});

function fakeDeps(over: Partial<NewsletterServiceDeps> = {}): NewsletterServiceDeps & { lamp: boolean[] } {
  const lamp: boolean[] = [];
  return {
    lamp,
    locale: 'en',
    status: vi.fn(async () => ({ status: 'ok' as const, data: status('mailer', null) })),
    plugins: vi.fn(async () => [PLUGIN]),
    setService: vi.fn(async () => ({ status: 'ok' as const, data: null })),
    connect: vi.fn(async () => ({ status: 'ok' as const, data: { kind: 'refused' as const, refused: 'auth' as const } })),
    pickSender: vi.fn(),
    disconnect: vi.fn(async () => ({ status: 'ok' as const, data: null })),
    moreServices: vi.fn(),
    confirmDisconnect: vi.fn(async () => true),
    version: vi.fn(),
    confirmRemove: vi.fn(async () => true),
    remove: vi.fn(async () => true),
    toast: vi.fn(),
    onAttention: (lit) => lamp.push(lit),
    ...over,
  };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

async function mounted(deps: NewsletterServiceDeps): Promise<HTMLElement> {
  const row = document.createElement('div');
  document.body.append(row);
  mountNewsletterService(row, deps);
  await settle();
  return row;
}

function paste(row: HTMLElement, key: string): HTMLButtonElement {
  row.querySelector<HTMLInputElement>('input[type="password"]')!.value = key;
  return [...row.querySelectorAll('button')].find((b) => b.textContent === 'Connect')!;
}

describe('the row', () => {
  it("draws the manifest's steps, its key name in mono and its link", async () => {
    const row = await mounted(fakeDeps());
    const steps = row.querySelectorAll('.moss-newsletter-service__steps li');
    expect([...steps].map((li) => li.textContent)).toEqual(['Open Keys in Mailer ↗', 'Make a key named moss with Admin', 'Paste it here']);
    expect(steps[0].querySelector('a')!.getAttribute('href')).toBe(MAILER.url);
    expect(steps[1].querySelector('code')!.textContent).toBe('moss');
  });

  it("refuses another service's key without calling seta", async () => {
    const deps = fakeDeps();
    const row = await mounted(deps);
    paste(row, 'SG.' + 'x'.repeat(66)).click();
    await settle();
    expect(deps.connect).not.toHaveBeenCalled();
    expect(row.querySelector('.moss-newsletter-service__error')!.textContent).toBe('This isn’t a Mailer key.');
  });

  it('Connect answers at once, then shows the lists', async () => {
    let answer!: (v: Awaited<ReturnType<NewsletterServiceDeps['connect']>>) => void;
    const deps = fakeDeps({ connect: vi.fn(() => new Promise<Awaited<ReturnType<NewsletterServiceDeps['connect']>>>((r) => { answer = r; })) });
    const row = await mounted(deps);
    paste(row, ` ${KEY}\n`).click();
    const pressed = [...row.querySelectorAll('button')].find((b) => b.textContent === 'Connecting…')!;
    expect(pressed.getAttribute('aria-busy')).toBe('true');
    expect(deps.connect).toHaveBeenCalledWith(KEY, null);
    answer({ status: 'ok', data: { kind: 'lists', account: 'news@example.com', lists: [{ id: 'l1', name: 'Readers', count: 12 }] } });
    await settle();
    expect(row.dataset.scene).toBe('list');
    expect(row.textContent).toContain('news@example.com');
  });

  it('a picked list connects with the same key, then toasts and shows the key left', async () => {
    const connect = vi.fn()
      .mockResolvedValueOnce({ status: 'ok', data: { kind: 'lists', account: 'a', lists: [{ id: 'l1', name: 'Readers', count: 12 }] } })
      .mockResolvedValueOnce({ status: 'ok', data: { kind: 'connected', account: 'a', list: { id: 'l1', name: 'Readers', count: 12 },
        keyLeft: 'K1', replacedKeyLeft: null, senders: [], sender: null } });
    const deps = fakeDeps({ connect });
    const row = await mounted(deps);
    paste(row, KEY).click();
    await settle();
    vi.mocked(deps.status).mockResolvedValue({ status: 'ok', data: status('mailer', connection()) });
    const list = row.querySelector<HTMLSelectElement>('select[aria-label="List"]')!;
    list.value = 'l1';
    list.dispatchEvent(new Event('change'));
    await settle();
    await settle();
    expect(connect).toHaveBeenLastCalledWith(KEY, 'l1');
    expect(deps.toast).toHaveBeenCalledWith('Connected to Mailer · Readers');
    expect(row.dataset.scene).toBe('keyLeft');
  });

  it('Disconnect asks the destructive question, then disconnects and toasts', async () => {
    const deps = fakeDeps({ status: vi.fn(async () => ({ status: 'ok' as const, data: status('mailer', connection()) })) });
    const row = await mounted(deps);
    [...row.querySelectorAll('button')].find((b) => b.textContent === 'Disconnect')!.click();
    await settle();
    await settle();
    expect(deps.confirmDisconnect).toHaveBeenCalledWith('Disconnect Mailer?');
    expect(deps.disconnect).toHaveBeenCalled();
    expect(deps.toast).toHaveBeenCalledWith('Disconnected from Mailer');
  });

  it('Remove disconnects, uninstalls, then returns the line to seta; with no connection it only does the last two', async () => {
    const calls: string[] = [];
    const ok = { status: 'ok' as const, data: null };
    const track = (over: Partial<NewsletterServiceDeps>) => fakeDeps({
      disconnect: vi.fn(async () => { calls.push('disconnect'); return ok; }),
      setService: vi.fn(async (name) => { calls.push(`line ${name}`); return ok; }),
      remove: vi.fn(async (id) => { calls.push(`remove ${id}`); return true; }),
      ...over,
    });
    const removeIn = async (deps: NewsletterServiceDeps) => {
      const row = await mounted(deps);
      expect(deps.version).toHaveBeenCalledWith(expect.any(HTMLElement), 'mailer');
      [...row.querySelectorAll('button')].find((b) => b.textContent === 'Remove')!.click();
      await settle();
      await settle();
      expect(deps.confirmRemove).toHaveBeenCalledWith('Mailer');
    };
    await removeIn(track({ status: vi.fn(async () => ({ status: 'ok' as const, data: status('mailer', connection()) })) }));
    expect(calls).toEqual(['disconnect', 'remove mailer', 'line null']);
    calls.length = 0;
    await removeIn(track({}));
    expect(calls).toEqual(['remove mailer', 'line null']);
  });

  it('an uninstall that fails keeps the line and Remove; a line change that fails after it leaves the menu to pick seta', async () => {
    const failed = fakeDeps({ remove: vi.fn(async () => false) });
    let row = await mounted(failed);
    [...row.querySelectorAll('button')].find((b) => b.textContent === 'Remove')!.click();
    await settle();
    await settle();
    expect(failed.setService).not.toHaveBeenCalled();
    expect([...row.querySelectorAll('button')].some((b) => b.textContent === 'Remove')).toBe(true);

    const installed = [PLUGIN];
    const stuck = fakeDeps({
      plugins: vi.fn(async () => [...installed]),
      remove: vi.fn(async () => { installed.length = 0; return true; }),
      setService: vi.fn(async () => ({ status: 'error' as const, error: 'config.toml is read-only' })),
    });
    row = await mounted(stuck);
    [...row.querySelectorAll('button')].find((b) => b.textContent === 'Remove')!.click();
    await settle();
    await settle();
    expect(row.dataset.scene).toBe('key');
    expect([...row.querySelectorAll('button')].some((b) => b.textContent === 'Remove')).toBe(false);
    const menu = row.querySelector<HTMLSelectElement>('select')!;
    menu.value = '';
    menu.dispatchEvent(new Event('change'));
    expect(stuck.setService).toHaveBeenLastCalledWith(null);
  });

  it('seta has no Remove', async () => {
    const row = await mounted(fakeDeps({ status: vi.fn(async () => ({ status: 'ok' as const, data: status(null, null) })) }));
    expect([...row.querySelectorAll('button')].some((b) => b.textContent === 'Remove')).toBe(false);
  });

  it('mail the service refused goes from moss: the row says so and lights the lamp', async () => {
    const answer = status('mailer', connection({ fromMoss: { about: null } }));
    const deps = fakeDeps({ status: vi.fn(async () => ({ status: 'ok' as const, data: answer })) });
    const row = await mounted(deps);
    expect(row.textContent).toContain('Sending from moss');
    expect(deps.lamp.at(-1)).toBe(true);
  });

  it('a pause lights the tab lamp', async () => {
    const deps = fakeDeps({ status: vi.fn(async () => ({ status: 'ok' as const, data: status('mailer', connection({ pausedFor: 'key' }), 3) })) });
    await mounted(deps);
    expect(deps.lamp.at(-1)).toBe(true);
  });

  it('More services… opens the catalog and leaves the pick as it was', async () => {
    const deps = fakeDeps({ status: vi.fn(async () => ({ status: 'ok' as const, data: status(null, null) })) });
    const row = await mounted(deps);
    const menu = row.querySelector<HTMLSelectElement>('select')!;
    menu.value = menu.options[menu.options.length - 1].value;
    menu.dispatchEvent(new Event('change'));
    expect(deps.moreServices).toHaveBeenCalled();
    expect(menu.value).toBe('');
    expect(deps.setService).not.toHaveBeenCalled();
  });
});
