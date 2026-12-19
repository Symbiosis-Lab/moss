/**
 * An added plugin's line in the catalog: where its version, what it runs and
 * Remove went when its page stopped drawing them.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const { mockGetAvailableChannels, mockUpdatePlugin } = vi.hoisted(() => ({
  mockGetAvailableChannels: vi.fn(),
  mockUpdatePlugin: vi.fn().mockResolvedValue({ status: "ok", data: "2.0.0" }),
}));

vi.mock("../../bindings", () => ({
  commands: {
    getAvailableChannels: mockGetAvailableChannels,
    updatePlugin: mockUpdatePlugin,
    getChannelIcon: vi.fn().mockResolvedValue({ status: "error", error: "missing" }),
    getPluginState: vi.fn().mockResolvedValue({ status: "ok", data: { config: "{}" } }),
    channelAccount: vi.fn().mockResolvedValue({ status: "ok", data: { state: "no-account" } }),
  },
}));
vi.mock("../../platform/listen", () => ({ emit: vi.fn(), listen: vi.fn().mockResolvedValue(() => {}) }));

import { AddedLines } from "../sections/plugin-catalog/line";
import type { PluginConfigInfo } from "../sections/plugin";

function config(overrides: Partial<PluginConfigInfo> = {}): PluginConfigInfo {
  return {
    plugin_id: "pdf-ocr", plugin_name: "PDF OCR", account: null, provider: [], contributions: [], translations: {},
    settings: [], config_values: {}, declared_credentials: [], login_capable: false,
    runs_binaries: [], runs_any_binary: false, site_settings: null, ...overrides,
  };
}

const catalogRow = (extra: Record<string, unknown> = {}) => ({
  id: "pdf-ocr", description: "", icon_url: null, capabilities: [], installed: true, version: "1.0.0", ...extra,
});

describe("AddedLines", () => {
  let tile: HTMLElement;
  let remove: ReturnType<typeof vi.fn>;
  let openPlugin: ReturnType<typeof vi.fn>;
  let lines: AddedLines;
  const line = () => document.querySelector<HTMLElement>("#moss-plugin-line-pdf-ocr");

  // The rail's name for the page that draws the plugin; null for the catalog, which draws it on its line.
  let part: string | null = null;
  function open(cfg: PluginConfigInfo | undefined, home = "channels") {
    part = home === "channel-accounts" ? "Channels" : home === "channels" ? null : home;
    lines.setPluginConfigs(cfg ? [cfg] : []);
    lines.show("pdf-ocr", "PDF OCR");
    return line()!;
  }

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    Element.prototype.scrollIntoView = vi.fn();
    mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [catalogRow()] });
    const list = document.createElement("div");
    tile = document.createElement("button");
    tile.dataset.pluginId = "pdf-ocr";
    list.appendChild(tile);
    document.body.appendChild(list);
    remove = vi.fn();
    openPlugin = vi.fn();
    lines = new AddedLines({ tileOf: () => tile, openPlugin, partLabel: () => part, remove });
  });

  afterEach(() => {
    lines.close();
    document.body.innerHTML = "";
  });

  it("names the binaries the manifest grants", () => {
    const el = open(config({ runs_binaries: ["git", "tar"] }));
    const row = el.querySelector(".moss-settings-requires-row");
    expect(row!.textContent).toContain("git");
    expect(row!.textContent).toContain("tar");
  });

  it("says any program, not a list, under the blanket execute_binary grant", () => {
    const row = open(config({ runs_binaries: ["git"], runs_any_binary: true })).querySelector(".moss-settings-requires-row");
    expect(row!.textContent).not.toContain("git");
    expect(row!.textContent!.length).toBeGreaterThan(0);
  });

  it("draws no requires row for a plugin that is granted nothing", () => {
    expect(open(config()).querySelector(".moss-settings-requires-row")).toBeNull();
  });

  it("shows the installed version, and no offer when there is nothing newer", async () => {
    const el = open(config());
    await vi.waitFor(() => expect(el.querySelector(".moss-settings-version-row")?.textContent).toContain("Version 1.0.0"));
    expect(el.querySelector(".moss-settings-version-row .moss-link")).toBeNull();
  });

  it("offers the newer version, and takes it only when the button is pressed", async () => {
    mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [catalogRow({ update_available: "2.0.0" })] });
    const el = open(config());
    const btn = await vi.waitFor(() => {
      const b = el.querySelector<HTMLButtonElement>(".moss-settings-version-row .moss-link");
      expect(b).not.toBeNull();
      return b!;
    });
    expect(btn.textContent).toContain("2.0.0");
    expect(mockUpdatePlugin).not.toHaveBeenCalled();

    mockGetAvailableChannels.mockResolvedValue({ status: "ok", data: [catalogRow({ version: "2.0.0" })] });
    btn.click();
    await vi.waitFor(() => expect(el.textContent).toContain("Version 2.0.0"));
    expect(mockUpdatePlugin).toHaveBeenCalledWith("pdf-ocr");
    expect(el.querySelector(".moss-settings-version-row .moss-link")).toBeNull();
  });

  it("says nothing about a version when the catalog cannot be read", async () => {
    mockGetAvailableChannels.mockRejectedValue(new Error("offline"));
    const el = open(config());
    await vi.waitFor(() => expect(mockGetAvailableChannels).toHaveBeenCalled());
    expect(el.textContent).not.toContain("Version");
  });

  it("has a Remove that names the plugin and hands the removal to the catalog", () => {
    const button = open(config()).querySelector<HTMLButtonElement>(".moss-link--subtle")!;
    expect(button.textContent).toBe("Remove");
    expect(button.getAttribute("aria-label")).toBe("Remove PDF OCR");
    button.click();
    expect(remove).toHaveBeenCalledWith("pdf-ocr");
  });

  it("links a channel to Channels, and the link opens that plugin there", () => {
    const link = open(config({ contributions: ["channel"] }), "channel-accounts").querySelector<HTMLButtonElement>(".moss-link")!;
    link.click();
    expect(openPlugin).toHaveBeenCalledWith("pdf-ocr");
  });

  it("draws the settings of a plugin with no part on its own line", async () => {
    const el = open(config({ settings: [{ key: "lang", type: "string", label: "Language", options: [], when: {} }] }));
    await vi.waitFor(() => expect(el.querySelector('[data-slot="plugin-line-settings"] [data-slot="plugin-fields"]')).not.toBeNull());
  });

  it("draws no settings on the line of a plugin whose part draws them", () => {
    const el = open(config({ contributions: ["channel"], login_capable: true }), "channel-accounts");
    expect(el.querySelector('[data-slot="plugin-line-settings"]')).toBeNull();
  });
});
