/**
 * The catalog's filter: a tablist over one tabpanel. A switch changes the
 * selected tab in place and moves focus at once, so focus never falls to
 * `<body>` between two arrow presses; the caller shows the panel's rows.
 */
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { VIEWS, type CatalogView } from "./views";

export const PANEL_ID = "moss-plugin-catalog-panel";
const tabId = (view: CatalogView) => `moss-plugin-catalog-view-${view}`;

export const VIEW_LABEL = {
  all: "channels.view_all",
  channels: "channels.view_channels",
  hosts: "channels.hosts",
  services: "channels.view_services",
  tools: "channels.view_tools",
} as const satisfies Record<CatalogView, string>;

export class SegmentBar {
  readonly element = document.createElement("div");
  private offered: CatalogView[] = [];
  private selected: CatalogView = "all";

  constructor(private readonly choose: (view: CatalogView) => void) {
    this.element.className = "moss-plugin-catalog-views";
    this.element.setAttribute("role", "tablist");
    this.element.setAttribute("aria-label", t("channels.views"));
    this.element.addEventListener("keydown", (e) => {
      const at = this.offered.indexOf(this.selected);
      const to = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: this.offered.length - 1 }[e.key];
      if (to === undefined) return;
      e.preventDefault();
      this.choose(this.offered[(to + this.offered.length) % this.offered.length]);
    });
  }

  /** Offer the segments that have rows, and always the selected one. */
  render(hasRows: (view: CatalogView) => boolean, selected: CatalogView): void {
    const offered = VIEWS.filter((view) => view === selected || hasRows(view));
    if (offered.join() !== this.offered.join()) {
      const hadFocus = this.element.contains(document.activeElement);
      this.offered = offered;
      this.element.replaceChildren(...offered.map((view) => this.drawTab(view)));
      this.select(selected, hadFocus);
    } else {
      this.select(selected, this.element.contains(document.activeElement));
    }
  }

  tab(view: CatalogView): HTMLElement | null {
    return this.element.querySelector<HTMLElement>(`#${tabId(view)}`);
  }

  tabs(): HTMLElement[] {
    return [...this.element.querySelectorAll<HTMLElement>('[role="tab"]')];
  }

  private select(view: CatalogView, focus: boolean): void {
    this.selected = view;
    for (const tab of this.tabs()) {
      const on = tab.dataset.view === view;
      tab.setAttribute("aria-selected", String(on));
      tab.tabIndex = on ? 0 : -1;
      if (on && focus) tab.focus();
    }
  }

  private drawTab(view: CatalogView): HTMLElement {
    const tab = document.createElement("button");
    tab.type = "button";
    tab.className = "moss-plugin-catalog-view";
    tab.id = tabId(view);
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", PANEL_ID);
    tab.dataset.view = view;
    tab.textContent = t(VIEW_LABEL[view]);
    tab.addEventListener("click", () => this.choose(view));
    return tab;
  }
}

/** The panel the selected tab names; it holds the lists and the empty state. */
export function createPanel(): HTMLElement {
  const panel = document.createElement("div");
  panel.id = PANEL_ID;
  panel.setAttribute("role", "tabpanel");
  return panel;
}

export function labelPanel(panel: HTMLElement, view: CatalogView): void {
  panel.setAttribute("aria-labelledby", tabId(view));
}
