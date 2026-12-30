/**
 * Unit tests for the starter picker's left-panel controller, against the real
 * module with its platform seam (`platform/site-creation`) and events mocked.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The picker relays to the main webview with `emitTo`; route each signal to a
// spy named for it, so the assertions read as what the frame is told.
const relayed = vi.hoisted(() => ({
  switchTo: vi.fn(),
  cleared: vi.fn(),
}));
vi.mock("../../platform/listen", () => ({
  emitTo: vi.fn(async (target: string, event: string, payload?: { index?: number }) => {
    expect(target).toBe("main");
    if (event === "starter-switch-to") relayed.switchTo(payload?.index);
    else if (event === "starter-preview-cleared") relayed.cleared();
    else throw new Error(`unexpected relay ${event}`);
  }),
}));
const switchTo = relayed.switchTo;

const toastSpy = vi.fn();
const warnSpy = vi.hoisted(() => vi.fn());
vi.mock("@symbiosis-lab/moss-ui/ui/log", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  warn: (...args: unknown[]) => warnSpy(...args),
}));
const openUrlSpy = vi.hoisted(() => vi.fn());
vi.mock("@symbiosis-lab/moss-ui/ui/utils/open-external", () => ({ openExternal: (url: string) => openUrlSpy(url) }));
// Each test's `mockCommands()` refills this object, which the controller imports.
const starterCommands = vi.hoisted(() => ({} as Record<string, ReturnType<typeof vi.fn>>));
vi.mock("../../platform/site-creation", () => ({ starterCommands }));
// The `StarterState` events Rust broadcasts reach the last-opened picker through here.
const stateEvents = vi.hoisted(() => ({ emit: (_row: unknown) => {} }));
vi.mock("@symbiosis-lab/moss-ui/ui/utils/moss-events", () => ({
  onMossEvent: async (_name: string, handler: (msg: { payload: unknown }) => void) => {
    stateEvents.emit = (row) => handler({ payload: row });
    return () => {};
  },
}));
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  showToast: (...args: unknown[]) => toastSpy(...args),
}));

import { openStarterPicker, HOVER_DWELL_MS } from "../folder-mode/starter-picker-controller";
import type { StarterPickerOpen } from "@symbiosis-lab/moss-ui/ui/host";
import { unmountFolderMode } from "@symbiosis-lab/moss-ui/ui/editor/folder-mode/folder-mode";
import type { StarterRow } from "../../shared/starters/starter-row";
import type { StarterState, StarterStateRow } from "../../shared/starters/starter-store";

function makeHost(): HTMLElement {
  const host = document.createElement("div");
  host.innerHTML = `
    <div class="moss-folder-mode moss-folder-mode--empty">
      <div class="moss-folder-mode__cards">
        <button data-folder-mode-card="start-writing"><span class="moss-folder-mode__card-title">Start writing</span></button>
        <div class="moss-folder-mode__cards-grid">
          <button class="moss-folder-mode__card moss-folder-mode__card--small" data-folder-mode-card="try-example"><span class="moss-folder-mode__card-title">Starter</span></button>
        </div>
      </div>
    </div>
  `;
  document.body.appendChild(host);
  return host;
}

function mockCommands() {
  return Object.assign(starterCommands, {
    starterList: vi.fn(),
    starterStates: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    starterWant: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    starterRetry: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    starterPreviewStop: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    starterApply: vi.fn().mockResolvedValue({ status: "ok", data: "/site/index.md" }),
  });
}

let rev = 0;
const setState = (id: string, state: StarterState) => stateEvents.emit({ id, rev: ++rev, state } satisfies StarterStateRow);

function pickerDeps(host: HTMLElement, over: Partial<StarterPickerOpen> = {}): StarterPickerOpen {
  return {
    folderPath: "/site",
    folderName: "site",
    host,
    back: vi.fn(),
    loadHome: vi.fn().mockResolvedValue(undefined),
    ...over,
  };
}

const ESSAYS: StarterRow = {
  id: "essays",
  name: "Intro",
  line: "Essays and talks, plain markdown",
  credit: "Example: Virginia Woolf's essays",
  available: true,
  poster_light: null,
  poster_dark: null,
};
const VERTICAL: StarterRow = {
  id: "vertical",
  name: "Vertical",
  line: "A catalogue in vertical Chinese",
  credit: "Example: 八大山人's paintings",
  available: true,
  poster_light: null,
  poster_dark: null,
};
/** A real starter whose `min_moss_version` is above the running app: listed, but not available. */
const FUTURE: StarterRow = {
  id: "future",
  name: "Future",
  line: "A writer who works across science, music and making",
  credit: "Filled with a fictional present-day writer's work.",
  available: false,
  poster_light: null,
  poster_dark: null,
};

