/**
 * contents-ruler.ts — a contents ruler in the left margin of a long page.
 *
 * One short dash per section, pinned to the window and centred on its height.
 * Hovering (or focusing) the dashes opens their titles to the right; clicking
 * a dash jumps to that section. It is the wide-screen counterpart of the
 * header's contents panel: `mountContents` (contents.ts) mounts it with the
 * same headings, tears it down on the same morph, and tells it which section
 * is current. Nothing here scans the page for the current section — the one
 * scrollspy is in contents.ts and this module only listens to it.
 *
 * Where the geometry matters, it is measured, not breakpointed:
 *
 * - A plain ruler's label may reach no further than one gutter short of the
 *   text column, or of a wider block beside the ruler, so its maximum width is
 *   `reach - GUTTER - labelLeft`, read from the layout. Titles longer than
 *   that, on either ruler, are one line ended with an ellipsis by CSS.
 * - Under `MIN_LABEL` of room a label names nothing beside the text, so the
 *   titles open over it instead (`data-over`, on either ruler) wherever the
 *   dashes stand `OVER_CLEARANCE` clear of the text; with less, the ruler
 *   stays away and the contents button is all there is.
 * - A `contents: pictures` ruler is up wherever the page reserves its lane:
 *   site.css narrows the column there and sets `--moss-contents-lane` on
 *   `body`, and this module reads only whether that is set, so the media
 *   condition has one owner and nothing here measures the margin.
 * - A site can switch it off with CSS (`display: none`, `visibility: hidden`);
 *   whether it is actually rendered is read on every pass, so the contents
 *   button comes back however it was hidden.
 * - It stays away on a right-to-left page, whose margin is on the other side,
 *   until the ruler mirrors; the contents button is the list there.
 * - It also stays away when the dashes would not fit between the header's row
 *   and the bottom of the window — the list must not scroll, because scrolling
 *   would clip the labels that hang out of it.
 *
 * A page with `contents: pictures` (`opts.pictures`) is the same ruler at rest:
 * the same dashes, the same place, nothing reserved. Hovering or focusing it
 * magnifies the rows in place around the pointer, the focused one showing its
 * section's picture after its name (contents-lens.ts).
 *
 * Where the page and the window give the ruler room, it is the page's one
 * contents list from top to bottom, wherever the reader is: the row never
 * takes the sections back on a scroll. It only fades where it would stand over
 * something: the opening above the first section, a wide block, the page's
 * closing picture, and whatever follows the author's `contents=end` marker.
 *
 * Which of this needs an engine — hit-testing, label clearance, clipping — is
 * asserted in tests/render-gates/site/contents-ruler.spec.ts.
 */

import { markRows, SECTION_SYNC_EVENT, type SectionSyncDetail } from "./section-event";
import { mountContentsLens } from "./contents-lens";
import { pictureImg, type SectionPicture } from "./section-pictures";
import { teardownStack } from "./teardown";

/** Clear space between the widest label and the text column — the same gap
 *  the text keeps from a sidenote. */
const GUTTER = 24;

/** Narrowest label worth showing: about seven CJK characters. Anything less
 *  is a few letters of a title, which names nothing. */
const MIN_LABEL = 96;

/** How far the dashes must stand from the text for titles to open over it:
 *  two gutters, so a margin that only just holds the dashes (a centred column
 *  on a tablet) keeps the contents button. */
const OVER_CLEARANCE = 2 * GUTTER;

/** Fade out once the `contents=end` marker is above the middle of the window. */
const HIDE_ABOVE = 0.5;

export interface RulerOptions {
  headings: HTMLElement[];
  /** Each heading's title, without its permalink anchor. */
  titles: string[];
  /** Which headings are sub-sections: shorter dashes, and the first rows to
   *  go when the list does not fit the window. */
  subs: boolean[];
  /** The nav's accessible name — the localized "sections" string. */
  label: string;
  /** The header: receives `data-ruler` (`on` while the list is on screen,
   *  `away` while it is the contents list but faded, `off` where the
   *  contents button is), and emits `SECTION_SYNC_EVENT`. */
  host: HTMLElement;
  /** Space the header's row occupies at the top of the window. */
  clearance: () => number;
  /** Set on a page with `contents: pictures`: each entry is a section's
   *  picture, or null for a section with no image. */
  pictures?: Array<SectionPicture | null>;
  /** The element the author marked as the end of the main sections
   *  (`contents=end`): the ruler steps aside once its top passes the middle of
   *  the window, and returns when the reader scrolls back above it. */
  end?: Element | null;
  /** The page's closing picture: with no marker, the ruler steps aside as
   *  soon as it comes into view. */
  closing?: Element | null;
}

const hasOwnText = (el: Element): boolean =>
  [...el.childNodes].some((node) => node.nodeType === Node.TEXT_NODE && node.textContent!.trim() !== "");

