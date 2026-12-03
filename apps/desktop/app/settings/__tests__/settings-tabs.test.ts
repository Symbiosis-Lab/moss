/**
 * Unit tests for SettingsTabs
 *
 * Tests the flat, site-only rail (app scope lives in the launcher settings form, so the modal
 * carries no scope groups), item selection, status dots, keyboard
 * navigation, and cleanup.
 *
 * The 'services' tab is labelled "Site" (rename, not a split);
 * the internal section id stays 'services'.
 */

import { packageDir } from "../../../../../scripts/asset-aliases.mjs";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { SettingsTabs, SETTINGS_TABS } from "../settings-tabs";

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


describe("SETTINGS_TABS export", () => {
  it("SETTINGS_TABS contains the canonical tabs in order", () => {
    expect(SETTINGS_TABS.map(t => t.id)).toEqual([
      'deployment',
      'services',
      'ai',
      'analytics',
      'email',
      'forms',
      // Every channel's account, once a channel is added.
      'channel-accounts',
      // 'channels' is the install catalog (plugins + themes) — kept LAST so
      // its circle sits below the list it grows (variant 'catalog').
      'channels',
    ]);
  });

  it("does not contain an editor tab (app scope lives in the launcher settings form)", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'editor')).toBeUndefined();
  });

  it("Deployment has a status dot", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'deployment')?.hasDot).toBe(true);
  });

  it("the Subscribers tab has a lamp, for a newsletter service that stopped", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'email')?.hasDot).toBe(true);
  });

  it("the email tab is labelled 'Subscribers'", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'email')?.label).toBe('Subscribers');
  });

  it("the services tab is labelled 'Site'", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'services')?.label).toBe('Site');
  });

  it("Site, Analytics, Channels do not have status dots", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'services')?.hasDot).toBe(false);
    expect(SETTINGS_TABS.find(t => t.id === 'analytics')?.hasDot).toBe(false);
    expect(SETTINGS_TABS.find(t => t.id === 'channels')?.hasDot).toBe(false);
  });

  it("does not contain a moss tab", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'moss')).toBeUndefined();
  });

  it("does not contain overview or deploy tabs", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'overview')).toBeUndefined();
    expect(SETTINGS_TABS.find(t => t.id === 'deploy')).toBeUndefined();
  });

  it("does not contain plugin-catalog tab", () => {
    expect(SETTINGS_TABS.find(t => t.id === 'plugin-catalog')).toBeUndefined();
  });
});

