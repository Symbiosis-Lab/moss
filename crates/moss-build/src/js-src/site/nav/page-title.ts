/**
 * page-title.ts — where the page title and a block's first line sit, read by
 * the row on every page and by the morph it loads only when it turns.
 */

/** The page's title: the first or second top-level block of the article
 *  (after a kicker), inside the lead section on a sectioned page. */
export function pageTitle(): HTMLElement | null {
  const article = document.querySelector("main > article");
  const lead = article?.querySelector(":scope > section.moss-section") ?? article;
  if (!lead || getComputedStyle(article!).writingMode !== "horizontal-tb") return null;
  return ([...lead.children].slice(0, 2).find((c) => c.matches("h1:not(.visually-hidden)")) as HTMLElement) ?? null;
}

/** The first or last line's box of a block's text, in the window. */
export function firstLine(el: Element, last = false): DOMRect | null {
  const range = document.createRange();
  range.selectNodeContents(el);
  const lines = range.getClientRects();
  return lines[last ? lines.length - 1 : 0] ?? null;
}
