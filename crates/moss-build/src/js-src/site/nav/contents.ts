/**
 * contents.ts — this page's sections: the contents button's panel, the
 * contents ruler beside the text, and the one scrollspy both follow.
 *
 * Mounted on the element that carries the button: the header, which hands
 * the panel the same containing block its path menus use. The ruler and the
 * button never show together; `contents-ruler.ts` writes `data-ruler` on the
 * host and the stylesheet hides the button while it is `on`.
 */

import type { BarPanels, Stack } from "./trail/bar-panels";
import { mountContentsRuler } from "./contents-ruler";
import { lineText } from "../block-text";
import { contentsPictures, inGridCell, pictureImg, sectionPictures } from "./section-pictures";
import { markRows, SECTION_SYNC_EVENT } from "./section-event";

/** A section is current once its heading has passed this fraction of the
 *  window's height. */
const READING_LINE = 0.35;

/** A fragment jump parks a heading at the line, a fractional layout a hair
 *  below it: within this many pixels it has reached it. */
const LANDING_TOLERANCE = 1;

/** A list of one names the section the title above it already names. */
const MIN_SECTIONS = 2;

/**
 * This page's sections: every heading at the shallowest level the body uses.
 *
 * `h1` is excluded because it is the page title, not a section of it. From
 * `h2` down, the first level that matches anything wins — so a body written
 * with `##` answers `h2` (the overwhelmingly common case, unchanged), while a
 * body whose author started at `###` or `####` answers with those instead of
 * reporting no sections at all.
 *
 * A heading in a grid cell (`inGridCell`) is never a section, nor is one only
 * screen readers announce (inside `.visually-hidden`); a page whose only `##`
 * are either falls through to the next level.
 *
 * Exported for the tests: which headings become the panel is a decision worth
 * stating as data, the same way `foldPlan` is.
 */
export function sectionHeadings(root: ParentNode = document): HTMLElement[] {
  for (const level of ["h2", "h3", "h4", "h5", "h6"]) {
    const found = [...root.querySelectorAll<HTMLElement>(`main ${level}[id]`)].filter(
      (h) => !inGridCell(h) && !h.closest(".visually-hidden"),
    );
    if (found.length > 0) return found;
  }
  return [];
}

/**
 * The element the author marked as the end of the main sections: the first
 * `data-contents-end` in the sections' own `main`, so a marker elsewhere (a
 * footer) is not read, and none that comes before the first section, which
 * would leave the ruler with nothing to list.
 */
export function contentsEnd(headings: HTMLElement[]): Element | null {
  const end = headings[0]?.closest("main")?.querySelector("[data-contents-end]") ?? null;
  return end && headings[0].compareDocumentPosition(end) & Node.DOCUMENT_POSITION_FOLLOWING ? end : null;
}

/** How many of `headings` (document order) come before `end`: the ruler's. */
export function mainSectionCount(headings: HTMLElement[], end: Element | null): number {
  if (!end) return headings.length;
  return headings.filter((h) => h.compareDocumentPosition(end) & Node.DOCUMENT_POSITION_FOLLOWING).length;
}

/** A section's name: the author's short name for it (`contents-label`), else
 *  the heading's title without the permalink anchor moss appends to it, a
 *  line break in it read as a space, as the build reads it for the id. */
export function headingText(heading: HTMLElement): string {
  const label = heading.dataset.contentsLabel?.trim();
  if (label) return label;
  const copy = heading.cloneNode(true) as HTMLElement;
  copy.querySelector(".moss-heading-anchor")?.remove();
  return lineText(copy);
}

/**
 * Fill the panel, mount the ruler and follow the reading position. The line a
 * heading must cross is the root's `scroll-padding-top`, where a fragment
 * jump parks it, so a row's click marks the section it went to.
 */
export function mountContents(stack: Stack, host: HTMLElement, panels: BarPanels): void {
  const button = host.querySelector<HTMLButtonElement>(".moss-nav-island-sections");
  const menu = host.querySelector<HTMLElement>('[data-island-menu="sections"]');
  if (!button || !menu) return;
  const headings = sectionHeadings();
  menu.replaceChildren();
  menu.hidden = true;
  button.setAttribute("aria-expanded", "false");
  button.hidden = headings.length < MIN_SECTIONS;
  if (button.hidden) return;

  const titles = headings.map(headingText);
  const pictures = contentsPictures() ? sectionPictures(headings) : undefined;
  headings.forEach((heading, i) => {
    const row = document.createElement("a");
    row.href = `#${heading.id}`;
    const picture = pictures?.[i];
    if (picture) {
      row.setAttribute("data-pic", "");
      const title = document.createElement("span");
      title.className = "moss-nav-island-section-title";
      row.append(pictureImg(picture, () => row.removeAttribute("data-pic")), title);
    }
    (row.querySelector(".moss-nav-island-section-title") ?? row).textContent = titles[i];
    row.addEventListener("click", () => panels.close());
    menu.appendChild(row);
  });

  const line = (): number => {
    const reserved = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop);
    return Number.isFinite(reserved) && reserved > 0 ? reserved : 0;
  };
  const current = (): number => {
    const at = Math.max(line(), window.innerHeight * READING_LINE) + LANDING_TOLERANCE;
    let index = -1;
    headings.forEach((heading, i) => {
      if (heading.getBoundingClientRect().top <= at) index = i;
    });
    return index;
  };

  // The ruler lists the main sections only, those before `contents=end`.
  const end = contentsEnd(headings);
  const main = mainSectionCount(headings, end);
  if (main >= MIN_SECTIONS) {
    stack.add(
      mountContentsRuler({
        headings: headings.slice(0, main),
        titles: titles.slice(0, main),
        label: button.getAttribute("aria-label") ?? "",
        host,
        clearance: line,
        pictures: pictures?.slice(0, main),
        end,
        closing: document.querySelector("footer .moss-hero-closing"),
      }),
    );
  }

  let frame = 0;
  const pass = (): void => {
    frame = 0;
    const index = current();
    host.dispatchEvent(new CustomEvent(SECTION_SYNC_EVENT, { detail: { index } }));
    if (!menu.hidden) markRows(menu.children, index);
    if ((host.dataset.ruler ?? "off") !== "off") panels.close(menu);
  };
  const schedule = (): void => {
    if (!frame) frame = requestAnimationFrame(pass);
  };
  stack.add(() => cancelAnimationFrame(frame));
  stack.on(window, "scroll", schedule, { passive: true });
  stack.on(window, "resize", schedule, { passive: true });
  stack.on(button, "click", (event) => {
    markRows(menu.children, current());
    panels.toggle(button, menu, event);
  });
  pass();
}
