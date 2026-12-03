/**
 * Settings tab navigation for the settings modal.
 *
 * A flat, site-only rail (the launcher IS the app-preferences window, so the
 * modal is purely "This Site" and carries no scope groups). The rail ends with an
 * "App Settings" BUTTON — not a tab — that fronts the launcher settings
 * form: a pointer, not a second host.
 *
 * DOM shape: `.moss-settings-rail` wraps the `role="tablist"` element and the
 * App Settings button as siblings. The button stays OUTSIDE the
 * tablist: a tablist's children are tabs, and a screen reader would count
 * the button as one.
 *
 * Accessibility: role="tablist" on the tabs container, role="tab" on each item,
 * roving tabindex pattern, Arrow Up/Down (and Left/Right) navigation, Enter to select.
 */

import { t, type UiStringMap } from '@symbiosis-lab/moss-ui/ui/i18n/index';

export interface TabItem {
  id: string;
  label: string;
  hasDot: boolean;
  /**
   * 'catalog' renders the item as a centred circular glyph button instead of a
   * full-width labelled pill: different width, different alignment, different
   * silhouette, no label. Four silent differences from a section row, which is
   * why the rail needs no divider drawn above it. `label` becomes the tooltip
   * and the accessible name rather than visible text.
   *
   * The glyph is a bare plus, and that is deliberate: the shell's control panel
   * already uses this exact glyph for this exact destination
   * (`moss-add-plugin-button`), so it means one thing in two places. Glyph
   * ownership is per-surface — the chip bar
   * owns "+" in the EDITOR; the settings modal has no other plus.
   */
  variant?: 'catalog';
}

/** The catalog affordance's glyph — see the `variant` note on TabItem. */
const CATALOG_PLUS_SVG =
  '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14"/><path d="M5 12h14"/></svg>';

/** The App Settings button's trailing mark: this one leaves the modal. */
const BRIDGE_ARROW = '↗';

function makeTab(id: string, key: keyof UiStringMap, hasDot: boolean, variant?: 'catalog'): TabItem {
  return Object.defineProperties({ id, hasDot, variant } as TabItem, {
    label: { get: () => t(key), enumerable: true, configurable: true },
  });
}

/**
 * The canonical flat list of settings tabs.
 * Labels are resolved lazily via the active locale at render time.
 */
export const SETTINGS_TABS: TabItem[] = [
  makeTab('deployment', 'settings.tab.deployment' as keyof UiStringMap, true),
  // User-facing label is "Site" (renamed from "Services"). The internal
  // section id stays 'services': it is wired through app.ts registration,
  // plugin routing and the modal's section registry, and renaming the id
  // would churn all of them for no user-visible gain.
  makeTab('services',   'settings.tab.site'       as keyof UiStringMap, false),
  // What the site asks of search engines and AI: its own row, since the
  // switches and the files they publish do not fit the Site tab's height.
  makeTab('ai',         'settings.tab.search_ai'  as keyof UiStringMap, false),
  makeTab('analytics',  'settings.tab.analytics'  as keyof UiStringMap, false),
  makeTab('email',      'settings.tab.subscribers' as keyof UiStringMap, true),
  makeTab('forms',      'settings.tab.forms', true),
  // Every channel's account and settings, once a channel is added. Its id is
  // not `channels`, which the catalog has carried since before this page.
  makeTab('channel-accounts', 'channels.view_channels', false),
  // The plugin catalog. A channel is a plugin, so the toolbar's Add channel
  // opens this page filtered to channels, and this plus names the whole of it.
  //
  // Kept LAST, below any plugin tab: it grows the list it sits under.
  // App-scope settings (the editor's aA stepper) live in the launcher settings
  // form, reached via the bridge button below the rail.
  makeTab('channels',   'settings.tab.install_plugin', false, 'catalog'),
];

export class SettingsTabs {
  private onSelect: (sectionId: string) => void;
  // Fronts the launcher settings form (the bridge row's action). Injected —
  // this module must not import bindings.ts (depcruise
  // interim-bindings-tauri-importers); app.ts owns the command call.
  private onOpenAppSettings: (() => void) | null;
  private container: HTMLElement | null = null;
  /** The rail: the tablist plus the App Settings button, as siblings. */
  private railEl: HTMLElement | null = null;
  private tabsEl: HTMLElement | null = null;
  private bridgeEl: HTMLButtonElement | null = null;
  private bridgeLabelEl: HTMLElement | null = null;

