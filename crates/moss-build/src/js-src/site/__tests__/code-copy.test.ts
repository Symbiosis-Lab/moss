/**
 * The button's own rules are checked in real browsers (the code-copy render
 * gate); this covers what only a test page can stage: the preview's morph.
 */
import { afterEach, expect, test, vi } from "vitest";

afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

test("a morph that removes the buttons gets them back, once each", async () => {
  vi.stubGlobal("navigator", { clipboard: { writeText: () => Promise.resolve() } });
  const page = '<div class="moss-code"><pre><code>a\n</code></pre></div><p class="moss-code-line"><code>b</code></p>';
  document.body.innerHTML = page;
  await import("../copy/code-copy");
  expect(document.querySelectorAll(".moss-copy")).toHaveLength(2);
  document.body.innerHTML = page;
  for (let i = 0; i < 2; i++) document.dispatchEvent(new CustomEvent("moss-morph-patched"));
  expect(document.querySelectorAll(".moss-copy")).toHaveLength(2);
});
