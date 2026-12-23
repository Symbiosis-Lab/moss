/**
 * Accessibility tests for Settings Modal and Tabs
 *
 * Tests ARIA attributes, focus trapping, keyboard navigation, and roving tabindex.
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
import { SettingsTabs, SETTINGS_TABS } from "../settings-tabs";

// ============================================================
// SettingsModal accessibility tests
// ============================================================

describe("SettingsModal accessibility", () => {
  let modal: SettingsModal;

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
  });

  afterEach(() => {
    modal?.destroy();
    document.body.innerHTML = "";
  });

  // --- ARIA attributes ---

  describe("ARIA attributes", () => {
    it("should have role='dialog' on the modal element", () => {
      modal = new SettingsModal();
      const modalEl = document.querySelector(".moss-modal--settings");
      expect(modalEl?.getAttribute("role")).toBe("dialog");
    });

    it("should have aria-modal='true' on the modal element", () => {
      modal = new SettingsModal();
      const modalEl = document.querySelector(".moss-modal--settings");
      expect(modalEl?.getAttribute("aria-modal")).toBe("true");
    });

    it("should have aria-labelledby pointing to the title element", () => {
      modal = new SettingsModal();
      const modalEl = document.querySelector(".moss-modal--settings");
      const labelledBy = modalEl?.getAttribute("aria-labelledby");
      expect(labelledBy).toBeTruthy();

      // The title element should exist with that id
      const titleEl = document.getElementById(labelledBy!);
      expect(titleEl).not.toBeNull();
    });

    it("should have a visually-hidden title element with text 'Settings'", () => {
      modal = new SettingsModal();
      const modalEl = document.querySelector(".moss-modal--settings");
      const labelledBy = modalEl?.getAttribute("aria-labelledby");
      const titleEl = document.getElementById(labelledBy!);

      expect(titleEl?.textContent).toBe("Settings");
      expect(titleEl?.classList.contains("visually-hidden")).toBe(true);
    });
  });

  // --- Focus trapping ---

  describe("focus trap", () => {
    it("should trap Tab key within the modal — Tab from last element focuses first", async () => {
      modal = new SettingsModal();
      // Make at least one tab visible so there are focusable elements in the modal
      modal.getTabs().setAvailable("deployment", true);
      await modal.open();

      const focusableSelector =
        'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])';
      const modalEl = document.querySelector(".moss-modal--settings") as HTMLElement;
      const focusable = Array.from(
        modalEl.querySelectorAll(focusableSelector)
      ) as HTMLElement[];

      expect(focusable.length).toBeGreaterThan(0);

      const last = focusable[focusable.length - 1];
      const first = focusable[0];

      // Simulate focus being on the last focusable element
      last.focus();
      expect(document.activeElement).toBe(last);

      // Dispatch a Tab key event
      const tabEvent = new KeyboardEvent("keydown", {
        key: "Tab",
        bubbles: true,
        cancelable: true,
      });
      const prevented = !last.dispatchEvent(tabEvent);

      // The event should have been prevented (focus wrapped to first)
      expect(prevented).toBe(true);
    });

    it("should trap Shift+Tab — Shift+Tab from first element focuses last", async () => {
      modal = new SettingsModal();
      // Make at least one tab visible so there are focusable elements in the modal
      modal.getTabs().setAvailable("deployment", true);
      await modal.open();

      const focusableSelector =
        'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])';
      const modalEl = document.querySelector(".moss-modal--settings") as HTMLElement;
      const focusable = Array.from(
        modalEl.querySelectorAll(focusableSelector)
      ) as HTMLElement[];

      expect(focusable.length).toBeGreaterThan(0);

      const first = focusable[0];

      // Simulate focus being on the first focusable element
      first.focus();
      expect(document.activeElement).toBe(first);

      // Dispatch a Shift+Tab key event
      const shiftTabEvent = new KeyboardEvent("keydown", {
        key: "Tab",
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      });
      const prevented = !first.dispatchEvent(shiftTabEvent);

      // The event should have been prevented (focus wrapped to last)
      expect(prevented).toBe(true);
    });

    it("should NOT trap Tab when focus is in the middle of the modal", async () => {
      modal = new SettingsModal();
      await modal.open();

      const focusableSelector =
        'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])';
      const modalEl = document.querySelector(".moss-modal--settings") as HTMLElement;
      const focusable = Array.from(
        modalEl.querySelectorAll(focusableSelector)
      ) as HTMLElement[];

      if (focusable.length < 3) {
        // Not enough elements to test middle; skip
        return;
      }

      // Focus the second element (not first, not last)
      const middle = focusable[1];
      middle.focus();

      const tabEvent = new KeyboardEvent("keydown", {
        key: "Tab",
        bubbles: true,
        cancelable: true,
      });
      const prevented = !middle.dispatchEvent(tabEvent);

      // Should NOT have been prevented — natural tab order continues
      expect(prevented).toBe(false);
    });
  });

  // --- Focus restoration on Escape ---

  describe("focus restoration", () => {
    it("should restore focus to the previously focused element when modal closes via Escape", async () => {
      // Create a button in the document to be the "previously focused" element
      const triggerBtn = document.createElement("button");
      triggerBtn.textContent = "Open Settings";
      document.body.appendChild(triggerBtn);
      triggerBtn.focus();
      expect(document.activeElement).toBe(triggerBtn);

      modal = new SettingsModal();
      await modal.open();

      // Close via Escape
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));

      expect(document.activeElement).toBe(triggerBtn);
    });

    it("should restore focus to previously focused element when modal closes via backdrop click", async () => {
      const triggerBtn = document.createElement("button");
      triggerBtn.textContent = "Open Settings";
      document.body.appendChild(triggerBtn);
      triggerBtn.focus();

      modal = new SettingsModal();
      await modal.open();

      const backdrop = document.querySelector(".moss-modal-backdrop") as HTMLElement;
      backdrop.click();

      expect(document.activeElement).toBe(triggerBtn);
    });
  });
});

// ============================================================
// SettingsTabs keyboard navigation tests
// ============================================================

describe("SettingsTabs keyboard navigation", () => {
  let container: HTMLElement;
  let onSelect: ReturnType<typeof vi.fn>;
  let tabs: SettingsTabs;

  beforeEach(() => {
    document.body.innerHTML = "";
    container = document.createElement("div");
    document.body.appendChild(container);
    onSelect = vi.fn();
    tabs = new SettingsTabs(onSelect);
    tabs.render(container);
  });

  afterEach(() => {
    tabs.destroy();
    document.body.innerHTML = "";
    vi.clearAllMocks();
  });

  // --- ARIA roles ---

  describe("ARIA roles", () => {
    it("should have role='tablist' on the tabs element", () => {
      const tabsEl = container.querySelector(".moss-settings-tabs");
      expect(tabsEl?.getAttribute("role")).toBe("tablist");
    });

    it("should have role='tab' on each tabs item", () => {
      const items = container.querySelectorAll(".moss-settings-tabs-item");
      expect(items.length).toBeGreaterThan(0);
      for (const item of items) {
        expect(item.getAttribute("role")).toBe("tab");
      }
    });

    it("should have aria-selected='false' on all items initially", () => {
      const items = container.querySelectorAll(".moss-settings-tabs-item");
      for (const item of items) {
        expect(item.getAttribute("aria-selected")).toBe("false");
      }
    });

    it("should set aria-selected='true' on the active item", () => {
      tabs.setActiveItem("deployment");

      const items = container.querySelectorAll(".moss-settings-tabs-item");
      const overviewItem = Array.from(items).find(
        (el) => (el as HTMLElement).dataset.sectionId === "deployment"
      );
      expect(overviewItem?.getAttribute("aria-selected")).toBe("true");
    });

    it("should set aria-selected='false' on all other items when one is active", () => {
      tabs.setActiveItem("deployment");

      const items = container.querySelectorAll(".moss-settings-tabs-item");
      const nonOverviewItems = Array.from(items).filter(
        (el) => (el as HTMLElement).dataset.sectionId !== "deployment"
      );
      for (const item of nonOverviewItems) {
        expect(item.getAttribute("aria-selected")).toBe("false");
      }
    });
  });

  // --- Roving tabindex ---

  describe("roving tabindex", () => {
    it("has no focusable item until a section is registered", () => {
      // SettingsModal constructed but no sections registered yet — all tabs hidden,
      // none focusable. App.initializeSettingsModal() registers sections after
      // construction, which makes the first registered tab focusable.
      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item")
      ) as HTMLElement[];
      expect(items.length).toBe(SETTINGS_TABS.length);
      for (const item of items) {
        expect(item.getAttribute("tabindex")).toBe("-1");
      }
    });

    it("registering a section makes its tab focusable", () => {
      tabs.setAvailable("deployment", true);

      const deploy = container.querySelector('[data-section-id="deployment"]') as HTMLElement;
      expect(deploy.getAttribute("tabindex")).toBe("0");
    });

    it("should update tabindex when setActiveItem is called", () => {
      tabs.setActiveItem("deployment");

      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item")
      ) as HTMLElement[];
      const deployItem = items.find((el) => el.dataset.sectionId === "deployment");
      const otherItems = items.filter((el) => el.dataset.sectionId !== "deployment");

      expect(deployItem?.getAttribute("tabindex")).toBe("0");
      for (const item of otherItems) {
        expect(item.getAttribute("tabindex")).toBe("-1");
      }
    });
  });

  // --- Arrow key navigation ---

  describe("Arrow Down", () => {
    it("should move focus to the next tabs item on ArrowDown", () => {
      const tabsEl = container.querySelector(".moss-settings-tabs") as HTMLElement;

      // Make all tabs visible for navigation tests
      tabs.setAvailable("deployment", true);
      tabs.setAvailable("services", true);
      tabs.setAvailable("analytics", true);
      tabs.setAvailable("channels", true);

      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item")
      ) as HTMLElement[];

      // Focus first item (deployment has tabindex=0 since it was revealed first)
      items[0].focus();

      const arrowDown = new KeyboardEvent("keydown", {
        key: "ArrowDown",
        bubbles: true,
        cancelable: true,
      });
      tabsEl.dispatchEvent(arrowDown);

      // Second item should now have tabindex=0
      expect(items[1].getAttribute("tabindex")).toBe("0");
      expect(items[0].getAttribute("tabindex")).toBe("-1");
    });

    it("should wrap from last item to first on ArrowDown", () => {
      const tabsEl = container.querySelector(".moss-settings-tabs") as HTMLElement;

      // Make all tabs visible for navigation tests
      tabs.setAvailable("deployment", true);
      tabs.setAvailable("services", true);
      tabs.setAvailable("analytics", true);
      tabs.setAvailable("channels", true);

      // Wrap semantics are defined over the VISIBLE items — unregistered tabs
      // (matters, email, editor) are outside the roving walk entirely.
      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item:not(.hidden)")
      ) as HTMLElement[];

      // Set last item as focused (tabindex=0)
      items.forEach((item, i) => {
        item.setAttribute("tabindex", i === items.length - 1 ? "0" : "-1");
      });
      items[items.length - 1].focus();

      const arrowDown = new KeyboardEvent("keydown", {
        key: "ArrowDown",
        bubbles: true,
        cancelable: true,
      });
      tabsEl.dispatchEvent(arrowDown);

      // First item should now have tabindex=0
      expect(items[0].getAttribute("tabindex")).toBe("0");
      expect(items[items.length - 1].getAttribute("tabindex")).toBe("-1");
    });
  });

  describe("Arrow Up", () => {
    it("should move focus to the previous tabs item on ArrowUp", () => {
      const tabsEl = container.querySelector(".moss-settings-tabs") as HTMLElement;

      // Make all tabs visible for navigation tests
      tabs.setAvailable("deployment", true);
      tabs.setAvailable("services", true);
      tabs.setAvailable("analytics", true);
      tabs.setAvailable("channels", true);

      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item")
      ) as HTMLElement[];

      // Set second item as focused
      items.forEach((item, i) => {
        item.setAttribute("tabindex", i === 1 ? "0" : "-1");
      });
      items[1].focus();

      const arrowUp = new KeyboardEvent("keydown", {
        key: "ArrowUp",
        bubbles: true,
        cancelable: true,
      });
      tabsEl.dispatchEvent(arrowUp);

      // First item should now have tabindex=0
      expect(items[0].getAttribute("tabindex")).toBe("0");
      expect(items[1].getAttribute("tabindex")).toBe("-1");
    });

    it("should wrap from first item to last on ArrowUp", () => {
      const tabsEl = container.querySelector(".moss-settings-tabs") as HTMLElement;

      // Make all tabs visible for navigation tests
      tabs.setAvailable("deployment", true);
      tabs.setAvailable("services", true);
      tabs.setAvailable("analytics", true);
      tabs.setAvailable("channels", true);

      // Wrap semantics are defined over the VISIBLE items (see ArrowDown twin).
      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item:not(.hidden)")
      ) as HTMLElement[];

      // Focus first item (which has tabindex=0 from setAvailable)
      items[0].focus();

      const arrowUp = new KeyboardEvent("keydown", {
        key: "ArrowUp",
        bubbles: true,
        cancelable: true,
      });
      tabsEl.dispatchEvent(arrowUp);

      // Last item should now have tabindex=0
      expect(items[items.length - 1].getAttribute("tabindex")).toBe("0");
      expect(items[0].getAttribute("tabindex")).toBe("-1");
    });
  });

  describe("Enter key", () => {
    it("should call onSelect with the section id of the currently focused item on Enter", () => {
      const tabsEl = container.querySelector(".moss-settings-tabs") as HTMLElement;

      // Make deployment visible so it participates in keyboard navigation
      tabs.setAvailable("deployment", true);

      const items = Array.from(
        container.querySelectorAll(".moss-settings-tabs-item")
      ) as HTMLElement[];

      // Focus deploy item (index depends on layout — let's find it)
      const deployItem = items.find((el) => el.dataset.sectionId === "deployment");
      expect(deployItem).toBeDefined();

      // Set deploy item as focused (tabindex=0)
      items.forEach((item) => item.setAttribute("tabindex", "-1"));
      deployItem!.setAttribute("tabindex", "0");
      deployItem!.focus();

      const enterEvent = new KeyboardEvent("keydown", {
        key: "Enter",
        bubbles: true,
        cancelable: true,
      });
      tabsEl.dispatchEvent(enterEvent);

      expect(onSelect).toHaveBeenCalledWith("deployment");
    });

    it("should call onSelect with the section id of the first visible item when Enter is pressed", () => {
      const tabsEl = container.querySelector(".moss-settings-tabs") as HTMLElement;

      // Make deployment visible — it becomes the focusable item
      tabs.setAvailable("deployment", true);

      const deployItem = container.querySelector('[data-section-id="deployment"]') as HTMLElement;
      deployItem.focus();

      const enterEvent = new KeyboardEvent("keydown", {
        key: "Enter",
        bubbles: true,
        cancelable: true,
      });
      tabsEl.dispatchEvent(enterEvent);

      expect(onSelect).toHaveBeenCalledWith("deployment");
    });
  });

  // --- Content area ARIA ---

  describe("content area role", () => {
    it("should have role='tabpanel' on the content area when modal is used", async () => {
      // The content area is in SettingsModal, not SettingsTabs directly.
      // But we can test via SettingsModal that content area has the role.
      // This test verifies the tabs's content area attribute.
      // We use SettingsModal for this test.
      document.body.innerHTML = "";
      vi.clearAllMocks();
  
      const settingsModal = new SettingsModal();
      const contentEl = document.querySelector(".moss-settings-content");
      expect(contentEl?.getAttribute("role")).toBe("tabpanel");
      settingsModal.destroy();
    });
  });
});
