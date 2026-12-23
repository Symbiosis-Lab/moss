/**
 * Launcher window controller.
 *
 * The launcher runs in its own persistent top-level window. Picking a folder
 * fronts the main workspace window and hides this one (`hide_launcher_after_open`,
 * after an open). Closing the launcher window is also just a hide — the
 * window is never destroyed, so moss stays alive in tray-only / Accessory mode
 * and the user can come back via the menu-bar icon.
 *
 * Home: the
 * site list (`sites.ts`), Open folder (`launcher_pick_folder`), New site…
 * (a starter through `launcher_new_site`, or an existing site through the
 * import door, `import-door.ts`), and the window as a drop target for a
 * folder, a Markdown file, an export or an address (`drop.ts`). Rust owns
 * every decision; the commands are
 * in `../../crates/moss-desktop/src/startup/launcher_commands.rs`, reached through
 * `platform/launcher-window.ts`.
 *
 * Do not intercept the window's close event to quit the app (e.g.
 * `app.exit(0)`): close also fires when Rust hides the launcher after a
 * successful pick, so that wiring would take the freshly-opened main window
 * down with the process.
 *
 * No moss editor chrome — by design. Theme is `followTheme()` from the
 * import-free leaf `shared/theme.ts`, nothing more: the window never reloads
 * (it is hidden, never destroyed), so the pre-paint script in launcher.html alone would leave it
 * frozen on the OS value and manual override it was created with. The tooltip
 * system IS used here (via `initTooltips()` + `data-tooltip` on the Settings gear).
 * If you find yourself reaching for `app/editor/` utilities here,
 * stop: this is a separate webview entry point and bringing in the editor
 * module graph will balloon the bundle. The allowed cross-imports are leaf
 * modules with trivial dep graphs: the `@symbiosis-lab/moss-blueprint-grid` package (pure canvas),
 * the locale/i18n utilities (`i18n`, `i18n/locale-detect`, `i18n/live-locale`),
 * `lib/install-log-bridge`, `components/tooltip`, `feedback/app-feedback`,
 * `shared/theme`, the app's menu primitive `shared/ui/ctx-menu`, and the
 * platform seams `platform/launcher-window`, `platform/site-creation` and
 * `platform/webview` (the OS drag event).
 */

// Console + uncaught-error bridge FIRST, before any module can fire
// console.error — same posture as the app shell (main.ts) and the editor.
// Without it, launcher failures (e.g. a picker error) never reach moss.log and
// are invisible in Send-Logs tickets.
import { markStartup } from "@symbiosis-lab/moss-ui/ui/log";
import { installLogBridge } from "@symbiosis-lab/moss-ui/ui/lib/install-log-bridge";
installLogBridge("launcher");

// The host record is filled before any UI module reads it: the log writes to
// moss.log through it, and the cross-window events travel on its bus.
import "../platform/desktop-host";

import { invoke } from "../platform/invoke";
import { listen } from "../platform/listen";
import { t, getLocale, onLocaleChange } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { initLocale } from "@symbiosis-lab/moss-ui/ui/i18n/locale-detect";
import { installLocaleReactivity } from "@symbiosis-lab/moss-ui/ui/i18n/live-locale";
import { startBlueprintGrid } from "@symbiosis-lab/moss-blueprint-grid";
import { initTooltips } from "@symbiosis-lab/moss-ui/ui/components/tooltip";
import { followTheme } from "@symbiosis-lab/moss-ui/ui/shared/theme";
import { initEditHistoryMenu } from "@symbiosis-lab/moss-ui/ui/utils/edit-history";
import { kbdLabel } from "@symbiosis-lab/moss-ui/ui/utils/kbd-label";
import { applyOwnTitlebarClass } from "@symbiosis-lab/moss-ui/ui/utils/fullscreen-class";
import { minimizeLauncherWindow, closeLauncherWindow } from "../platform/launcher-window";
import { wireSettingsButton, handleLauncherKeydown, isAppSettingsOpen, showAppSettings } from "./app-settings";
import { forwardReloadKeys } from "../platform/reload-keys";
import { mountAppFeedback } from "../feedback/app-feedback";
import { onWebviewDragDrop } from "../platform/webview";
import {
  classifyDrop, dragAddress, listSites, locateSite, newSite, onSitesChanged, openDrop, openSite, removeSite, revealSite,
} from "../platform/launcher-window";
import { mountSites } from "./sites";
import { mountDrop } from "./drop";
import { mountImportDoor, importAddress } from "./import-door";
import { mountUpdateLine } from "./update-line";
import { askOnFirstOpen } from "./first-open-consent";
import { openCtxMenu } from "@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu";
import { inspectImportSource, pickImportFile, pickImportTarget, startImport, takePendingImport } from "../platform/site-creation";
import { APP_KEYS } from "../shared/app-keys";

