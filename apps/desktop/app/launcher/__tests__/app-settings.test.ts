import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

// Mock raw invoke BEFORE importing the module under test.
const invokeMock = vi.fn();
vi.mock("../../platform/invoke", () => ({ invoke: (...a: unknown[]) => invokeMock(...a) }));

// toast-manager imports these Tauri plugins — mock them so the module loads in jsdom.
vi.mock("@tauri-apps/plugin-log", () => ({ error: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

// The update line has its own test (update-line.test.ts); here only where it goes.
const { mountUpdateLine } = vi.hoisted(() => ({
  mountUpdateLine: vi.fn(() => ({ refresh: async () => {}, destroy: () => {} })),
}));
vi.mock("../update-line", () => ({ mountUpdateLine }));
// The About section has its own test (about.test.ts); here only where it goes.
const { mountAbout } = vi.hoisted(() => ({ mountAbout: vi.fn(async () => {}) }));
vi.mock("../about", () => ({ mountAbout }));

// The aA stepper's cross-window broadcast (the host's bus) — capture emits and
// keep handler references so tests can play an "editor pressed ⌘+" broadcast.
const { emitted, fontHandlers } = vi.hoisted(() => ({
  emitted: [] as Array<{ name: string; payload: unknown }>,
  fontHandlers: new Map<string, (payload: unknown) => void>(),
}));
import { host } from "@symbiosis-lab/moss-ui/ui/host";
host.bus = {
  emit: (name, payload) => { emitted.push({ name, payload }); },
  on: (name, handler) => {
    fontHandlers.set(name, handler as (payload: unknown) => void);
    return () => { fontHandlers.delete(name); };
  },
};

import { mountAppSettings } from "../app-settings";
import { wireSettingsButton, handleLauncherKeydown, isAppSettingsOpen, showAppSettings } from "../app-settings";
import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

const flush = () => new Promise((r) => setTimeout(r, 0));
// Long enough for a requestAnimationFrame callback (jsdom schedules them on a
// ~16ms timer) — the height report waits one frame before measuring.
const settle = () => new Promise((r) => setTimeout(r, 60));
const GEAR_DOM = `
  <button id="launcher-settings-button" aria-expanded="false">
    <span class="launcher__gear-open"></span><span class="launcher__gear-close"></span>
  </button>
  <div id="launcher-app-settings" class="launcher__settings" hidden></div>`;

function configResponse(over: Record<string, unknown> = {}) {
  return {
    auto_update: "notify", language: "en", experimental: {},
    send_reports: true, ...over,
  };
}

function defaultInvoke(cmd: string) {
  if (cmd === "get_app_config") return Promise.resolve(configResponse());
  return Promise.resolve(undefined);
}

/** The two toggles, in render order: Crash reports and logs, Preview features. */
const toggles = (host: HTMLElement) =>
  Array.from(host.querySelectorAll(".moss-toggle__switch")) as HTMLElement[];

describe("App Settings view", () => {
  let host: HTMLElement;
  let toastContainer: HTMLElement;
  beforeEach(() => {
    host = document.createElement("div");
    document.body.appendChild(host);
    // Provide a toast container so toast-manager can render confirm toasts.
    toastContainer = document.createElement("div");
    toastContainer.id = "moss-toast-container";
    document.body.appendChild(toastContainer);
    localStorage.clear();
    emitted.length = 0;
    fontHandlers.clear();
    invokeMock.mockReset();
    invokeMock.mockImplementation(defaultInvoke);
  });
  afterEach(() => { host.remove(); toastContainer.remove(); setLocale("en"); });

  test("renders exactly four rows — Language, Crash reports and logs, Preview features, Editor text size — under a titlebar", async () => {
    await mountAppSettings(host);
    expect(host.querySelectorAll(".launcher__settings-row").length).toBe(4);
    expect(host.querySelector(".launcher__settings-titlebar")).toBeTruthy();
    expect(host.textContent).toContain("Language");
    expect(host.textContent).toContain("Crash reports and logs");
    // Preview features: unfinished work ships in the binary but stays hidden
    // until asked for.
    expect(host.textContent).toContain("Preview features");
    // Editor text size: moved here from the settings modal's Editor tab
    // (the launcher is the app-preferences window).
    expect(host.textContent).toContain("Editor text size");
    expect(host.querySelector(".moss-font-slider")).toBeTruthy();
    // The version footer was removed from this surface (redesign A).
    expect(host.textContent).not.toContain("0.7.7");
    expect(host.querySelector(".launcher__settings-version")).toBeNull();
    // Software update moved off this surface (app menu + config file remain).
    expect(host.textContent).not.toContain("Software update");
    expect(host.querySelector("button[data-action='check-updates']")).toBeNull();
    // Connecting an agent is no longer a thing the user does — moss writes the
    // guidance itself on every full build. No button, no install path.
    expect(host.querySelector("button[data-action='connect-agent']")).toBeNull();
  });

  test("the update line goes under the rows, outside their hairline list", async () => {
    await mountAppSettings(host);
    const [lineHost, where] = mountUpdateLine.mock.calls.at(-1) as unknown as [HTMLElement, string];
    expect(where).toBe("settings");
    expect(lineHost.parentElement?.classList.contains("launcher__settings-body")).toBe(true);
    expect(lineHost.previousElementSibling?.classList.contains("moss-section")).toBe(true);
  });

  test("the About section goes under the update line", async () => {
    await mountAppSettings(host);
    const [aboutHost] = mountAbout.mock.calls.at(-1) as unknown as [HTMLElement];
    expect(aboutHost.parentElement?.classList.contains("launcher__settings-body")).toBe(true);
    const [lineHost] = mountUpdateLine.mock.calls.at(-1) as unknown as [HTMLElement];
    expect(aboutHost.previousElementSibling).toBe(lineHost);
  });

  // Four rows plus a titlebar is all the settings form has room for, so a
  // description that wraps costs the same vertical space as another setting.
  // This pins the budget the copy was shortened to meet.
  test("no row description exceeds one line's worth of text", async () => {
    await mountAppSettings(host);
    const descs = Array.from(
      host.querySelectorAll(".moss-setting-row__description, .moss-toggle__description"),
    ).map((d) => (d.textContent ?? "").trim());
    // Three, not four: the Editor-text-size row dropped its hint — the slider
    // demonstrates what a hint would say.
    expect(descs).toHaveLength(3);
    for (const d of descs) {
      expect(d.length, `too long for the panel: ${d}`).toBeLessThanOrEqual(64);
    }
  });

  // Language switching is now LIVE (no restart): changing the <select> invokes
  // set_app_locale immediately; the backend rebuilds native chrome + broadcasts
  // LocaleChanged. No confirm toast, no legacy apply_language_restart.
  test("changing the language invokes set_app_locale immediately (no restart, no confirm toast)", async () => {
    await mountAppSettings(host);
    const select = host.querySelector("select[data-field='language']") as HTMLSelectElement;
    expect(select).toBeTruthy();
    invokeMock.mockClear();
    select.value = "zh_hans";
    select.dispatchEvent(new Event("change"));
    await flush();
    expect(invokeMock).toHaveBeenCalledWith("set_app_locale", { newLang: "zh_hans" });
    // No confirm toast, and the removed restart command is never called.
    expect(invokeMock).not.toHaveBeenCalledWith("apply_language_restart", expect.anything());
    expect(toastContainer.textContent).not.toContain("Switch & Restart");
  });

  test("the language picker lists English, Deutsch, 简体中文, 繁體中文 in that order", async () => {
    await mountAppSettings(host);
    const select = host.querySelector("select[data-field='language']") as HTMLSelectElement;
    const opts = Array.from(select.options).map((o) => [o.value, o.textContent]);
    expect(opts).toEqual([
      ["en", "English"],
      ["de", "Deutsch"],
      ["zh_hans", "简体中文"],
      ["zh_hant", "繁體中文"],
    ]);
  });

  test("choosing Deutsch invokes set_app_locale with de", async () => {
    await mountAppSettings(host);
    const select = host.querySelector("select[data-field='language']") as HTMLSelectElement;
    invokeMock.mockClear();
    select.value = "de";
    select.dispatchEvent(new Event("change"));
    await flush();
    expect(invokeMock).toHaveBeenCalledWith("set_app_locale", { newLang: "de" });
  });

  test("the picker tracks a live switch to German", async () => {
    await mountAppSettings(host);
    setLocale("de");
    const select = host.querySelector("select[data-field='language']") as HTMLSelectElement;
    expect(select.value).toBe("de");
  });

  test("relabels its own panel live when the locale changes (no remount, no restart)", async () => {
    await mountAppSettings(host);
    const titleEl = () => host.querySelector(".launcher__settings-title")!.textContent;
    const enTitle = titleEl();
    expect(enTitle).toBe(t("appsettings.title")); // English at mount
    // Simulate the backend LocaleChanged broadcast arriving (setLocale fires the
    // onLocaleChange subscribers, incl. this panel's render()).
    setLocale("zh-hans");
    const zhTitle = titleEl();
    expect(zhTitle).toBe(t("appsettings.title")); // now the zh-hans title — panel re-rendered in place
    expect(zhTitle).not.toBe(enTitle);
    // The language <select> is rebuilt and still present (reflects the live locale).
    expect(host.querySelector("select[data-field='language']")).toBeTruthy();
  });

  test("selecting the SAME language is a no-op (no invoke)", async () => {
    await mountAppSettings(host);
    const select = host.querySelector("select[data-field='language']") as HTMLSelectElement;
    invokeMock.mockClear();
    select.value = "en"; // same as the loaded config.language
    select.dispatchEvent(new Event("change"));
    await flush();
    expect(invokeMock).not.toHaveBeenCalledWith("set_app_locale", expect.anything());
  });

  test("a failed switch reverts the dropdown and shows an error toast", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "set_app_locale") return Promise.reject(new Error("disk full"));
      return defaultInvoke(cmd);
    });
    await mountAppSettings(host);
    const select = host.querySelector("select[data-field='language']") as HTMLSelectElement;
    select.value = "zh_hant";
    select.dispatchEvent(new Event("change"));
    await flush();
    // Dropdown reverts to the real (unchanged) language; error toast surfaces.
    expect(select.value).toBe("en");
    expect(toastContainer.textContent).toContain("Couldn't switch language");
  });

  test("Crash reports and logs is on only after a yes, and saves through set_send_reports", async () => {
    for (const [send_reports, shown] of [[true, "true"], [false, "false"], [undefined, "false"]] as const) {
      host.innerHTML = "";
      invokeMock.mockImplementation((cmd: string) =>
        cmd === "get_app_config" ? Promise.resolve(configResponse({ send_reports })) : defaultInvoke(cmd));
      await mountAppSettings(host);
      const sw = toggles(host)[0];
      expect(sw.getAttribute("aria-checked")).toBe(shown);
      sw.click();
      expect(invokeMock).toHaveBeenLastCalledWith("set_send_reports", { answer: shown === "false" });
    }
  });

  // A toggle flips its own pixels before onChange runs, so a rejected write
  // leaves the switch claiming a setting that was never persisted — the same
  // failure the language <select> two rows up already reverts and toasts for.
  test("a failed set_app_config reverts the Preview-features toggle and toasts", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "set_app_config") return Promise.reject(new Error("disk full"));
      return defaultInvoke(cmd);
    });
    await mountAppSettings(host);
    const switches = host.querySelectorAll(".moss-toggle__switch");
    const preview = switches[switches.length - 1] as HTMLElement; // Preview features is last

    expect(preview.getAttribute("aria-checked")).toBe("false");
    preview.click();
    expect(preview.getAttribute("aria-checked")).toBe("true"); // optimistic
    await flush();

    expect(preview.getAttribute("aria-checked")).toBe("false");
    expect(preview.classList.contains("active")).toBe(false);
    expect(toastContainer.textContent).toContain(t("appsettings.save_failed"));
    // No window hears a setting that was never saved.
    expect(emitted).toEqual([]);
  });

  // The terminal switch exists only where get_terminal_path answers (an
  // installed Windows build); its state is the user's Path, not the config.
  describe("Use moss in a terminal", () => {
    const withTerminal = (on: boolean, set: (cmd: string, args?: unknown) => Promise<unknown>) =>
      invokeMock.mockImplementation((cmd: string, args?: unknown) => {
        if (cmd === "get_terminal_path") return Promise.resolve(on);
        if (cmd === "set_terminal_path") return set(cmd, args);
        return defaultInvoke(cmd);
      });

    test("is absent where the switch does not apply", async () => {
      await mountAppSettings(host);
      expect(host.textContent).not.toContain(t("appsettings.terminal_label"));
    });

    test("shows the Path state and turns it off through set_terminal_path", async () => {
      withTerminal(true, () => Promise.resolve(false));
      await mountAppSettings(host);
      expect(host.textContent).toContain(t("appsettings.terminal_label"));
      const terminal = toggles(host)[2];
      expect(terminal.getAttribute("aria-checked")).toBe("true");
      terminal.click();
      await flush();
      expect(invokeMock).toHaveBeenCalledWith("set_terminal_path", { on: false });
      expect(terminal.getAttribute("aria-checked")).toBe("false");
    });

    test("clicks made while a write runs send only the newest, after it", async () => {
      const sent: unknown[] = [];
      let finish!: () => void;
      withTerminal(true, (_cmd, args) => {
        sent.push(args);
        return sent.length === 1 ? new Promise<void>((r) => { finish = r; }) : Promise.resolve();
      });
      await mountAppSettings(host);
      const terminal = toggles(host)[2];
      terminal.click(); // off: starts the write
      terminal.click(); // on
      terminal.click(); // off
      await flush();
      expect(sent).toEqual([{ on: false }]);
      finish();
      await flush();
      expect(sent).toEqual([{ on: false }]); // the newest pending (off) equals what was sent
      terminal.click(); // on
      terminal.click(); // off, while on is running
      await flush();
      expect(sent).toEqual([{ on: false }, { on: true }, { on: false }]);
      expect(terminal.getAttribute("aria-checked")).toBe("false");
    });

    test("two failed writes in a row leave the switch showing what Path holds", async () => {
      let calls = 0;
      let failFirst!: (e: Error) => void;
      withTerminal(true, () => {
        calls += 1;
        return calls === 1 ? new Promise<void>((_, reject) => { failFirst = reject; }) : Promise.reject(new Error("denied"));
      });
      await mountAppSettings(host);
      const terminal = toggles(host)[2];
      terminal.click(); // off: starts the write that will fail
      terminal.click(); // on: waits behind it
      failFirst(new Error("denied"));
      await flush();
      await flush();
      expect(calls).toBe(2);
      expect(terminal.getAttribute("aria-checked")).toBe("true");
    });

    test("a failed change reverts the switch and toasts", async () => {
      withTerminal(false, () => Promise.reject(new Error("access denied")));
      await mountAppSettings(host);
      const terminal = toggles(host)[2];
      terminal.click();
      await flush();
      expect(terminal.getAttribute("aria-checked")).toBe("false");
      expect(toastContainer.textContent).toContain(t("appsettings.save_failed"));
    });
  });

  test("a failed set_send_reports reverts its toggle too", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "set_send_reports") return Promise.reject(new Error("disk full"));
      return defaultInvoke(cmd);
    });
    await mountAppSettings(host);
    const usage = toggles(host)[0];

    usage.click();
    expect(usage.getAttribute("aria-checked")).toBe("false");
    await flush();

    expect(usage.getAttribute("aria-checked")).toBe("true");
    expect(usage.classList.contains("active")).toBe(true);
  });

  // PROVEN regression: the old revert repainted the switch DOM but left
  // createToggle's internal isChecked on the failed value. The NEXT click then
  // computed from stale state — a visual no-op that re-persisted the value
  // already on disk; only the third click worked.
  test("after a failed save, the NEXT click persists the intended value and the switch shows it", async () => {
    let saves = 0;
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "set_app_config") {
        saves += 1;
        return saves === 1 ? Promise.reject(new Error("disk full")) : Promise.resolve(undefined);
      }
      return defaultInvoke(cmd);
    });
    await mountAppSettings(host);
    const switches = host.querySelectorAll(".moss-toggle__switch");
    const preview = switches[switches.length - 1] as HTMLElement; // Preview features is last

    preview.click(); // optimistic ON → save fails → reverts to OFF
    await flush();
    expect(preview.getAttribute("aria-checked")).toBe("false");

    preview.click(); // the user tries again: the intent is ON
    await flush();

    const configs = invokeMock.mock.calls.filter((c) => c[0] === "set_app_config");
    expect(configs).toHaveLength(2);
    expect(
      (configs[1][1] as { config: { experimental: Record<string, boolean> } }).config.experimental
        .preview_features,
    ).toBe(true);
    expect(preview.getAttribute("aria-checked")).toBe("true");
    expect(preview.classList.contains("active")).toBe(true);
  });

  test("a successful set_app_config leaves the toggle where the user put it", async () => {
    await mountAppSettings(host);
    const switches = host.querySelectorAll(".moss-toggle__switch");
    const preview = switches[switches.length - 1] as HTMLElement;

    preview.click();
    await flush();

    expect(preview.getAttribute("aria-checked")).toBe("true");
    expect(toastContainer.textContent).not.toContain(t("appsettings.save_failed"));
    // set_app_config tells every window once the write lands; the launcher does not too.
    expect(emitted).toEqual([]);
  });

  // ── Editor text size (slider) ──────────────────────────────────
  // The slider and the editor webview's ⌘+/−/0 move one persisted value
  // (localStorage 'moss-editor-font-size') over one broadcast
  // ('moss:editor-font-size'). These pin both directions: dragging persists +
  // broadcasts, and an incoming broadcast (a key press in the editor) moves
  // the readout.

  const slider = (h: HTMLElement) => h.querySelector(".moss-font-slider__range") as HTMLInputElement;
  const readout = (h: HTMLElement) => h.querySelector(".moss-font-slider__value")!.textContent;
  const preview = (h: HTMLElement) => h.querySelector(".moss-font-slider__preview") as HTMLElement;

  test("slider renders at the default preset, spanning the preset range", async () => {
    await mountAppSettings(host);
    expect(slider(host).value).toBe("13");
    expect(slider(host).min).toBe("11");
    expect(slider(host).max).toBe("18");
    expect(readout(host)).toBe("13 px");
    // The "Aa" is the preview, drawn at the chosen size — that IS the control's
    // answer, so it must track the value rather than sit at a fixed size.
    expect(preview(host).style.fontSize).toBe("13px");
    expect(preview(host).getAttribute("aria-hidden")).toBe("true");
    // The range carries the accessible name, and speaks its unit.
    expect(slider(host).getAttribute("aria-label")).toBe("Editor text size");
    expect(slider(host).getAttribute("aria-valuetext")).toBe("13 px");
  });

  test("dragging persists the value, broadcasts it, and repaints the preview", async () => {
    await mountAppSettings(host);
    const range = slider(host);
    range.value = "16";
    range.dispatchEvent(new Event("input"));

    expect(localStorage.getItem("moss-editor-font-size")).toBe("16");
    expect(emitted).toEqual([{ name: "moss:editor-font-size", payload: { px: 16 } }]);
    expect(readout(host)).toBe("16 px");
    expect(preview(host).style.fontSize).toBe("16px");
  });

  test("the default clears the persisted key (the value ⌘0 writes)", async () => {
    await mountAppSettings(host);
    const range = slider(host);
    range.value = "16";
    range.dispatchEvent(new Event("input"));
    range.value = "13";
    range.dispatchEvent(new Event("input"));

    expect(localStorage.getItem("moss-editor-font-size")).toBeNull();
    expect(readout(host)).toBe("13 px");
    expect(emitted.at(-1)).toEqual({ name: "moss:editor-font-size", payload: { px: 13 } });
  });

  test("slider follows a broadcast from the editor webview (⌘+ pressed there)", async () => {
    await mountAppSettings(host);
    fontHandlers.get("moss:editor-font-size")!({ px: 16 });

    expect(slider(host).value).toBe("16");
    expect(readout(host)).toBe("16 px");
    // Following is not re-broadcasting — one hop, no echo.
    expect(emitted).toEqual([]);
  });

  test("the readout survives a live locale re-render (mount-scope subscription rebinds)", async () => {
    await mountAppSettings(host);
    setLocale("zh-hans"); // re-renders the whole panel in place
    fontHandlers.get("moss:editor-font-size")!({ px: 15 });
    expect(readout(host)).toBe("15 px");
  });

  test("destroy stops following font-size broadcasts", async () => {
    const controller = await mountAppSettings(host);
    controller.destroy();
    expect(fontHandlers.has("moss:editor-font-size")).toBe(false);
  });
});

