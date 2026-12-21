/**
 * Boot coverage for launcher.ts's own-titlebar wiring.
 *
 * launcher.ts's init() calls applyOwnTitlebarClass() (utils/fullscreen-class.ts)
 * once, as a module-level side effect (init() runs immediately on import — see
 * the readyState check at the file's tail). Every heavier dependency is
 * mocked so importing the module needs no Tauri runtime or real canvas;
 * utils/kbd-label (isMacPlatform, applyOwnTitlebarClass's own dependency) is
 * left real, driven by a mocked navigator.platform — mirroring
 * utils/__tests__/kbd-label.test.ts's withPlatform helper. This fails red if
 * the applyOwnTitlebarClass() call inside init() is ever deleted: the body
 * never gets the class under a mocked-mac UA.
 *
 * No "leaves it off elsewhere" case: jsdom already defaults to a non-mac
 * platform, so that case passes whether or not the call site exists — it
 * proves nothing about the wiring. The setter's own off-mac behavior is
 * covered by fullscreen-class.test.ts's applyOwnTitlebarClass suite.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

vi.mock('@symbiosis-lab/moss-ui/ui/lib/install-log-bridge', () => ({ installLogBridge: vi.fn() }));
vi.mock('../../platform/invoke', () => ({ invoke: vi.fn().mockResolvedValue(null) }));
vi.mock('../../platform/listen', () => ({ listen: vi.fn().mockResolvedValue(vi.fn()), emit: vi.fn().mockResolvedValue(undefined) }));
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/index', () => ({
  t: (k: string) => k,
  getLocale: () => 'en',
  onLocaleChange: vi.fn(),
}));
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/locale-detect', () => ({ initLocale: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/live-locale', () => ({
  installLocaleReactivity: vi.fn().mockResolvedValue(undefined),
}));
vi.mock('@symbiosis-lab/moss-blueprint-grid', () => ({ startBlueprintGrid: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/components/tooltip', () => ({ initTooltips: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/shared/theme', () => ({ followTheme: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/utils/edit-history', () => ({ initEditHistoryMenu: vi.fn() }));
vi.mock('../app-settings', () => ({
  wireSettingsButton: vi.fn(),
  handleLauncherKeydown: vi.fn(),
  isAppSettingsOpen: vi.fn().mockReturnValue(false),
  showAppSettings: vi.fn(),
}));
vi.mock('../../feedback/app-feedback', () => ({
  mountAppFeedback: vi.fn().mockResolvedValue(undefined),
}));

/** jsdom reports a Linux platform, so mac has to be simulated. */
function withPlatform(value: string): void {
  Object.defineProperty(navigator, 'platform', { value, configurable: true });
}

/** Minimal DOM init() touches — every query is null-guarded except none of
 *  these need to exist for init() to complete without throwing, but a
 *  realistic shape keeps applyStaticStrings()'s branches exercised. */
function setupDOM(): void {
  document.body.innerHTML = `
    <main class="launcher">
      <header class="launcher__bar">
        <span class="launcher__title"><span class="moss-wordmark"></span></span>
        <button id="launcher-settings-button"></button>
      </header>
      <button id="launcher-pick-button"></button>
      <div id="launcher-status"></div>
    </main>
  `;
}

describe('launcher.ts boot — own-titlebar', () => {
  beforeEach(() => {
    vi.resetModules();
    document.body.innerHTML = '';
    setupDOM();
  });

  afterEach(() => {
    delete (navigator as Navigator & { userAgentData?: unknown }).userAgentData;
  });

  it('adds body.own-titlebar under a mocked-mac UA', async () => {
    withPlatform('MacIntel');
    await import('../launcher');
    expect(document.body.classList.contains('own-titlebar')).toBe(true);
  });
});

describe('launcher.ts boot — the host record', () => {
  beforeEach(() => {
    vi.resetModules();
    setupDOM();
  });

  it('fills the host before its UI reads it', async () => {
    await import('../launcher');
    const { host } = await import('@symbiosis-lab/moss-ui/ui/host');
    expect(host.engine).toBeDefined();
    expect(host.editorPanel).toBeDefined();
  });
});

describe('launcher.ts boot — reload keys', () => {
  beforeEach(() => {
    vi.resetModules();
    setupDOM();
  });

  it('refreshes the preview instead of reloading the launcher', async () => {
    await import('../launcher');
    const { emit } = await import('../../platform/listen');
    const event = new KeyboardEvent('keydown', { key: 'r', ctrlKey: true, bubbles: true, cancelable: true });
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(emit).toHaveBeenCalledWith('refresh-preview');
  });
});

describe('launcher.ts — one open at a time', () => {
  beforeEach(() => {
    vi.resetModules();
    setupDOM();
  });

  it('ignores a second gesture while the first is still opening', async () => {
    const { exclusive } = await import('../launcher');
    let finish: () => void = () => {};
    const first = vi.fn(() => new Promise<void>((r) => { finish = r; }));
    const second = vi.fn(async () => {});
    const opening = exclusive(first);
    expect(await exclusive(second)).toBeUndefined();
    expect(second).not.toHaveBeenCalled();
    finish();
    await opening;
    await exclusive(second);
    expect(second).toHaveBeenCalledTimes(1);
  });
});
