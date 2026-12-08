/**
 * Tests for Preview -> Editor sync.
 *
 * Validates that the shared page-source owner forwards an
 * `editor:load-source` Tauri event when the editor is the active view,
 * and does NOT forward when the editor is not active.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { folderHomeTakeover } from "@symbiosis-lab/moss-ui/ui/editor/session/node-class";
import type { Mock } from "vitest";
import { mocks } from "./helpers/moss-app-mocks";
import { pageSource } from '@symbiosis-lab/moss-ui/ui/preview/page-source';
import { engine } from '@symbiosis-lab/moss-ui/ui/engine';
import type { EditorLink } from "@symbiosis-lab/moss-ui/ui/shell/editor-link";

// ---------------------------------------------------------------------------
// vi.hoisted() — variables referenced inside vi.mock() factories
// ---------------------------------------------------------------------------
const {
  mockGetCurrentUrl,
  mockEventBusOn,
  eventBusHandlers,
  mockGetCurrentView,
  mockEditorPanelViewInstance,
  mockNavigateToPage,
  mockResolveFullUrl,
  mockMarkEditorNavigation,
  mockGetActivePage,
  mockScrollToSourceLine,
  mockReadScrollPosition,
  mockSetLastEditorPosition,
  mockRevealFooter,
  mockRevealSource,
  mockArmFooterReveal,
  mockDescribeSourceRole,
  mockArmNewPageWait,
  listenCallbacks,
} = vi.hoisted(() => {
  const handlers = new Map<string, Function[]>();
  const listenCallbacks = new Map<string, Function>();
  const mockEditorPanelViewInstance = {};
  const mockNavigateToPage = vi.fn();
  const mockResolveFullUrl = vi.fn();
  const mockMarkEditorNavigation = vi.fn();
  const mockGetActivePage = vi.fn().mockReturnValue(null);
  const mockScrollToSourceLine = vi.fn();
  const mockReadScrollPosition = vi.fn();
  const mockSetLastEditorPosition = vi.fn();
  const mockRevealFooter = vi.fn().mockResolvedValue(undefined);
  const mockRevealSource = vi.fn().mockResolvedValue(undefined);
  const mockArmFooterReveal = vi.fn();
  const mockDescribeSourceRole = vi.fn();
  const mockArmNewPageWait = vi.fn();
  return {
    mockGetCurrentUrl: vi.fn().mockReturnValue('http://localhost:8080/'),
    mockEventBusOn: vi.fn().mockImplementation((event: string, cb: Function) => {
      if (!handlers.has(event)) handlers.set(event, []);
      handlers.get(event)!.push(cb);
      return vi.fn(); // unsubscribe
    }),
    eventBusHandlers: handlers,
    mockGetCurrentView: vi.fn().mockReturnValue(null),
    mockEditorPanelViewInstance,
    mockNavigateToPage,
    mockResolveFullUrl,
    mockMarkEditorNavigation,
    mockGetActivePage,
    mockScrollToSourceLine,
    mockReadScrollPosition,
    mockSetLastEditorPosition,
    mockRevealFooter,
    mockRevealSource,
    mockArmFooterReveal,
    mockDescribeSourceRole,
    mockArmNewPageWait,
    listenCallbacks,
  };
});

// ---------------------------------------------------------------------------
// Mock modules
// ---------------------------------------------------------------------------

// Source imports listen/emit from the platform seam now; the custom factory
// captures listen callbacks so tests can drive events directly. Overrides the
// global ./platform/listen mock in platform/__tests__/test-setup-desktop.ts for this file.
vi.mock("../platform/listen", () => ({
  listen: vi.fn().mockImplementation((event: string, cb: Function) => {
    // A channel can have more than one listener (the handshake and the link both hear file-ready).
    const earlier = listenCallbacks.get(event);
    listenCallbacks.set(event, earlier ? (e: unknown) => { earlier(e); return cb(e); } : cb);
    return Promise.resolve(vi.fn());
  }),
  emit: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("../platform/invoke", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

// plugin-log is covered by the global ./log mock in test-setup-ui.ts.

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../platform/build", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getBuildConfig: vi.fn().mockReturnValue({ folder_path: "/test/project" }),
}));


vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => ({
  PreviewManager: vi.fn().mockImplementation(() => ({
    initialize: vi.fn().mockResolvedValue(undefined),
    getCurrentUrl: mockGetCurrentUrl,
    setEditsOnPreview: vi.fn(),
    refresh: vi.fn(),
    setOnEmptyFolder: vi.fn(),
    navigateToPage: mockNavigateToPage,
    // Mirrors the real markPendingEcho: resolve, then mark if non-null.
    // Keeps the two underlying mocks observable so the ordering test can
    // still assert "mark" happens before "nav".
    markPendingEcho: vi.fn().mockImplementation((urlPath: string) => {
      const fullUrl = mockResolveFullUrl(urlPath);
      if (fullUrl) mockMarkEditorNavigation(fullUrl);
    }),
    getActivePage: mockGetActivePage,
    scrollToSourceLine: mockScrollToSourceLine,
    readScrollPosition: mockReadScrollPosition,
    setLastEditorPosition: mockSetLastEditorPosition,
    claimScrollForEditor: vi.fn(),
    revealFooter: mockRevealFooter,
    revealSource: mockRevealSource,
    armFooterReveal: mockArmFooterReveal,
    armNewPageWait: mockArmNewPageWait,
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


vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => ({
  initializeLinkHandler: vi.fn(),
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

vi.mock("@symbiosis-lab/moss-ui/ui/preview/path-matcher", () => ({
  extractPathFromUrl: vi.fn().mockReturnValue("/"),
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

vi.mock("@symbiosis-lab/moss-ui/ui/engine", async () => ({ engine: (await import("../bindings")).commands }));
vi.mock("../bindings", () => mocks.bindings({
  resolvePageSource: vi.fn(),
  getInstalledPluginConfigs: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
  getSyndicatorPlugins: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
  getPluginState: vi.fn().mockResolvedValue({ status: "ok", data: { config: '{}' } }),
  readPluginFile: vi.fn().mockResolvedValue({ status: "error", error: "not found" }),
  getDeploymentStatus: vi.fn().mockResolvedValue({ status: "ok", data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } }),
  getDomainStatus: vi.fn().mockResolvedValue({ status: "ok", data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null } }),
  installBuiltinChannel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  uninstallBuiltinChannel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  isBuiltinChannelInstalled: vi.fn().mockResolvedValue({ status: "ok", data: false }),
  uninstallPlugin: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  describeSourceRole: mockDescribeSourceRole,
  pageFacts: vi.fn().mockResolvedValue({ status: 'ok', data: { position: null, auto: {} } }),
  openEditor: vi.fn().mockResolvedValue(undefined),
  closeActionPanel: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: {
    on: mockEventBusOn,
    off: vi.fn(),
    emit: vi.fn(),
  },
  Events: {
    PREVIEW_URL_CHANGED: "preview:urlChanged",
    PLUGIN_INSTALLED: "plugin:installed",
    PLUGIN_UNINSTALLED: "plugin:uninstalled",
    SETTINGS_MODAL_OPENED: "settings-modal:opened",
    SETTINGS_MODAL_CLOSED: "settings-modal:closed",
    OPEN_FILE_IN_EDITOR: "editor:openFile",
  },
}));

// Import AFTER all mocks
import { MossApp } from "../app";
import { emit } from "../platform/listen";
// The desktop's bus: the link's messages travel through the mocked listen/emit.
import '../platform/desktop-host';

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

const createdApps: MossApp[] = [];
function makeApp(): MossApp {
  const app = new MossApp();
  createdApps.push(app);
  return app;
}
beforeEach(() => { pageSource.invalidate(); mockGetCurrentUrl.mockReturnValue('http://localhost:8080/'); });
afterEach(() => { for (const app of createdApps.splice(0)) (app as unknown as { link: EditorLink }).link.disconnect(); });

async function resolvePreview(urlPath: string, sourcePath: string | null, options: { isReload?: boolean; takeover?: ReturnType<typeof folderHomeTakeover>; sourcePending?: boolean } = {}): Promise<void> {
  mockGetCurrentUrl.mockReturnValue(`http://localhost:8080${urlPath}`);
  vi.mocked(engine.resolvePageSource).mockResolvedValueOnce({ status: 'ok', data: {
    source_path: sourcePath, takeover: options.takeover ?? null, source_pending: options.sourcePending ?? false,
    is_article: !!sourcePath, syndicated: [],
  } } as any);
  await pageSource.navigate(urlPath, options.isReload ?? false);
}

describe('Preview -> Editor sync through the page-source owner', () => {
  beforeEach(async () => {
    setupDOM();
    eventBusHandlers.clear();
    listenCallbacks.clear();
    vi.clearAllMocks();
    await makeApp().initialize();
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    vi.mocked(emit).mockClear();
  });
  afterEach(() => { document.body.innerHTML = ''; });

  test('forwards only the settled answer to the active editor', async () => {
    await resolvePreview('/posts/my-article/', '/test/project/posts/my-article.md');
    const nodes = vi.mocked(emit).mock.calls.filter(([event]) => event === 'editor:load-source').map(([, payload]) => payload);
    expect(nodes).toEqual([
      { sourcePath: '/test/project/posts/my-article.md', isRoot: false, takeover: null, pending: null },
    ]);
  });

  test('the home source retains its root identity', async () => {
    await resolvePreview('/', '/test/project/Home.md');
    expect(emit).toHaveBeenCalledWith('editor:load-source', { sourcePath: '/test/project/Home.md', isRoot: true, takeover: null, pending: null });
  });

  test('a rebuild reload updates the shared source without replacing the directly selected editor file', async () => {
    await resolvePreview('/', '/test/project/Home.md', { isReload: true });
    expect(emit).not.toHaveBeenCalledWith('editor:load-source', expect.anything());
    expect(pageSource.sourceFile('/')).toBe('/test/project/Home.md');
  });

  test('a generated page forwards as an answer; a source still downloading forwards as pending', async () => {
    await resolvePreview('/feed/', null);
    expect(emit).toHaveBeenCalledWith('editor:load-source', { sourcePath: null, isRoot: false, takeover: null, pending: null });
    vi.mocked(emit).mockClear();
    await resolvePreview('/folder/', null, { sourcePending: true });
    expect(emit).toHaveBeenCalledWith('editor:load-source', expect.objectContaining({ sourcePath: null, pending: 'download' }));
  });

  test('forwards the backend folder takeover recipe', async () => {
    const takeover = folderHomeTakeover('/test/project/Folder', 'Folder');
    await resolvePreview('/folder/', null, { takeover });
    expect(emit).toHaveBeenCalledWith('editor:load-source', { sourcePath: null, isRoot: false, takeover, pending: null });
  });

  test.each([null, { mount: vi.fn(), unmount: vi.fn() }])('records the page without forwarding when another view is active: %s', async (view) => {
    mockGetCurrentView.mockReturnValue(view);
    await resolvePreview('/about/', '/test/project/about.md');
    expect(emit).not.toHaveBeenCalledWith('editor:load-source', expect.anything());
    expect(pageSource.sourceFile('/about/')).toBe('/test/project/about.md');
  });
});

// ---------------------------------------------------------------------------
// Editor -> Preview sync: editor:navigate-preview calls navigateToPage
// ---------------------------------------------------------------------------

describe("Editor -> Preview sync (editor:navigate-preview)", () => {
  beforeEach(() => {
    setupDOM();
    eventBusHandlers.clear();
    listenCallbacks.clear();
    vi.clearAllMocks();
    mockEventBusOn.mockImplementation((event: string, cb: Function) => {
      if (!eventBusHandlers.has(event)) eventBusHandlers.set(event, []);
      eventBusHandlers.get(event)!.push(cb);
      return vi.fn();
    });
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  test("editor:navigate-preview event calls navigateToPage on preview manager", async () => {
    const app = makeApp();
    await app.initialize();

    // Get the listen callback registered for 'editor:navigate-preview'
    const navigatePreviewCb = listenCallbacks.get("editor:navigate-preview");
    expect(navigatePreviewCb).toBeDefined();

    mockNavigateToPage.mockClear();

    // Simulate the event firing (Tauri listen callbacks receive { payload: ... })
    navigatePreviewCb!({ payload: { urlPath: "posts/my-article/" } });

    expect(mockNavigateToPage).toHaveBeenCalledWith("posts/my-article/");
  });

  test("editor:navigate-preview arms the new-page wait BEFORE navigating", async () => {
    const app = makeApp();
    await app.initialize();
    const navigatePreviewCb = listenCallbacks.get("editor:navigate-preview");

    mockArmNewPageWait.mockClear();
    mockNavigateToPage.mockClear();
    const callOrder: string[] = [];
    mockArmNewPageWait.mockImplementation(() => { callOrder.push("arm"); });
    mockNavigateToPage.mockImplementation(() => { callOrder.push("nav"); });

    navigatePreviewCb!({ payload: { urlPath: "/notes/untitled/", awaitingBuild: true } });

    expect(mockArmNewPageWait).toHaveBeenCalledWith("/notes/untitled/");
    // Order is the whole point: arming after the navigation would let the 404
    // paint first, which is the bug the wait exists to remove.
    expect(callOrder).toEqual(["arm", "nav"]);
  });

  test("editor:navigate-preview does NOT wait for a page that already exists", async () => {
    const app = makeApp();
    await app.initialize();
    const navigatePreviewCb = listenCallbacks.get("editor:navigate-preview");

    mockArmNewPageWait.mockClear();
    navigatePreviewCb!({ payload: { urlPath: "/posts/hello/" } });

    expect(mockArmNewPageWait).not.toHaveBeenCalled();
  });

  test("editor:navigate-preview records pendingEcho before navigateToPage", async () => {
    const app = makeApp();
    await app.initialize();

    const navigatePreviewCb = listenCallbacks.get("editor:navigate-preview");
    expect(navigatePreviewCb).toBeDefined();

    mockNavigateToPage.mockClear();
    mockResolveFullUrl.mockClear();
    mockMarkEditorNavigation.mockClear();
    mockResolveFullUrl.mockReturnValue("http://localhost:8080/posts/hello/");

    // Record call order across the two mocks to verify markEditorNavigation
    // happens BEFORE navigateToPage (closes the echo loop).
    const callOrder: string[] = [];
    mockMarkEditorNavigation.mockImplementation(() => { callOrder.push("mark"); });
    mockNavigateToPage.mockImplementation(() => { callOrder.push("nav"); });

    navigatePreviewCb!({ payload: { urlPath: "/posts/hello/" } });

    expect(mockResolveFullUrl).toHaveBeenCalledWith("/posts/hello/");
    expect(mockMarkEditorNavigation).toHaveBeenCalledWith(
      "http://localhost:8080/posts/hello/"
    );
    expect(mockNavigateToPage).toHaveBeenCalledWith("/posts/hello/");
    expect(callOrder).toEqual(["mark", "nav"]);
  });

  test("editor:navigate-preview skips markEditorNavigation when resolveFullUrl returns null", async () => {
    const app = makeApp();
    await app.initialize();

    const navigatePreviewCb = listenCallbacks.get("editor:navigate-preview");
    expect(navigatePreviewCb).toBeDefined();

    mockNavigateToPage.mockClear();
    mockResolveFullUrl.mockClear();
    mockMarkEditorNavigation.mockClear();
    mockResolveFullUrl.mockReturnValue(null);

    navigatePreviewCb!({ payload: { urlPath: "/posts/hello/" } });

    expect(mockMarkEditorNavigation).not.toHaveBeenCalled();
    expect(mockNavigateToPage).toHaveBeenCalledWith("/posts/hello/");
  });

  // ── 404 dead-end recovery regression guards ──────────────────────
  // These guard the property that editor-driven file selection always
  // moves the preview, regardless of the preview's current state or any
  // in-flight page-switch lock. Breaking either test means a future
  // refactor has reintroduced the 404 dead-end bug.

  test("editor:navigate-preview navigates even when preview is on a 404 URL", async () => {
    const app = makeApp();
    await app.initialize();

    // Simulate the preview having landed on a 404 page by dispatching
    // a moss-navigation postMessage with a 404-like URL. The app shell
    // listens for these on window and updates its navigation state.
    window.dispatchEvent(
      new MessageEvent("message", {
        data: {
          type: "moss-navigation",
          url: "http://localhost:1420/does-not-exist/",
          title: "404 Not Found",
        },
      })
    );

    const navigatePreviewCb = listenCallbacks.get("editor:navigate-preview");
    expect(navigatePreviewCb).toBeDefined();

    mockNavigateToPage.mockClear();

    navigatePreviewCb!({ payload: { urlPath: "/posts/hello/" } });

    expect(mockNavigateToPage).toHaveBeenCalledWith("/posts/hello/");
  });

  test("editor:navigate-preview fires even when a previous pageSwitchLock is set", async () => {
    const app = makeApp();
    await app.initialize();

    // Settling a page arms scroll suppression, but must not block navigation.
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    await resolvePreview('/prev/', '/test/project/prev.md');

    const navigatePreviewCb = listenCallbacks.get("editor:navigate-preview");
    expect(navigatePreviewCb).toBeDefined();

    mockNavigateToPage.mockClear();

    navigatePreviewCb!({ payload: { urlPath: "/posts/hello/" } });

    expect(mockNavigateToPage).toHaveBeenCalledWith("/posts/hello/");
  });
});

// ---------------------------------------------------------------------------
// Preview -> Editor scroll-sync: url identity validation
// ---------------------------------------------------------------------------

describe("Preview -> Editor scroll-sync identity validation", () => {
  beforeEach(() => {
    setupDOM();
    eventBusHandlers.clear();
    listenCallbacks.clear();
    vi.clearAllMocks();
    mockEventBusOn.mockImplementation((event: string, cb: Function) => {
      if (!eventBusHandlers.has(event)) eventBusHandlers.set(event, []);
      eventBusHandlers.get(event)!.push(cb);
      return vi.fn();
    });
    mockGetActivePage.mockReturnValue(null);
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  test("preview->editor scroll-sync drops when pathnames differ", async () => {
    const { emit } = await import("../platform/listen");

    const app = makeApp();
    await app.initialize();

    // Editor is the active view, so the view-type guard won't drop the message.
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // Different pathnames — superseded page — MUST be dropped.
    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    (emit as Mock).mockClear();

    window.dispatchEvent(
      new MessageEvent("message", {
        data: {
          type: "moss-scroll-position",
          url: "http://localhost:8080/bar/",
          line: 42,
        },
      })
    );

    expect(emit).not.toHaveBeenCalledWith(
      "scroll-sync:preview-to-editor",
      expect.anything()
    );
  });

  test("preview->editor scroll-sync applies when msg url has hash fragment (pathname match)", async () => {
    const { emit } = await import("../platform/listen");

    const app = makeApp();
    await app.initialize();

    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // active has no hash; msg has #section-3 — same pathname, should apply.
    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    (emit as Mock).mockClear();

    window.dispatchEvent(
      new MessageEvent("message", {
        data: {
          type: "moss-scroll-position",
          url: "http://localhost:8080/foo/#section-3",
          line: 42,
        },
      })
    );

    expect(emit).toHaveBeenCalledWith(
      "scroll-sync:preview-to-editor",
      { type: "source-line", line: 42, atTop: false, atBottom: false }
    );
  });

  test("preview->editor scroll-sync applies when msg url has cache-bust query (pathname match)", async () => {
    const { emit } = await import("../platform/listen");

    const app = makeApp();
    await app.initialize();

    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    (emit as Mock).mockClear();

    window.dispatchEvent(
      new MessageEvent("message", {
        data: {
          type: "moss-scroll-position",
          url: "http://localhost:8080/foo/?_t=12345",
          line: 42,
        },
      })
    );

    expect(emit).toHaveBeenCalledWith(
      "scroll-sync:preview-to-editor",
      { type: "source-line", line: 42, atTop: false, atBottom: false }
    );
  });

  test("preview->editor scroll-sync applies when url matches activePage", async () => {
    const { emit } = await import("../platform/listen");

    const app = makeApp();
    await app.initialize();

    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    (emit as Mock).mockClear();

    window.dispatchEvent(
      new MessageEvent("message", {
        data: {
          type: "moss-scroll-position",
          url: "http://localhost:8080/foo/",
          line: 42,
        },
      })
    );

    expect(emit).toHaveBeenCalledWith(
      "scroll-sync:preview-to-editor",
      { type: "source-line", line: 42, atTop: false, atBottom: false }
    );
  });

  test("preview->editor scroll-sync passes atTop: true through to the editor", async () => {
    const { emit } = await import("../platform/listen");

    const app = makeApp();
    await app.initialize();

    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    (emit as Mock).mockClear();

    window.dispatchEvent(
      new MessageEvent("message", {
        data: {
          type: "moss-scroll-position",
          url: "http://localhost:8080/foo/",
          line: 1,
          atTop: true,
        },
      })
    );

    expect(emit).toHaveBeenCalledWith(
      "scroll-sync:preview-to-editor",
      { type: "source-line", line: 1, atTop: true, atBottom: false }
    );
  });

  test("preview->editor scroll-sync passes atBottom: true through to the editor", async () => {
    const { emit } = await import("../platform/listen");

    const app = makeApp();
    await app.initialize();

    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    (emit as Mock).mockClear();

    // At the page bottom the reporter posts atBottom: true (and often line 0,
    // since the last screenful is unannotated). The editor return handler must
    // receive atBottom so it can park at its own bottom instead of chasing a
    // stale upper line — the symmetric counterpart of the atTop case above.
    window.dispatchEvent(
      new MessageEvent("message", {
        data: {
          type: "moss-scroll-position",
          url: "http://localhost:8080/foo/",
          line: 0,
          atBottom: true,
        },
      })
    );

    expect(emit).toHaveBeenCalledWith(
      "scroll-sync:preview-to-editor",
      { type: "source-line", line: 0, atTop: false, atBottom: true }
    );
  });
});

// ---------------------------------------------------------------------------
// Editor -> Preview scroll-sync: sourceFile identity validation
// ---------------------------------------------------------------------------

describe("Editor -> Preview scroll-sync identity validation", () => {
  beforeEach(() => {
    setupDOM();
    eventBusHandlers.clear();
    listenCallbacks.clear();
    vi.clearAllMocks();
    mockEventBusOn.mockImplementation((event: string, cb: Function) => {
      if (!eventBusHandlers.has(event)) eventBusHandlers.set(event, []);
      eventBusHandlers.get(event)!.push(cb);
      return vi.fn();
    });
    mockGetActivePage.mockReturnValue(null);
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  test("editor->preview scroll-sync drops message when sourceFile does not match activePage", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    const cb = listenCallbacks.get("scroll-sync:editor-to-preview");
    expect(cb).toBeDefined();

    mockScrollToSourceLine.mockClear();
    mockSetLastEditorPosition.mockClear();

    cb!({
      payload: {
        type: "source-line",
        line: 42,
        anchorId: null,
        sourceFile: "/test/project/bar.md",
      },
    });

    expect(mockScrollToSourceLine).not.toHaveBeenCalled();
    expect(mockSetLastEditorPosition).not.toHaveBeenCalled();
  });

  test("editor->preview scroll-sync applies when sourceFile matches activePage", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    const cb = listenCallbacks.get("scroll-sync:editor-to-preview");
    expect(cb).toBeDefined();

    mockScrollToSourceLine.mockClear();

    cb!({
      payload: {
        type: "source-line",
        line: 42,
        anchorId: "my-heading",
        sourceFile: "/test/project/foo.md",
      },
    });

    expect(mockScrollToSourceLine).toHaveBeenCalledWith(42, "my-heading", false, false, false);
  });

  test("editor->preview scroll-sync drops during sourceFile-null resolution window", async () => {
    // Between moss-navigation arrival and the async resolvePageSource
    // completion, activePage.sourceFile is null. Messages that carry a
    // sourceFile must be DROPPED during this window rather than applied
    // unconditionally — a stale scroll must not land on the new page.
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/new/",
      sourceFile: null,
    });

    const cb = listenCallbacks.get("scroll-sync:editor-to-preview");
    expect(cb).toBeDefined();

    mockScrollToSourceLine.mockClear();
    mockSetLastEditorPosition.mockClear();

    cb!({
      payload: {
        type: "source-line",
        line: 42,
        anchorId: null,
        sourceFile: "/test/project/old.md",
      },
    });

    expect(mockScrollToSourceLine).not.toHaveBeenCalled();
    expect(mockSetLastEditorPosition).not.toHaveBeenCalled();
  });

  test("editor->preview scroll-sync applies when msg has no sourceFile (backward compat)", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    const cb = listenCallbacks.get("scroll-sync:editor-to-preview");
    expect(cb).toBeDefined();

    mockScrollToSourceLine.mockClear();

    cb!({
      payload: {
        type: "source-line",
        line: 42,
        anchorId: null,
      },
    });

    expect(mockScrollToSourceLine).toHaveBeenCalledWith(42, null, false, false, false);
  });

  test("editor->preview scroll-sync forwards atTop: true to previewManager.scrollToSourceLine", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/foo/",
      sourceFile: "/test/project/foo.md",
    });

    const cb = listenCallbacks.get("scroll-sync:editor-to-preview");
    expect(cb).toBeDefined();

    mockScrollToSourceLine.mockClear();
    mockSetLastEditorPosition.mockClear();

    cb!({
      payload: {
        type: "source-line",
        line: 1,
        anchorId: "intro",
        sourceFile: "/test/project/foo.md",
        atTop: true,
      },
    });

    expect(mockScrollToSourceLine).toHaveBeenCalledWith(1, "intro", true, false, false);
    expect(mockSetLastEditorPosition).toHaveBeenCalledWith(1, "intro", true, false);
  });

  // ── Slot files: reveal the footer instead of navigating ──────────────────
  //
  // `footer.md` becomes no page, so there is nothing to navigate to. The shell
  // decides where the reveal happens because only it knows what the preview is
  // currently showing.

  test("reveal-slot stays put when the current page already renders that footer", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/posts/hello/",
      sourceFile: "/test/project/posts/hello.md",
    });
    mockDescribeSourceRole.mockResolvedValue({
      status: "ok",
      data: { slot: null, language: null },
    });

    const cb = listenCallbacks.get("editor:reveal-slot");
    expect(cb).toBeDefined();
    await cb!({ payload: { language: null } });

    expect(mockRevealFooter).toHaveBeenCalled();
    // Editing footer.md rebuilds every page — the footer updates in place, so
    // navigating away would cost the user their position for nothing.
    expect(mockNavigateToPage).not.toHaveBeenCalled();
  });

  test("reveal-slot moves to the language tree home when the preview shows another tree", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/posts/hello/",
      sourceFile: "/test/project/posts/hello.md",
    });
    mockDescribeSourceRole.mockResolvedValue({
      status: "ok",
      data: { slot: null, language: null },
    });

    const cb = listenCallbacks.get("editor:reveal-slot");
    // Editing zh-hans/footer.md while the preview shows a default-tree page:
    // staying would show the OTHER footer and the edits would appear to do
    // nothing.
    await cb!({ payload: { language: "zh-hans" } });

    expect(mockArmFooterReveal).toHaveBeenCalledWith("/zh-hans/");
    expect(mockNavigateToPage).toHaveBeenCalledWith("/zh-hans/");
    // The reveal is deferred to the navigation echo — firing it now would hit
    // the OLD page's bridge.
    expect(mockRevealFooter).not.toHaveBeenCalled();
  });

  test("reveal-slot moves to the site root for the default tree", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/zh-hans/about/",
      sourceFile: "/test/project/zh-hans/about.md",
    });
    mockDescribeSourceRole.mockResolvedValue({
      status: "ok",
      data: { slot: null, language: "zh-hans" },
    });

    const cb = listenCallbacks.get("editor:reveal-slot");
    await cb!({ payload: { language: null } });

    expect(mockNavigateToPage).toHaveBeenCalledWith("/");
  });

  test("reveal-slot stays put when the active page's source has not resolved yet", async () => {
    const app = makeApp();
    await app.initialize();

    // The async window right after every navigation: sourceFile is still null,
    // so the page's tree is unknown. No evidence of a mismatch means stay —
    // otherwise whether the user keeps their scroll position would depend on
    // whether an unrelated IPC had returned yet.
    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/posts/hello/",
      sourceFile: null,
    });

    const cb = listenCallbacks.get("editor:reveal-slot");
    await cb!({ payload: { language: null } });

    expect(mockDescribeSourceRole).not.toHaveBeenCalled();
    expect(mockNavigateToPage).not.toHaveBeenCalled();
    expect(mockRevealFooter).toHaveBeenCalled();
  });

  test("reveal-slot stays put when the role probe fails", async () => {
    const app = makeApp();
    await app.initialize();

    mockGetActivePage.mockReturnValue({
      url: "http://localhost:8080/posts/hello/",
      sourceFile: "/test/project/posts/hello.md",
    });
    // A systemic failure (e.g. a project root that strip_prefix cannot match)
    // fails EVERY call — moving on it would yank the preview on every single
    // slot-file open, which is exactly the behavior the stay rule exists to
    // avoid.
    mockDescribeSourceRole.mockRejectedValue(new Error("not inside project"));

    const cb = listenCallbacks.get("editor:reveal-slot");
    await cb!({ payload: { language: null } });

    expect(mockNavigateToPage).not.toHaveBeenCalled();
    expect(mockRevealFooter).toHaveBeenCalled();
  });
});

// ---------------------------------------------------------------------------
// Frontmatter click-to-source: the preview is a view, not a control surface.
// ---------------------------------------------------------------------------

describe("An opening editor asks where the preview is", () => {
  beforeEach(() => {
    setupDOM();
    eventBusHandlers.clear();
    listenCallbacks.clear();
    vi.clearAllMocks();
    mockGetActivePage.mockReturnValue({ url: "http://localhost:8080/foo/", sourceFile: "/test/project/foo.md" });
  });

  afterEach(() => {
    document.body.innerHTML = "";
  });

  async function ask(sourceFile: string): Promise<void> {
    const app = makeApp();
    await app.initialize();
    await listenCallbacks.get("scroll-sync:request-preview-position")!({ payload: { sourceFile } });
  }

  test("the preview's position comes back as a preview scroll, marked as the answer", async () => {
    mockReadScrollPosition.mockResolvedValue({ line: 42, atTop: false, atBottom: false });
    await ask("/test/project/foo.md");
    expect(emit).toHaveBeenCalledWith("scroll-sync:preview-to-editor", {
      type: "source-line", line: 42, atTop: false, atBottom: false, answering: "/test/project/foo.md",
    });
  });

  test("an editor on a different page than the preview gets no answer", async () => {
    mockReadScrollPosition.mockResolvedValue({ line: 42, atTop: false, atBottom: false });
    await ask("/test/project/bar.md");
    expect(mockReadScrollPosition).not.toHaveBeenCalled();
    expect(emit).not.toHaveBeenCalledWith("scroll-sync:preview-to-editor", expect.anything());
  });

  test("a preview that cannot answer (no bridge, or an old one) leaves the editor alone", async () => {
    mockReadScrollPosition.mockResolvedValue(null);
    await ask("/test/project/foo.md");
    expect(emit).not.toHaveBeenCalledWith("scroll-sync:preview-to-editor", expect.anything());
  });
});

describe("Preview -> Editor click targeting (single = reveal, double = jump)", () => {
  beforeEach(() => {
    setupDOM();
    eventBusHandlers.clear();
    listenCallbacks.clear();
    vi.clearAllMocks();
    mockEventBusOn.mockImplementation((event: string, cb: Function) => {
      if (!eventBusHandlers.has(event)) eventBusHandlers.set(event, []);
      eventBusHandlers.get(event)!.push(cb);
      return vi.fn();
    });
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
  });

  afterEach(() => {
    document.body.innerHTML = "";
    vi.useRealTimers();
  });

  function postTarget(interaction: string, target: Record<string, unknown>): void {
    window.dispatchEvent(
      new MessageEvent("message", {
        data: { type: "moss-source-target", interaction, target },
      })
    );
  }

  function sourceTarget(interaction: string, field = "byline"): void {
    postTarget(interaction, { kind: "frontmatter", field });
  }

  test("a click asks where the field lives", async () => {
    const { emit } = await import("../platform/listen");
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();

    sourceTarget("click");

    expect(emit).toHaveBeenCalledWith("editor:reveal-field", { field: "byline" });
    // Pointing is not opening: the single click must never reach the chip's
    // editor (that is the double click, below).
    expect(emit).not.toHaveBeenCalledWith("editor:open-field", expect.anything());
  });

  test("a double click commits: open the chip's editor", async () => {
    const { emit } = await import("../platform/listen");
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();

    sourceTarget("dblclick");

    expect(emit).toHaveBeenCalledWith("editor:open-field", { field: "byline" });
    expect(emit).not.toHaveBeenCalledWith("editor:reveal-field", expect.anything());
  });

  test("dragging a selection across the byline is a read gesture, not an edit one", async () => {
    const { emit } = await import("../platform/listen");
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();

    // The bridge posts one of these on every debounced selectionchange while
    // the user drags. Answering them yanked focus out of the preview and
    // collapsed the selection, so the text could not be selected at all.
    sourceTarget("select");
    sourceTarget("select");
    sourceTarget("select");

    expect(emit).not.toHaveBeenCalledWith("editor:reveal-field", expect.anything());
  });

  test("opening a chip points the preview at what that field renders as", async () => {
    const app = makeApp();
    await app.initialize();

    const cb = listenCallbacks.get("editor:reveal-field-in-preview");
    expect(cb).toBeDefined();
    await cb!({ payload: { field: "colophon" } });

    expect(mockRevealSource).toHaveBeenCalledWith('[data-source-fm="colophon"]');
  });

  test("a chip opened BY a preview click does not scroll the preview away", async () => {
    vi.useFakeTimers();
    const app = makeApp();
    await app.initialize();

    // The click reveals the chip; if opening that chip then revealed the
    // preview element, the page would scroll out from under the click that
    // asked the question.
    sourceTarget("click");
    const cb = listenCallbacks.get("editor:reveal-field-in-preview");
    await cb!({ payload: { field: "byline" } });

    expect(mockRevealSource).not.toHaveBeenCalled();

    // The suppression is a moment, not a mode.
    vi.advanceTimersByTime(1000);
    await cb!({ payload: { field: "byline" } });
    expect(mockRevealSource).toHaveBeenCalledWith('[data-source-fm="byline"]');
  });

  test("a field name that is not a plain identifier never reaches the selector", async () => {
    const app = makeApp();
    await app.initialize();

    const cb = listenCallbacks.get("editor:reveal-field-in-preview");
    await cb!({ payload: { field: 'x"], body { display: none } [x="' } });

    expect(mockRevealSource).not.toHaveBeenCalled();
  });

  // ── Body targets: single = reveal, double = jump ──────────────────────

  test("a single click on body content reveals — it never emits the focus-stealing jump", async () => {
    const { emit } = await import("../platform/listen");
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();

    postTarget("click", { kind: "body-line", line: 12 });

    expect(emit).toHaveBeenCalledWith("editor:reveal-line", { startLine: 12, endLine: 12 });
    expect(emit).not.toHaveBeenCalledWith("editor:goto-line", expect.anything());
  });

  test("a double click on body content is today's full jump", async () => {
    const { emit } = await import("../platform/listen");
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();

    postTarget("dblclick", { kind: "body-line", line: 12 });

    expect(emit).toHaveBeenCalledWith("editor:goto-line", { line: 12 });
    expect(emit).not.toHaveBeenCalledWith("editor:reveal-line", expect.anything());
  });

  test("a shortcode range reveals its whole span, and double-jumps to its start", async () => {
    const { emit } = await import("../platform/listen");
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();

    postTarget("click", { kind: "body-range", startLine: 4, endLine: 9 });
    expect(emit).toHaveBeenCalledWith("editor:reveal-line", { startLine: 4, endLine: 9 });

    (emit as Mock).mockClear();
    postTarget("dblclick", { kind: "body-range", startLine: 4, endLine: 9 });
    expect(emit).toHaveBeenCalledWith("editor:goto-line", { line: 4 });
  });

  test("template chrome (kind none) stays a no-op for both strengths", async () => {
    const { emit } = await import("../platform/listen");
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();

    postTarget("click", { kind: "none" });
    postTarget("dblclick", { kind: "none" });

    // Never a wrong-line jump: an unmapped anchor answers with nothing.
    expect(emit).not.toHaveBeenCalled();
  });
});

describe("Opening the editor at a position (one ready handshake)", () => {
  beforeEach(() => {
    setupDOM();
    eventBusHandlers.clear();
    listenCallbacks.clear();
    vi.clearAllMocks();
    mockEventBusOn.mockImplementation((event: string, cb: Function) => {
      if (!eventBusHandlers.has(event)) eventBusHandlers.set(event, []);
      eventBusHandlers.get(event)!.push(cb);
      return vi.fn();
    });
    vi.useFakeTimers();
  });

  afterEach(() => {
    document.body.innerHTML = "";
    vi.useRealTimers();
  });

  const ready = (path: string) => listenCallbacks.get("editor:file-ready")!({ payload: { path } });
  // The way a double click or a menu row opens a target.
  const edit = (app: MossApp, target: Record<string, unknown>) =>
    (app as unknown as { link: { open(t: unknown): void } }).link.open(target);

  async function boot(editorOpen: boolean): Promise<MossApp> {
    Object.assign(mockEditorPanelViewInstance, { setNode: vi.fn(), mount: vi.fn() });
    mockGetCurrentView.mockReturnValue(editorOpen ? mockEditorPanelViewInstance : null);
    const app = makeApp();
    await app.initialize();
    (emit as Mock).mockClear();
    return app;
  }

  test("a cold editor gets the line once it says the file is ready, not on a timer", async () => {
    const app = await boot(false);

    edit(app, { kind: "body-line", line: 7 });
    vi.advanceTimersByTime(2000);
    expect(emit).not.toHaveBeenCalledWith("editor:goto-line", expect.anything());

    ready("page.md");
    ready("page.md");
    expect((emit as Mock).mock.calls.filter(([e]) => e === "editor:goto-line")).toEqual([
      ["editor:goto-line", { line: 7 }],
    ]);
  });

  test("an open editor switches to the named file and jumps only when that file is ready", async () => {
    const app = await boot(true);

    edit(app, { kind: "body-line", line: 7, path: "posts/a.md" });
    expect(emit).toHaveBeenCalledWith("editor:load-file", { filePath: "posts/a.md" });
    expect(emit).not.toHaveBeenCalledWith("editor:goto-line", expect.anything());

    ready("/test/project/posts/a.md");
    expect(emit).toHaveBeenCalledWith("editor:goto-line", { line: 7 });
  });

  test("an open editor with no path jumps immediately", async () => {
    const app = await boot(true);

    edit(app, { kind: "frontmatter", field: "byline" });

    expect(emit).toHaveBeenCalledWith("editor:open-field", { field: "byline" });
    expect(emit).not.toHaveBeenCalledWith("editor:load-file", expect.anything());
  });

  test("a point pick loads its file in an open editor marked as a pick, so the preview stays", async () => {
    const app = await boot(true);

    edit(app, { kind: "body-line", line: 7, path: "posts/a.md", focus: false, from: "point" });
    expect(emit).toHaveBeenCalledWith("editor:load-file", { filePath: "posts/a.md", from: "point" });

    edit(app, { kind: "body-line", line: 7, path: "posts/b.md" });
    expect(emit).toHaveBeenCalledWith("editor:load-file", { filePath: "posts/b.md" });
  });

  test("a tree target reveals the page's row in the file tree, with no file load", async () => {
    const app = await boot(true);

    edit(app, { kind: "tree", reveal: "posts/a.md" });

    expect(emit).toHaveBeenCalledWith("editor:reveal-in-tree", { path: "posts/a.md" });
    expect(emit).not.toHaveBeenCalledWith("editor:load-file", expect.anything());
  });

  test("a notices-rail file with build evidence opens its preflight once the file is ready", async () => {
    await boot(true);
    const open = {
      path: "page.md", buildGeneration: 1, sourceRevision: "abc",
      sourceSpan: { start_byte: 0, end_byte: 4, line: 1 },
    };

    eventBusHandlers.get("editor:openFile")![0]!(open);
    expect(emit).toHaveBeenCalledWith("editor:load-file", { filePath: "page.md" });
    expect(emit).not.toHaveBeenCalledWith("editor:open-publish-preflight", expect.anything());

    ready("page.md");
    expect(emit).toHaveBeenCalledWith("editor:open-publish-preflight", open);
  });

  test("a site's first build, generation 0, is build evidence too", async () => {
    await boot(true);
    const open = {
      path: "page.md", buildGeneration: 0, sourceRevision: "abc",
      sourceSpan: { start_byte: 0, end_byte: 4, line: 1 },
    };
    eventBusHandlers.get("editor:openFile")![0]!(open);
    ready("page.md");
    expect(emit).toHaveBeenCalledWith("editor:open-publish-preflight", open);
  });

  const gotoLines = () => (emit as Mock).mock.calls.filter(([e]) => e === "editor:goto-line").map(([, p]) => p);

  test("a jump with no path cancels an older position still waiting on its file", async () => {
    const app = await boot(true);

    edit(app, { kind: "body-line", line: 7, path: "a.md" });
    edit(app, { kind: "body-line", line: 2 });
    ready("a.md");

    expect(gotoLines()).toEqual([{ line: 2 }]);
  });

  test("a second request replaces the first", async () => {
    const app = await boot(true);

    edit(app, { kind: "body-line", line: 7, path: "a.md" });
    edit(app, { kind: "body-line", line: 9, path: "b.md" });
    ready("a.md");
    ready("b.md");

    expect(gotoLines()).toEqual([]);
  });

  test("a ready for another file spends the position: it is good for the next load only", async () => {
    const app = await boot(true);

    edit(app, { kind: "body-line", line: 7, path: "a.md" });
    ready("other.md");
    ready("a.md");

    expect(gotoLines()).toEqual([]);
  });

  test("a single click on a target in another file does nothing; a double click opens it", async () => {
    await boot(true);
    const post = (interaction: string) => window.dispatchEvent(new MessageEvent("message", {
      data: { type: "moss-source-target", interaction, target: { kind: "body-line", line: 3, path: "posts/a.md" } },
    }));

    post("click");
    expect(emit).not.toHaveBeenCalled();

    post("dblclick");
    expect(emit).toHaveBeenCalledWith("editor:load-file", { filePath: "posts/a.md" });
    expect(emit).not.toHaveBeenCalledWith("editor:reveal-line", expect.anything());
  });
});
