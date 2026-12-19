/**
 * Tests for the mobile-menu accessibility state theme.ts maintains:
 * aria-expanded on the hamburger, and `inert` on the closed `.nav-links` so
 * its invisible links leave the tab order (WCAG 4.1.2 / 2.4.7 / 2.4.3,
 * a hidden-menu keyboard-focus regression caught on the desktop app).
 *
 * jsdom has no style queries, so "do site.css's sheet rules apply" is
 * simulated by setting the marker they set, `--_nav-sheet: on`, inline on
 * `.nav-links`; the real cascade is covered by the nav-menu-sheet and
 * nav-mobile render gates.
 */

import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

let sheetOn = false;

/** Whether the sheet rules apply; `set` changes it and `fire` is the resize. */
function sheetRules(initial: boolean): { set(on: boolean): void; fire(): void } {
  sheetOn = initial;
  return {
    set: (on) => {
      sheetOn = on;
      document.querySelector<HTMLElement>(".nav-links")?.style.setProperty("--_nav-sheet", on ? "on" : "");
    },
    fire: () => window.dispatchEvent(new Event("resize")),
  };
}

function renderNav(): { navLinks: HTMLElement; button: HTMLElement } {
  document.body.innerHTML = `
    <header><button class="mobile-menu-button" onclick="toggleMobileMenu()" aria-label="Menu" aria-expanded="false" aria-controls="nav-links"></button></header>
    <div class="nav-links" id="nav-links"><a href="/about/">About</a><a href="/work/">Work</a></div>
  `;
  const navLinks = document.querySelector<HTMLElement>(".nav-links")!;
  if (sheetOn) navLinks.style.setProperty("--_nav-sheet", "on");
  return {
    navLinks,
    button: document.querySelector<HTMLElement>(".mobile-menu-button")!,
  };
}

// Each load registers document listeners that outlive the module; drop them so
// an earlier test's copy of theme.ts cannot act on this test's DOM.
type Registered = [EventTarget, string, EventListenerOrEventListenerObject, boolean | AddEventListenerOptions | undefined];
const registered: Registered[] = [];

async function loadTheme(): Promise<void> {
  vi.resetModules();
  for (const target of [document, window]) {
    const add = target.addEventListener.bind(target);
    vi.spyOn(target, "addEventListener").mockImplementation(
      (type: string, fn: EventListenerOrEventListenerObject, opts?: boolean | AddEventListenerOptions) => {
        registered.push([target, type, fn, opts]);
        add(type, fn, opts);
      },
    );
  }
  await import("../theme");
}

beforeEach(() => {
  document.body.innerHTML = "";
  document.documentElement.style.overflow = "";
  delete (window as { __mossPageScroll?: unknown }).__mossPageScroll;
});

afterEach(() => {
  vi.restoreAllMocks();
  for (const [target, type, fn, opts] of registered.splice(0)) target.removeEventListener(type, fn, opts);
});

describe("mobile menu — under the mobile breakpoint", () => {
  beforeEach(() => {
    sheetRules(true);
  });

  test("closed on load is inert", async () => {
    const { navLinks } = renderNav();
    await loadTheme();
    expect(navLinks.inert).toBe(true);
  });

  test("toggling open clears inert and sets aria-expanded", async () => {
    const { navLinks, button } = renderNav();
    await loadTheme();

    window.toggleMobileMenu();

    expect(navLinks.classList.contains("mobile-open")).toBe(true);
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(navLinks.inert).toBe(false);
  });

  test("toggling closed again restores inert and aria-expanded", async () => {
    const { navLinks, button } = renderNav();
    await loadTheme();

    window.toggleMobileMenu();
    window.toggleMobileMenu();

    expect(navLinks.classList.contains("mobile-open")).toBe(false);
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(navLinks.inert).toBe(true);
  });

  test("clicking outside closes the menu and resets aria-expanded/inert", async () => {
    const { navLinks, button } = renderNav();
    document.body.appendChild(document.createElement("main")); // an outside target
    await loadTheme();

    window.toggleMobileMenu(); // open it
    expect(navLinks.inert).toBe(false);

    document.querySelector("main")!.dispatchEvent(new MouseEvent("click", { bubbles: true }));

    expect(navLinks.classList.contains("mobile-open")).toBe(false);
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(navLinks.inert).toBe(true);
  });
  test("following a same-page #anchor link inside the menu closes it and releases the scroll lock", async () => {
    const { navLinks, button } = renderNav();
    const link = document.createElement("a");
    link.href = "#subscribe";
    navLinks.appendChild(link);
    await loadTheme();

    window.toggleMobileMenu();
    link.dispatchEvent(new MouseEvent("click", { bubbles: true }));

    expect(navLinks.classList.contains("mobile-open")).toBe(false);
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(document.documentElement.style.overflow).toBe("");
  });

  test("a click inside the menu that is not on a link leaves it open", async () => {
    const { navLinks } = renderNav();
    await loadTheme();

    window.toggleMobileMenu();
    navLinks.dispatchEvent(new MouseEvent("click", { bubbles: true }));

    expect(navLinks.classList.contains("mobile-open")).toBe(true);
  });
});

