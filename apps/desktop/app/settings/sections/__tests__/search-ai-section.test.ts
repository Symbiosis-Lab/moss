import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

const { showToastMock } = vi.hoisted(() => ({ showToastMock: vi.fn() }));
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", async () => {
  const actual = await vi.importActual<typeof import("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager")>(
    "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager"
  );
  return { ...actual, showToast: showToastMock };
});

const getAiSettingsMock = vi.fn();
const saveAiSettingsMock = vi.fn();
vi.mock("../../../platform/search-ai", () => ({
  searchAiCommands: {
    getAiSettings: (...a: unknown[]) => getAiSettingsMock(...a),
    saveAiSettings: (...a: unknown[]) => saveAiSettingsMock(...a),
  },
}));

const openExternalMock = vi.fn();
vi.mock("@symbiosis-lab/moss-ui/ui/utils/open-external", () => ({ openExternal: (...a: unknown[]) => openExternalMock(...a) }));

import { SearchAiSection } from "../search-ai";

const flush = () => new Promise((r) => setTimeout(r, 0));

function view(search: boolean, answers: boolean, training: boolean) {
  return { search, answers, training };
}

describe("SearchAiSection", () => {
  let container: HTMLElement;
  beforeEach(() => {
    container = document.createElement("div");
    document.body.appendChild(container);
    getAiSettingsMock.mockReset();
    saveAiSettingsMock.mockReset();
    showToastMock.mockReset();
  });
  afterEach(() => container.remove());

  const switchFor = (use: string) => container.querySelector<HTMLElement>(`[data-use="${use}"] [role="switch"]`)!;
  const on = (use: string) => switchFor(use).getAttribute("aria-checked");
  const back = () => container.querySelector<HTMLButtonElement>('[data-action="default"]');

  test("three switches with one line each, and one line saying what they are", async () => {
    getAiSettingsMock.mockResolvedValue({ status: "ok", data: view(true, true, false) });
    await new SearchAiSection("/site").mount(container);

    expect(getAiSettingsMock).toHaveBeenCalledWith("/site");
    expect(["search", "answers", "training"].map(on)).toEqual(["true", "true", "false"]);
    expect(container.textContent!.split(/\s+/).length).toBeLessThan(40);
    expect(back()).toBeNull();
    container.querySelector<HTMLElement>('[data-action="who"]')!.click();
    expect(openExternalMock).toHaveBeenCalledWith("https://mosspub.com/docs/on-the-web/who-follows/");
  });

  test("flipping one switch saves the whole state and redraws from the reply", async () => {
    getAiSettingsMock.mockResolvedValue({ status: "ok", data: view(true, true, false) });
    saveAiSettingsMock.mockResolvedValue({ status: "ok", data: view(false, true, false) });
    await new SearchAiSection("/site").mount(container);

    switchFor("search").click();
    await flush();

    expect(saveAiSettingsMock).toHaveBeenCalledWith("/site", false, true, false);
    expect(on("search")).toBe("false");
    expect(document.activeElement).toBe(switchFor("search"));
    // Off the default state, one link puts it back.
    saveAiSettingsMock.mockResolvedValue({ status: "ok", data: view(true, true, false) });
    back()!.click();
    await flush();
    expect(saveAiSettingsMock).toHaveBeenLastCalledWith("/site", true, true, false);
    expect(back()).toBeNull();
  });

  test("a refused save says so and keeps the switch where the build has it", async () => {
    getAiSettingsMock.mockResolvedValue({ status: "ok", data: view(true, true, false) });
    saveAiSettingsMock.mockResolvedValue({ status: "error", error: "read-only folder" });
    await new SearchAiSection("/site").mount(container);

    switchFor("training").click();
    await flush();

    expect(showToastMock).toHaveBeenCalledWith(expect.objectContaining({ severity: "Blocking" }));
    expect(String(showToastMock.mock.calls[0][0].what)).toContain("read-only folder");
    expect(on("training")).toBe("false");
  });
});
