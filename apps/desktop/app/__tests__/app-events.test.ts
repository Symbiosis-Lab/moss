/**
 * Tests for MossApp event listeners and lifecycle methods.
 *
 * Validates that initialize() registers the correct event listeners via
 * @tauri-apps/api/event listen(), and that those callbacks produce the
 * expected DOM mutations and side-effect calls.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { folderHomeTakeover } from "@symbiosis-lab/moss-ui/ui/editor/session/node-class";
import type { Mock } from "vitest";
import { __resetFullscreenClassForTest } from "@symbiosis-lab/moss-ui/ui/utils/fullscreen-class";
import { isMacPlatform } from "@symbiosis-lab/moss-ui/ui/utils/kbd-label";
import { mocks } from "./helpers/moss-app-mocks";
import { pageSource } from '@symbiosis-lab/moss-ui/ui/preview/page-source';
import { engine } from "@symbiosis-lab/moss-ui/ui/engine";
import { invoke } from "../platform/invoke";
import { setPointAvailable } from '@symbiosis-lab/moss-ui/ui/preview/marks/preview-point';
import { animateEditorOpen, setOnSnapClose, setOnSnapFull } from "../divider";
import * as composerPanel from "../editor/email-composer-panel-view";

// ---------------------------------------------------------------------------
// What the shell tells the preview about pointing: the last value it set.
vi.mock('@symbiosis-lab/moss-ui/ui/preview/marks/preview-point', async (importOriginal) => {
  const real = await importOriginal<typeof import('@symbiosis-lab/moss-ui/ui/preview/marks/preview-point')>();
  return { ...real, setPointAvailable: vi.fn(real.setPointAvailable) };
});
const pointing = () => vi.mocked(setPointAvailable).mock.lastCall;

// vi.hoisted() — variables referenced inside vi.mock() factories must be
// declared here so they exist when the hoisted factories execute.
// ---------------------------------------------------------------------------
/**
 * Test helpers for the typed event bus:
 * - `eventCallbacks` is keyed by Tauri channel name; `onMossEvent` registers
 *   on `"moss-event"`, so multiple typed subscriptions all live in the
 *   `"moss-event"` slot. We append (not overwrite) so all listeners receive
 *   each fired payload, and the kind filter inside `onMossEvent` decides
 *   who handles it.
 * - `fireMossEvent(payload)` invokes every registered moss-event callback.
 *   Tests pass `{ kind: "X", payload: {...} }`.
 */
const {
  eventCallbacks,
  mockRefresh,
  mockStartBuild,
  mockGetCurrentUrl,
  mockSetEditsOnPreview,
  mockUpdateFolderPath,
  mockDeployHandler,
  mockReloadPlugins,
  mockShowDivider,
  mockHideDivider,
  mockUpdateDividerPosition,
  mockApplyPreviewTiling,
  mockShowActionPanelTitlebar,
  mockHideActionPanelTitlebar,
  mockRefreshActionPanelChrome,
} = vi.hoisted(() => {
  const mockUpdateFolderPath = vi.fn();
  return {
    eventCallbacks: new Map<string, Function[]>(),
    mockRefresh: vi.fn(),
    mockStartBuild: vi.fn().mockResolvedValue(undefined),
    mockGetCurrentUrl: vi.fn().mockReturnValue(null),
    mockSetEditsOnPreview: vi.fn(),
    mockUpdateFolderPath,
    mockDeployHandler: {
      updateFolderPath: mockUpdateFolderPath,
      drainPublishVerdict: vi.fn().mockResolvedValue(undefined),
    },
    mockReloadPlugins: vi.fn().mockResolvedValue(undefined),
    mockShowDivider: vi.fn(),
    mockHideDivider: vi.fn(),
    mockUpdateDividerPosition: vi.fn(),
    mockApplyPreviewTiling: vi.fn(),
    mockShowActionPanelTitlebar: vi.fn(),
    mockHideActionPanelTitlebar: vi.fn(),
    // Default: the matters bar is NOT active (legacy plain-title behaviour).
    mockRefreshActionPanelChrome: vi.fn(),
  };
});

// ---------------------------------------------------------------------------
// Mock modules
// ---------------------------------------------------------------------------
vi.mock("../platform/listen", () => ({
  listen: vi.fn().mockImplementation((event: string, cb: Function) => {
    const list = eventCallbacks.get(event) ?? [];
    list.push(cb);
    eventCallbacks.set(event, list);
    return Promise.resolve(vi.fn()); // unlisten handle
  }),
  emit: vi.fn().mockResolvedValue(undefined),
}));

/** Invoke every onMossEvent listener with the given payload (variant). */
const fireMossEvent = (payload: any) => {
  for (const cb of eventCallbacks.get("moss-event") ?? []) {
    cb({ payload });
  }
};
/** Read a legacy single-listener channel callback (one registered per channel). */
const getLegacyListener = (channel: string): Function | undefined =>
  eventCallbacks.get(channel)?.[0];
/**
 * Deliver a toast the way Rust does now: queue it for the preview, then ping the
 * preview's drain. The ping is awaited so the drain's render has run.
 */
const deliverQueued = async (event: { kind: string; payload?: unknown }) => {
  (commands.takePendingToasts as Mock).mockResolvedValueOnce([event]);
  for (const cb of eventCallbacks.get("app-feedback-pending-preview") ?? []) cb({ payload: null });
  await new Promise((r) => setTimeout(r, 0));
};

vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => ({
  PreviewManager: vi.fn().mockImplementation(() => {
    return {
      initialize: vi.fn().mockResolvedValue(undefined),
      getCurrentUrl: mockGetCurrentUrl,
      refresh: mockRefresh,
      startBuild: mockStartBuild,
      setOnEmptyFolder: vi.fn(),
      setEditsOnPreview: mockSetEditsOnPreview,
    };
  }),
}));

vi.mock("../workflows/deploy/deploy-handler", () => ({
  DeployHandler: vi.fn().mockImplementation(() => mockDeployHandler),
}));

vi.mock("../workflows/publication/publication-manager", () => ({
  PublicationManager: vi.fn().mockImplementation(() => ({
    setSettingsClickHandler: vi.fn(),
    setPublishNow: vi.fn(),
    setFolderPath: vi.fn(),
    loadPluginButtons: vi.fn().mockResolvedValue(undefined),
    reloadPlugins: mockReloadPlugins,
    initialize: vi.fn().mockResolvedValue(undefined),
  })),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn().mockResolvedValue(undefined),
    isFullscreen: vi.fn().mockResolvedValue(false),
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

vi.mock("../platform/build", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getBuildConfig: vi.fn().mockReturnValue({ folder_path: "/test/folder" }),
}));



vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => ({
  initializeLinkHandler: vi.fn(),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/preview/path-matcher", () => ({
  extractPathFromUrl: vi.fn().mockReturnValue(null),
}));