  // DOM references for items keyed by section id
  private itemElements = new Map<string, HTMLElement>();
  private dotElements = new Map<string, HTMLElement>();

  // Keyboard handler reference for cleanup
  private keydownHandler: ((e: KeyboardEvent) => void) | null = null;

  constructor(
    onSelect: (sectionId: string) => void,
    onOpenAppSettings?: () => void,
  ) {
    this.onSelect = onSelect;
    this.onOpenAppSettings = onOpenAppSettings ?? null;
  }

  /**
   * Render the tabs DOM into the given container element.
   */
  render(container: HTMLElement): void {
    if (this.tabsEl) return; // already rendered
    this.container = container;

    this.railEl = document.createElement("div");
    this.railEl.className = "moss-settings-rail";

    this.tabsEl = document.createElement("div");
    this.tabsEl.className = "moss-settings-tabs";
    this.tabsEl.setAttribute("role", "tablist");
    this.tabsEl.setAttribute("aria-orientation", "vertical");

    for (const tab of SETTINGS_TABS) {
      this.tabsEl.appendChild(this.createItem(tab));
    }

    // "App Settings" bridge — the one pointer from the site modal to the
    // app-scope surface (the launcher settings form). It looks like a BUTTON
    // (outlined `.moss-btn-secondary`), because it does not select a section
    // of this modal the way every row above it does — it opens a different
    // window; a quiet link would read as a
    // fifth, dimmer tab. Still NOT a tab structurally: no role="tab", never
    // visited by the roving arrow-key walk (which only visits
    // .moss-settings-tabs-item), reached by Tab like any button. Pinned to
    // the rail's bottom via margin-top:auto, and spanning the rail's full
    // width like every row above it — shrink-wrapped, it left a ragged right
    // edge that read as a mistake rather than as a difference. The trailing
    // arrow is what carries "this one leaves".
    this.bridgeEl = document.createElement("button");
    this.bridgeEl.type = "button";
    this.bridgeEl.className =
      "moss-settings-tabs-bridge moss-btn moss-btn--small moss-btn-secondary";
    this.bridgeLabelEl = document.createElement("span");
    this.bridgeLabelEl.className = "moss-settings-tabs-bridge-label";
    this.bridgeLabelEl.textContent = t('settings.app_settings_link');
    this.bridgeEl.appendChild(this.bridgeLabelEl);
    const bridgeArrow = document.createElement("span");
    bridgeArrow.className = "moss-settings-tabs-bridge-go";
    bridgeArrow.setAttribute("aria-hidden", "true");
    bridgeArrow.textContent = BRIDGE_ARROW;
    this.bridgeEl.appendChild(bridgeArrow);
    this.bridgeEl.addEventListener("click", () => {
      // Fronts the launcher with its settings form open — the same dispatch
      // the tray and app menu use. The modal stays open underneath: the
      // launcher floats above it, and Escape/backdrop still dismiss.
      this.onOpenAppSettings?.();
    });

    // Set initial roving tabindex: first visible item gets tabindex=0
    this.initRovingTabindex();

    // Attach keyboard handler for arrow navigation
    this.keydownHandler = (e: KeyboardEvent) => {
      this.handleTabsKeydown(e);
    };
    this.tabsEl.addEventListener("keydown", this.keydownHandler);

    // Tablist first, then the bridge — SIBLINGS in the rail, not nested.
    this.railEl.appendChild(this.tabsEl);
    this.railEl.appendChild(this.bridgeEl);
    container.appendChild(this.railEl);
  }

  /**
   * Highlight the active tab item by id.
   * Also updates aria-selected and roving tabindex.
   */
  setActiveItem(id: string): void {
    // Remove active from all items
    for (const [, el] of this.itemElements.entries()) {
      el.classList.remove("active");
      el.setAttribute("aria-selected", "false");
      el.setAttribute("tabindex", "-1");
    }

    // Add active to target
    const target = this.itemElements.get(id);
    if (target) {
      target.classList.add("active");
      target.setAttribute("aria-selected", "true");
      target.setAttribute("tabindex", "0");
    }
  }

