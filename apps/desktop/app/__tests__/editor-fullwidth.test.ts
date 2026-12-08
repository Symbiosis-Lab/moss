/**
 * Tests for full-width editor event wiring in MossApp.
 *
 * Validates that:
 * - enterFullWidthEditor() calls invoke('set_panel_full_width', { full: true })
 * - exitFullWidthEditor() calls invoke('set_panel_full_width', { full: false })
 * - app.ts listens for editor:request-full-width and editor:request-split events
 * - After enter/exit, emits editor:full-width-changed with { fullWidth: boolean }
 */

import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';
import type { Mock } from 'vitest';
import { mocks } from './helpers/moss-app-mocks';

// ---------------------------------------------------------------------------
// vi.hoisted() — variables referenced inside vi.mock() factories
// ---------------------------------------------------------------------------
const {
  eventCallbacks,
  mockInvoke,
  mockEmit,
  mockGetCurrentView,
  mockEditorPanelViewInstance,
  mockSettingsOpen,
} = vi.hoisted(() => ({
  eventCallbacks: new Map<string, Function>(),
  mockInvoke: vi.fn().mockResolvedValue(null),
  mockEmit: vi.fn().mockResolvedValue(undefined),
  mockGetCurrentView: vi.fn().mockReturnValue(null),
  mockEditorPanelViewInstance: {},
  mockSettingsOpen: vi.fn(),
}));

// The modal itself is stubbed: these tests ask WHEN settings opens and what
// the layout does first, not what the modal renders.
vi.mock('../settings/settings-modal', () => ({
  SettingsModal: vi.fn().mockImplementation(() => ({
    open: mockSettingsOpen,
    close: vi.fn(),
    destroy: vi.fn(),
    isOpen: vi.fn().mockReturnValue(false),
    activateSection: vi.fn().mockResolvedValue(undefined),
    registerSection: vi.fn(),
    unregisterSection: vi.fn(),
    hasSection: vi.fn().mockReturnValue(false),
    getTabs: vi.fn().mockReturnValue({ updateDot: vi.fn() }),
  })),
}));

// ---------------------------------------------------------------------------
// Mock modules
// ---------------------------------------------------------------------------
vi.mock('../platform/listen', () => ({
  listen: vi.fn().mockImplementation((event: string, cb: Function) => {
    eventCallbacks.set(event, cb);
    return Promise.resolve(vi.fn()); // unlisten handle
  }),
  emit: mockEmit,
}));

vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => ({
  PreviewManager: vi.fn().mockImplementation(() => ({
    initialize: vi.fn().mockResolvedValue(undefined),
    getCurrentUrl: vi.fn().mockReturnValue(null),
    refresh: vi.fn(),
    startBuild: vi.fn().mockResolvedValue(undefined),
    setOnEmptyFolder: vi.fn(),
    setEditsOnPreview: vi.fn(),
  })),
}));

vi.mock('../workflows/deploy/deploy-handler', () => ({
  DeployHandler: vi.fn().mockImplementation(() => ({
    updateFolderPath: vi.fn(),
    drainPublishVerdict: vi.fn().mockResolvedValue(undefined),
  })),
}));

vi.mock('../workflows/publication/publication-manager', () => ({
  PublicationManager: vi.fn().mockImplementation(() => ({
    setFolderPath: vi.fn(),
    setSettingsClickHandler: vi.fn(),
    setPublishNow: vi.fn(),
    loadPluginButtons: vi.fn().mockResolvedValue(undefined),
    reloadPlugins: vi.fn().mockResolvedValue(undefined),
    initialize: vi.fn().mockResolvedValue(undefined),
  })),
}));

vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock('../platform/invoke', () => ({
  invoke: mockInvoke,
}));

vi.mock('@tauri-apps/plugin-log', () => ({
  info: vi.fn(),
  warn: vi.fn(),
  error: vi.fn(),
  debug: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

vi.mock('../platform/build', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getBuildConfig: vi.fn().mockReturnValue({ folder_path: "/test/folder" }),
}));



vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => ({
  initializeLinkHandler: vi.fn(),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/preview/path-matcher", () => ({
  extractPathFromUrl: vi.fn().mockReturnValue(null),
}));

