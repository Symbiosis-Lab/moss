/**
 * Tests for control panel sync with settings modal.
 *
 * When the settings modal opens, control panel buttons should be dimmed
 * (settings-inactive) and the button matching the active section should
 * be highlighted (settings-active). When the modal closes, all
 * settings-related classes should be removed.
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
// The REAL production mapping, not a copy of it. This file used to define a
// local `syncControlPanelHighlight` whose comment claimed it was "the exact same
// mapping used in production (app.ts)" — a claim only a human re-reading both
// could check. Every assertion below was therefore a test of the copy.
import { syncControlPanelHighlight } from "../control-panel-highlight";

/** Helper to create a mock SettingsSection */
function createMockSection(id: string): SettingsSection {
  return {
    id,
    mount: vi.fn().mockResolvedValue(undefined),
    unmount: vi.fn(),
  };
}

/** Set up minimal control panel DOM structure. */
function setupControlPanelDOM(): void {
  document.body.innerHTML = `
    <div class="moss-control-panel" id="moss-panel">
      <button class="moss-add-plugin-button" id="moss-add-plugin-button" aria-expanded="false">
        <svg viewBox="0 0 24 24"><path class="moss-add-glyph__mk" d="M19,12L5,12"/><path class="moss-add-glyph__mk" d="M12,19L12,5"/></svg>
      </button>
      <button class="moss-syndication-button moss-syndication-button-primary" data-platform="website"></button>
      <div class="moss-syndication-buttons" id="moss-syndication-buttons">
        <button class="moss-syndication-button" data-platform="matters"></button>
        <button class="moss-syndication-button" data-platform="medium"></button>
      </div>
    </div>
  `;
}

describe("Control panel sync", () => {
  let modal: SettingsModal;

  beforeEach(() => {
    setupControlPanelDOM();
    vi.clearAllMocks();
  });

  afterEach(() => {
    modal?.destroy();
    document.body.innerHTML = "";
  });

  describe("when modal opens with a section", () => {
    it("should add settings-inactive to all syndication buttons", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");

      const mattersBtn = document.querySelector('[data-platform="matters"]')!;
      const mediumBtn = document.querySelector('[data-platform="medium"]')!;

      expect(mattersBtn.classList.contains('settings-inactive')).toBe(true);
      expect(mediumBtn.classList.contains('settings-inactive')).toBe(true);
    });

    it("should add settings-inactive to the add-plugin button", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");

      const addPluginBtn = document.getElementById('moss-add-plugin-button')!;
      expect(addPluginBtn.classList.contains('settings-inactive')).toBe(true);
    });
  });

  describe("deployment section maps to the globe button", () => {
  it("should apply settings-active to [data-platform=website]", async () => {
    modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
    modal.registerSection(createMockSection("deployment"));

    await modal.open("deployment");

    const globeBtn = document.querySelector('[data-platform="website"]')!;
    expect(globeBtn.classList.contains('settings-active')).toBe(true);
    expect(globeBtn.classList.contains('settings-inactive')).toBe(false);
  });
});