/** Mount the ruler. Returns its disposer: removes the node and every listener. */
export function mountContentsRuler(opts: RulerOptions): () => void {
  const { headings, titles, host } = opts;
  const first = headings[0];
  const article = first.closest("article") ?? first.closest("main") ?? document.body;
  const stack = teardownStack();
  const { on } = stack;

  const nav = document.createElement("nav");
  nav.className = "moss-contents-ruler";
  nav.setAttribute("aria-label", opts.label);
  nav.hidden = true;
  if (opts.pictures) nav.dataset.contents = "pictures";
  const list = document.createElement("ol");
  const links = headings.map((heading, i) => {
    const link = document.createElement("a");
    link.href = `#${heading.id}`;
    // The visible label may be cut short by CSS; the full title is the link's name.
    link.setAttribute("aria-label", titles[i]);
    link.title = titles[i];
    link.innerHTML =
      '<span class="moss-contents-ruler-dash"></span>' +
      '<span class="moss-contents-ruler-label" aria-hidden="true"></span>';
    const picture = opts.pictures?.[i];
    if (picture) {
      const frame = document.createElement("span");
      frame.className = "moss-contents-ruler-pic";
      frame.setAttribute("aria-hidden", "true");
      frame.append(pictureImg(picture, () => link.removeAttribute("data-pic")));
      link.append(frame);
      link.setAttribute("data-pic", "");
    }
    link.toggleAttribute("data-sub", opts.subs[i]);
    const item = document.createElement("li");
    item.append(link);
    list.append(item);
    return link;
  });
  const subItems = links.filter((_, i) => opts.subs[i]).map((link) => link.parentElement!);
  const labels = links.map(
    (link) => link.querySelector<HTMLElement>(".moss-contents-ruler-label")!,
  );
  labels.forEach((label, i) => (label.textContent = titles[i]));
  nav.append(list);
  // Beside `main`, not inside it: `main` is a size container, which makes it
  // the containing block for fixed descendants and would pin the ruler to the
  // article instead of the window.
  const main = first.closest("main");
  if (main?.parentElement) main.after(nav);
  else document.body.append(nav);
  stack.add(() => nav.remove());
  if (opts.pictures) stack.add(mountContentsLens({ nav, links }));

  // A top-level or `data-width` block whose left edge is left of `edge` is a
  // band, whatever widened it. What the labels must clear is its children,
  // since a band whose content keeps the text column covers nothing; or the
  // block itself when it holds text of its own or no elements at all.
  const scope = first.closest("main") ?? article;
  const collectBands = (edge: number): Element[] =>
    [...new Set([...article.children, ...scope.querySelectorAll("[data-width]")])]
      .filter((block) => {
        const box = block.getBoundingClientRect();
        return box.width > 0 && box.left < edge;
      })
      .flatMap((block) => (block.children.length === 0 || hasOwnText(block) ? [block] : [...block.children]));
  /** Measured by `layout` while the ruler can show, null while it cannot.
   *  `edge` is where the margin a band reaches into ends: the text's left for
   *  the plain ruler, whose titles stop short of it, and the dashes' right for
   *  a pictures ruler, whose text sits beyond its own lane. `over` is set
   *  where the titles open over the text. `bands` is null until the next pass
   *  that needs them. */
  let geo: { edge: number; labelLeft: number; over: boolean; bands: Element[] | null } | null = null;
  /** The labels' last written width: null while they open over the text at
   *  the CSS measure; 0 before the first. */
  let labelWidth: number | null = 0;
  let disposed = false;

  /**
   * One frame's reading and writing, run when the scrollspy reports.
   *
   * The ruler is the contents list whenever it is rendered (not `hidden`, and
   * not hidden by the site's own CSS), faded or not; the header drops its contents
   * button for exactly that, so the list has one place on a page. Reads
   * come first, then the writes.
   */
  function fade(): void {
    if (disposed) return;
    const height = window.innerHeight;
    const zone = geo ? list.getBoundingClientRect() : null;
    const inBody = zone === null || first.getBoundingClientRect().top <= zone.top;
    const notPast = opts.end
      ? opts.end.getBoundingClientRect().top > height * HIDE_ABOVE
      : !opts.closing || opts.closing.getBoundingClientRect().top > height;
    // A wide block beside the ruler is where its labels must stop, one gutter
    // short, as they stop short of the text. One that leaves them under
    // `MIN_LABEL`, or reaches the dashes, would be painted over: the ruler
    // steps aside until it has passed. Only worth measuring while the ruler
    // would otherwise be up.
    let covered = false;
    let width = labelWidth;
    if (geo && zone) {
      let reach = geo.edge;
      if (inBody && notPast) {
        geo.bands ??= collectBands(geo.edge);
        for (const band of geo.bands) {
          const box = band.getBoundingClientRect();
          if (box.top < zone.bottom && box.bottom > zone.top) reach = Math.min(reach, box.left);
        }
      }
      width = geo.over ? null : Math.max(0, Math.floor(reach - GUTTER - geo.labelLeft));
      covered = reach < zone.right || (!opts.pictures && width !== null && width < MIN_LABEL);
    }
    const rendered =
      !nav.hidden &&
      (nav.checkVisibility
        ? nav.checkVisibility({ checkVisibilityCSS: true })
        : getComputedStyle(nav).display !== "none");
    const away = !(inBody && notPast && !covered) && !nav.matches(":focus-within");
    nav.toggleAttribute("data-away", away);
    if (!opts.pictures && width !== labelWidth) {
      labelWidth = width;
      labels.forEach((label) => (label.style.maxWidth = width === null ? "" : `${width}px`));
    }
    host.dataset.ruler = !rendered ? "off" : away ? "away" : "on";
  }

  function layout(): void {
    if (disposed) return;
    const vertical = document.body.dataset.typesetting === "vertical";
    const rtl = getComputedStyle(first).direction === "rtl";
    // A hidden ruler has no boxes: show it, measure, then decide, all before
    // the next paint.
    nav.hidden = false;
    const textLeft = first.getBoundingClientRect().left;
    const labelLeft = labels[0].getBoundingClientRect().left;
    // Shows the whole list, or else its sections alone, and returns its box
    // if it fits between the row and the foot of the window.
    const showSubsIfFit = (subsShown: boolean): DOMRect | null => {
      subItems.forEach((item) => (item.hidden = !subsShown));
      const box = list.getBoundingClientRect();
      return (window.innerHeight - box.height) / 2 >= opts.clearance() ? box : null;
    };
    const fitted = showSubsIfFit(true) ?? (subItems.length > 0 ? showSubsIfFit(false) : null);
    const fits = fitted !== null;
    const listBox = fitted ?? list.getBoundingClientRect();
    // Up to the gutter before the text is the margin the plain ruler's titles
    // may use.
    const room = Math.floor(textLeft - GUTTER - labelLeft);
    // The open names (with a pictures ruler, their pictures and the veil
    // behind them too) stop a gutter short of the text where the margin
    // holds a `MIN_LABEL` name, and open over the text at full length where
    // it does not.
    const span = opts.pictures ? parseFloat(getComputedStyle(nav).getPropertyValue("--moss-contents-span")) : 0;
    const over = room - span < MIN_LABEL;
    const eligible = opts.pictures
      ? getComputedStyle(document.body).getPropertyValue("--moss-contents-lane").trim() !== "" && fits
      : !vertical && !rtl && fits && (!over || textLeft - listBox.right >= OVER_CLEARANCE);
    nav.hidden = !eligible;
    nav.toggleAttribute("data-over", eligible && over);
    if (opts.pictures) {
      nav.style.setProperty("--moss-contents-room", eligible && !over ? `${room}px` : null);
      nav.style.setProperty("--moss-contents-reach", eligible && !over ? `${Math.ceil(labelLeft - nav.getBoundingClientRect().left) + room}px` : null);
    }
    geo = eligible ? { edge: opts.pictures ? listBox.right : textLeft, labelLeft, over, bands: null } : null;
    mark();
    fade();
  }

  // Re-measure whenever the text column may have moved. A ResizeObserver sees
  // size changes only; the reader's font-size control and the sidenote gutter
  // change the column by changing an attribute on the root, so those are
  // watched too. Coalesced to one pass per frame. A change inside the scope
  // (a block added, or restyled) only marks the bands stale, for the next
  // pass that needs them.
  let frame = 0;
  const relayout = (): void => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(layout);
  };
  stack.add(() => cancelAnimationFrame(frame));
  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(relayout);
    ro.observe(article);
    ro.observe(first);
    stack.add(() => ro.disconnect());
  }
  if (typeof MutationObserver !== "undefined") {
    const bandsMo = new MutationObserver(() => {
      if (geo) geo.bands = null;
    });
    bandsMo.observe(scope, { childList: true, subtree: true, attributeFilter: ["class", "style", "data-width"] });
    stack.add(() => bandsMo.disconnect());
    const mo = new MutationObserver(relayout);
    mo.observe(document.documentElement, { attributes: true });
    mo.observe(document.body, { attributes: true });
    stack.add(() => mo.disconnect());
  }
  on(window, "resize", relayout, { passive: true });
  document.fonts?.ready.then(relayout);

  // Keyboard focus keeps the ruler up even where it would have faded.
  on(nav, "focusin", fade);
  on(nav, "focusout", () => requestAnimationFrame(fade));

  // The one scrollspy lives in contents.ts; this is its output, once a frame.
  // With the sub-sections gone, the current row is the section they are in.
  let current = -1;
  let marked = Number.NaN;
  function mark(): void {
    let row = current;
    while (row >= 0 && links[row].parentElement!.hidden) row--;
    if (row === marked) return;
    marked = row;
    markRows(links, row);
  }
  on(host, SECTION_SYNC_EVENT, (event) => {
    fade();
    current = (event as CustomEvent<SectionSyncDetail>).detail.index;
    mark();
  });

  // Without hover (a tablet in landscape) the labels need a gesture of their
  // own: the first tap opens them, the next follows the link.
  on(nav, "click", (event) => {
    if (window.matchMedia?.("(hover: hover)").matches) return;
    if (!nav.hasAttribute("data-open")) {
      event.preventDefault();
      nav.setAttribute("data-open", "");
    }
  });
  on(document, "click", (event) => {
    if (!nav.contains(event.target as Node)) nav.removeAttribute("data-open");
  });

  layout();
  return () => {
    disposed = true;
    stack.release();
    delete host.dataset.ruler;
  };
}
