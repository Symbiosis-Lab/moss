import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

const { runUpdateAction, readAboutSection } = vi.hoisted(() => ({
  runUpdateAction: vi.fn(() => Promise.resolve()),
  readAboutSection: vi.fn(),
}));
vi.mock("../../platform/launcher-window", () => ({ runUpdateAction, readAboutSection }));

import { mountAbout } from "../about";
import type { AboutSection } from "../../platform/launcher-window";

const ABOUT: AboutSection = {
  about: "About moss",
  name: "moss",
  version: "Version 1.2.3",
  shortcuts: "Keyboard Shortcuts",
  check: { label: "Check for Updates...", event: "update:check", variant: null },
  quit: { label: "Quit moss", event: "app:quit", variant: null },
};

const flush = () => new Promise((r) => setTimeout(r, 0));
const buttons = (host: HTMLElement) => Array.from(host.querySelectorAll("button"));
const press = (host: HTMLElement, label: string) => buttons(host).find((b) => b.textContent === label)!.click();
const dialog = () => document.querySelector(".moss-modal.visible");

function pretendPlatform(platform: string) {
  Object.defineProperty(navigator, "platform", { get: () => platform, configurable: true });
}

describe("App Settings' About section", () => {
  let host: HTMLElement;
  beforeEach(() => {
    host = document.createElement("div");
    document.body.appendChild(host);
    readAboutSection.mockReset();
    readAboutSection.mockResolvedValue(ABOUT);
    runUpdateAction.mockClear();
    pretendPlatform("Win32");
  });
  afterEach(() => {
    document.body.replaceChildren();
    pretendPlatform("");
  });

  test("off macOS: About, Check for Updates, Keyboard Shortcuts and Quit, in that order", async () => {
    await mountAbout(host);
    expect(host.hidden).toBe(false);
    expect(buttons(host).map((b) => b.textContent)).toEqual([
      "About moss", "Check for Updates...", "Keyboard Shortcuts", "Quit moss",
    ]);
  });

  test("on macOS nothing is drawn and nothing is asked: the app menu holds these", async () => {
    pretendPlatform("MacIntel");
    await mountAbout(host);
    expect(host.hidden).toBe(true);
    expect(host.childElementCount).toBe(0);
    expect(readAboutSection).not.toHaveBeenCalled();
  });

  test("Check for Updates and Quit send the keys Rust gave them", async () => {
    await mountAbout(host);
    press(host, "Check for Updates...");
    press(host, "Quit moss");
    expect(runUpdateAction.mock.calls).toEqual([["update:check"], ["app:quit"]]);
  });

  test("About shows moss's name and version", async () => {
    await mountAbout(host);
    press(host, "About moss");
    await flush();
    expect(dialog()?.querySelector(".moss-modal-title")?.textContent).toBe("moss");
    expect(dialog()?.textContent).toContain("Version 1.2.3");
  });

  test("Keyboard Shortcuts lists the keys as this platform writes them", async () => {
    await mountAbout(host);
    press(host, "Keyboard Shortcuts");
    await flush();
    const rows = Array.from(dialog()!.querySelectorAll("dt")).map((dt) => [dt.textContent, dt.nextElementSibling?.textContent]);
    expect(rows).toContainEqual(["New Page", "Ctrl+N"]);
    expect(rows).toContainEqual(["Redo", "Ctrl+Shift+Z"]);
    expect(dialog()!.textContent).not.toMatch(/⌘/);
  });

  test("a failed read draws nothing rather than half a section", async () => {
    readAboutSection.mockRejectedValue(new Error("no backend"));
    await mountAbout(host);
    expect(host.hidden).toBe(true);
    expect(host.childElementCount).toBe(0);
  });
});
