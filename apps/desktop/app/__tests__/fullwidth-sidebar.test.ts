/**
 * Tests for sidebar hiding in full-width editor mode.
 *
 * When entering full-width editor mode, the right sidebar (#moss-panel and
 * #moss-panel-shadow) should be hidden. When exiting (or when the action
 * panel is closed externally), they should be restored.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { mocks, setupMossAppDOM, teardownMossAppDOM } from "./helpers/moss-app-mocks";

// ---------------------------------------------------------------------------
// vi.hoisted() — variables referenced inside vi.mock() factories
// ---------------------------------------------------------------------------
const {
  eventCallbacks,
  mockGetCurrentView,
  mockEditorPanelViewInstance,
  mockSetOnSnapFull,
  snapFullCallbacks,
} = vi.hoisted(() => {
  // Map<channel, callbacks[]> so multiple onMossEvent registrations on
  // 'moss-event' all stack rather than overwriting each other.
  const eventCallbacks = new Map<string, Function[]>();
  const mockEditorPanelViewInstance = {};
  const snapFullCallbacks: Array<() => void> = [];
  return {
    eventCallbacks,
    mockGetCurrentView: vi.fn().mockReturnValue(null),
    mockEditorPanelViewInstance,
    mockSetOnSnapFull: vi.fn().mockImplementation((cb: () => void) => {
      snapFullCallbacks.push(cb);
    }),
    snapFullCallbacks,
  };
});

/** Invoke every onMossEvent listener with the given variant payload. */
const fireMossEvent = (payload: any) => {
  for (const cb of eventCallbacks.get("moss-event") ?? []) {
    cb({ payload });
  }
};
/** Read a legacy single-listener channel callback. */
const getLegacyListener = (channel: string): Function | undefined =>
  eventCallbacks.get(channel)?.[0];

// ---------------------------------------------------------------------------
// Mock modules — test-specific overrides first, then shared defaults
// ---------------------------------------------------------------------------

// Custom: event listener captures callbacks for test assertions
vi.mock("../platform/listen", () => ({
  listen: vi.fn().mockImplementation((event: string, cb: Function) => {
    const list = eventCallbacks.get(event) ?? [];
    list.push(cb);
    eventCallbacks.set(event, list);
    return Promise.resolve(vi.fn());
  }),
  emit: vi.fn().mockResolvedValue(undefined),
}));

// Custom: divider with snapFull callback capture
vi.mock("../divider", () => ({
  ...mocks.divider(),
  setOnSnapFull: mockSetOnSnapFull,
  setOnEdgeRestore: vi.fn(),
}));
vi.mock("../action-panel-titlebar", () => mocks.actionPanelTitlebar());

// Custom: action panel manager with testable getCurrentView
vi.mock("@symbiosis-lab/moss-ui/ui/editor/action-panel-manager", () => ({
  ActionPanelManager: vi.fn().mockImplementation(() => ({
    switchTo: vi.fn().mockReturnValue(true),
    close: vi.fn().mockReturnValue(true),
    getCurrentView: mockGetCurrentView,
    clearCurrentView: vi.fn(),
  })),
}));

// Custom: editor panel view returns trackable instance
vi.mock("@symbiosis-lab/moss-ui/ui/editor/editor-panel-view", () => ({
  EditorPanelView: vi.fn().mockImplementation(() => mockEditorPanelViewInstance),
}));

// Custom: bindings with editor commands
vi.mock("../bindings", () => mocks.bindings({
  openEditor: vi.fn().mockResolvedValue(undefined),
  closeActionPanel: vi.fn().mockResolvedValue(undefined),
}));

// Shared defaults
vi.mock("@tauri-apps/api/window", () => mocks.tauriWindow());
vi.mock("../platform/invoke", () => mocks.tauriCore());
vi.mock("@tauri-apps/plugin-log", () => mocks.pluginLog());
vi.mock("@tauri-apps/plugin-opener", () => mocks.pluginOpener());
vi.mock("../platform/build", async (importOriginal) => ({ ...(await importOriginal<object>()), ...mocks.tauriIntegration() }));
vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => mocks.previewManager());
vi.mock("../workflows/publication/publication-manager", () => mocks.publicationManager());
vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => mocks.linkHandler());
vi.mock("@symbiosis-lab/moss-ui/ui/preview/path-matcher", () => mocks.pathMatcher());
vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => mocks.eventBus());