describe("SettingsTabs", () => {
  let container: HTMLElement;
  let onSelect: ReturnType<typeof vi.fn>;
  let tabs: SettingsTabs;

  beforeEach(() => {
    document.body.innerHTML = "";
    container = document.createElement("div");
    document.body.appendChild(container);
    onSelect = vi.fn();
    tabs = new SettingsTabs(onSelect);
  });

  afterEach(() => {
    tabs.destroy();
    document.body.innerHTML = "";
    vi.clearAllMocks();
  });

  describe("render", () => {
    it("should render tabs DOM into the container", () => {
      tabs.render(container);

      const tabsEl = container.querySelector(".moss-settings-tabs");
      expect(tabsEl).not.toBeNull();
    });

    it("renders one tab item per SETTINGS_TABS entry", () => {
      tabs.render(container);

      const items = container.querySelectorAll(".moss-settings-tabs-item");
      // Pin to the imported const, not a hardcoded literal, so adding/removing
      // a tab updates the assertion automatically.
      expect(items.length).toBe(SETTINGS_TABS.length);

      const itemTexts = Array.from(items).map((el) => el.textContent?.trim());
      for (const tab of SETTINGS_TABS.filter(t => t.variant !== 'catalog')) {
        // Every SECTION row shows its localized label as visible text.
        expect(itemTexts.some(t => t?.startsWith(tab.label))).toBe(true);
      }
    });

    it("the catalog is a glyph-only circle, named in words for anyone who can't see it", () => {
      tabs.render(container);
      const catalog = container.querySelector(".moss-settings-tabs-item--catalog") as HTMLElement;
      const label = SETTINGS_TABS.find(t => t.variant === 'catalog')!.label;

      // A bare plus, no visible text — the shape is what separates it from a
      // section row, so no divider is drawn above it.
      expect(catalog.querySelector("svg")).not.toBeNull();
      expect(catalog.textContent?.trim()).toBe("");
      expect(catalog.querySelector(".moss-settings-tabs-item-label")).toBeNull();

      // ...but never a MUTE plus: the tooltip and the accessible name both
      // carry it, and the tooltip is the portal system, never `title=`.
      expect(catalog.getAttribute("aria-label")).toBe(label);
      expect(catalog.dataset.tooltip).toBe(label);
      expect(label).toBe("Install plugin");
      expect(catalog.getAttribute("title")).toBeNull();

      // Structurally still a tab: it selects a section of THIS modal, so the
      // arrow walk reaches it and it can carry the selected fill.
      expect(catalog.getAttribute("role")).toBe("tab");
      expect(catalog.dataset.sectionId).toBe("channels");
    });

    it("renders a flat rail — no scope-group wrappers or labels", () => {
      tabs.render(container);
      // There is no group machinery: tabs are direct children of
      // the tablist, so the a11y tree owns only tabs.
      expect(container.querySelector(".moss-settings-tabs-group")).toBeNull();
      expect(container.querySelector(".moss-settings-tabs .moss-settings-section-title")).toBeNull();
      const items = container.querySelectorAll(".moss-settings-tabs > .moss-settings-tabs-item");
      expect(items.length).toBe(SETTINGS_TABS.length);
    });

    it("ensureItem adds a plugin row above the catalog, and renames it in place", () => {
      tabs.render(container);

      tabs.ensureItem("ipfs", "IPFS");
      const rows = () =>
        Array.from(container.querySelectorAll(".moss-settings-tabs > .moss-settings-tabs-item"));

      expect(rows().length).toBe(SETTINGS_TABS.length + 1);
      const ids = rows().map((el) => (el as HTMLElement).dataset.sectionId);
      // Above the catalog, which stays last: it grows the list it sits under.
      expect(ids.at(-1)).toBe("channels");
      expect(ids.at(-2)).toBe("ipfs");

      // A plugin that changed its display name renames the row rather than
      // leaving two.
      tabs.ensureItem("ipfs", "IPFS Pinning");
      expect(rows().length).toBe(SETTINGS_TABS.length + 1);
      expect(
        container.querySelector('[data-section-id="ipfs"] .moss-settings-tabs-item-label')
          ?.textContent
      ).toBe("IPFS Pinning");
    });

    it("ends with the App Settings button — a non-tab button that fronts the launcher settings", () => {
      // The action is injected (settings-tabs may not import bindings.ts —
      // depcruise interim-bindings-tauri-importers); app.ts wires the command.
      const openAppSettings = vi.fn();
      tabs.destroy();
      tabs = new SettingsTabs(onSelect, openAppSettings);
      tabs.render(container);
      const bridge = container.querySelector(".moss-settings-tabs-bridge") as HTMLButtonElement;
      expect(bridge).not.toBeNull();
      // Last child of the RAIL and a SIBLING of the tablist, never inside it:
      // a tablist's children are tabs, and this one isn't.
      const rail = container.querySelector(".moss-settings-rail") as HTMLElement;
      expect(bridge.parentElement).toBe(rail);
      expect(rail.lastElementChild).toBe(bridge);
      expect(bridge.closest('[role="tablist"]')).toBeNull();
      // Reads as a button, not a link: it opens another window rather than
      // selecting a section of this modal.
      expect(bridge.classList.contains("moss-btn")).toBe(true);
      expect(bridge.classList.contains("moss-btn-secondary")).toBe(true);
      expect(bridge.classList.contains("moss-link--subtle")).toBe(false);
      expect(bridge.getAttribute("role")).toBeNull();
      expect(bridge.dataset.sectionId).toBeUndefined();
      expect(bridge.querySelector(".moss-settings-tabs-bridge-label")?.textContent)
        .toBe("App Settings");
      // The trailing mark says "this leaves the modal" and is decoration only.
      const go = bridge.querySelector(".moss-settings-tabs-bridge-go") as HTMLElement;
      expect(go.getAttribute("aria-hidden")).toBe("true");

      bridge.click();
      expect(openAppSettings).toHaveBeenCalledTimes(1);
    });

    it("should NOT render Appearance in tabs", () => {
      tabs.render(container);

      const items = container.querySelectorAll(".moss-settings-tabs-item");
      const itemTexts = Array.from(items).map((el) => el.textContent?.trim());

      expect(itemTexts).not.toContain("Appearance");
    });

    it("should NOT render Identity or Domain items", () => {
      tabs.render(container);

      const items = container.querySelectorAll(".moss-settings-tabs-item");
      const itemTexts = Array.from(items).map((el) => el.textContent?.trim());

      expect(itemTexts).not.toContain("Identity");
      expect(itemTexts).not.toContain("Domain");
    });

    it("should NOT render the moss tab", () => {
      tabs.render(container);

      const mossItem = container.querySelector("[data-section-id='moss']");
      expect(mossItem).toBeNull();
    });

    it("should NOT render overview or deploy tabs", () => {
      tabs.render(container);

      expect(container.querySelector("[data-section-id='overview']")).toBeNull();
      expect(container.querySelector("[data-section-id='deploy']")).toBeNull();
    });

    it("should NOT render plugin-catalog tab", () => {
      tabs.render(container);

      expect(container.querySelector("[data-section-id='plugin-catalog']")).toBeNull();
    });

    it("should render status dot for Deployment item", () => {
      tabs.render(container);

      const deploymentItem = container.querySelector("[data-section-id='deployment']");
      const dot = deploymentItem?.querySelector(".moss-settings-tabs-dot");

      expect(dot).not.toBeNull();
    });

    it("should not render status dot for the Site item", () => {
      tabs.render(container);

      const servicesItem = container.querySelector("[data-section-id='services']");
      const dot = servicesItem?.querySelector(".moss-settings-tabs-dot");

      expect(dot).toBeNull();
    });
  });

  describe("item selection", () => {
    it("should call onSelect callback when an item is clicked", () => {
      tabs.render(container);

      const deploymentItem = container.querySelector(
        "[data-section-id='deployment']"
      ) as HTMLElement;

      deploymentItem.click();

      expect(onSelect).toHaveBeenCalledWith("deployment");
    });

    it("should call onSelect with correct id for channels item", () => {
      tabs.render(container);

      const channelsItem = container.querySelector(
        "[data-section-id='channels']"
      ) as HTMLElement;

      channelsItem.click();

      expect(onSelect).toHaveBeenCalledWith("channels");
    });
  });

  describe("setActiveItem", () => {
    it("should add .active class to the specified item", () => {
      tabs.render(container);
      tabs.setActiveItem("deployment");

      const deploymentItem = container.querySelector("[data-section-id='deployment']");
      expect(deploymentItem?.classList.contains("active")).toBe(true);
    });

    it("should remove .active class from previously active item", () => {
      tabs.render(container);
      tabs.setActiveItem("deployment");
      tabs.setActiveItem("services");

      const deploymentItem = container.querySelector("[data-section-id='deployment']");
      const servicesItem = container.querySelector("[data-section-id='services']");

      expect(deploymentItem?.classList.contains("active")).toBe(false);
      expect(servicesItem?.classList.contains("active")).toBe(true);
    });

    it("should handle setting active item to unknown id gracefully", () => {
      tabs.render(container);

      // Should not throw
      expect(() => tabs.setActiveItem("nonexistent")).not.toThrow();
    });
  });

  describe("updateDot", () => {
    const dotIn = (c: HTMLElement) =>
      c.querySelector("[data-section-id='deployment'] .moss-settings-tabs-dot");

    it("paints the lamp state class and names it in words", () => {
      tabs.render(container);
      tabs.updateDot("deployment", "current");

      const dot = dotIn(container);
      expect(dot?.classList.contains("moss-settings-tabs-dot--current")).toBe(true);
      // An 8px dot is not a hover target and says nothing to a screen
      // reader — the tab carries the tooltip, the dot the accessible name.
      const item = container.querySelector("[data-section-id='deployment']");
      expect(item?.getAttribute("data-tooltip")).toContain("—");
      expect(dot?.getAttribute("role")).toBe("img");
      expect(dot?.getAttribute("aria-label")).toBeTruthy();
    });

    it("replaces the previous state when updating", () => {
      tabs.render(container);
      tabs.updateDot("deployment", "current");
      tabs.updateDot("deployment", "attention");

      const dot = dotIn(container);
      expect(dot?.classList.contains("moss-settings-tabs-dot--current")).toBe(false);
      expect(dot?.classList.contains("moss-settings-tabs-dot--attention")).toBe(true);
    });

    it("none removes the mark, its words, and its accessible name", () => {
      tabs.render(container);
      tabs.updateDot("deployment", "attention");
      tabs.updateDot("deployment", "none");

      const dot = dotIn(container);
      expect(dot?.classList.contains("moss-settings-tabs-dot--none")).toBe(true);
      expect(dot?.getAttribute("aria-label")).toBeNull();
      const item = container.querySelector("[data-section-id='deployment']");
      expect(item?.getAttribute("data-tooltip")).toBeNull();
    });

    it("should no-op for unknown id (updateDot on non-dot tab)", () => {
      tabs.render(container);

      expect(() => tabs.updateDot("services", "current")).not.toThrow();
    });
  });

  describe("roving tabindex", () => {
    it("all items have tabindex=-1 after render (none visible until setAvailable)", () => {
      tabs.render(container);

      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item")
      ) as HTMLElement[];

      for (const item of items) {
        expect(item.getAttribute("tabindex")).toBe("-1");
      }
    });
  });

  describe("destroy", () => {
    it("should remove all tabs DOM", () => {
      tabs.render(container);

      expect(container.querySelector(".moss-settings-tabs")).not.toBeNull();

      tabs.destroy();

      expect(container.querySelector(".moss-settings-tabs")).toBeNull();
    });

    it("should be safe to call destroy multiple times", () => {
      tabs.render(container);
      tabs.destroy();

      expect(() => tabs.destroy()).not.toThrow();
    });
  });

  it('pill highlight has gutter from sidebar edges', async () => {
    const host = document.createElement('div');
    host.innerHTML = `
      <div class="moss-settings-rail">
        <div class="moss-settings-tabs">
          <div class="moss-settings-tabs-item active" tabindex="0">Publishing</div>
        </div>
      </div>
    `;
    document.body.appendChild(host);

    const sidebar = host.querySelector('.moss-settings-tabs') as HTMLElement;
    const item = host.querySelector('.moss-settings-tabs-item') as HTMLElement;

    // jsdom does not resolve external stylesheet-derived computed styles,
    // so we verify the gutter via a plain-text check of the CSS source.
    const fs = await import('fs');
    const path = await import('path');
    const cssPath = UI + "/style.css";
    const cssText = fs.readFileSync(cssPath, 'utf8');

    // The gutter lives on the RAIL (the outer box that owns width + padding);
    // the tablist inside it is a plain column.
    const railBlockMatch = cssText.match(/\.moss-settings-rail\s*\{([^}]*)\}/);
    expect(railBlockMatch).not.toBeNull();
    expect(railBlockMatch![1]).toContain('--moss-settings-sidebar-gutter');

    // The item itself sits inside that gutter (no margins assumed).
    expect(item.parentElement).toBe(sidebar);

    host.remove();
  });
});

