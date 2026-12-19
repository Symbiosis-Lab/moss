import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import type { SiteRow } from "../../platform/launcher-window";
import { mountSites, whenLabel, type SitesDeps } from "../sites";

const row = (name: string, extra: Partial<SiteRow> = {}): SiteRow => ({
  path: `/Users/a/Sites/${name}`,
  name,
  location: "Sites",
  lastOpened: "2026-10-27T10:00:00.000Z",
  status: { kind: "Ready" },
  ...extra,
});

const NOW = new Date("2026-10-28T12:00:00.000Z");
const flush = () => new Promise((r) => setTimeout(r, 0));
afterEach(() => vi.restoreAllMocks());

function setup(rows: SiteRow[], home = true) {
  document.body.innerHTML = `<main class="launcher"><section id="launcher-sites"></section></main>`;
  const host = document.getElementById("launcher-sites")!;
  const deps: SitesDeps = {
    list: vi.fn(async () => rows),
    open: vi.fn(async () => {}),
    remove: vi.fn(async () => {}),
    reveal: vi.fn(async () => {}),
    locate: vi.fn(async () => ({ kind: "Cancelled" as const })),
    setStatus: vi.fn(),
    isHome: () => home,
    now: () => NOW,
  };
  const sites = mountSites(host, deps);
  return { host, deps, sites };
}

const names = (host: HTMLElement) =>
  [...host.querySelectorAll(".launcher__site-name")].map((n) => n.textContent);
const key = (target: EventTarget, key: string, modifiers: KeyboardEventInit = {}) => {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...modifiers });
  target.dispatchEvent(event);
  return event;
};
const search = (filter: HTMLInputElement, query: string) => {
  filter.value = query;
  filter.dispatchEvent(new Event("input", { bubbles: true }));
};

