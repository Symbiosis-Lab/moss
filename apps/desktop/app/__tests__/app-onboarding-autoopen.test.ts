/**
 * Tests for the onboarding auto-open one-shot latch.
 *
 * `openEditorForOnboarding` fires on every empty-build completion. The
 * latch (`onboardingAutoOpenedFolder`) makes it open AT MOST ONCE per
 * opened folder, so a user who deliberately closes the editor on a
 * still-empty folder isn't fought by the next empty rebuild. The latch
 * resets on a genuine folder change, so a DIFFERENT empty folder still
 * gets its initial auto-open.
 *
 * The folder identity is read from `getBuildConfig().folder_path`
 * (authoritative, injected at window-build time), so these tests drive
 * the latch by swapping that mock's return value.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

// ---------------------------------------------------------------------------
// Mock getBuildConfig so we can control the "current folder" the latch keys on.
// ---------------------------------------------------------------------------
const { mockGetBuildConfig } = vi.hoisted(() => ({
  mockGetBuildConfig: vi.fn(),
}));

vi.mock('../bindings', () => ({
  commands: {
    getDeployConfig: vi.fn().mockResolvedValue({ status: 'error', error: 'unused' }),
    getDeploymentStatus: vi.fn().mockResolvedValue({ status: 'error' }),
    getDomainStatus: vi.fn().mockResolvedValue({ status: 'error' }),
    browserPanelOpen: vi.fn().mockResolvedValue(null),
  },
}));

vi.mock('@symbiosis-lab/moss-ui/ui/log', () => ({
  uiEvent: vi.fn(),
  info: vi.fn(), warn: vi.fn(), error: vi.fn(), debug: vi.fn(),
}));
vi.mock('../platform/invoke', () => ({ invoke: vi.fn() }));
vi.mock('../platform/listen', () => ({ listen: vi.fn(), emit: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: vi.fn().mockReturnValue({ onCloseRequested: vi.fn(), onResized: vi.fn() }) }));
vi.mock('../platform/build', () => ({
  getBuildConfig: mockGetBuildConfig,
}));
vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => ({ PreviewManager: vi.fn().mockImplementation(() => ({ initialize: vi.fn(), refresh: vi.fn(), navigateTo: vi.fn(), getCurrentUrl: vi.fn().mockReturnValue(null), setOnEmptyFolder: vi.fn(), setEditsOnPreview: vi.fn() })) }));
vi.mock('../workflows/publication/publication-manager', () => ({ PublicationManager: vi.fn().mockImplementation(() => ({ initialize: vi.fn() })) }));
vi.mock('../settings/settings-modal', () => ({ SettingsModal: vi.fn() }));
vi.mock('../settings/sections/deployment', () => ({ DeploymentSection: vi.fn(), _resetAssignableDomainsCache: vi.fn() }));
vi.mock('../settings/sections/plugin', () => ({ PluginSection: vi.fn() }));
vi.mock('../settings/sections/plugin-catalog', () => ({ PluginCatalogSection: vi.fn() }));
vi.mock('../settings/sections/subscribers', () => ({ SubscribersSection: vi.fn() }));
vi.mock('../settings/sections/analytics', () => ({ AnalyticsSection: vi.fn() }));
vi.mock('../settings/sections/services', () => ({ ServicesSection: vi.fn() }));
vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => ({ initializeLinkHandler: vi.fn() }));
vi.mock('../divider', () => ({
  initializeDivider: vi.fn(), showDivider: vi.fn(), hideDivider: vi.fn(),
  getDividerPosition: vi.fn(), updateDividerPosition: vi.fn(),
  // Default: no panel open. The onboarding-defer test below flips this true to
  // assert openEditorForOnboarding skips while the login browser-panel owns the slot.
  isDividerOpen: vi.fn().mockReturnValue(false),
  setOnSnapClose: vi.fn(), setOnSnapFull: vi.fn(), setOnEdgeRestore: vi.fn(), resyncActionPanelEdge: vi.fn(),
}));
vi.mock('../action-panel-titlebar', () => ({
  showActionPanelTitlebar: vi.fn(),
  hideActionPanelTitlebar: vi.fn(),
}));
vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({ eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }, Events: {} }));
vi.mock("@symbiosis-lab/moss-ui/ui/editor/action-panel-manager", () => ({ ActionPanelManager: vi.fn().mockImplementation(() => ({})) }));
vi.mock("@symbiosis-lab/moss-ui/ui/editor/editor-panel-view", () => ({ EditorPanelView: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/components/tooltip', () => ({ initTooltips: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager', () => ({
  showToast: vi.fn(), showAck: vi.fn(), showOrUpdateToast: vi.fn(), updateToast: vi.fn(),
  removeToastById: vi.fn(), _clearTrackedToasts: vi.fn(),
}));

import { MossApp } from '../app';
import { commands } from '../bindings';
import { isDividerOpen } from '../divider';

// ---------------------------------------------------------------------------
// Test harness: an app whose action panel + editor are mocked so we can
// observe switchTo() calls and control getCurrentView()'s return value.
// ---------------------------------------------------------------------------
type Anyfields = Record<string, unknown>;

function makeApp(folder: string | null) {
  mockGetBuildConfig.mockReturnValue(
    folder === null ? null : { folder_path: folder, auto_serve: false, target_file: null },
  );
  const app = new MossApp();
  let currentView: unknown = null;
  const editorPanelView = { setNode: vi.fn() };
  const switchTo = vi.fn().mockImplementation(() => {
    currentView = editorPanelView;
    return true;
  });
  const actionPanelManager = {
    getCurrentView: () => currentView,
    switchTo,
  };
  (app as unknown as Anyfields).actionPanelManager = actionPanelManager;
  (app as unknown as Anyfields).editorPanelView = editorPanelView;
  (app as unknown as Anyfields).activeFolderPath = folder;

  const call = () =>
    (app as unknown as { openEditorForOnboarding(): Promise<void> }).openEditorForOnboarding();
  const closePanel = () => { currentView = null; };
  const setFolder = (f: string) => {
    mockGetBuildConfig.mockReturnValue({ folder_path: f, auto_serve: false, target_file: null });
    (app as unknown as Anyfields).activeFolderPath = f;
    // A real folder switch (build-config-changed handler) resets BOTH the
    // one-shot latch and the in-flight mount guard.
    (app as unknown as Anyfields).onboardingAutoOpenedFolder = null;
    (app as unknown as Anyfields).onboardingMounting = false;
  };
  return { app, switchTo, call, closePanel, setFolder };
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe('openEditorForOnboarding one-shot latch', () => {
  it('opens the editor on the first empty-build completion', async () => {
    const { switchTo, call } = makeApp('/site-a');
    await call();
    expect(switchTo).toHaveBeenCalledTimes(1);
  });

  it('does NOT reopen after the user deliberately closes the editor (same folder)', async () => {
    const { switchTo, call, closePanel } = makeApp('/site-a');
    await call();                       // initial auto-open
    expect(switchTo).toHaveBeenCalledTimes(1);
    closePanel();                 // user closes editor on still-empty folder
    await call();                       // next empty rebuild
    await call();                       // and another
    // Latch armed for /site-a → no reopen.
    expect(switchTo).toHaveBeenCalledTimes(1);
  });

  it('arms only when the panel is free, so a deferred open still fires once the panel frees', async () => {
    // Build an app whose panel starts busy (foreign view present).
    mockGetBuildConfig.mockReturnValue({ folder_path: '/site-a', auto_serve: false, target_file: null });
    const app = new MossApp();
    let currentView: unknown = { foreign: true }; // a plugin view occupies the panel
    const editorPanelView = { setNode: vi.fn() };
    const switchTo = vi.fn().mockImplementation(() => { currentView = editorPanelView; return true; });
    (app as unknown as Anyfields).actionPanelManager = { getCurrentView: () => currentView, switchTo };
    (app as unknown as Anyfields).editorPanelView = editorPanelView;
    (app as unknown as Anyfields).activeFolderPath = '/site-a';
    const call = () => (app as unknown as { openEditorForOnboarding(): Promise<void> }).openEditorForOnboarding();

    await call(); // panel busy → defer, do NOT arm
    expect(switchTo).toHaveBeenCalledTimes(0);

    currentView = null; // plugin view closed; panel now free
    await call(); // pending initial auto-open fires
    expect(switchTo).toHaveBeenCalledTimes(1);
  });

  it('opens again for a DIFFERENT empty folder after a folder switch', async () => {
    const { switchTo, call, closePanel, setFolder } = makeApp('/site-a');
    await call();                       // auto-open for /site-a
    closePanel();                 // user closes it
    await call();                       // no reopen for /site-a
    expect(switchTo).toHaveBeenCalledTimes(1);

    setFolder('/site-b');         // genuine folder switch resets the latch
    await call();                       // initial auto-open for /site-b
    expect(switchTo).toHaveBeenCalledTimes(2);
  });
});

// ---------------------------------------------------------------------------
// Watch-mode burst regression (repeated reopen + duplicate webview).
//
// In watch mode the preview re-completes "empty" on EVERY file-watch rebuild,
// so `onEmptyFolder` → `openEditorForOnboarding` fires repeatedly. The mount
// (`editorPanelView.mount()` via `switchTo`) is async and not awaited; if it
// FAILS, the production `onMountError` closure clears the panel's current view.
// Pre-fix, the next empty rebuild then slipped past the getCurrentView() guard
// and reopened — racing the Rust action-panel creation and duplicating the
// `action-panel` webview. The fix: an in-flight guard (`onboardingMounting`)
// held across mount failures and released only on a genuine folder change.
//
// This harness models the failure path by clearing currentView the way
// `onMountError` does, then asserting the next rebuilds do NOT re-trigger
// `switchTo` (i.e. mount is invoked at most once across the burst).
// ---------------------------------------------------------------------------
type Any = Record<string, unknown>;

function makeBurstApp(folder: string) {
  mockGetBuildConfig.mockReturnValue({ folder_path: folder, auto_serve: false, target_file: null });
  const app = new MossApp();
  let currentView: unknown = null;
  const editorPanelView = { setNode: vi.fn() };
  // switchTo === a mount attempt. Set the view synchronously like the real
  // ActionPanelManager does, then return true.
  const switchTo = vi.fn().mockImplementation(() => { currentView = editorPanelView; return true; });
  (app as unknown as Any).actionPanelManager = { getCurrentView: () => currentView, switchTo };
  (app as unknown as Any).editorPanelView = editorPanelView;
  (app as unknown as Any).activeFolderPath = folder;

  const fire = () => (app as unknown as { openEditorForOnboarding(): Promise<void> }).openEditorForOnboarding();
  // Reproduce what the production onMountError closure does on mount failure:
  // revert the current view (the phantom panel) WITHOUT touching the latch or
  // the in-flight guard.
  const failMount = () => { currentView = null; };
  // A real folder switch (build-config-changed) resets both guards.
  const switchFolder = (f: string) => {
    mockGetBuildConfig.mockReturnValue({ folder_path: f, auto_serve: false, target_file: null });
    (app as unknown as Any).activeFolderPath = f;
    (app as unknown as Any).onboardingAutoOpenedFolder = null;
    (app as unknown as Any).onboardingMounting = false;
    currentView = null;
  };
  return { app, switchTo, fire, failMount, switchFolder };
}

describe('openEditorForOnboarding watch-mode burst', () => {
  it('mounts at most once across many empty-build completions (watch rebuilds)', async () => {
    const { switchTo, fire } = makeBurstApp('/site-a');
    for (let i = 0; i < 18; i++) await fire(); // simulate the live 18 empty completions
    expect(switchTo).toHaveBeenCalledTimes(1);
  });

  it('does NOT reopen when every mount fails and rebuilds keep firing', async () => {
    const { switchTo, fire, failMount } = makeBurstApp('/site-a');
    for (let i = 0; i < 18; i++) {
      await fire();        // empty completion → attempt mount
      failMount();   // mount rejects → onMountError clears the view
    }
    // In-flight guard stays armed across failures → only the first attempt ran.
    expect(switchTo).toHaveBeenCalledTimes(1);
  });

  it('does NOT reopen after a deliberate close + another empty completion', async () => {
    const { switchTo, fire, failMount } = makeBurstApp('/site-a');
    await fire();                       // initial auto-open
    expect(switchTo).toHaveBeenCalledTimes(1);
    failMount();                  // simulate the panel being torn down (close)
    await fire();                       // next watch rebuild on still-empty folder
    await fire();
    expect(switchTo).toHaveBeenCalledTimes(1);
  });

  it('reopens for a genuinely different folder after the guards reset', async () => {
    const { switchTo, fire, switchFolder } = makeBurstApp('/site-a');
    await fire();
    expect(switchTo).toHaveBeenCalledTimes(1);
    switchFolder('/site-b');      // build-config-changed resets latch + in-flight
    await fire();
    expect(switchTo).toHaveBeenCalledTimes(2);
  });

  it('defers (does NOT mount) while a browser-panel owns the slot — empty-folder Matters login', async () => {
    // Empty-folder Matters install opens the login browser-panel (which registers
    // no PanelView, so getCurrentView() stays null) and THEN the empty build
    // completes. Without the isDividerOpen() guard the onboarding editor would
    // mount at y:0 over the login, occluding the login chrome bar + failure overlay.
    const { switchTo, fire } = makeBurstApp('/site-a');
    vi.mocked(isDividerOpen).mockReturnValue(true); // login browser-panel owns the slot
    await fire();
    expect(switchTo).not.toHaveBeenCalled();        // deferred, no occlusion
    // It is a defer, not a latch: once login closes (panel frees up), the next
    // empty rebuild (or the matters ReturnToEditor event) opens the onboarding editor.
    vi.mocked(isDividerOpen).mockReturnValue(false);
    await fire();
    expect(switchTo).toHaveBeenCalledTimes(1);
  });

  it('defers while the browser panel holds the slot unseen — the import door\'s Ghost sign-in', async () => {
    // An import door's new folder opens a fresh shell, and Ghost's sign-in opens
    // before that shell listens: the divider never opened for it. Mounting here
    // would close the sign-in and cancel the import.
    const { switchTo, fire } = makeBurstApp('/site-a');
    vi.mocked(commands.browserPanelOpen).mockResolvedValueOnce({ state: "ready", panel: { width: 440, title: "Ghost", login: "ghost", hides_edit: true, shows_plugin_titlebar: true, is_below_titlebar: true, cover: null } });
    await fire();
    expect(switchTo).not.toHaveBeenCalled();
    await fire();
    expect(switchTo).toHaveBeenCalledTimes(1);
  });
});
