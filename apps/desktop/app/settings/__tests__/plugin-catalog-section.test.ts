/**
 * Unit tests for PluginCatalogSection
 *
 * Tests mounting, grid rendering, install/uninstall actions,
 * event emission, loading/error states, and unmount cleanup.
 *
 * The section now renders a unified list of channels (built-in + plugins)
 * using getAvailableChannels and getChannelIcon.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const {
  mockGetAvailableChannels,
  mockGetChannelIcon,
  mockInstallPlugin,
  mockUninstallPlugin,
  mockSetFolderTrust,
  mockGetFolderTrust,
  mockInstallBuiltinChannel,
  mockUninstallBuiltinChannel,
  mockInstallChannelStack,
  mockSetDeployTarget,
  mockGetAppConfig,
  mockOpenAppSettings,
} = vi.hoisted(() => ({
  mockSetDeployTarget: vi.fn(),
  mockGetAppConfig: vi.fn(async (): Promise<unknown> => ({ status: "error", error: "not read here" })),
  mockOpenAppSettings: vi.fn(),
  mockGetAvailableChannels: vi.fn(),
  mockGetChannelIcon: vi.fn(),
  mockInstallPlugin: vi.fn(),
  mockUninstallPlugin: vi.fn(),
  mockSetFolderTrust: vi.fn(),
  mockGetFolderTrust: vi.fn(),
  mockInstallBuiltinChannel: vi.fn(),
  mockUninstallBuiltinChannel: vi.fn(),
  mockInstallChannelStack: vi.fn(),
}));

vi.mock("../../bindings", () => ({
  commands: {
    // Cloned: the section writes `installed` into the rows it is handed.
    getAvailableChannels: async () => structuredClone(await mockGetAvailableChannels()),
    getChannelIcon: mockGetChannelIcon,
    installPlugin: mockInstallPlugin,
    uninstallPlugin: mockUninstallPlugin,
    setFolderTrust: mockSetFolderTrust,
    getFolderTrust: mockGetFolderTrust,
    installBuiltinChannel: mockInstallBuiltinChannel,
    uninstallBuiltinChannel: mockUninstallBuiltinChannel,
    installChannelStack: mockInstallChannelStack,
    onionpressStackStatus: vi.fn(),
    setDeployTarget: mockSetDeployTarget,
    getAppConfig: mockGetAppConfig,
    openAppSettings: mockOpenAppSettings,
  },
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: {
    emit: vi.fn(),
    on: vi.fn(() => vi.fn()),
  },
  Events: {
    PLUGIN_INSTALLED: "plugin:installed",
    PLUGIN_UNINSTALLED: "plugin:uninstalled",
    CHANNEL_INSTALL_CHANGED: "channel:install-changed",
  },
}));

import { PluginCatalogSection } from "../sections/plugin-catalog";
import { rowName } from "../sections/plugin-catalog/labels";
import type { AvailablePlugin } from "../../bindings";
import { channel } from "../sections/__tests__/fixtures/channel";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";

/** Answer the "Remove …?" question a press on an installed tile asks. */
async function answerRemove(action: "confirm" | "cancel"): Promise<void> {
  await vi.waitFor(() => expect(document.querySelector(".moss-modal-title")?.textContent).toMatch(/^channels\.remove_confirm|^Remove /));
  document.querySelector<HTMLButtonElement>(`.moss-modal-actions [data-action="${action}"]`)!.click();
}
import { askAtOpen, initFolderTrust, resetFolderTrust } from "../../workflows/folder-trust/folder-trust";

// Once for the file: each call adds a chip listener and a locale subscription.
initFolderTrust(() => "/Users/a/Sites/Notes");

/**
 * The install affordance is two SVG strokes — see `install-ring.ts`. Reading
 * them is how a test tells the poses apart, because that is all that differs:
 * a minus is a plus with stroke B collapsed to an empty `d`, and a ring is the
 * same two strokes with curvature.
 */
function strokesOf(tile: HTMLElement): [string, string] {
  const mk = tile.querySelectorAll(".install-ring__mk");
  return [mk[0]?.getAttribute("d") ?? "", mk[1]?.getAttribute("d") ?? ""];
}
/** An `A` command means the stroke is bent; a bare `L` means it is a bar. */
const isArc = (d: string) => d.includes("A");

const MOCK_CHANNELS = [
  {
    id: "email",
    name: "Email Newsletter",
    description: "Send articles to email subscribers",
    icon_url: null,
    capabilities: ["syndicate"],
    contributions: ["channel"],
    installed: true,
    source: "builtin" as const,
  },
  {
    id: "matters",
    name: "Matters",
    description: "Publish to Matters.town",
    icon_url: null,
    capabilities: ["syndicate"],
    contributions: ["channel"],
    installed: false,
    source: "plugin" as const,
  },
];

describe("rowName", () => {
  const row = (over: Partial<AvailablePlugin>): AvailablePlugin =>
    channel({ id: "x", capabilities: [], installed: false, ...over });

  it("uses the registry display name for a plugin moss does not ship", () => {
    expect(rowName(row({ id: "stranger", display_name: "Stranger Publishing" })))
      .toBe("Stranger Publishing");
  });

  it("still warns and Title-Cases when a SHIPPED channel loses its key", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      // The fallback case. It needs a row whose Rust-sent `name` differed
      // from the Title-Cased id, to catch a fallback that rendered whatever
      // Rust said; the row carries no Rust-authored name any more, so the only
      // thing left to assert is that a shipped id with no key warns rather
      // than resolving silently. Rust sends no `display_name` for one it ships.
      expect(rowName(row({ id: "newthing" })))
        .toBe("Newthing");
      expect(warn).toHaveBeenCalledWith(expect.stringContaining("channels.name.newthing"));
    } finally {
      warn.mockRestore();
    }
  });
});

/** A press on an added tile opens its line; Remove there starts the removal. */
function pressRemoveOnLine(tile: HTMLElement): void {
  tile.click();
  document.querySelector<HTMLButtonElement>(`#moss-plugin-line-${tile.dataset.pluginId} .moss-link--subtle`)!.click();
}

