/**
 * The viewer the script adds to a page carries no empty `src` or `href`: an empty URL is invalid HTML
 * and resolves to the page's own address.
 */

import { test, expect, afterAll } from "vitest";
import { loadViewer, unloadViewer } from "./fixtures/load-viewer";

afterAll(unloadViewer);

test("the added viewer has no empty src or href", async () => {
  await loadViewer(`
    <div class="moss-gallery">
      <div class="moss-gallery-item">
        <a class="moss-gallery-link" href="a.jpg"><img src="a.jpg" alt="A pier"></a>
      </div>
    </div>`);
  (document.querySelector(".moss-gallery-link") as HTMLElement).click();
  const viewer = document.querySelector(".lightbox-content")?.parentElement;
  expect(viewer).toBeTruthy();
  (document.querySelector(".lightbox-close") as HTMLElement).click();
  expect(viewer!.querySelectorAll('[src=""], [href=""]')).toHaveLength(0);
});