vi.mock('../divider', () => ({
  initializeDivider: vi.fn(),
  isDividerOpen: vi.fn().mockReturnValue(false),
  showDivider: vi.fn(),
  hideDivider: vi.fn(),
  getDividerPosition: vi.fn().mockReturnValue(500),
  updateDividerPosition: vi.fn(),
  setOnSnapClose: vi.fn(),
  setOnSnapFull: vi.fn(),
  setOnEdgeRestore: vi.fn(),
  TWO_PANE_MIN_WIDTH: 780,
}));
vi.mock('../platform/action-panel', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../platform/action-panel')>()),
  setPageFullWidth: vi.fn(),
}));
vi.mock('../action-panel-titlebar', () => ({
  isBrowserChromeActive: vi.fn().mockReturnValue(true),
  showActionPanelTitlebar: vi.fn(),
  hideActionPanelTitlebar: vi.fn(),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/editor/action-panel-manager", () => ({
  ActionPanelManager: vi.fn().mockImplementation(() => ({
    switchTo: vi.fn().mockReturnValue(true),
    close: vi.fn().mockReturnValue(true),
    getCurrentView: mockGetCurrentView,
    clearCurrentView: vi.fn(),
  })),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/editor/editor-panel-view", () => ({
  EditorPanelView: vi.fn().mockImplementation(() => mockEditorPanelViewInstance),
}));

vi.mock('../bindings', () => mocks.bindings({
  openEditor: vi.fn().mockResolvedValue(undefined),
  closeActionPanel: vi.fn().mockResolvedValue(undefined),
  closeEditorPanel: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() },
  Events: {},
}));

// ---------------------------------------------------------------------------
// Import AFTER all mocks are registered
// ---------------------------------------------------------------------------
import { MossApp } from '../app';
// The desktop's bus: the UI's messages travel through the mocked listen/emit.
import '../platform/desktop-host';