describe("plugin-catalog section maps to add-plugin button", () => {
    it("should apply settings-active to #moss-add-plugin-button when plugin-catalog is active", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const section = createMockSection("channels");
      modal.registerSection(section);

      await modal.open("channels");

      const addPluginBtn = document.getElementById('moss-add-plugin-button')!;
      expect(addPluginBtn.classList.contains('settings-active')).toBe(true);
      expect(addPluginBtn.classList.contains('settings-inactive')).toBe(false);
    });
  });

  describe("syndicator section maps to matching platform button", () => {
    it("should apply settings-active to [data-platform=matters] when matters section is active", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const section = createMockSection("matters");
      modal.registerSection(section);

      await modal.open("matters");

      const mattersBtn = document.querySelector('[data-platform="matters"]')!;
      expect(mattersBtn.classList.contains('settings-active')).toBe(true);
      expect(mattersBtn.classList.contains('settings-inactive')).toBe(false);

      // Other buttons should stay inactive
      const globeBtn = document.querySelector('[data-platform="website"]')!;
      expect(globeBtn.classList.contains('settings-inactive')).toBe(true);
      expect(globeBtn.classList.contains('settings-active')).toBe(false);
    });
  });

  describe("section with no matching button", () => {
    it("should keep all buttons as settings-inactive when theme section is active", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const section = createMockSection("theme");
      modal.registerSection(section);

      await modal.open("theme");

      const allButtons = document.querySelectorAll('.moss-syndication-button');
      allButtons.forEach((btn) => {
        expect(btn.classList.contains('settings-inactive')).toBe(true);
        expect(btn.classList.contains('settings-active')).toBe(false);
      });

      const addPluginBtn = document.getElementById('moss-add-plugin-button')!;
      expect(addPluginBtn.classList.contains('settings-inactive')).toBe(true);
      expect(addPluginBtn.classList.contains('settings-active')).toBe(false);
    });
  });

  describe("section switching updates highlights", () => {
    it("should move settings-active from globe to matters when switching sections", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const overviewSection = createMockSection("deployment");
      const mattersSection = createMockSection("matters");
      modal.registerSection(overviewSection);
      modal.registerSection(mattersSection);

      await modal.open("deployment");

      const globeBtn = document.querySelector('[data-platform="website"]')!;
      const mattersBtn = document.querySelector('[data-platform="matters"]')!;

      expect(globeBtn.classList.contains('settings-active')).toBe(true);
      expect(mattersBtn.classList.contains('settings-inactive')).toBe(true);

      // Switch to matters
      await modal.activateSection("matters");

      expect(globeBtn.classList.contains('settings-active')).toBe(false);
      expect(globeBtn.classList.contains('settings-inactive')).toBe(true);
      expect(mattersBtn.classList.contains('settings-active')).toBe(true);
      expect(mattersBtn.classList.contains('settings-inactive')).toBe(false);
    });
  });

  describe("when modal closes", () => {
    it("should remove all settings-active and settings-inactive classes", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const section = createMockSection("deployment");
      modal.registerSection(section);

      await modal.open("deployment");

      // Verify classes are present before close
      const globeBtn = document.querySelector('[data-platform="website"]')!;
      expect(globeBtn.classList.contains('settings-active')).toBe(true);

      modal.close();

      // All settings classes should be removed
      const allSyndicationButtons = document.querySelectorAll('.moss-syndication-button');
      allSyndicationButtons.forEach((btn) => {
        expect(btn.classList.contains('settings-active')).toBe(false);
        expect(btn.classList.contains('settings-inactive')).toBe(false);
      });

      const addPluginBtn = document.getElementById('moss-add-plugin-button')!;
      expect(addPluginBtn.classList.contains('settings-active')).toBe(false);
      expect(addPluginBtn.classList.contains('settings-inactive')).toBe(false);
    });
  });

  describe("the add-channel glyph", () => {
    const glyph = () => [...document.querySelectorAll('.moss-add-glyph__mk')]
      .map((p) => p.getAttribute('d'));

    it("stays a plus while the channel catalog is open, which it says as expanded", () => {
      // Reduced motion paints a morph at once, so a cross would show here.
      vi.stubGlobal("matchMedia", (q: string) => ({ matches: q.includes("reduced-motion"), media: q,
        addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {},
        onchange: null, dispatchEvent: () => false }));

      const btn = document.getElementById('moss-add-plugin-button')!;
      const plus = glyph();

      syncControlPanelHighlight('channels');
      expect(btn.getAttribute('aria-expanded')).toBe('true');
      expect(glyph()).toEqual(plus);

      syncControlPanelHighlight(null);
      expect(btn.getAttribute('aria-expanded')).toBe('false');
      expect(glyph()).toEqual(plus);
    });

    it("says closed while some OTHER section is open", () => {
      syncControlPanelHighlight('deployment');
      expect(document.getElementById('moss-add-plugin-button')!.getAttribute('aria-expanded')).toBe('false');
    });
  });

  describe("open -> close -> open cycle", () => {
    it("should correctly re-apply classes after reopening", async () => {
      modal = new SettingsModal({ onSectionActivated: syncControlPanelHighlight });
      const section = createMockSection("deployment");
      modal.registerSection(section);

      // First open
      await modal.open("deployment");
      const globeBtn = document.querySelector('[data-platform="website"]')!;
      expect(globeBtn.classList.contains('settings-active')).toBe(true);

      // Close
      modal.close();
      expect(globeBtn.classList.contains('settings-active')).toBe(false);
      expect(globeBtn.classList.contains('settings-inactive')).toBe(false);

      // Re-open
      await modal.open("deployment");
      expect(globeBtn.classList.contains('settings-active')).toBe(true);
    });
  });
});