beforeEach(() => {
  document.body.innerHTML = "";
  toastSpy.mockClear();
  warnSpy.mockClear();
  openUrlSpy.mockClear();
  for (const spy of Object.values(relayed)) spy.mockClear();
});

afterEach(() => {
  unmountFolderMode();
  document.body.innerHTML = "";
});

describe("openStarterPicker", () => {
  it("tells the frame when the picker closes", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));

    host.querySelector<HTMLButtonElement>("[data-starter-back]")!.click();
    await vi.waitFor(() => expect(relayed.cleared).toHaveBeenCalledTimes(1));
  });

  it("a card says what the design is for and what fills it, and lists no pages", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));

    expect(host.querySelectorAll("[data-starter-card]")).toHaveLength(2);
    const card = host.querySelector('[data-starter-card="0"]')!;
    expect(card.querySelector(".moss-starter-card__title")!.textContent).toBe("Intro");
    expect(card.querySelector(".moss-starter-card__desc")!.textContent).toBe(ESSAYS.line);
    expect(card.querySelector(".moss-starter-card__meta")!.textContent).toBe(ESSAYS.credit);
    expect(card.querySelectorAll("button")).toHaveLength(0);
  });

  it("a starter needing a newer moss keeps its own words and an empty cover, marked unavailable", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, FUTURE]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));

    const card = host.querySelector<HTMLElement>('[data-starter-card="1"]')!;
    expect(card.hasAttribute("data-unavailable")).toBe(true);
    expect(card.querySelector(".moss-starter-card__cover")!.innerHTML).toBe("");
    expect(card.querySelector(".moss-starter-card__title")!.textContent).toBe("Future");
    expect(card.querySelector(".moss-starter-card__desc")!.textContent).toBe(FUTURE.line);
  });

  it("mounting selects, previews and focuses card 0, and wants it (the starter on screen)", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));

    expect(switchTo).toHaveBeenCalledWith(0);
    expect(commands.starterWant).toHaveBeenCalledWith("essays");
    expect(commands.starterWant).toHaveBeenCalledTimes(1); // only the one on screen: nothing is fetched for a card nobody looked at
    expect(host.querySelector('[data-starter-card="0"]')!.className).toContain("--previewed");
    expect(host.querySelector('[data-starter-card="0"]')!.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(host.querySelector('[data-starter-card="0"]'));
  });

  it("mounting on an unavailable card 0 switches to it but wants nothing", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([FUTURE, ESSAYS]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));

    expect(switchTo).toHaveBeenCalledWith(0);
    expect(commands.starterWant).not.toHaveBeenCalled();
  });

  it("a hover wants its starter only after the dwell, so sweeping across cards fetches nothing", async () => {
    vi.useFakeTimers();
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));
    (commands.starterWant as any).mockClear();

    host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS - 1);
    expect(commands.starterWant).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(commands.starterWant).toHaveBeenCalledWith("vertical");
    vi.useRealTimers();
  });

  describe("hover changes only a class", () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it("hovering an available card previews it (after the dwell) and moves only the --previewed class", async () => {
      vi.useFakeTimers();
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      (commands.starterWant as any).mockClear();
      switchTo.mockClear();
      // The card's CHILDREN (cover/title/desc/meta) never change after
      // mount — only the card element's own class and roving tabindex do.
      const card0ChildrenBefore = host.querySelector('[data-starter-card="0"]')!.innerHTML;
      const card1ChildrenBefore = host.querySelector('[data-starter-card="1"]')!.innerHTML;

      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      // Not yet — the dwell hasn't elapsed.
      expect(switchTo).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS);

      expect(switchTo).toHaveBeenCalledWith(1);
      expect(commands.starterWant).toHaveBeenCalledWith("vertical");
      expect(host.querySelector('[data-starter-card="1"]')!.className).toContain("--previewed");
      expect(host.querySelector('[data-starter-card="0"]')!.className).not.toContain("--previewed");
      expect(host.querySelector('[data-starter-card="0"]')!.innerHTML).toBe(card0ChildrenBefore);
      expect(host.querySelector('[data-starter-card="1"]')!.innerHTML).toBe(card1ChildrenBefore);
      // aria-selected is untouched by a hover — a separate, persistent concern.
      expect(host.querySelector('[data-starter-card="1"]')!.getAttribute("aria-selected")).toBe("false");
    });

    it("hovering an unavailable card slides the strip (after the dwell) but never calls starterWant", async () => {
      vi.useFakeTimers();
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, FUTURE]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      (commands.starterWant as any).mockClear();

      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS);
      expect(switchTo).toHaveBeenCalledWith(1);
      expect(commands.starterWant).not.toHaveBeenCalled();
      expect(host.querySelector('[data-starter-card="1"]')!.className).toContain("--previewed");
    });

    it("hovering the already-previewed card is a no-op", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      switchTo.mockClear();

      host.querySelector<HTMLElement>('[data-starter-card="0"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      expect(switchTo).not.toHaveBeenCalled();
    });
  });

  describe("hover intent dwell (mouse only)", () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it("moving from card 1 to card 2 before card 1's dwell elapses switches only to card 2, and only after card 2's own dwell", async () => {
      vi.useFakeTimers();
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL, FUTURE]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      switchTo.mockClear();

      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS - 20);
      host.querySelector<HTMLElement>('[data-starter-card="2"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      // Card 1 never got its own dwell.
      expect(switchTo).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS - 20);
      // Card 2's own dwell hasn't elapsed yet either (only 100 of its 120ms).
      expect(switchTo).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(20);
      expect(switchTo).toHaveBeenCalledTimes(1);
      expect(switchTo).toHaveBeenCalledWith(2);
    });

    it("a hover held for the full dwell switches", async () => {
      vi.useFakeTimers();
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      switchTo.mockClear();

      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS);
      expect(switchTo).toHaveBeenCalledWith(1);
    });

    it("ArrowDown switches immediately, with no dwell", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      switchTo.mockClear();

      host.querySelector<HTMLElement>("[data-starter-list]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
      expect(switchTo).toHaveBeenCalledWith(1);
    });

    it("closing the picker during a pending dwell switches nothing", async () => {
      vi.useFakeTimers();
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      switchTo.mockClear();

      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      host.querySelector<HTMLElement>("[data-starter-list]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS);

      expect(switchTo).not.toHaveBeenCalled();
    });
  });

  describe("mouseleave snaps back to the selection", () => {
    afterEach(() => {
      vi.useRealTimers();
    });

    it("leaving the list slides back to the selected card", async () => {
      vi.useFakeTimers();
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS);
      expect(host.querySelector('[data-starter-card="1"]')!.className).toContain("--previewed");

      host.querySelector<HTMLElement>("[data-starter-list]")!.dispatchEvent(new MouseEvent("mouseleave", { bubbles: false }));
      expect(host.querySelector('[data-starter-card="0"]')!.className).toContain("--previewed");
      expect(host.querySelector('[data-starter-card="1"]')!.className).not.toContain("--previewed");
      expect(switchTo).toHaveBeenLastCalledWith(0);
    });
  });

  it("clicking a card selects it (aria-selected, persistent accent border) and keeps Use enabled", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));
    (commands.starterWant as any).mockClear();

    host.querySelector<HTMLButtonElement>('[data-starter-card="1"]')!.click();
    expect(commands.starterWant).toHaveBeenCalledWith("vertical");
    expect(host.querySelector('[data-starter-card="1"]')!.getAttribute("aria-selected")).toBe("true");
    expect(host.querySelector('[data-starter-card="0"]')!.getAttribute("aria-selected")).toBe("false");
    expect(host.querySelector<HTMLButtonElement>("[data-starter-use]")!.disabled).toBe(false);
  });

  it("clicking an unavailable card selects it but leaves Use disabled: there is no site behind it", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, FUTURE]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));

    host.querySelector<HTMLButtonElement>('[data-starter-card="1"]')!.click();
    expect(host.querySelector('[data-starter-card="1"]')!.getAttribute("aria-selected")).toBe("true");
    expect(host.querySelector<HTMLButtonElement>("[data-starter-use]")!.disabled).toBe(true);
  });

  it("ArrowDown/ArrowUp move the previewed card by one step, clamped at the ends (no skip)", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, FUTURE]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));
    (commands.starterWant as any).mockClear();

    const list = host.querySelector<HTMLElement>("[data-starter-list]")!;
    list.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    // Moves straight onto the unavailable card 1 — arrow keys are the same
    // as hover now, no skip-unavailable clamp logic.
    expect(host.querySelector('[data-starter-card="1"]')!.className).toContain("--previewed");
    expect(commands.starterWant).not.toHaveBeenCalled(); // unavailable: nothing to fetch

    list.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(host.querySelector('[data-starter-card="1"]')!.className).toContain("--previewed"); // clamped, still there

    list.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    expect(host.querySelector('[data-starter-card="0"]')!.className).toContain("--previewed");
    list.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    expect(host.querySelector('[data-starter-card="0"]')!.className).toContain("--previewed"); // clamped at 0
  });

  it("Enter selects the currently previewed card", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host));
    const list = host.querySelector<HTMLElement>("[data-starter-list]")!;
    list.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));

    list.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(host.querySelector('[data-starter-card="1"]')!.getAttribute("aria-selected")).toBe("true");
    expect(host.querySelector<HTMLButtonElement>("[data-starter-use]")!.disabled).toBe(false);
  });

  it("Escape always goes back and stops the preview server, selected or not", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS]);
    const host = makeHost();
    const deps = pickerDeps(host);
    await openStarterPicker(deps);
    host.querySelector<HTMLElement>('[data-starter-card="0"]')!.click();

    host.querySelector<HTMLElement>("[data-starter-list]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(deps.back).toHaveBeenCalledOnce();
    expect(commands.starterPreviewStop).toHaveBeenCalled();
  });

  it("Back button goes back and stops the preview server", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS]);
    const host = makeHost();
    const deps = pickerDeps(host);
    await openStarterPicker(deps);

    host.querySelector<HTMLButtonElement>("[data-starter-back]")!.click();
    expect(deps.back).toHaveBeenCalledOnce();
    expect(commands.starterPreviewStop).toHaveBeenCalled();
  });

  it("with no starters (first run, offline) says to connect, offers no cards, and Back goes back", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([]);
    const host = makeHost();
    const deps = pickerDeps(host);
    await openStarterPicker(deps);

    expect(host.querySelector("[data-starter-empty]")!.textContent).toBe("Connect to see starter folders");
    expect(host.querySelectorAll("[data-starter-card]")).toHaveLength(0);
    expect(host.querySelector<HTMLButtonElement>("[data-starter-use]")).toBeNull();
    expect(commands.starterWant).not.toHaveBeenCalled();

    host.querySelector<HTMLButtonElement>("[data-starter-back]")!.click();
    expect(deps.back).toHaveBeenCalledOnce();
  });

  it("Escape leaves the empty picker too", async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([]);
    const host = makeHost();
    const deps = pickerDeps(host);
    await openStarterPicker(deps);
    host.querySelector("[data-starter-back]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(deps.back).toHaveBeenCalledOnce();
  });

  describe("Use this starter folder", () => {
    it("works at once on the starter the list opens with", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      (commands.starterApply as any).mockResolvedValue({ status: "ok", data: "/site/index.md" });
      const loadHome = vi.fn().mockResolvedValue(undefined);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host, { loadHome }));

      host.querySelector<HTMLButtonElement>("[data-starter-use]")!.click();
      await vi.waitFor(() => expect(loadHome).toHaveBeenCalledWith("/site/index.md"));
      expect(commands.starterApply).toHaveBeenCalledWith("/site", "essays");
    });

    it("uses the starter the arrow keys moved to", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      (commands.starterApply as any).mockResolvedValue({ status: "ok", data: "/site/index.md" });
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      host.querySelector<HTMLElement>("[data-starter-list]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));

      host.querySelector<HTMLButtonElement>("[data-starter-use]")!.click();
      await vi.waitFor(() => expect(commands.starterApply).toHaveBeenCalledWith("/site", "vertical"));
    });

    it("applies the selected starter to the folder and opens the home file it returns", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, VERTICAL]);
      (commands.starterApply as any).mockResolvedValue({ status: "ok", data: "/site/index.md" });
      const loadHome = vi.fn().mockResolvedValue(undefined);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host, { loadHome }));
      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.click();

      host.querySelector<HTMLButtonElement>("[data-starter-use]")!.click();
      await vi.waitFor(() => expect(loadHome).toHaveBeenCalledWith("/site/index.md"));
      expect(commands.starterApply).toHaveBeenCalledWith("/site", "vertical");
      expect(toastSpy).not.toHaveBeenCalled();
    });

    it("says it couldn't in the person's words, logs Rust's own, opens nothing, and lets the person try again", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS]);
      (commands.starterApply as any).mockResolvedValue({ status: "error", error: { kind: "other", detail: "/site is not empty (it holds \"notes.md\")" } });
      const loadHome = vi.fn();
      const host = makeHost();
      await openStarterPicker(pickerDeps(host, { loadHome }));
      host.querySelector<HTMLElement>('[data-starter-card="0"]')!.click();
      const use = host.querySelector<HTMLButtonElement>("[data-starter-use]")!;

      use.click();
      await vi.waitFor(() => expect(toastSpy).toHaveBeenCalledTimes(1));
      expect(toastSpy.mock.calls[0][0].what).toBe("Couldn't use this starter folder");
      expect(warnSpy.mock.calls[0][0]).toContain("is not empty");
      expect(loadHome).not.toHaveBeenCalled();
      await vi.waitFor(() => expect(use.disabled).toBe(false));
      expect(use.hasAttribute("aria-busy")).toBe(false);
    });

    it.each([
      ["disk", "Not enough space on this disk"],
      ["connection", "Using a starter folder needs a connection"],
    ])("a %s failure has its own hint", async (kind, words) => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS]);
      (commands.starterApply as any).mockResolvedValue({ status: "error", error: { kind, detail: "raw" } });
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      host.querySelector<HTMLElement>('[data-starter-card="0"]')!.click();
      host.querySelector<HTMLButtonElement>("[data-starter-use]")!.click();
      await vi.waitFor(() => expect(toastSpy).toHaveBeenCalledTimes(1));
      expect(toastSpy.mock.calls[0][0].what).toBe(words);
    });

    it("opens nothing when the picker was closed while it copied", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS]);
      let finish!: (v: unknown) => void;
      (commands.starterApply as any).mockReturnValue(new Promise((r) => { finish = r; }));
      const loadHome = vi.fn();
      const host = makeHost();
      await openStarterPicker(pickerDeps(host, { loadHome }));
      host.querySelector<HTMLElement>('[data-starter-card="0"]')!.click();
      host.querySelector<HTMLButtonElement>("[data-starter-use]")!.click();
      host.querySelector<HTMLButtonElement>("[data-starter-back]")!.click();
      finish({ status: "ok", data: "/site/index.md" });
      await new Promise((r) => setTimeout(r, 0));
      expect(loadHome).not.toHaveBeenCalled();
    });

    it("is disabled for a starter this moss is too old for", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      host.querySelector<HTMLElement>('[data-starter-card="0"]')!.click();
      const use = host.querySelector<HTMLButtonElement>("[data-starter-use]")!;
      expect(use.disabled).toBe(false);

      setState("essays", { kind: "unavailable", needs: "9.9.9" });
      expect(use.disabled).toBe(true);
    });

    it("while it applies, says it is busy and refuses a second click, but stays focusable and keeps focus", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS]);
      let finish!: (v: unknown) => void;
      (commands.starterApply as any).mockReturnValue(new Promise((r) => { finish = r; }));
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      host.querySelector<HTMLElement>('[data-starter-card="0"]')!.click();
      const use = host.querySelector<HTMLButtonElement>("[data-starter-use]")!;
      use.focus();

      use.click();
      expect(use.disabled).toBe(false);
      expect(use.getAttribute("aria-disabled")).toBe("true");
      expect(use.getAttribute("aria-busy")).toBe("true");
      expect(use.textContent).toBe("Using this starter folder…");
      expect(document.activeElement).toBe(use);
      use.click();
      expect(commands.starterApply).toHaveBeenCalledTimes(1);
      finish({ status: "error", error: { kind: "other", detail: "x" } });
      await vi.waitFor(() => expect(use.hasAttribute("aria-disabled")).toBe(false));
      expect(use.textContent).toBe("Use this starter folder");
    });
  });

  describe("a link to a full site made with the starter", () => {
    const DEMO = "https://essays.example.org/";
    afterEach(() => {
      vi.useRealTimers();
    });

    it("shows on a card whose starter names one, and opens it in the browser without selecting the card", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, { ...VERTICAL, demo_url: DEMO }]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      const link = host.querySelector<HTMLButtonElement>('[data-starter-demo="1"]')!;
      expect(link.textContent).toBe("See demo site");
      link.click();
      expect(openUrlSpy).toHaveBeenCalledWith(DEMO);
      expect(host.querySelector('[data-starter-card="1"]')!.getAttribute("aria-selected")).toBe("false");
      expect(host.querySelector('[data-starter-card="0"] [data-starter-demo]')).toBeNull();
    });

    it("sits right after the fill line in one container, and a card without a link has no empty one", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([{ ...ESSAYS, demo_url: DEMO }, VERTICAL, { ...ESSAYS, credit: "", demo_url: DEMO }, { ...VERTICAL, credit: "" }]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      const unit = host.querySelector('[data-starter-card="0"] .moss-starter-card__meta')!;
      const link = unit.querySelector("[data-starter-demo]")!;
      expect(unit.firstChild!.textContent).toContain(ESSAYS.credit);
      expect(unit.lastElementChild).toBe(link);
      expect(unit.childNodes[unit.childNodes.length - 1]).toBe(link);
      // Without a link: the fill line alone, no button.
      expect(host.querySelector('[data-starter-card="1"] .moss-starter-card__meta')!.querySelector("button")).toBeNull();
      // A link with no fill line is still its own unit; no fill and no link: no container at all.
      expect(host.querySelector('[data-starter-card="2"] .moss-starter-card__meta')!.textContent).toBe("See demo site");
      expect(host.querySelector('[data-starter-card="3"] .moss-starter-card__meta')).toBeNull();
    });

    it("Enter on it does not also select the previewed card", async () => {
      vi.useFakeTimers();
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS, { ...VERTICAL, demo_url: DEMO }]);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      host.querySelector<HTMLElement>('[data-starter-card="1"]')!.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
      await vi.advanceTimersByTimeAsync(HOVER_DWELL_MS);
      const link = host.querySelector<HTMLButtonElement>('[data-starter-demo="1"]')!;
      link.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      expect(host.querySelector('[data-starter-card="1"]')!.getAttribute("aria-selected")).toBe("false");
    });
  });

  it('shows "Your site will be named <folder>"', async () => {
    const commands = mockCommands();
    (commands.starterList as any).mockResolvedValue([ESSAYS]);
    const host = makeHost();
    await openStarterPicker(pickerDeps(host, { folderPath: "/Users/x/riverside", folderName: "riverside" }));
    expect(host.querySelector(".moss-starter-named")!.textContent).toContain("riverside");
  });

  describe("a card's status area shows what its starter is doing", () => {
    const statusOf = (host: HTMLElement, i = 0) => host.querySelector<HTMLElement>(`[data-starter-status="${i}"]`)!;
    async function open(rows: StarterRow[] = [ESSAYS, VERTICAL]) {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue(rows);
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      return { commands, host };
    }

    it("is empty for a poster and for a ready starter", async () => {
      const { host } = await open();
      expect(statusOf(host).textContent).toBe("");
      setState("essays", { kind: "downloading", done: 1, total: 4 });
      setState("essays", { kind: "ready" });
      expect(statusOf(host).innerHTML).toBe("");
    });

    it("moves the same bar on each progress row, so its width transition runs, and shows Preparing on it at the end", async () => {
      const { host } = await open();
      setState("essays", { kind: "downloading", done: 1, total: 4 });
      const bar = statusOf(host).querySelector<HTMLElement>('[role="progressbar"]')!;
      setState("essays", { kind: "downloading", done: 2, total: 4 });
      expect(statusOf(host).querySelector('[role="progressbar"]')).toBe(bar);
      expect(bar.getAttribute("aria-valuenow")).toBe("50");
      expect(bar.querySelector("span")!.style.width).toBe("50%");
      setState("essays", { kind: "downloading", done: 4, total: 4 });
      expect(statusOf(host).querySelector('[role="progressbar"]')).toBe(bar);
      expect(statusOf(host).textContent).toContain("Preparing");
    });

    it("shows a progressbar with its value while downloading", async () => {
      const { host } = await open();
      setState("essays", { kind: "downloading", done: 1, total: 4 });
      const bar = statusOf(host).querySelector('[role="progressbar"]')!;
      expect(bar.getAttribute("aria-valuenow")).toBe("25");
      expect(bar.getAttribute("aria-valuemin")).toBe("0");
      expect(bar.getAttribute("aria-valuemax")).toBe("100");
      expect(bar.getAttribute("aria-label")).toBe("Downloading the preview");
      expect(statusOf(host).textContent).not.toContain("Preparing");
      expect(statusOf(host, 1).innerHTML).toBe(""); // only that starter's card
    });

    it('says "Preparing" once every byte is in (done == total) and the bar has no number to claim', async () => {
      const { host } = await open();
      setState("essays", { kind: "downloading", done: 4, total: 4 });
      const bar = statusOf(host).querySelector('[role="progressbar"]')!;
      expect(statusOf(host).textContent).toContain("Preparing");
      expect(bar.hasAttribute("aria-valuenow")).toBe(false);
      expect(bar.getAttribute("aria-valuetext")).toBe("Preparing");
    });

    it("while Use this starter folder copies, shows the copy's progress over whatever the preview is doing, then the preview's status again", async () => {
      const { host } = await open();
      stateEvents.emit({ id: "essays", rev: ++rev, state: { kind: "ready" }, applying: { done: 1, total: 4 } });
      const bar = statusOf(host).querySelector('[role="progressbar"]')!;
      expect(bar.getAttribute("aria-label")).toBe("Copying the starter folder into your folder");
      expect(bar.getAttribute("aria-valuenow")).toBe("25");
      stateEvents.emit({ id: "essays", rev: ++rev, state: { kind: "ready" }, applying: null });
      expect(statusOf(host).innerHTML).toBe("");
    });

    it("a failure says it couldn't load, with a Retry button that is a real, focusable button", async () => {
      const { host } = await open();
      setState("essays", { kind: "failed", reason: "disk", retry_after: 1 });
      expect(statusOf(host).textContent).toContain("Couldn't load the preview");
      const retry = statusOf(host).querySelector<HTMLButtonElement>("[data-starter-retry]")!;
      expect(retry.tagName).toBe("BUTTON");
      expect(retry.tabIndex).toBeGreaterThanOrEqual(0);
      expect(retry.textContent).toBe("Retry");
    });

    it('a connection failure says "Preview needs a connection", still with Retry', async () => {
      const { host } = await open();
      setState("essays", { kind: "failed", reason: "connection", retry_after: 1 });
      expect(statusOf(host).textContent).toContain("Preview needs a connection");
      expect(statusOf(host).textContent).not.toContain("Couldn't load");
      expect(statusOf(host).querySelector("[data-starter-retry]")).not.toBeNull();
    });

    it("a revoked starter (no retry_after) says it couldn't load, with no Retry that could not work", async () => {
      const { host } = await open();
      setState("essays", { kind: "failed", reason: "other", retry_after: null });
      expect(statusOf(host).textContent).toContain("Couldn't load the preview");
      expect(statusOf(host).querySelector("[data-starter-retry]")).toBeNull();
    });

    it('"Needs moss X" for a starter this moss is too old for, with no Retry', async () => {
      const { host } = await open();
      setState("essays", { kind: "unavailable", needs: "0.16.0" });
      expect(statusOf(host).textContent).toContain("Needs moss 0.16.0");
      expect(statusOf(host).querySelector("[data-starter-retry]")).toBeNull();
      expect(host.querySelector('[data-starter-card="0"]')!.hasAttribute("data-unavailable")).toBe(true);
    });

    it("Retry calls starterRetry for that starter, and does not also select its card", async () => {
      const { host, commands } = await open();
      setState("vertical", { kind: "failed", reason: "other", retry_after: 1 });

      statusOf(host, 1).querySelector<HTMLButtonElement>("[data-starter-retry]")!.click();
      expect(commands.starterRetry).toHaveBeenCalledWith("vertical");
      expect(host.querySelector('[data-starter-card="1"]')!.getAttribute("aria-selected")).toBe("false");
    });

    it("after Retry, focus is on its card, not lost with the button the next row takes away", async () => {
      const { host } = await open();
      setState("vertical", { kind: "failed", reason: "other", retry_after: 1 });
      const retry = statusOf(host, 1).querySelector<HTMLButtonElement>("[data-starter-retry]")!;
      retry.focus();
      retry.click();
      setState("vertical", { kind: "poster" });
      expect(document.activeElement).toBe(host.querySelector('[data-starter-card="1"]'));
    });

    it("arrow keys on Retry still move through the list", async () => {
      const { host } = await open();
      setState("essays", { kind: "failed", reason: "other", retry_after: 1 });
      const retry = statusOf(host, 0).querySelector<HTMLButtonElement>("[data-starter-retry]")!;
      retry.focus();
      retry.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
      expect(switchTo).toHaveBeenLastCalledWith(1);
      expect(document.activeElement).toBe(host.querySelector('[data-starter-card="1"]'));
    });

    it("a failure names its starter to a screen reader", async () => {
      const { host } = await open();
      setState("essays", { kind: "failed", reason: "connection", retry_after: null });
      expect(statusOf(host).querySelector(".moss-starter-card__status-text")!.textContent).toBe("Intro: Preview needs a connection");
    });

    it("rows already held when the picker opens paint at once, and a stale row never repaints a newer one", async () => {
      const commands = mockCommands();
      (commands.starterList as any).mockResolvedValue([ESSAYS]);
      (commands.starterStates as any).mockResolvedValue({ status: "ok", data: [{ id: "essays", rev: 10, state: { kind: "failed", reason: "other", retry_after: null } }] });
      const host = makeHost();
      await openStarterPicker(pickerDeps(host));
      expect(statusOf(host).textContent).toContain("Couldn't load the preview");

      stateEvents.emit({ id: "essays", rev: 9, state: { kind: "ready" } }); // older than the seed
      expect(statusOf(host).textContent).toContain("Couldn't load the preview");
    });
  });
});
