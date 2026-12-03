import { describe, test, expect, beforeEach, afterEach, vi } from 'vitest';
vi.mock('../platform/invoke', () => ({ invoke: vi.fn() }));
vi.mock('../platform/site-creation', () => ({ cancelGhostImport: vi.fn() }));
import { invoke } from '../platform/invoke';
import { cancelGhostImport } from '../platform/site-creation';
import { showActionPanelTitlebar, hideActionPanelTitlebar, isLoginChromeActive,
  refreshActionPanelChrome, dismissLoginPanel, closeBrowserPanel } from '../action-panel-titlebar';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { PanelChrome } from '../platform/action-panel';

const state = (host = 'accounts.example.org', secure = true): PanelChrome => ({
  revision: 1, address: { host, secure, display: `${secure ? 'https' : 'http'}://${host}/login` },
  name: 'Plugin', plugin_icon: '<svg id="plugin-mark"/>', favicon: 'https://example.org/icon.png',
});
const flush = async () => { await Promise.resolve(); await Promise.resolve(); };
const label = () => document.querySelector('.moss-panel-chrome__label')?.textContent;

describe('action panel toolbar', () => {
  beforeEach(() => {
    hideActionPanelTitlebar();
    vi.useFakeTimers();
    vi.clearAllMocks();
    document.body.innerHTML = '<div id="moss-titlebar-plugin-section"></div><div id="moss-titlebar-divider"></div>';
    vi.mocked(invoke).mockResolvedValue(state());
  });
  afterEach(() => {
    hideActionPanelTitlebar();
    vi.useRealTimers();
    vi.restoreAllMocks();
    setLocale('en');
  });

  test('shows the native host, secure lock and read-only address with no history controls', async () => {
    showActionPanelTitlebar('Page-controlled title', 'matters');
    await flush();
    expect(label()).toBe('accounts.example.org');
    expect(document.querySelector('[data-secure="true"]')).not.toBeNull();
    expect(document.querySelector('.moss-panel-chrome__label')?.getAttribute('data-tooltip')).toBe('https://accounts.example.org/login');
    expect(document.querySelector('input, [contenteditable], a')).toBeNull();
    expect([...document.querySelectorAll('button')].map(b => b.getAttribute('aria-label'))).toEqual(['Reload', 'Toggle full width']);
    expect(document.querySelector('[role="toolbar"]')?.hasAttribute('data-tauri-drag-region')).toBe(true);
  });

  test('navigation updates the host and HTTP shows an open lock and Not secure', async () => {
    showActionPanelTitlebar('Matters');
    await flush();
    vi.mocked(invoke).mockResolvedValue(state('writer.example.net', false));
    refreshActionPanelChrome();
    expect(label()).toBe('accounts.example.org');
    expect(document.querySelector('[data-secure="true"]')).not.toBeNull();
    await flush();
    expect(label()).toBe('writer.example.net');
    const security = document.querySelector('[data-secure="false"]');
    expect(security?.textContent).toContain('Not secure');
    expect(security?.querySelector('path')?.getAttribute('d')).toBe('M16 10V7a4 4 0 0 0-8 0');
  });

  test('iframe and failed provisional invalidations preserve the displayed address and lock', async () => {
    showActionPanelTitlebar('Plugin');
    await flush();
    for (const reason of ['iframe', 'failed provisional']) {
      let resolve!: (value: PanelChrome) => void;
      vi.mocked(invoke).mockReturnValueOnce(new Promise(r => { resolve = r; }));
      refreshActionPanelChrome();
      expect(label(), reason).toBe('accounts.example.org');
      expect(document.querySelector('[data-secure="true"]'), reason).not.toBeNull();
      expect(document.querySelector('.moss-panel-chrome__label')?.getAttribute('data-tooltip'))
        .toBe('https://accounts.example.org/login');
      resolve(state());
      await flush();
      expect(label()).toBe('accounts.example.org');
    }
  });

  test('same-document pushState refreshes the address tooltip on the next native poll', async () => {
    showActionPanelTitlebar('Plugin');
    await flush();
    const next = state();
    next.revision++;
    next.address!.display = 'https://accounts.example.org/settings';
    vi.mocked(invoke).mockResolvedValue(next);
    await vi.advanceTimersByTimeAsync(1000);
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(label()).toBe('accounts.example.org');
    expect(document.querySelector('[data-secure="true"]')).not.toBeNull();
    expect(document.querySelector('.moss-panel-chrome__label')?.getAttribute('data-tooltip'))
      .toBe('https://accounts.example.org/settings');
  });

  test('favicon replaces the plugin fallback only after loading; late loads cannot replace the new page', async () => {
    const images: HTMLImageElement[] = [];
    const create = document.createElement.bind(document);
    vi.spyOn(document, 'createElement').mockImplementation(((tag: string) => {
      const el = create(tag);
      if (tag === 'img') images.push(el as HTMLImageElement);
      return el;
    }) as typeof document.createElement);
    showActionPanelTitlebar('Plugin');
    await flush();
    const old = images.find(i => i.src === 'https://example.org/icon.png')!;
    expect(document.querySelector('.moss-panel-chrome__mark img')?.getAttribute('src')).toContain('data:image/svg+xml');
    old.dispatchEvent(new Event('load'));
    expect(document.querySelector('.moss-panel-chrome__mark img')).toBe(old);
    vi.mocked(invoke).mockResolvedValue({ ...state('next.test'), revision: 2, favicon: 'https://next.test/icon.svg' });
    refreshActionPanelChrome();
    await flush();
    old.dispatchEvent(new Event('load'));
    expect(document.querySelector('.moss-panel-chrome__mark img')).not.toBe(old);
    const next = images.find(i => i.src === 'https://next.test/icon.svg')!;
    next.dispatchEvent(new Event('error'));
    expect(document.querySelector('.moss-panel-chrome__mark img')?.getAttribute('src')).toContain('data:image/svg+xml');
  });

  test('a favicon link mutation on the same page is read on the next poll', async () => {
    const images: HTMLImageElement[] = [];
    const create = document.createElement.bind(document);
    vi.spyOn(document, 'createElement').mockImplementation(((tag: string) => {
      const element = create(tag);
      if (tag === 'img') images.push(element as HTMLImageElement);
      return element;
    }) as typeof document.createElement);
    showActionPanelTitlebar('Plugin');
    await flush();
    vi.mocked(invoke).mockResolvedValue({ ...state(), favicon: 'https://example.org/new.ico' });
    await vi.advanceTimersByTimeAsync(1000);
    expect(invoke).toHaveBeenCalledTimes(2);
    const changed = images.find(image => image.src === 'https://example.org/new.ico')!;
    expect(changed).toBeDefined();
    changed.dispatchEvent(new Event('load'));
    expect(document.querySelector('.moss-panel-chrome__mark img')).toBe(changed);
  });

  test('plugin pages show the host-provided plugin name and mark without a security claim', async () => {
    vi.mocked(invoke).mockResolvedValue({ ...state(), address: null, name: 'Real plugin' });
    showActionPanelTitlebar('Loading');
    await flush();
    expect(label()).toBe('Real plugin');
    expect(document.querySelector('[data-secure]')).toBeNull();
    expect(document.querySelector('.moss-panel-chrome__mark img')?.getAttribute('src')).toContain('plugin-mark');
  });

  test('the toolbar has no close button: dragging the panel shut closes it', async () => {
    showActionPanelTitlebar('Plugin');
    await flush();
    expect(document.querySelector('[data-action="close"]')).toBeNull();
    expect([...document.querySelectorAll<HTMLElement>('.moss-panel-chrome button')].map(b => b.dataset.action)).toEqual(['reload', 'show-preview']);
  });

  test('reload uses the native action; close preserves Matters dismissal semantics', async () => {
    showActionPanelTitlebar('Matters', 'matters');
    await flush();
    vi.mocked(invoke).mockResolvedValue(undefined);
    document.querySelector<HTMLButtonElement>('[data-action="reload"]')!.click();
    expect(invoke).toHaveBeenCalledWith('browser_chrome_action', { action: 'reload' });
    closeBrowserPanel();
    expect(invoke).toHaveBeenCalledWith('set_login_dismissed', { pluginId: 'matters' });
    expect(invoke).toHaveBeenCalledWith('browser_chrome_action', { action: 'close' });
  });

  test('non-login close does not set a login dismissal', async () => {
    showActionPanelTitlebar('Plugin');
    await flush();
    closeBrowserPanel();
    expect(invoke).toHaveBeenCalledWith('browser_chrome_action', { action: 'close' });
    expect(invoke).not.toHaveBeenCalledWith('set_login_dismissed', expect.anything());
  });

  test('Ghost keeps Public site only and cancel, with no Matters dismissal', async () => {
    showActionPanelTitlebar('Ghost', 'ghost');
    await flush();
    expect(isLoginChromeActive()).toBe(true);
    const fallback = document.querySelector<HTMLButtonElement>('.moss-panel-chrome__public')!;
    expect(fallback.textContent).toBe('Public site only');
    fallback.click();
    expect(cancelGhostImport).toHaveBeenLastCalledWith(true);
    vi.mocked(invoke).mockClear();
    closeBrowserPanel();
    expect(cancelGhostImport).toHaveBeenLastCalledWith();
    dismissLoginPanel();
    expect(invoke).not.toHaveBeenCalled();
  });

  test('navigation invalidation discards an in-flight metadata response before reading again', async () => {
    let resolveOld!: (value: PanelChrome) => void;
    let resolveNext!: (value: PanelChrome) => void;
    vi.mocked(invoke)
      .mockReturnValueOnce(new Promise(r => { resolveOld = r; }))
      .mockReturnValueOnce(new Promise(r => { resolveNext = r; }));
    showActionPanelTitlebar('Waiting');
    refreshActionPanelChrome();
    resolveOld(state('stale.test'));
    await flush();
    expect(label()).toBe('Waiting');
    expect(document.querySelector('[data-secure]')).toBeNull();
    resolveNext(state('new.test'));
    await flush();
    expect(label()).toBe('new.test');
  });

  test('a late read after close or replacement cannot repaint the strip', async () => {
    let resolve!: (value: PanelChrome) => void;
    vi.mocked(invoke).mockReturnValueOnce(new Promise(r => { resolve = r; }));
    showActionPanelTitlebar('Old');
    hideActionPanelTitlebar();
    showActionPanelTitlebar('New');
    await flush();
    resolve(state('stale.test'));
    await flush();
    expect(label()).toBe('accounts.example.org');
    hideActionPanelTitlebar();
    expect(vi.getTimerCount()).toBe(0);
    expect(isLoginChromeActive()).toBe(false);
  });

  test('toolbar actions use the app locale', () => {
    setLocale('zh-hans');
    showActionPanelTitlebar('Matters', 'matters');
    expect(document.querySelector('[role="toolbar"]')?.getAttribute('aria-label')).toBe('面板');
    expect(document.querySelector('[data-action="reload"]')?.getAttribute('aria-label')).toBe('重新载入');
  });
});
