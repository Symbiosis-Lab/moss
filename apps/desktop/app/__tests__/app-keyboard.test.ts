/**
 * Tests for MossApp keyboard shortcut initialization.
 *
 * Validates that Cmd+R / Ctrl+R refresh the preview, and that the
 * default browser refresh is prevented.
 *
 * Each test creates a fresh MossApp and initializes it. Because
 * document.addEventListener persists across tests within the same
 * jsdom environment, listeners from prior tests accumulate on the
 * same document. To avoid false positives from stacked listeners,
 * we assert using toHaveBeenCalled() (at-least-once) rather than
 * toHaveBeenCalledTimes(1), and clear the mock before dispatching.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { mocks } from "./helpers/moss-app-mocks";

// ---------------------------------------------------------------------------
// vi.hoisted() — variables referenced inside vi.mock() factories must be
// declared here so they exist when the hoisted factories execute.
// ---------------------------------------------------------------------------
const { eventCallbacks, mockRefresh } = vi.hoisted(() => ({
  eventCallbacks: new Map<string, Function>(),
  mockRefresh: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Mock modules
// ---------------------------------------------------------------------------
vi.mock("../platform/listen", () => ({
  listen: vi.fn().mockImplementation((event: string, cb: Function) => {
    eventCallbacks.set(event, cb);
    return Promise.resolve(vi.fn()); // unlisten handle
  }),
  emit: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => ({
  PreviewManager: vi.fn().mockImplementation(() => ({
    initialize: vi.fn().mockResolvedValue(undefined),
    getCurrentUrl: vi.fn().mockReturnValue(null),
    refresh: mockRefresh,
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
import { info as mockedInfo } from "@symbiosis-lab/moss-ui/ui/log";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Minimal DOM structure that MossApp.initialize() expects. */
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

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("MossApp keyboard shortcuts", () => {
  let app: MossApp;

  beforeEach(async () => {
    eventCallbacks.clear();
    setupDOM();
    vi.clearAllMocks();

    app = new MossApp();
    await app.initialize();

    // Clear any calls that happened during initialization
    mockRefresh.mockClear();
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  test("Cmd+R calls preview refresh", () => {
    const event = new KeyboardEvent("keydown", {
      key: "r",
      metaKey: true,
      bubbles: true,
    });
    document.dispatchEvent(event);

    expect(mockRefresh).toHaveBeenCalled();
  });

  test("Ctrl+R calls preview refresh", () => {
    const event = new KeyboardEvent("keydown", {
      key: "r",
      ctrlKey: true,
      bubbles: true,
    });
    document.dispatchEvent(event);

    expect(mockRefresh).toHaveBeenCalled();
  });

  test("F5 calls preview refresh", () => {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "F5", bubbles: true }));

    expect(mockRefresh).toHaveBeenCalled();
  });

  test("Cmd+R prevents default browser behavior", () => {
    const event = new KeyboardEvent("keydown", {
      key: "r",
      metaKey: true,
      bubbles: true,
      cancelable: true,
    });

    const preventDefaultSpy = vi.spyOn(event, "preventDefault");
    document.dispatchEvent(event);

    expect(preventDefaultSpy).toHaveBeenCalled();
  });
});

// The main window logs its own focus/blur, apart from the action-panel webview.
describe("MossApp window focus/blur logging", () => {
  let app: MossApp;

  beforeEach(async () => {
    eventCallbacks.clear();
    setupDOM();
    vi.clearAllMocks();

    app = new MossApp();
    await app.initialize();
    vi.mocked(mockedInfo).mockClear();
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  test("window focus logs [window] focus", () => {
    window.dispatchEvent(new Event("focus"));
    expect(vi.mocked(mockedInfo)).toHaveBeenCalledWith("[window] focus");
  });

  test("window blur logs [window] blur", () => {
    window.dispatchEvent(new Event("blur"));
    expect(vi.mocked(mockedInfo)).toHaveBeenCalledWith("[window] blur");
  });
});
