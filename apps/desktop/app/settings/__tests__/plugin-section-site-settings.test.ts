/**
 * A plugin's site settings in its tab: drawn from the plugin's own table of
 * the site's config, written back one key path per commit, translated from
 * the manifest, and an action that opens only the https address its signed
 * answer names.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const { commands, openExternal, showToast, heard } = vi.hoisted(() => ({
  heard: new Map<string, (msg: unknown) => void>(),
  showToast: vi.fn(),
  commands: {
    getChannelIcon: vi.fn().mockResolvedValue({ status: "error", error: "missing" }),
    getAvailableChannels: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    getPluginState: vi.fn().mockResolvedValue({ status: "ok", data: { config: "{}" } }),
    readPluginSiteSettings: vi.fn(),
    savePluginSiteSettings: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    callPluginAction: vi.fn(),
    pluginLiveSettings: vi.fn(),
  },
  openExternal: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../bindings", () => ({ commands }));
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", async (actual) => ({ ...(await actual<object>()), showToast }));
vi.mock("@symbiosis-lab/moss-ui/ui/utils/open-external", () => ({ openExternal }));

vi.mock("@symbiosis-lab/moss-ui/ui/utils/moss-events", async (actual) => ({
  ...(await actual<object>()),
  onMossEvent: async (kind: string, handler: (msg: unknown) => void) => { heard.set(kind, handler); return () => heard.delete(kind); },
}));

import { PluginSection } from "../sections/plugin";
import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import type { PluginConfigInfo } from "../../bindings";

const SITE = {
  settings: [
    { key: "currency", type: "string", label: "Currency", group: "Bookings" },
    { key: "fee", type: "number", label: "Fee", scale: 100 },
  ],
  actions: [{ id: "connect", label: "Connect payments", group: "Payments", service: "commerce", method: "POST", path: "/sites/{site}/x" }],
};

function config(): PluginConfigInfo {
  return {
    plugin_id: "shop",
    plugin_name: "Shop",
    account: null, provider: [],
    contributions: [],
    settings: [],
    config_values: {},
    declared_credentials: [],
    login_capable: false,
    runs_binaries: [],
    runs_any_binary: false,
    site_settings: SITE as unknown as PluginConfigInfo["site_settings"],
    translations: { zh: { Shop: "商店", Currency: "币种", Bookings: "预约", "Connect payments": "连接付款" } },
  };
}

const flush = () => new Promise((r) => setTimeout(r, 0));

async function mount(): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.replaceChildren(host);
  await new PluginSection(config()).mount(host);
  return host;
}

describe("plugin tab: site settings", () => {
  beforeEach(() => {
    commands.readPluginSiteSettings.mockResolvedValue({ status: "ok", data: { currency: "usd", fee: 250 } });
    commands.savePluginSiteSettings.mockClear();
    openExternal.mockClear();
  });
  afterEach(() => setLocale("en"));

  it("draws the plugin's table as the file holds it and writes a change by its key path", async () => {
    const host = await mount();
    const fee = host.querySelector<HTMLInputElement>('[data-field="fee"] input')!;
    expect(fee.value).toBe("2.50");
    expect(host.querySelector<HTMLInputElement>('[data-field="currency"] input')!.value).toBe("usd");
    fee.value = "3";
    fee.dispatchEvent(new Event("blur"));
    await flush();
    expect(commands.savePluginSiteSettings).toHaveBeenCalledWith("shop", [[["fee"], 300]]);
  });

  it("shows the manifest's own words in the reader's language", async () => {
    setLocale("zh-hans");
    const host = await mount();
    expect(host.querySelector('[role="img"]')?.getAttribute("aria-label")).toBe("商店");
    expect(host.querySelector('[data-field="currency"] .moss-label')!.textContent).toBe("币种");
    expect(host.querySelector('[data-action="connect"]')!.textContent).toBe("连接付款");
  });

  it.each([
    ["not_listed", () => t("plugin.call.not_listed", { name: "Shop" })],
    ["no_list", () => t("plugin.call.no_list")],
    ["not_published", () => t("plugin.call.not_published")],
    ["the service said no", () => "the service said no"],
  ])("says a refused action (%s) in words the person can act on", async (error, said) => {
    const host = await mount();
    commands.callPluginAction.mockResolvedValueOnce({ status: "error", error });
    host.querySelector<HTMLButtonElement>('[data-action="connect"]')!.click();
    await flush();
    await flush();
    expect(JSON.stringify(showToast.mock.lastCall)).toContain(said());
  });

  it("names its tab in the language shown now, not the one it was made in", () => {
    const section = new PluginSection(config());
    setLocale("zh-hans");
    expect(section.tabLabel).toBe("商店");
  });

  it("opens the address the host hands back for an action, and nothing when there is none", async () => {
    const host = await mount();
    const button = host.querySelector<HTMLButtonElement>('[data-action="connect"]')!;
    commands.callPluginAction.mockResolvedValueOnce({ status: "ok", data: "https://connect.example/onboard" });
    button.click();
    await flush();
    await flush();
    expect(commands.callPluginAction).toHaveBeenCalledWith("shop", "connect");
    expect(openExternal).toHaveBeenCalledWith("https://connect.example/onboard");
    openExternal.mockClear();
    commands.callPluginAction.mockResolvedValueOnce({ status: "ok", data: null });
    button.click();
    await flush();
    await flush();
    expect(openExternal).not.toHaveBeenCalled();
  });

  it("asks where live settings stand on opening and after a save, and not for an older plugin", async () => {
    commands.readPluginSiteSettings.mockResolvedValue({ status: "ok", data: { currency: "usd" } });
    commands.pluginLiveSettings.mockReset().mockResolvedValueOnce({ status: "ok", data: { state: "live" } })
      .mockResolvedValue({ status: "ok", data: { state: "pending", reason: "unavailable" } });
    const old = document.createElement("div");
    await new PluginSection(config()).mount(old);
    expect(commands.pluginLiveSettings).not.toHaveBeenCalled();

    const made = config();
    made.site_settings = { ...made.site_settings!, live: { service: "commerce", path: "/sites/{site}/x", keys: ["currency"], connect: null, published: null } };
    const el = document.createElement("div");
    document.body.appendChild(el);
    await new PluginSection(made).mount(el);
    await vi.waitFor(() => expect(el.querySelector('[role="status"]')!.textContent).toBe(t("live_settings.live", { names: "Bookings" })));
    const input = el.querySelector<HTMLInputElement>('[data-path="currency"] input')!;
    input.value = "eur";
    input.dispatchEvent(new Event("change", { bubbles: true }));
    input.dispatchEvent(new Event("blur", { bubbles: true }));
    await vi.waitFor(() => expect(el.querySelector('[role="status"]')!.textContent).toContain(t("live_settings.reason.unavailable")));
    expect(commands.pluginLiveSettings).toHaveBeenLastCalledWith("shop", null);
  });

  describe("while the tab is open", () => {
    let el: HTMLElement;
    let file: Record<string, unknown>;
    const said = () => el.querySelector('[role="status"]')!.textContent;
    const field = (key: string) => el.querySelector<HTMLInputElement>(`[data-path="${key}"] input`)!;
    const edited = (next: Record<string, unknown>) => {
      file = next;
      heard.get("SourceContentChanged")!({ payload: { paths: [".moss/config.toml"] } });
    };
    beforeEach(async () => {
      file = { currency: "usd", fee: 250 };
      commands.readPluginSiteSettings.mockImplementation(async () => ({ status: "ok", data: structuredClone(file) }));
      commands.pluginLiveSettings.mockReset().mockResolvedValueOnce({ status: "ok", data: { state: "live" } });
      const made = config();
      made.site_settings = { ...made.site_settings!, live: { service: "commerce", path: "/sites/{site}/x", keys: ["currency"], connect: null, published: null } };
      el = document.createElement("div");
      document.body.replaceChildren(el);
      await new PluginSection(made).mount(el);
      await vi.waitFor(() => expect(said()).toBe(t("live_settings.live", { names: "Bookings" })));
    });

    it("shows an edit made in the file, and does not call it live before the service has it", async () => {
      let answer!: (now: unknown) => void;
      commands.pluginLiveSettings.mockReturnValueOnce(new Promise((ok) => { answer = ok; }));
      edited({ currency: "eur", fee: 250 });
      await vi.waitFor(() => expect(said()).toBe(t("live_settings.pending")));
      await vi.waitFor(() => expect(field("currency").value).toBe("eur"));
      answer({ status: "ok", data: { state: "live" } });
      await vi.waitFor(() => expect(said()).toBe(t("live_settings.live", { names: "Bookings" })));
    });

    it("keeps what the person is typing, and shows the file's values once they leave the field", async () => {
      commands.pluginLiveSettings.mockResolvedValue({ status: "ok", data: { state: "live" } });
      const typing = field("fee");
      typing.focus();
      typing.value = "9";
      edited({ currency: "eur", fee: 250 });
      await vi.waitFor(() => expect(commands.pluginLiveSettings).toHaveBeenCalledTimes(2));
      await flush();
      expect(field("fee")).toBe(typing);
      expect(document.activeElement).toBe(typing);
      commands.savePluginSiteSettings.mockImplementationOnce(async () => { file = { ...file, fee: 900 }; return { status: "ok", data: null }; });
      typing.dispatchEvent(new Event("change", { bubbles: true }));
      typing.blur();
      await vi.waitFor(() => expect(field("currency").value).toBe("eur"));
      expect(field("fee").value).toBe("9.00");
      expect(commands.savePluginSiteSettings).toHaveBeenCalledOnce();
    });

    it("asks again as soon as the background send is done", async () => {
      commands.pluginLiveSettings.mockResolvedValue({ status: "ok", data: { state: "refused", field: "currency", detail: "" } });
      heard.get("LiveSettingsSettled")!({});
      await vi.waitFor(() => expect(said()).toContain("Not accepted: Currency"));
    });
  });
});