describe("settings gear toggle", () => {
  let gear: HTMLButtonElement; let panel: HTMLElement;
  beforeEach(() => {
    document.body.innerHTML = GEAR_DOM;
    gear = document.getElementById("launcher-settings-button") as HTMLButtonElement;
    panel = document.getElementById("launcher-app-settings") as HTMLElement;
    invokeMock.mockReset();
    invokeMock.mockImplementation(defaultInvoke);
  });
  afterEach(() => { document.body.innerHTML = ""; });

  test("click opens then closes the panel and reflects aria-expanded", async () => {
    wireSettingsButton();
    gear.click();
    await settle();
    expect(panel.hasAttribute("hidden")).toBe(false);
    expect(gear.getAttribute("aria-expanded")).toBe("true");
    expect(isAppSettingsOpen()).toBe(true);
    expect(panel.querySelector(".moss-section")).toBeTruthy();
    // Home and Settings share one window size, so nothing resizes.
    expect(invokeMock).not.toHaveBeenCalledWith("resize_launcher", expect.anything());

    gear.click();
    await settle();
    expect(panel.hasAttribute("hidden")).toBe(true);
    expect(gear.getAttribute("aria-expanded")).toBe("false");
    expect(isAppSettingsOpen()).toBe(false);
  });
});

describe("showAppSettings (idempotent — used by the signal/event)", () => {
  beforeEach(() => {
    document.body.innerHTML = GEAR_DOM;
    invokeMock.mockReset();
    invokeMock.mockImplementation(defaultInvoke);
  });
  afterEach(() => { document.body.innerHTML = ""; });

  test("opens when closed, and a second call does NOT close it", async () => {
    const panel = document.getElementById("launcher-app-settings")!;
    await showAppSettings();
    expect(panel.hasAttribute("hidden")).toBe(false);
    expect(isAppSettingsOpen()).toBe(true);
    await showAppSettings();
    expect(panel.hasAttribute("hidden")).toBe(false);
    expect(isAppSettingsOpen()).toBe(true);
  });
});

describe("launcher Cmd+, keydown", () => {
  beforeEach(() => {
    document.body.innerHTML = GEAR_DOM;
    invokeMock.mockReset();
    invokeMock.mockImplementation(defaultInvoke);
  });
  afterEach(() => { document.body.innerHTML = ""; });

  test("Cmd+, opens App Settings", async () => {
    const e = new KeyboardEvent("keydown", { key: ",", metaKey: true, cancelable: true });
    await handleLauncherKeydown(e);
    expect(document.getElementById("launcher-app-settings")!.hasAttribute("hidden")).toBe(false);
    expect(e.defaultPrevented).toBe(true);
  });

  test("a plain key does nothing", async () => {
    const e = new KeyboardEvent("keydown", { key: "a" });
    await handleLauncherKeydown(e);
    expect(document.getElementById("launcher-app-settings")!.hasAttribute("hidden")).toBe(true);
  });
});
