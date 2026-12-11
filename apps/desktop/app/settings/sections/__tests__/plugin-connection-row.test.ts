import { afterEach, beforeEach, describe, it, expect, vi } from 'vitest';
import { PluginSection } from '../plugin';
import type { PluginConfigInfo } from '../../../bindings';

const commands = vi.hoisted(() => ({
  getPluginState: vi.fn(),
  getChannelIcon: vi.fn(),
  getAvailableChannels: vi.fn(),
  connectAccount: vi.fn(),
  channelAccount: vi.fn(),
  signOutAccount: vi.fn(),
}));
vi.mock('../../../bindings', () => ({ commands }));
const { showToast } = vi.hoisted(() => ({ showToast: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager', async (actual) => ({ ...(await actual<object>()), showToast }));

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => { resolve = r; });
  return { promise, resolve };
}
const ok = { status: 'ok', data: null };
const flush = async () => { for (let n = 0; n < 30; n++) await Promise.resolve(); };
let section: PluginSection;
let host: HTMLElement;
async function mount(overrides: Partial<PluginConfigInfo> = {}, mode: 'page' | 'block' | 'fields' = 'page') {
  section = new PluginSection({
    plugin_id: 'substack', plugin_name: 'Substack', account: null, provider: [], contributions: ['channel'], translations: {},
    settings: [], config_values: {}, declared_credentials: [], login_capable: true,
    runs_binaries: [], runs_any_binary: false, site_settings: null, ...overrides,
  }, mode);
  host = document.createElement('div');
  document.body.replaceChildren(host);
  await section.mount(host);
  return host.querySelector<HTMLButtonElement>('[data-slot="plugin-account"] button')!;
}

beforeEach(() => {
  vi.resetAllMocks();
  commands.getPluginState.mockResolvedValue({ status: 'ok', data: { config: '{}' } });
  commands.getChannelIcon.mockResolvedValue({ status: 'ok', data: '<svg viewBox="0 0 24 24"><path d="M0 0h24v24z"/></svg>' });
  commands.getAvailableChannels.mockResolvedValue({ status: 'ok', data: [] });
  commands.connectAccount.mockResolvedValue(ok);
  commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'no-account' } });
  commands.signOutAccount.mockResolvedValue(ok);
});
afterEach(() => section?.unmount());

describe('a setting asked on the sign-in row', () => {
  const asks = [{ key: 'server', type: 'string', label: 'Server', placeholder: 'mastodon.social', at_sign_in: true }] as PluginConfigInfo['settings'];
  const input = () => host.querySelector<HTMLInputElement>('[data-slot="plugin-account"] input[data-ask-key="server"]')!;
  const type = (value: string) => { input().value = value; input().dispatchEvent(new Event('input')); };

  it('is asked by the press, before the button, prefilled from the saved value, and Sign in waits for an answer', async () => {
    const button = await mount({ sign_in_asks: asks });
    await flush();
    expect(input().hidden).toBe(true);
    expect(button.disabled).toBe(false);
    button.click();
    expect(input().hidden).toBe(false);
    expect(document.activeElement).toBe(input());
    expect(commands.connectAccount).not.toHaveBeenCalled();
    expect(input().placeholder).toBe('mastodon.social');
    expect(input().getAttribute('aria-label')).toBe('Server');
    expect(input().compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(button.disabled).toBe(true);
    type('example.social');
    expect(button.disabled).toBe(false);
    await mount({ sign_in_asks: asks, config_values: { server: 'saved.example' } });
    expect(input().value).toBe('saved.example');
  });

  it('is sent with Enter, trimmed, for moss to write before the plugin signs in', async () => {
    const button = await mount({ sign_in_asks: asks });
    await flush();
    button.click();
    type('  @ana@example.social ');
    input().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    await flush();
    expect(commands.connectAccount).toHaveBeenCalledWith('substack', { server: '@ana@example.social' });
    expect(input().hidden).toBe(true);
  });

  it('is put away by Escape', async () => {
    const button = await mount({ sign_in_asks: asks });
    await flush();
    button.click();
    input().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(input().hidden).toBe(true);
    expect(button.disabled).toBe(false);
    expect(document.activeElement).toBe(button);
  });

  it('stays open after a failed sign-in with the address selected, and Try again sends what the field holds', async () => {
    commands.connectAccount.mockResolvedValueOnce({ status: 'error', error: { kind: 'said', message: 'No server answered at 127.0.0.1:8089' } });
    const button = await mount({ sign_in_asks: asks });
    await flush();
    button.click();
    type('127.0.0.1:8089');
    button.click();
    await flush();
    expect(button.textContent).toBe('Try again');
    expect(input().hidden).toBe(false);
    expect(document.activeElement).toBe(input());
    expect([input().selectionStart, input().selectionEnd]).toEqual([0, '127.0.0.1:8089'.length]);
    type('127.0.0.1:8090');
    button.click();
    await flush();
    expect(commands.connectAccount).toHaveBeenLastCalledWith('substack', { server: '127.0.0.1:8090' });
  });

  it('is not shown once this computer is signed in', async () => {
    commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'signed-in', name: '@ana@example.social' } });
    const button = await mount({ sign_in_asks: asks });
    await flush();
    expect(button.hidden).toBe(true);
    expect(input().hidden).toBe(true);
  });
});

