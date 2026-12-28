/**
 * Settings Modal — centered modal with tab navigation and content area.
 *
 * Extends BaseModal for shared modal infrastructure (backdrop, container,
 * focus trap, escape dismiss, click-outside dismiss).
 *
 * The modal DOM is created in the constructor and appended to document.body.
 * It contains a backdrop, a modal container with tabs + content area, and
 * a close button.
 *
 * Dismissal: Escape key, backdrop click, close button click.
 * Accessibility: role="dialog", aria-modal, focus trap, focus restoration.
 *
 * Settings is a VIEW-zone overlay: it dims the preview (right of the divider)
 * but coexists with whatever occupies the action panel — the editor, a plugin
 * login, or nothing. Opening and closing settings does NOT evict or restore
 * the action panel.
 */

import { BaseModal } from "@symbiosis-lab/moss-ui/ui/shared/ui/base-modal";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { t, onLocaleChange } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { SETTINGS_TABS, SettingsTabs } from "./settings-tabs";
import type { SettingsSection } from "./sections/base-section";
import { mountOverlay } from '@symbiosis-lab/moss-ui/ui/shared/overlay-layer';

export class SettingsModal extends BaseModal {
  private contentEl: HTMLElement;
  private tabs: SettingsTabs;

  private sections = new Map<string, SettingsSection>();
  private activeSectionId: string | null = null;
  private mounting: Promise<void> | null = null;

  // Optional callback invoked when the active section changes or modal closes
  private onSectionActivated: ((sectionId: string | null) => void) | null;

  // Fronts the launcher settings form — wired to the tab rail's "App
  // Settings…" bridge row. Injected by app.ts (which owns the bindings
  // import); the modal itself never calls Tauri.
  private onOpenAppSettings: (() => void) | undefined;

  // Unsubscribe for the live-language-switch relabel (Strategy B: one container
  // handler re-localizes tabs + title; the active section rebuilds under the new
  // locale on its next activation — see onLocaleChanged / activateSection).
  private localeUnsub: (() => void) | null = null;
  // Set when the locale changed while a section was mounted: that section was
  // built under a stale locale and must re-mount next time it's activated.
  private sectionLocaleStale = false;

  constructor(options?: {
    onSectionActivated?: (sectionId: string | null) => void;
    onOpenAppSettings?: () => void;
  }) {
    super();
    this.onSectionActivated = options?.onSectionActivated ?? null;
    this.onOpenAppSettings = options?.onOpenAppSettings;

    // Add Settings-specific modifier to BaseModal's container
    this.container.classList.add("moss-modal--settings");

    // Set ARIA label
    this.container.setAttribute("aria-labelledby", "settings-modal-title");

    // Visually hidden title for screen readers
    const titleEl = document.createElement("h2");
    titleEl.id = "settings-modal-title";
    titleEl.className = "visually-hidden";
    titleEl.textContent = t("settings.title");
    this.container.appendChild(titleEl);

    // Tabs — render directly into modal element
    this.tabs = new SettingsTabs((sectionId) => {
      this.activateSection(sectionId);
    }, this.onOpenAppSettings);
    this.tabs.render(this.container);

    // Content area
    this.contentEl = document.createElement("div");
    this.contentEl.className = "moss-settings-content";
    this.contentEl.setAttribute("role", "tabpanel");
    this.container.appendChild(this.contentEl);

    // Append to document body immediately (SettingsModal is always in DOM)
    mountOverlay(this.backdrop);
    mountOverlay(this.container);

    // Attach escape and focus trap handlers permanently
    document.addEventListener("keydown", this.escapeHandler!);
    this.container.addEventListener("keydown", this.focusTrapHandler!);

    // Live language switch (no restart): re-localize the whole modal.
    this.localeUnsub = onLocaleChange(() => this.onLocaleChanged());
  }

