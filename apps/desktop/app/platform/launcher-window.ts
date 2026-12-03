/**
 * Platform seam for the launcher's commands: window control, and the site
 * list, drops and new-site flow (one thin call per command in
 * `startup/launcher_commands.rs`, unwrapping the generated `Result`).
 *
 * First tenant of `app/platform/` — the seam the depcruise rule
 * `interim-bindings-tauri-importers` reserves for new Tauri-touching code:
 * modules here may import bindings.ts; everything else new calls through a
 * seam function. Keep tenants thin (one call, no logic) so the seam stays a
 * doorway, not a lobby.
 */

import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";

import { commands, type AboutSection, type DropVerdict, type LocateOutcome, type NewSiteOutcome, type SiteRow, type UpdateLine } from "../bindings";
import { listen } from "./listen";

export type { AboutSection, DropVerdict, LocateOutcome, NewSiteOutcome, SiteRow, UpdateLine };

/** Minimize the launcher — the caption button moss draws where it owns the
 *  WHOLE Windows caption (body.own-titlebar.controls-trailing). */
export function minimizeLauncherWindow(): void {
  void getCurrentWindow().minimize();
}

/**
 * Close the launcher, which Rust turns into a HIDE.
 *
 * The close handler installed in `ensure_launcher_window`
 * (`system/window_controller.rs`) intercepts this
 * (`prevent_close + hide + policy reconcile`) exactly as it already
 * intercepts a native close — this is the SAME window-close event, just
 * triggered from a webview-drawn button instead of the OS caption that
 * `decorations(false)` removed. Anything that actually quits here resurrects
 * the quit-on-close bug `launcher.ts`'s header warns about.
 */
export function closeLauncherWindow(): void {
  void getCurrentWindow().close();
}

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: string };

function unwrap<T>(result: Result<T>): T {
  if (result.status === "ok") return result.data;
  throw result.error;
}

export const listSites = async (): Promise<SiteRow[]> => unwrap(await commands.launcherListSites());
export const openSite = async (path: string): Promise<void> => {
  unwrap(await commands.launcherOpenRecentFolder(path));
};
export const removeSite = async (path: string): Promise<void> => {
  unwrap(await commands.launcherRemoveSite(path));
};
export const revealSite = async (path: string): Promise<void> => {
  unwrap(await commands.launcherRevealSite(path));
};
export const locateSite = async (path: string): Promise<LocateOutcome> => unwrap(await commands.launcherLocateSite(path));
export const classifyDrop = async (paths: string[]): Promise<DropVerdict> => unwrap(await commands.launcherClassifyDrop(paths));
export const dragAddress = (): Promise<string | null> => commands.launcherDragAddress();
export const openDrop = async (paths: string[]): Promise<void> => {
  unwrap(await commands.launcherOpenDrop(paths));
};
export const newSite = async (): Promise<NewSiteOutcome> => unwrap(await commands.launcherNewSite());

/** The person's answer about crash reports and logs; null until they give one. */
export const reportsAnswer = async (): Promise<boolean | null> => unwrap(await commands.getAppConfig()).send_reports ?? null;
export const saveReportsAnswer = async (answer: boolean): Promise<void> => {
  unwrap(await commands.setSendReports(answer));
};

/** Rust changed the list behind the launcher's back (a toast's Undo). */
export function onSitesChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("launcher-sites-changed", () => handler());
}

/** The quiet update line, worded by Rust (`updater/line.rs`). */
export const readUpdateLine = (): Promise<UpdateLine> => commands.updateLine();
/** App Settings' About section, worded by Rust (`about_section`). */
export const readAboutSection = (): Promise<AboutSection> => commands.aboutSection();
/** Press the line's button: the same keys a toast button sends. */
export const runUpdateAction = (key: string): Promise<void> => commands.toastAction(key);
export function onUpdateLineChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("update-line-changed", () => handler());
}
