/**
 * Shared mock factories for MossApp integration tests.
 *
 * These factory functions return mock module shapes used in vi.mock() calls.
 * Each test file still calls vi.mock() (required for vitest hoisting) but
 * delegates to these factories instead of duplicating the mock object inline.
 *
 * IMPORTANT: vi.mock() is hoisted before imports, so you MUST wrap factory
 * references in an arrow function to defer evaluation:
 *
 *   import { mocks } from "./helpers/moss-app-mocks";
 *
 *   // Correct — arrow wrapper defers until module is first imported:
 *   vi.mock("@tauri-apps/api/core", () => mocks.tauriCore());
 *   vi.mock("../divider", () => mocks.divider());
 *
 *   // WRONG — mocks is not yet available when vi.mock() is hoisted:
 *   vi.mock("@tauri-apps/api/core", mocks.tauriCore);
 *
 * For mocks that need per-test customization, use vi.hoisted() to create
 * the mock instance, then reference it in the vi.mock() factory:
 *
 *   const { mockGetCurrentView } = vi.hoisted(() => ({
 *     mockGetCurrentView: vi.fn().mockReturnValue(null),
 *   }));
 *   vi.mock("../editor/action-panel-manager", () => ({
 *     ActionPanelManager: vi.fn().mockImplementation(() => ({
 *       ...mocks.actionPanelManager().ActionPanelManager(),
 *       getCurrentView: mockGetCurrentView,
 *     })),
 *   }));
 */

import { vi } from "vitest";

// ---------------------------------------------------------------------------
// Mock module factories — return () => module-shape for use with vi.mock()
// ---------------------------------------------------------------------------

/** @tauri-apps/api/core */
const tauriCore = () => ({
  invoke: vi.fn().mockResolvedValue(null),
});

/** @tauri-apps/api/window — default (no call tracking) */
const tauriWindow = () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn().mockResolvedValue(undefined),
  }),
});

/** @tauri-apps/api/event — default (no callback capture) */
const tauriEvent = () => ({
  listen: vi.fn().mockResolvedValue(vi.fn()),
  emit: vi.fn().mockResolvedValue(undefined),
});

/** @tauri-apps/plugin-log */
const pluginLog = () => ({
  info: vi.fn(),
  warn: vi.fn(),
  error: vi.fn(),
  debug: vi.fn(),
});

/** @tauri-apps/plugin-opener */
const pluginOpener = () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
});

/** ../platform/build */
const tauriIntegration = () => ({
  getBuildConfig: vi.fn().mockReturnValue({ folder_path: "/test/project" }),
  connectEnginePreview: vi.fn().mockReturnValue({ build: vi.fn(), reconnect: vi.fn() }),
});

/** ../preview/preview-manager — default (all methods are no-ops) */
const previewManager = () => ({
  PreviewManager: vi.fn().mockImplementation(() => ({
    initialize: vi.fn().mockResolvedValue(undefined),
    getCurrentUrl: vi.fn().mockReturnValue(null),
    refresh: vi.fn(),
    startBuild: vi.fn().mockResolvedValue(undefined),
    navigateToPage: vi.fn(),
    setOnEmptyFolder: vi.fn(),
    setEditsOnPreview: vi.fn(),
  })),
});

/** ../workflows/publication/publication-manager — default (all methods are no-ops) */
const publicationManager = () => ({
  PublicationManager: vi.fn().mockImplementation(() => ({
    initialize: vi.fn().mockResolvedValue(undefined),
    setFolderPath: vi.fn(),
    setSettingsClickHandler: vi.fn(),
    setPublishNow: vi.fn(),
    loadPluginButtons: vi.fn().mockResolvedValue(undefined),
    reloadPlugins: vi.fn().mockResolvedValue(undefined),
  })),
});

/** ../preview/link-handler */
const linkHandler = () => ({
  initializeLinkHandler: vi.fn(),
});

/** ../preview/path-matcher */
const pathMatcher = () => ({
  extractPathFromUrl: vi.fn().mockReturnValue(null),
});

/** ../action-panel-titlebar */
const actionPanelTitlebar = () => ({
  showActionPanelTitlebar: vi.fn(),
  hideActionPanelTitlebar: vi.fn(),
  isLoginChromeActive: vi.fn().mockReturnValue(false),
  refreshActionPanelChrome: vi.fn(),
});