  /**
   * Re-read each tab's live i18n label into the DOM (live language switch).
   * `SETTINGS_TABS[].label` is a getter over `t(key)`, so re-reading it after a
   * locale change yields the translated label without a rebuild.
   */
  relabel(): void {
    for (const tab of SETTINGS_TABS) {
      const item = this.itemElements.get(tab.id);
      const span = item?.querySelector(".moss-settings-tabs-item-label");
      if (span) span.textContent = tab.label;
      // The catalog item's label is its tooltip + accessible name, never
      // visible text — relabel those instead, or a language switch leaves it
      // narrating the previous locale.
      if (item && tab.variant === "catalog") {
        item.setAttribute("aria-label", tab.label);
        item.setAttribute("data-tooltip", tab.label);
        item.setAttribute("data-tooltip-position", "right");
      }
    }
    if (this.bridgeLabelEl) this.bridgeLabelEl.textContent = t('settings.app_settings_link');
  }

  /**
   * Update a section's status dot. The dot speaks the channel-lamp grammar
   * (channel-badge.ts): `none` renders no
   * mark at all, and every visible state is also named in words — a tooltip
   * on the tab (the dot is a hopeless 8px hover target) and an accessible
   * name on the dot itself, so the state reaches a screen reader instead of
   * being a bare coloured circle.
   */
  updateDot(id: string, state: "current" | "pending" | "attention" | "none"): void {
    const dot = this.dotElements.get(id);
    if (!dot) return;

    dot.className = `moss-settings-tabs-dot moss-settings-tabs-dot--${state}`;
    const item = this.itemElements.get(id);
    if (state === "none") {
      dot.removeAttribute("aria-label");
      dot.removeAttribute("role");
      item?.removeAttribute("data-tooltip");
      return;
    }
    const word = t(`settings.deploy.dot.${state}` as keyof UiStringMap);
    dot.setAttribute("role", "img");
    dot.setAttribute("aria-label", word);
    const label = SETTINGS_TABS.find((tab) => tab.id === id)?.label;
    item?.setAttribute("data-tooltip", label ? `${label} — ${word}` : word);
    item?.setAttribute("data-tooltip-position", "right");
  }

  /**
   * Clean up all DOM and references.
   */
  destroy(): void {
    if (this.tabsEl && this.keydownHandler) {
      this.tabsEl.removeEventListener("keydown", this.keydownHandler);
      this.keydownHandler = null;
    }
    if (this.railEl && this.container?.contains(this.railEl)) {
      this.container.removeChild(this.railEl);
    }
    this.railEl = null;
    this.tabsEl = null;
    this.bridgeEl = null;
    this.bridgeLabelEl = null;
    this.container = null;
    this.itemElements.clear();
    this.dotElements.clear();
  }

  // --- Private helpers ---

  private createItem(item: TabItem): HTMLElement {
    const itemEl = document.createElement("div");
    itemEl.className = "moss-settings-tabs-item hidden";
    itemEl.dataset.sectionId = item.id;
    itemEl.id = `moss-settings-tab-${item.id}`;
    itemEl.setAttribute("role", "tab");
    itemEl.setAttribute("aria-selected", "false");
    itemEl.setAttribute("tabindex", "-1");

    // The 'catalog' variant is a glyph-only circle: its label is carried by the
    // tooltip and the accessible name, so it is NAMED in words for a screen
    // reader and for anyone who hovers, while the rail stays a clean list of
    // section rows. Everything else renders its label as visible text.
    if (item.variant === "catalog") {
      itemEl.classList.add("moss-settings-tabs-item--catalog");
      itemEl.setAttribute("aria-label", item.label);
      // A portal tooltip, not `title=`, and legal here: the modal
      // is stationary chrome, not a floating overlay that already sits under
      // the cursor.
      itemEl.setAttribute("data-tooltip", item.label);
      itemEl.setAttribute("data-tooltip-position", "right");
      const glyph = document.createElement("span");
      glyph.className = "moss-settings-tabs-catalog-glyph";
      glyph.setAttribute("aria-hidden", "true");
      glyph.innerHTML = CATALOG_PLUS_SVG;
      itemEl.appendChild(glyph);
    } else {
      const labelSpan = document.createElement("span");
      labelSpan.className = "moss-settings-tabs-item-label";
      labelSpan.textContent = item.label;
      itemEl.appendChild(labelSpan);
    }

    // Status dot (only for items that have one). Born absent — "nothing
    // configured" is no mark, not a gray one.
    if (item.hasDot) {
      const dot = document.createElement("span");
      dot.className = "moss-settings-tabs-dot moss-settings-tabs-dot--none";
      itemEl.appendChild(dot);
      this.dotElements.set(item.id, dot);
    }

    // Click handler
    itemEl.addEventListener("click", () => {
      this.onSelect(item.id);
    });

    this.itemElements.set(item.id, itemEl);
    return itemEl;
  }