describe("PluginCatalogSection", () => {
  let container: HTMLElement;
  let section: PluginCatalogSection;

  beforeEach(() => {
    document.body.innerHTML = "";
    container = document.createElement("div");
    document.body.appendChild(container);
    vi.clearAllMocks();
    // jsdom draws nothing, so it has no scroll.
    Element.prototype.scrollIntoView = vi.fn();

    // The InstallRing reads prefers-reduced-motion at CALL time and, when it
    // is set, draws each end pose directly and skips the legibility floor. So
    // stubbing it here is not "disabling the animation for the tests" — it is
    // exercising the reduced-motion path, which is the one whose OUTPUT these
    // assertions are about. The tween itself belongs to a render gate.
    vi.stubGlobal("matchMedia", (q: string) => ({
      matches: q.includes("prefers-reduced-motion"),
      media: q, onchange: null,
      addListener() {}, removeListener() {},
      addEventListener() {}, removeEventListener() {}, dispatchEvent: () => false,
    }));

    // Defaults
    mockGetAvailableChannels.mockResolvedValue({
      status: "ok",
      data: MOCK_CHANNELS,
    });
    mockGetChannelIcon.mockResolvedValue({
      status: "ok",
      data: '<svg><circle/></svg>',
    });
    mockInstallPlugin.mockResolvedValue({ status: "ok", data: null });
    mockUninstallPlugin.mockResolvedValue({ status: "ok", data: null });
    mockSetFolderTrust.mockResolvedValue({ status: "ok", data: null });
    mockGetFolderTrust.mockResolvedValue({ status: "ok", data: { answer: true, plugins: [] } });
    mockInstallBuiltinChannel.mockResolvedValue({ status: "ok", data: null });
    mockUninstallBuiltinChannel.mockResolvedValue({ status: "ok", data: null });
  });

  afterEach(() => {
    section?.unmount();
    document.body.innerHTML = "";
  });

  describe("id", () => {
    it("has id 'plugin-catalog'", () => {
      section = new PluginCatalogSection();
      expect(section.id).toBe("plugin-catalog");
    });
  });

  describe("mount", () => {
    it("does not render a page title header (page titles removed)", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      // No section title — the tab label serves as the title
      const title = container.querySelector(".moss-section__title");
      expect(title).toBeNull();
    });

    it("calls getAvailableChannels during mount", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      expect(mockGetAvailableChannels).toHaveBeenCalledOnce();
    });

    it("renders one row per channel, the added ones in a list of their own", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      const lists = [...container.querySelectorAll(".moss-plugin-catalog-list")];
      expect(lists.map((list) => list.querySelectorAll(".moss-plugin-catalog-item").length)).toEqual([1, 1]);
    });

    it("with Preview features off, says where the other channels are and opens App Settings", async () => {
      // Every registry plugin is a preview, so with the switch off the list is Email alone.
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: MOCK_CHANNELS.filter((c) => c.id === "email") });
      mockGetAppConfig.mockResolvedValue({ status: "ok", data: { experimental: { preview_features: false } } });
      section = new PluginCatalogSection();
      await section.mount(container);

      const hint = container.querySelector<HTMLElement>(".moss-plugin-catalog-preview-hint")!;
      expect(hint.hidden).toBe(false);
      expect(hint.textContent).toContain("Turn on Preview features to see more channels.");
      hint.querySelector("button")!.click();
      expect(mockOpenAppSettings).toHaveBeenCalledOnce();
    });

    it("with Preview features on, shows no hint", async () => {
      mockGetAppConfig.mockResolvedValue({ status: "ok", data: { experimental: { preview_features: true } } });
      section = new PluginCatalogSection();
      await section.mount(container);

      expect(container.querySelector<HTMLElement>(".moss-plugin-catalog-preview-hint")!.hidden).toBe(true);
    });

    it("a first open says it is loading for as long as the roster takes", async () => {
      // The roster can wait on one index fetch a run, up to its timeouts.
      mockGetAvailableChannels.mockReturnValue(new Promise(() => {}));
      section = new PluginCatalogSection();
      void section.mount(container);
      await vi.waitFor(() => {
        expect(container.textContent).toContain("Loading");
      });
      expect(container.querySelector(".moss-plugin-catalog-list")).toBeNull();
    });

    it("a reopen paints the held roster instead of blanking to 'Loading channels…'", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);
      section.unmount();
      document.body.appendChild(container);

      // Second mount: the fetch hangs, and the grid must be up anyway.
      mockGetAvailableChannels.mockReturnValue(new Promise(() => {}));
      const mounting = section.mount(container);
      await Promise.resolve();
      await vi.waitFor(() => {
        expect(container.querySelector(".moss-plugin-catalog-list")).not.toBeNull();
      });
      expect(container.textContent).not.toContain("Loading");
      void mounting; // never settles by design — the fetch is pending forever
    });

    it("loads icons for all channels via getChannelIcon", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      expect(mockGetChannelIcon).toHaveBeenCalledWith("email");
      expect(mockGetChannelIcon).toHaveBeenCalledWith("matters");
    });

    // The install affordance is an InstallRing around the whole tile, not a
    // corner badge. Its rest poses differ by ONE thing: the minus is the plus
    // with stroke B collapsed to zero length (an empty `d`), which is the
    // property the whole morph is built on.
    it("an installed channel rests as a minus: stroke B is collapsed, not hidden", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      const tile = container.querySelector('[data-plugin-id="email"]') as HTMLElement;
      const [track, arc] = strokesOf(tile);
      expect(track).not.toBe("");
      expect(arc).toBe("");
      expect(tile.querySelector(".channel-icon-badge")).toBeNull();
    });

    it("an available channel rests as a plus: both strokes drawn", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      const [track, arc] = strokesOf(container.querySelector('[data-plugin-id="matters"]') as HTMLElement);
      expect(track).not.toBe("");
      expect(arc).not.toBe("");
    });

    it("shows error message when getAvailableChannels fails", async () => {
      mockGetAvailableChannels.mockResolvedValue({
        status: "error",
        error: "Network error",
      });

      section = new PluginCatalogSection();
      await section.mount(container);

      const errorEl = container.querySelector(".moss-state--error");
      expect(errorEl).not.toBeNull();
      expect(errorEl!.textContent).toContain("Network error");
    });

    it("Add a host names hosts in the empty message and preview hint", async () => {
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [] });
      mockGetAppConfig.mockResolvedValue({ status: "ok", data: { experimental: { preview_features: false } } });
      section = new PluginCatalogSection();
      section.show("hosts", { adoptHosts: true });
      await section.mount(container);

      const title = () => container.querySelector(".moss-state--empty .moss-state__title")?.textContent;
      expect(title()).toBe("No hosts available");
      const hint = container.querySelector<HTMLElement>(".moss-plugin-catalog-preview-hint")!;
      expect(hint.hidden).toBe(false);
      expect(hint.textContent).toContain("Turn on Preview features to see more hosts.");
      hint.querySelector("button")!.click();
      expect(mockOpenAppSettings).toHaveBeenCalledOnce();

      section.show("channels");
      expect(title()).toBe("No channels available");
      expect(hint.textContent).toContain("Turn on Preview features to see more channels.");
    });

    it("shows empty message when no channels available", async () => {
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [],
      });

      section = new PluginCatalogSection();
      await section.mount(container);

      const emptyEl = container.querySelector(".moss-state--empty");
      expect(emptyEl).not.toBeNull();
      expect(emptyEl!.textContent).toContain("No channels available");
    });
  });

  describe("install action", () => {
    it("calls installPlugin when clicking an available plugin channel", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      // Click the "matters" channel (plugin, not installed)
      const icons = container.querySelectorAll(".moss-plugin-catalog-item");
      const mattersIcon = Array.from(icons).find(
        (el) => (el as HTMLElement).dataset.pluginId === "matters"
      ) as HTMLElement;

      mattersIcon.click();
      await vi.waitFor(() => {
        expect(mockInstallPlugin).toHaveBeenCalledWith("matters");
      });
    });

    it("calls installBuiltinChannel when clicking an available built-in channel", async () => {
      // Email is not installed in this test scenario
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [
          { ...MOCK_CHANNELS[0], installed: false },
          MOCK_CHANNELS[1],
        ],
      });

      section = new PluginCatalogSection();
      await section.mount(container);

      const icons = container.querySelectorAll(".moss-plugin-catalog-item");
      const emailIcon = Array.from(icons).find(
        (el) => (el as HTMLElement).dataset.pluginId === "email"
      ) as HTMLElement;

      emailIcon.click();
      await vi.waitFor(() => {
        expect(mockInstallBuiltinChannel).toHaveBeenCalledWith("email");
      });
    });

    it("emits PLUGIN_INSTALLED after successful install", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      const icons = container.querySelectorAll(".moss-plugin-catalog-item");
      const mattersIcon = Array.from(icons).find(
        (el) => (el as HTMLElement).dataset.pluginId === "matters"
      ) as HTMLElement;

      mattersIcon.click();
      await vi.waitFor(() => {
        expect(eventBus.emit).toHaveBeenCalledWith(Events.PLUGIN_INSTALLED, {
          pluginId: "matters",
        });
      });
    });

    it("an install changes only its own row: every row stays the node it was", async () => {
      // A registry plugin in a trusted folder: the install also adds it to the folder's trust list.
      const fromRegistry = MOCK_CHANNELS.map((c) => (c.id === "matters" ? { ...c, origin: "registry" as const } : c));
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: fromRegistry });
      mockInstallPlugin.mockImplementation(async () => {
        mockGetAvailableChannels.mockResolvedValue({
          status: "ok",
          data: fromRegistry.map((c) => (c.id === "matters" ? { ...c, installed: true } : c)),
        });
        mockGetFolderTrust.mockResolvedValue({
          status: "ok",
          data: { answer: true, plugins: [{ id: "matters", display_name: "Matters", deploys: false, waiting: false }] },
        });
        return { status: "ok", data: null };
      });
      section = new PluginCatalogSection();
      await section.mount(container);

      const before = [...container.querySelectorAll<HTMLElement>(".moss-plugin-catalog-item")];
      const matters = before.find((el) => el.dataset.pluginId === "matters")!;
      const after = matters.getAttribute("aria-label")!.startsWith("Add") ? /^Remove/ : /^Add/;
      matters.focus();
      matters.click();
      expect(matters.getAttribute("aria-busy")).toBe("true");
      await vi.waitFor(() => {
        expect(matters.hasAttribute("aria-busy")).toBe(false);
        expect(matters.getAttribute("aria-label")).toMatch(after);
      }, { timeout: 4000 });

      // A redraw would hand back new nodes and drop focus, hover and a screen
      // reader's place even where every box lands where it was.
      expect([...container.querySelectorAll(".moss-plugin-catalog-item")]).toEqual(before);
      expect(document.activeElement).toBe(matters);
    });
  });

  it("a folder's first install shows the trust row and keeps every row the node it was", async () => {
    // A folder never asked takes its first install from the registry as its answer.
    const fromRegistry = MOCK_CHANNELS.map((c) => (c.id === "matters" ? { ...c, origin: "registry" as const } : c));
    mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: fromRegistry });
    mockGetFolderTrust.mockResolvedValue({ status: "ok", data: { answer: null, plugins: [] } });
    mockInstallPlugin.mockImplementation(async () => {
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: fromRegistry.map((c) => (c.id === "matters" ? { ...c, installed: true } : c)),
      });
      mockGetFolderTrust.mockResolvedValue({
        status: "ok",
        data: { answer: true, plugins: [{ id: "matters", display_name: "Matters", deploys: false, waiting: false }] },
      });
      return { status: "ok", data: null };
    });
    resetFolderTrust();
    section = new PluginCatalogSection();
    await section.mount(container);
    expect(container.querySelector(".moss-folder-trust-row")).toBeNull();

    const before = [...container.querySelectorAll<HTMLElement>(".moss-plugin-catalog-item")];
    before.find((el) => el.dataset.pluginId === "matters")!.click();
    await vi.waitFor(() => expect(container.querySelector(".moss-folder-trust-row")?.textContent).toMatch(/^Trusted/), { timeout: 4000 });
    expect([...container.querySelectorAll(".moss-plugin-catalog-item")]).toEqual(before);
  });

  describe("uninstall action", () => {
    it("removing a withdrawn plugin leaves its row with no control, since there is nothing to add", async () => {
      const withdrawn = { kind: "revoked", reason: "withdrawn" } as const;
      let roster = [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], installed: true, refusal: withdrawn }];
      mockGetAvailableChannels.mockImplementation(async () => ({ status: "ok", data: roster }));
      section = new PluginCatalogSection();
      await section.mount(container);

      const matters = container.querySelector<HTMLElement>('[data-plugin-id="matters"]')!;
      expect(matters.querySelector(".install-ring")).not.toBeNull();

      roster = [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], installed: false, refusal: withdrawn }];
      pressRemoveOnLine(matters);
      await answerRemove("confirm");
      await vi.waitFor(() => {
        expect(matters.hasAttribute("aria-busy")).toBe(false);
        expect(matters.querySelector(".install-ring")).toBeNull();
      }, { timeout: 4000 });
    });

    it("a removal reads the roster again: the removed plugin's offered update goes with it", async () => {
      let roster = [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], installed: true, update_available: "2.0.0" }];
      mockGetAvailableChannels.mockImplementation(async () => ({ status: "ok", data: roster }));
      section = new PluginCatalogSection();
      await section.mount(container);

      const matters = container.querySelector<HTMLElement>('[data-plugin-id="matters"]')!;
      expect(matters.querySelector(".channel-icon-badge")).not.toBeNull();

      roster = [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], installed: false, update_available: undefined }];
      pressRemoveOnLine(matters);
      await answerRemove("confirm");
      await vi.waitFor(() => {
        expect(matters.hasAttribute("aria-busy")).toBe(false);
        expect(matters.querySelector(".channel-icon-badge")).toBeNull();
      }, { timeout: 4000 });
      expect(container.querySelector('[data-plugin-id="matters"]')).toBe(matters);
    });

    it("a press on an installed tile opens its line and removes nothing; a second press closes it", async () => {
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [{ ...MOCK_CHANNELS[0], installed: false }, { ...MOCK_CHANNELS[1], installed: true }],
      });
      section = new PluginCatalogSection();
      await section.mount(container);

      const matters = container.querySelector<HTMLElement>('[data-plugin-id="matters"]')!;
      // Marked added, so it rests without the minus a press no longer means.
      expect(matters.hasAttribute("data-added")).toBe(true);
      expect(container.querySelector(`[data-plugin-id="${MOCK_CHANNELS[0].id}"]`)!.hasAttribute("data-added")).toBe(false);
      matters.click();
      const line = document.querySelector("#moss-plugin-line-matters");
      expect(line).not.toBeNull();
      expect(matters.getAttribute("aria-expanded")).toBe("true");
      expect(document.querySelector(".moss-modal.visible")).toBeNull();
      expect(mockUninstallPlugin).not.toHaveBeenCalled();

      matters.click();
      expect(document.querySelector("#moss-plugin-line-matters")).toBeNull();
      expect(matters.getAttribute("aria-expanded")).toBe("false");
    });

    it("a press on an installed channel asks first, and a no removes nothing", async () => {
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], installed: true }],
      });
      section = new PluginCatalogSection();
      await section.mount(container);

      const matters = container.querySelector<HTMLElement>('[data-plugin-id="matters"]')!;
      pressRemoveOnLine(matters);
      await answerRemove("cancel");
      await vi.waitFor(() => expect(matters.hasAttribute("aria-busy")).toBe(false));
      expect(mockUninstallPlugin).not.toHaveBeenCalled();
    });

    it("calls uninstallPlugin when clicking an installed plugin channel", async () => {
      // Use a plugin channel that is installed
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [
          MOCK_CHANNELS[0],
          { ...MOCK_CHANNELS[1], installed: true },
        ],
      });

      section = new PluginCatalogSection();
      await section.mount(container);

      const icons = container.querySelectorAll(".moss-plugin-catalog-item");
      const mattersIcon = Array.from(icons).find(
        (el) => (el as HTMLElement).dataset.pluginId === "matters"
      ) as HTMLElement;

      mattersIcon.click();
      expect(mockUninstallPlugin).not.toHaveBeenCalled();
      document.querySelector<HTMLButtonElement>("#moss-plugin-line-matters .moss-link--subtle")!.click();
      expect(mockUninstallPlugin).not.toHaveBeenCalled();
      await answerRemove("confirm");
      await vi.waitFor(() => {
        expect(mockUninstallPlugin).toHaveBeenCalledWith("matters");
      });
    });

    it("calls uninstallBuiltinChannel when removing a built-in channel", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      // Click the "email" channel (built-in, installed)
      const icons = container.querySelectorAll(".moss-plugin-catalog-item");
      const emailIcon = Array.from(icons).find(
        (el) => (el as HTMLElement).dataset.pluginId === "email"
      ) as HTMLElement;

      pressRemoveOnLine(emailIcon);
      await answerRemove("confirm");
      await vi.waitFor(() => {
        expect(mockUninstallBuiltinChannel).toHaveBeenCalledWith("email");
      });
    });

    it("emits CHANNEL_INSTALL_CHANGED after successful uninstall", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      const icons = container.querySelectorAll(".moss-plugin-catalog-item");
      const emailIcon = Array.from(icons).find(
        (el) => (el as HTMLElement).dataset.pluginId === "email"
      ) as HTMLElement;

      pressRemoveOnLine(emailIcon);
      await answerRemove("confirm");
      await vi.waitFor(() => {
        expect(eventBus.emit).toHaveBeenCalledWith(Events.CHANNEL_INSTALL_CHANGED, {
          channelId: "email",
          installed: false,
        });
      });
    });
  });

  describe("a folder not trusted", () => {
    const tile = (id: string) =>
      Array.from(container.querySelectorAll(".moss-plugin-catalog-item")).find(
        (el) => (el as HTMLElement).dataset.pluginId === id,
      ) as HTMLElement;
    const press = (action: "confirm" | "cancel") =>
      document.querySelector<HTMLButtonElement>(`.moss-modal-actions [data-action="${action}"]`)!.click();

    afterEach(() => {
      resetFolderTrust();
      // A modal fades out after its answer; the next test must not read it.
      document.querySelectorAll(".moss-modal").forEach((m) => m.remove());
    });

    // An installed tile's click removes the plugin everywhere else; here it
    // would remove the plugin the user was about to trust.
    it("asks to trust the folder, rather than removing, an installed plugin that waits for it", async () => {
      askAtOpen({ answer: false, plugins: [{ id: "matters", display_name: "Matters", deploys: false, waiting: true }] });
      mockSetFolderTrust.mockResolvedValue({ status: "ok", data: null });
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], installed: true, refusal: { kind: "untrusted" } }],
      });
      section = new PluginCatalogSection();
      await section.mount(container);

      const matters = tile("matters");
      expect(matters.getAttribute("aria-label")).toContain("Off until you trust this folder");
      // No install ring: its resting minus shares the badge's corner, and it
      // would claim this click removes the plugin.
      expect(matters.querySelector(".install-ring")).toBeNull();
      expect(matters.querySelector(".channel-icon-badge--dot")).not.toBeNull();

      matters.click();
      await vi.waitFor(() => expect(document.querySelector(".moss-modal-title")?.textContent).toMatch(/^Trust /));
      press("confirm");
      await vi.waitFor(() => expect(mockSetFolderTrust).toHaveBeenCalledWith(true));
      expect(mockUninstallPlugin).not.toHaveBeenCalled();
      expect(mockInstallPlugin).not.toHaveBeenCalled();
    });

    it("asks before installing a registry plugin into a folder answered no, and a no cancels the install", async () => {
      const no = { answer: false, plugins: [{ id: "host", display_name: "Host", deploys: true, waiting: true }] };
      askAtOpen(no);
      mockGetFolderTrust.mockResolvedValue({ status: "ok", data: no });
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], origin: "registry" }],
      });
      section = new PluginCatalogSection();
      await section.mount(container);
      expect(container.querySelector(".moss-folder-trust-row")?.textContent).toBe("Not trusted · Trust");

      tile("matters").click();
      await vi.waitFor(() =>
        expect(document.querySelector(".moss-modal-body")?.textContent).toBe(
          "Its plugins run code on this computer: Host and Matters.",
        ),
      );
      press("cancel");
      await new Promise((r) => setTimeout(r, 0));
      expect(mockInstallPlugin).not.toHaveBeenCalled();
    });

    it("asks before an install when a plugin reached the folder after it opened", async () => {
      askAtOpen({ answer: null, plugins: [] });
      mockGetFolderTrust.mockResolvedValue({
        status: "ok",
        data: { answer: null, plugins: [{ id: "host", display_name: "Host", deploys: true, waiting: true }] },
      });
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], origin: "registry" }],
      });
      section = new PluginCatalogSection();
      await section.mount(container);

      tile("matters").click();
      await vi.waitFor(() => expect(document.querySelector(".moss-modal-title")?.textContent).toMatch(/^Trust /));
      press("cancel");
      await new Promise((r) => setTimeout(r, 0));
      expect(mockInstallPlugin).not.toHaveBeenCalled();
    });

    it("shows the folder's answer once the first install records it", async () => {
      askAtOpen({ answer: null, plugins: [] });
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [MOCK_CHANNELS[0], { ...MOCK_CHANNELS[1], origin: "registry" }],
      });
      section = new PluginCatalogSection();
      await section.mount(container);
      expect(container.querySelector(".moss-folder-trust-row")).toBeNull();

      mockGetFolderTrust.mockResolvedValue({ status: "ok", data: { answer: null, plugins: [] } });
      mockInstallPlugin.mockImplementation(async () => {
        mockGetFolderTrust.mockResolvedValue({
          status: "ok",
          data: { answer: true, plugins: [{ id: "matters", display_name: "Matters", deploys: false, waiting: false }] },
        });
        return { status: "ok", data: null };
      });
      tile("matters").click();
      await vi.waitFor(() =>
        expect(container.querySelector(".moss-folder-trust-row")?.textContent).toBe("Trusted · Stop trusting"),
      );
      expect(document.querySelector(".moss-modal-title")).toBeNull();
    });

    it("adds a built-in channel without asking, since moss ships it", async () => {
      askAtOpen({ answer: false, plugins: [{ id: "host", display_name: "Host", deploys: true, waiting: true }] });
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [{ ...MOCK_CHANNELS[0], installed: false }, MOCK_CHANNELS[1]],
      });
      section = new PluginCatalogSection();
      await section.mount(container);

      tile("email").click();
      await vi.waitFor(() => expect(mockInstallBuiltinChannel).toHaveBeenCalled());
      expect(document.querySelector(".moss-modal-title")).toBeNull();
    });
  });

  describe("unavailable on this computer", () => {
    it("names the plugin and the computers it runs on, and a click installs nothing", async () => {
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [
          MOCK_CHANNELS[0],
          {
            ...MOCK_CHANNELS[1],
            display_name: "PDF OCR",
            refusal: { kind: "unavailable", platforms: ["darwin-arm64"] },
          },
        ],
      });

      section = new PluginCatalogSection();
      await section.mount(container);

      const icon = Array.from(container.querySelectorAll(".moss-plugin-catalog-item")).find(
        (el) => (el as HTMLElement).dataset.pluginId === "matters"
      ) as HTMLElement;
      expect(icon.getAttribute("aria-label")).toBe(
        "Not available on this computer: PDF OCR runs on Apple silicon Macs only."
      );
      expect(icon.querySelector(".channel-icon-badge--dot")).not.toBeNull();

      icon.click();
      await Promise.resolve();
      expect(mockInstallPlugin).not.toHaveBeenCalled();
      expect(mockSetFolderTrust).not.toHaveBeenCalled();
    });
  });

  describe("what the page shows", () => {
    // A row as Rust sends it: filed by `contributions`, granted the hooks
    // those contributions grant.
    const GRANTS: Record<string, string> = { channel: "syndicate", deploy_target: "deploy", processor: "process" };
    const row = (id: string, contributions: string[], installed = false) => ({
      id,
      name: id,
      description: "",
      icon_url: null,
      capabilities: contributions.flatMap((c) => GRANTS[c] ?? []),
      contributions,
      installed,
      source: "plugin" as const,
    });
    const ROSTER = [
      row("matters", ["channel", "jobs", "processor"]),
      MOCK_CHANNELS[0],
      row("github", ["deploy_target"]),
      row("pdf-ocr", ["derivations"]),
    ];
    const tiles = () =>
      [...container.querySelectorAll<HTMLElement>(".moss-plugin-catalog-item:not([hidden])")].map((t) => t.dataset.pluginId);
    const segments = () => [...container.querySelectorAll<HTMLElement>(".moss-plugin-catalog-view")];
    const segment = (label: string) => segments().find((s) => s.textContent?.startsWith(label)) ?? null;
    const selected = () =>
      container.querySelector<HTMLElement>('.moss-plugin-catalog-view[aria-selected="true"]')?.textContent;

    beforeEach(() => {
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: ROSTER });
    });

    it("rests on every plugin, with a filter for each kind", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      expect([...tiles()].sort()).toEqual(["email", "github", "matters", "pdf-ocr"]);
      expect(segments().map((s) => s.textContent)).toEqual(["All", "Channels", "Hosts", "Tools"]);
      expect(selected()).toBe("All");
      expect(container.querySelector('[role="tablist"]')?.getAttribute("aria-label")).toBe("Plugins");
    });

    it.each([
      ["Channels", ["email", "matters"]],
      ["Hosts", ["github"]],
      ["Tools", ["pdf-ocr"]],
    ])("the %s segment shows its kind alone", async (label, ids) => {
      section = new PluginCatalogSection();
      await section.mount(container);

      segment(label)!.click();
      await vi.waitFor(() => expect([...tiles()].sort()).toEqual(ids));
      expect(selected()).toBe(label);
    });

    it.each([
      ["a channel that runs its own process hook", ["channel", "jobs", "processor"], ["Channels"]],
      ["a plugin that only derives pages", ["derivations"], ["Tools"]],
      ["a plugin that only processes the build", ["processor"], ["Tools"]],
      ["a channel and a host", ["channel", "deploy_target"], ["Channels", "Hosts"]],
      ["a host that brings its own stack", ["deploy_target", "stack"], ["Hosts"]],
      ["a plugin whose contributions name no segment", ["frontmatter", "made_up"], []],
      ["a name this moss does not know, alone", ["made_up"], []],
      ["a channel beside a name this moss does not know", ["channel", "made_up"], ["Channels"]],
    ])("%s is under All and its contributions' segments", async (_, contributions, labels) => {
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [row("subject", contributions)] });
      section = new PluginCatalogSection();
      await section.mount(container);

      for (const label of ["Channels", "Hosts", "Tools"]) {
        section.show(label.toLowerCase() as "channels" | "hosts" | "tools");
        // Drawn: its tabs come before its rows, so wait for the rows or the
        // empty message.
        await vi.waitFor(() => {
          expect(selected()).toBe(label);
          expect(tiles().length > 0 || container.querySelector(".moss-state--empty")).toBeTruthy();
        });
        expect(tiles(), label).toEqual(labels.includes(label) ? ["subject"] : []);
      }
      section.show("all");
      await vi.waitFor(() => expect(tiles()).toEqual(["subject"]));
    });

    it("offers no segment that would show nothing", async () => {
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: ROSTER.slice(0, 2) });
      section = new PluginCatalogSection();
      await section.mount(container);

      expect(segments().map((s) => s.textContent)).toEqual(["All", "Channels"]);
    });

    it("arrow keys, Home and End move the selection and focus at once, never through <body>", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);
      segment("All")!.focus();

      const press = (key: string) => {
        document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
        return document.activeElement?.textContent;
      };
      expect([press("ArrowRight"), press("ArrowRight"), press("End"), press("ArrowRight"), press("ArrowLeft"), press("Home")])
        .toEqual(["Channels", "Hosts", "Tools", "All", "Tools", "All"]);
      expect(selected()).toBe("All");
      expect(segments().filter((s) => s.tabIndex === 0).map((s) => s.textContent)).toEqual(["All"]);
    });

    it("the panel is named by the selected tab, which controls it", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);
      segment("Hosts")!.click();

      const panel = container.querySelector<HTMLElement>('[role="tabpanel"]')!;
      expect(panel.getAttribute("aria-labelledby")).toBe(segment("Hosts")!.id);
      expect(segments().every((s) => s.getAttribute("aria-controls") === panel.id)).toBe(true);
      expect(panel.querySelector('.moss-plugin-catalog-item[data-plugin-id="github"]')).not.toBeNull();
    });

    it("a tile keeps its place while the page is open, so a second press never lands on another plugin", async () => {
      let roster = [
        row("matters", ["channel"], true),
        row("bluesky", ["channel"]),
        row("threads", ["channel"]),
        row("substack", ["channel"], true),
      ];
      mockGetAvailableChannels.mockImplementation(async () => ({ status: "ok", data: roster }));
      section = new PluginCatalogSection();
      await section.mount(container);
      expect(tiles()).toEqual(["matters", "substack", "bluesky", "threads"]);

      roster = roster.map((r) => (r.id === "bluesky" ? { ...r, installed: true } : r));
      container.querySelector<HTMLElement>('.moss-plugin-catalog-item[data-plugin-id="bluesky"]')!.click();
      await vi.waitFor(() => expect(strokesOf(container.querySelector('.moss-plugin-catalog-item[data-plugin-id="bluesky"]')!)[1]).toBe(""));
      expect(tiles()).toEqual(["matters", "substack", "bluesky", "threads"]);

      section.unmount();
      await section.mount(container);
      expect(tiles()).toEqual(["matters", "bluesky", "substack", "threads"]);
    });

    it("a view seen first does not put its rows ahead of the added ones in another", async () => {
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [
        row("pdf-ocr", ["derivations"], true),
        row("github", ["deploy_target"]),
      ] });
      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);
      expect(tiles()).toEqual(["github"]);

      section.show("all");
      await vi.waitFor(() => expect(tiles()).toEqual(["pdf-ocr", "github"]));
    });

    it("names every tile in words under its icon", async () => {
      section = new PluginCatalogSection();
      section.show("channels");
      await section.mount(container);

      const names = [...container.querySelectorAll(".moss-plugin-catalog-item:not([hidden])")].map(
        (row) => row.querySelector(".moss-plugin-catalog-name")?.textContent,
      );
      expect(names).toEqual(["Email Newsletter", "Matters"]);
    });

    it("a plugin the registry has not classified is under All, never among the channels", async () => {
      // An index cached before entries named their kinds: a real channel
      // arrives with no capabilities at all.
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: [MOCK_CHANNELS[0], row("bluesky", [])],
      });
      section = new PluginCatalogSection();
      await section.mount(container);

      expect([...tiles()].sort()).toEqual(["bluesky", "email"]);
      segment("Channels")!.click();
      await vi.waitFor(() => expect(tiles()).toEqual(["email"]));
    });

    describe("a segment's lamp", () => {
      const withdrawn = { ...row("pdf-ocr", ["derivations"], true), refusal: { kind: "revoked" as const, reason: "it leaks keys" } };
      const waiting = { ...row("pdf-ocr", ["derivations"], true), refusal: { kind: "untrusted" as const } };
      const offered = { ...row("github", ["deploy_target"], true), update_available: "2.0.0" };
      const lampOf = (el: HTMLElement | null) =>
        el?.querySelector(".moss-settings-tabs-dot")?.className.match(/--(\w+)/)?.[1] ?? "none";
      // What the view's own tiles carry: filled for a refusal, outlined for an offer.
      const tileMarks = () =>
        [...container.querySelectorAll(".moss-plugin-catalog-item .channel-icon-badge--attention")].map(
          (badge) => (badge.getAttribute("data-shape") === "dot" ? "attention" : "offer"),
        );

      it.each([
        ["a withdrawn plugin", [withdrawn, offered], "attention"],
        ["a plugin off until the folder is trusted", [waiting], "attention"],
        ["an offered update", [row("pdf-ocr", ["derivations"]), offered], "offer"],
        ["nothing to say", [row("pdf-ocr", ["derivations"]), row("github", ["deploy_target"])], "none"],
      ])("All, seen from Channels, wears what the rows off screen carry: %s", async (_case, others, lamp) => {
        mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [MOCK_CHANNELS[0], ...others] });
        section = new PluginCatalogSection();
        section.show("channels");
        await section.mount(container);

        expect(lampOf(segment("All"))).toBe(lamp);
        segment("All")!.click();
        await vi.waitFor(() => expect(tiles()).toHaveLength(others.length + 1));
        const strongest = tileMarks().includes("attention") ? "attention" : tileMarks()[0] ?? "none";
        expect(strongest).toBe(lamp);
      });

      it("no segment wears a lamp for rows already on screen", async () => {
        mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [MOCK_CHANNELS[0], withdrawn, offered] });
        section = new PluginCatalogSection();
        await section.mount(container);

        expect(segments().map(lampOf)).toEqual(["none", "none", "none", "none"]);
        segment("Hosts")!.click();
        await vi.waitFor(() => expect(selected()).toBe("Hosts"));
        expect(segments().map((s) => [s.textContent, lampOf(s)])).toEqual([
          ["All", "attention"], ["Channels", "none"], ["Hosts", "none"], ["Tools", "attention"],
        ]);
      });

      it("says in words what the lamp means: withdrawn and why, and the version offered", async () => {
        mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [MOCK_CHANNELS[0], withdrawn, offered] });
        section = new PluginCatalogSection();
        section.show("channels");
        await section.mount(container);

        const all = segment("All")!;
        expect(all.textContent).toBe("All");
        const name = document.getElementById(all.getAttribute("aria-describedby")!)!.textContent!;
        expect(name).toContain("withdrawn");
        expect(name).toContain("it leaks keys");
        expect(name).toContain("Update to 2.0.0");
      });
    });

    it("show('hosts') on a mounted page re-renders to hosts alone, its segment selected", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      section.show("hosts");
      await vi.waitFor(() => expect(tiles()).toEqual(["github"]));
      expect(selected()).toBe("Hosts");
    });

    it("the view survives an install", async () => {
      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);

      const github = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      github.click();

      await vi.waitFor(() => expect(github.getAttribute("aria-label")).toMatch(/remove/i), { timeout: 4000 });
      expect(tiles()).toEqual(["github"]);
    });

    it("a segment chosen while the first draw waits on icons is the one it lands on, drawn once", async () => {
      let releaseIcons: () => void = () => {};
      const gate = new Promise<void>((r) => {
        releaseIcons = r;
      });
      mockGetChannelIcon.mockImplementation(async () => {
        await gate;
        return { status: "ok", data: "<svg><circle/></svg>" };
      });

      section = new PluginCatalogSection();
      const mountP = section.mount(container);
      await vi.waitFor(() => expect(mockGetChannelIcon).toHaveBeenCalled());
      section.show("hosts");
      releaseIcons();
      await mountP;

      expect(container.querySelectorAll(".moss-plugin-catalog-views").length).toBe(1);
      expect(container.querySelectorAll('[role="tabpanel"]').length).toBe(1);
      expect(tiles()).toEqual(["github"]);
      expect(selected()).toBe("Hosts");
    });

    it("unmount returns the page to every plugin", async () => {
      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);
      section.unmount();

      await section.mount(container);

      expect(selected()).toBe("All");
      expect(tiles()).toHaveLength(4);
    });
  });

  describe("stack download surfaces (real adapter)", () => {
    const CHANNELS_WITH_GITHUB = [
      MOCK_CHANNELS[0],
      MOCK_CHANNELS[1],
      {
        id: "github",
        name: "GitHub Pages",
        description: "Deploy to GitHub Pages",
        icon_url: null,
        capabilities: ["deploy"],
        contributions: ["deploy_target"],
        installed: true,
        source: "plugin" as const,
      },
    ];

    beforeEach(async () => {
      const stack = await import("../sections/stack-download");
      stack._resetStackDownloadsForTest();
      mockInstallChannelStack.mockReset();
      mockGetAvailableChannels.mockResolvedValue({
        status: "ok",
        data: CHANNELS_WITH_GITHUB,
      });
    });

    afterEach(async () => {
      const stack = await import("../sections/stack-download");
      stack._resetStackDownloadsForTest();
    });

    it("a host chosen by Add a host is set when its stack settles, though a segment was chosen meanwhile", async () => {
      const stack = await import("../sections/stack-download");
      let finish: () => void = () => {};
      stack._setInstallerForTest(() => new Promise((resolve) => { finish = () => resolve({ status: "ok" }); }));
      mockInstallPlugin.mockResolvedValue({ status: "ok", data: null });
      mockSetDeployTarget.mockResolvedValue({ status: "ok", data: null });
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [{
        ...CHANNELS_WITH_GITHUB[1], id: "onionpress", name: "OnionPress", installed: false,
        requires_stack: true, contributions: ["deploy_target", "stack"],
      }] });

      section = new PluginCatalogSection();
      section.show("hosts", { adoptHosts: true });
      await section.mount(container);
      container.querySelector<HTMLElement>('[data-plugin-id="onionpress"]')!.click();
      await vi.waitFor(() => expect(stack.getStackDownload("onionpress")?.phase).toBe("downloading"));

      container.querySelector<HTMLElement>('.moss-plugin-catalog-view[data-view="all"]')!.click();
      expect(container.querySelector('.moss-plugin-catalog-view[aria-selected="true"]')?.textContent).toBe("All");
      finish();

      await vi.waitFor(() => expect(mockSetDeployTarget).toHaveBeenCalledWith("onionpress"));
      stack._setInstallerForTest(null);
    });

    it("a downloading tile wears the arc and a VISIBLE percent caption, even when installed", async () => {
      const stack = await import("../sections/stack-download");
      stack.applyDownloading("github", 42);

      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);

      const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      // The ring is the affordance AND the progress indicator — one element in
      // both roles, which is the whole point of the morph.
      await vi.waitFor(() => {
        // The number is visible AT REST, not only behind a hover.
        expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("42%");
      });
      const [bar, arc] = strokesOf(tile);
      expect(isArc(bar)).toBe(true);     // the shared bar is the track round the logo
      expect(isArc(arc)).toBe(true);     // stroke B is the arc that measures
      // "installing", not "downloading": the tile's 0-100% spans download +
      // mount + bring-up, and calling the whole thing a download misled
      // diagnosis when the failure was in a later stage.
      expect(tile.getAttribute("data-tooltip")).toContain("installing");
    });

    it("with no real number the arc still turns, and the caption declines to invent one", async () => {
      const stack = await import("../sections/stack-download");
      stack.applyDownloading("github", null);

      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);

      const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      await vi.waitFor(() => {
        expect(isArc(strokesOf(tile)[1])).toBe(true);
      });
      // No number yet → no caption to lie with. The verb lives in the tooltip.
      expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("");
      expect(tile.getAttribute("data-tooltip")).toContain("Adding");

      // First numeric tick: the SAME element picks up the number. There is no
      // second "determinate" widget to hand off to.
      const svg = tile.querySelector(".install-ring")!;
      stack.applyDownloading("github", 30);
      await vi.waitFor(() => {
        expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("30%");
      });
      expect(tile.querySelector(".install-ring")).toBe(svg);
    });

    it("progress ticks advance arc/caption/tooltip in place without re-fetching the roster", async () => {
      const stack = await import("../sections/stack-download");
      stack.applyDownloading("github", 20);

      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);
      const fetches = mockGetAvailableChannels.mock.calls.length;

      const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      await vi.waitFor(() => {
        expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("20%");
      });
      const arcEl = tile.querySelectorAll(".install-ring__mk")[1] as SVGPathElement;
      const at20 = arcEl.getAttribute("d");

      // A feed progress tick — the ring polls the store per frame, so nothing
      // has to be pushed at it and nothing re-fetches.
      stack.applyDownloading("github", 75);
      await vi.waitFor(() => {
        expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("75%");
      });

      expect(tile.querySelectorAll(".install-ring__mk")[1]).toBe(arcEl); // keep-the-node
      expect(arcEl.getAttribute("d")).not.toBe(at20);
      expect(tile.getAttribute("data-tooltip")).toContain("75%");
      expect(mockGetAvailableChannels.mock.calls.length).toBe(fetches);
    });

    it("a failure that happened earlier is still on the tile when the panel reopens, and the tile is the retry", async () => {
      const stack = await import("../sections/stack-download");
      stack.applyDownloading("github", 3);
      stack.applyFailed("github");
      // Retry re-invokes the injected installer; keep it pending so the sync
      // assert observes the immediate downloading state.
      const installer = vi.fn().mockReturnValue(new Promise(() => {}));
      stack._setInstallerForTest(installer);

      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);

      const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      // The ✗ is the ring's own fail pose — two straight strokes, error ink.
      const [a, b] = strokesOf(tile);
      expect(isArc(a)).toBe(false);
      expect(isArc(b)).toBe(false);
      expect(b).not.toBe("");
      expect((tile.querySelector(".install-ring") as SVGElement).dataset.tone).toBe("error");
      expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("Install failed");
      expect(tile.getAttribute("data-tooltip")).toContain("retry");

      tile.click();
      await vi.waitFor(() => {
        expect(installer).toHaveBeenCalledWith("github");
      });
      expect(mockUninstallPlugin).not.toHaveBeenCalled();
      expect(mockInstallPlugin).not.toHaveBeenCalled();
      expect(stack.getStackDownload("github")?.phase).toBe("downloading");
    });

    it("a download starting on a live tile opens the SAME element into the arc", async () => {
      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);

      const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      const svg = tile.querySelector(".install-ring")!;
      // Installed tile at rest: the minus, i.e. stroke B collapsed.
      expect(strokesOf(tile)[1]).toBe("");

      // The feed reports a download (e.g. a stack recovery). The affordance
      // must OPEN into the ring — same node, no removal, no second widget.
      const stack = await import("../sections/stack-download");
      stack.applyDownloading("github", 50);

      await vi.waitFor(() => {
        expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("50%");
      });
      expect(tile.querySelector(".install-ring")).toBe(svg);
      expect(isArc(strokesOf(tile)[1])).toBe(true);
    });

    it("a downloading tile ignores clicks even before the disarming re-render lands", async () => {
      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);

      // Download starts; the ring takes the tile immediately and the truthful
      // re-render is deferred — during that window the click closure is still
      // the one armed at render time, so the guard must live in the handler.
      const stack = await import("../sections/stack-download");
      stack.applyDownloading("github", 5);
      await vi.waitFor(() => {
        expect(isArc(strokesOf(container.querySelector('[data-plugin-id="github"]') as HTMLElement)[1])).toBe(true);
      });

      const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      tile.click();
      expect(mockUninstallPlugin).not.toHaveBeenCalled();
      expect(mockInstallPlugin).not.toHaveBeenCalled();
    });

    it("completion closes the ring and settles back to the minus on the same row", async () => {
      const stack = await import("../sections/stack-download");
      stack.applyDownloading("github", 50);

      section = new PluginCatalogSection();
      section.show("hosts");
      await section.mount(container);

      const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
      await vi.waitFor(() => {
        expect(tile.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("50%");
      });

      stack.applySucceeded("github");

      // ring → check → minus, all on the one element, and the row is not drawn again.
      await vi.waitFor(() => {
        const settled = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
        expect(settled).toBe(tile);
        expect(strokesOf(settled)[1]).toBe("");
        expect(settled.querySelector(".moss-plugin-catalog-pct")?.textContent).toBe("");
      }, { timeout: 3000 });
    });

    // A user watching a download hovers the tile and leaves the
    // pointer there — mouseover fires once, so this exercises the full
    // composition (catalog tile -> data-tooltip -> real portal tooltip)
    // rather than just the attribute, which is what let the regression ship.
    it("a hovered tile's VISIBLE tooltip tracks rising progress without the pointer re-entering", async () => {
      const { initTooltips, destroyTooltips } = await import("@symbiosis-lab/moss-ui/ui/components/tooltip");
      initTooltips();
      try {
        const stack = await import("../sections/stack-download");
        stack.applyDownloading("github", 10);

        section = new PluginCatalogSection();
      section.show("hosts");
        await section.mount(container);

        const tile = container.querySelector('[data-plugin-id="github"]') as HTMLElement;
        await vi.waitFor(() => {
          expect(tile.getAttribute("data-tooltip")).toContain("10%");
        });
        tile.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));

        const portal = document.querySelector(".moss-tooltip") as HTMLElement;
        expect(portal.textContent).toContain("10%");

        // Rapid-fire snapshots, as the real `detached-tasks` feed would send —
        // the pointer never leaves the tile between ticks.
        for (const pct of [45, 80, 99]) stack.applyDownloading("github", pct);

        await vi.waitFor(() => {
          expect(portal.textContent).toContain("99%");
        });
      } finally {
        destroyTooltips();
      }
    });
  });

  describe("unmount", () => {
    it("clears the container on unmount", async () => {
      section = new PluginCatalogSection();
      await section.mount(container);

      expect(container.children.length).toBeGreaterThan(0);

      section.unmount();

      expect(container.children.length).toBe(0);
    });

    it("closing mid-install leaves no live region saying it is still adding", async () => {
      let finish!: (v: unknown) => void;
      mockInstallPlugin.mockReturnValue(new Promise((r) => { finish = r; }));
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: MOCK_CHANNELS.map((c) => ({ ...c, installed: c.id === "matters" ? false : c.installed })) });
      section = new PluginCatalogSection();
      await section.mount(container);
      (container.querySelector('[data-plugin-id="matters"]') as HTMLElement).click();
      const live = () => document.querySelector('[role="status"]')?.textContent ?? null;
      await vi.waitFor(() => expect(live()).toBe("Adding Matters…"));
      section.unmount();
      finish({ status: "ok", data: null });
      section = new PluginCatalogSection();
      await section.mount(container);
      expect(live()).toBeNull();
    });

    it("says a removed channel was removed, not that it is ready", async () => {
      mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: MOCK_CHANNELS.map((c) => (c.id === "matters" ? { ...c, installed: true } : c)) });
      section = new PluginCatalogSection();
      await section.mount(container);
      pressRemoveOnLine(container.querySelector('[data-plugin-id="matters"]') as HTMLElement);
      await answerRemove("confirm");
      await vi.waitFor(() => expect(document.querySelector('[role="status"]')?.textContent).toBe("Matters removed"), { timeout: 5000 });
    });

    it("is safe to call unmount without mounting first", () => {
      section = new PluginCatalogSection();
      expect(() => section.unmount()).not.toThrow();
    });
  });
});
