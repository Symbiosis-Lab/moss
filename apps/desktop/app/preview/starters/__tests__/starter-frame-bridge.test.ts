/**
 * The frame bridge, driven the way Rust drives it: each `listen` handler is
 * captured and fed the payload shapes the editor's picker relays with `emitTo`.
 */

import { afterEach, describe, expect, it, vi } from "vitest";
import type { StarterRow } from "../../../shared/starters/starter-row";

const handlers = new Map<string, (event: { payload: unknown }) => void>();

vi.mock("../../../platform/listen", () => ({
  listen: (name: string, cb: (event: { payload: unknown }) => void) => {
    handlers.set(name, cb);
    return Promise.resolve(() => {});
  },
}));

// The real slot mounts the blueprint canvas and its animation; the frame's
// markup is what this test is about, so the slot is the smallest stand-in
// with the same two calls.
vi.mock("@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot", () => ({
  renderScreen: (container: HTMLElement, html: string) => {
    container.innerHTML = html;
  },
  OverlaySlot: class {
    raise(container: HTMLElement): HTMLElement {
      container.classList.add("visible");
      return container;
    }
    clear(container: HTMLElement | null): void {
      container?.replaceChildren();
    }
  },
}));

import { wireStarterFrameBridge } from "../starter-frame-bridge";
import type { StarterStateRow } from "../../../shared/starters/starter-store";
import { OverlaySlot } from "@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot";
import { ScreenHold } from "@symbiosis-lab/moss-ui/ui/preview/screen/screen-hold";

const row = (id: string, name: string): StarterRow => ({
  id,
  name,
  line: "",
  credit: "",
  available: true,
  poster_light: null,
  poster_dark: null,
});

function makePreviewManager(container: HTMLElement) {
  return { screenHold: new ScreenHold(() => ({ container, slot: new OverlaySlot() })) };
}

function makeChrome(): { back: HTMLButtonElement; forward: HTMLButtonElement; urlText: HTMLElement } {
  const back = document.createElement("button");
  back.id = "btn-nav-back";
  back.disabled = true;
  const forward = document.createElement("button");
  forward.id = "btn-nav-forward";
  forward.disabled = true;
  const urlText = document.createElement("span");
  urlText.id = "moss-url-text";
  document.body.append(back, forward, urlText);
  return { back, forward, urlText };
}

const guestIframe = (container: HTMLElement, index: number) =>
  container.querySelector<HTMLIFrameElement>(`[data-starter-index="${index}"] .moss-starter-guest__iframe`)!;

// jsdom's getContext is stubbed to null (test-setup-ui.ts), so every switch in
// this file already falls back to the plain crossfade — the snapshot
// command is never actually invoked, but wireStarterFrameBridge still needs
// a function here to satisfy its own signature.
/** The injected backend: no rows at start, a handle to broadcast `StarterState` rows, and a `starter_preview` that answers a URL per starter. */
function makeBackend() {
  let handler: ((row: StarterStateRow) => void) | null = null;
  const previewUrl = vi.fn(async (id: string) => `http://localhost:8090/${id}/`);
  return {
    previewUrl,
    emit: (row: StarterStateRow) => handler?.(row),
    backend: {
      starterStates: async () => ({ status: "ok" as const, data: [] as StarterStateRow[] }),
      onState: async (h: (row: StarterStateRow) => void) => { handler = h; return () => { handler = null; }; },
      previewUrl,
      previewFailed: vi.fn(),
    },
  };
}

const fakeSnapshotRect = async (): Promise<ArrayBuffer> => { throw new Error("not available in tests"); };

