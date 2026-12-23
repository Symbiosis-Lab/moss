/**
 * "Your own server" rows, driven with plain fakes for the commands.
 */

import { describe, it, expect, vi } from 'vitest';
import {
  addKeyCommand,
  createServerRows,
  serverText,
  stepText,
  type CheckedLike,
  type ServerRowsDeps,
} from '../server-rows';

const KEY = 'ssh-ed25519 AAAAC3Nza my-blog';
const SERVER = { user: 'deploy', host: 'example.com', folder: '/var/www/html' };

function checked(over: Partial<CheckedLike> = {}): CheckedLike {
  return { steps: [], trust: null, authorized_key: null, folders: [], address: 'https://example.com/', folder: '/var/www/html', ...over };
}

/** A check that stopped at sign-in with `kind`. */
function refusedAt(kind: string): CheckedLike {
  return checked({ steps: [{ kind: 'sign_in', passed: false, refusal: { kind, host: 'example.com' } }], authorized_key: KEY });
}

function fakeDeps(over: Partial<ServerRowsDeps> = {}): ServerRowsDeps {
  return {
    rows: vi.fn(async () => ({ status: 'ok' as const, data: { server: null, address: null, key: KEY } })),
    saveServer: vi.fn(async () => ({ status: 'ok' as const, data: SERVER })),
    saveAddress: vi.fn(async () => ({ status: 'ok' as const, data: null })),
    check: vi.fn(async () => ({ status: 'ok' as const, data: checked() })),
    connect: vi.fn(async () => ({ status: 'ok' as const, data: checked() })),
    copy: vi.fn(async () => {}),
    ...over,
  };
}

const withServer = { rows: vi.fn(async () => ({ status: 'ok' as const, data: { server: SERVER, address: null, key: KEY } })) };

async function mounted(deps: ServerRowsDeps): Promise<HTMLElement> {
  const grid = document.createElement('div');
  createServerRows(deps).mount(grid);
  await vi.waitFor(() => expect(grid.querySelector('[data-action="server-check"]')).not.toBeNull());
  return grid;
}

function type(grid: HTMLElement, field: string, value: string): void {
  const input = grid.querySelector<HTMLInputElement>(`[data-field="server-${field}"]`)!;
  input.value = value;
  input.dispatchEvent(new Event('change'));
}

