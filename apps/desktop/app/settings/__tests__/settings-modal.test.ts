/**
 * Unit tests for SettingsModal
 *
 * Tests modal lifecycle: open/close, backdrop click, escape key, section switching,
 * event bus emissions, and cleanup.
 *
 * Canonical section IDs: 'deployment', 'channels', 'services', etc.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

// Use vi.hoisted() for mock variables referenced in vi.mock() factories
const { mockEmit, mockOn } = vi.hoisted(() => ({
  mockEmit: vi.fn(),
  mockOn: vi.fn().mockReturnValue(vi.fn()),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { emit: mockEmit, on: mockOn },
  Events: {
    SETTINGS_MODAL_OPENED: "settings-modal:opened",
    SETTINGS_MODAL_CLOSED: "settings-modal:closed",
  },
}));

import { SettingsModal } from "../settings-modal";
import { setLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { initTooltips, destroyTooltips } from "@symbiosis-lab/moss-ui/ui/components/tooltip";
import type { SettingsSection } from "../sections/base-section";

/** Helper to create a mock SettingsSection */
function createMockSection(id: string): SettingsSection & { mount: ReturnType<typeof vi.fn>; unmount: ReturnType<typeof vi.fn>; refresh: ReturnType<typeof vi.fn> } {
  return {
    id,
    mount: vi.fn().mockResolvedValue(undefined),
    unmount: vi.fn(),
    refresh: vi.fn().mockResolvedValue(undefined),
  };
}