let importDoor: ReturnType<typeof mountImportDoor> | null = null;
let drainImportRequests: () => Promise<void> = async () => {};

const STATUS_ERROR_CLASS = "launcher__status--error";

/**
 * Watchdog delay for the open-launcher safety net (ms). Single source of truth
 * shared with the unit tests so they can't drift from the implementation.
 *
 * On a successful pick the launcher stays optimistically mid-open (button
 * disabled, "Opening …" status) trusting Rust to hide this window
 * (`hide_launcher_after_open`). If that hide stalls/fails, the
 * window would sit on screen forever with a dead button. This delay bounds how
 * long we wait before re-enabling the button + showing a recoverable hint.
 */
export const OPEN_WATCHDOG_MS = 1300;

/**
 * Per-invocation token. Each `handlePickFolder` call bumps this; an earlier
 * armed watchdog bails unless it is still the latest pick. A retry click
 * therefore neutralises the prior pick's stale watchdog.
 */
let pickSeq = 0;

/**
 * True while any launcher gesture is opening something: the folder picker,
 * New site…, a site row, Locate…, or a drop. Every gesture checks this
 * one flag, so two opens never race over the one main window. It also lets
 * the visibility-reset (below) tell "the window re-surfaced mid-open" (leave
 * it alone) apart from "re-surfaced after a stuck open" (reset).
 */
let busy = false;

/** Run `open` unless another gesture is already opening; the one gate. */
export async function exclusive<T>(open: () => Promise<T>): Promise<T | undefined> {
  if (busy) return undefined;
  busy = true;
  try {
    return await open();
  } finally {
    busy = false;
    queueMicrotask(() => void drainImportRequests());
  }
}

function setStatus(message: string, kind: "info" | "error" = "info"): void {
  const status = document.getElementById("launcher-status");
  if (!status) return;
  status.textContent = message;
  status.classList.toggle(STATUS_ERROR_CLASS, kind === "error");
}

/**
 * Re-arm the Open affordance when the launcher window re-surfaces.
 *
 * The launcher is hidden, never destroyed, so whatever status the
 * previous appearance left — the optimistic "Opening …", the watchdog's
 * "stuck" hint, or an error — is still in the DOM when the user re-shows the
 * window via tray/dock. Re-surfacing reads as "fresh start": re-enable the
 * button and clear the status wholesale, errors included (the error was on
 * screen the whole time the window was open, and any new pick repaints the
 * status anyway).
 *
 * Guarded: never clobbers an in-flight pick (the native picker is up, or Rust
 * is mid-open).
 */
export function resetPickAffordanceOnVisible(): void {
  if (document.visibilityState !== "visible") return;
  if (busy) return;

  const button = document.getElementById(
    "launcher-pick-button",
  ) as HTMLButtonElement | null;
  if (button) button.disabled = false;
  setStatus("");
}

/** New site… > From a starter: the save panel names the site; Rust makes the folder and
 *  opens it on the starter picker. A refusal is said here, in the launcher's
 *  own words. */
export async function handleNewSite(): Promise<void> {
  const button = document.getElementById("launcher-new-button") as HTMLButtonElement | null;
  if (!button || busy || importDoor?.isOpen) return;
  button.disabled = true;
  busy = true;
  setStatus("");
  try {
    const outcome = await newSite();
    if (outcome.kind === "Refused") {
      const r = outcome.refusal;
      setStatus(
        r.kind === "Exists"
          ? t('launcher.new_site_exists', { name: r.name })
          : t('launcher.new_site_inside', { site: r.site }),
        "error",
      );
    }
  } catch (err) {
    console.error("[launcher] new_site failed", err);
    setStatus(typeof err === "string" ? err : t('launcher.open_failed'), "error");
  } finally {
    busy = false;
    button.disabled = false;
  }
}

