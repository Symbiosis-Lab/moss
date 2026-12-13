/**
 * True while site.css's sheet rules apply to `.nav-links`: they mark it with
 * `--_nav-sheet: on`. `--moss-nav-menu` itself is no answer, since it computes
 * to `sheet` in a browser without style queries too.
 */
export function siteSheetApplies(navLinks: Element): boolean {
  return getComputedStyle(navLinks).getPropertyValue("--_nav-sheet").trim() === "on";
}