describe('server rows', () => {
  it('writes the Server as one line, host:port/folder when it carries a port, and without a folder when none is set', () => {
    expect(serverText(SERVER)).toBe('deploy@example.com:/var/www/html');
    expect(serverText({ ...SERVER, host: 'example.com:2222' })).toBe('deploy@example.com:2222/var/www/html');
    expect(serverText({ ...SERVER, folder: '' })).toBe('deploy@example.com');
  });

  it('copies an ssh command that passes the port as -p', () => {
    expect(addKeyCommand({ user: 'deploy', host: 'example.com:2222', folder: '/w' }, KEY)).toBe(
      `ssh -p 2222 deploy@example.com 'mkdir -p ~/.ssh && echo "${KEY}" >> ~/.ssh/authorized_keys'`,
    );
  });

  it('is one Server field, with no User or Folder field and no key line before a check asks for it', async () => {
    const grid = await mounted(fakeDeps());
    expect(grid.querySelectorAll('input[data-field]').length).toBe(2);
    expect(grid.querySelector('[data-field="server-user"], [data-field="server-folder"]')).toBeNull();
    expect(grid.querySelector('[data-slot="server-key"]')!.closest<HTMLElement>('[hidden]')).not.toBeNull();
  });

  it('saves what was typed in Server, then checks without being asked', async () => {
    const deps = fakeDeps();
    const grid = await mounted(deps);
    expect(deps.check).not.toHaveBeenCalled();
    type(grid, 'server', 'deploy@example.com');
    await vi.waitFor(() => expect(deps.saveServer).toHaveBeenCalledWith('deploy@example.com'));
    await vi.waitFor(() => expect(deps.check).toHaveBeenCalledTimes(1));
  });

  it('a refused Server shows the reason under it and checks nothing', async () => {
    const deps = fakeDeps({ saveServer: vi.fn(async () => ({ status: 'error' as const, error: 'give its full path' })) });
    const grid = await mounted(deps);
    type(grid, 'server', 'deploy@example.com:www');
    await vi.waitFor(() => expect(grid.textContent).toContain('give its full path'));
    expect(deps.check).not.toHaveBeenCalled();
  });

  it('offers Connect, not the key line, when the server refused moss\'s key', async () => {
    const check = vi.fn(async () => ({ status: 'ok' as const, data: refusedAt('key_refused') }));
    const grid = await mounted(fakeDeps({ ...withServer, check }));
    await vi.waitFor(() => expect(grid.querySelector('[data-action="server-connect"]')).not.toBeNull());
    expect(grid.textContent).toContain("Adds moss's key to the server");
    expect(grid.querySelector('[data-field="server-password"]')).toBeNull();
    expect(grid.querySelector('[data-slot="server-key"]')!.closest('[hidden]')).not.toBeNull();
  });

  it('Connect answers at once, then shows the check it ran', async () => {
    let finish!: (v: { status: 'ok'; data: CheckedLike }) => void;
    const connect = vi.fn(() => new Promise<{ status: 'ok'; data: CheckedLike }>((r) => { finish = r; }));
    const check = vi.fn(async () => ({ status: 'ok' as const, data: refusedAt('key_refused') }));
    const grid = await mounted(fakeDeps({ ...withServer, check, connect }));
    const go = await vi.waitFor(() => grid.querySelector<HTMLButtonElement>('[data-action="server-connect"]')!);
    go.click();
    expect(go.disabled).toBe(true);
    expect(go.textContent).toBe('Connecting…');
    expect(connect).toHaveBeenCalledWith(null);
    finish({ status: 'ok', data: checked({ steps: [{ kind: 'write', passed: true, refusal: null }] }) });
    await vi.waitFor(() => expect(grid.querySelector('[data-action="server-connect"]')).toBeNull());
  });

  it('asks for the server password once the keys did not sign in, and Enter connects with it', async () => {
    const connect = vi.fn(async () => ({ status: 'ok' as const, data: refusedAt('password_refused') }));
    const check = vi.fn(async () => ({ status: 'ok' as const, data: refusedAt('needs_password') }));
    const grid = await mounted(fakeDeps({ ...withServer, check, connect }));
    const password = await vi.waitFor(() => grid.querySelector<HTMLInputElement>('[data-field="server-password"]')!);
    expect(password.type).toBe('password');
    password.value = 'hunter2';
    password.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    expect(connect).toHaveBeenCalledWith('hunter2');
    // A refused password asks again.
    await vi.waitFor(() => expect(grid.textContent).toContain('refused the password'));
    expect(grid.querySelector('[data-field="server-password"]')).not.toBeNull();
  });

  it('shows the key line when nothing the person has signs in', async () => {
    const check = vi.fn(async () => ({ status: 'ok' as const, data: refusedAt('keys_only') }));
    const grid = await mounted(fakeDeps({ ...withServer, check }));
    await vi.waitFor(() => expect(grid.querySelector('[data-slot="server-key"]')!.closest('[hidden]')).toBeNull());
    expect(grid.querySelector('[data-action="server-connect"]')).toBeNull();
  });

  it('words each step from its kind, a refusal with its fields', () => {
    const f = { user: 'deploy', host: 'example.com:2222', folder: '/var/www' };
    expect(stepText({ kind: 'reach', passed: true, refusal: null }, f)).toBe('Reached example.com');
    expect(stepText({ kind: 'address', passed: true, refusal: null }, f, 'https://example.com/')).toBe('https://example.com/ shows this folder');
    expect(stepText({ kind: 'sign_in', passed: false, refusal: { kind: 'key_refused', host: 'example.com' } }, f)).toBe("example.com doesn't have moss's key yet.");
    expect(stepText({ kind: 'write', passed: false, refusal: { kind: 'write_failed', path: 'moss-check-1.txt', reason: 'disk full' } }, f)).toBe("Couldn't write to the server: disk full");
  });

  it('offers Check only while a step is left to fix', async () => {
    const refused = checked({ steps: [{ kind: 'sign_in', passed: false, refusal: { kind: 'key_refused', host: 'example.com' } }], authorized_key: KEY });
    const keysOnly = checked({ steps: [{ kind: 'sign_in', passed: false, refusal: { kind: 'keys_only', host: 'example.com' } }], authorized_key: KEY });
    const check = vi.fn(async () => ({ status: 'ok' as const, data: refused }));
    const grid = await mounted(fakeDeps({ ...withServer, check }));
    const button = grid.querySelector<HTMLButtonElement>('[data-action="server-check"]')!;
    // The row's own Connect is the way on; a Check beside it would be a second button for nothing.
    await vi.waitFor(() => expect(grid.querySelector('[data-action="server-connect"]')).not.toBeNull());
    expect(button.hidden).toBe(true);
    check.mockResolvedValueOnce({ status: 'ok' as const, data: keysOnly });
    grid.querySelector<HTMLInputElement>('[data-field="server-server"]')!.dispatchEvent(new Event('change'));
    await vi.waitFor(() => expect(button.hidden).toBe(false));
    check.mockResolvedValueOnce({ status: 'ok' as const, data: checked({ steps: [{ kind: 'write', passed: true, refusal: null }] }) });
    button.click();
    await vi.waitFor(() => expect(button.hidden).toBe(true));
  });

  it('asks for Connect as a question, with the password and Connect on a line under the message', async () => {
    const asks = checked({ steps: [{ kind: 'sign_in', passed: false, refusal: { kind: 'needs_password', host: 'example.com' } }] });
    const grid = await mounted(fakeDeps({ ...withServer, check: vi.fn(async () => ({ status: 'ok' as const, data: asks })) }));
    await vi.waitFor(() => expect(grid.querySelector('[data-step="sign_in"]')).not.toBeNull());
    const row = grid.querySelector('[data-step="sign_in"]')!;
    expect(row.classList.contains('moss-setup-row--warn')).toBe(true);
    const line = row.querySelector('.moss-setup-row__action')!;
    expect(line.querySelector('[data-field="server-password"]')).not.toBeNull();
    expect(line.querySelector('[data-action="server-connect"]')).not.toBeNull();
  });

  it('Trust checks again with the fingerprint the server showed', async () => {
    const first = checked({
      steps: [
        { kind: 'reach', passed: true, refusal: null },
        { kind: 'trust', passed: false, refusal: { kind: 'unknown_host_key', host: 'example.com', fingerprint: 'SHA256:9f2c' } },
      ],
      trust: 'SHA256:9f2c',
    });
    const check = vi.fn(async (trust: string | null) => ({
      status: 'ok' as const,
      data: trust ? checked({ steps: [{ kind: 'write' as const, passed: true, refusal: null }] }) : first,
    }));
    const grid = await mounted(fakeDeps({ ...withServer, check }));
    await vi.waitFor(() => expect(grid.querySelector('[data-step="trust"].moss-setup-row--warn')).not.toBeNull());
    grid.querySelector<HTMLButtonElement>('[data-action="server-trust"]')!.click();
    await vi.waitFor(() => expect(check).toHaveBeenLastCalledWith('SHA256:9f2c'));
    await vi.waitFor(() => expect(grid.querySelector('[data-step="write"].moss-setup-row--ok')).not.toBeNull());
  });

  it('names the folder the check found, in the Server field and the Write row', async () => {
    const found = checked({ steps: [{ kind: 'write', passed: true, refusal: null }], folder: '/home/deploy/www' });
    const deps = fakeDeps({
      rows: vi.fn(async () => ({ status: 'ok' as const, data: { server: { ...SERVER, folder: '' }, address: null, key: KEY } })),
      check: vi.fn(async () => ({ status: 'ok' as const, data: found })),
    });
    const grid = await mounted(deps);
    await vi.waitFor(() => expect(grid.querySelector('[data-step="write"]')!.textContent).toContain('/home/deploy/www'));
    expect(grid.querySelector<HTMLInputElement>('[data-field="server-server"]')!.value).toBe('deploy@example.com:/home/deploy/www');
    // The field shows the whole line it now holds, not a cut-off start.
    expect(grid.querySelector<HTMLInputElement>('[data-field="server-server"]')!.size).toBeGreaterThan('deploy@example.com:/home/deploy/www'.length);
  });

  it('offers the web folders found when the address showed none, and saves the one picked', async () => {
    const which = checked({
      steps: [{ kind: 'write', passed: false, refusal: { kind: 'which_folder', host: 'example.com' } }],
      folders: ['/home/deploy/www', '/var/www/html'],
      folder: '',
    });
    const deps = fakeDeps({
      rows: vi.fn(async () => ({ status: 'ok' as const, data: { server: { ...SERVER, folder: '' }, address: null, key: KEY } })),
      check: vi.fn(async () => ({ status: 'ok' as const, data: which })),
    });
    const grid = await mounted(deps);
    await vi.waitFor(() => expect(grid.querySelectorAll('[data-action="server-folder"]').length).toBe(2));
    expect(grid.querySelector('[data-step="write"].moss-setup-row--warn')).not.toBeNull();
    grid.querySelector<HTMLButtonElement>('[data-action="server-folder"]')!.click();
    await vi.waitFor(() => expect(deps.saveServer).toHaveBeenCalledWith('deploy@example.com:/home/deploy/www'));
  });

  it('shows the address the check used, and Edit saves a new one and checks again', async () => {
    const deps = fakeDeps(withServer);
    const grid = await mounted(deps);
    await vi.waitFor(() => expect(grid.querySelector('[data-slot="server-address"]')!.textContent).toBe('https://example.com/'));
    const input = grid.querySelector<HTMLInputElement>('[data-field="server-address"]')!;
    expect(input.hidden).toBe(true);
    grid.querySelector<HTMLButtonElement>('[data-action="server-address-edit"]')!.click();
    expect(input.hidden).toBe(false);
    type(grid, 'address', 'http://127.0.0.1:8099/');
    await vi.waitFor(() => expect(deps.saveAddress).toHaveBeenCalledWith('http://127.0.0.1:8099/'));
    await vi.waitFor(() => expect(deps.check).toHaveBeenCalledTimes(2));
  });
});
