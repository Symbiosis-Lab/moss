/**
 * The launcher's site list: every site moss has opened on this machine, as
 * Rust lists it (`launcher_list_sites`), newest first. Rust decides where each
 * site lives and whether it is missing; this module only draws the rows and
 * passes each gesture back through `deps`, so it never imports the Tauri seam
 * and stays testable in jsdom.
 *
 * Every control is visible at rest (no hover-revealed
 * triggers): the `⋯` button on each row and the Locate… capsule on a missing
 * one. One delegated listener serves every row. The row
 * menu is the app's one menu primitive (`openCtxMenu`), so it dismisses the
 * way every menu does: outside click, Escape, another window.
 */
import type { LocateOutcome, SiteRow } from "../platform/launcher-window";
import { getLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { openCtxMenu, type CtxMenuEntry, type CtxMenuHandle } from "@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu";

export interface SitesDeps {
  list(): Promise<SiteRow[]>;
  open(path: string): Promise<void>;
  remove(path: string): Promise<void>;
  reveal(path: string): Promise<void>;
  locate(path: string): Promise<LocateOutcome>;
  setStatus(message: string, kind?: "info" | "error"): void;
  /** Home is showing and idle: not under App Settings, not opening a site. */
  isHome(): boolean;
  now?: () => Date;
}

/** Past this many sites a filter field appears in the card's header. */
const FILTER_THRESHOLD = 8;

const MORE_ICON =
  '<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" aria-hidden="true">' +
  '<circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/></svg>';

const startOfDay = (d: Date): number => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/** "Today", "Yesterday", "Oct 17", or "Oct 17, 2025" for an earlier year. */
export function whenLabel(iso: string, now: Date): string {
  const then = new Date(iso);
  if (!iso || Number.isNaN(then.getTime())) return "";
  const days = Math.round((startOfDay(now) - startOfDay(then)) / 86_400_000);
  if (days <= 0) return t("launcher.today");
  if (days === 1) return t("launcher.yesterday");
  const sameYear = then.getFullYear() === now.getFullYear();
  return new Intl.DateTimeFormat(getLocale(), {
    month: "short",
    day: "numeric",
    ...(sameYear ? {} : { year: "numeric" }),
  }).format(then);
}

function locationText(site: SiteRow): string {
  switch (site.status.kind) {
    case "Missing":
      return t("launcher.missing");
    case "Unmounted":
      return t("launcher.unmounted", { volume: site.status.volume });
    default:
      return site.location;
  }
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className: string, text?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function renderRow(site: SiteRow, now: Date): HTMLLIElement {
  const li = el("li", "launcher__site");
  li.dataset.path = site.path;
  li.dataset.status = site.status.kind.toLowerCase();
  const ready = site.status.kind === "Ready";

  const open = el("button", "launcher__site-open");
  open.type = "button";
  open.dataset.act = "open";
  open.setAttribute("data-tooltip", site.path);
  if (!ready) open.setAttribute("aria-disabled", "true");
  open.append(
    el("span", "launcher__site-name", site.name),
    el("span", "launcher__site-loc", locationText(site)),
  );
  if (ready) open.append(el("span", "launcher__site-when", whenLabel(site.lastOpened, now)));
  li.append(open);

  if (site.status.kind === "Missing") {
    const locate = el("button", "launcher__site-locate", t("launcher.locate"));
    locate.type = "button";
    locate.dataset.act = "locate";
    li.append(locate);
  }

  const more = el("button", "launcher__site-more");
  more.type = "button";
  more.dataset.act = "menu";
  more.setAttribute("aria-label", t("launcher.site_more", { name: site.name }));
  more.setAttribute("aria-haspopup", "menu");
  more.setAttribute("aria-expanded", "false");
  more.innerHTML = MORE_ICON;
  li.append(more);
  return li;
}

export function mountSites(host: HTMLElement, deps: SitesDeps): { reload(): Promise<void> } {
  const now = deps.now ?? (() => new Date());
  let rows: SiteRow[] = [];

  const filter = el("input", "launcher__site-filter moss-pill-input");
  filter.id = "launcher-site-filter";
  filter.type = "search";
  filter.inputMode = "search";
  filter.autocomplete = "off";
  filter.spellcheck = false;

  const list = el("ul", "launcher__site-rows");
  const empty = el("p", "launcher__site-empty");
  let menu: { handle: CtxMenuHandle; button: HTMLElement } | null = null;

  const closeMenu = (): void => menu?.handle.close();

  const paintRows = (): void => {
    closeMenu();
    const query = filter.value;
    const q = query.trim().toLowerCase();
    const shown = q ? rows.filter((r) => `${r.name} ${r.location}`.toLowerCase().includes(q)) : rows;
    const at = now();
    list.replaceChildren(...shown.map((r) => renderRow(r, at)));
    empty.textContent = shown.length === 0 && q ? t("launcher.no_match", { query: query.trim() }) : "";
    empty.hidden = empty.textContent === "";
  };

  const paint = (): void => {
    document.querySelector(".launcher")?.classList.toggle("launcher--first", rows.length === 0);
    host.hidden = rows.length === 0;
    const header = el("div", "launcher__sites-head");
    const label = el("label", "launcher__sites-label", t("launcher.sites"));
    label.id = "launcher-sites-label";
    header.append(label);
    if (rows.length > FILTER_THRESHOLD) {
      filter.placeholder = t("launcher.filter");
      label.htmlFor = filter.id;
      header.append(filter);
    } else {
      filter.value = "";
    }
    host.replaceChildren(header, list, empty);
    paintRows();
  };

  const siteOf = (node: Element): SiteRow | undefined => {
    const path = node.closest<HTMLElement>(".launcher__site")?.dataset.path;
    return rows.find((r) => r.path === path);
  };

  const locate = async (site: SiteRow): Promise<void> => {
    try {
      const outcome = await deps.locate(site.path);
      if (outcome.kind === "NotASite") {
        deps.setStatus(t("launcher.not_a_site", { name: outcome.name }), "error");
      }
    } catch (err) {
      deps.setStatus(typeof err === "string" ? err : t("launcher.open_failed"), "error");
    }
  };

  const open = async (site: SiteRow, li: HTMLElement): Promise<void> => {
    if (site.status.kind === "Missing") return locate(site);
    if (site.status.kind !== "Ready" || li.hasAttribute("data-opening")) return;
    li.setAttribute("data-opening", "");
    try {
      await deps.open(site.path);
    } catch (err) {
      deps.setStatus(typeof err === "string" ? err : t("launcher.open_failed"), "error");
    } finally {
      li.removeAttribute("data-opening");
    }
  };

  const openMenu = (site: SiteRow, button: HTMLElement, keyboard: boolean): void => {
    const entries: CtxMenuEntry[] = [
      site.status.kind === "Ready"
        ? { id: "reveal", label: t("tree.reveal"), action: () => void deps.reveal(site.path).catch(() => {}) }
        : { id: "locate", label: t("launcher.locate"), action: () => void locate(site) },
      { kind: "separator" },
      { id: "remove", label: t("launcher.remove_site"), action: () => void deps.remove(site.path).then(reload, () => {}) },
    ];
    button.setAttribute("aria-expanded", "true");
    const handle = openCtxMenu({
      entries,
      position: { kind: "below", anchor: button, align: "right" },
      outsideAnchor: button,
      ariaLabel: t("launcher.site_more", { name: site.name }),
      focusFirst: keyboard,
      logSurface: "launcher-sites",
      onClose: () => {
        button.setAttribute("aria-expanded", "false");
        if (menu?.handle === handle) menu = null;
      },
    });
    menu = { handle, button };
  };

  host.addEventListener("click", (e) => {
    const target = (e.target as Element).closest<HTMLElement>("[data-act]");
    if (!target) return closeMenu();
    const site = siteOf(target);
    if (!site) return;
    switch (target.dataset.act) {
      case "open":
        closeMenu();
        void open(site, target.closest<HTMLElement>(".launcher__site")!);
        break;
      case "locate":
        closeMenu();
        void locate(site);
        break;
      case "menu": {
        const wasOpen = menu?.button === target;
        closeMenu();
        if (!wasOpen) openMenu(site, target, (e as MouseEvent).detail === 0);
        break;
      }
    }
  });

  host.addEventListener("input", (e) => {
    if (e.target !== filter) return;
    paintRows();
  });

  host.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && e.target === filter) {
      e.preventDefault();
      filter.value = "";
      paintRows();
      filter.blur();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const buttons = [...host.querySelectorAll<HTMLElement>(".launcher__site-open")];
    const i = buttons.indexOf(document.activeElement as HTMLElement);
    const next = e.key === "ArrowDown" ? i + 1 : i - 1;
    if (i === -1 && e.key === "ArrowUp") return;
    const target = buttons[Math.max(0, Math.min(buttons.length - 1, next))];
    if (target) {
      e.preventDefault();
      target.focus();
    }
  });

  // The two document listeners never detach: launcher.ts mounts this once, on a
  // window that is hidden, never destroyed.
  // ⌘F focuses the filter while it is shown; a short list has nothing to filter.
  document.addEventListener("keydown", (e) => {
    if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "f") return;
    if (!filter.isConnected || host.hidden || !deps.isHome()) return;
    e.preventDefault();
    filter.focus();
  });

  // Non-focusable chrome (including the drag region) does not blur inputs itself.
  document.addEventListener("mousedown", (e) => {
    if (e.target !== filter && document.activeElement === filter) filter.blur();
  }, { capture: true });

  async function reload(): Promise<void> {
    try {
      rows = await deps.list();
    } catch (err) {
      console.error("[launcher] listing sites failed", err);
      rows = [];
    }
    paint();
  }

  return { reload };
}