  /**
   * Re-localize on a live language switch. Relabels ONLY the always-safe static
   * chrome — the hidden title and the tab labels — which is synchronous and
   * touches no section DOM. The active section is deliberately NOT rebuilt in
   * place: doing so would (a) destroy any in-progress input (e.g. a half-typed
   * custom domain) and (b) race the section's async `mount()` against an Escape /
   * tab-switch teardown. Instead it's marked stale and re-mounts under the new
   * locale on its next activation (tab switch or reopen — see activateSection).
   * One handler covers every registered section.
   */
  private onLocaleChanged(): void {
    if (this.destroyed) return;
    const titleEl = this.container.querySelector<HTMLElement>("#settings-modal-title");
    if (titleEl) titleEl.textContent = t("settings.title");
    this.tabs.relabel();
    for (const [id, section] of this.sections) if (section.tabLabel) this.tabs.ensureItem(id, section.tabLabel);
    if (this.activeSectionId) this.sectionLocaleStale = true;
  }

  /**
   * Provide the SettingsModal-specific DOM content.
   * Not used for SettingsModal (content is built eagerly in constructor).
   * Required by BaseModal's abstract contract.
   */
  renderContent(): HTMLElement {
    // SettingsModal builds its content in the constructor instead,
    // because it needs stable references to tabs and contentEl.
    return document.createElement("div");
  }

  /**
   * Open the modal, optionally activating a specific section.
   *
   * SettingsModal elements stay in DOM permanently. Open adds .visible class
   * and emits the opened event.
   */
  async open(section?: string): Promise<void> {
    if (this.destroyed) return;
    if (this._isOpen) {
      if (section) await this.activateSection(section);
      return;
    }

    // Save focus before opening
    this.previouslyFocusedElement =
      (document.activeElement as HTMLElement) ?? null;

    this._isOpen = true;
    this.backdrop.classList.add("visible");
    this.container.classList.add("visible");
    this.suppressOutsideTooltips();

    // Emit opened event
    eventBus.emit(Events.SETTINGS_MODAL_OPENED, {});

    // Always land on a populated tab: the requested section, else whatever
    // was active before close (defensive — close() always nulls this today),
    // else the first registered section. Never leave contentEl empty.
    const target = section ?? this.activeSectionId ?? this.resolveDefaultSectionId();
    if (target) {
      await this.activateSection(target);
    }

    // Move focus to the first focusable element inside the modal
    this.focusFirstElement();
  }

  /**
   * Close the modal, unmounting the active section.
   *
   * SettingsModal elements stay in DOM. Close removes .visible class.
   */
  close(): void {
    if (!this._isOpen) return;

    this._isOpen = false;
    this.backdrop.classList.remove("visible");
    this.container.classList.remove("visible");
    this.restoreOutsideTooltips();

    // Unmount active section
    this.unmountActiveSection();

    // Notify listener that modal closed (no active section)
    this.onSectionActivated?.(null);

    // Emit closed event
    eventBus.emit(Events.SETTINGS_MODAL_CLOSED, {});

    // Restore focus to the previously focused element
    this.previouslyFocusedElement?.focus();
    this.previouslyFocusedElement = null;
  }

  /** Plugin id → the page that draws it, so a link that names a plugin lands where it is drawn. */
  private homes = new Map<string, string>();

  setHomes(homes: Map<string, string>): void {
    this.homes = homes;
  }

  /** The rail's name for the page that draws a plugin, or null when no rail page draws it. */
  homeLabel(pluginId: string): string | null {
    const home = this.homes.get(pluginId);
    if (!home || home === pluginId && !this.sections.has(home)) return null;
    return this.sections.get(home)?.tabLabel ?? SETTINGS_TABS.find((tab) => tab.id === home && tab.variant !== 'catalog')?.label ?? null;
  }

  /**
   * Register a section for the content area.
   * If `asId` is provided, register under that key instead of section.id.
   * Makes the corresponding tab visible.
   */
  registerSection(section: SettingsSection, asId?: string): void {
    const id = asId ?? section.id;
    this.sections.set(id, section);
    // A section the rail has no row for brings its own — that is how a
    // plugin's page becomes reachable at all.
    if (section.tabLabel) this.tabs.ensureItem(id, section.tabLabel);
    this.tabs.setAvailable(id, true);
  }

  /**
   * Unregister a section by id.
   * If the section is currently active, unmount it first.
   * Hides the corresponding tab.
   */
  unregisterSection(id: string): void {
    if (this.activeSectionId === id) {
      this.unmountActiveSection();
    }
    this.sections.delete(id);
    this.tabs.setAvailable(id, false);
  }

