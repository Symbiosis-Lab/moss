/**
 * bar-panels.ts — the panels a bar opens: the folded levels, the page's
 * sections and a folder's pages, in the masthead and in the island alike.
 *
 * One panel is open in a bar at a time. It closes on Escape (focus returns to
 * whatever opened it), on a press outside it and when focus moves elsewhere.
 * The arrow keys, Home and End move between its rows. The rows are plain links
 * and the panel claims no `role="menu"`.
 */

import { placePanel } from "./breadcrumb-fold";
import type { teardownStack } from "../teardown";

export type Stack = ReturnType<typeof teardownStack>;
export type BarPanels = ReturnType<typeof barPanels>;

/**
 * @param container the panels' containing block, around the bar because the
 *                  bar clips its own overflow
 * @param bar       the visible bar a panel hangs off
 */
export function barPanels(stack: Stack, container: HTMLElement, bar: HTMLElement) {
  const { on } = stack;
  let opened: { opener: HTMLElement; menu: HTMLElement } | null = null;

  /** Close `menu` if it is the open one; without a menu, whichever is open. */
  function close(menu = opened?.menu): void {
    if (!opened || opened.menu !== menu) return;
    opened.menu.hidden = true;
    opened.opener.setAttribute("aria-expanded", "false");
    opened = null;
  }

  /** `moveFocus` is for a keyboard open, the only way into the list. After a
   *  pointer open it would draw a ring the reader never asked for. */
  function open(opener: HTMLElement, menu: HTMLElement, moveFocus: boolean): void {
    close();
    opened = { opener, menu };
    menu.hidden = false;
    opener.setAttribute("aria-expanded", "true");
    placePanel(menu, opener, container, bar);
    const current = menu.querySelector<HTMLElement>("[aria-current]");
    menu.scrollTop = current ? current.offsetTop - menu.clientHeight / 2 : 0;
    if (moveFocus) (current ?? menu.querySelector("a"))?.focus({ preventScroll: true });
  }

  const isOpen = (opener: HTMLElement): boolean => opened?.opener === opener;

  on(document, "keydown", (event) => {
    // A key the opener already took, such as the Down that opened the panel.
    if (!opened || event.defaultPrevented) return;
    const { key } = event as KeyboardEvent;
    if (key === "Escape") {
      const { opener } = opened;
      close();
      opener.focus();
      return;
    }
    const rows = [...opened.menu.querySelectorAll("a")];
    const at = rows.indexOf(document.activeElement as HTMLAnchorElement);
    const last = rows.length - 1;
    const to = { ArrowDown: Math.min(at + 1, last), ArrowUp: Math.max(at - 1, 0), Home: 0, End: last }[key];
    if (at < 0 || to === undefined) return;
    event.preventDefault();
    rows[to].focus();
  });

  /** Is `node` in the open panel or on what opened it? The opener's own click
   *  closes the panel; closing before it would make that click open it again. */
  const within = (node: Node | null): boolean => !!opened && (opened.menu.contains(node) || opened.opener.contains(node));
  let pressing = false;

  on(document, "pointerdown", (event) => {
    pressing = within(event.target as Node | null);
    if (!pressing) close();
  });
  for (const type of ["pointerup", "pointercancel"]) on(document, type, () => (pressing = false));

  // Safari focuses no link on a press: closing then would swallow the click.
  on(container, "focusout", (event) => {
    if (!pressing && !within((event as FocusEvent).relatedTarget as Node | null)) close();
  });

  stack.add(() => close());

  return {
    close,
    open,
    isOpen,
    /** Open or close from a `click`, which a keyboard sends with `detail` 0. */
    toggle(opener: HTMLElement, menu: HTMLElement, event: Event): void {
      if (isOpen(opener)) close();
      else open(opener, menu, (event as MouseEvent).detail === 0);
    },
  };
}