// ---------------------------------------------------------------------------
// Import AFTER all mocks
// ---------------------------------------------------------------------------
import { MossApp } from "../app";
// The desktop's bus: the UI's messages travel through the mocked listen/emit.
import '../platform/desktop-host';

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("full-width editor: sidebar hiding", () => {
  let app: MossApp;

  beforeEach(async () => {
    eventCallbacks.clear();
    snapFullCallbacks.length = 0;
    setupMossAppDOM();
    vi.clearAllMocks();

    // Re-wire setOnSnapFull to capture callbacks after clearAllMocks
    mockSetOnSnapFull.mockImplementation((cb: () => void) => {
      snapFullCallbacks.push(cb);
    });
    mockGetCurrentView.mockReturnValue(null);

    app = new MossApp();
    await app.initialize();
  });

  afterEach(() => {
    teardownMossAppDOM();
  });

  test("#moss-panel is hidden after editor:request-full-width", () => {
    // Set editor as the active view
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const panel = document.getElementById("moss-panel")!;
    expect(panel.style.display).not.toBe("none");

    const cb = getLegacyListener("editor:request-full-width");
    expect(cb).toBeDefined();
    cb!({});

    expect(panel.style.display).toBe("none");
  });

  test("#moss-panel-shadow is hidden after editor:request-full-width", () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const shadow = document.getElementById("moss-panel-shadow")!;
    expect(shadow.style.display).not.toBe("none");

    const cb = getLegacyListener("editor:request-full-width");
    expect(cb).toBeDefined();
    cb!({});

    expect(shadow.style.display).toBe("none");
  });

  test("#moss-panel is restored after editor:request-split", () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // Enter full-width first
    const enterCb = getLegacyListener("editor:request-full-width");
    expect(enterCb).toBeDefined();
    enterCb!({});

    const panel = document.getElementById("moss-panel")!;
    expect(panel.style.display).toBe("none");

    // Exit full-width
    const exitCb = getLegacyListener("editor:request-split");
    expect(exitCb).toBeDefined();
    exitCb!({});

    expect(panel.style.display).toBe("");
  });

  test("#moss-panel-shadow is restored after editor:request-split", () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const enterCb = getLegacyListener("editor:request-full-width");
    enterCb!({});

    const shadow = document.getElementById("moss-panel-shadow")!;
    expect(shadow.style.display).toBe("none");

    const exitCb = getLegacyListener("editor:request-split");
    exitCb!({});

    expect(shadow.style.display).toBe("");
  });

  test("the publish button hides with the sidebar and returns on split", () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    const publish = document.createElement("button");
    publish.className = "moss-publish-button";
    document.body.appendChild(publish);

    getLegacyListener("editor:request-full-width")!({});
    expect(publish.style.display).toBe("none");

    getLegacyListener("editor:request-split")!({});
    expect(publish.style.display).toBe("");
  });

  test("the publish button returns when the editor closes from full width", () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);
    const publish = document.createElement("button");
    publish.className = "moss-publish-button";
    document.body.appendChild(publish);

    getLegacyListener("editor:request-full-width")!({});
    fireMossEvent({ kind: "ActionPanelClosed" });

    expect(publish.style.display).toBe("");
  });

  test("#moss-panel is restored when ActionPanelClosed fires", () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // Enter full-width
    const enterCb = getLegacyListener("editor:request-full-width");
    enterCb!({});

    const panel = document.getElementById("moss-panel")!;
    expect(panel.style.display).toBe("none");

    // Action panel closed externally — typed bus
    fireMossEvent({ kind: "ActionPanelClosed" });

    expect(panel.style.display).toBe("");
  });

  test("#moss-panel-shadow is restored when ActionPanelClosed fires", () => {
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    const enterCb = getLegacyListener("editor:request-full-width");
    enterCb!({});

    const shadow = document.getElementById("moss-panel-shadow")!;
    expect(shadow.style.display).toBe("none");

    fireMossEvent({ kind: "ActionPanelClosed" });

    expect(shadow.style.display).toBe("");
  });

  test("#moss-panel is hidden when divider snaps to full (right snap)", () => {
    // Editor must be the active view for snap callback to enter full-width
    mockGetCurrentView.mockReturnValue(mockEditorPanelViewInstance);

    // The setOnSnapFull callback should have been registered
    expect(snapFullCallbacks.length).toBeGreaterThan(0);

    const panel = document.getElementById("moss-panel")!;
    expect(panel.style.display).not.toBe("none");

    // Trigger the snap-full callback (simulates user dragging divider to right edge)
    snapFullCallbacks[snapFullCallbacks.length - 1]!();

    expect(panel.style.display).toBe("none");
  });
});