  /**
   * Change the registered sections, then show again the page that was open,
   * or the default when it is gone: an open modal is never left blank.
   */
  async reregister(change: () => void): Promise<void> {
    // A page still mounting would go on appending beside its replacement.
    await this.mounting?.catch(() => {});
    const shown = this.activeSectionId;
    change();
    if (shown && !this.activeSectionId) await this.activateSection(shown);
  }

  /**
   * Activate a section by id: unmount current, mount new. An unknown id
   * (e.g. a stale deep link to an uninstalled plugin's section) falls back
   * to the default section rather than leaving the panel blank — but only
   * when nothing is currently mounted; an errant deep-link into an
   * already-open modal must not evict a perfectly valid active section.
   */
  async activateSection(sectionId: string): Promise<void> {
    const home = this.homes.get(sectionId);
    if (home && home !== sectionId) {
      await this.activateSection(home);
      if (this.activeSectionId === home) this.sections.get(home)?.reveal?.(sectionId);
      return;
    }
    // Don't remount if already active — UNLESS a live language switch left this
    // section built under a stale locale, in which case re-mount it fresh so its
    // content picks up the new locale (see onLocaleChanged).
    if (this.activeSectionId === sectionId && !this.sectionLocaleStale) return;

    let targetId = sectionId;
    let section = this.sections.get(targetId);
    if (!section && !this.activeSectionId) {
      const fallback = this.resolveDefaultSectionId();
      if (fallback) {
        targetId = fallback;
        section = this.sections.get(targetId);
      }
    }
    if (!section) return;

    // Unmount current only once we know the new section exists.
    this.unmountActiveSection();
    this.activeSectionId = targetId;
    this.sectionLocaleStale = false;
    this.tabs.setActiveItem(targetId);
    this.contentEl.setAttribute("aria-labelledby", `moss-settings-tab-${targetId}`);
    this.mounting = section.mount(this.contentEl);
    await this.mounting;
    this.onSectionActivated?.(targetId);
  }

  /**
   * The default section shown when no id is requested, or an unknown id is
   * seen with nothing mounted. Prefers the canonical 'deployment' tab by id
   * rather than "whatever registered first": reinitializeSettingsForFolder()
   * (app.ts) unregisters then re-registers 'deployment' on every folder
   * switch, and Map re-insertion moves a key to the END of iteration order —
   * so "first registered" would silently drift to 'channels' after the first
   * folder switch. Falls back to first-registered only if 'deployment' isn't
   * registered at all (e.g. a test harness that never registers it).
   */
  private resolveDefaultSectionId(): string | null {
    if (this.sections.has('deployment')) return 'deployment';
    const first = this.sections.keys().next();
    return first.done ? null : first.value;
  }

  hasSection(id: string): boolean {
    return this.sections.has(id);
  }

  /**
   * Get the tabs instance (for external access, e.g., updating dots/plugins).
   */
  getTabs(): SettingsTabs {
    return this.tabs;
  }

  /**
   * Full cleanup: remove DOM and listeners.
   */
  destroy(): void {
    if (this.destroyed) return;
    this.destroyed = true;

    // Stop reacting to locale changes
    this.localeUnsub?.();
    this.localeUnsub = null;

    // Unmount active section
    this.unmountActiveSection();

    // Remove escape handler
    if (this.escapeHandler) {
      document.removeEventListener("keydown", this.escapeHandler);
      this.escapeHandler = null;
    }

    // Remove focus trap handler
    if (this.focusTrapHandler) {
      this.container.removeEventListener("keydown", this.focusTrapHandler);
      this.focusTrapHandler = null;
    }

    // Destroy tabs
    this.tabs.destroy();

    // Remove DOM elements
    this.backdrop.remove();
    this.container.remove();

    this.sections.clear();
  }

  // --- Private helpers ---

  private unmountActiveSection(): void {
    if (this.activeSectionId) {
      const activeSection = this.sections.get(this.activeSectionId);
      activeSection?.unmount();
      this.activeSectionId = null;
    }
  }
}