describe("wireStarterFrameBridge", () => {
  afterEach(() => {
    handlers.clear();
    document.body.innerHTML = "";
  });

  it("a switch-to signal, shaped { index } as Rust emits it, raises the frame and preloads a guest per starter", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const previewManager = makePreviewManager(container);
    wireStarterFrameBridge(previewManager as never, async () => [row("essays", "Intro"), row("vertical", "Vertical")], makeBackend().backend, fakeSnapshotRect);

    handlers.get("starter-switch-to")!({ payload: { index: 0 } });
    await new Promise((r) => setTimeout(r, 0));
    expect(previewManager.screenHold.active).toBe(true);
    expect(document.body.classList.contains("starter-picker-active")).toBe(true);
    expect(container.querySelectorAll(".moss-starter-frame")).toHaveLength(1);
    expect(container.querySelectorAll(".moss-starter-guest")).toHaveLength(2);
    expect(guestIframe(container, 0).src).toBe("");
    expect(container.querySelector('[data-starter-index="0"]')!.getAttribute("data-state")).toBe("active");
    expect(container.querySelector('[data-starter-index="1"]')!.getAttribute("data-state")).toBe("idle");
  });

  it("a broadcast ready row loads that guest's iframe, whether or not it is the active one; before it, the guest is its poster", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const previewManager = makePreviewManager(container);
    const { backend, emit, previewUrl } = makeBackend();
    wireStarterFrameBridge(previewManager as never, async () => [row("essays", "Intro"), row("vertical", "Vertical")], backend, fakeSnapshotRect);
    handlers.get("starter-switch-to")!({ payload: { index: 0 } });
    await new Promise((r) => setTimeout(r, 0));
    expect(previewUrl).not.toHaveBeenCalled();

    emit({ id: "vertical", rev: 1, state: { kind: "ready" } });
    await vi.waitFor(() => expect(guestIframe(container, 1).src).toBe("http://localhost:8090/vertical/"));
    expect(guestIframe(container, 0).src).toBe(""); // its own starter is not ready yet
  });

  it("a second switch-to crossfades data-state between the two existing guests, without recreating either", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const previewManager = makePreviewManager(container);
    wireStarterFrameBridge(previewManager as never, async () => [row("essays", "Intro"), row("vertical", "Vertical")], makeBackend().backend, fakeSnapshotRect);
    handlers.get("starter-switch-to")!({ payload: { index: 0 } });
    await new Promise((r) => setTimeout(r, 0));
    const guest0 = container.querySelector('[data-starter-index="0"]')!;
    const guest1 = container.querySelector('[data-starter-index="1"]')!;

    handlers.get("starter-switch-to")!({ payload: { index: 1 } });
    expect(guest0.getAttribute("data-state")).toBe("leaving");
    expect(guest1.getAttribute("data-state")).toBe("active");
    // Same elements, not rebuilt — the whole point of preloading.
    expect(container.querySelector('[data-starter-index="0"]')).toBe(guest0);
    expect(container.querySelector('[data-starter-index="1"]')).toBe(guest1);
  });

  it("a guest's own moss-navigation message fades its poster and, if active, updates the pill title", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const { urlText } = makeChrome();
    const previewManager = makePreviewManager(container);
    wireStarterFrameBridge(previewManager as never, async () => [
      { ...row("essays", "Intro"), poster_light: "moss-starter://essays/posters/home-light.png" },
    ], makeBackend().backend, fakeSnapshotRect);
    handlers.get("starter-switch-to")!({ payload: { index: 0 } });
    await new Promise((r) => setTimeout(r, 0));
    const poster = container.querySelector<HTMLElement>(".moss-starter-guest__poster");
    expect(poster).toBeTruthy();

    window.dispatchEvent(
      new MessageEvent("message", {
        data: { type: "moss-navigation", url: "http://localhost:8091/", title: "Intro — Home" },
        source: guestIframe(container, 0).contentWindow,
      }),
    );
    expect(urlText.textContent).toBe("Intro — Home");
    expect(urlText.dataset.mode).toBe("title");
    expect(poster!.style.opacity).toBe(""); // the bridge is up, but the page may not have its fonts yet
    await new Promise((r) => setTimeout(r, 400)); // once the guest has been quiet, the poster goes
    expect(poster!.style.opacity).toBe("0");
  });

  it("back/forward buttons are force-enabled and intercepted while the picker is active", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const { back } = makeChrome();
    const previewManager = makePreviewManager(container);
    wireStarterFrameBridge(previewManager as never, async () => [row("essays", "Intro")], makeBackend().backend, fakeSnapshotRect);
    handlers.get("starter-switch-to")!({ payload: { index: 0 } });
    await new Promise((r) => setTimeout(r, 0));
    expect(back.disabled).toBe(false);

    const postMessage = vi.spyOn(guestIframe(container, 0).contentWindow as Window, "postMessage");
    back.click();
    expect(postMessage).toHaveBeenCalledWith(expect.objectContaining({ method: "history.back" }), "*");
  });

  it("starter-preview-cleared hides the frame and resets starter mode", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const previewManager = makePreviewManager(container);
    wireStarterFrameBridge(previewManager as never, async () => [row("essays", "Intro")], makeBackend().backend, fakeSnapshotRect);
    handlers.get("starter-switch-to")!({ payload: { index: 0 } });
    await new Promise((r) => setTimeout(r, 0));

    handlers.get("starter-preview-cleared")!({ payload: undefined });
    expect(previewManager.screenHold.active).toBe(false);
    expect(document.body.classList.contains("starter-picker-active")).toBe(false);
    expect(container.querySelector(".moss-starter-frame")).toBeNull();
  });
});
