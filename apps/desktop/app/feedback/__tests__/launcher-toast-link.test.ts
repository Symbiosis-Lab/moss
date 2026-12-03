/**
 * The launcher's toast links open through the system opener. Its bundle never
 * imports app.ts, so mountAppFeedback installs the toast runtime itself, and
 * the runtime opens through the desktop host the launcher loads first.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

const { mockPendingEvents, mockOpenUrl } = vi.hoisted(() => ({
  mockPendingEvents: [] as Array<unknown>,
  mockOpenUrl: vi.fn(),
}));

vi.mock("../../bindings", () => ({
  commands: {
    takePendingToasts: vi.fn().mockImplementation(() =>
      Promise.resolve(mockPendingEvents.splice(0, mockPendingEvents.length)),
    ),
    toastAction: vi.fn().mockResolvedValue(null),
  },
}));

vi.mock("../../platform/listen", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

// The real opener takes its Tauri path only when the Tauri core is present,
// so the plugin is the seam: the test sets the core and asserts on the plugin.
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: mockOpenUrl,
}));

import { mountAppFeedback } from "../app-feedback";
import { _resetToastRuntime } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";

const tauriGlobal = globalThis as { __TAURI__?: { core: unknown } };

beforeEach(() => {
  mockPendingEvents.length = 0;
  mockOpenUrl.mockReset().mockResolvedValue(undefined);
  tauriGlobal.__TAURI__ = { core: {} };
  _resetToastRuntime();
  const container = document.createElement("div");
  container.id = "moss-toast-container";
  document.body.appendChild(container);
});

afterEach(() => {
  delete tauriGlobal.__TAURI__;
  document.body.innerHTML = "";
});

describe("launcher toast links", () => {
  test("a link action on a launcher toast opens through the platform opener", async () => {
    mockPendingEvents.push({
      kind: "ShowToast",
      payload: {
        id: "update-available",
        what: "moss 0.15.10 is available",
        severity: "ShippedDegraded",
        actions: [
          {
            label: "Release notes",
            event: "open-url:https://example.com/notes",
            variant: "secondary",
          },
        ],
      },
    });

    await import("../../platform/desktop-host");
    await mountAppFeedback("launcher");
    await new Promise((r) => setTimeout(r, 0));

    const link = document.querySelector(".moss-toast-action") as HTMLElement;
    expect(link).not.toBeNull();
    link.click();
    await new Promise((r) => setTimeout(r, 0));

    expect(mockOpenUrl).toHaveBeenCalledWith("https://example.com/notes");
  });
});
