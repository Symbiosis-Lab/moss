import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { crateDir } from "../../../../../scripts/asset-aliases.mjs";

const BRIDGE = readFileSync(
  resolve(crateDir("moss-build"), "src/ops/serve/js/iframe-bridge.js"),
  "utf8",
);

// A child srcdoc frame styled by data-theme, with the real bridge injected.
// The bridge counts itself shell-mounted only in a frame named "moss-preview",
// as the shell's preview iframe is in app/index.html.
async function setup(page: import("@playwright/test").Page) {
  await page.setContent(`
    <iframe id="f" name="moss-preview" srcdoc='<!doctype html><html><head><style>
      html{background:rgb(255,255,255)} html[data-theme="dark"]{background:rgb(0,0,0)}
    </style></head><body>hi</body></html>'></iframe>
  `);
  await page.waitForFunction(() => {
    const f = document.getElementById("f") as HTMLIFrameElement | null;
    return !!f?.contentDocument?.body;
  });
  await page.evaluate((src) => {
    const f = document.getElementById("f") as HTMLIFrameElement;
    const doc = f.contentDocument!;
    const s = doc.createElement("script"); s.textContent = src; doc.body.appendChild(s);
  }, BRIDGE);
}

test("DOWN: moss-set-theme flips the iframe's COMPUTED background", async ({ page }) => {
  await setup(page);
  await page.evaluate(() => {
    const f = document.getElementById("f") as HTMLIFrameElement;
    f.contentWindow!.postMessage({ type: "moss-set-theme", theme: "dark" }, "*");
  });
  // Poll the REAL computed background of the child <html> — a render check, not an attribute check.
  await expect.poll(async () => page.evaluate(() => {
    const f = document.getElementById("f") as HTMLIFrameElement;
    return f.contentWindow!.getComputedStyle(f.contentDocument!.documentElement).backgroundColor;
  })).toBe("rgb(0, 0, 0)");
});

test("UP: a moss-theme-change CustomEvent in the frame is relayed to the parent", async ({ page }) => {
  await setup(page);
  // Parent records relayed theme messages from the child.
  await page.evaluate(() => {
    (window as unknown as { __relayed: string[] }).__relayed = [];
    window.addEventListener("message", (e) => {
      if ((e.data as { type?: string })?.type === "moss-theme-change") {
        (window as unknown as { __relayed: string[] }).__relayed.push((e.data as { theme: string }).theme);
      }
    });
  });
  // Simulate the moon: set data-theme then dispatch the site's CustomEvent (as theme.ts does).
  await page.evaluate(() => {
    const f = document.getElementById("f") as HTMLIFrameElement;
    const doc = f.contentDocument!;
    doc.documentElement.setAttribute("data-theme", "dark");
    doc.documentElement.dispatchEvent(new CustomEvent("moss-theme-change",
      { detail: { theme: "dark", previous: null }, bubbles: true }));
  });
  await expect.poll(async () => page.evaluate(
    () => (window as unknown as { __relayed: string[] }).__relayed)).toContain("dark");
});
