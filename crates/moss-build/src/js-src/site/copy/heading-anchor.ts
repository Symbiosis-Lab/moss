/**
 * heading-anchor.ts: a press on a heading's permalink mark copies its address.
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