describe('shared plugin account layout', () => {
  it('has one named icon, no repeated heading, and no version or Remove, which are on the catalog line', async () => {
    await mount();
    expect(host.querySelector('h2')).toBeNull();
    expect(host.querySelector('[role="img"]')?.getAttribute('aria-label')).toBe('Substack');
    expect(host.querySelector('[data-slot="plugin-icon"] svg')).not.toBeNull();
    expect(commands.getChannelIcon).toHaveBeenCalledWith('substack');
    expect([...host.children].map((el) => (el as HTMLElement).dataset.slot)).toEqual(['plugin-account', 'plugin-fields']);
    expect(commands.getAvailableChannels).not.toHaveBeenCalled();
  });

  it('names the plugin on its account line among other blocks, beside Sign in', async () => {
    const signIn = await mount({}, 'block');
    const line = host.querySelector('[data-slot="plugin-account"]')!;
    expect(line.querySelector('[data-slot="plugin-name"]')?.textContent).toBe('Substack');
    expect(line.contains(signIn)).toBe(true);
  });

  it('beneath something that already names it, draws the account row only for a sign-in', async () => {
    await mount({}, 'fields');
    expect(host.querySelector('[data-slot="plugin-icon"]')).toBeNull();
    expect(host.querySelector('[data-slot="plugin-account"] button')).not.toBeNull();
    await mount({ login_capable: false }, 'fields');
    expect(host.querySelector('[data-slot="plugin-account"]')).toBeNull();
  });

  it('keeps the initial if the resolver fails', async () => {
    commands.getChannelIcon.mockRejectedValue(new Error('missing'));
    await mount();
    await flush();
    expect(host.querySelector('.channel-icon-fallback')?.textContent).toBe('S');
  });

  const status = () => host.querySelector('.moss-settings-connection-status')?.textContent;
  const account = (state: string, name?: string | null) => ({ status: 'ok', data: { state, name } });
  const signOutButton = () => [...host.querySelectorAll<HTMLButtonElement>('[data-slot="plugin-account"] button')].find((b) => b.textContent === 'Sign out')!;

  it('shows the account this computer is signed in to, with Sign out', async () => {
    commands.channelAccount.mockResolvedValue(account('signed-in', '@ana'));
    const signIn = await mount();
    await flush();
    expect(status()).toBe('@ana');
    expect(signIn.hidden).toBe(true);
    expect(signOutButton().hidden).toBe(false);
    expect(commands.channelAccount).toHaveBeenCalledWith('substack');
  });

  it("shows only Sign in for a folder's account this computer has no session for", async () => {
    commands.channelAccount.mockResolvedValue(account('signed-out', '@ana'));
    const signIn = await mount();
    await flush();
    expect(status()).toBe('');
    expect(signIn.hidden).toBe(false);
    expect(signOutButton().hidden).toBe(true);
  });

  const failureSlot = () => host.querySelector('[data-slot="plugin-login-error"]')?.textContent;

  it.each([true, false])('says an account could not be checked, with Try again as its one button (bound: %s)', async (bound) => {
    commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'unread', name: bound ? '@ana' : null, bound, why: 'Threads could not be reached' } });
    const button = await mount();
    await flush();
    expect(status()).toBe(bound ? '@ana' : '');
    expect(failureSlot()).toBe("Couldn't check Substack");
    expect(button.textContent).toBe('Try again');
    expect(button.hidden).toBe(false);
    expect(signOutButton().hidden).toBe(true);
    commands.channelAccount.mockResolvedValue(account('signed-in', '@ana'));
    button.focus();
    button.click();
    await flush();
    expect(commands.connectAccount).not.toHaveBeenCalled();
    expect(status()).toBe('@ana');
    expect(failureSlot()).toBe('');
    expect(button.hidden).toBe(true);
    expect(document.activeElement).toBe(signOutButton());
  });

  it('offers Sign in once the check has failed again', async () => {
    commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'unread', name: '@ana', bound: true, why: 'HTTP 500' } });
    const button = await mount();
    await flush();
    button.click();
    await flush();
    expect(failureSlot()).toBe("Couldn't check Substack");
    expect(button.textContent).toBe('Sign in');
    expect(signOutButton().hidden).toBe(true);
    button.click();
    await flush();
    expect(commands.connectAccount).toHaveBeenCalledOnce();
  });

  it('offers no Sign out when an unread folder has no account', async () => {
    commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'unread', name: null, bound: false, why: null } });
    const signIn = await mount();
    await flush();
    expect(status()).toBe('');
    expect(failureSlot()).toBe('');
    expect(signIn.hidden).toBe(false);
    expect(signOutButton().hidden).toBe(true);
  });

  it('names no account when the channel gave no name, and never an id', async () => {
    commands.channelAccount.mockResolvedValue(account('signed-in', null));
    const signIn = await mount();
    await flush();
    expect(status()).toBe('Signed in');
    expect(signIn.hidden).toBe(true);
    expect(signOutButton().hidden).toBe(false);
    commands.channelAccount.mockResolvedValue(account('signed-out', null));
    await mount();
    await flush();
    expect(status()).toBe('');
  });

  it('takes a bound folder this window may not check at its binding', async () => {
    commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'unread', name: null, bound: true, why: null } });
    const signIn = await mount();
    await flush();
    expect(status()).toBe('Signed in');
    expect(signIn.hidden).toBe(true);
    expect(signOutButton().hidden).toBe(false);
  });

  it('shows a failed read as a failure, not as no account', async () => {
    commands.channelAccount.mockResolvedValue({ status: 'error', error: 'no folder open' });
    const signIn = await mount();
    await flush();
    expect(failureSlot()).toBe("Couldn't check Substack");
    expect(signIn.textContent).toBe('Try again');
    expect(signOutButton().hidden).toBe(true);
  });

  it('offers only Sign in when the folder has no account', async () => {
    const signIn = await mount({ config_values: { boundUserName: '@stale' } });
    await flush();
    expect(status()).toBe('');
    expect(signIn.hidden).toBe(false);
    expect(signOutButton().hidden).toBe(true);
  });

  it('goes busy on the press, signs out, and moves focus to Sign in', async () => {
    commands.channelAccount.mockResolvedValue(account('signed-in', '@ana'));
    const out = deferred<typeof ok>();
    commands.signOutAccount.mockReturnValue(out.promise);
    const signIn = await mount();
    await flush();
    const button = signOutButton();
    button.focus();
    button.click();
    expect(button.getAttribute('aria-busy')).toBe('true');
    expect(button.textContent).toBe('Signing out…');
    expect(commands.signOutAccount).toHaveBeenCalledWith('substack');
    commands.channelAccount.mockResolvedValue(account('no-account'));
    out.resolve(ok);
    await flush();
    expect(status()).toBe('');
    expect(signIn.hidden).toBe(false);
    expect(button.hidden).toBe(true);
    expect(document.activeElement).toBe(signIn);
  });

  it('redraws the row after a sign out that failed partway, and says which step failed', async () => {
    commands.channelAccount.mockResolvedValue(account('signed-in', '@ana'));
    commands.signOutAccount.mockResolvedValue({ status: 'error', error: 'the substack session was not cleared' });
    await mount();
    await flush();
    commands.channelAccount.mockResolvedValue(account('no-account'));
    signOutButton().click();
    await flush();
    expect(commands.channelAccount).toHaveBeenCalledTimes(2);
    expect(signOutButton().hidden).toBe(true);
    expect(showToast).toHaveBeenCalledWith(expect.objectContaining({ what: "Couldn't sign out of Substack: the substack session was not cleared" }));
  });

  it('stays busy for the whole login, then refreshes identity', async () => {
    const login = deferred<typeof ok>();
    commands.connectAccount.mockReturnValue(login.promise);
    const button = await mount();
    button.click();
    expect(button.getAttribute('aria-busy')).toBe('true');
    expect(button.textContent).toBe('Signing in…');
    expect(button.querySelector('[data-slot="plugin-login-spinner"]')).not.toBeNull();
    await flush();
    expect(commands.connectAccount).toHaveBeenCalledWith('substack', {});
    expect(button.getAttribute('aria-busy')).toBe('true');
    commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'signed-in', name: 'ana@example.org' } });
    login.resolve(ok);
    await flush();
    expect(host.querySelector('.moss-settings-connection-status')?.textContent).toBe('ana@example.org');
    expect(button.hidden).toBe(true);
    expect(button.hasAttribute('aria-busy')).toBe(false);
    expect(button.querySelector('[data-slot="plugin-login-spinner"]')).toBeNull();
  });

  it('starts the sign-in again on a press while it spins, and shows only the newest outcome', async () => {
    const abandoned = deferred<typeof ok>();
    const again = deferred<typeof ok>();
    commands.connectAccount.mockReturnValueOnce(abandoned.promise).mockReturnValueOnce(again.promise);
    const button = await mount();
    button.click();
    await flush();
    button.click();
    await flush();
    expect(commands.connectAccount).toHaveBeenCalledTimes(2);
    expect(button.querySelectorAll('[data-slot="plugin-login-spinner"]')).toHaveLength(1);
    button.dispatchEvent(new MouseEvent('click', { detail: 2 }));
    await flush();
    expect(commands.connectAccount).toHaveBeenCalledTimes(2);
    abandoned.resolve({ status: 'error', error: { kind: 'said', message: 'sign-in cancelled' } } as never);
    await flush();
    expect(button.textContent).toBe('Signing in…');
    expect(host.querySelector('[data-slot="plugin-login-error"]')?.textContent).toBe('');
    commands.channelAccount.mockResolvedValue({ status: 'ok', data: { state: 'signed-in', name: 'ana@example.org' } });
    again.resolve(ok);
    await flush();
    expect(host.querySelector('.moss-settings-connection-status')?.textContent).toBe('ana@example.org');
    expect(button.hasAttribute('aria-busy')).toBe(false);
  });

  it.each(['error result', 'rejection'])('offers an inline retry after %s', async (kind) => {
    if (kind === 'rejection') commands.connectAccount.mockRejectedValueOnce(new Error("'set_plugin_secret' refused"));
    else commands.connectAccount.mockResolvedValueOnce({ status: 'error', error: { kind: 'unsaid' } });
    const button = await mount();
    button.click();
    await flush();
    expect(button.textContent).toBe('Try again');
    expect(button.disabled).toBe(false);
    expect(host.querySelector('[data-slot="plugin-login-error"]')?.textContent).toBe("Couldn't sign in to Substack");
    button.click();
    await flush();
    expect(commands.connectAccount).toHaveBeenCalledTimes(2);
    expect(button.textContent).toBe('Sign in');
    expect(host.querySelector('[data-slot="plugin-login-error"]')?.textContent).toBe('');
  });

  it('returns quietly on a dismissed login with no binding', async () => {
    const button = await mount();
    button.click();
    await flush();
    expect(button.textContent).toBe('Sign in');
    expect(host.querySelector('.moss-settings-connection-status')?.textContent).toBe('');
    expect(host.querySelector('[role="status"]')?.textContent).toBe('');
  });

  it('shows only the icon in the account slot when login is unsupported', async () => {
    await mount({ login_capable: false, config_values: { boundUserName: 'stale' } });
    const account = host.querySelector('[data-slot="plugin-account"]')!;
    expect(account.children).toHaveLength(1);
    expect(account.querySelector('button')).toBeNull();
    expect(account.textContent).not.toContain('stale');
  });

  it('ignores late login and icon responses after unmount', async () => {
    const login = deferred<typeof ok>();
    const icon = deferred<{ status: string; data: string }>();
    commands.connectAccount.mockReturnValue(login.promise);
    commands.getChannelIcon.mockReturnValue(icon.promise);
    const button = await mount();
    const account = host.firstElementChild!;
    button.click();
    await flush();
    section.unmount();
    login.resolve(ok);
    icon.resolve({ status: 'ok', data: '<svg/>' });
    await flush();
    expect(commands.getPluginState).toHaveBeenCalledTimes(1);
    expect(account.querySelector('svg')).toBeNull();
    expect(host.children).toHaveLength(0);
    expect(host.hasAttribute('data-plugin-settings')).toBe(false);
  });
});