describe("availability and roving tabindex", () => {
  let container: HTMLElement;
  let tabs: SettingsTabs;

  beforeEach(() => {
    document.body.innerHTML = "";
    container = document.createElement("div");
    document.body.appendChild(container);
    tabs = new SettingsTabs(vi.fn());
    tabs.render(container);
  });

  afterEach(() => {
    tabs.destroy();
    document.body.innerHTML = "";
  });

  it("renders every item with .hidden class by default", () => {
    const items = container.querySelectorAll(".moss-settings-tabs-item");
    expect(items.length).toBe(SETTINGS_TABS.length);
    for (const item of items) {
      expect(item.classList.contains("hidden")).toBe(true);
      expect(item.getAttribute("tabindex")).toBe("-1");
    }
  });

  it("setAvailable(id, true) reveals the item and grants tabindex=0 if no item was focusable", () => {
    tabs.setAvailable("analytics", true);
    const item = container.querySelector('[data-section-id="analytics"]') as HTMLElement;
    expect(item.classList.contains("hidden")).toBe(false);
    expect(item.getAttribute("tabindex")).toBe("0");
  });

  it("setAvailable on a second item leaves the first as the focusable one", () => {
    tabs.setAvailable("deployment", true);
    tabs.setAvailable("analytics", true);
    const deploy = container.querySelector('[data-section-id="deployment"]') as HTMLElement;
    const analytics = container.querySelector('[data-section-id="analytics"]') as HTMLElement;
    expect(deploy.getAttribute("tabindex")).toBe("0");
    expect(analytics.getAttribute("tabindex")).toBe("-1");
  });

  it("setAvailable(id, false) hides the item; if it was focusable, tabindex moves to the next visible", () => {
    tabs.setAvailable("deployment", true);
    tabs.setAvailable("analytics", true);
    tabs.setAvailable("deployment", false);

    const deploy = container.querySelector('[data-section-id="deployment"]') as HTMLElement;
    const analytics = container.querySelector('[data-section-id="analytics"]') as HTMLElement;
    expect(deploy.classList.contains("hidden")).toBe(true);
    expect(deploy.getAttribute("tabindex")).toBe("-1");
    expect(analytics.getAttribute("tabindex")).toBe("0");
  });

  it("setAvailable(id, false) on the last visible leaves no focusable item", () => {
    tabs.setAvailable("deployment", true);
    tabs.setAvailable("deployment", false);
    const items = Array.from(
      container.querySelectorAll(".moss-settings-tabs-item")
    ) as HTMLElement[];
    for (const item of items) {
      expect(item.getAttribute("tabindex")).toBe("-1");
    }
  });

  it("setAvailable on unknown id is a no-op", () => {
    expect(() => tabs.setAvailable("not-a-tab", true)).not.toThrow();
  });

  it("setAvailable(id, false) on an already-hidden item does not change roving-tabindex state", () => {
    // Set up: deployment is visible with tabindex=0; analytics is hidden
    tabs.setAvailable("deployment", true);
    // Manually clear all tabindex=0 to simulate the edge case
    const items = Array.from(
      container.querySelectorAll(".moss-settings-tabs-item")
    ) as HTMLElement[];
    items.forEach((item) => item.setAttribute("tabindex", "-1"));

    // No-op call: should not promote any item to tabindex=0
    tabs.setAvailable("analytics", false);

    for (const item of items) {
      expect(item.getAttribute("tabindex")).toBe("-1");
    }
  });

  it("keyboard ArrowDown skips hidden items", () => {
    tabs.setAvailable("deployment", true);
    tabs.setAvailable("analytics", true);
    // 'services' and 'channels' are still hidden between deployment and analytics

    const deploy = container.querySelector('[data-section-id="deployment"]') as HTMLElement;
    deploy.focus();
    const event = new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true });
    container.querySelector(".moss-settings-tabs")!.dispatchEvent(event);

    const analytics = container.querySelector('[data-section-id="analytics"]') as HTMLElement;
    expect(analytics.getAttribute("tabindex")).toBe("0");
    expect(deploy.getAttribute("tabindex")).toBe("-1");
  });
});
