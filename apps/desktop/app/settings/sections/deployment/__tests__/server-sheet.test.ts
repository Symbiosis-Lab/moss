/**
 * The first-publish sheet's "Your own server" phase, with fake commands.
 */

import { describe, it, expect, vi } from 'vitest';
import { openServerSheet, type ServerRowsDeps, type ServerSheetDeps, type ServerState } from '../server-rows';

const SERVER = { user: 'deploy', host: 'example.com:2222', folder: '/var/www/html' };
const WRITE_OK = { kind: 'write' as const, passed: true, refusal: null };

function rows(onState: (s: ServerState) => void, check: ServerRowsDeps['check'] = vi.fn(async () => ({
  status: 'ok' as const,
  data: { steps: [WRITE_OK], trust: null, authorized_key: null, folders: [], address: 'https://www.example.com/', folder: '/var/www/html' },
}))): ServerRowsDeps {
  return {
    rows: async () => ({ status: 'ok', data: { server: SERVER, address: 'https://www.example.com/', key: 'ssh-ed25519 AAAA my-blog' } }),
    saveServer: async () => ({ status: 'ok', data: SERVER }),
    saveAddress: async () => ({ status: 'ok', data: null }),
    check,
    connect: check,
    copy: async () => {},
    onState,
  };
}

function deps(over: Partial<ServerSheetDeps> = {}): ServerSheetDeps {
  return {
    folderName: 'my-blog',
    mossHost: 'mosspub.com',
    rows: (onState) => rows(onState),
    setTarget: vi.fn(async () => ({ status: 'ok' as const })),
    publish: vi.fn(),
    back: vi.fn(),
    ...over,
  };
}

async function open(d: ServerSheetDeps): Promise<HTMLElement> {
  const sheet = await openServerSheet(d);
  if (typeof sheet === 'string') throw new Error(sheet);
  await vi.waitFor(() => expect(sheet.el.querySelector('[data-field="server-server"]')).not.toBeNull());
  return sheet.el;
}

const publishButton = (el: HTMLElement) => el.querySelector<HTMLButtonElement>('[data-action="server-publish"]')!;

describe('first-publish sheet, your own server', () => {
  it('makes the server the host before showing its rows', async () => {
    const d = deps();
    await open(d);
    expect(d.setTarget).toHaveBeenCalledWith('server');
  });

  it('names the folder and the address on a Publish that waits for the check it runs by itself', async () => {
    let pass!: () => void;
    const check = vi.fn(() => new Promise<Awaited<ReturnType<ServerRowsDeps['check']>>>((resolve) => {
      pass = () => resolve({ status: 'ok', data: { steps: [WRITE_OK], trust: null, authorized_key: null, folders: [], address: 'https://www.example.com/', folder: '/var/www/html' } });
    }));
    const el = await open(deps({ rows: (onState) => rows(onState, check) }));
    expect(el.querySelector('h2')?.textContent).toBe('Your own server');
    expect(publishButton(el).textContent).toContain('my-blog');
    expect(publishButton(el).textContent).toContain('www.example.com');
    expect(publishButton(el).disabled).toBe(true);

    const scrolled = vi.fn();
    publishButton(el).scrollIntoView = scrolled;
    await vi.waitFor(() => expect(check).toHaveBeenCalledOnce());
    pass();
    await vi.waitFor(() => expect(publishButton(el).disabled).toBe(false));
    expect(scrolled).toHaveBeenCalledOnce();
  });

  it('keeps Publish off when Check stops before the write step', async () => {
    const check = vi.fn(async () => ({
      status: 'ok' as const,
      data: { steps: [{ kind: 'sign_in' as const, passed: false, refusal: { kind: 'key_refused' as const, host: 'example.com' } }], trust: null, authorized_key: 'ssh-ed25519 AAAA my-blog', folders: [], address: 'https://www.example.com/', folder: '/var/www/html' },
    }));
    const el = await open(deps({ rows: (onState) => rows(onState, check) }));
    await vi.waitFor(() => expect(check).toHaveBeenCalled());
    await vi.waitFor(() => expect(el.querySelector('[data-step="sign_in"]')).not.toBeNull());
    expect(publishButton(el).disabled).toBe(true);
  });

  it('publishes through the host once Check passed', async () => {
    const d = deps();
    const el = await open(d);
    await vi.waitFor(() => expect(publishButton(el).disabled).toBe(false));
    publishButton(el).click();
    expect(d.publish).toHaveBeenCalledOnce();
  });

  it('goes back to mosspub.com only once that host is saved', async () => {
    const setTarget = vi.fn(async (id: 'server' | 'moss') =>
      id === 'moss' ? { status: 'error' as const, error: 'no' } : { status: 'ok' as const });
    const d = deps({ setTarget });
    const el = await open(d);
    const back = el.querySelector<HTMLButtonElement>('[data-action="publish-mosspub-instead"]')!;
    expect(back.textContent).toContain('mosspub.com');
    back.click();
    await vi.waitFor(() => expect(setTarget).toHaveBeenCalledWith('moss'));
    expect(d.back).not.toHaveBeenCalled();
  });

  it('returns the reason when the server cannot be made the host', async () => {
    const sheet = await openServerSheet(deps({ setTarget: async () => ({ status: 'error', error: 'config is read-only' }) }));
    expect(sheet).toBe('config is read-only');
  });
});
