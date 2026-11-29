/**
 * nav-island.ts — the floating nav island's behaviour.
 *
 * The markup ships from `build/components/nav.rs` and is complete without this
 * file: every link in the island is one the masthead also carries, and the
 * island is `display: none` until this module writes `data-shown` on it. So
 * with JavaScript off the island simply never appears.
 * What this module adds is the four things CSS cannot do:
 *
 * 1. **Reveal.** Show the bar when the reader scrolls back UP past the
 *    masthead. Scrolling up is already the gesture that means "I want to go
 *    back", so the nav arriving then is not an interruption.
 * 2. **Folding.** Keep the trail to ONE line at any width by dropping
 *    ancestors from the middle outward into a `…` button. This is measured,
 *    never breakpointed: a media query encodes a guess about how long a site's
 *    titles are, and that guess is wrong for every site but the one it was
 *    tuned on.
 * 3. **The two panels** — the folded levels, and this page's sections.
 * 4. **Reading progress**, along the island's own bottom edge.
 *
 * The folding itself — the algorithm, the measurement rules, the panel
 * placement — lives in `breadcrumb-fold.ts`, because the masthead folds the
 * same way (one behaviour, two consumers). What stays here is the island's
 * own wiring: reveal, the two panels' mutual exclusion, scrollspy, teardown.
 * The geometry that only an engine can answer — that the row never wraps and
 * never overflows, that the panel's labels all start at the same x — is
 * asserted in tests/render-gates/site/nav-island.spec.ts.
 */

import { applyFold, inlineAvailableExtent, placePanel, trailOverflows } from "./breadcrumb-fold";
import { mountContentsRuler } from "./contents-ruler";
import { contentsPictures, inGridCell, pictureImg, sectionPictures } from "./section-pictures";
import { markRows, SECTION_SYNC_EVENT } from "./section-event";
import { mountSectionName } from "./section-name";
import { teardownStack } from "./teardown";

/**
 * Fallback clearance below the island's own bottom edge before a heading
 * counts as "the section you are in", used only when the root carries no
 * `scroll-padding-top` (see `scrollspyLine`). The LINE itself is measured
 * from the bar — hard-coding the whole thing was a guess at the island's
 * height, and the same species of guess folding rejects too:
 * change the bar's padding and the scrollspy quietly stops agreeing with
 * the screen.
 */
const SCROLLSPY_CLEARANCE = 28;

/** `pinned` is the island of a site with no header; `trail` is every other. */
type IslandShape = "trail" | "pinned";

/** A section is current once its heading has passed this fraction of the
 *  window's height, so the mark changes as the reader reaches it rather than
 *  once it has nearly scrolled away. */
const READING_LINE = 0.35;

/** Ignore scroll jitter below this many pixels when deciding direction. */
const JITTER = 2;

/**
 * How far below the scrollspy line a heading may sit and still count as having
 * reached it. Sub-pixel: see `currentSection`.
 */
const LANDING_TOLERANCE = 1;

/**
 * How many sections make a contents table — and so, as revised 2026-08-30,
 * whether the island appears at all.
 *
 * Two. A list of one names the page's only section, which the title directly
 * above it already said, so the bar would be summoned to repeat what the
 * reader just read. Wikis set this higher (MediaWiki auto-shows a TOC at four)
 * because their contents block is in the flow and pushes the article down;
 * this one lives behind a button in a bar you have to scroll up to ask for, so
 * an extra row costs nothing and only the list of one is genuinely empty.
 */
const MIN_SECTIONS = 2;

// ---------------------------------------------------------------------------
// DOM wiring
// ---------------------------------------------------------------------------

/** Everything the previous `initNavIsland()` bound, undone on the next call. */
const stack = teardownStack();
const { on } = stack;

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
 *  the heading's title without the permalink anchor moss appends to it. */
export function headingText(heading: HTMLElement): string {
  const label = heading.dataset.contentsLabel?.trim();
  if (label) return label;
  const copy = heading.cloneNode(true) as HTMLElement;
  copy.querySelector(".moss-heading-anchor")?.remove();
  return (copy.textContent ?? "").trim();
}

