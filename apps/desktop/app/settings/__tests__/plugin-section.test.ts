/**
 * Unit tests for PluginSection
 *
 * Tests mounting, plugin header rendering,
 * config fields via SchemaFieldRenderer, and unmount cleanup.
 *
 * Sync-status tests drive the REAL event channels:
 *   - PanelTaskUpdate (wire.scope="workspace", wire.kind="process"): matters
 *     process hook terminal events (succeeded / failed). A BackgroundProgress subscription
 *     would never fire here: the has_login capability gate suppresses the Rust
 *     advisory for matters.
 *   - BackgroundProgress (task="plugin-init-matters"): Rust init-failure path,
 *     emitted before any JS task starts.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const {
  mockWritePluginFile,
  mockReadPluginFile,
  mockRefreshSlotContent,
  mockGetPluginState,
  mockUninstallPlugin,
  mockConnectAccount,
  mockClearLoginDismissed,
  mockGetAvailableChannels,
  mockUpdatePlugin,
  mockEmit,
  mockListen,
} = vi.hoisted(() => {
  const mockListen = vi.fn().mockResolvedValue(() => {});

  return {
    mockWritePluginFile: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockReadPluginFile: vi.fn().mockResolvedValue({ status: "error", error: "not found" }),
    mockRefreshSlotContent: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockGetPluginState: vi.fn().mockResolvedValue({
      status: "ok",
      data: { config: "{}" },
    }),
    mockUninstallPlugin: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockConnectAccount: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockClearLoginDismissed: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    // Default: the catalog lists nothing, which is the honest answer for a
    // plugin this suite never put in it.
    mockGetAvailableChannels: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    mockUpdatePlugin: vi.fn().mockResolvedValue({ status: "ok", data: "2.0.0" }),
    mockEmit: vi.fn().mockResolvedValue(undefined),
    mockListen,
  };
});

vi.mock("../../bindings", () => ({
  commands: {
    writePluginFile: mockWritePluginFile,
    getAvailableChannels: mockGetAvailableChannels,
    getChannelIcon: vi.fn().mockResolvedValue({ status: "error", error: "missing" }),
    updatePlugin: mockUpdatePlugin,
    readPluginFile: mockReadPluginFile,
    refreshSlotContent: mockRefreshSlotContent,
    getPluginState: mockGetPluginState,
    installBuiltinChannel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    uninstallBuiltinChannel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    uninstallPlugin: mockUninstallPlugin,
    connectAccount: mockConnectAccount,
    channelAccount: vi.fn().mockResolvedValue({ status: "ok", data: { state: "no-account" } }),
    clearLoginDismissed: mockClearLoginDismissed,
    setPluginSecret: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    clearPluginSecret: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  },
}));

vi.mock("../../platform/listen", () => ({
  emit: mockEmit,
  listen: mockListen,
}));

// Login failures stay inline; shared action toasts remain available for updates.
const { showToastMock } = vi.hoisted(() => ({ showToastMock: vi.fn() }));
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", async () => {
  const actual = await vi.importActual<typeof import("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager")>(
    "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager"
  );
  return { ...actual, showToast: showToastMock };
});

import { PluginSection } from "../sections/plugin";
import type { PluginConfigInfo } from "../../bindings";

function makePluginConfig(overrides: Partial<PluginConfigInfo> = {}): PluginConfigInfo {
  return {
    plugin_id: "test-plugin",
    plugin_name: "Test Plugin",
    account: null, provider: [],
    contributions: [],
    settings: [],
    config_values: {},
    declared_credentials: [],
    login_capable: false,
    runs_binaries: [],
    runs_any_binary: false,
    site_settings: null,
    translations: {},
    ...overrides,
  };
}

describe("PluginSection", () => {
  let container: HTMLElement;
  let section: PluginSection;

  beforeEach(() => {
    document.body.innerHTML = "";
    container = document.createElement("div");
    document.body.appendChild(container);
    vi.clearAllMocks();
    vi.useFakeTimers();
    // Default: plugin is enabled
    mockGetPluginState.mockResolvedValue({
      status: "ok",
      data: { config: JSON.stringify({ enabled: true }) },
    });
  });

  afterEach(() => {
    section?.unmount();
    document.body.innerHTML = "";
    vi.useRealTimers();
  });

  describe("id", () => {
    it("uses plugin_id as the section id", () => {
      section = new PluginSection(makePluginConfig({ plugin_id: "my-plugin" }));
      expect(section.id).toBe("my-plugin");
    });
  });

  describe("mount", () => {
    it("uses the tab title and names the platform icon", async () => {
      section = new PluginSection(
        makePluginConfig({ plugin_id: "test-plugin", plugin_name: "Test Plugin" })
      );

      await section.mount(container);

      expect(container.querySelector("h2")).toBeNull();
      expect(container.querySelector('[role="img"]')?.getAttribute("aria-label")).toBe("Test Plugin");
    });

    it("draws no requires row: what a plugin runs is on its catalog line", async () => {
      section = new PluginSection(
        makePluginConfig({ runs_binaries: ["git", "tar"], runs_any_binary: true })
      );

      await section.mount(container);

      expect(container.querySelector(".moss-settings-requires-row")).toBeNull();
    });

    it("renders config fields via SchemaFieldRenderer when settings are declared", async () => {
      section = new PluginSection(
        makePluginConfig({
          settings: [{ key: "api_key", type: "string", label: "API Key", options: [], when: {} }],
          config_values: { api_key: "test-key" },
        })
      );

      await section.mount(container);

      const inputs = container.querySelectorAll(".moss-pill-input");
      expect(inputs.length).toBeGreaterThan(0);
    });

    /**
     * A deploy target commonly declares nothing but one credential — a declared
     * credential. Gating the field area on the schema alone left that plugin's
     * token with no page it could be corrected on.
     */
    it("renders a declared credential on a plugin that has no config schema", async () => {
      section = new PluginSection(
        makePluginConfig({
          settings: [],
          declared_credentials: [
            { key: "pinata_jwt", label: "Pinata API token", help_url: null, stored: false },
          ],
        })
      );

      await section.mount(container);

      expect(container.querySelector('[data-credential="pinata_jwt"]')).not.toBeNull();
    });

    it("reads fresh config values from disk on every mount, not from cached constructor data", async () => {
      // Constructor gets empty config_values (simulating app init with no saved config)
      section = new PluginSection(
        makePluginConfig({
          settings: [{ key: "api_key", type: "string", label: "API Key", options: [], when: {} }],
          config_values: {},
        })
      );

      // Disk has a saved value (user saved it in a previous session)
      mockGetPluginState.mockResolvedValue({
        status: "ok",
        data: { config: JSON.stringify({ api_key: "saved-key-from-disk" }) },
      });

      await section.mount(container);

      const input = container.querySelector<HTMLInputElement>(".moss-pill-input");
      expect(input).not.toBeNull();
      expect(input!.value).toBe("saved-key-from-disk");
    });

    it("uses fresh values on remount after save", async () => {
      section = new PluginSection(
        makePluginConfig({
          settings: [{ key: "api_key", type: "string", label: "API Key", options: [], when: {} }],
          config_values: { api_key: "old-value" },
        })
      );

      // First mount: disk returns old value
      mockGetPluginState.mockResolvedValue({
        status: "ok",
        data: { config: JSON.stringify({ api_key: "old-value" }) },
      });
      await section.mount(container);

      let input = container.querySelector<HTMLInputElement>(".moss-pill-input");
      expect(input!.value).toBe("old-value");

      // Unmount, simulate user saved a new value to disk
      section.unmount();
      mockGetPluginState.mockResolvedValue({
        status: "ok",
        data: { config: JSON.stringify({ api_key: "new-value-from-disk" }) },
      });

      // Remount should show fresh value
      await section.mount(container);
      input = container.querySelector<HTMLInputElement>(".moss-pill-input");
      expect(input!.value).toBe("new-value-from-disk");
    });

    it("falls back to cached config if getPluginState fails", async () => {
      section = new PluginSection(
        makePluginConfig({
          settings: [{ key: "api_key", type: "string", label: "API Key", options: [], when: {} }],
          config_values: { api_key: "cached-fallback" },
        })
      );

      mockGetPluginState.mockRejectedValue(new Error("disk error"));

      await section.mount(container);

      const input = container.querySelector<HTMLInputElement>(".moss-pill-input");
      expect(input!.value).toBe("cached-fallback");
    });

  });

  describe("maintenance", () => {
    it("draws no version and no Remove: both are on the catalog line", async () => {
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [{ id: "test-plugin", description: "", icon_url: null, capabilities: [], installed: true, version: "1.0.0", update_available: "2.0.0" }],
      });
      section = new PluginSection(makePluginConfig({ login_capable: true }));

      await section.mount(container);

      expect(container.querySelector(".moss-settings-version-row")).toBeNull();
      expect(container.querySelector(".moss-settings-remove-row")).toBeNull();
      expect(container.textContent).not.toContain("Remove");
      expect(container.textContent).not.toContain("Version");
      expect(mockGetAvailableChannels).not.toHaveBeenCalled();
    });
  });

  describe("unmount", () => {
    it("clears the container on unmount", async () => {
      section = new PluginSection(makePluginConfig());
      await section.mount(container);

      expect(container.children.length).toBeGreaterThan(0);

      section.unmount();

      expect(container.children.length).toBe(0);
    });

    it("is safe to call unmount without mounting first", () => {
      section = new PluginSection(makePluginConfig());
      expect(() => section.unmount()).not.toThrow();
    });
  });

  describe("connection row", () => {
    it("does NOT render a connection row when login_capable is false", async () => {
      section = new PluginSection(makePluginConfig({ login_capable: false }));
      await section.mount(container);
      expect(container.querySelector(".moss-settings-connection-row")).toBeNull();
    });

    // "renders a Connect button when login_capable and unbound" lived here; every
    // test in `connect button feedback` below mounts that exact state and asserts
    // the button exists before doing anything else, so it was pure duplication.

    // Instant-feedback rule:
    // connect_account runs a plugin init + login hook + remote browser open, so
    // the button must change in the click's own frame, say so when it fails, and
    // refuse a second concurrent connect.
    describe("connect button feedback", () => {
      /** Mount matters with no bound user and return its connect button. */
      async function mountConnect(): Promise<HTMLButtonElement> {
        section = new PluginSection(
          makePluginConfig({ plugin_id: "matters", login_capable: true })
        );
        mockGetPluginState.mockResolvedValue({
          status: "ok",
          data: { config: JSON.stringify({}) }, // no boundUserName
        });
        await section.mount(container);
        const button = container.querySelector<HTMLButtonElement>(
          ".moss-settings-connection-row button"
        );
        expect(button).not.toBeNull();
        return button!;
      }

      /** Drain the helper's promise chain (fake timers are on: microtasks only). */
      async function flush(): Promise<void> {
        for (let i = 0; i < 20; i++) await Promise.resolve();
      }

      it("marks the button busy before the connect resolves, and connects", async () => {
        let release!: () => void;
        mockConnectAccount.mockImplementation(
          () => new Promise((r) => { release = () => r({ status: "ok", data: null }); })
        );
        const button = await mountConnect();
        const idleLabel = button.textContent;

        button.click();

        // Same frame as the click — nothing awaited yet.
        expect(button.getAttribute("aria-busy")).toBe("true");
        expect(button.textContent).not.toBe(idleLabel);

        await flush();
        expect(mockClearLoginDismissed).toHaveBeenCalledWith("matters");
        expect(mockConnectAccount).toHaveBeenCalledWith("matters", {});

        release();
        await flush();
        expect(button.textContent).toBe(idleLabel);
        expect(button.getAttribute("aria-busy")).toBeNull();
      });

      it("tells the user when connecting fails, and a retry still works", async () => {
        mockConnectAccount.mockRejectedValueOnce(new Error("Hook 'test::login' timed out - no progress for 60 seconds"));
        const button = await mountConnect();
        button.click();
        await flush();

        expect(showToastMock).not.toHaveBeenCalled();
        expect(container.querySelector('[data-slot="plugin-login-error"]')?.textContent).toBe("Couldn't sign in to Test Plugin");
        expect(button.textContent).toBe("Try again");
        expect(button.getAttribute("aria-disabled")).toBeNull();

        mockConnectAccount.mockResolvedValue({ status: "ok", data: null });
        button.click();
        await flush();
        expect(mockConnectAccount).toHaveBeenCalledTimes(2);
      });

      it("surfaces an error-shaped connect result, not just a rejection", async () => {
        mockConnectAccount.mockResolvedValue({ status: "error", error: { kind: "said", message: "no network" } });
        const button = await mountConnect();

        button.click();
        await flush();

        expect(showToastMock).not.toHaveBeenCalled();
        expect(button.textContent).toBe("Try again");
        expect(container.querySelector('[data-slot="plugin-login-error"]')?.textContent).toBe("no network");
      });
    });
  });

  describe("matters", () => {
    it("shows no import status and no image list: the folder is never filled from Matters", async () => {
      mockReadPluginFile.mockResolvedValue({
        status: "ok",
        data: JSON.stringify([{ url: "https://assets.matters.news/embed/dead.jpg", filePaths: ["posts/a.md"], failedAt: "2026-06-24T00:00:00.000Z" }]),
      });
      section = new PluginSection(makePluginConfig({
        plugin_id: "matters",
        config_values: { lastSyncedAt: "2026-06-24T00:00:00.000Z" },
      }));
      await section.mount(container);

      expect(container.querySelector(".moss-services-row__sync")).toBeNull();
      expect(container.textContent).not.toContain("dead.jpg");
      expect(mockReadPluginFile).not.toHaveBeenCalled();
    });
  });
});