  /**
   * Give a section a row in the rail when SETTINGS_TABS has none — a plugin's
   * page, which cannot be declared up front because which plugins are
   * installed is a property of the folder, not of moss.
   *
   * Inserted above the catalog row, which stays last: it grows the list it
   * sits under. Re-calling it with a new label renames the row in place, so a
   * plugin update that changes its display name does not leave two.
   */
  ensureItem(id: string, label: string): void {
    if (!this.tabsEl) return;

    const existing = this.itemElements.get(id);
    if (existing) {
      const labelSpan = existing.querySelector(".moss-settings-tabs-item-label");
      if (labelSpan) labelSpan.textContent = label;
      return;
    }

    const item = this.createItem({ id, label, hasDot: false });
    this.tabsEl.insertBefore(item, this.itemElements.get("channels") ?? null);
  }

  /**
   * Toggle whether a tab is visible. Tabs are hidden by default and become
   * visible only when their corresponding section is registered. Unknown
   * ids are silently ignored.
   *
   * Roving-tabindex contract: when revealing a tab and no visible item has
   * `tabindex="0"`, this tab gets it. When hiding the currently-focusable
   * tab, focus moves to the first remaining visible tab (or none if all
   * are hidden).
   */
  setAvailable(id: string, available: boolean): void {
    const itemEl = this.itemElements.get(id);
    if (!itemEl) return;

    const wasHidden = itemEl.classList.contains("hidden");
    itemEl.classList.toggle("hidden", !available);
    if (wasHidden === !available) return; // true no-op — visibility unchanged

    const visible = this.getVisibleItems();
    const hasFocusable = visible.some((el) => el.getAttribute("tabindex") === "0");

    if (!available) {
      // The item we just hid may have been the focusable one.
      itemEl.setAttribute("tabindex", "-1");
      if (!hasFocusable && visible.length > 0) {
        visible[0].setAttribute("tabindex", "0");
      }
    } else if (!hasFocusable) {
      itemEl.setAttribute("tabindex", "0");
    }
  }

  /**
   * Initialize roving tabindex: nothing to do since all items start hidden.
   * setAvailable will assign tabindex=0 to the first revealed item.
   */
  private initRovingTabindex(): void {
    const items = this.getVisibleItems();
    if (items.length === 0) return; // Nothing visible yet — setAvailable will set tabindex.
    items.forEach((item, i) => {
      item.setAttribute("tabindex", i === 0 ? "0" : "-1");
    });
  }

  /**
   * Get all visible tab item elements in DOM order.
   */
  private getVisibleItems(): HTMLElement[] {
    if (!this.tabsEl) return [];
    return Array.from(
      this.tabsEl.querySelectorAll(".moss-settings-tabs-item:not(.hidden)")
    ) as HTMLElement[];
  }

  /**
   * Handle keyboard navigation within the tabs.
   * Arrow Up/Down: move roving focus. Enter: select the focused item.
   */
  private handleTabsKeydown(e: KeyboardEvent): void {
    const items = this.getVisibleItems();
    if (items.length === 0) return;

    const currentIndex = items.findIndex(
      (item) => item.getAttribute("tabindex") === "0"
    );

    // Left/Right walk the same list: at a narrow width the rail is a
    // horizontal strip.
    if (e.key === "ArrowDown" || e.key === "ArrowRight") {
      e.preventDefault();
      const nextIndex = (currentIndex + 1) % items.length;
      this.focusItem(items, nextIndex);
    } else if (e.key === "ArrowUp" || e.key === "ArrowLeft") {
      e.preventDefault();
      const prevIndex = (currentIndex - 1 + items.length) % items.length;
      this.focusItem(items, prevIndex);
    } else if (e.key === "Enter") {
      const id = items[currentIndex]?.dataset.sectionId;
      if (id) this.onSelect(id);
    }
  }

  /**
   * Move roving tabindex to the item at the given index and focus it.
   */
  private focusItem(items: HTMLElement[], index: number): void {
    items.forEach((item, i) => {
      item.setAttribute("tabindex", i === index ? "0" : "-1");
    });
    items[index]?.focus();
  }
}