describe("SettingsModal", () => {
  let modal: SettingsModal;

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
  });

  afterEach(() => {
    modal?.destroy();
    document.body.innerHTML = "";
  });

  it("renames a plugin's own tab when the language changes", () => {
    modal = new SettingsModal();
    let label = "Shop";
    modal.registerSection({ ...createMockSection("shop"), get tabLabel() { return label; } });
    const tab = () => document.querySelector("#moss-settings-tab-shop")!.textContent;
    expect(tab()).toBe("Shop");
    label = "商店";
    setLocale("zh-hans");
    expect(tab()).toBe("商店");
    setLocale("en");
  });

  describe("constructor", () => {
    it("should create modal DOM structure and append to document.body", () => {
      modal = new SettingsModal();

      expect(document.querySelector(".moss-modal-backdrop")).not.toBeNull();
      expect(document.querySelector(".moss-modal--settings")).not.toBeNull();
    });

    it("should create a modal with tabs and content areas", () => {
      modal = new SettingsModal();

      const modalEl = document.querySelector(".moss-modal--settings");
      const tabs = modalEl?.querySelector(".moss-settings-tabs");
      const content = modalEl?.querySelector(".moss-settings-content");

      expect(tabs).not.toBeNull();
      expect(content).not.toBeNull();
    });

  });

  describe("open", () => {
    it("should show the modal and backdrop with .visible class", async () => {
      modal = new SettingsModal();
      await modal.open();

      const backdrop = document.querySelector(".moss-modal-backdrop");
      const modalEl = document.querySelector(".moss-modal--settings");

      expect(backdrop?.classList.contains("visible")).toBe(true);
      expect(modalEl?.classList.contains("visible")).toBe(true);
    });

    it("should emit SETTINGS_MODAL_OPENED event", async () => {
      modal = new SettingsModal();
      await modal.open();

      expect(mockEmit).toHaveBeenCalledWith("settings-modal:opened", {});
    });

    it("should set isOpen to true", async () => {
      modal = new SettingsModal();

      expect(modal.isOpen()).toBe(false);

      await modal.open();

      expect(modal.isOpen()).toBe(true);
    });

    it("should activate specified section when opened with canonical section id", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");

      expect(section.mount).toHaveBeenCalled();
    });

    it("should not open again if already open", async () => {
      modal = new SettingsModal();
      await modal.open();
      mockEmit.mockClear();

      await modal.open();

      // Should not emit again
      expect(mockEmit).not.toHaveBeenCalledWith("settings-modal:opened", {});
    });

    it("opens the asked section when already open", async () => {
      modal = new SettingsModal();
      const deployment = createMockSection("deployment");
      const email = createMockSection("email");
      modal.registerSection(deployment);
      modal.registerSection(email);
      await modal.open("deployment");

      await modal.open("email");

      expect(email.mount).toHaveBeenCalled();
      expect(modal.isOpen()).toBe(true);
    });

    it("should fall back to the default 'deployment' section when opened with no section id", async () => {
      modal = new SettingsModal();
      const deployment = createMockSection("deployment");
      const services = createMockSection("services");
      modal.registerSection(deployment);
      modal.registerSection(services);

      await modal.open();

      expect(deployment.mount).toHaveBeenCalled();
      expect(services.mount).not.toHaveBeenCalled();
    });

    it("should prefer 'deployment' as the default even when it was not registered first", async () => {
      // Regression test: reinitializeSettingsForFolder() (app.ts) unregisters
      // then re-registers 'deployment' on every folder switch, and Map
      // re-insertion moves a key to the end of iteration order — so a
      // "first registered wins" default would silently drift to 'channels'
      // after the first folder switch. The default must be chosen by id,
      // not by Map order.
      modal = new SettingsModal();
      const channels = createMockSection("channels");
      const deployment = createMockSection("deployment");
      modal.registerSection(channels);
      modal.registerSection(deployment);

      await modal.open();

      expect(deployment.mount).toHaveBeenCalled();
      expect(channels.mount).not.toHaveBeenCalled();
    });

    it("should fall back to the default 'deployment' section when opened with an unknown section id", async () => {
      modal = new SettingsModal();
      const deployment = createMockSection("deployment");
      modal.registerSection(deployment);

      await modal.open("nonexistent");

      expect(deployment.mount).toHaveBeenCalled();
    });

    it("should fall back to the default section (not re-activate the previously active one) when reopened with no section id", async () => {
      modal = new SettingsModal();
      const deployment = createMockSection("deployment");
      const services = createMockSection("services");
      modal.registerSection(deployment);
      modal.registerSection(services);

      await modal.open("services");
      modal.close();
      services.mount.mockClear();

      await modal.open();

      // close() nulls activeSectionId today, so this currently falls back to
      // the default section rather than re-opening "services" — this test
      // documents that behavior and should be updated if close() is ever
      // changed to remember the last active section.
      expect(deployment.mount).toHaveBeenCalled();
    });

    it("should leave the panel unmounted when no sections are registered", async () => {
      const callback = vi.fn();
      modal = new SettingsModal({ onSectionActivated: callback });

      await modal.open();

      expect(callback).not.toHaveBeenCalled();
    });
  });

  describe("close", () => {
    it("should hide the modal and backdrop by removing .visible class", async () => {
      modal = new SettingsModal();
      await modal.open();
      modal.close();

      const backdrop = document.querySelector(".moss-modal-backdrop");
      const modalEl = document.querySelector(".moss-modal--settings");

      expect(backdrop?.classList.contains("visible")).toBe(false);
      expect(modalEl?.classList.contains("visible")).toBe(false);
    });

    it("should emit SETTINGS_MODAL_CLOSED event", async () => {
      modal = new SettingsModal();
      await modal.open();
      mockEmit.mockClear();

      modal.close();

      expect(mockEmit).toHaveBeenCalledWith("settings-modal:closed", {});
    });

    it("should set isOpen to false", async () => {
      modal = new SettingsModal();
      await modal.open();
      modal.close();

      expect(modal.isOpen()).toBe(false);
    });

    it("should unmount the active section", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");
      modal.close();

      expect(section.unmount).toHaveBeenCalled();
    });

    it("should not close if not open", () => {
      modal = new SettingsModal();
      mockEmit.mockClear();

      modal.close();

      expect(mockEmit).not.toHaveBeenCalledWith("settings-modal:closed", {});
    });
  });

  describe("dismissal methods", () => {
    it("should close on Escape key press", async () => {
      modal = new SettingsModal();
      await modal.open();
      mockEmit.mockClear();

      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));

      expect(modal.isOpen()).toBe(false);
      expect(mockEmit).toHaveBeenCalledWith("settings-modal:closed", {});
    });

    it("should close on backdrop click", async () => {
      modal = new SettingsModal();
      await modal.open();
      mockEmit.mockClear();

      const backdrop = document.querySelector(".moss-modal-backdrop") as HTMLElement;
      backdrop.click();

      expect(modal.isOpen()).toBe(false);
    });

    it("should NOT close when clicking inside the modal (not backdrop)", async () => {
      modal = new SettingsModal();
      await modal.open();

      const modalEl = document.querySelector(".moss-modal--settings") as HTMLElement;
      modalEl.click();

      expect(modal.isOpen()).toBe(true);
    });

    it("should not respond to Escape key when modal is closed", async () => {
      modal = new SettingsModal();
      mockEmit.mockClear();

      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));

      expect(mockEmit).not.toHaveBeenCalledWith("settings-modal:closed", {});
    });
  });

  describe("registerSection", () => {
    it("should register a section that can be activated by canonical id", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");

      expect(section.mount).toHaveBeenCalled();
    });

    it("should allow registering under a custom id via asId parameter", async () => {
      modal = new SettingsModal();
      const section = createMockSection("overview"); // section.id = 'overview'
      modal.registerSection(section, "deployment"); // registered as 'deployment'

      await modal.open("deployment");

      expect(section.mount).toHaveBeenCalled();
    });

    it("should allow registering multiple sections", async () => {
      modal = new SettingsModal();
      const section1 = createMockSection("deployment");
      const section2 = createMockSection("domain");
      modal.registerSection(section1);
      modal.registerSection(section2);

      await modal.open("domain");

      expect(section2.mount).toHaveBeenCalled();
      expect(section1.mount).not.toHaveBeenCalled();
    });
  });

  describe("section switching", () => {
    it("should unmount current section before mounting new one", async () => {
      modal = new SettingsModal();
      const section1 = createMockSection("deployment");
      const section2 = createMockSection("domain");
      modal.registerSection(section1);
      modal.registerSection(section2);

      await modal.open("deployment");
      await modal.activateSection("domain");

      expect(section1.unmount).toHaveBeenCalled();
      expect(section2.mount).toHaveBeenCalled();
    });

    it("should pass the content container to mount()", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");

      const contentEl = document.querySelector(".moss-settings-content");
      expect(section.mount).toHaveBeenCalledWith(contentEl);
    });

    it("should not remount if same section is activated again", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");
      section.mount.mockClear();

      await modal.activateSection("deployment");

      expect(section.mount).not.toHaveBeenCalled();
    });

    it("should not unmount the active section when activateSection is called with an unknown id", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");
      section.mount.mockClear();

      await modal.activateSection("nonexistent");

      // An errant/stale deep link must not evict a perfectly valid section.
      expect(section.unmount).not.toHaveBeenCalled();
      expect(section.mount).not.toHaveBeenCalled();
    });
  });

  describe("destroy", () => {
    it("should remove all modal DOM from document.body", () => {
      modal = new SettingsModal();

      expect(document.querySelector(".moss-modal-backdrop")).not.toBeNull();
      expect(document.querySelector(".moss-modal--settings")).not.toBeNull();

      modal.destroy();

      expect(document.querySelector(".moss-modal-backdrop")).toBeNull();
      expect(document.querySelector(".moss-modal--settings")).toBeNull();
    });

    it("should clean up event listeners (Escape key should not trigger after destroy)", async () => {
      modal = new SettingsModal();
      await modal.open();
      modal.destroy();
      mockEmit.mockClear();

      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));

      expect(mockEmit).not.toHaveBeenCalledWith("settings-modal:closed", {});
    });

    it("should be safe to call destroy multiple times", () => {
      modal = new SettingsModal();
      modal.destroy();

      expect(() => modal.destroy()).not.toThrow();
    });

    it("should unmount active section on destroy", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");
      modal.destroy();

      expect(section.unmount).toHaveBeenCalled();
    });
  });

  describe("onSectionActivated callback", () => {
    it("should call callback with canonical section id when a section is activated", async () => {
      const callback = vi.fn();
      modal = new SettingsModal({ onSectionActivated: callback });
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");

      expect(callback).toHaveBeenCalledWith("deployment");
    });

    it("should call callback with null when modal is closed", async () => {
      const callback = vi.fn();
      modal = new SettingsModal({ onSectionActivated: callback });
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");
      callback.mockClear();
      modal.close();

      expect(callback).toHaveBeenCalledWith(null);
    });

    it("should call callback on section switch", async () => {
      const callback = vi.fn();
      modal = new SettingsModal({ onSectionActivated: callback });
      const section1 = createMockSection("deployment");
      const section2 = createMockSection("services");
      modal.registerSection(section1);
      modal.registerSection(section2);

      await modal.open("deployment");
      callback.mockClear();

      await modal.activateSection("services");

      expect(callback).toHaveBeenCalledWith("services");
    });

    it("should not call callback when section id does not match any registered section", async () => {
      const callback = vi.fn();
      modal = new SettingsModal({ onSectionActivated: callback });

      await modal.open("nonexistent");

      // callback should NOT be called because no section was mounted
      expect(callback).not.toHaveBeenCalled();
    });

    it("should call callback with the fallback's id, not the requested id, when redirected to the default section", async () => {
      // syncControlPanelHighlight (app.ts) drives the tab-rail highlight off
      // this callback's argument — it must reflect what actually mounted.
      const callback = vi.fn();
      modal = new SettingsModal({ onSectionActivated: callback });
      modal.registerSection(createMockSection("deployment"));

      await modal.activateSection("nonexistent");

      expect(callback).toHaveBeenCalledWith("deployment");
    });

    it("should work when no callback is provided (default constructor)", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      // Should not throw
      await modal.open("deployment");
      modal.close();
    });

  });

  describe("tab availability", () => {
    it("registerSection makes the tab visible", () => {
      modal = new SettingsModal();
      const tab = document.querySelector('[data-section-id="analytics"]') as HTMLElement;
      expect(tab.classList.contains("hidden")).toBe(true);

      modal.registerSection(createMockSection("analytics"));
      expect(tab.classList.contains("hidden")).toBe(false);
    });

    it("reregister waits for a page that is still mounting before replacing it", async () => {
      modal = new SettingsModal();
      const slow = createMockSection("analytics");
      let finish!: () => void;
      slow.mount.mockReturnValueOnce(new Promise<void>((resolve) => (finish = resolve)));
      modal.registerSection(slow);
      const opening = modal.open("analytics");

      const changed = modal.reregister(() => {
        modal.unregisterSection("analytics");
        modal.registerSection(slow);
      });
      await Promise.resolve();
      expect(slow.unmount).not.toHaveBeenCalled();

      finish();
      await Promise.all([opening, changed]);
      expect(slow.unmount).toHaveBeenCalledTimes(1);
      expect(slow.mount).toHaveBeenCalledTimes(2);
    });

    it("unregisterSection hides the tab", () => {
      modal = new SettingsModal();
      modal.registerSection(createMockSection("analytics"));
      modal.unregisterSection("analytics");

      const tab = document.querySelector('[data-section-id="analytics"]') as HTMLElement;
      expect(tab.classList.contains("hidden")).toBe(true);
    });

    it("registerSection with asId reveals the alias tab", () => {
      modal = new SettingsModal();
      modal.registerSection(createMockSection("plugin-catalog"), "channels");
      const tab = document.querySelector('[data-section-id="channels"]') as HTMLElement;
      expect(tab.classList.contains("hidden")).toBe(false);
    });

    it("unregisterSection by alias hides the alias tab", () => {
      modal = new SettingsModal();
      modal.registerSection(createMockSection("plugin-catalog"), "channels");
      modal.unregisterSection("channels");
      const tab = document.querySelector('[data-section-id="channels"]') as HTMLElement;
      expect(tab.classList.contains("hidden")).toBe(true);
    });

    it("registering the same id twice is idempotent for visibility", () => {
      modal = new SettingsModal();
      modal.registerSection(createMockSection("analytics"));
      modal.registerSection(createMockSection("analytics"));
      const tab = document.querySelector('[data-section-id="analytics"]') as HTMLElement;
      expect(tab.classList.contains("hidden")).toBe(false);
    });

    it("unregisterSection on an unregistered id does not throw", () => {
      modal = new SettingsModal();
      expect(() => modal.unregisterSection("analytics")).not.toThrow();
      const tab = document.querySelector('[data-section-id="analytics"]') as HTMLElement;
      expect(tab.classList.contains("hidden")).toBe(true);
    });

    it("registerSection with an id absent from SETTINGS_TABS does not throw", () => {
      modal = new SettingsModal();
      expect(() => modal.registerSection(createMockSection("not-a-known-tab"))).not.toThrow();
    });
  });

  /**
   * SettingsModal keeps its elements in the DOM permanently, so it overrides
   * open()/close() and cannot call super — `super.open()` would append
   * renderContent() and re-append the backdrop on every open. It therefore has
   * to hold the tooltip suppression itself, and BaseModal's own tests cannot
   * see whether it does: their fixture inherits open().
   *
   * The gear button carries `data-tooltip="Settings"` (index.html), so without
   * this the hint stays up at `--z-popup` OVER modal content at `--z-modal`+1.
   */
  describe("tooltip suppression while on screen", () => {
    let gear: HTMLElement;

    beforeEach(() => {
      initTooltips();
      gear = document.createElement("button");
      gear.setAttribute("data-tooltip", "Settings");
      document.body.appendChild(gear);
      modal = new SettingsModal();
    });

    afterEach(() => {
      gear.remove();
      destroyTooltips();
    });

    const shown = (): boolean =>
      document.querySelector(".moss-tooltip")?.classList.contains("visible") ?? false;

    const hoverGear = (): void => {
      gear.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    };

    it("holds off a tooltip outside the modal while open", async () => {
      await modal.open();

      hoverGear();

      expect(shown()).toBe(false);
    });

    it("hides a tooltip that was already up when it opens", async () => {
      hoverGear();
      expect(shown()).toBe(true);

      await modal.open();

      expect(shown()).toBe(false);
    });

    it("lets tooltips back once closed", async () => {
      await modal.open();
      modal.close();

      hoverGear();

      expect(shown()).toBe(true);
    });

    it("keeps a toast's tooltip — toasts paint above the modal, not under it", async () => {
      // The icon-only copy button in a publish toast carries its only sighted
      // name and its "Copied" ack in `data-tooltip`, and a toast can appear
      // while a modal is open. `--z-toast` (200) outranks modal content
      // (`--z-modal` + 1) and the tooltip (`--z-popup`), so the modal covers
      // nothing of the toast's — a property of the toast's own ambient tier,
      // checked in tooltip.ts's `suppressed()` rank comparison, not of this
      // element's id. jsdom loads no stylesheet, so the real `--z-toast`
      // cascade the id alone carries in production has to be supplied by
      // hand here for the rank check to have anything to read.
      const toasts = document.createElement("div");
      toasts.id = "moss-toast-container";
      toasts.style.zIndex = "200";
      document.body.appendChild(toasts);
      const copy = document.createElement("button");
      copy.setAttribute("data-tooltip", "Copied");
      toasts.appendChild(copy);

      await modal.open();
      copy.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));

      expect(shown()).toBe(true);
      toasts.remove();
    });

    it("keeps tooltips INSIDE the modal — they are not being covered", async () => {
      // The settings modal is thick with tooltip-as-only-name controls: the
      // glyph-only catalog tab, the 8px deploy dot, the plugin install
      // progress that has no other home, and the icon-only copy button.
      await modal.open();
      const inner = document.createElement("button");
      inner.setAttribute("data-tooltip", "Copied");
      document.querySelector(".moss-modal--settings")!.appendChild(inner);

      inner.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));

      expect(shown()).toBe(true);
      inner.remove();
    });
  });
});
