import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

const { reportsAnswer, saveReportsAnswer, listeners, showAppSettings, handleLauncherKeydown, takePendingImport } = vi.hoisted(() => ({
  reportsAnswer: vi.fn<() => Promise<boolean | null>>(),
  saveReportsAnswer: vi.fn<(answer: boolean) => Promise<void>>(),
  listeners: new Map<string, () => void>(),
  showAppSettings: vi.fn(),
  handleLauncherKeydown: vi.fn(),
  takePendingImport: vi.fn(async (): Promise<{ source: string; typed: boolean } | null> => null),
}));
vi.mock("../../platform/invoke", () => ({ invoke: async () => null }));
vi.mock("../../platform/launcher-window", async (original) => ({
  ...(await original<typeof import("../../platform/launcher-window")>()), reportsAnswer, saveReportsAnswer,
}));
vi.mock("../../platform/listen", () => ({
  listen: async (name: string, handler: () => void) => { listeners.set(name, handler); return () => {}; },
  emit: async () => {},
}));
vi.mock("../../platform/site-creation", async (original) => ({
  ...(await original<typeof import("../../platform/site-creation")>()), takePendingImport,
}));
vi.mock("../app-settings", () => ({
  wireSettingsButton: vi.fn(), isAppSettingsOpen: () => false, showAppSettings, handleLauncherKeydown,
}));
vi.mock("../../feedback/app-feedback", () => ({ mountAppFeedback: async () => {} }));
vi.mock("@symbiosis-lab/moss-ui/ui/lib/install-log-bridge", () => ({ installLogBridge: vi.fn() }));
vi.mock("@symbiosis-lab/moss-blueprint-grid", () => ({ startBlueprintGrid: vi.fn() }));

import { askOnFirstOpen } from "../first-open-consent";
import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

const flush = () => new Promise((r) => setTimeout(r, 0));
const sheet = () => document.querySelector(".first-open-consent");
const press = (key: "first_open.yes" | "first_open.no") =>
  Array.from(sheet()!.querySelectorAll("button")).find((b) => b.textContent === t(key))!.click();
const saved = () => saveReportsAnswer.mock.calls.map(([answer]) => answer);

/** Whether `askOnFirstOpen` has finished. */
async function ask(): Promise<() => boolean> {
  let done = false;
  void askOnFirstOpen().then(() => { done = true; });
  await flush();
  return () => done;
}

beforeEach(() => {
  document.body.innerHTML = '<div id="moss-toast-container"></div>';
  reportsAnswer.mockReset().mockResolvedValue(null);
  saveReportsAnswer.mockReset().mockResolvedValue();
});
afterEach(() => setLocale("en"));

describe("the first-open question", () => {
  test("is asked only while no answer is stored", async () => {
    for (const stored of [true, false]) {
      reportsAnswer.mockResolvedValue(stored);
      const done = await ask();
      expect(sheet()).toBeNull();
      expect(done()).toBe(true);
    }
    reportsAnswer.mockRejectedValue("unreadable");
    expect((await ask())()).toBe(true);
    expect(sheet()).toBeNull();
  });

  test.each([["first_open.yes", true], ["first_open.no", false]] as const)("%s saves %s and closes", async (key, answer) => {
    const done = await ask();
    expect(done()).toBe(false);
    press(key);
    await flush();
    expect(saved()).toEqual([answer]);
    expect(sheet()).toBeNull();
    expect(done()).toBe(true);
  });

  test("nothing is preselected: Return answers nothing, Escape is a no, a click outside is neither", async () => {
    await ask();
    const [no, yes] = Array.from(sheet()!.querySelectorAll("button"));
    expect(no.className).toBe(yes.className);
    expect(document.activeElement?.tagName).toBe("H2");
    document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    document.querySelector<HTMLElement>(".moss-modal-backdrop")!.click();
    await flush();
    expect(saved()).toEqual([]);
    document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await flush();
    expect(saved()).toEqual([false]);
  });

  test("a press is busy at once, and the first answer is the only one", async () => {
    saveReportsAnswer.mockReturnValue(new Promise(() => {}));
    await ask();
    press("first_open.yes");
    expect(sheet()!.querySelector('[aria-busy="true"]')?.textContent).toBe(t("first_open.yes"));
    press("first_open.no");
    expect(saved()).toEqual([true]);
  });

  test("an unsaved yes asks on, and an unsaved no closes", async () => {
    saveReportsAnswer.mockRejectedValue("disk full");
    const done = await ask();
    press("first_open.yes");
    await flush();
    expect(document.getElementById("moss-toast-container")!.textContent).toContain(t("appsettings.save_failed"));
    expect(done()).toBe(false);
    press("first_open.no");
    await flush();
    expect(saved()).toEqual([true, false]);
    expect(done()).toBe(true);
  });

  test("the link goes to the privacy page in the app's language", async () => {
    for (const [locale, path] of [["en", "privacy/"], ["de", "privacy/"], ["zh-hant", "zh-hant/privacy/"]] as const) {
      setLocale(locale);
      await ask();
      expect(sheet()!.querySelector("a")!.href).toBe(`https://mosspub.com/${path}`);
      press("first_open.no");
      await flush();
    }
  });
});

test("the launcher asks, and Settings and a waiting import come after the answer", async () => {
  document.body.insertAdjacentHTML("beforeend", '<button id="launcher-pick-button"></button><div id="launcher-import"></div>');
  takePendingImport.mockResolvedValueOnce({ source: "https://writer.example/", typed: true });
  await import("../launcher");
  await flush();
  expect(sheet()).not.toBeNull();
  listeners.get("show-app-settings")!();
  listeners.get("import-requested")!();
  document.dispatchEvent(new KeyboardEvent("keydown", { key: ",", metaKey: true }));
  await flush();
  expect(showAppSettings).not.toHaveBeenCalled();
  expect(takePendingImport).not.toHaveBeenCalled();
  expect(handleLauncherKeydown).not.toHaveBeenCalled();
  press("first_open.no");
  await flush();
  expect(showAppSettings).toHaveBeenCalledOnce();
  expect(document.querySelector<HTMLInputElement>("#launcher-import input")!.value).toBe("https://writer.example/");
});