describe("mobile menu — keyboard, focus and scroll lock", () => {
  beforeEach(() => {
    sheetRules(true);
    document.documentElement.style.overflow = "";
  });

  test("opening focuses the first link, locks page scroll and keeps the button name", async () => {
    const { button } = renderNav();
    await loadTheme();

    window.toggleMobileMenu();

    expect(document.activeElement).toBe(document.querySelector(".nav-links a"));
    expect(document.documentElement.style.overflow).toBe("hidden");
    expect(button.getAttribute("aria-label")).toBe("Menu");
  });

  test("Escape closes the menu and puts focus back on the button", async () => {
    const { navLinks, button } = renderNav();
    await loadTheme();
    window.toggleMobileMenu();

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));

    expect(navLinks.classList.contains("mobile-open")).toBe(false);
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(button.getAttribute("aria-label")).toBe("Menu");
    expect(document.activeElement).toBe(button);
    expect(document.documentElement.style.overflow).toBe("");
  });

  test("Escape with the menu closed leaves focus alone", async () => {
    const { button } = renderNav();
    await loadTheme();
    const link = document.querySelector<HTMLElement>(".nav-links a")!;
    link.focus();

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));

    expect(document.activeElement).toBe(link);
    expect(document.activeElement).not.toBe(button);
  });
});

describe("mobile menu — sharing the page scroll lock", () => {
  test("closing the menu leaves another holder's lock in place", async () => {
    sheetRules(true);
    renderNav();
    await loadTheme();
    const { holdPageScroll } = await import("../viewport");
    holdPageScroll("search", true);

    window.toggleMobileMenu();
    window.toggleMobileMenu();
    expect(document.documentElement.style.overflow).toBe("hidden");

    holdPageScroll("search", false);
    expect(document.documentElement.style.overflow).toBe("");
  });

  test("a morph that drops the open class releases the menu's lock", async () => {
    sheetRules(true);
    const { navLinks } = renderNav();
    await loadTheme();
    window.toggleMobileMenu();
    navLinks.classList.remove("mobile-open");

    document.dispatchEvent(new Event("moss-morph-patched"));

    expect(document.documentElement.style.overflow).toBe("");
  });
});

describe("mobile menu — crossing the breakpoint while open", () => {
  test("widening past the breakpoint closes the sheet and releases the scroll lock", async () => {
    const media = sheetRules(true);
    const { navLinks, button } = renderNav();
    await loadTheme();
    window.toggleMobileMenu();
    expect(document.documentElement.style.overflow).toBe("hidden");

    media.set(false);
    media.fire();

    expect(navLinks.classList.contains("mobile-open")).toBe(false);
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(document.documentElement.style.overflow).toBe("");
    expect(navLinks.inert).toBe(false);
  });
});

describe("mobile menu — above the mobile breakpoint", () => {
  beforeEach(() => {
    sheetRules(false); // .nav-links is the plain, always-visible row
  });

  test("never inert, even while closed", async () => {
    const { navLinks } = renderNav();
    await loadTheme();
    expect(navLinks.inert).toBe(false);
  });

  test("toggling (e.g. a stray call) still never sets inert", async () => {
    const { navLinks } = renderNav();
    await loadTheme();

    window.toggleMobileMenu();
    expect(navLinks.inert).toBe(false);

    window.toggleMobileMenu();
    expect(navLinks.inert).toBe(false);
  });
});