describe("the site list", () => {
  beforeEach(() => { document.body.innerHTML = ""; });

  test("renders rows in the order Rust gives them, newest first", async () => {
    const { host, sites } = setup([row("blog"), row("notes")]);
    await sites.reload();
    expect(names(host)).toEqual(["blog", "notes"]);
    expect(host.hidden).toBe(false);
  });

  test("an empty list hides the card and marks first run", async () => {
    const { host, sites } = setup([]);
    await sites.reload();
    expect(host.hidden).toBe(true);
    expect(document.querySelector(".launcher")!.classList.contains("launcher--first")).toBe(true);
  });

  test("the filter appears only past eight sites and narrows by name and location", async () => {
    const few = setup(Array.from({ length: 8 }, (_, i) => row(`s${i}`)));
    await few.sites.reload();
    expect(few.host.querySelector("#launcher-site-filter")).toBeNull();

    const many = setup([...Array.from({ length: 8 }, (_, i) => row(`s${i}`)), row("Garden", { location: "iCloud Drive" })]);
    await many.sites.reload();
    const filter = many.host.querySelector<HTMLInputElement>("#launcher-site-filter")!;
    expect(filter).not.toBeNull();
    filter.value = "icloud";
    filter.dispatchEvent(new Event("input", { bubbles: true }));
    expect(names(many.host)).toEqual(["Garden"]);
  });

  test("Cmd+F focuses the shown filter and keeps its query", async () => {
    const { host, sites } = setup(Array.from({ length: 9 }, (_, i) => row(`s${i}`)));
    await sites.reload();
    const filter = host.querySelector<HTMLInputElement>("#launcher-site-filter")!;
    expect(key(document, "f", { metaKey: true }).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(filter);
    search(filter, "s1");
    filter.blur();
    expect(key(document, "f", { ctrlKey: true }).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(filter);
    expect(names(host)).toEqual(["s1"]);
    filter.blur();
    for (const modifiers of [{}, { metaKey: true, altKey: true }, { metaKey: true, shiftKey: true }]) {
      expect(key(document, "f", modifiers).defaultPrevented).toBe(false);
    }
    expect(document.activeElement).not.toBe(filter);
  });

  test.each(["eight sites", "settings or an open in progress", "an empty list"])(
    "Cmd+F is left alone with %s", async (state) => {
      const count = state === "eight sites" ? 8 : state === "an empty list" ? 0 : 9;
      const { host, sites } = setup(Array.from({ length: count }, (_, i) => row(`s${i}`)), state !== "settings or an open in progress");
      await sites.reload();
      expect(key(document, "f", { metaKey: true }).defaultPrevented).toBe(false);
      expect(document.activeElement).toBe(document.body);
      if (count > 0) expect(host.querySelectorAll("#launcher-site-filter")).toHaveLength(count > 8 ? 1 : 0);
    },
  );

  test.each(["", "s1", "no matches"])("Escape clears '%s', restores rows and blurs in one press", async (query) => {
    const { host, sites } = setup(Array.from({ length: 9 }, (_, i) => row(`s${i}`)));
    await sites.reload();
    const filter = host.querySelector<HTMLInputElement>("#launcher-site-filter")!;
    filter.focus();
    search(filter, query);
    expect(key(filter, "Escape").defaultPrevented).toBe(true);
    expect(filter.value).toBe("");
    expect(names(host)).toHaveLength(9);
    expect(host.querySelector<HTMLElement>(".launcher__site-empty")!.hidden).toBe(true);
    expect(document.activeElement).not.toBe(filter);
    await sites.reload();
    expect(names(host)).toHaveLength(9);
  });

  test("clicking non-focusable chrome blurs without clearing the filter", async () => {
    const { host, sites } = setup(Array.from({ length: 9 }, (_, i) => row(`s${i}`)));
    await sites.reload();
    const filter = host.querySelector<HTMLInputElement>("#launcher-site-filter")!;
    filter.focus();
    search(filter, "s1");
    filter.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    expect(document.activeElement).toBe(filter);
    const chrome = document.createElement("header");
    document.body.append(chrome);
    chrome.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    expect(document.activeElement).not.toBe(filter);
    expect(filter.value).toBe("s1");
    expect(names(host)).toEqual(["s1"]);
  });

  test("filtering keeps arrow navigation and Escape on a row leaves its query alone", async () => {
    const { host, sites } = setup(Array.from({ length: 9 }, (_, i) => row(`s${i}`)));
    await sites.reload();
    const filter = host.querySelector<HTMLInputElement>("#launcher-site-filter")!;
    filter.focus();
    search(filter, "s");
    key(filter, "ArrowDown");
    const buttons = host.querySelectorAll<HTMLButtonElement>(".launcher__site-open");
    expect(document.activeElement).toBe(buttons[0]);
    key(buttons[0], "ArrowDown");
    expect(document.activeElement).toBe(buttons[1]);
    key(buttons[1], "ArrowUp");
    expect(document.activeElement).toBe(buttons[0]);
    expect(key(buttons[0], "Escape").defaultPrevented).toBe(false);
    expect(filter.value).toBe("s");
  });

  test("a missing row says so and offers Locate… at rest", async () => {
    const { host, deps, sites } = setup([row("gone", { status: { kind: "Missing" } })]);
    await sites.reload();
    const site = host.querySelector(".launcher__site")!;
    expect(site.getAttribute("data-status")).toBe("missing");
    expect(site.querySelector(".launcher__site-loc")!.textContent).toBe("Can’t find this folder");
    site.querySelector<HTMLButtonElement>(".launcher__site-locate")!.click();
    await flush();
    expect(deps.locate).toHaveBeenCalledWith("/Users/a/Sites/gone");
  });

  test("an unmounted drive names the drive", async () => {
    const { host, sites } = setup([row("old", { status: { kind: "Unmounted", volume: "Archive" } })]);
    await sites.reload();
    expect(host.querySelector(".launcher__site-loc")!.textContent).toBe("On “Archive”, not connected");
  });

  test("clicking a row opens the site and shows progress on that row", async () => {
    const { host, deps, sites } = setup([row("blog")]);
    await sites.reload();
    host.querySelector<HTMLButtonElement>(".launcher__site-open")!.click();
    expect(host.querySelector(".launcher__site")!.hasAttribute("data-opening")).toBe(true);
    await flush();
    expect(deps.open).toHaveBeenCalledWith("/Users/a/Sites/blog");
  });

  test("the row menu removes a site", async () => {
    const { host, deps, sites } = setup([row("blog")]);
    await sites.reload();
    const more = host.querySelector<HTMLButtonElement>(".launcher__site-more")!;
    expect(more.getAttribute("aria-label")).toBe("More for blog");
    more.click();
    expect(more.getAttribute("aria-expanded")).toBe("true");
    document.querySelector<HTMLElement>('.ctx-menu [data-action="remove"]')!.click();
    await flush();
    expect(deps.remove).toHaveBeenCalledWith("/Users/a/Sites/blog");
    expect(deps.list).toHaveBeenCalledTimes(2);
  });

  test("a click anywhere outside closes the row menu", async () => {
    const { host, sites } = setup([row("blog")]);
    document.body.insertAdjacentHTML("beforeend", '<header class="bar" data-tauri-drag-region></header>');
    await sites.reload();
    const more = host.querySelector<HTMLButtonElement>(".launcher__site-more")!;
    more.click();
    expect(document.querySelector(".ctx-menu")).not.toBeNull();
    await flush(); // the primitive arms its outside listener on the next tick
    document.querySelector(".bar")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    expect(document.querySelector(".ctx-menu")).toBeNull();
    expect(more.getAttribute("aria-expanded")).toBe("false");
  });

  test("Locate… on a non-site folder says why", async () => {
    const { host, deps, sites } = setup([row("gone", { status: { kind: "Missing" } })]);
    (deps.locate as ReturnType<typeof vi.fn>).mockResolvedValue({ kind: "NotASite", name: "Downloads" });
    await sites.reload();
    host.querySelector<HTMLButtonElement>(".launcher__site-locate")!.click();
    await flush();
    expect(deps.setStatus).toHaveBeenCalledWith(
      "“Downloads” isn’t a moss site. Choose the folder your site moved to.",
      "error",
    );
  });
});

describe("when a site was last opened", () => {
  test("reads as today, yesterday, a date, or a date with its year", () => {
    expect(whenLabel("2026-10-28T08:00:00.000Z", NOW)).toBe("Today");
    expect(whenLabel("2026-10-27T08:00:00.000Z", NOW)).toBe("Yesterday");
    expect(whenLabel("2026-10-17T08:00:00.000Z", NOW)).toBe("Oct 17");
    expect(whenLabel("2025-10-17T08:00:00.000Z", NOW)).toBe("Oct 17, 2025");
    expect(whenLabel("", NOW)).toBe("");
  });
});
