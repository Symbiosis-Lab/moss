/**
 * Tests for plugin section wiring in the settings modal.
 *
 * A plugin is drawn in the part it contributes to (`homeOf`): a channel as a
 * block on Channels, a plugin that adds a part (`site_settings`) on a rail
 * page of its own, any other on its catalog line, with no row. The rail names
 * parts, never a plugin, except for that last kind. The email channel defers
 * to the dedicated SubscribersSection, whose availability still follows
 * `get_syndicator_plugins`.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { mocks, setupMossAppDOM, teardownMossAppDOM } from "./helpers/moss-app-mocks";
// Type-only (erased at runtime, so safe to name inside a hoisted vi.mock
// factory): keeps the command stubs below honest about what the real bindings
// can return.
import type {
  DeployTargets,
  HostingEnvironmentInfo,
  PluginConfigInfo,
  SubscriptionStatus,
} from "../bindings";

// ---------------------------------------------------------------------------
// vi.hoisted() — variables referenced inside vi.mock() factories
// ---------------------------------------------------------------------------
const {
  mockGetInstalledPluginConfigs,
  mockGetSyndicatorPlugins,
  mockEventBusOn,
  eventBusHandlers,
  mockReloadPlugins,
  mockGetPluginState,
  mockNewsletterStatus,
} = vi.hoisted(() => {
  const handlers = new Map<string, Function[]>();
  return {
    mockGetInstalledPluginConfigs: vi.fn(),
    mockGetSyndicatorPlugins: vi.fn(),
    mockNewsletterStatus: vi.fn(),
    mockEventBusOn: vi.fn().mockImplementation((event: string, cb: Function) => {
      if (!handlers.has(event)) handlers.set(event, []);
      handlers.get(event)!.push(cb);
      return vi.fn(); // unsubscribe
    }),
    eventBusHandlers: handlers,
    mockReloadPlugins: vi.fn().mockResolvedValue(undefined),
    mockGetPluginState: vi.fn().mockResolvedValue({ status: "ok", data: { config: '{}' } }),
  };
});

// ---------------------------------------------------------------------------
// Mock modules — test-specific overrides, then shared defaults
// ---------------------------------------------------------------------------

// Custom: publication manager with trackable reloadPlugins
vi.mock("../workflows/publication/publication-manager", () => ({
  PublicationManager: vi.fn().mockImplementation(() => ({
    setFolderPath: vi.fn(),
    setSettingsClickHandler: vi.fn(),
    setPublishNow: vi.fn(),
    loadPluginButtons: vi.fn().mockResolvedValue(undefined),
    reloadPlugins: mockReloadPlugins,
    initialize: vi.fn().mockResolvedValue(undefined),
  })),
}));

// Custom: bindings with real command mocks for plugin settings
vi.mock("../bindings", () => mocks.bindings({
  getInstalledPluginConfigs: mockGetInstalledPluginConfigs,
  runProjectOpenHooks: vi.fn().mockResolvedValue({ status: 'error', error: 'offline' }),
  // The section asks the catalog what version is installed and whether a
  // newer one is published; an empty list is the honest answer for a plugin
  // this suite never put in the catalog.
  getAvailableChannels: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
  getChannelIcon: vi.fn().mockResolvedValue({ status: "error", error: "missing" }),
  getSyndicatorPlugins: mockGetSyndicatorPlugins,
  newsletterStatus: mockNewsletterStatus,
  getPluginState: mockGetPluginState,
  getDeploymentStatus: vi.fn().mockResolvedValue({ status: "ok", data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } }),
  // Once-per-open background subscriber refresh (app.ts's
  // refreshSubscribersOnceForOpen) calls this whenever the email channel is
  // installed on a deployed site; a stub-less call would throw.
  emailSyncSubscribers: vi.fn().mockResolvedValue({ status: "ok", data: true }),
  // DeploymentSection.mount() resolves identity, deploy targets, subscription
  // and hosting environment before its first paint, so this hand-rolled stub
  // has to carry all four or the section throws "not a function" inside a
  // test about plugin wiring.
  //
  // Each payload is `satisfies`-checked against the generated bindings, and
  // getHostingEnvironment returns a BARE value because that command is not
  // Result-wrapped. A stub the real command could not return does not fail —
  // it sends the section quietly down its backend-failed fallback path (an
  // undefined site_suffix, a one-row 'moss' Host dropdown) while this suite
  // still reports green, which is worse than a throw.
  getIdentity: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  getDeployTargets: vi.fn().mockResolvedValue({
    status: "ok",
    data: { targets: [{ id: "moss", name: "moss", published: false }], current: "moss" } satisfies DeployTargets,
  }),
  checkSubscriptionStatus: vi.fn().mockResolvedValue({
    status: "ok",
    data: { plan: "free", storageMb: 500, bandwidthMbMonth: 5000 } satisfies SubscriptionStatus,
  }),
  getHostingEnvironment: vi.fn().mockResolvedValue({
    site_suffix: ".mosspub.com",
    host: "mosspub.com",
    is_production: true,
    environment: "production",
    site_name: null,
    default_site_id: "test-site",
  } satisfies HostingEnvironmentInfo),
  getDomainStatus: vi.fn().mockResolvedValue({ status: "ok", data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null } }),
  installBuiltinChannel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  uninstallBuiltinChannel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  isBuiltinChannelInstalled: vi.fn().mockResolvedValue({ status: "ok", data: false }),
  uninstallPlugin: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  openEditor: vi.fn().mockResolvedValue(undefined),
  closeActionPanel: vi.fn().mockResolvedValue(undefined),
}));

// Custom: event bus with handler capture
vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: {
    on: mockEventBusOn,
    off: vi.fn(),
    emit: vi.fn(),
  },
  Events: {
    PLUGIN_INSTALLED: "plugin:installed",
    PLUGIN_UNINSTALLED: "plugin:uninstalled",
    SETTINGS_MODAL_OPENED: "settings-modal:opened",
    SETTINGS_MODAL_CLOSED: "settings-modal:closed",
    OPEN_SETTINGS_MODAL: "settings-modal:open",
  },
}));

// Custom: path-matcher returns "/" instead of null
vi.mock("@symbiosis-lab/moss-ui/ui/preview/path-matcher", () => ({
  extractPathFromUrl: vi.fn().mockReturnValue("/"),
}));

// Shared defaults
vi.mock("../platform/listen", () => mocks.tauriEvent());
vi.mock("@tauri-apps/api/window", () => mocks.tauriWindow());
vi.mock("../platform/invoke", () => mocks.tauriCore());
vi.mock("@tauri-apps/plugin-log", () => mocks.pluginLog());
vi.mock("@tauri-apps/plugin-opener", () => mocks.pluginOpener());
vi.mock("../platform/build", () => mocks.tauriIntegration());
vi.mock("@symbiosis-lab/moss-ui/ui/preview/preview-manager", () => mocks.previewManager());
vi.mock("@symbiosis-lab/moss-ui/ui/preview/link-handler", () => mocks.linkHandler());
vi.mock("../divider", () => mocks.divider());
vi.mock("../action-panel-titlebar", () => mocks.actionPanelTitlebar());
vi.mock("@symbiosis-lab/moss-ui/ui/editor/action-panel-manager", () => mocks.actionPanelManager());
vi.mock("@symbiosis-lab/moss-ui/ui/editor/editor-panel-view", () => mocks.editorPanelView());

// Import AFTER all mocks
import { MossApp } from "../app";
import { commands } from "../bindings";
import { getBuildConfig } from "../platform/build";
import { eventBus } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { SETTINGS_TABS } from "../settings/settings-tabs";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

// Typed, so the next fold of the setup contract breaks this file at
// typecheck instead of at `undefined.some` deep inside PluginSection.mount.
function makePluginConfig(
  id: string,
  name: string,
  overrides: Partial<PluginConfigInfo> = {}
): PluginConfigInfo {
  return {
    plugin_id: id,
    plugin_name: name,
    account: null, provider: [],
    contributions: [],
    settings: [
      {
        key: "api_key",
        type: "string",
        label: "API Key",
        description: "Your API key",
        placeholder: "Enter key...",
      },
    ],
    config_values: { api_key: "" },
    declared_credentials: [],
    login_capable: false,
    runs_binaries: [],
    runs_any_binary: false,
    site_settings: null,
    translations: {},
    ...overrides,
  };
}

/** A plugin that adds a part of its own, so it has a rail page. */
const booking = (id = "comment", name = "Comment", overrides: Partial<PluginConfigInfo> = {}) =>
  makePluginConfig(id, name, { contributions: ["site_settings"], ...overrides });