export async function handlePickFolder(): Promise<void> {
  const button = document.getElementById(
    "launcher-pick-button",
  ) as HTMLButtonElement | null;
  if (!button) return;

  if (busy || importDoor?.isOpen) return;
  const myPick = ++pickSeq;
  button.disabled = true;
  busy = true;
  setStatus(t('launcher.choose_folder'));
  try {
    // Rust returns Some(path) on pick, None on cancel.
    const result = await invoke<string | null>("launcher_pick_folder");
    // The native picker is closed and Rust has answered: no longer awaiting a
    // pick. From here we are either back to idle (cancel/error) or optimistically
    // mid-open (success) — a state the visibility-reset is allowed to recover.
    busy = false;
    if (result == null) {
      // User cancelled — restore the affordance, clear status.
      button.disabled = false;
      setStatus("");
      return;
    }
    // Rust's open tail records the open in the recents list.
    // Success path: Rust hides this window after the open succeeds
    // (`hide_launcher_after_open`), making the button moot.
    // Defense-in-depth: if that hide stalls or fails, this window would be
    // stuck on screen with a dead button + stale "Opening …" forever. Arm a
    // watchdog that re-enables the button + shows a recoverable hint IF, when
    // it fires, the launcher is demonstrably still on screen and nothing else
    // has moved on. Under a genuinely-hidden window the re-enable is invisible.
    const openingText = t('launcher.opening').replace('{path}', result);
    setStatus(openingText);
    window.setTimeout(() => {
      // (a) A newer pick (e.g. retry click, or tray re-show flow) supersedes us.
      if (myPick !== pickSeq) return;
      // (b) The launcher genuinely hid — the success we hoped for. No-op.
      if (document.visibilityState === 'hidden') return;
      // (c) Another writer already changed the status — don't stomp it.
      const status = document.getElementById("launcher-status");
      if (!status || status.textContent !== openingText) return;
      const b = document.getElementById(
        "launcher-pick-button",
      ) as HTMLButtonElement | null;
      if (b) b.disabled = false;
      setStatus(t('launcher.open_stuck'));
    }, OPEN_WATCHDOG_MS);
  } catch (err) {
    busy = false;
    console.error("[launcher] pick_folder failed", err);
    button.disabled = false;
    setStatus(typeof err === "string" ? err : t('launcher.open_failed'), "error");
  }
}

function startBackgroundGrid(): void {
  const launcher = document.querySelector<HTMLElement>(".launcher");
  if (!launcher) return;
  startBlueprintGrid(launcher);
  // No teardown wiring needed — when the launcher window is hidden the page
  // stays loaded but inactive; rAF pauses naturally. Rust hides this window
  // after a successful pick (`hide_launcher_after_open`); the user's close
  // gesture also hides (never destroys) it. JS state lives on but is dormant
  // until the window is shown again.
}

/**
 * Apply localized text to the static launcher.html elements. The HTML ships
 * with English fallbacks; this swaps them before first interaction (the
 * launcher webview gets `window.__MOSS_LOCALE__` via its init script, so
 * initLocale() has already resolved the right table).
 */
function applyStaticStrings(): void {
  // The <html> lang is the window's: the language the interface is in, this
  // window having no content of its own to be in another one.
  document.documentElement.lang = getLocale();
  // The window saying its own name: `moss`, or 青苔 in a Chinese interface.
  // The title — mark and name together — carries its own lang, and gets it in
  // the same breath as the text: mark.css keys the face on it and launcher.css
  // the mark's size, so a lang written without the string it describes is a
  // Latin wordmark in a Chinese hand beside a mark sized for 青苔. The <html>
  // lang above is a different claim even where the two agree.
  const title = document.querySelector('.launcher__title');
  const wordmark = document.querySelector('.launcher__title .moss-wordmark');
  if (title instanceof HTMLElement && wordmark instanceof HTMLElement) {
    wordmark.textContent = t('launcher.wordmark');
    title.lang = getLocale();
  }
  const tagline = document.querySelector('.launcher__tagline');
  if (tagline) tagline.textContent = t('launcher.tagline');
  const cta = document.getElementById('launcher-pick-button');
  if (cta) cta.textContent = t('launcher.open_folder');
  const newButton = document.getElementById('launcher-new-button');
  if (newButton) newButton.textContent = t('launcher.new_site');
  const hint = document.getElementById('launcher-hint-text');
  if (hint) hint.textContent = t('launcher.drop_hint');
  const gear = document.getElementById('launcher-settings-button');
  if (gear) {
    gear.setAttribute('data-tooltip', t('launcher.settings'));
    // Keyboard twin bound in app-settings.ts (⌘,/Ctrl+, opens the same
    // panel) — the tooltip teaches it.
    // Via kbdLabel because Ctrl+, works on Windows, so a hardcoded '⌘,' would misname it.
    gear.setAttribute('data-tooltip-kbd', kbdLabel(APP_KEYS.settings));
    gear.setAttribute('aria-label', t('launcher.settings'));
  }
}