/** Flush microtask queue so awaited invoke() resolves and emit() fires. */
const flushPromises = () => new Promise<void>(r => setTimeout(r, 0));

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function setupDOM(): void {
  document.body.innerHTML = `
    <div class="moss-app">
      <div class="moss-titlebar" id="moss-titlebar">
        <div class="moss-titlebar-traffic-light-space"></div>
        <div class="moss-titlebar-plugin-section" id="moss-titlebar-plugin-section" style="display: none;">
          <span class="moss-plugin-title" id="moss-plugin-title"></span>
        </div>
        <div class="moss-titlebar-divider" id="moss-titlebar-divider" style="display: none;"></div>
        <button class="moss-icon-button moss-edit-button" id="moss-edit-button"></button>
        <button class="moss-nav-button" id="btn-nav-back"></button>
        <span class="moss-url-text" id="moss-url-text">/</span>
        <button class="moss-nav-button" id="btn-nav-forward"></button>
      </div>
      <div class="moss-preview-container" id="moss-preview-container">
        <iframe id="moss-preview-iframe"></iframe>
        <div id="moss-preview-overlay"></div>
        <div class="moss-webview-divider" id="moss-webview-divider"></div>
      </div>
      <div class="moss-control-panel" id="moss-panel"></div>
      <div id="moss-toast-container"></div>
      <div id="moss-syndication-buttons"></div>
      <div id="moss-add-plugin-button"></div>
    </div>
  `;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe('Full-width editor Tauri event wiring', () => {
  let app: MossApp;
  let onMac: { mockRestore(): void };

  beforeEach(async () => {
    eventCallbacks.clear();
    setupDOM();
    vi.clearAllMocks();
    // The shortcuts here are pressed with ⌘, which is Mod only on a Mac.
    onMac = vi.spyOn(navigator, 'platform', 'get').mockReturnValue('MacIntel');

    app = new MossApp();
    await app.initialize();
  });

  afterEach(() => {
    document.body.innerHTML = '';
    onMac.mockRestore();
  });

  test('app listens for editor:request-full-width event', () => {
    const cb = eventCallbacks.get('editor:request-full-width');
    expect(cb).toBeDefined();
  });

  test('app listens for editor:request-split event', () => {
    const cb = eventCallbacks.get('editor:request-split');
    expect(cb).toBeDefined();
  });

  test('a right snap with a page in the panel makes the page cover the preview', async () => {
    const { setOnSnapFull } = await import('../divider');
    const { setPageFullWidth } = await import('../platform/action-panel');
    mockGetCurrentView.mockReturnValue(null);

    vi.mocked(setOnSnapFull).mock.calls.at(-1)![0]!();

    expect(setPageFullWidth).toHaveBeenCalledWith(true);
  });

  test('editor:request-full-width calls set_panel_full_width with full=true', async () => {
    // Simulate editor being the active view
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const cb = eventCallbacks.get('editor:request-full-width');
    expect(cb).toBeDefined();

    await cb!({ payload: null });

    expect(mockInvoke).toHaveBeenCalledWith('set_panel_full_width', { full: true });
  });

  test('editor:request-full-width emits editor:full-width-changed with fullWidth=true', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const cb = eventCallbacks.get('editor:request-full-width');
    cb!({ payload: null });
    await flushPromises(); // emit fires after await invoke() resolves

    expect(mockEmit).toHaveBeenCalledWith('editor:full-width-changed', { fullWidth: true });
  });

  test('editor:request-split calls set_panel_full_width with full=false and restorePosition', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const cb = eventCallbacks.get('editor:request-split');
    expect(cb).toBeDefined();

    await cb!({ payload: null });

    // restorePosition comes from localStorage (fallback 500 when empty)
    expect(mockInvoke).toHaveBeenCalledWith('set_panel_full_width', {
      full: false,
      restorePosition: expect.any(Number),
    });
  });

  test('editor:request-split emits editor:full-width-changed with fullWidth=false', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const cb = eventCallbacks.get('editor:request-split');
    cb!({ payload: null });
    await flushPromises();

    expect(mockEmit).toHaveBeenCalledWith('editor:full-width-changed', { fullWidth: false });
  });

  test('enterFullWidthEditor via Cmd+Shift+E calls set_panel_full_width with full=true', () => {
    // Simulate editor being the active view
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // Clear mocks from init
    mockInvoke.mockClear();
    mockEmit.mockClear();

    // Dispatch Cmd+Shift+E
    const event = new KeyboardEvent('keydown', {
      key: 'E',
      metaKey: true,
      shiftKey: true,
      bubbles: true,
    });
    document.dispatchEvent(event);

    expect(mockInvoke).toHaveBeenCalledWith('set_panel_full_width', { full: true });
  });

  test('exitFullWidthEditor via Cmd+Shift+E calls set_panel_full_width with full=false', async () => {
    // Simulate editor being the active view
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // First enter full-width mode
    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises(); // let enter complete before exit

    mockInvoke.mockClear();
    mockEmit.mockClear();

    // Now exit full-width mode
    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));

    expect(mockInvoke).toHaveBeenCalledWith('set_panel_full_width', {
      full: false,
      restorePosition: expect.any(Number),
    });
  });

  test('enterFullWidthEditor emits editor:full-width-changed with fullWidth=true', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    mockEmit.mockClear();

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises(); // emit fires after await invoke() resolves

    expect(mockEmit).toHaveBeenCalledWith('editor:full-width-changed', { fullWidth: true });
  });

  test('exitFullWidthEditor emits editor:full-width-changed with fullWidth=false', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // Enter full-width
    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();

    mockEmit.mockClear();

    // Exit full-width
    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();

    expect(mockEmit).toHaveBeenCalledWith('editor:full-width-changed', { fullWidth: false });
  });

  test('enterFullWidthEditor does NOT emit event if invoke fails', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    // Reject only set_panel_full_width calls, resolve others
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === 'set_panel_full_width') return Promise.reject(new Error('window not found'));
      return Promise.resolve(null);
    });
    mockEmit.mockClear();

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();

    expect(mockEmit).not.toHaveBeenCalledWith('editor:full-width-changed', expect.anything());

    // Restore default mock
    mockInvoke.mockResolvedValue(null);
  });

  // Invariant: `moss-action-panel-open` mirrors divider visibility. Full-width
  // mode hides the divider via a DIRECT display toggle (not hideDivider()), so it
  // must clear/restore the class itself or view-zone overlays would inset past a
  // seam that no longer exists.
  test('enterFullWidthEditor clears moss-action-panel-open (full-width has no seam)', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    // Editor open ⇒ class present (set by showDivider in the real flow).
    document.body.classList.add('moss-action-panel-open');

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();

    expect(document.body.classList.contains('moss-action-panel-open')).toBe(false);
  });

  // ⌘, must reach settings from every state. In full-width the shell webview
  // is natively hidden and sits BELOW the action panel, so opening the modal
  // there paints it where nobody can see it — the key looked dead. Every
  // entry (this one included) goes through openSettings, which restores the
  // split first.
  test('⌘, in full-width restores the split before opening settings', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();
    mockInvoke.mockClear();

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: ',', metaKey: true, bubbles: true, cancelable: true,
    }));
    await flushPromises();

    expect(mockInvoke).toHaveBeenCalledWith('set_panel_full_width', {
      full: false,
      restorePosition: expect.any(Number),
    });
    // …and the modal opens once the split is back, not into the hidden webview.
    expect(mockSettingsOpen).toHaveBeenCalled();
  });

  test('⌘, in split view opens settings and leaves the layout alone', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    mockInvoke.mockClear();
    mockSettingsOpen.mockClear();

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: ',', metaKey: true, bubbles: true, cancelable: true,
    }));
    await flushPromises();

    expect(mockSettingsOpen).toHaveBeenCalled();
    expect(mockInvoke).not.toHaveBeenCalledWith('set_panel_full_width', expect.anything());
  });

  // The editor webview is an isolated Window, so keydown never reaches the
  // shell — and in full-width the shell gets no keys at all. Its ⌘, relays
  // the same event the ⋯ "Settings…" row emits; the shell must answer it.
  test('the editor webview\'s ⌘, relay opens settings from full-width', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();
    mockInvoke.mockClear();
    mockSettingsOpen.mockClear();

    const cb = eventCallbacks.get('editor:open-settings');
    expect(cb).toBeDefined();
    await cb!({ payload: {} });
    await flushPromises();

    expect(mockInvoke).toHaveBeenCalledWith('set_panel_full_width', {
      full: false,
      restorePosition: expect.any(Number),
    });
    expect(mockSettingsOpen).toHaveBeenCalled();
  });

  // The failed-restore case. exitFullWidthEditor RESOLVES when the layout call
  // fails — it reverts to full-width and returns — so a `.then()` that opened
  // unconditionally would paint the modal into the still-hidden shell webview:
  // the exact invisible modal this path exists to prevent, and one that then
  // eats Escape. A dead ⌘, (what the user had before) is the better failure.
  //
  // Driven through the relay rather than a keydown: every MossApp built in
  // this file leaves its document listener attached, so a dispatched ⌘, is
  // answered by all of them at once and "was the modal opened" stops being a
  // question about THIS app. eventCallbacks holds only the current app's
  // listener, so calling it asks exactly one instance.
  test('settings opens nothing when the split fails to come back', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();
    mockSettingsOpen.mockClear();

    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === 'set_panel_full_width') return Promise.reject(new Error('window not found'));
      return Promise.resolve(null);
    });

    const cb = eventCallbacks.get('editor:open-settings');
    expect(cb).toBeDefined();
    await cb!({ payload: {} });
    await flushPromises();

    expect(mockSettingsOpen).not.toHaveBeenCalled();

    mockInvoke.mockResolvedValue(null);
  });

  test('enterFullWidthEditor restores moss-action-panel-open when invoke fails (reverts to split)', async () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    document.body.classList.add('moss-action-panel-open');
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === 'set_panel_full_width') return Promise.reject(new Error('window not found'));
      return Promise.resolve(null);
    });

    document.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'E', metaKey: true, shiftKey: true, bubbles: true,
    }));
    await flushPromises();

    // Revert restores split layout ⇒ divider visible again ⇒ class present.
    expect(document.body.classList.contains('moss-action-panel-open')).toBe(true);

    mockInvoke.mockResolvedValue(null);
  });

  describe('a window too narrow for two panes', () => {
    const wide = window.innerWidth;
    const setWidth = (w: number) => Object.defineProperty(window, 'innerWidth', { configurable: true, value: w });
    afterEach(() => setWidth(wide));
    // An earlier test leaves set_panel_full_width rejecting.
    beforeEach(() => mockInvoke.mockReset().mockResolvedValue(null));

    test('split goes back to the preview instead of squeezing a split', async () => {
      mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
      setWidth(640);
      mockInvoke.mockClear();

      eventCallbacks.get('editor:request-split')!({ payload: null });
      await flushPromises();

      expect(app.getActionPanelManager()!.close).toHaveBeenCalled();
      expect(mockInvoke).not.toHaveBeenCalledWith('set_panel_full_width', expect.objectContaining({ full: false }));
    });

    test('the layout shortcut also goes back to the preview, not to a squeezed split', async () => {
      mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
      setWidth(640);
      const shortcut = () => document.dispatchEvent(new KeyboardEvent('keydown', { key: 'E', metaKey: true, shiftKey: true, bubbles: true }));
      shortcut();
      await flushPromises();
      mockInvoke.mockClear();

      shortcut();
      await flushPromises();

      expect(app.getActionPanelManager()!.close).toHaveBeenCalled();
      expect(mockInvoke).not.toHaveBeenCalledWith('set_panel_full_width', expect.objectContaining({ full: false }));
    });

    test('a split dragged below two panes becomes the full-width editor, and a wide resize changes nothing', async () => {
      mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
      mockInvoke.mockClear();

      setWidth(1024);
      window.dispatchEvent(new Event('resize'));
      expect(mockInvoke).not.toHaveBeenCalledWith('set_panel_full_width', { full: true });

      setWidth(640);
      window.dispatchEvent(new Event('resize'));
      expect(mockInvoke).toHaveBeenCalledWith('set_panel_full_width', { full: true });
    });
  });
});
