/**
 * Boot coverage for app.ts's own-titlebar wiring.
 *
 * MossApp.initialize() calls applyOwnTitlebarClass() (utils/fullscreen-class.ts)
 * once, early in boot (mirrors launcher.ts and editor-main.ts). The mock set
 * below is copied from app-keyboard.test.ts — the minimal set already proven
 * to boot `new MossApp(); await app.initialize()` without throwing — so this
 * file adds no new mocking machinery, only a fresh describe block that drives
 * a mocked-mac navigator.platform before initialize() runs. Fails red if the
 * applyOwnTitlebarClass() call inside initialize() is ever deleted: the body
 * never gets the class under a mocked-mac UA.
 *
 * No "leaves it off elsewhere" case: jsdom already defaults to a non-mac
 * platform, so that case passes whether or not the call site exists — it
 * proves nothing about the wiring. The setter's own off-mac behavior is
 * covered by fullscreen-class.test.ts's applyOwnTitlebarClass suite.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { mocks } from "./helpers/moss-app-mocks";

// ---------------------------------------------------------------------------
// Mock modules — identical to app-keyboard.test.ts.
// ---------------------------------------------------------------------------
vi.mock("../platform/listen", () => ({
  listen: vi.fn().mockImplementation(() => Promise.resolve(vi.fn())),
  emit: vi.fn().mockResolvedValue(undefined),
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

vi.mock("../workflows/deploy/deploy-handler", () => ({
  DeployHandler: vi.fn().mockImplementation(() => ({
    updateFolderPath: vi.fn(),
    drainPublishVerdict: vi.fn().mockResolvedValue(undefined),
  })),
}));

vi.mock("../workflows/publication/publication-manager", () => ({
  PublicationManager: vi.fn().mockImplementation(() => ({
    setFolderPath: vi.fn(),
    setSettingsClickHandler: vi.fn(),
    setPublishNow: vi.fn(),
    loadPluginButtons: vi.fn().mockResolvedValue(undefined),
    reloadPlugins: vi.fn().mockResolvedValue(undefined),
    initialize: vi.fn().mockResolvedValue(undefined),
  })),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("../platform/invoke", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/log", () => ({
  uiEvent: vi.fn(),
  info: vi.fn(),
  warn: vi.fn(),
  error: vi.fn(),
  debug: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../platform/build", () => ({
  getBuildConfig: vi.fn().mockReturnValue({ folder_path: "/test/folder" }),
  connectEnginePreview: vi.fn().mockReturnValue({ build: vi.fn(), reconnect: vi.fn() }),
}));


vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => ({
  initializeLinkHandler: vi.fn(),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/preview/path-matcher", () => ({
  extractPathFromUrl: vi.fn().mockReturnValue(null),
}));

vi.mock("../divider", () => ({
  initializeDivider: vi.fn(),
  isDividerOpen: vi.fn().mockReturnValue(false),
  showDivider: vi.fn(),
  hideDivider: vi.fn(),
  getDividerPosition: vi.fn(),
  updateDividerPosition: vi.fn(),
  setOnSnapClose: vi.fn(),
  setOnSnapFull: vi.fn(),
  setOnEdgeRestore: vi.fn(),
}));
vi.mock("../action-panel-titlebar", () => ({
  showActionPanelTitlebar: vi.fn(),
  hideActionPanelTitlebar: vi.fn(),
}));

vi.mock("../bindings", () => mocks.bindings());

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() },
  Events: {},
}));

// ---------------------------------------------------------------------------
// Import AFTER all mocks are registered
// ---------------------------------------------------------------------------
import { MossApp } from "../app";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Minimal DOM structure that MossApp.initialize() expects (app-keyboard.test.ts). */
function setupDOM(): void {
  document.body.innerHTML = `
    <div class="moss-app">
      <div class="moss-titlebar" id="moss-titlebar">
        <div class="moss-titlebar-traffic-light-space"></div>
        <button class="moss-nav-button" id="btn-nav-back"></button>
        <span class="moss-url-text" id="moss-url-text">/</span>
        <button class="moss-nav-button" id="btn-nav-forward"></button>
      </div>
      <div class="moss-preview-container" id="moss-preview-container">
        <iframe id="moss-preview-iframe"></iframe>
        <div id="moss-preview-overlay"></div>
      </div>
      <div class="moss-control-panel" id="moss-panel"></div>
      <div id="moss-toast-container"></div>
      <div id="moss-syndication-buttons"></div>
      <div id="moss-add-plugin-button"></div>
    </div>
  `;
}

/** jsdom reports a Linux platform, so mac has to be simulated (kbd-label.test.ts). */
function withPlatform(value: string): void {
  Object.defineProperty(navigator, "platform", { value, configurable: true });
}

describe("MossApp boot — own-titlebar", () => {
  beforeEach(() => {
    setupDOM();
    vi.clearAllMocks();
  });

  afterEach(() => {
    document.body.innerHTML = "";
    delete (navigator as Navigator & { userAgentData?: unknown }).userAgentData;
  });

  test("adds body.own-titlebar under a mocked-mac UA", async () => {
    withPlatform("MacIntel");
    const app = new MossApp();
    await app.initialize();
    expect(document.body.classList.contains("own-titlebar")).toBe(true);
  });
});
