/**
 * Switching the live app's preview to another folder, and looking inside it.
 *
 * The app is already running with basic-site; a second CLI invocation's args
 * are forwarded to the live instance by the single-instance plugin, which
 * switches the preview without a restart. Use the `preview <path>` arg form,
 * NOT a moss:// URL: with a main window open, a forwarded deep-link URL is a
 * backend no-op (deep_link.rs relies on a frontend event for that case, which
 * is racy under load), while `preview` calls build_with_preview_window
 * directly.
 */

import { spawnSync } from "node:child_process";
import * as path from "node:path";
import { fileURLToPath } from "node:url";

// On Windows the rig installs moss and passes its path (scripts/windows-vm/e2e.sh).
export const APP_BINARY = process.env.MOSS_E2E_APP
  || path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../../../../target/release/moss");

/** The main window's address: WebView2 serves the app from http://tauri.localhost. */
export const MAIN_WINDOW_URL = process.platform === "win32" ? "http://tauri.localhost/" : "tauri://localhost";

/** Run fn with the WebDriver context switched into the preview iframe. */
export async function inPreviewFrame<T>(fn: () => Promise<T>): Promise<T> {
  const iframe = await browser.$("#moss-preview-iframe");
  await browser.switchToFrame(iframe);
  try {
    return await fn();
  } finally {
    await browser.switchToParentFrame();
  }
}

/**
 * Show `folder` in the preview and wait until `marker` text is on its page.
 * A dispatch that arrives while the app is still standing up the previous
 * site can get dropped, so it is re-dispatched between waits rather than
 * one-shot. Three 20s waits: the calling step must still finish inside
 * cucumber's 120s step timeout, or its own diagnostics are swallowed.
 */
export async function showInPreview(folder: string, marker: string): Promise<void> {
  for (let attempt = 0; attempt < 3; attempt++) {
    const result = spawnSync(APP_BINARY, ["preview", folder], { timeout: 30000, stdio: "ignore" });
    if (result.error) throw new Error(`Could not dispatch preview switch: ${result.error.message}`);
    const shown = await browser
      .waitUntil(
        async () =>
          inPreviewFrame(() =>
            browser.execute((m) => document.body?.textContent?.includes(m) ?? false, marker),
          ).catch(() => false),
        { timeout: 20000 },
      )
      .then(() => true)
      .catch(() => false);
    if (shown) return;
  }
  throw new Error(`"${marker}" never appeared in the preview after switching to ${folder}`);
}

/** Switch the WebDriver context to the first webview whose URL matches. */
export async function toWebview(matches: (url: string) => boolean): Promise<void> {
  for (const handle of await browser.getWindowHandles()) {
    await browser.switchToWindow(handle);
    if (matches(await browser.getUrl())) return;
  }
  throw new Error("no such webview");
}

/** The preview webview's URL is the bare app origin; editors carry a path. */
export async function previewIsOpen(): Promise<boolean> {
  for (const handle of await browser.getWindowHandles()) {
    await browser.switchToWindow(handle);
    if ((await browser.getUrl()) === MAIN_WINDOW_URL) return true;
  }
  return false;
}