/**
 * Wire the minimize/close buttons the webview draws where it owns the whole
 * Windows caption (`body.own-titlebar.controls-trailing`, launcher.css). Safe
 * to call unconditionally on every platform: the buttons are CSS-hidden
 * (`display:none`) everywhere else, so a hidden button can never receive the
 * click this listener answers.
 */
function wireCaptionButtons(): void {
  document.getElementById('launcher-caption-minimize')
    ?.addEventListener('click', () => minimizeLauncherWindow());
  document.getElementById('launcher-caption-close')
    ?.addEventListener('click', () => closeLauncherWindow());
}

function init(): void {
  followTheme();
  // Locale FIRST — every t() below (and in modules called from here) depends
  // on it. Reads window.__MOSS_LOCALE__ injected by Rust.
  initLocale();
  applyStaticStrings();
  // Live language switch (no restart). The language <select> lives in App
  // Settings inside THIS webview, so it's the switch-time surface — re-run the
  // imperative launcher relabel on change and wire the backend broadcast.
  onLocaleChange(() => applyStaticStrings());
  void installLocaleReactivity();

  // Headless lifecycle probe: the launcher is a separate webview, so the app
  // shell's windowState() never runs here. Expose 'Launcher' + the App-Settings
  // open-state for the e2e bridge (pure DOM readers, no side effects).
  const dbg = window as unknown as { __moss_debug?: Record<string, unknown> };
  dbg.__moss_debug = dbg.__moss_debug ?? {};
  dbg.__moss_debug.windowState = () => 'Launcher';
  dbg.__moss_debug.appSettingsOpen = () => isAppSettingsOpen();

  // App Settings (App scope) — the title bar's gear + Cmd+, open the
  // in-webview view. Pure DOM; window lifecycle is owned by Rust window_controller.
  initTooltips();
  applyOwnTitlebarClass(); // body.own-titlebar + body.controls-trailing — see utils/fullscreen-class.ts
  wireCaptionButtons(); // minimize/close drawn where moss owns the whole Windows caption
  // Edit ▸ Undo/Redo arrive as an event, not a keystroke (edit-history.ts).
  initEditHistoryMenu();
  wireSettingsButton();
  // Until the first-open question is answered, home is not free and Settings
  // waits, or it would show the answer from before.
  let asking = true;
  const asked = askOnFirstOpen().finally(() => {
    asking = false;
    void drainImportRequests();
  });
  const openSettings = (): void => void asked.then(showAppSettings);
  document.addEventListener("keydown", (e) => {
    if (!asking) void handleLauncherKeydown(e);
  });
  forwardReloadKeys();

  // App Settings open path — surfaced via tray / app-menu "Settings" while
  // this window is visible. Two cases; both call showAppSettings
  // (idempotent, never closes an already-open panel):
  // Defensive: Promise.resolve(...)+catch so init never throws if a Tauri API is
  // unavailable (e.g. a unit test that mocks invoke loosely).
  // (a) Boot-race pull flag (`launcher_take_pending_settings`): Rust set this
  //     flag before `show_launcher_window` made the window visible, so a
  //     Settings open arriving before this init code ran is covered — open on
  //     first paint without a query-param gamble.
  void Promise.resolve(invoke<boolean>("launcher_take_pending_settings"))
    .then((pending) => { if (pending) openSettings(); })
    .catch(() => {});
  // (b) Live event — when "Settings" is hit while the launcher is already up,
  //     Rust emits "show-app-settings"; showAppSettings is idempotent.
  void Promise.resolve(listen("show-app-settings", openSettings))
    .catch(() => {});

  // Feedback toasts. mountAppFeedback listens for this window's drain ping
  // and THEN drains anything queued before the listener was up (cold start,
  // or a webview reload) — one path, so every surface behaves the same.
  // Mirrors the settings pull-flag pattern above. 'launcher' surface:
  // app-level feedback only — workspace results (deploy confirmations) never
  // render here.
  void mountAppFeedback('launcher').catch(() => {});

  const button = document.getElementById("launcher-pick-button");
  if (!button) {
    console.error("[launcher] cta button not found in DOM");
    return;
  }
  button.addEventListener("click", () => {
    void handlePickFolder();
  });
  // The import door. Every launcher way in ends in `importDoor.offer`; a
  // request from the menu or a `moss://import` link waits in Rust until the
  // home view is free, so a cold start cannot lose it.
  const idle = (): boolean => !busy && !asking && !isAppSettingsOpen() && !importDoor?.isOpen;
  const importHost = document.getElementById("launcher-import");
  if (importHost) importDoor = mountImportDoor(importHost, {
    available: () => !isAppSettingsOpen() && !busy && !asking,
    exclusive,
    inspect: inspectImportSource,
    onClose: () => { void drainImportRequests(); },
    pickTarget: pickImportTarget,
    pickFile: pickImportFile,
    // Released once the import has started, so another site can be opened while
    // it runs; a refusal before that still shows in the door, and a failure
    // after it is the import task's notice.
    start: async (source, typed, path, recognised, waiting) => {
      let begin!: () => void;
      const begun = new Promise<void>((resolve) => { begin = resolve; });
      const finished = startImport({ source, typed, target: { kind: "newFolder", path }, recognised, waiting, started: begin }).then((result) => {
        if (result.status === "error" && !result.error.reported) throw result.error.message;
        if (result.status === "ok" && !result.data.success) throw t("launcher.import.failed");
      });
      await Promise.race([begun, finished]);
      finished.catch(() => {});
    },
  });
  let pendingSource: string | null = null;
  let draining = false;
  drainImportRequests = async () => {
    if (draining || !idle()) return;
    draining = true;
    try {
      pendingSource = (await takePendingImport()) ?? pendingSource;
      if (pendingSource !== null && idle() && importDoor?.offer(pendingSource, false, pendingSource !== "")) pendingSource = null;
    } finally { draining = false; }
  };
  window.addEventListener("launcher-home", () => { void drainImportRequests(); });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") void drainImportRequests();
  });
  // Subscribe before draining what a cold start queued.
  void Promise.resolve(listen("import-requested", () => { void drainImportRequests(); }))
    .then(() => drainImportRequests()).catch(() => {});

  const newButton = document.getElementById("launcher-new-button");
  newButton?.addEventListener("click", () => {
    if (!idle()) return;
    openCtxMenu({
      entries: [
        { id: "existing-site", label: t("launcher.new_site.existing"), action: () => { importDoor?.offer(); } },
        { id: "starter", label: t("launcher.new_site.starter"), action: () => void handleNewSite() },
      ],
      position: { kind: "below", anchor: newButton }, outsideAnchor: newButton,
      ariaLabel: t("launcher.new_site"), logSurface: "launcher-new-site",
    });
  });
  document.addEventListener("paste", (event) => {
    if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement || !idle()) return;
    const text = event.clipboardData?.getData("text/plain");
    if (!text) return;
    try { importDoor?.offer(importAddress(text).href); event.preventDefault(); } catch { /* not an address */ }
  });

  const isHome = idle;
  const sitesHost = document.getElementById("launcher-sites");
  if (sitesHost) {
    const sites = mountSites(sitesHost, {
      list: listSites,
      open: async (path) => { await exclusive(() => openSite(path)); },
      remove: removeSite,
      reveal: revealSite,
      locate: async (path) => (await exclusive(() => locateSite(path))) ?? { kind: "Cancelled" as const },
      setStatus,
      isHome,
    });
    void sites.reload();
    // The window is hidden, never destroyed: re-read the list each time it
    // comes back, and when an Undo changes it from Rust.
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "visible") void sites.reload();
    });
    onLocaleChange(() => void sites.reload());
    void Promise.resolve(onSitesChanged(() => void sites.reload())).catch(() => {});
  }

  const updateHost = document.getElementById("launcher-update");
  if (updateHost) {
    const update = mountUpdateLine(updateHost, "home");
    onLocaleChange(() => void update.refresh());
  }

  const overlay = document.getElementById("launcher-drop");
  if (overlay) {
    const drop = mountDrop(overlay, {
      classify: classifyDrop,
      importSource: async (source) => { importDoor?.offer(source, !/^https?:\/\//i.test(source)); },
      dragAddress,
      open: async (paths) => { await exclusive(() => openDrop(paths)); },
      isHome,
      setStatus,
    });
    void Promise.resolve(onWebviewDragDrop((e) => drop.handle(e.payload))).catch(() => {});
  }

  // Re-surface recovery: if the launcher was hidden after a successful open
  // (button left optimistically disabled) and the user brings it back via tray
  // "Show Window" / dock — which only show()+set_focus(), emitting no event —
  // the watchdog can't have recovered it (it bailed while hidden). Reset the
  // Open affordance the moment the window is visible again. pageshow covers a
  // bfcache restore where visibilitychange may not fire.
  document.addEventListener("visibilitychange", resetPickAffordanceOnVisible);
  window.addEventListener("pageshow", resetPickAffordanceOnVisible);

  startBackgroundGrid();
  markStartup("launcher", "ready");
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", init, { once: true });
} else {
  init();
}
