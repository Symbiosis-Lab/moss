/**
 * heading-anchor.ts: a press on a heading's permalink mark copies its address,
 * and a mark its heading has no place for is left out.
 *
 * The mark is a real `<a href="#slug">`, so the browser's own navigation,
 * middle click and keyboard activation work without this script and are never
 * prevented by it.
 */
import { copyFrom } from "./copied";

document.addEventListener("click", (event) => {
  const anchor = (event.target as Element | null)?.closest<HTMLAnchorElement>("a.moss-heading-anchor");
  if (anchor) copyFrom(anchor, location.origin + location.pathname + (anchor.getAttribute("href") ?? ""));
});

/**
 * A mark has no place beside a gutter narrower than it reaches, nor as an item
 * of its own in a flex or grid heading. It has no width, so showing or leaving
 * it out moves nothing. The gutter is the heading's, whatever its last line
 * holds, so a column's marks come and go together.
 */
function fit(): void {
  const windowEnd = document.documentElement.clientWidth;
  const marks = [...document.querySelectorAll<HTMLElement>("a.moss-heading-anchor")];
  const fits = marks.map((mark) => {
    const heading = mark.closest("h1, h2, h3, h4, h5, h6");
    if (!heading) return true;
    const { display, direction, writingMode } = getComputedStyle(heading);
    if (mark.parentElement === heading && /flex|grid/.test(display)) return false;
    if (writingMode !== "horizontal-tb") return true;
    const box = heading.getBoundingClientRect();
    const gutter = direction === "rtl" ? box.left : windowEnd - box.right;
    // Half a pixel, since moss's own phone gutter is exactly what a mark reaches.
    return gutter + 0.5 >= parseFloat(getComputedStyle(mark).scrollMarginInlineEnd);
  });
  marks.forEach((mark, i) => (mark.dataset.fits = fits[i] ? "yes" : "no"));
}

fit();
addEventListener("resize", fit);
document.addEventListener("moss-morph-patched", fit);