/** ../divider — full set of exports */
const divider = () => ({
  TWO_PANE_MIN_WIDTH: 780,
  initializeDivider: vi.fn(),
  showDivider: vi.fn(),
  hideDivider: vi.fn(),
  getDividerPosition: vi.fn(),
  updateDividerPosition: vi.fn(),
  animateEditorOpen: vi.fn(),
  isDividerOpen: vi.fn().mockReturnValue(false),
  setOnSnapClose: vi.fn(),
  setOnSnapFull: vi.fn(),
  setOnEdgeRestore: vi.fn(),
  applyPreviewTiling: vi.fn(),
  resyncActionPanelEdge: vi.fn(),
  // Cross-fade primitive — stub so ActionPanelClosed handler can call it
  runPanelSwap: vi.fn().mockResolvedValue(undefined),
});

/**
 * ../bindings — the baseline `commands` every MossApp.initialize() call
 * needs, plus whatever a test wants to add or override on top.
 *
 * `initialize()` unconditionally calls two commands before it resolves:
 * `abandonCredentialPrompts` (mountCredentialPromptListener, app.ts) and
 * `setWatchCadence` (bindCadenceListener wiring in initializeEditButton,
 * app.ts). A stub missing either makes initialize() throw, which is why
 * this baseline exists: adding
 * setWatchCadence to app.ts broke all nine tests that hand-listed their
 * own commands mock without it, because none of them built on this
 * factory. Extend the merged object with per-test overrides:
 *
 *   vi.mock("../bindings", () => mocks.bindings({
 *     openEditor: vi.fn().mockResolvedValue(undefined),
 *   }));
 */
const bindings = (overrides: Record<string, unknown> = {}) => ({
  commands: {
    // The shell clears any credential prompt left parked by the previous
    // load; a stub without it makes initialize() throw.
    abandonCredentialPrompts: vi.fn().mockResolvedValue(null),
    // bindCadenceListener reports the initial document.hidden state
    // synchronously during initialize(); a stub without it makes
    // initialize() throw.
    setWatchCadence: vi.fn().mockResolvedValue(undefined),
    // wireStarterFrameBridge seeds its starter store after the preview
    // manager initializes, unawaited; a stub without it is an unhandled
    // rejection that fails the run while every test still passes.
    starterStates: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    // initialize() saves the shell's theme for the next window's first colour.
    setShellTheme: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    // The onboarding auto-open asks whether a browser panel holds the slot
    // before it opens the editor; a stub without it stops that path.
    browserPanelOpen: vi.fn().mockResolvedValue(null),
    localGhostSubscribers: vi.fn().mockResolvedValue({ status: 'ok', data: { count: 0, rows: [] } }),
    ...overrides,
  },
});

/** ../context/event-bus — default (no-op handlers, empty Events) */
const eventBus = () => ({
  eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() },
  Events: {},
});

/** ../editor/action-panel-manager */
const actionPanelManager = () => ({
  ActionPanelManager: vi.fn().mockImplementation(() => ({
    switchTo: vi.fn().mockReturnValue(true),
    close: vi.fn().mockReturnValue(true),
    getCurrentView: vi.fn().mockReturnValue(null),
    clearCurrentView: vi.fn(),
  })),
});

/** ../editor/editor-panel-view */
const editorPanelView = () => ({
  EditorPanelView: vi.fn().mockImplementation(() => ({})),
});

// ---------------------------------------------------------------------------
// Exported bag of mock factories
// ---------------------------------------------------------------------------

export const mocks = {
  tauriCore,
  tauriWindow,
  tauriEvent,
  pluginLog,
  pluginOpener,
  tauriIntegration,
  previewManager,
  publicationManager,
  linkHandler,
  pathMatcher,
  divider,
  actionPanelTitlebar,
  bindings,
  eventBus,
  actionPanelManager,
  editorPanelView,
};

// ---------------------------------------------------------------------------
// DOM setup shared across MossApp tests
// ---------------------------------------------------------------------------

/**
 * Minimal DOM structure required by MossApp.initialize().
 * Includes all elements that the three main integration tests need.
 */
export function setupMossAppDOM(): void {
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
        <div id="moss-webview-divider"></div>
      </div>
      <div class="moss-control-panel-shadow" id="moss-panel-shadow"></div>
      <div class="moss-control-panel" id="moss-panel"></div>
      <div id="moss-toast-container"></div>
      <div id="moss-syndication-buttons"></div>
      <div id="moss-add-plugin-button"></div>
    </div>
  `;
}

/**
 * Tear down DOM after tests.
 */
export function teardownMossAppDOM(): void {
  document.body.innerHTML = "";
}