vi.mock("../divider", () => ({
  initializeDivider: vi.fn(),
  showDivider: mockShowDivider,
  hideDivider: mockHideDivider,
  getDividerPosition: vi.fn(),
  updateDividerPosition: mockUpdateDividerPosition,
  animateEditorOpen: vi.fn(),
  // Idempotency probe: default "not already open" so the editor-open path
  // takes the grow-morph branch (the historical behavior these tests assert).
  isDividerOpen: vi.fn().mockReturnValue(false),
  setOnSnapClose: vi.fn(),
  setOnSnapFull: vi.fn(),
  setOnEdgeRestore: vi.fn(),
  // InsetLeft model: called by the ActionPanelOpened handler for below-titlebar
  // occupants to switch from tiledMode=true (set by showDivider) to tiledMode=false.
  applyPreviewTiling: mockApplyPreviewTiling,
  resyncActionPanelEdge: vi.fn(),
  // Fade — stub so ActionPanelClosed handler can call it without error
  runPanelSwap: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../action-panel-titlebar", () => ({
  showActionPanelTitlebar: mockShowActionPanelTitlebar,
  hideActionPanelTitlebar: mockHideActionPanelTitlebar,
  refreshActionPanelChrome: mockRefreshActionPanelChrome,
  isLoginChromeActive: vi.fn().mockReturnValue(false),
  isBrowserChromeActive: vi.fn().mockReturnValue(false),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/engine", async () => ({ engine: (await import("../bindings")).commands }));
vi.mock("../bindings", () => mocks.bindings({
  getAppConfig: vi.fn().mockResolvedValue({ status: 'ok', data: {} }),
  openEditor: vi.fn().mockResolvedValue(undefined),
  closeActionPanel: vi.fn().mockResolvedValue(undefined),
  closeEditorPanel: vi.fn().mockResolvedValue(undefined),
  runProjectOpenHooks: vi.fn().mockResolvedValue({ status: 'ok', data: { pull_site_data: { kind: 'skipped', reason: 'no-identity' }, migrate_legacy_config: { kind: 'skipped', reason: 'no-migrations' }, reconcile_identity: { kind: 'skipped', reason: 'no-reconcile' } } }),
  resolvePageSource: vi.fn().mockResolvedValue({ status: 'ok', data: { source_path: null, is_article: false, syndicated: [], takeover: null } }),
  takePendingToasts: vi.fn().mockResolvedValue([]),
  previewTakeWorkspaceFeedback: vi.fn().mockResolvedValue([]),
  setPanelFullWidth: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  actionPanelLoadingPainted: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { on: vi.fn(), off: vi.fn(), emit: vi.fn() },
  Events: { CHANNEL_INSTALL_CHANGED: 'channel:install-changed', EMAIL_SUBSCRIBERS_CHANGED: 'email-subscribers:changed', OPEN_FILE_IN_EDITOR: 'editor:openFile' },
}));

// ---------------------------------------------------------------------------
// Import AFTER all mocks are registered
// ---------------------------------------------------------------------------
import { MossApp, UIUtils } from "../app";
// toastManager is imported directly by app-feedback.ts, so toast-routing tests
// must spy here (not on UIUtils which is an alias, not the live call site).
import * as toastManager from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { commands } from "../bindings";
import { channel } from "../settings/sections/__tests__/fixtures/channel";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
// The desktop fills the host record the code under test reads.
import '../platform/desktop-host';

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Minimal DOM structure that MossApp.initialize() expects. */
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
      <div id="moss-panel-loading" aria-hidden="true"></div>
      </div>
      <div class="moss-control-panel" id="moss-panel"></div>
      <div id="moss-toast-container"></div>
      <div id="moss-syndication-buttons"></div>
      <div id="moss-add-plugin-button"></div>
    </div>
  `;
}

function panelLoadingVisible(): boolean {
  return document.getElementById("moss-panel-loading")?.classList.contains("visible") ?? false;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

const createdApps: MossApp[] = [];
function makeApp(): MossApp {
  const app = new MossApp();
  createdApps.push(app);
  return app;
}
afterEach(() => { for (const app of createdApps.splice(0)) (app as any).link.disconnect(); });

describe("MossApp lifecycle", () => {
  beforeEach(() => {
    pageSource.invalidate();
    mockGetCurrentUrl.mockReturnValue(null);
    vi.mocked(engine.resolvePageSource).mockResolvedValue({ status: 'ok', data: { source_path: null, is_article: false, syndicated: [], takeover: null } } as any);
    eventCallbacks.clear();
    __resetFullscreenClassForTest();
    setupDOM();
    vi.clearAllMocks();
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  const ghost = { width: 440, title: "Ghost", login: "ghost", hides_edit: true, shows_plugin_titlebar: true, is_below_titlebar: true, cover: null } as const;

  test("only a completed email install in the open site refreshes channels", async () => {
    await makeApp().initialize();
    fireMossEvent({ kind: "EmailChannelInstalled", payload: { folder: "/other" } });
    expect(eventBus.emit).not.toHaveBeenCalledWith(Events.CHANNEL_INSTALL_CHANGED, expect.anything());
    fireMossEvent({ kind: "EmailChannelInstalled", payload: { folder: "/test/folder" } });
    expect(eventBus.emit).toHaveBeenCalledWith(Events.CHANNEL_INSTALL_CHANGED, { channelId: "email", installed: true });
  });

  test("subscriber recovery repaints an open list without transferring addresses", async () => {
    await makeApp().initialize();
    fireMossEvent({ kind: "LocalSubscribersChanged" });
    expect(eventBus.emit).toHaveBeenCalledWith(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
  });

  const importTick = (message: string, fraction: number | null, elapsed = 0) => ({
    kind: "PanelTaskUpdate", payload: {
      id: "site", scope: "preview", kind: "import", title: "Ghost", window_id: "main",
      started_at_ms: elapsed, state: { state: "running", message, fraction },
    },
  });

  test("Ghost's loading grid tracks the import until its native form opens", async () => {
    const waiting = importTick("Opening Ghost…", null);
    await makeApp().initialize();
    fireMossEvent(waiting);
    fireMossEvent({ kind: "ActionPanelOpened", payload: ghost });
    const slot = document.getElementById("moss-panel-loading")!;
    expect(slot.textContent).toContain("Opening Ghost…");
    expect(slot.getAttribute("aria-hidden")).toBe("false");
    // The waiting screen every other wait uses, not a toast's bar.
    expect(slot.querySelector(".moss-waiting-screen__meter")).not.toBeNull();
    expect(slot.querySelector(".moss-toast-progress")).toBeNull();
    // No fraction, so no fill and no claim of one.
    expect(slot.querySelector(".moss-waiting-screen__meter")?.getAttribute("data-mode")).toBe("unknown");
    expect(slot.querySelector("[role=progressbar]")).toBeNull();
    fireMossEvent({ kind: "ActionPanelLoaded" });
    fireMossEvent(waiting);
    expect(panelLoadingVisible()).toBe(false);
    expect(slot.textContent).toBe("");
    expect(slot.getAttribute("aria-hidden")).toBe("true");
    fireMossEvent({ kind: "ActionPanelClosed" });
  });

  test("Ghost's sign-in wait counts the time without filling the line", async () => {
    await makeApp().initialize();
    fireMossEvent(importTick("Opening Ghost…", null, 1500));
    fireMossEvent({ kind: "ActionPanelOpened", payload: ghost });
    const slot = document.getElementById("moss-panel-loading")!;
    const screen = slot.querySelector(".moss-waiting-screen");
    expect(slot.querySelector("[data-meta]")?.textContent).toBe("0:01");
    fireMossEvent(importTick("Opening Ghost…", null, 40000));
    expect(slot.querySelector("[data-meta]")?.textContent).toBe("0:40");
    // Moved in place: a new screen would restart the crossing light every second.
    expect(slot.querySelector(".moss-waiting-screen")).toBe(screen);
    expect(slot.querySelector<HTMLElement>(".moss-waiting-screen__meter-fill")?.style.width).toBe("0%");
    // Read aloud on change, not once a second.
    expect(slot.querySelector("[aria-live]")?.textContent).toBe("Opening Ghost…");
    fireMossEvent({ kind: "LoginBrowserFailed", payload: { reason: "not_loaded", host: "Ghost" } });
    expect(slot.textContent).toBe("");
  });

  test("Ghost's transfer keeps the same Stop button and bar across real counts and hides on replacement", async () => {
    const { host } = await import("@symbiosis-lab/moss-ui/ui/host");
    const previous = host.cancelTask;
    host.cancelTask = vi.fn().mockResolvedValue({ status: "ok", data: null });
    try {
      await makeApp().initialize();
      fireMossEvent({ kind: "ActionPanelOpened", payload: { ...ghost, login: null } });
      fireMossEvent(importTick("Importing posts", null));
      const slot = document.getElementById("moss-panel-loading")!;
      const stop = slot.querySelector("button")!;
      fireMossEvent(importTick("2 of 8", 0.25, 65100));
      expect(slot.textContent).toContain("2 of 8");
      expect(slot.textContent).toContain("1:05");
      expect(slot.querySelector("button")).toBe(stop);
      const bar = slot.querySelector<HTMLElement>(".moss-waiting-screen__meter-fill")!;
      expect(bar.style.width).toBe("25%");
      expect(slot.querySelector("[role=progressbar]")?.getAttribute("aria-label")).toBe("2 of 8");
      expect(slot.querySelector("[role=progressbar]")?.getAttribute("aria-valuenow")).toBe("25");
      fireMossEvent(importTick("3 of 8", 0.375, 66000));
      expect(slot.querySelector(".moss-waiting-screen__meter-fill")).toBe(bar);
      expect(slot.querySelector("[data-title]")?.textContent).toBe("3 of 8");
      expect(slot.querySelector("[role=progressbar]")?.getAttribute("aria-label")).toBe("3 of 8");
      stop.click();
      expect(host.cancelTask).toHaveBeenCalledExactlyOnceWith("site");
      fireMossEvent({ kind: "ActionPanelOpened", payload: { ...ghost, title: "Matters", login: "matters" } });
      fireMossEvent(importTick("Must stay hidden", null));
      expect(slot.textContent).toBe("");
      expect(slot.querySelector("button")).toBeNull();
      fireMossEvent({ kind: "ActionPanelClosed" });
    } finally {
      host.cancelTask = previous;
    }
  });

  test("terminal and unrelated imports cannot leave a Stop action on a new panel", async () => {
    await makeApp().initialize();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { ...ghost, login: null } });
    const tick = importTick("Importing posts", 0);
    const slot = document.getElementById("moss-panel-loading")!;
    fireMossEvent({ ...tick, payload: { ...tick.payload, title: null, id: "other" } });
    expect(slot.textContent).toBe("");
    fireMossEvent(tick);
    expect(slot.querySelector("[role=progressbar]")?.getAttribute("aria-valuenow")).toBe("0");
    fireMossEvent({ ...tick, payload: { ...tick.payload, state: { state: "cancelled" } } });
    expect(slot.textContent).toBe("");
    expect(slot.getAttribute("aria-hidden")).toBe("true");
    fireMossEvent({ kind: "ActionPanelClosed" });
  });

  test("startup panel restores the Ghost toolbar and divider without replaying loading", async () => {
    const bar = await vi.importActual<typeof import("../action-panel-titlebar")>("../action-panel-titlebar");
    const { isBrowserChromeActive } = await import("../action-panel-titlebar");
    vi.mocked(isBrowserChromeActive).mockImplementationOnce(bar.isBrowserChromeActive);
    mockShowActionPanelTitlebar.mockImplementationOnce(bar.showActionPanelTitlebar);
    vi.mocked(commands.browserPanelOpen).mockResolvedValueOnce({ panel: ghost, state: "ready" });
    const read = vi.spyOn(await import("../platform/action-panel"), "readPanelChrome").mockResolvedValue({
      revision: 1, address: { host: "writer.example", display: "https://writer.example/ghost/", secure: true },
      name: "Ghost", plugin_icon: null, favicon: null,
    });
    try {
      await makeApp().initialize();
      expect(document.querySelector(".moss-panel-chrome__label")?.textContent).toBe("writer.example");
      expect(document.querySelector(".moss-panel-chrome__public")).not.toBeNull();
      expect(document.getElementById("moss-edit-button")?.style.display).toBe("none");
      expect(mockShowDivider).toHaveBeenCalledOnce();
      expect(mockApplyPreviewTiling).toHaveBeenCalledWith(false, 440);
      expect(mockUpdateDividerPosition).toHaveBeenCalledWith(440);
      expect(panelLoadingVisible()).toBe(false);
      expect(commands.actionPanelLoadingPainted).not.toHaveBeenCalled();
      vi.mocked(setOnSnapFull).mock.lastCall![0]!();
      expect(commands.setPanelFullWidth).toHaveBeenCalledWith(true, null);
    } finally {
      bar.hideActionPanelTitlebar();
      read.mockRestore();
    }
  });

  test("editor prewarm before the browser snapshot leaves Ghost loading", async () => {
    const { resyncActionPanelEdge } = await import("../divider");
    vi.mocked(commands.browserPanelOpen).mockImplementationOnce(async () => {
      fireMossEvent({ kind: "EditorPanelLoaded" });
      return { panel: ghost, state: "loading" };
    });
    await makeApp().initialize();
    expect(resyncActionPanelEdge).toHaveBeenCalledWith();
    expect(panelLoadingVisible()).toBe(true);
    fireMossEvent({ kind: "ActionPanelLoaded" });
    expect(panelLoadingVisible()).toBe(false);
  });

  test("editor completion leaves both the first login and Retry covered until the browser responds", async () => {
    const overlay = await import("../login-failure-overlay");
    const bar = await import("../action-panel-titlebar");
    const cancel = vi.spyOn(overlay, "cancelLoginNavWatchdog");
    vi.mocked(bar.isLoginChromeActive).mockReturnValue(true);
    try {
      await makeApp().initialize();
      for (const retry of [false, true]) {
        fireMossEvent({ kind: "ActionPanelOpened", payload: ghost });
        cancel.mockClear();
        fireMossEvent({ kind: "EditorPanelLoaded" });
        expect(panelLoadingVisible()).toBe(true);
        expect(cancel).not.toHaveBeenCalled();
        if (!retry) {
          fireMossEvent({ kind: "LoginBrowserFailed", payload: { reason: "not_loaded", host: "writer.example" } });
          expect(document.querySelector(".moss-login-failure-overlay__retry")).not.toBeNull();
        } else {
          fireMossEvent({ kind: "ActionPanelLoaded" });
          expect(cancel).toHaveBeenCalled();
        }
        expect(panelLoadingVisible()).toBe(false);
      }
    } finally {
      fireMossEvent({ kind: "ActionPanelClosed" });
      vi.mocked(bar.isLoginChromeActive).mockReturnValue(false);
      cancel.mockRestore();
    }
  });

  test("late shell shows the loading grid until Ghost appears without replaying a cover", async () => {
    vi.mocked(commands.browserPanelOpen).mockResolvedValueOnce({ panel: ghost, state: "loading" });
    await makeApp().initialize();
    expect(panelLoadingVisible()).toBe(true);
    const slot = document.getElementById("moss-panel-loading")!;
    expect(slot.querySelector("[data-title]")?.textContent).toContain("Ghost");
    // No task yet, so no clock to show.
    expect(slot.querySelector("[data-meta]")).toBeNull();
    fireMossEvent(importTick("Opening Ghost…", null, 2000));
    expect(slot.querySelectorAll(".moss-waiting-screen")).toHaveLength(1);
    expect(slot.querySelector("[data-meta]")?.textContent).toContain("0:02");
    expect(commands.actionPanelLoadingPainted).not.toHaveBeenCalled();
    fireMossEvent({ kind: "ActionPanelLoaded" });
    expect(panelLoadingVisible()).toBe(false);
  });

  test("late shell offers retry for a stalled Ghost sign-in", async () => {
    vi.mocked(commands.browserPanelOpen).mockResolvedValueOnce({ panel: ghost, state: "failed" });
    await makeApp().initialize();
    expect(document.querySelector(".moss-login-failure-overlay__retry")).not.toBeNull();
    expect(panelLoadingVisible()).toBe(false);
    fireMossEvent({ kind: "ActionPanelOpened", payload: ghost });
    expect(document.querySelector(".moss-login-failure-overlay__retry")).toBeNull();
    expect(panelLoadingVisible()).toBe(true);
    fireMossEvent({ kind: "ActionPanelClosed" });
  });

  test.each(["ActionPanelLoaded", "LoginBrowserFailed"])("startup still restores chrome when %s beats the loading snapshot", async kind => {
    (commands.browserPanelOpen as Mock).mockImplementationOnce(async () => {
      fireMossEvent({ kind, payload: { reason: "not_loaded", host: "writer.example" } });
      return { panel: ghost, state: "loading" };
    });
    await makeApp().initialize();
    expect(mockShowActionPanelTitlebar).toHaveBeenCalledWith("Ghost", "ghost");
    expect(panelLoadingVisible()).toBe(false);
    expect(!!document.querySelector(".moss-login-failure-overlay__retry")).toBe(kind === "LoginBrowserFailed");
  });

  test("a failure immediately after Open reaches the shell during setup", async () => {
    const events = await import("@symbiosis-lab/moss-ui/ui/utils/moss-events");
    const subscribe = events.onMossEvent;
    const hook = vi.spyOn(events, "onMossEvent").mockImplementation(async (kind, callback) => {
      const off = await subscribe(kind, callback);
      if (kind === "ActionPanelOpened") {
        fireMossEvent({ kind, payload: ghost });
        fireMossEvent({ kind: "LoginBrowserFailed", payload: { reason: "not_loaded", host: "writer.example" } });
      }
      return off;
    });
    try {
      await makeApp().initialize();
      expect(panelLoadingVisible()).toBe(false);
      expect(document.querySelector(".moss-login-failure-overlay__retry")).not.toBeNull();
    } finally {
      fireMossEvent({ kind: "ActionPanelClosed" });
      hook.mockRestore();
    }
  });

  test("startup panel uses a newer divider width while reading Ghost", async () => {
    (commands.browserPanelOpen as Mock).mockImplementationOnce(async () => {
      fireMossEvent({ kind: "DividerPositionChanged", payload: { position: 512 } });
      return { panel: ghost, state: "loading" };
    });
    await makeApp().initialize();
    expect(mockApplyPreviewTiling).toHaveBeenCalledWith(false, 512);
    expect(mockUpdateDividerPosition).toHaveBeenLastCalledWith(512);
  });

  test.each(["ActionPanelClosed", "ActionPanelOpened"])("startup panel yields to %s during the read", async kind => {
    (commands.browserPanelOpen as Mock).mockImplementationOnce(async () => {
      fireMossEvent({ kind, payload: { ...ghost, login: "matters", title: "Matters" } });
      return { panel: ghost, state: "loading" };
    });
    await makeApp().initialize();
    expect(mockShowActionPanelTitlebar).not.toHaveBeenCalledWith("Ghost", "ghost");
    if (kind === "ActionPanelOpened") expect(mockShowActionPanelTitlebar).toHaveBeenCalledWith("Matters", "matters");
    else expect(mockHideDivider).toHaveBeenCalled();
  });

  test("initialize sets isReady true", async () => {
    const app = makeApp();
    expect(app.isReady()).toBe(false);
    await app.initialize();
    expect(app.isReady()).toBe(true);
  });

  test("initialize reports the initial cadence to the backend", async () => {
    // bindCadenceListener is wired with commands.setWatchCadence in app.ts;
    // this exercises that wiring rather than bindCadenceListener in
    // isolation (already covered by cadence-listener.test.ts).
    const app = makeApp();
    await app.initialize();
    expect(commands.setWatchCadence).toHaveBeenCalledWith("live");
  });

  test("initialize is idempotent (second call returns early)", async () => {
    const app = makeApp();
    await app.initialize();
    const listenCallCount = (
      (await import("../platform/listen")).listen as Mock
    ).mock.calls.length;

    // Second call should be a no-op
    await app.initialize();

    const listenCallCountAfter = (
      (await import("../platform/listen")).listen as Mock
    ).mock.calls.length;
    expect(listenCallCountAfter).toBe(listenCallCount);
  });

  test("getPreviewManager returns null before init", () => {
    const app = makeApp();
    expect(app.getPreviewManager()).toBeNull();
  });

  test("getPreviewManager returns instance after init", async () => {
    const app = makeApp();
    await app.initialize();
    expect(app.getPreviewManager()).not.toBeNull();
  });
});

describe("the plugin catalog's doors", () => {
  beforeEach(() => {
    pageSource.invalidate();
    mockGetCurrentUrl.mockReturnValue(null);
    vi.mocked(engine.resolvePageSource).mockResolvedValue({ status: 'ok', data: { source_path: null, is_article: false, syndicated: [], takeover: null } } as any);
    eventCallbacks.clear();
    __resetFullscreenClassForTest();
    setupDOM();
    vi.clearAllMocks();
  });


  afterEach(() => {
    document.body.innerHTML = "";
  });

  // The real modal and catalog, IPC mocked: the catalog's unmount resets its
  // segment and the modal's activateSection decides whether a show() survives.
  const ROSTER = [
    channel({ id: "matters", contributions: ["channel"] }),
    channel({ id: "github", capabilities: ["deploy"], contributions: ["deploy_target"] }),
    channel({ id: "pdf-ocr", capabilities: ["process"], contributions: ["derivations"] }),
  ];
  const selectedSegment = () =>
    document.querySelector<HTMLElement>('.moss-plugin-catalog-view[aria-selected="true"]')?.dataset.view;
  const openApp = async () => {
    Object.assign(commands, {
      getAvailableChannels: vi.fn().mockResolvedValue({ status: "ok", data: structuredClone(ROSTER) }),
      getChannelIcon: vi.fn().mockResolvedValue({ status: "ok", data: "<svg></svg>" }),
    });
    const app = makeApp();
    await app.initialize();
    return app;
  };

  test("the channel rail's + opens the catalog on Channels", async () => {
    await openApp();
    document.getElementById("moss-add-plugin-button")!.click();
    await vi.waitFor(() => expect(selectedSegment()).toBe("channels"));
  });

  // Both doors below reach a modal already showing the catalog, where
  // activateSection returns early and only the show() moves the segment.
  test("the editor's OpenPluginsView turns an open catalog to Channels", async () => {
    const app = await openApp();
    await (app as any).settingsModal.open("channels");
    await vi.waitFor(() => expect(selectedSegment()).toBe("all"));
    fireMossEvent({ kind: "OpenPluginsView" });
    await vi.waitFor(() => expect(selectedSegment()).toBe("channels"));
  });

  test("the Host row's Add a host… turns the catalog to Hosts, and adopts", async () => {
    const app = await openApp();
    const modal = (app as any).settingsModal;
    await modal.open("channels");
    await vi.waitFor(() => expect(selectedSegment()).toBe("all"));
    (modal.sections.get("deployment") as any).onAddHost();
    await vi.waitFor(() => expect(selectedSegment()).toBe("hosts"));
    expect((app as any).pluginCatalog.adoptHosts).toBe(true);
  });

  test("the settings rail's entry, after a channel door, opens on every plugin", async () => {
    const app = await openApp();
    document.getElementById("moss-add-plugin-button")!.click();
    await vi.waitFor(() => expect(selectedSegment()).toBe("channels"));
    const modal = (app as any).settingsModal;
    modal.close();
    await modal.open("channels");
    await vi.waitFor(() => expect(selectedSegment()).toBe("all"));
  });
});

describe("a window shown before its folder was ready", () => {
  // Rust shows the window at once and sends the folder with `config-ready`
  // (system/utils/open.rs). Everything the app built at boot for "this
  // folder" was built for none, so the first `config-ready` must build the
  // folder's settings again; a window that had its folder at boot must not.
  beforeEach(() => {
    pageSource.invalidate();
    mockGetCurrentUrl.mockReturnValue(null);
    vi.mocked(engine.resolvePageSource).mockResolvedValue({ status: 'ok', data: { source_path: null, is_article: false, syndicated: [], takeover: null } } as any);
    eventCallbacks.clear();
    __resetFullscreenClassForTest();
    setupDOM();
    vi.clearAllMocks();
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  const openWith = async (bootFolder: string | null, readyFolder: string) => {
    const { getBuildConfig } = await import("../platform/build");
    (getBuildConfig as Mock).mockReturnValue(bootFolder ? { folder_path: bootFolder } : null);
    const app = makeApp();
    const reinit = vi.spyOn(app as any, "reinitializeSettingsForFolder").mockResolvedValue(undefined);
    await app.initialize();
    await getLegacyListener("config-ready")!({ payload: { folder_path: readyFolder, auto_serve: true } });
    (getBuildConfig as Mock).mockReturnValue({ folder_path: "/test/folder" });
    return reinit;
  };

  test("its first config-ready registers the folder's settings", async () => {
    expect(await openWith(null, "/Users/test/my-blog")).toHaveBeenCalledWith("/Users/test/my-blog");
  });

  test("a folder that reached it while it booted, and whose event it missed, registers the folder's settings", async () => {
    const { getBuildConfig } = await import("../platform/build");
    (getBuildConfig as Mock).mockReturnValue(null);
    const app = makeApp();
    const reinit = vi.spyOn(app as any, "reinitializeSettingsForFolder").mockResolvedValue(undefined);
    vi.spyOn(app as any, "initializePreviewSystem").mockImplementation(async () => {
      (getBuildConfig as Mock).mockReturnValue({ folder_path: "/Users/test/my-blog" });
    });
    await app.initialize();
    (getBuildConfig as Mock).mockReturnValue({ folder_path: "/test/folder" });
    expect(reinit).toHaveBeenCalledWith("/Users/test/my-blog");
  });

  test("a window opened with its folder keeps the settings it booted with", async () => {
    expect(await openWith("/Users/test/my-blog", "/Users/test/my-blog")).not.toHaveBeenCalled();
  });

  test("a window opened with its folder gives the channel buttons that folder before any config-ready", async () => {
    const { getBuildConfig } = await import("../platform/build");
    const { PublicationManager } = await import("../workflows/publication/publication-manager");
    (getBuildConfig as Mock).mockReturnValue({ folder_path: "/Users/test/my-blog" });
    await makeApp().initialize();
    (getBuildConfig as Mock).mockReturnValue({ folder_path: "/test/folder" });
    const manager = vi.mocked(PublicationManager).mock.results.at(-1)!.value;
    expect(manager.setFolderPath).toHaveBeenCalledWith("/Users/test/my-blog");
  });
});

describe("MossApp event listeners", () => {
  let app: MossApp;

  beforeEach(async () => {
    pageSource.invalidate();
    mockGetCurrentUrl.mockReturnValue(null);
    vi.mocked(engine.resolvePageSource).mockResolvedValue({ status: 'ok', data: { source_path: null, is_article: false, syndicated: [], takeover: null } } as any);
    eventCallbacks.clear();
    // The shared fullscreen helper is idempotent via a module-level latch; reset
    // it so each test re-registers its listeners after eventCallbacks.clear().
    __resetFullscreenClassForTest();
    setupDOM();
    vi.clearAllMocks();

    app = makeApp();
    await app.initialize();
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  test("ActionPanelOpened adds class and shows divider", () => {
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Hugo", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true, login: null } });

    const container = document.querySelector(".moss-preview-container");
    expect(container?.classList.contains("action-panel-open")).toBe(true);
    expect(mockUpdateDividerPosition).toHaveBeenCalledWith(400);
    expect(mockShowDivider).toHaveBeenCalled();
    expect(mockShowActionPanelTitlebar).toHaveBeenCalledWith("Hugo", null);
  });

  test("a Matters panel as wide as the window hides the preview's address controls until it closes", () => {
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: window.innerWidth, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });
    expect(document.body.classList.contains("moss-panel-fills")).toBe(true);
    fireMossEvent({ kind: "ActionPanelClosed", payload: null });
    expect(document.body.classList.contains("moss-panel-fills")).toBe(false);
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });
    expect(document.body.classList.contains("moss-panel-fills")).toBe(false);
  });

  test("directory settlement retries the pending editor only for the active folder", () => {
    const shell = app as unknown as { link: { staleSource: { onFilesArrived(): Promise<void> } } };
    const retry = vi.spyOn(shell.link.staleSource, 'onFilesArrived').mockResolvedValue(undefined);
    fireMossEvent({ kind: 'SourceStructureSettled', payload: { folder_path: '/vault/previous', path: '/vault/previous/posts', outcome: 'Ready' } });
    expect(retry).not.toHaveBeenCalled();
    fireMossEvent({ kind: 'SourceStructureSettled', payload: { folder_path: '/test/folder', path: '/test/folder/posts', outcome: 'Failed' } });
    expect(retry).not.toHaveBeenCalled();
    fireMossEvent({ kind: 'SourceStructureSettled', payload: { folder_path: '/test/folder', path: '/test/folder/posts', outcome: 'Ready' } });
    expect(retry).toHaveBeenCalledOnce();
  });

  // InsetLeft model: a below-titlebar occupant must end in tiledMode=false
  // (--action-panel-width = width, preview full-window), not the origin-shift
  // Tiled model that showDivider() temporarily sets. applyPreviewTiling(false, w)
  // corrects this immediately in the ActionPanelOpened handler.
  test("ActionPanelOpened for browser-panel (is_below_titlebar:true) calls applyPreviewTiling(false, width) to enter left-inset model", () => {
    mockApplyPreviewTiling.mockClear();
    mockUpdateDividerPosition.mockClear();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });

    // applyPreviewTiling(false, 500) must be called — this sets tiledMode=false
    // and --action-panel-width=500 (the InsetLeft / left-inset model).
    expect(mockApplyPreviewTiling).toHaveBeenCalledWith(false, 500);
    // updateDividerPosition is also called to seed cachedPosition.
    expect(mockUpdateDividerPosition).toHaveBeenCalledWith(500);
  });

  // For a full-height occupant (editor/composer, is_below_titlebar:false),
  // applyPreviewTiling must NOT be called from the ActionPanelOpened handler
  // (the Rust PreviewTiling event drives the Tiled model for full-height occupants).
  test("ActionPanelOpened for editor (is_below_titlebar:false) does NOT call applyPreviewTiling", () => {
    mockApplyPreviewTiling.mockClear();
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });

    expect(mockApplyPreviewTiling).not.toHaveBeenCalled();
  });

  test("an editor opened as wide as the window takes the full-width mode, not a grow morph", async () => {
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click();
    vi.mocked(invoke).mockClear();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: window.innerWidth, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });
    await Promise.resolve();

    expect(vi.mocked(invoke)).toHaveBeenCalledWith("set_panel_full_width", { full: true });
    expect(vi.mocked(animateEditorOpen)).not.toHaveBeenCalled();
  });

  test("ActionPanelClosed removes class and hides divider", () => {
    // First open the plugin window so the class is added
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Test", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });

    const container = document.querySelector(".moss-preview-container");
    expect(container?.classList.contains("action-panel-open")).toBe(true);
    expect(panelLoadingVisible()).toBe(true);

    // Now close it
    fireMossEvent({ kind: "ActionPanelClosed" });
    expect(panelLoadingVisible()).toBe(false);

    expect(container?.classList.contains("action-panel-open")).toBe(false);
    expect(mockHideDivider).toHaveBeenCalled();
    expect(mockHideActionPanelTitlebar).toHaveBeenCalled();
    expect(panelLoadingVisible()).toBe(false);
  });

  // An "Editor"-titled ActionPanelOpened restores the current-view mirror
  // even when it was cleared by a stale ActionPanelClosed (matters plugin /
  // moss-api drives open_editor outside switchTo). This re-arms the
  // editor:load-source gate so the editor receives its source after reopen.
  test("ActionPanelOpened with title 'Editor' restores currentView after a stale close", () => {
    // Editor open via the pencil sets currentView = editorPanelView.
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });
    const mgr = app.getActionPanelManager();
    expect(mgr?.getCurrentView()).not.toBeNull();

    // A stale external close clears the mirror even though the editor webview is
    // about to be reopened/navigated by the plugin flow.
    fireMossEvent({ kind: "ActionPanelClosed" });
    expect(mgr?.getCurrentView()).toBeNull();

    // The plugin reopens the editor via Rust open_editor → ActionPanelOpened
    // with title "Editor". The mirror is restored (no switchTo involved).
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });
    expect(mgr?.getCurrentView()).not.toBeNull();
  });

  test("dragging the email composer shut asks the composer to shut", () => {
    const shut = vi.spyOn(composerPanel, "shutEmailComposer").mockImplementation(() => {});
    app.getActionPanelManager()!.setCurrentView(new composerPanel.EmailComposerPanelView());
    vi.mocked(setOnSnapClose).mock.calls.at(-1)![0]();
    expect(shut).toHaveBeenCalledTimes(1);
  });

  test("ActionPanelOpened for the EDITOR does not raise the browser loading grid (editor owns its loading state)", () => {
    // The editor's honest loading state is its in-document static skeleton;
    // only a browser-panel open (is_below_titlebar) raises the grid.
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });

    expect(panelLoadingVisible()).toBe(false);
    expect(document.querySelector("#moss-panel-loading #blueprint-canvas")).toBeNull();
  });

  test("ActionPanelOpened for a browser panel raises the grid in #moss-panel-loading", () => {
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });

    expect(panelLoadingVisible()).toBe(true);
    expect(document.querySelector("#moss-panel-loading #blueprint-canvas")).not.toBeNull();
  });

  test("a new panel waits on the loading view: the shell answers its cover only once that frame is painted", () => {
    const frames: FrameRequestCallback[] = [];
    const raf = vi.spyOn(window, "requestAnimationFrame").mockImplementation((cb) => frames.push(cb));
    const painted = vi.mocked(commands.actionPanelLoadingPainted);
    painted.mockClear();
    try {
      fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "LinkedIn", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true, login: null, cover: 7 } });
      expect(panelLoadingVisible()).toBe(true);
      expect(painted).not.toHaveBeenCalled();
      frames.shift()!(0);
      expect(painted).not.toHaveBeenCalled();
      frames.shift()!(16);
      expect(painted).toHaveBeenCalledWith(7);
    } finally {
      raf.mockRestore();
    }
  });

  test("ActionPanelLoaded clears the browser loading grid", () => {
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });
    expect(panelLoadingVisible()).toBe(true);

    fireMossEvent({ kind: "ActionPanelLoaded" });
    expect(panelLoadingVisible()).toBe(false);
    expect(document.querySelector("#moss-panel-loading #blueprint-canvas")).toBeNull();
  });

  test("LoginBrowserFailed clears the loading grid so the failure view paints", () => {
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });
    expect(panelLoadingVisible()).toBe(true);

    fireMossEvent({ kind: "LoginBrowserFailed", payload: { reason: "unreachable", host: "blog.example.test" } });
    expect(panelLoadingVisible()).toBe(false);
    expect(document.querySelector(".moss-login-failure-overlay__message")?.textContent).toBe("Can't reach blog.example.test.");
  });

  test("a channel page that comes after its failure replaces the message", () => {
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Substack", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true, login: null } });
    fireMossEvent({ kind: "LoginBrowserFailed", payload: { reason: "not_loaded", host: "" } });
    expect(document.querySelector(".moss-login-failure-overlay__message")?.textContent).toBe("The page didn't load.");

    fireMossEvent({ kind: "ActionPanelLoaded" });
    expect(document.querySelector(".moss-login-failure-overlay__message")).toBeNull();
  });

  test("ActionPanelOpened for a PLUGIN (non-Editor title) does NOT restore the editor currentView", () => {
    const mgr = app.getActionPanelManager();
    // Ensure the editor isn't current, then a plugin opens.
    fireMossEvent({ kind: "ActionPanelClosed" });
    expect(mgr?.getCurrentView()).toBeNull();

    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Hugo", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true, login: null } });

    // A plugin title must not be mistaken for the editor — currentView stays null.
    expect(mgr?.getCurrentView()).toBeNull();
  });

  test("ActionPanelOpened for a PLUGIN over a LIVE editor clears the stale editor mirror", async () => {
    const mgr = app.getActionPanelManager();
    // Editor is the current view (opened via the pencil + the 'Editor' event).
    (document.getElementById("moss-edit-button") as HTMLElement).click();
    // Let the async editor mount (switchTo → openEditor) settle so the
    // editorPanelView identity is canonical before the plugin event — the mount
    // can otherwise leak a second EditorPanelView instance into the mirror, which
    // would skip the identity-gated clear and make this test order-sensitive.
    await Promise.resolve();
    await Promise.resolve();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });
    expect(mgr?.getCurrentView()).not.toBeNull();

    // A plugin (non-Editor title) opens over it via open_action_panel. Plugins
    // don't use PanelView, so the mirror is now STALE — it must be cleared so the
    // geometry branch takes the plugin path, not the editor split.
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Hugo", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true, login: null } });
    expect(mgr?.getCurrentView()).toBeNull();
  });

  test("FullscreenChanged true adds fullscreen-mode class", () => {
    fireMossEvent({ kind: "FullscreenChanged", payload: { is_fullscreen: true } });

    expect(document.body.classList.contains("fullscreen-mode")).toBe(true);
  });

  test("FullscreenChanged false removes fullscreen-mode class", () => {
    // First add the class
    document.body.classList.add("fullscreen-mode");
    expect(document.body.classList.contains("fullscreen-mode")).toBe(true);

    // Then remove via event
    fireMossEvent({ kind: "FullscreenChanged", payload: { is_fullscreen: false } });

    expect(document.body.classList.contains("fullscreen-mode")).toBe(false);
  });

  test("ShowToast event routes an `ack` confirmation through toastManager.showAck", async () => {
    // The queued ShowToast is rendered by feedback/app-feedback.ts, which calls
    // toastManager directly (not UIUtils). Spy at the live call site.
    const showAckSpy = vi.spyOn(toastManager, "showAck");

    await deliverQueued({
      kind: "ShowToast",
      payload: {
        what: "Deploy succeeded",
        severity: "ShippedDegraded",
        ack: true,
        actions: [{ label: "View site", event: "deploy:open-url" }],
        duration: 5000,
        persistent: false,
        dismissible: true,
        id: "deploy-1",
      },
    });

    expect(showAckSpy).toHaveBeenCalledWith("Deploy succeeded", {
      duration: 5000,
      // A key that is not a link becomes a button that sends the key to Rust.
      actions: [{ label: "View site", onClick: expect.any(Function) }],
      dismissible: true,
      id: "deploy-1",
      persistent: false,
    });

    showAckSpy.mockRestore();
  });

  test("ShowToast event maps an advisory severity to the showToast input", async () => {
    const showToastSpy = vi.spyOn(toastManager, "showToast");

    await deliverQueued({
      kind: "ShowToast",
      payload: {
        what: "Heads up",
        severity: "NeedsAction",
        ack: false,
        actions: null,
        duration: 5000,
        persistent: false,
        dismissible: true,
        id: "adv-1",
      },
    });

    expect(showToastSpy).toHaveBeenCalledWith(
      { what: "Heads up", severity: "NeedsAction" },
      expect.objectContaining({ duration: 5000, dismissible: true, id: "adv-1" })
    );

    showToastSpy.mockRestore();
  });

  test("ShowToast bounds duration to minimum 2000", async () => {
    const showToastSpy = vi.spyOn(toastManager, "showToast");

    await deliverQueued({
      kind: "ShowToast",
      payload: {
        what: "Quick flash",
        severity: "ShippedDegraded",
        ack: false,
        actions: null,
        duration: 500, // Below minimum
        persistent: false,
        dismissible: null,
        id: null,
      },
    });

    // Duration should be clamped to 2000
    expect(showToastSpy).toHaveBeenCalledWith(
      { what: "Quick flash", severity: "ShippedDegraded" },
      expect.objectContaining({ duration: 2000 })
    );

    showToastSpy.mockRestore();
  });

  test("ShowToast bounds duration to maximum 30000", async () => {
    const showToastSpy = vi.spyOn(toastManager, "showToast");

    await deliverQueued({
      kind: "ShowToast",
      payload: {
        what: "Long toast",
        severity: "NeedsAction",
        ack: false,
        actions: null,
        duration: 60000, // Above maximum
        persistent: false,
        dismissible: null,
        id: null,
      },
    });

    // Duration should be clamped to 30000
    expect(showToastSpy).toHaveBeenCalledWith(
      { what: "Long toast", severity: "NeedsAction" },
      expect.objectContaining({ duration: 30000 })
    );

    showToastSpy.mockRestore();
  });

  test("ShowToastUpdate: send-log success passes the ticket id as inlineCopy, others clear it (real runtime path)", async () => {
    // Ground truth (../../crates/moss-desktop/src/lib.rs ~972-995): the spinner is emitted via
    // ShowToast (id "send-logs", no ticket); the SUCCESS "Logs sent: <id>"
    // arrives via ShowToastUpdate with id "send-logs". The copy affordance is
    // injected on the ShowToastUpdate path — that is where the ticket appears.
    //
    // `inlineCopy`, NOT an action: an action renders into `.moss-toast-actions`,
    // which the locked toast grid pins to row 2, putting the button on a second
    // line under a one-line confirmation. Geometry guard: the `inline-copy` case
    // in tests/render-gates/app/toast-layout.spec.ts.
    const updateToastSpy = vi.spyOn(toastManager, "updateToast");

    const update = (id: string, what: string, severity = "ShippedDegraded") =>
      deliverQueued({
        kind: "ShowToastUpdate",
        payload: {
          id, what, severity,
          ack: true,   // send-log success is acked
          actions: null,
          duration: 5000,
          persistent: false,
          dismissible: true,
        },
      });

    await update("send-logs", "Logs sent: LOG-WXYZ-T0001-06-24");
    expect(updateToastSpy).toHaveBeenCalled();
    const [updatedId, updates] = updateToastSpy.mock.calls[0];
    expect(updatedId).toBe("send-logs");
    expect(updates.inlineCopy).toBe("LOG-WXYZ-T0001-06-24");
    // No actions on the payload and none injected → the row never exists.
    expect(updates.actions).toBeUndefined();

    // A message with no ticket clears any inline copy left by a prior update.
    await update("deploy-1", "Deploy succeeded");
    const [, plain] = updateToastSpy.mock.calls[1];
    expect(plain.inlineCopy).toBe("");
    expect(plain.actions).toBeUndefined();

    updateToastSpy.mockRestore();
  });

  test("build-config-changed updates deploy handler and restarts build", async () => {
    const cb = getLegacyListener("build-config-changed");
    expect(cb).toBeDefined();

    await cb!({
      payload: {
        folder_path: "/Users/test/my-blog",
        target_file: null,
      },
    });

    expect(mockUpdateFolderPath).toHaveBeenCalledWith("/Users/test/my-blog");
    expect(mockReloadPlugins).toHaveBeenCalled();
    // The trailing three are the wait screen's title/location-line inputs
    // (folder_name/parent_display/cloud_provider_label) — undefined here
    // because this payload doesn't set them, same as a real event from a
    // backend build predating this fields.
    expect(mockStartBuild).toHaveBeenCalledWith(
      "/Users/test/my-blog",
      true,
      undefined,
      undefined,
      undefined,
      undefined
    );
  });

  test("editor:ready listener is not registered", () => {
    // The editor:ready handshake was replaced by direct editor:load-source forwarding.
    const cb = getLegacyListener("editor:ready");
    expect(cb).toBeUndefined();
  });

  test("native chrome invalidation reads metadata without trusting a page payload", () => {
    const cb = getLegacyListener("panel-chrome-changed");
    cb!({ payload: { host: "spoofed.test", secure: true } } as any);
    expect(mockRefreshActionPanelChrome).toHaveBeenCalledWith();
    expect(eventCallbacks.has("action-panel-title-changed")).toBe(false);
    expect(eventCallbacks.has("browser-url-changed")).toBe(false);
  });

  test("pencil hides when the editor opens", () => {
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;

    // Click the edit button to trigger toggleEditor (mount is async); pencil
    // sync happens in the ActionPanelOpened handler.
    mainPencil.click();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });

    expect(mainPencil.style.display).toBe("none");
    expect(mainPencil.classList.contains("active")).toBe(false);
    expect(mainPencil.getAttribute("aria-pressed")).toBe("false");
  });

  test("ActionPanelClosed restores the pencil", () => {
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;

    // Open editor first
    mainPencil.click();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });
    expect(mainPencil.style.display).toBe("none");

    // Simulate external panel close
    fireMossEvent({ kind: "ActionPanelClosed" });

    expect(mainPencil.classList.contains("active")).toBe(false);
    expect(mainPencil.getAttribute("aria-pressed")).toBe("false");
    expect(mainPencil.style.display).toBe("");
  });

  test("editor:close-requested event is no longer registered", () => {
    // The editor close button was removed — no editor:close-requested listener
    const cb = getLegacyListener("editor:close-requested");
    expect(cb).toBeUndefined();
  });

  // Regression: the corner Edit (pencil) affordance must hide for
  // ANY action panel that opens — not just the editor. A plugin browser-panel
  // (matters publish editor, OAuth, etc.) opens via open_action_panel and emits
  // ActionPanelOpened with a non-"Editor" title; the slot is "in progress", so
  // the redundant pencil must hide. It previously stayed visible because the
  // hide lived only in the editor branch of the handler.
  test("pencil button is hidden when a PLUGIN action panel opens (browser-panel)", () => {
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;

    // No pencil click → currentView stays null → the plugin (browser-panel)
    // branch of ActionPanelOpened is taken.
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });

    expect(mainPencil.style.display).toBe("none");
  });

  test("pencil button reappears after a PLUGIN action panel closes", () => {
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;

    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });
    expect(mainPencil.style.display).toBe("none");

    fireMossEvent({ kind: "ActionPanelClosed" });
    expect(mainPencil.style.display).toBe("");
  });

  // SSOT extension-point guard: a future occupant with hides_edit=false must
  // leave the pencil visible even when shows_plugin_titlebar=true (i.e. geometry
  // and pencil visibility are independent intrinsics on the event).
  test("pencil stays visible when an occupant does NOT hide the edit affordance", () => {
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;

    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 400, title: "SomePanel", shows_plugin_titlebar: true, hides_edit: false, is_below_titlebar: true } });

    expect(mainPencil.style.display).toBe("");
  });

  // Regression guard: the editor open path (shows_plugin_titlebar: false) must
  // NOT show the plugin titlebar or the loading grid, and must actively HIDE them (the chrome
  // is a TOTAL function of the event — a warm occupant swap has no ActionPanelClosed).
  test("editor open does NOT show the plugin titlebar and hides any stale one", () => {
    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click();
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });

    expect(mockShowActionPanelTitlebar).not.toHaveBeenCalled();
    expect(mockHideActionPanelTitlebar).toHaveBeenCalled();
    expect(panelLoadingVisible()).toBe(false);
  });

  // Browser→editor warm-open (no ActionPanelClosed between): the browser panel's
  // titlebar and loading grid must both go, or a stale loader covers the editor.
  test("browser→editor warm-open clears the stale loading grid and titlebar (no ActionPanelClosed between)", () => {
    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Matters", shows_plugin_titlebar: true, hides_edit: true, is_below_titlebar: true } });
    expect(panelLoadingVisible()).toBe(true);
    mockHideActionPanelTitlebar.mockClear();

    fireMossEvent({ kind: "ActionPanelOpened", payload: { width: 500, title: "Editor", shows_plugin_titlebar: false, hides_edit: true, is_below_titlebar: false } });
    expect(mockHideActionPanelTitlebar).toHaveBeenCalled();
    expect(panelLoadingVisible()).toBe(false);
  });

  // ── ReturnToEditor + onboarding latch reset ────────────────────────────────

  // Regression: login cancel/failure left an empty action panel because the
  // onboarding latch (onboardingAutoOpenedFolder) was still armed. The
  // ReturnToEditor event must clear both latch fields so openEditorForOnboarding
  // can fire again for the current folder.
  test("ReturnToEditor event clears the onboarding latch", async () => {
    // Simulate a prior empty-folder auto-open that armed the latch.
    // We fire the ReturnToEditor MossEvent (the matters plugin sends it after
    // login cancel) and verify the latch fields are cleared.
    fireMossEvent({ kind: "ReturnToEditor" });
    const latch = app.getOnboardingLatch();
    expect(latch.autoOpenedFolder).toBeNull();
    expect(latch.mounting).toBe(false);
  });

  // Regression: the onboarding latch must reset when the active
  // folder changes via build-config-changed, so a SUBSEQUENT empty folder
  // re-fires openEditorForOnboarding. The latch is per-folder, not global.
  test("build-config-changed resets the onboarding latch on folder change", async () => {
    const cb = getLegacyListener("build-config-changed");
    expect(cb).toBeDefined();

    // Switch to a new folder — the latch must be cleared so the new folder
    // gets its own initial auto-open.
    await cb!({ payload: { folder_path: "/Users/test/empty-blog-2", target_file: null } });

    const latch = app.getOnboardingLatch();
    expect(latch.autoOpenedFolder).toBeNull();
    expect(latch.mounting).toBe(false);
  });

  // Opening stays synchronous while the shared page owner resolves in the background.
  test("Edit-button open with a stale (ambiguous) cache re-resolves and corrects the surface via editor:load-source", async () => {
    const { commands } = await import("../bindings");
    const { emit } = await import("../platform/listen");

    // Preview is currently showing a no-home subfolder page; the shell's
    // cache hasn't caught up yet (both null), matching a fresh app / a nav
    // whose PREVIEW_URL_CHANGED resolve hasn't landed yet.
    mockGetCurrentUrl.mockReturnValue("http://localhost:8080/writings/");
    (engine.resolvePageSource as Mock).mockResolvedValue({
      status: "ok",
      data: {
        source_path: null,
        is_article: false,
        syndicated: [],
        takeover: folderHomeTakeover("/Users/test/folder/Writings", "Writings"),
      },
    });

    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click();

    // Native mounting stays synchronous; a bare node is neutral until the
    // shared page result arrives over the editor transport.
    expect(commands.openEditor).toHaveBeenCalledWith(null, false, null);

    // The background re-resolve fires for the CURRENT preview URL.
    await vi.waitFor(() => {
      expect(engine.resolvePageSource).toHaveBeenCalledWith("/writings/");
    });

    // The mounted editor asks for its page; once the answer lands with real
    // folder identity it reaches the editor over editor:load-source.
    eventCallbacks.get("editor:request-page")!.at(-1)!({ payload: undefined });
    await vi.waitFor(() => {
      expect(emit).toHaveBeenCalledWith("editor:load-source", {
        sourcePath: null,
        isRoot: false,
        takeover: folderHomeTakeover("/Users/test/folder/Writings", "Writings"),
        pending: null,
      });
    });
  });

  // Race: a genuine navigation lands WHILE the stale-cache re-resolve for the
  // page the editor was opened on is still in flight. The re-resolve must not
  // clobber the fresher, already-correct surface the real navigation just
  // applied — the same hazard `emitUrlChangedEvent` guards against in
  // navigation-manager.ts (only apply a resolve if the live URL still matches).
  test("Edit-button stale re-resolve does not clobber a fresher navigation that lands first", async () => {
    const { commands } = await import("../bindings");
    const { emit } = await import("../platform/listen");

    mockGetCurrentUrl.mockReturnValue("http://localhost:8080/writings/");
    let resolveStale!: (v: unknown) => void;
    (engine.resolvePageSource as Mock).mockReturnValue(
      new Promise((resolve) => { resolveStale = resolve; })
    );

    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click();
    await vi.waitFor(() => {
      expect(engine.resolvePageSource).toHaveBeenCalledWith("/writings/");
    });
    (emit as Mock).mockClear();

    // A genuine navigation to a DIFFERENT page lands before the stale
    // /writings/ resolve settles: the preview is now showing a real article.
    mockGetCurrentUrl.mockReturnValue("http://localhost:8080/about-me/");

    // The stale /writings/ resolve finally lands with real folder identity.
    resolveStale({
      status: "ok",
      data: {
        source_path: null,
        is_article: false,
        syndicated: [],
        takeover: folderHomeTakeover("/Users/test/folder/Writings", "Writings"),
      },
    });
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();

    // The stale answer must NOT be applied — the live URL has moved on.
    expect(emit).not.toHaveBeenCalledWith("editor:load-source", expect.anything());
  });

  // If the editor is closed before the stale-cache re-resolve lands, the
  // correction must not reopen/repaint it (getCurrentView() no longer matches).
  test("Edit-button stale re-resolve does not emit once the editor has been closed", async () => {
    const { commands } = await import("../bindings");
    const { emit } = await import("../platform/listen");

    mockGetCurrentUrl.mockReturnValue("http://localhost:8080/writings/");
    let resolveStale!: (v: unknown) => void;
    (engine.resolvePageSource as Mock).mockReturnValue(
      new Promise((resolve) => { resolveStale = resolve; })
    );

    const mainPencil = document.getElementById("moss-edit-button") as HTMLElement;
    mainPencil.click(); // open
    await vi.waitFor(() => {
      expect(engine.resolvePageSource).toHaveBeenCalledWith("/writings/");
    });

    mainPencil.click(); // close, before the resolve lands
    (emit as Mock).mockClear();

    resolveStale({
      status: "ok",
      data: {
        source_path: null,
        is_article: false,
        syndicated: [],
        takeover: folderHomeTakeover("/Users/test/folder/Writings", "Writings"),
      },
    });
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();

    expect(emit).not.toHaveBeenCalledWith("editor:load-source", expect.anything());
  });
});


describe('the preview-features setting', () => {
  beforeEach(() => {
    pageSource.invalidate();
    eventCallbacks.clear();
    __resetFullscreenClassForTest();
    setupDOM();
    vi.clearAllMocks();
  });

  test.each([false, true])('a live toggle to %s wins over the delayed initial config', async (on) => {
    let finish!: (v: unknown) => void;
    vi.mocked(commands.getAppConfig).mockReturnValue(new Promise(resolve => { finish = resolve; }) as any);
    await makeApp().initialize();
    fireMossEvent({ kind: 'PreviewFeatures', payload: { on } });
    finish({ status: 'ok', data: { experimental: { preview_features: !on } } });
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(mockSetEditsOnPreview).toHaveBeenLastCalledWith(on);
  });

  test('the preview is off until the setting is read on, then follow each save', async () => {
    let finish!: (v: unknown) => void;
    vi.mocked(commands.getAppConfig).mockReturnValue(new Promise(resolve => { finish = resolve; }) as any);
    await makeApp().initialize();
    expect(mockSetEditsOnPreview).toHaveBeenLastCalledWith(false);

    finish({ status: 'ok', data: { experimental: { preview_features: true } } });
    await vi.waitFor(() => expect(mockSetEditsOnPreview).toHaveBeenLastCalledWith(true));

    fireMossEvent({ kind: 'PreviewFeatures', payload: { on: false } });
    expect(mockSetEditsOnPreview).toHaveBeenLastCalledWith(false);
  });
});

describe('the pencil, by every way into the editor', () => {
  let app: MossApp;
  beforeEach(async () => {
    pageSource.invalidate();
    eventCallbacks.clear();
    __resetFullscreenClassForTest();
    setupDOM();
    vi.clearAllMocks();
    vi.mocked(commands.getAppConfig).mockResolvedValue({ status: 'ok', data: {} } as any);
    mockGetCurrentUrl.mockReturnValue('http://localhost:8080/');
    vi.mocked(engine.resolvePageSource).mockResolvedValue({ status: 'ok', data: { source_path: '/test/folder/index.md', takeover: null, is_article: false, syndicated: [] } } as any);
    app = makeApp();
    await app.initialize();
  });
  afterEach(() => pageSource.invalidate());

  const pencil = () => document.getElementById('moss-edit-button')!;
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
  const editorIsOpen = () => (app as any).actionPanelManager.getCurrentView() === (app as any).editorPanelView;
  const panelOpened = (title: string) => fireMossEvent({ kind: 'ActionPanelOpened', payload: { width: 500, title, hides_edit: true, shows_plugin_titlebar: title !== 'Editor', is_below_titlebar: title !== 'Editor' } });
  const previewFeatures = (on: boolean) => fireMossEvent({ kind: 'PreviewFeatures', payload: { on } });
  const resolved = (sourcePath: string | null) => ({ status: 'ok', data: { source_path: sourcePath, takeover: null, is_article: false, syndicated: [] } }) as any;

  // Each opens the editor the way the user would; the backend then reports the
  // open panel. A backend-driven open (`moss edit`, a Markdown file forwarded
  // at launch) reaches the shell only as that report.
  const ways: Record<string, () => Promise<void>> = {
    'the pencil': async () => { pencil().click(); await settle(); },
    '⌘E': async () => { document.dispatchEvent(new KeyboardEvent('keydown', { key: 'e', ...(isMacPlatform() ? { metaKey: true } : { ctrlKey: true }) })); await settle(); },
    'a file opened by name': async () => { eventBusOn(Events.OPEN_FILE_IN_EDITOR)({ path: 'posts/a.md' }); await settle(); },
    'the context menu\'s Edit this page': async () => {
      await (app as any).openPreviewContextMenu({ type: 'moss-context-menu', x: 1, y: 1, page: 'http://localhost:8080/', targets: [] });
      const row = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((item) => item.textContent === 'Edit this page');
      row!.click();
      await settle();
    },
    'the backend, at launch': async () => {},
    'the empty-folder editor coming back': async () => { fireMossEvent({ kind: 'ReturnToEditor' }); await settle(); await settle(); },
  };
  const eventBusOn = (event: string) => vi.mocked(eventBus.on).mock.calls.filter(([name]) => name === event).at(-1)![1] as (data: unknown) => void;

  test.each(Object.keys(ways))('opening the editor by %s hides the pencil', async (way) => {
    await ways[way]();
    if (way !== 'the backend, at launch') {
      expect(editorIsOpen()).toBe(true);
      expect(pencil().style.display).toBe('none');
    }
    panelOpened('Editor');
    expect(editorIsOpen()).toBe(true);
    expect(pencil().style.display).toBe('none');
  });

  test("a menu row for the page opens the page's file when the editor shows another one", async () => {
    await ways['the pencil']();
    for (const said of eventCallbacks.get('editor:file-ready') ?? []) said({ payload: { path: 'footer.md' } });
    const { emit } = await import('../platform/listen');
    vi.mocked(emit).mockClear();
    await (app as any).openPreviewContextMenu({
      type: 'moss-context-menu', x: 1, y: 1, page: 'http://localhost:8080/',
      targets: [{ kind: 'body-line', line: 7, element: 'p' }], styles: [], link: null, image: null, selection: null,
    });
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((item) => item.textContent?.startsWith('Edit paragraph'))!.click();
    await settle();
    expect(emit).toHaveBeenCalledWith('editor:load-file', { filePath: 'index.md' });
  });

  test.each(Object.keys(ways))('with preview features on, opening the editor by %s hides the pencil too', async (way) => {
    previewFeatures(true);
    await ways[way]();
    panelOpened('Editor');
    expect(editorIsOpen()).toBe(true);
    expect(pencil().style.display).toBe('none');
  });

  test('pointing is available exactly while the editor is open and Preview features are on', async () => {
    setPointAvailable(false);
    await previewFeatures(true);
    expect(pointing()).toEqual([false, true]);
    await ways['the pencil']();
    panelOpened('Editor');
    expect(pointing()).toEqual([true, true]);
    await previewFeatures(false);
    expect(pointing()).toEqual([true, false]);
    await previewFeatures(true);
    expect(pointing()).toEqual([true, true]);
    fireMossEvent({ kind: 'ActionPanelClosed' });
    expect(pointing()).toEqual([false, true]);
  });

  test('the prior occupant closing as the editor replaces it leaves the pencil hidden', async () => {
    panelOpened('Matters');
    expect(pencil().style.display).toBe('none');
    await ways['⌘E']();
    fireMossEvent({ kind: 'ActionPanelClosed' });
    panelOpened('Editor');
    expect(editorIsOpen()).toBe(true);
    expect(pencil().style.display).toBe('none');
  });

  test('on macOS the editor key is ⌘E, and Ctrl+E leaves the editor closed', async () => {
    const platform = vi.spyOn(window.navigator, 'platform', 'get').mockReturnValue('MacIntel');
    try {
      const press = async (mods: KeyboardEventInit) => {
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'e', ...mods }));
        await settle();
      };
      await press({ ctrlKey: true });
      expect(editorIsOpen()).toBe(false);
      await press({ metaKey: true });
      expect(editorIsOpen()).toBe(true);
    } finally {
      platform.mockRestore();
    }
  });

  test('on a generated page with no panel open the pencil shows, before and after the editor', async () => {
    mockGetCurrentUrl.mockReturnValue('http://localhost:8080/feed/');
    vi.mocked(engine.resolvePageSource).mockResolvedValue(resolved(null));
    await pageSource.navigate('/feed/', false);
    previewFeatures(false);
    expect(pencil().style.display).toBe('');

    await ways['the pencil']();
    panelOpened('Editor');
    expect(pencil().style.display).toBe('none');
    fireMossEvent({ kind: 'ActionPanelClosed' });
    expect(pencil().style.display).toBe('');
  });

  test('a navigation still looking up its page leaves the pencil where it was', async () => {
    let finish!: (value: unknown) => void;
    vi.mocked(engine.resolvePageSource).mockReturnValue(new Promise((resolve) => { finish = resolve; }) as any);
    mockGetCurrentUrl.mockReturnValue('http://localhost:8080/posts/a/');
    const navigation = pageSource.navigate('/posts/a/', false);
    previewFeatures(false);
    expect(pageSource.current).toBeNull();
    expect(pencil().style.display).toBe('');
    finish(resolved('/test/folder/posts/a.md'));
    await navigation;
    expect(pencil().style.display).toBe('');
  });
});
