import { describe, it, expect, beforeEach, vi } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { followTheme, resolveTheme, setThemeOverride } from "@symbiosis-lab/moss-ui/ui/shared/theme";

function mockMatchMedia(dark: boolean) {
  const listeners: Array<(e: { matches: boolean }) => void> = [];
  window.matchMedia = vi.fn().mockImplementation((q: string) => ({
    media: q,
    matches: q.includes("dark") ? dark : false,
    addEventListener: (_: string, cb: (e: { matches: boolean }) => void) => listeners.push(cb),
    removeEventListener: vi.fn(),
  })) as unknown as typeof window.matchMedia;
  return { fireChange: (nowDark: boolean) => listeners.forEach((cb) => cb({ matches: nowDark })) };
}

const theme = () => document.documentElement.getAttribute("data-theme");

describe("shell theme", () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
  });

  it("resolves to the override, else the OS", () => {
    mockMatchMedia(true);
    expect(resolveTheme()).toBe("dark");
    localStorage.setItem("preview-theme", "light");
    expect(resolveTheme()).toBe("light");
  });

  it("a live OS change clears the override and follows the OS", () => {
    const mm = mockMatchMedia(false);
    followTheme();
    setThemeOverride("dark");
    expect(theme()).toBe("dark");
    mm.fireChange(true);
    expect(theme()).toBe("dark");
    expect(localStorage.getItem("preview-theme")).toBeNull();
    mm.fireChange(false);
    expect(theme()).toBe("light");
  });

  it("in a frame, an inherited change keeps the override", () => {
    vi.stubGlobal("top", {});
    try {
      const mm = mockMatchMedia(false);
      followTheme();
      setThemeOverride("dark");
      mm.fireChange(false);
      expect(theme()).toBe("dark");
      expect(localStorage.getItem("preview-theme")).toBe("dark");
    } finally { vi.unstubAllGlobals(); }
  });

  it("a write from another webview arrives as a storage event", () => {
    mockMatchMedia(false);
    followTheme();
    localStorage.setItem("preview-theme", "dark");
    window.dispatchEvent(new StorageEvent("storage", { key: "preview-theme", newValue: "dark" }));
    expect(theme()).toBe("dark");
    localStorage.removeItem("preview-theme");
    window.dispatchEvent(new StorageEvent("storage", { key: "preview-theme", newValue: null }));
    expect(theme()).toBe("light");
  });

  it("the three pre-paint scripts evaluate the same expression", () => {
    const expression = [
      'var saved = localStorage.getItem("preview-theme");',
      'var prefers = window.matchMedia("(prefers-color-scheme: dark)").matches;',
      'var theme = saved || (prefers ? "dark" : "light");',
      'document.documentElement.setAttribute("data-theme", theme);',
    ];
    for (const page of ["index.html", "launcher/launcher.html", "editor/editor.html"]) {
      const html = readFileSync(resolve(__dirname, "..", "..", page), "utf8");
      for (const line of expression) expect(html, page).toContain(line);
    }
  });
});
