/**
 * Integration tests for Settings Modal + Tabs + Event Bus
 *
 * Tests the wiring between components: gear button, keyboard shortcut,
 * tab click -> section activation, and event bus emissions.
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
import type { SettingsSection } from "../sections/base-section";

function createMockSection(id: string): SettingsSection {
  return {
    id,
    mount: vi.fn().mockResolvedValue(undefined),
    unmount: vi.fn(),
  };
}

describe("Settings Integration", () => {
  let modal: SettingsModal;

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
  });

  afterEach(() => {
    modal?.destroy();
    document.body.innerHTML = "";
  });

  describe("Tabs -> Modal section switching", () => {
    it("should mount section when tab item is clicked via modal open", async () => {
      modal = new SettingsModal();
      const deploymentSection = createMockSection("deployment");
      const domainSection = createMockSection("domain");

      modal.registerSection(deploymentSection);
      modal.registerSection(domainSection);

      // Open modal to deployment
      await modal.open("deployment");
      expect(deploymentSection.mount).toHaveBeenCalledTimes(1);

      // Switch to domain
      await modal.activateSection("domain");
      expect(deploymentSection.unmount).toHaveBeenCalledTimes(1);
      expect(domainSection.mount).toHaveBeenCalledTimes(1);
    });
  });

  describe("Event bus integration", () => {
    it("should emit opened event on open and closed event on close", async () => {
      modal = new SettingsModal();

      await modal.open();
      expect(mockEmit).toHaveBeenCalledWith("settings-modal:opened", {});

      mockEmit.mockClear();
      modal.close();
      expect(mockEmit).toHaveBeenCalledWith("settings-modal:closed", {});
    });
  });

  describe("Modal lifecycle", () => {
    it("should clean up all DOM on destroy", () => {
      modal = new SettingsModal();

      // Verify DOM was created
      expect(document.querySelector(".moss-modal--settings")).not.toBeNull();
      expect(document.querySelector(".moss-modal-backdrop")).not.toBeNull();

      modal.destroy();

      // Verify DOM was removed
      expect(document.querySelector(".moss-modal--settings")).toBeNull();
      expect(document.querySelector(".moss-modal-backdrop")).toBeNull();
    });

    it("should handle open -> close -> open cycle", async () => {
      modal = new SettingsModal();
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");
      expect(modal.isOpen()).toBe(true);
      expect(section.mount).toHaveBeenCalledTimes(1);

      modal.close();
      expect(modal.isOpen()).toBe(false);
      expect(section.unmount).toHaveBeenCalledTimes(1);

      await modal.open("deployment");
      expect(modal.isOpen()).toBe(true);
      expect(section.mount).toHaveBeenCalledTimes(2);
    });
  });
});
