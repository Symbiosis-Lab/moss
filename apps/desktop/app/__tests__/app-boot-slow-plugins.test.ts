/**
 * A slow plugin listing (a folder whose files are still in the cloud) must not
 * hold back the first surface: the preview, which owns the waiting screen, is
 * created without waiting for the channel buttons.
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
    initialize: vi.fn().mockReturnValue(new Promise(() => {})),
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

vi.mock("../bindings", () => mocks.bindings({
  getInstalledPluginConfigs: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
  getSyndicatorPlugins: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() },
  Events: {},
}));

// ---------------------------------------------------------------------------
// Import AFTER all mocks are registered
// ---------------------------------------------------------------------------
import { MossApp } from "../app";
import { PreviewManager } from "@symbiosis-lab/moss-ui/ui/preview/preview-manager";
import { PublicationManager } from "../workflows/publication/publication-manager";
import { commands } from "../bindings";
import { getBuildConfig } from "../platform/build";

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

describe("MossApp boot - slow plugin listing", () => {
  beforeEach(() => {
    setupDOM();
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.mocked(getBuildConfig).mockReturnValue({ folder_path: "/test/folder" } as never);
    document.body.innerHTML = "";
  });

  // Boot can still wait on the listing after this, in folderReady's reloadPlugins.
  test("creates the preview before boot waits on the plugin listing", async () => {
    vi.mocked(PublicationManager).mockImplementationOnce(() => ({
      setFolderPath: vi.fn(),
      setSettingsClickHandler: vi.fn(),
      setPublishNow: vi.fn(),
      loadPluginButtons: vi.fn().mockResolvedValue(undefined),
      reloadPlugins: vi.fn().mockReturnValue(new Promise(() => {})),
      initialize: vi.fn().mockReturnValue(new Promise(() => {})),
    }) as never);
    const app = new MossApp();
    void app.initialize();
    await vi.waitFor(() => expect(PreviewManager).toHaveBeenCalledTimes(1), { timeout: 500 });
  });

  test("an older folder's plugin listing that answers last registers nothing", async () => {
    const listing = (id: string) => {
      let answer!: () => void;
      const pending = new Promise((r) => { answer = () => r({ status: "ok", data: [{ plugin_id: id, provider: [], contributions: [] }] }); });
      return { pending, answer };
    };
    const [older, newer] = [listing("older"), listing("newer")];
    vi.mocked(commands.getInstalledPluginConfigs).mockReturnValueOnce(older.pending as never).mockReturnValueOnce(newer.pending as never);
    const app = new MossApp() as unknown as { settingsModal: unknown; loadPluginSections(): Promise<void> };
    const reregister = vi.fn().mockResolvedValue(undefined);
    app.settingsModal = { reregister };

    vi.mocked(getBuildConfig).mockReturnValue({ folder_path: "/folder/a" } as never);
    const first = app.loadPluginSections();
    vi.mocked(getBuildConfig).mockReturnValue({ folder_path: "/folder/b" } as never);
    const second = app.loadPluginSections();
    newer.answer();
    await second;
    older.answer();
    await first;

    expect(reregister).toHaveBeenCalledTimes(1);
  });
});
