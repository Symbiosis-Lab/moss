/**
 * path-menu.ts — a word in the path opens its folder.
 *
 * The trail's panel, in the masthead and in the island: the levels the `…`
 * folded and, where the page asks for it (`data-path-menu`), the folder a word
 * names: its own page first, then its listing in its order, then the listing of
 * each folder among them.
 *
 * The rows come from one file for the whole site, `/_moss/folders.json`, read
 * on the first hover, focus or press of a word. A word without rows there, a
 * press with a modifier key and a file that cannot be read in time all follow
 * the word's own link.
 */

import { linkPath, siteUrl } from "../../mount";
import type { BarPanels, Stack } from "./bar-panels";

type Row = [url: string, name: string];
/** A folder's address to its rows, the folder's own page first. */
type Folders = Record<string, Row[]>;

/** Rows shown with the second level; a longer panel has one level. */
const MAX_ROWS = 100;
const MAX_COLUMNS = 4;
/** How long a press waits for the file before it follows the link. */
const FETCH_TIMEOUT_MS = 2000;

/** Every crumb but the site's name and the current page. */
const WORD = "a.breadcrumb-segment";

let folders: Folders | null = null;
let loading: Promise<Folders | null> | null = null;

function load(): Promise<Folders | null> {
  if (loading) return loading;
  // A rebuild may start a new read before this one ends; only the newest counts.
  const started: Promise<Folders | null> = read().then(
    (known) => {
      if (loading === started) keep(known);
      return known;
    },
    () => {
      if (loading === started) loading = null;
      return null;
    },
  );
  return (loading = started);
}

async function read(): Promise<Folders> {
  const response = await fetch(siteUrl("/_moss/folders.json"), { signal: AbortSignal.timeout(FETCH_TIMEOUT_MS) });
  if (!response.ok) throw new Error(String(response.status));
  return (await response.json()) as Folders;
}

function keep(known: Folders): void {
  folders = known;
  // A word says it opens something only once it has rows to show.
  document.querySelectorAll<HTMLAnchorElement>(`header ${WORD}, .moss-nav-island ${WORD}`).forEach((word) => {
    if (known[linkPath(word)]) word.setAttribute("aria-expanded", "false");
  });
}

// A preview rebuild may have changed any folder's rows.
document.addEventListener("moss-morph-patched", () => {
  folders = loading = null;
});

function link(href: string, name: string): HTMLAnchorElement {
  const a = document.createElement("a");
  a.href = href;
  a.textContent = name;
  return a;
}

/** Fill `panel` with the folder at `key`, and mark where the reader is. */
function fillFolder(panel: HTMLElement, folders: Folders, key: string): void {
  const rows = folders[key];
  const top = new Set(rows.map(([url]) => url));
  /** The listing of a folder among the rows, less what the first level has. */
  const below = (url: string): Row[] =>
    url === key ? [] : (folders[url] ?? []).slice(1).filter(([child]) => !top.has(child));
  const nested = rows.map(([url]) => below(url));
  const all = [...rows, ...nested.flat()];
  const groups = all.length > MAX_ROWS ? 0 : nested.filter((n) => n.length > 0).length;

  // The page itself, else the nearest folder above it that has a row.
  const here = linkPath(location);
  const current = all
    .map(([url]) => url)
    .filter((url) => url === here || (url !== key && here.startsWith(url)))
    .sort((a, b) => b.length - a.length)[0];

  const list = (rows: Row[], nested: Row[][]): HTMLUListElement => {
    const ul = document.createElement("ul");
    rows.forEach(([url, name], i) => {
      const li = document.createElement("li");
      const a = link(siteUrl(url), name);
      if (url === current) a.setAttribute("aria-current", url === here ? "page" : "true");
      li.append(a);
      if (nested[i]?.length) li.append(list(nested[i], []));
      ul.append(li);
    });
    return ul;
  };
  panel.style.setProperty("--moss-path-columns", String(Math.max(1, Math.min(MAX_COLUMNS, groups))));
  panel.replaceChildren(list(rows, groups ? nested : []));
}

/**
 * Wire the trail's one panel, which the page does not ship: `after` is the
 * element it follows. `levels` is what the `…` has folded now.
 */
export function mountTrailPanel(
  stack: Stack,
  panels: BarPanels,
  parts: { trail: HTMLElement; after: HTMLElement; panel: HTMLElement; moreBtn: HTMLElement | null; levels: () => HTMLElement[] },
): void {
  const { trail, after, panel, moreBtn, levels } = parts;
  const { on } = stack;
  const opensFolders = document.body.hasAttribute("data-path-menu");
  if (!moreBtn && !opensFolders) return;
  panel.hidden = true;
  after.after(panel);
  stack.add(() => panel.remove());

  if (moreBtn) {
    on(moreBtn, "click", (event) => {
      if (!panels.isOpen(moreBtn)) {
        panel.style.removeProperty("--moss-path-columns");
        panel.replaceChildren(...levels().map((c) => link(c.getAttribute("href") ?? "#", c.textContent ?? "")));
      }
      panels.toggle(moreBtn, panel, event);
    });
  }
  if (!opensFolders) return;

  const wordAt = (event: Event): HTMLAnchorElement | null => (event.target as Element).closest<HTMLAnchorElement>(WORD);
  const show = (word: HTMLAnchorElement, known: Folders, moveFocus: boolean): void => {
    fillFolder(panel, known, linkPath(word));
    panels.open(word, panel, moveFocus);
  };

  function press(event: MouseEvent | KeyboardEvent, word: HTMLAnchorElement): void {
    const byKey = event.type === "keydown" || event.detail === 0;
    if (folders) {
      if (!folders[linkPath(word)]) return;
      event.preventDefault();
      if (panels.isOpen(word) && (event as KeyboardEvent).key !== "ArrowDown") panels.close();
      else show(word, folders, byKey);
      return;
    }
    event.preventDefault();
    if (word.hasAttribute("aria-busy")) return;
    word.setAttribute("aria-busy", "true");
    void load().then((known) => {
      word.removeAttribute("aria-busy");
      if (known?.[linkPath(word)]) show(word, known, byKey);
      else if (event.type === "click") location.assign(word.href);
    });
  }

  on(trail, "click", (event) => {
    const e = event as MouseEvent;
    const word = wordAt(e);
    if (word && !e.defaultPrevented && e.button === 0 && !(e.metaKey || e.ctrlKey || e.shiftKey || e.altKey)) press(e, word);
  });
  // Enter already clicks a link.
  on(trail, "keydown", (event) => {
    const e = event as KeyboardEvent;
    const word = wordAt(e);
    if (word && (e.key === " " || e.key === "ArrowDown") && !(e.metaKey || e.ctrlKey || e.shiftKey || e.altKey)) press(e, word);
  });
  for (const type of ["pointerover", "focusin"]) {
    on(trail, type, (event) => {
      if (wordAt(event)) void load();
    });
  }
}