export function initNavIsland(): void {
  // Undo the previous wiring FIRST and unconditionally. A morph to a page with
  // no island leaves the old nodes detached, and listeners still holding them
  // keep that dead subtree alive for as long as the tab does. Doing this after
  // the early return below would skip exactly the case that needs it.
  stack.release();

  const mounted = document.querySelector<HTMLElement>(".moss-nav-island");
  if (!mounted) return;
  const island = mounted;

  const found = island.querySelector<HTMLElement>(".moss-nav-island-bar");
  const trail = island.querySelector<HTMLElement>(".moss-nav-island-trail");
  // A site with `[site].header = "none"` has no masthead to scroll away from:
  // its island has no trail, only the site's name and the sections button,
  // with the controls following it as a sibling, and is on screen from the
  // first section on instead of on scroll-up.
  const shape: IslandShape = island.dataset.header === "none" ? "pinned" : "trail";
  if (!found || (shape === "trail" && !trail)) return;
  const bar = found;

  // Writing `data-shown` is what makes the island renderable at all. Do it
  // before the display probe below, or the probe reads the JS-off state and
  // always says "off". `inert` starts on to match: hidden means out of the tab
  // order and out of the accessibility tree, not merely transparent.
  island.dataset.shown = "false";
  island.inert = true;
  island.removeAttribute("data-top");

  // The trail's parts; all absent on a pinned island.
  const inTrail = <T extends Element>(selector: string): T[] => [...(trail?.querySelectorAll<T>(selector) ?? [])];
  const crumbs = inTrail<HTMLElement>("[data-island-crumb]");
  const moreBtn = inTrail<HTMLButtonElement>(".moss-nav-island-more")[0] ?? null;
  const moreSep = inTrail<HTMLElement>("[data-trail-more-separator]")[0] ?? null;
  const sectionsBtn = island.querySelector<HTMLButtonElement>(".moss-nav-island-sections");
  // Which headings become the sections panel. One level only: a flat list
  // stays scannable at a glance, and every heading moss emits carries an `id`,
  // so each row is a real link that works with the panel closed. The level is
  // the shallowest the page uses, `h2` on almost every page. The build leaves
  // the sections button out of a pinned island whose sections are too short to
  // list (and the whole island out of a trail one), so no button, no sections.
  const headings = sectionsBtn ? sectionHeadings() : [];
  const levelsMenu = island.querySelector<HTMLElement>('[data-island-menu="levels"]');
  const sectionsMenu = island.querySelector<HTMLElement>('[data-island-menu="sections"]');
  const progress = island.querySelector<HTMLElement>(".moss-nav-island-progress-fill");
  const header = document.querySelector<HTMLElement>("header");
  // A pinned island's controls are its next sibling (see site.css).
  const next = island.nextElementSibling as HTMLElement | null;
  const controls = shape === "pinned" && next?.matches(".nav-icons") ? next : null;

  /**
   * Where a pinned island's controls stand matters to two things, both read
   * here, on layout only: the top of their place at the top (the scroll
   * offset from which they start to leave view), and their width in a row, the slot
   * the bar and the page's title line keep free for them. The width is the sum of the controls, so it
   * is the same while they stand in a column under the ruler.
   */
  let topEdge = 0;
  function measureControls(): void {
    if (!controls) return;
    const items = [...controls.children] as HTMLElement[];
    const gap = parseFloat(getComputedStyle(controls).columnGap) || 0;
    const tallest = Math.max(...items.map((item) => item.offsetHeight));
    topEdge = bar.offsetTop + (bar.offsetHeight - tallest) / 2;
    const width = items.reduce((sum, item) => sum + item.offsetWidth, 0) + gap * (items.length - 1);
    // On `body`: the bar keeps this slot free, and the page's title line
    // keeps it free for the controls' place at the top.
    document.body.style.setProperty("--moss-nav-island-controls", `${width}px`);
    // One row's height, for the stylesheet's place on the title line.
    document.body.style.setProperty("--moss-nav-row", `${tallest}px`);
    placeAtTitle(controls, tallest);
  }

  /** The page's title: the article's first or second child (after a kicker). */
  const pageTitle = (): Element | undefined => {
    const article = document.querySelector("main > article");
    return article && getComputedStyle(article).writingMode === "horizontal-tb"
      ? [...article.children].slice(0, 2).find((c) => c.matches("h1:not(.visually-hidden)"))
      : undefined;
  };

  /**
   * At the top the controls stand on the page's title line, centred on its
   * first line (the stylesheet ends them at the text column's end). Written as
   * that centre, in px from the controls' containing block, on `body`; a page
   * without a title, or set vertically, keeps the bar's place. Their top edge
   * there is half a row above the centre: `box` may be standing in a column
   * under the ruler when this measures, so its own height is not the row's.
   */
  function placeAtTitle(box: HTMLElement, rowHeight: number): void {
    const title = pageTitle();
    const range = document.createRange();
    if (title) range.selectNodeContents(title);
    const line = title && range.getClientRects()[0];
    if (!line) {
      document.body.style.removeProperty("--moss-nav-title-line");
      return;
    }
    const parent = box.offsetParent as HTMLElement | null;
    const top = parent ? parent.getBoundingClientRect().top + window.scrollY + parent.clientTop : 0;
    const centre = line.top + window.scrollY + line.height / 2;
    topEdge = centre - rowHeight / 2;
    document.body.style.setProperty("--moss-nav-title-line", `${centre - top}px`);
  }

  stack.add(() => {
    for (const name of ["--moss-nav-island-controls", "--moss-nav-row", "--moss-nav-title-line"]) document.body.style.removeProperty(name);
  });

  // Empty the sections panel FIRST, and unconditionally. A morph swaps the
  // document under an island that survives, so rows left from the previous
  // page are worse than useless: they name sections the reader cannot see and
  // link to ids no longer in the document. This has to happen on the way to a
  // dormant island too, which is why it sits above the gate rather than beside
  // the rebuild below.
  if (sectionsMenu && sectionsBtn) {
    sectionsMenu.replaceChildren();
    sectionsMenu.hidden = true;
    sectionsBtn.setAttribute("aria-expanded", "false");
    sectionsBtn.hidden = shape === "pinned" && headings.length < MIN_SECTIONS;
  }

  // Two ways for a page to have no island, and one exit for both: remove
  // `data-shown` — without it site.css leaves the island `display: none` — and
  // bind nothing, so the markup is left exactly as emitted.
  //
  //  1. No contents table. The island appears only where the page has two or
  //     more sections. Everything else it carries — the trail, the progress
  //     rule — is a second copy of something the masthead holds one
  //     scroll-to-top away; the sections panel is the only thing it alone
  //     offers, so it is the only thing that earns a bar. Whether those
  //     sections hold enough text to be worth listing is the build's call
  //     (`wants_contents_list`): a page that fails it ships no island.
  //  2. The theme's off-switch, `--moss-nav-island-display: none`. Read as a
  //     computed value rather than as a custom property so a site can disable
  //     the island from inside a media query. It is checked second because it
  //     forces a style read and the heading count does not.
  if (
    (headings.length < MIN_SECTIONS && shape === "trail") ||
    getComputedStyle(island).display === "none"
  ) {
    island.removeAttribute("data-shown");
    island.inert = false;
    return;
  }
  // With no header, the island is the page's only chrome: a page with no
  // contents table shows it, controls alone, from the start.
  if (headings.length < MIN_SECTIONS) {
    island.dataset.shown = "true";
    island.inert = false;
    measureControls();
    return;
  }

  const titles = headings.map(headingText);

  const pictures = contentsPictures() ? sectionPictures(headings) : undefined;

  if (sectionsMenu) {
    headings.forEach((heading, i) => {
      const row = document.createElement("a");
      row.href = `#${heading.id}`;
      const picture = pictures?.[i];
      if (picture) {
        // The title has its own box, which CSS ends with an ellipsis beside
        // the picture.
        row.setAttribute("data-pic", "");
        const title = document.createElement("span");
        title.className = "moss-nav-island-section-title";
        row.append(pictureImg(picture, () => row.removeAttribute("data-pic")), title);
      }
      (row.querySelector(".moss-nav-island-section-title") ?? row).textContent = titles[i];
      row.addEventListener("click", () => closeMenus());
      sectionsMenu.appendChild(row);
    });
  }

  // The wide-screen contents ruler and the section name on the button both
  // follow `currentSection` through `SECTION_SYNC_EVENT`; neither keeps a
  // scrollspy of its own. They must exist before the first `pass()` at the
  // bottom, whose notification they would otherwise miss.
  if (sectionsBtn) {
    // The ruler lists the main sections only: those before the element the
    // author marked as the end of them (`contents=end`). The island's panel
    // keeps them all.
    const end = contentsEnd(headings);
    const main = mainSectionCount(headings, end);
    const label = sectionsBtn.getAttribute("aria-label") ?? "";
    if (main >= MIN_SECTIONS) {
      stack.add(
        mountContentsRuler({
          headings: headings.slice(0, main),
          titles: titles.slice(0, main),
          label,
          island,
          clearance: scrollspyLine,
          pictures: pictures?.slice(0, main),
          end,
          closing: document.querySelector("footer .moss-hero-closing"),
        }),
      );
    }
    stack.add(mountSectionName({ button: sectionsBtn, island, titles }));
  }

  // -------------------------------------------------------------------------
  // Reveal
  // -------------------------------------------------------------------------

  let lastY = window.scrollY;
  let shown = false;

  /** The masthead's own bottom edge — above it the island would only repeat
   *  what is already on screen, which is also why it never fights a hero. */
  const mastheadBottom = (): number =>
    header ? header.offsetTop + header.offsetHeight : 0;

  /**
   * Show or hide the island — and take it out of the page entirely while it is
   * hidden.
   *
   * `inert` is what makes "hidden" mean hidden. Without it the bar is merely
   * transparent: its links stay in the tab order and in the accessibility
   * tree, so every breadcrumbed page announced its breadcrumb twice, and one
   * Tab from the top of the document landed inside an invisible bar sitting on
   * top of the masthead — the trap this was supposed to prevent, arrived at
   * from the other direction.
   *
   * It also settles what "reveal on focus" was for. The island holds no
   * destination the masthead does not also hold, so there is
   * nothing a keyboard reader loses by it being unreachable while invisible —
   * and scrolling up, which is how they reveal it, is a key press away.
   */
  function setShown(next: boolean): void {
    if (next === shown) return;
    shown = next;
    island.dataset.shown = String(next);
    island.inert = !next;
    if (!next) closeMenus();
  }

  /**
   * One frame's work for everything that follows the scroll position.
   *
   * Scroll and resize only schedule it. Reads (scroll offset, the masthead's
   * edge, every heading's top) come first, then the ruler's own reads run off
   * the event below, then the writes — so a scroll costs one layout however
   * many surfaces follow it, where it used to cost one per write-then-read.
   */
  function pass(): void {
    frame = 0;
    if (relayout) {
      relayout = false;
      layoutTrail();
      measureControls();
    }
    const y = window.scrollY;
    const past = y > mastheadBottom();
    const doc = document.documentElement;
    const scrollable = doc.scrollHeight - doc.clientHeight;
    const index = currentSection();

    // Listeners (the ruler's fade, the button's name) read next, still before
    // anything below has written.
    island.dispatchEvent(new CustomEvent(SECTION_SYNC_EVENT, { detail: { index } }));
    // The controls keep their place at the top until they start to leave view.
    if (controls) island.toggleAttribute("data-top", y < topEdge);

    if (shape === "pinned") {
      // On screen once the first section has reached the bar (not the
      // reading line, which a short opening passes on load), and there for
      // the rest of the page, except where the ruler stands in for it.
      if (!yieldToRuler()) setShown(headings[0].getBoundingClientRect().top <= scrollspyLine() + LANDING_TOLERANCE);
    } else if (!past) {
      setShown(false);
    } else if (y < lastY - JITTER) {
      setShown(true);
    } else if (y > lastY + JITTER) {
      setShown(false);
    }
    lastY = y;

    if (progress) {
      const pct = scrollable > 0 ? (y / scrollable) * 100 : 0;
      progress.style.width = `${Math.max(0, Math.min(100, pct))}%`;
    }
    // A closed panel is marked when it opens, not on every frame.
    if (sectionsMenu && !sectionsMenu.hidden) markRows(sectionsMenu.children, index);
  }

  /**
   * Wherever the ruler is the page's contents list, faded or not, a pinned
   * island, there without being asked for, is put away; true when it was. A
   * trail island keeps its bar, the way back up the site, and loses only its
   * sections, which site.css hides.
   */
  function yieldToRuler(): boolean {
    const ruler = island.dataset.ruler ?? "off";
    if (ruler === "off") return false;
    if (shape === "pinned") {
      setShown(false);
      return true;
    }
    if (sectionsMenu && !sectionsMenu.hidden) closeMenus(levelsMenu ?? undefined);
    return false;
  }
  // A ruler mounted or resized into place between scroll passes takes over at
  // once rather than on the next scroll.
  if (typeof MutationObserver !== "undefined") {
    const mo = new MutationObserver(yieldToRuler);
    mo.observe(island, { attributes: true, attributeFilter: ["data-ruler"] });
    stack.add(() => mo.disconnect());
  }

  let frame = 0;
  let relayout = false;
  const schedule = (): void => {
    if (!frame) frame = requestAnimationFrame(pass);
  };
  stack.add(() => cancelAnimationFrame(frame));

  on(window, "scroll", schedule, { passive: true });

  // Tabbing past the last row of an open panel used to leave it open behind the
  // page, its button still saying `aria-expanded="true"`, with focus landed on
  // whatever sat underneath. A panel closes when focus leaves the island for
  // the same reason it closes on an outside click: the reader has moved on.
  on(island, "focusout", (event) => {
    const next = (event as FocusEvent).relatedTarget as Node | null;
    if (next && island.contains(next)) return;
    closeMenus();
  });

  // -------------------------------------------------------------------------
  // Folding
  // -------------------------------------------------------------------------

  /** The folded level names, kept so the tooltip can be restored after a close. */
  let levelNames = "";

  function foldTrail(): void {
    if (!trail || !moreBtn || !moreSep || !levelsMenu) return;
    // The algorithm and its measurement rules live in breadcrumb-fold.ts —
    // shared with the masthead, which folds the same way.
    levelNames = applyFold({
      trail,
      crumbs,
      moreBtn,
      moreSep,
      menu: levelsMenu,
      available: () => inlineAvailableExtent(trail),
    });
  }

  /**
   * Fold the trail around a sections button that carries the section's name.
   *
   * The name's box is a fixed width (see section-name.ts), so the fold has a
   * neighbour that stays put while the reader scrolls. On a window too narrow
   * for it the trail cannot fit even fully folded, and the name is what gives:
   * the button goes back to its glyph alone. Decided here, on layout, by trying
   * the name first — never on scroll, and never from the current width of the
   * trail, which would flip the name off and on as the trail grew and shrank.
   */
  function layoutTrail(): void {
    if (!trail) return;
    island.removeAttribute("data-nameless");
    foldTrail();
    if (trailOverflows(trail)) {
      island.setAttribute("data-nameless", "");
      foldTrail();
    }
  }

  // The trail is a flex item that resizes with the window, with the font, and
  // with a sibling appearing after a morph. Observing the bar catches all three
  // — `resize` alone catches only the first.
  //
  // The trail is observed as well as the bar: the bar keeps its width when the
  // sections button hides (the ruler is up) or changes its name, but the trail
  // beside it gains or loses exactly that room.
  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => layoutTrail());
    ro.observe(bar);
    if (trail) ro.observe(trail);
    // The title line the controls stand on moves when a font arrives or the title wraps.
    const title = controls && pageTitle();
    if (title) {
      const ro2 = new ResizeObserver(() => {
        relayout = true;
        schedule();
      });
      ro2.observe(title);
      stack.add(() => ro2.disconnect());
    }
    stack.add(() => ro.disconnect());
  }
  on(window, "resize", () => {
    relayout = true;
    schedule();
  }, { passive: true });

  // -------------------------------------------------------------------------
  // Sections
  // -------------------------------------------------------------------------

  /**
   * The line a heading must cross to count as the current section.
   *
   * This is the root's `scroll-padding-top` when there is one, because that
   * IS where a fragment jump parks its target — and a section-panel row is an
   * ordinary fragment link whose click leaves the panel open, so the two have
   * to agree. Measuring the bar and adding a constant instead put the line
   * above the landing position: clicking "Section 3" jumped to Section 3 and
   * then highlighted Section 2.
   */
  function scrollspyLine(): number {
    const reserved = parseFloat(
      getComputedStyle(document.documentElement).scrollPaddingTop,
    );
    if (Number.isFinite(reserved) && reserved > 0) return reserved;
    return bar.getBoundingClientRect().bottom + SCROLLSPY_CLEARANCE;
  }

  /**
   * The one scrollspy: the position of the last heading whose top has passed
   * `READING_LINE` of the window (`-1` before the first). Reading only; `pass`
   * publishes it. On a window so short that the line would sit above the bar,
   * the line is the bar's own (`scrollspyLine`), where a fragment jump parks a
   * heading, so a jump always marks the section it went to.
   *
   * The comparison carries a one-pixel tolerance because "has passed" is a
   * knife edge: a fragment jump parks the heading AT the line, and a page
   * whose layout is fractional parks it a fraction below. Without it every
   * page with a non-integer type scale (every Chinese page, every reader
   * font-scale step) marked the previous section after a jump.
   */
  function currentSection(): number {
    const line = Math.max(scrollspyLine(), window.innerHeight * READING_LINE) + LANDING_TOLERANCE;
    let current = -1;
    headings.forEach((heading, i) => {
      if (heading.getBoundingClientRect().top <= line) current = i;
    });
    return current;
  }

  // -------------------------------------------------------------------------
  // The two panels
  // -------------------------------------------------------------------------

  const panels: Array<[HTMLElement | null, HTMLButtonElement | null]> = [
    [levelsMenu, moreBtn],
    [sectionsMenu, sectionsBtn],
  ];

  function closeMenus(except?: HTMLElement): void {
    panels.forEach(([menu, button]) => {
      if (!menu || !button || menu === except) return;
      menu.hidden = true;
      button.setAttribute("aria-expanded", "false");
    });
    // The `…` names its levels on hover again, now that they are not on screen.
    if (moreBtn && levelsMenu?.hidden && levelNames) {
      moreBtn.setAttribute("data-tooltip", levelNames);
    }
  }

  /** `moveFocus` puts the caret on the first row. Keyboard opens want that —
   *  it is the only way to reach the list. Mouse opens must NOT have it: the
   *  focus ring it draws reads as a box around the first entry that the reader
   *  never asked for and cannot dismiss, and the pointer is already where it
   *  needs to be. */
  function togglePanel(
    menu: HTMLElement,
    button: HTMLButtonElement,
    moveFocus = false,
  ): void {
    const opening = menu.hidden;
    closeMenus(opening ? menu : undefined);
    menu.hidden = !opening;
    button.setAttribute("aria-expanded", String(opening));

    // A tooltip naming the folded levels, stacked on top of the open panel
    // that lists those same levels, is the tooltip covering its own answer.
    // Drop it while the panel is up; `closeMenus` puts it back.
    if (menu === levelsMenu && moreBtn) {
      if (opening) moreBtn.removeAttribute("data-tooltip");
      else if (levelNames) moreBtn.setAttribute("data-tooltip", levelNames);
    }
    if (!opening) return;

    if (menu === sectionsMenu) markRows(menu.children, currentSection());

    // The panels are siblings of the bar (it clips its overflow), so their
    // containing block is `.moss-nav-island` — the full-width fixed wrapper.
    placePanel(menu, button, island, bar);

    if (moveFocus) menu.querySelector("a")?.focus();
  }

  /** A button's `click` fires for Enter/Space too, and that is the one case
   *  that needs focus moved into the panel. `detail` is the click count: a
   *  real pointer press reports 1 or more, a keyboard-synthesized one 0. */
  const openedByKeyboard = (event: Event): boolean =>
    (event as MouseEvent).detail === 0;

  if (moreBtn && levelsMenu) {
    on(moreBtn, "click", (event) =>
      togglePanel(levelsMenu, moreBtn, openedByKeyboard(event)),
    );
  }
  if (sectionsBtn && sectionsMenu) {
    on(sectionsBtn, "click", (event) => {
      pass();
      togglePanel(sectionsMenu, sectionsBtn, openedByKeyboard(event));
    });
  }

  // Escape closes and hands focus back to whatever opened the panel — losing
  // focus to <body> would drop a keyboard reader at the top of the document.
  on(document, "keydown", (event) => {
    if ((event as KeyboardEvent).key !== "Escape") return;
    const opener = panels.find(([menu]) => menu && !menu.hidden)?.[1];
    if (!opener) return;
    closeMenus();
    opener.focus();
  });

  on(document, "pointerdown", (event) => {
    const target = event.target as Element | null;
    if (target?.closest(".moss-nav-island")) return;
    closeMenus();
  });

  layoutTrail();
  measureControls();
  pass();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initNavIsland);
} else {
  initNavIsland();
}

// A preview rebuild morphs the page in place rather than reloading it, so the
// island can be replaced by brand-new nodes none of the listeners above have
// ever seen — and the section list has to be rebuilt from the new headings.
document.addEventListener("moss-morph-patched", initNavIsland);