/** A channel, drawn as a block on Channels. */
const channel = (id: string, name: string, overrides: Partial<PluginConfigInfo> = {}) =>
  makePluginConfig(id, name, { contributions: ["channel"], ...overrides });

const scrollIntoView = vi.fn();

function railRow(sectionId: string): Element | null {
  return document.querySelector(
    `.moss-settings-tabs [data-section-id="${sectionId}"]`
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("Plugin settings wiring", () => {
  beforeEach(() => {
    setupMossAppDOM();
    // jsdom draws nothing, so it has no scroll.
    Element.prototype.scrollIntoView = scrollIntoView;
    eventBusHandlers.clear();
    vi.clearAllMocks();

    vi.mocked(commands.localGhostSubscribers).mockReset().mockResolvedValue({ status: "ok", data: { count: 0, rows: [] } });
    // Default: no plugins installed
    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [] });
    mockGetSyndicatorPlugins.mockResolvedValue({ status: "ok", data: [] });
    mockGetPluginState.mockResolvedValue({ status: "ok", data: { config: '{}' } });
    mockNewsletterStatus.mockResolvedValue({ status: "error", error: "offline" });
  });

  afterEach(() => {
    teardownMossAppDOM();
  });

  const localReader = { email: "local@example.test", scope: "", status: "queued", subscribedAt: "" } as const;

  test("a cold local list opens without a newsletter service and switches modes on install", async () => {
    const lookup = vi.mocked(commands.localGhostSubscribers);
    lookup.mockImplementation(async (_, include) => ({ status: "ok", data: { count: 1, rows: include ? [localReader] : [] } }));
    await new MossApp().initialize();
    const modal = window.mossSettingsModal;
    await vi.waitFor(() => expect(modal.hasSection("email")).toBe(true));
    expect(modal.hasSection("forms")).toBe(false);
    expect(lookup).toHaveBeenCalledWith("/test/project", false);
    await modal.open("email");
    const content = document.querySelector(".moss-settings-content")!;
    expect(content.textContent).toContain(localReader.email);
    expect(content.querySelector("button, [data-action], .moss-newsletter-service")).toBeNull();
    window.dispatchEvent(new Event("online"));
    window.dispatchEvent(new Event("focus"));
    expect(mockNewsletterStatus).not.toHaveBeenCalled();
    expect(commands.emailSyncSubscribers).not.toHaveBeenCalled();
    modal.close();
    mockGetSyndicatorPlugins.mockResolvedValue({ status: "ok", data: [{ name: "email" }] });
    await eventBusHandlers.get("plugin:installed")![0]!({ pluginId: "email" });
    expect(modal.hasSection("forms")).toBe(true);
    expect(mockNewsletterStatus).toHaveBeenCalled();
    mockGetSyndicatorPlugins.mockResolvedValue({ status: "ok", data: [] });
    await eventBusHandlers.get("plugin:uninstalled")![0]!({ pluginId: "email" });
    expect(modal.hasSection("forms")).toBe(false);
    await modal.open("email");
    expect(content.textContent).toContain(localReader.email);
  });

  test("a recovered list appears in the open window and verification failures clear the rows", async () => {
    const events = await import("@symbiosis-lab/moss-ui/ui/utils/moss-events");
    const subscribe = events.onMossEvent;
    let recover!: () => void;
    const hook = vi.spyOn(events, "onMossEvent").mockImplementation(async (kind, callback) => {
      if (kind === "LocalSubscribersChanged") recover = () => (callback as () => void)();
      return subscribe(kind, callback);
    });
    try {
      const lookup = vi.mocked(commands.localGhostSubscribers);
      await new MossApp().initialize();
      await vi.waitFor(() => expect(lookup).toHaveBeenCalled());
      const modal = window.mossSettingsModal;
      expect(modal.hasSection("email")).toBe(false);
      lookup.mockResolvedValue({ status: "ok", data: { count: 1, rows: [localReader] } });
      recover();
      await vi.waitFor(() => expect(modal.hasSection("email")).toBe(true));
      await modal.open("email");
      const content = document.querySelector(".moss-settings-content")!;
      expect(content.textContent).toContain(localReader.email);
      lookup.mockResolvedValue({ status: "error", error: "Invalid reference" });
      recover();
      await vi.waitFor(() => expect(content.querySelector('[role="alert"]')?.textContent).toContain("Invalid reference"));
      expect(content.textContent).not.toContain(localReader.email);
      expect(commands.emailSyncSubscribers).not.toHaveBeenCalled();
    } finally {
      hook.mockRestore();
    }
  });

  test("a mounted private read cannot paint into another folder after a switch", async () => {
    let finish!: () => void;
    const lookup = vi.mocked(commands.localGhostSubscribers);
    lookup.mockResolvedValueOnce({ status: "ok", data: { count: 1, rows: [] } })
      .mockImplementationOnce(() => new Promise(resolve => {
        finish = () => resolve({ status: "ok", data: { count: 1, rows: [localReader] } });
      }));
    const app = new MossApp();
    await app.initialize();
    const modal = window.mossSettingsModal;
    await vi.waitFor(() => expect(modal.hasSection("email")).toBe(true));
    const opening = modal.open("email");
    await vi.waitFor(() => expect(lookup).toHaveBeenCalledWith("/test/project", true));
    const folder = vi.spyOn(app as unknown as { currentFolderPath(): string }, "currentFolderPath").mockReturnValue("/new");
    const switched = app["reinitializeSettingsForFolder"]("/new");
    finish();
    await Promise.all([switched, opening]);
    expect(document.body.textContent).not.toContain(localReader.email);
    expect(modal.hasSection("email")).toBe(false);
    folder.mockRestore();
  });

  test("same-path reopen supersedes private discovery before it answers", async () => {
    let finish!: () => void;
    const lookup = vi.mocked(commands.localGhostSubscribers);
    lookup.mockImplementationOnce(() => new Promise(resolve => {
      finish = () => resolve({ status: "ok", data: { count: 1, rows: [] } });
    }));
    const app = new MossApp();
    await app.initialize();
    await vi.waitFor(() => expect(lookup).toHaveBeenCalled());
    await app["reinitializeSettingsForFolder"]("/test/project");
    await vi.waitFor(() => expect(lookup).toHaveBeenCalledTimes(2));
    finish();
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(window.mossSettingsModal.hasSection("email")).toBe(false);
  });

  test("initializeSettingsModal loads plugin configs and the email channel's install state", async () => {
    const app = new MossApp();
    await app.initialize();

    // loadPluginSections is called (fire-and-forget), give it a tick
    await vi.waitFor(() => {
      expect(mockGetInstalledPluginConfigs).toHaveBeenCalled();
      expect(mockGetSyndicatorPlugins).toHaveBeenCalled();
    });
  });

  test("a plugin is drawn by its home: a channel gets a block on Channels and no row, a part-adding plugin its row, a plugin with no part none", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [
        booking("comment", "Comment"),
        channel("matters", "Matters"),
        makePluginConfig("pdf-ocr", "PDF OCR"),
      ],
    });

    const app = new MossApp();
    await app.initialize();

    await vi.waitFor(() => {
      expect(railRow("comment")).not.toBeNull();
    });

    const modal = window.mossSettingsModal;
    expect(modal.hasSection("comment")).toBe(true);
    expect(modal.hasSection("channel-accounts")).toBe(true);
    expect(modal.hasSection("matters")).toBe(false);
    expect(modal.hasSection("pdf-ocr")).toBe(false);

    expect(railRow("comment")!.classList.contains("hidden")).toBe(false);
    expect(railRow("comment")!.textContent).toContain("Comment");
    expect(railRow("channel-accounts")!.classList.contains("hidden")).toBe(false);
    expect(railRow("matters")).toBeNull();
    expect(railRow("pdf-ocr")).toBeNull();

    // The part-adding plugin's row is the one extra; the catalog stays last.
    const items = Array.from(
      document.querySelectorAll(".moss-settings-tabs .moss-settings-tabs-item")
    );
    expect(items.length).toBe(SETTINGS_TABS.length + 1);
    expect(items.at(-1)!.getAttribute("data-section-id")).toBe("channels");

    await modal.open("channel-accounts");
    await vi.waitFor(() => {
      expect(document.querySelector('.moss-settings-content [data-plugin-id="matters"]')).not.toBeNull();
    });
    modal.close();
  });

  test("a previous folder's listing that answers after a switch leaves Channels on the open folder", async () => {
    const app = new MossApp();
    await app.initialize();
    const load = () => (app as unknown as { loadPluginSections(): Promise<void> }).loadPluginSections();
    await load();

    const listing = (data: PluginConfigInfo[]) => {
      let answer!: () => void;
      mockGetInstalledPluginConfigs.mockReturnValueOnce(
        new Promise((resolve) => { answer = () => resolve({ status: "ok", data }); })
      );
      return answer;
    };
    const answerA = listing([channel("matters", "Matters")]);
    const answerB = listing([channel("mastodon", "Mastodon")]);

    const openFolder = vi.mocked(getBuildConfig);
    const before = openFolder.getMockImplementation();
    try {
      openFolder.mockImplementation(() => ({ folder_path: "/folder/a" }) as never);
      const loadA = load();
      openFolder.mockImplementation(() => ({ folder_path: "/folder/b" }) as never);
      const loadB = load();
      answerB();
      await loadB;
      answerA();
      await loadA;

      await window.mossSettingsModal.open("channel-accounts");
      const drawn = (id: string) => document.querySelector(`.moss-settings-content [data-plugin-id="${id}"]`);
      await vi.waitFor(() => expect(drawn("mastodon") ?? drawn("matters")).not.toBeNull());
      expect(drawn("matters")).toBeNull();
      expect(drawn("mastodon")).not.toBeNull();
    } finally {
      window.mossSettingsModal.close();
      openFolder.mockImplementation(before!);
    }
  });

  test("Channels has no row until a channel is installed, and none after the last is removed", async () => {
    const app = new MossApp();
    await app.initialize();
    await vi.waitFor(() => expect(mockGetInstalledPluginConfigs).toHaveBeenCalled());
    expect(window.mossSettingsModal.hasSection("channel-accounts")).toBe(false);
    expect(railRow("channel-accounts")?.classList.contains("hidden") ?? true).toBe(true);

    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [channel("matters", "Matters")] });
    await eventBusHandlers.get("plugin:installed")![0]!({ pluginId: "matters" });
    await vi.waitFor(() => expect(window.mossSettingsModal.hasSection("channel-accounts")).toBe(true));

    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [] });
    await eventBusHandlers.get("plugin:uninstalled")![0]!({ pluginId: "matters" });
    await vi.waitFor(() => expect(window.mossSettingsModal.hasSection("channel-accounts")).toBe(false));
  });

  test("the email channel alone gives Channels a row, whose Email line opens Subscribers", async () => {
    mockGetSyndicatorPlugins.mockResolvedValue({
      status: "ok",
      data: [{ name: "email", version: "1.0.0", description: "", capabilities: ["syndicate"], icon_path: null }],
    });
    const app = new MossApp();
    await app.initialize();
    const modal = window.mossSettingsModal;
    await vi.waitFor(() => expect(modal.hasSection("channel-accounts")).toBe(true));

    await modal.open("channel-accounts");
    const line = await vi.waitFor(() => {
      const el = document.querySelector<HTMLElement>('.moss-settings-content [data-plugin-id="email"]');
      expect(el).not.toBeNull();
      return el!;
    });
    const link = line.querySelector<HTMLButtonElement>("button.moss-link")!;
    expect(link.textContent).toBe(railRow("email")!.textContent!.trim());
    const activate = vi.spyOn(modal, "activateSection").mockResolvedValue();
    link.click();
    const emitted = vi.mocked(eventBus.emit).mock.calls.find(([event]) => event === "settings-modal:open")!;
    for (const handler of eventBusHandlers.get(emitted[0])!) await handler(emitted[1]);
    await vi.waitFor(() => expect(activate).toHaveBeenCalledWith("email"));
    modal.close();
  });

  test("PLUGIN_INSTALLED adds the new part-adding plugin's page and row", async () => {
    const app = new MossApp();
    await app.initialize();

    await vi.waitFor(() => {
      expect(mockGetInstalledPluginConfigs).toHaveBeenCalledTimes(1);
    });
    expect(railRow("comment")).toBeNull();

    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [booking("comment", "Comment")],
    });

    const handlers = eventBusHandlers.get("plugin:installed");
    expect(handlers).toBeDefined();
    await handlers![0]!({ pluginId: "comment" });

    await vi.waitFor(() => {
      expect(railRow("comment")).not.toBeNull();
    });
    expect(railRow("comment")!.classList.contains("hidden")).toBe(false);
    const modal = window.mossSettingsModal;
    expect(modal.hasSection("comment")).toBe(true);
  });

  test("PLUGIN_UNINSTALLED drops the plugin's page but never a built-in one", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [booking("comment", "Comment")],
    });

    const app = new MossApp();
    await app.initialize();

    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("comment")).toBe(true);
    });

    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [] });

    const handlers = eventBusHandlers.get("plugin:uninstalled");
    expect(handlers).toBeDefined();
    await handlers![0]!({ pluginId: "comment" });

    await vi.waitFor(() => {
      expect(modal.hasSection("comment")).toBe(false);
    });

    // The row goes with the page. It stays in the DOM (hidden), the way every
    // built-in row does, so re-installing the plugin reveals it again rather
    // than appending a second one.
    expect(railRow("comment")!.classList.contains("hidden")).toBe(true);

    expect(modal.hasSection("deployment")).toBe(true);
    expect(modal.hasSection("channels")).toBe(true);
  });

  test("loading plugin pages keeps the built-in Search & AI and Forms pages", async () => {
    mockGetSyndicatorPlugins.mockResolvedValue({ status: "ok", data: [{ name: "email" }] });
    const app = new MossApp();
    await app.initialize();
    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("email")).toBe(true);
    });

    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [booking("comment", "Comment")],
    });
    await eventBusHandlers.get("plugin:installed")![0]!({ pluginId: "comment" });
    await vi.waitFor(() => {
      expect(modal.hasSection("comment")).toBe(true);
    });

    expect(modal.hasSection("ai")).toBe(true);
    expect(modal.hasSection("forms")).toBe(true);
    expect(railRow("ai")!.classList.contains("hidden")).toBe(false);
    expect(railRow("forms")!.classList.contains("hidden")).toBe(false);
  });

  test("removing the plugin whose page is open shows the default page, not a blank one", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [booking("comment", "Comment")],
    });
    const app = new MossApp();
    await app.initialize();
    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("comment")).toBe(true);
    });
    await modal.open("comment");
    const content = document.querySelector(".moss-settings-content")!;
    expect(content.querySelector('[role="img"]')?.getAttribute("aria-label")).toBe("Comment");

    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [] });
    await eventBusHandlers.get("plugin:uninstalled")![0]!({ pluginId: "comment" });

    expect(content.childElementCount).toBeGreaterThan(0);
    expect(content.getAttribute("aria-labelledby")).toBe("moss-settings-tab-deployment");
  });

  test("a plugin change elsewhere leaves the open plugin page open", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [booking("comment", "Comment")],
    });
    const app = new MossApp();
    await app.initialize();
    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("comment")).toBe(true);
    });
    await modal.open("comment");

    await eventBusHandlers.get("plugin:installed")![0]!({ pluginId: "matters" });

    const content = document.querySelector(".moss-settings-content")!;
    expect(content.getAttribute("aria-labelledby")).toBe("moss-settings-tab-comment");
    expect(content.querySelectorAll('[data-slot="plugin-fields"]')).toHaveLength(1);
  });

  test("Subscribers section (id 'email') is registered/unregistered with the email channel's install state", async () => {
    const app = new MossApp();
    await app.initialize();

    await vi.waitFor(() => {
      expect(mockGetSyndicatorPlugins).toHaveBeenCalled();
    });

    const modal = window.mossSettingsModal;
    // Not installed by default (getSyndicatorPlugins returns []).
    expect(modal.hasSection("email")).toBe(false);

    // Simulate installing the email channel — get_syndicator_plugins now
    // includes it (it only ever lists INSTALLED channels). The plugin-config
    // list carries it too, and must NOT win: 'email' is the one plugin whose
    // page is a hand-written section, not a generated schema form.
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [makePluginConfig("email", "Email")],
    });
    mockGetSyndicatorPlugins.mockResolvedValue({
      status: "ok",
      data: [{ name: "email", version: "1.0.0", description: "", capabilities: ['syndicate'], icon_path: null }],
    });
    const installHandlers = eventBusHandlers.get("plugin:installed");
    await installHandlers![0]!({ pluginId: "email" });

    await vi.waitFor(() => {
      expect(modal.hasSection("email")).toBe(true);
    });
    // The built-in 'email' rail row is reused — a plugin row is never added
    // alongside it.
    expect(
      document.querySelectorAll('.moss-settings-tabs [data-section-id="email"]').length
    ).toBe(1);

    // Simulate uninstalling it again.
    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [] });
    mockGetSyndicatorPlugins.mockResolvedValue({ status: "ok", data: [] });
    const uninstallHandlers = eventBusHandlers.get("plugin:uninstalled");
    await uninstallHandlers![0]!({ pluginId: "email" });

    await vi.waitFor(() => {
      expect(modal.hasSection("email")).toBe(false);
    });
  });

  test("the Subscribers tab lights when seta has paused the newsletter, before the panel is opened", async () => {
    mockNewsletterStatus.mockResolvedValue({ status: "ok", data: { service: "sendgrid", seta: { waiting: 3, connection: {
      state: "connected", pausedFor: "key", account: "a", list: "Readers", canSend: true, sender: null, senders: [], fromMoss: null,
    } } } });
    const app = new MossApp();
    await app.initialize();
    await vi.waitFor(() => expect(mockGetSyndicatorPlugins).toHaveBeenCalled());

    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [makePluginConfig("email", "Email")] });
    mockGetSyndicatorPlugins.mockResolvedValue({
      status: "ok",
      data: [{ name: "email", version: "1.0.0", description: "", capabilities: ['syndicate'], icon_path: null }],
    });
    await eventBusHandlers.get("plugin:installed")![0]!({ pluginId: "email" });

    const dot = () => document.querySelector('.moss-settings-tabs [data-section-id="email"] .moss-settings-tabs-dot');
    await vi.waitFor(() => expect(dot()?.className).toContain("moss-settings-tabs-dot--attention"));
    expect(mockNewsletterStatus).toHaveBeenCalledWith("/test/project");

    mockGetInstalledPluginConfigs.mockResolvedValue({ status: "ok", data: [] });
    mockGetSyndicatorPlugins.mockResolvedValue({ status: "ok", data: [] });
    await eventBusHandlers.get("plugin:uninstalled")![0]!({ pluginId: "email" });
    await vi.waitFor(() => expect(dot()?.className ?? "").not.toContain("--attention"));
  });

  test("once-per-open background subscriber sync: only on a deployed site with the channel installed, and only once even across repeat triggers", async () => {
    const emailSyncSubscribers = commands.emailSyncSubscribers as unknown as ReturnType<typeof vi.fn>;
    const getDeploymentStatus = commands.getDeploymentStatus as unknown as ReturnType<typeof vi.fn>;

    const app = new MossApp();
    await app.initialize();

    // Boot with no channel installed (the shared default) — no sync attempt.
    await vi.waitFor(() => {
      expect(mockGetSyndicatorPlugins).toHaveBeenCalled();
    });
    expect(emailSyncSubscribers).not.toHaveBeenCalled();

    // Install the channel, but the site is not deployed yet (the shared
    // has_deployment: false default) — still no sync attempt.
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [makePluginConfig("email", "Email")],
    });
    mockGetSyndicatorPlugins.mockResolvedValue({
      status: "ok",
      data: [{ name: "email", version: "1.0.0", description: "", capabilities: ['syndicate'], icon_path: null }],
    });
    const installHandlers = eventBusHandlers.get("plugin:installed");
    await installHandlers![0]!({ pluginId: "email" });
    await vi.waitFor(() => {
      expect(window.mossSettingsModal.hasSection("email")).toBe(true);
    });
    expect(emailSyncSubscribers).not.toHaveBeenCalled();

    // Now the site is deployed. A second install-event trigger (loadPluginSections
    // can run more than once per open) still fires only ONE sync — "once per open".
    getDeploymentStatus.mockResolvedValue({
      status: "ok",
      data: { has_deployment: true, url: "https://example.mosspub.com", deployed_at: null, dns_target: null },
    });
    await installHandlers![0]!({ pluginId: "email" });
    await installHandlers![0]!({ pluginId: "email" });

    await vi.waitFor(() => {
      expect(emailSyncSubscribers).toHaveBeenCalledTimes(1);
    });
    expect(emailSyncSubscribers).toHaveBeenCalledWith("/test/project");
  });

  test("once-per-open background subscriber sync: two triggers racing before the deployment check resolves still fire only one sync", async () => {
    const emailSyncSubscribers = commands.emailSyncSubscribers as unknown as ReturnType<typeof vi.fn>;
    const getDeploymentStatus = commands.getDeploymentStatus as unknown as ReturnType<typeof vi.fn>;

    const app = new MossApp();
    await app.initialize();
    await vi.waitFor(() => {
      expect(mockGetSyndicatorPlugins).toHaveBeenCalled();
    });

    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [makePluginConfig("email", "Email")],
    });
    mockGetSyndicatorPlugins.mockResolvedValue({
      status: "ok",
      data: [{ name: "email", version: "1.0.0", description: "", capabilities: ['syndicate'], icon_path: null }],
    });

    // Held pending on purpose: both triggers below must still be waiting on
    // this when the second one starts, to actually exercise the overlap
    // rather than two calls that happen to run fully sequentially.
    let resolveStatus!: (v: unknown) => void;
    getDeploymentStatus.mockReturnValue(new Promise((resolve) => { resolveStatus = resolve; }));

    const installHandlers = eventBusHandlers.get("plugin:installed");
    // Neither awaited before the other starts — a real overlap, not two
    // sequential calls that happen to run one after the other.
    const p1 = installHandlers![0]!({ pluginId: "email" });
    const p2 = installHandlers![0]!({ pluginId: "email" });

    resolveStatus({
      status: "ok",
      data: { has_deployment: true, url: "https://example.mosspub.com", deployed_at: null, dns_target: null },
    });
    await Promise.all([p1, p2]);

    await vi.waitFor(() => {
      expect(emailSyncSubscribers).toHaveBeenCalledTimes(1);
    });
  });

  test("a deep link to a plugin id lands on the page that draws it", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [channel("matters", "Matters"), channel("bluesky", "Bluesky"), booking("comment", "Comment")],
    });

    const app = new MossApp();
    await app.initialize();

    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("channel-accounts")).toBe(true);
    });

    await modal.open();
    await modal.activateSection("bluesky");

    const content = document.querySelector(".moss-settings-content")!;
    await vi.waitFor(() => {
      expect(content.getAttribute("aria-labelledby")).toBe("moss-settings-tab-channel-accounts");
      expect(content.querySelector('[data-plugin-id="bluesky"] [role="img"]')?.getAttribute("aria-label")).toBe("Bluesky");
    });
    // Its sibling channel is on the same page, not another.
    expect(content.querySelector('[data-plugin-id="matters"]')).not.toBeNull();
    expect(scrollIntoView).toHaveBeenCalled();

    await modal.activateSection("comment");
    await vi.waitFor(() => {
      expect(content.getAttribute("aria-labelledby")).toBe("moss-settings-tab-comment");
    });

    modal.close();
  });

  test("an enum field renders as a select of its declared options", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [
        booking("ipfs", "IPFS", {
          settings: [
            {
              key: "provider",
              type: "string",
              label: "Provider",
              options: [
                { value: "pinata", label: "Pinata" },
                { value: "web3storage", label: "web3storage" },
              ],
            },
          ],
          config_values: { provider: "web3storage" },
        }),
      ],
    });

    const app = new MossApp();
    await app.initialize();

    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("ipfs")).toBe(true);
    });
    await modal.open();
    await modal.activateSection("ipfs");

    await vi.waitFor(() => {
      const select = document.querySelector<HTMLSelectElement>(
        '.moss-settings-content [data-field="provider"] select'
      );
      expect(select).not.toBeNull();
      // Declared order is preserved. Every option carries a label by the time
      // it reaches here — the fold fills a missing one with the raw value — so
      // the select never draws a blank choice.
      expect(Array.from(select!.options).map((o) => o.value)).toEqual([
        "pinata",
        "web3storage",
      ]);
      expect(select!.options[0]!.textContent).toBe("Pinata");
      expect(select!.options[1]!.textContent).toBe("web3storage");
      // The persisted value is the selected one.
      expect(select!.value).toBe("web3storage");
    });

    modal.close();
  });

  test("a config field never touched by the user keeps the manifest default", async () => {
    // The backend collector merges the manifest's declared `config` into
    // config_values, so a default arrives already applied...
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [
        channel("matters", "Matters", {
          settings: [
            { key: "add_canonical_link", type: "boolean", label: "Add Canonical Link" },
          ],
          config_values: { add_canonical_link: true },
        }),
      ],
    });
    // ...and the per-project state the section re-reads on mount is empty:
    // the user has never touched this project's Matters settings.
    mockGetPluginState.mockResolvedValue({ status: "ok", data: { config: "{}" } });

    const app = new MossApp();
    await app.initialize();

    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("channel-accounts")).toBe(true);
    });
    await modal.open();
    await modal.activateSection("matters");

    await vi.waitFor(() => {
      const contentEl = document.querySelector(".moss-settings-content");
      const canonicalToggle = contentEl!.querySelector(
        '[data-field="add_canonical_link"] .moss-toggle__switch'
      );
      expect(canonicalToggle).not.toBeNull();
      // Never having been set explicitly must NOT read as off.
      expect(canonicalToggle!.classList.contains("active")).toBe(true);
      expect(contentEl!.textContent).toContain("Add Canonical Link");
    });

    modal.close();
  });

  test("a config field explicitly set to false is NOT overridden by the default", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "ok",
      data: [
        channel("matters", "Matters", {
          settings: [
            { key: "add_canonical_link", type: "boolean", label: "Add Canonical Link" },
          ],
          config_values: { add_canonical_link: true },
        }),
      ],
    });
    // The user has explicitly turned this OFF in a previous session.
    mockGetPluginState.mockResolvedValue({
      status: "ok",
      data: { config: JSON.stringify({ add_canonical_link: false }) },
    });

    const app = new MossApp();
    await app.initialize();

    const modal = window.mossSettingsModal;
    await vi.waitFor(() => {
      expect(modal.hasSection("channel-accounts")).toBe(true);
    });
    await modal.open();
    await modal.activateSection("matters");

    await vi.waitFor(() => {
      const canonicalToggle = document.querySelector(
        '.moss-settings-content [data-field="add_canonical_link"] .moss-toggle__switch'
      );
      expect(canonicalToggle).not.toBeNull();
      expect(canonicalToggle!.classList.contains("active")).toBe(false);
    });

    modal.close();
  });

  test("handles command failures gracefully (empty results)", async () => {
    mockGetInstalledPluginConfigs.mockResolvedValue({
      status: "error",
      error: "No project configured",
    });
    mockGetSyndicatorPlugins.mockResolvedValue({
      status: "error",
      error: "No project configured",
    });

    const app = new MossApp();
    // Should not throw
    await app.initialize();

    await vi.waitFor(() => {
      expect(mockGetInstalledPluginConfigs).toHaveBeenCalled();
    });

    // Modal should still work with built-in sections (canonical ids)
    const modal = window.mossSettingsModal;
    expect(modal.hasSection("deployment")).toBe(true);
    expect(modal.hasSection("channels")).toBe(true);
  });
});
