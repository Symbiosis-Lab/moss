// App Settings — the App-scope view hosted INSIDE the launcher webview.
// LEAN IMPORTS ONLY: settings/settings-ui, shared/ui/toggle and
// shared/editor-font-size (all zero-import leaves) plus utils/editor-font-scale
// (the cross-webview font-size glue — its only imports are the pure leaf and
// utils/moss-events). Enforced by __tests__/lean-imports.test.ts. Do NOT
// import settings-modal.ts / settings-tabs.ts (they pull the heavy settings
// graph).
//
// Four rows (Language / Usage data / Preview features / Editor text size) in
// the uniform setting-row grammar, and on an installed Windows build a fifth,
// "Use moss in a terminal", which puts moss on the user's Path.
// Automatic updates have no row: auto_update is set in app-config.json only.
// Under the rows, the quiet update line (update-line.ts): the version, and an
// update when one waits; off macOS, under it, the About section the app menu
// holds there (about.ts).
//
// Every description is ONE line at the launcher's width. Five rows plus a
// titlebar is all the settings form has room for, and a description that wraps
// costs the same vertical space as another setting. Keep new copy that short.
import { invoke } from "../platform/invoke";
import { createLatestWinsSender } from "@symbiosis-lab/moss-ui/ui/latest-wins-sender";
import { createSettingRow } from "../settings/settings-ui";
import { createToggle, setToggleChecked } from "@symbiosis-lab/moss-ui/ui/shared/ui/toggle";
import { createPillSelect } from "@symbiosis-lab/moss-ui/ui/shared/ui/pill-select";
import { langName } from "@symbiosis-lab/moss-ui/ui/i18n/lang-names";
import { t, getLocale, onLocaleChange, type AppLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { showToast } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { markDragRegion } from "@symbiosis-lab/moss-ui/ui/window-drag";
import {
  EDITOR_FONT_SIZE_STEPS,
  loadEditorFontSize,
  snapEditorFontSize,
} from "@symbiosis-lab/moss-ui/ui/shared/editor-font-size";
import type { AppLanguage } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";
import { onEditorFontSizeChange, setEditorFontSize } from "@symbiosis-lab/moss-ui/ui/utils/editor-font-scale";
import { mountUpdateLine, type UpdateLineController } from "./update-line";
import { mountAbout } from "./about";
import { privacyLink } from "./first-open-consent";

type AutoUpdate = "automatic" | "notify" | "never";
// Provenance of `language`: auto-detected (re-checked each launch) vs. an
// explicit user choice (sticky). Owned by the backend — set_app_locale flips
// it to "user"; set_app_config preserves it. The frontend just round-trips it.
type LanguageSource = "auto" | "user";
interface AppConfig {
  auto_update: AutoUpdate;
  language: AppLanguage;
  language_source: LanguageSource;
  experimental: Record<string, boolean>;
  send_reports?: boolean | null;
}
// Picker order. Labels are each language's own name (lang-names), keyed by the
// hyphenated locale tag.
const LANGUAGES: readonly AppLanguage[] = ["en", "de", "zh_hans", "zh_hant"];
const langLabel = (code: AppLanguage): string => langName(code.replace("_", "-"));
// The i18n runtime locale ("zh-hans") and the AppLanguage binding value ("zh_hans")
// are two encodings of the same enum (see events.rs LocaleChanged note). Map the
// live locale back to AppLanguage so the <select> tracks the actual language.
const LOCALE_TO_LANG: Record<AppLocale, AppLanguage> = { "en": "en", "de": "de", "zh-hans": "zh_hans", "zh-hant": "zh_hant" };

export interface AppSettingsController { destroy(): void; }

/**
 * The editor text-size slider.
 *
 * A size is a continuum, so it gets a continuum: drag and the "Aa" beside the
 * track is redrawn AT the chosen size, so the control shows the answer instead
 * of describing it. (It replaced a −/+ stepper, which made the user click four
 * times to find out what 17px looks like.) The track still runs over the same
 * discrete presets — every stop is a real value the editor can hold.
 *
 * The slider and ⌘+/−/0 in the editor webview move the SAME value: both
 * persist through shared/editor-font-size and broadcast 'moss:editor-font-size'
 * (a Tauri event, so it crosses windows), which is why a floating launcher
 * beside a live editor adjusts it with no new plumbing. `reflect` paints a
 * preset onto all three parts: thumb position, preview size, readout.
 */
function buildFontSlider(): { el: HTMLElement; reflect: (px: number) => void } {
  const wrap = document.createElement("div");
  wrap.className = "moss-font-slider";

  // The preview IS the label: "Aa" rendered at the selected size.
  const preview = document.createElement("span");
  preview.className = "moss-font-slider__preview";
  preview.setAttribute("aria-hidden", "true");
  preview.textContent = "Aa";

  const range = document.createElement("input");
  range.type = "range";
  range.className = "moss-font-slider__range";
  range.min = String(EDITOR_FONT_SIZE_STEPS[0]);
  range.max = String(EDITOR_FONT_SIZE_STEPS[EDITOR_FONT_SIZE_STEPS.length - 1]);
  range.step = "1";
  range.setAttribute("aria-label", t('settings.editor.font_size.label'));
  range.addEventListener("input", () => {
    // Reflect immediately; the broadcast loopback re-reflects the same value.
    reflect(setEditorFontSize(snapEditorFontSize(Number(range.value))));
  });

  const valueEl = document.createElement("span");
  valueEl.className = "moss-font-slider__value";
  // The readout is the control's live status; keys pressed in the EDITOR
  // webview update it, which focus can't announce on its own.
  valueEl.setAttribute("aria-live", "polite");

  const reflect = (px: number): void => {
    range.value = String(px);
    // aria-valuetext so a screen reader hears "14 px", not a bare "14".
    range.setAttribute("aria-valuetext", `${px} px`);
    preview.style.fontSize = `${px}px`;
    // "px" is a unit symbol, not prose — identical in every locale moss ships,
    // so it is formatted here rather than carried as a translation key (same
    // convention as the change-set tooltip's " · " separator).
    valueEl.textContent = `${px} px`;
  };

  wrap.append(preview, range, valueEl);
  return { el: wrap, reflect };
}

export async function mountAppSettings(host: HTMLElement): Promise<AppSettingsController> {
  const config = await invoke<AppConfig>("get_app_config").catch(
    () => ({
      auto_update: "notify", language: "en", language_source: "auto",
      experimental: {},
    } as AppConfig),
  );
  // null where the switch does not apply (not Windows, or a development build).
  let terminalOn = await invoke<boolean | null>("get_terminal_path").then((on) => on ?? null, () => null);
  let terminalRow: HTMLElement | null = null;

  /**
   * Write one setting. A failed write MUST undo the optimistic UI: same rule
   * as the language `<select>` below, which reverts and toasts rather than
   * leaving the control ahead of what is on disk. Reverts go through
   * `setToggleChecked`, never a bare DOM repaint — repainting alone leaves the
   * toggle's internal state ahead of the pixels, and the NEXT click becomes a
   * no-op that persists the value already on disk. Never rejects.
   */
  const persist = (command: string, args: Record<string, unknown>, revert: () => void): Promise<void> =>
    invoke(command, args).then(
      () => {},
      (e) => {
        console.error(`${command} failed`, e);
        revert();
        showToast({ what: t('appsettings.save_failed'), severity: "Blocking" });
      },
    );

  // Each write starts PowerShell, which can take seconds, so quick clicks would
  // race. A failed write shows the last state Path is known to hold.
  let terminalConfirmed = terminalOn ?? false;
  const terminalWrites = createLatestWinsSender<boolean>(async (on) => {
    let failed = false;
    await persist("set_terminal_path", { on }, () => {
      failed = true;
      terminalOn = terminalConfirmed;
      if (terminalRow) setToggleChecked(terminalRow, terminalConfirmed);
    });
    if (!failed) terminalConfirmed = on;
  });

  // Bound per render() to the current slider instance; the mount-scope
  // subscription below outlives re-renders, so a ⌘+ pressed in the editor
  // always moves the live readout (never a GC'd one).
  let reflectFontSize: ((px: number) => void) | null = null;
  let updateLine: UpdateLineController | null = null;
  // Render (or re-render) the whole panel from the current `config` snapshot +
  // the current locale. Called once at mount and again on every live language
  // switch (onLocaleChange below) — the panel is the switch-time surface,
  // so its own labels MUST relabel. Rebuild is safe: rows bind to `config`
  // (no fragile in-progress input); a re-render re-reads it and re-selects the
  // language, so state survives. Old nodes + their listeners are GC'd with innerHTML.
  const render = (): void => {
  host.innerHTML = "";

  // Titlebar (redesign A): a draggable strip that gives the macOS traffic lights
  // a home and centers the title clear of them. The settings gear
  // (.launcher__gear) floats at the top-right via launcher.css. Descriptions below are always
  // visible — no hover reveal — so the panel never shifts on hover.
  const titlebar = document.createElement("div");
  titlebar.className = "launcher__settings-titlebar";
  markDragRegion(titlebar);
  const title = document.createElement("h2");
  title.className = "launcher__settings-title";
  title.textContent = t('appsettings.title');
  titlebar.appendChild(title);
  host.appendChild(titlebar);

  // Scrollable body holds the settings rows.
  const body = document.createElement("div");
  body.className = "launcher__settings-body";
  const section = document.createElement("div");
  section.className = "moss-section";

  // Language ────────────────────────────────────────────────
  const langSelect = createPillSelect({
    options: LANGUAGES.map((code) => ({
      value: code,
      label: langLabel(code),
    })),
    value: config.language,
    ariaLabel: t('appsettings.language'),
  });
  langSelect.setAttribute("data-field", "language");
  langSelect.addEventListener("change", () => {
    const next = langSelect.value as AppLanguage;
    const prev = config.language;
    if (next === prev) return; // no-op guard
    // Live switch — NO restart. Commit local state only on Ok so a failed
    // persist can't leave the dropdown ahead of the real (unchanged) language.
    // The backend rebuilds the native menu/tray and broadcasts LocaleChanged;
    // this launcher webview re-localizes via its own listener (launcher.ts).
    void invoke("set_app_locale", { newLang: next })
      .then(() => {
        config.language = next;
      })
      .catch((e) => {
        console.error("set_app_locale failed", e);
        langSelect.value = prev; // revert the dropdown to the real value
        showToast({ what: t('appsettings.language_switch_failed'), severity: "Blocking" });
      });
  });
  const langRow = createSettingRow(t('appsettings.language'), t('appsettings.language_hint'), langSelect);

  /**
   * Persist a partial change to the app config.
   *
   * The spread carries `config.language`, which may be momentarily stale
   * during a live language switch — but set_app_locale OWNS that field and
   * set_app_config preserves the persisted one, so a mid-switch toggle cannot
   * revert the language on disk. One call site for every config toggle, so
   * that reasoning lives in exactly one place.
   */
  const saveConfig = (patch: Partial<AppConfig>, revert: () => void): void =>
    void persist("set_app_config", { config: { ...config, ...patch } }, revert);

  // Crash reports and logs ──────────────────────────────────
  const usageRow = createToggle({
    label: t('appsettings.usage_label'),
    description: t('appsettings.usage_desc'),
    checked: config.send_reports === true,
    onChange: (checked) => {
      const prev = config.send_reports;
      config.send_reports = checked;
      void persist("set_send_reports", { answer: checked }, () => {
        config.send_reports = prev;
        setToggleChecked(usageRow, prev === true);
      });
    },
  });
  const usageDesc = usageRow.querySelector('.moss-toggle__description');
  if (usageDesc) {
    usageDesc.append(' ', privacyLink(t('appsettings.usage_privacy_link')));
  }

  // Preview features ────────────────────────────────────────
  // Unfinished work ships in the binary but stays out of the way until asked
  // for. Deliberately NOT called "beta", which says nothing about what is
  // unfinished. "Experimental" reads as *may lose my
  // work* to the writers moss is for; this is just unfinished, not unsafe.
  const previewRow = createToggle({
    label: t('appsettings.preview_label'),
    description: t('appsettings.preview_desc'),
    checked: config.experimental?.preview_features === true,
    onChange: (checked) => {
      const prev = config.experimental ?? {};
      const experimental = { ...prev, preview_features: checked };
      config.experimental = experimental;
      // A save that lands tells every window; one that fails tells none.
      saveConfig({ experimental }, () => {
        config.experimental = prev;
        setToggleChecked(previewRow, prev.preview_features === true);
      });
    },
  });

  // Editor text size ────────────────────────────────────────
  // App scope by definition: font size describes the user's eyes, not any
  // site. Live-applied to the editor (cross-window broadcast) — the floating
  // launcher beside a visible editor is the native macOS prefs pattern.
  //
  // No description line: the slider shows "every site; also ⌘+ / ⌘− in the
  // editor" itself: dragging it while the editor is open
  // is the demonstration, and a hint nobody needs costs the same vertical
  // space as another setting.
  const fontSlider = buildFontSlider();
  reflectFontSize = fontSlider.reflect;
  fontSlider.reflect(loadEditorFontSize());
  const fontRow = createSettingRow(
    t('settings.editor.font_size.label'),
    undefined,
    fontSlider.el,
  );

  // Use moss in a terminal ─────────────────────────────────
  terminalRow = terminalOn === null ? null : createToggle({
    label: t('appsettings.terminal_label'),
    description: t('appsettings.terminal_desc'),
    checked: terminalOn,
    onChange: (checked) => {
      terminalOn = checked;
      void terminalWrites.request(checked);
    },
  });

  for (const row of [langRow, usageRow, previewRow, ...(terminalRow ? [terminalRow] : []), fontRow]) {
    row.classList.add("launcher__settings-row");
    section.appendChild(row);
  }

  body.appendChild(section);
  // The update line sits under the rows, outside the hairline list.
  const updateHost = document.createElement("p");
  updateHost.setAttribute("aria-live", "polite");
  body.appendChild(updateHost);
  updateLine?.destroy();
  updateLine = mountUpdateLine(updateHost, "settings");
  const aboutHost = document.createElement("div");
  aboutHost.className = "launcher__about";
  body.appendChild(aboutHost);
  void mountAbout(aboutHost);
  host.appendChild(body);
  }; // end render()

  render();
  // Relabel the panel live on a language switch (it's the switch-time surface).
  // Keep `config.language` in sync with the actual locale first (the LocaleChanged
  // event and set_app_locale's promise can resolve in either order), so render()
  // re-selects the correct language.
  const off = onLocaleChange(() => {
    config.language = LOCALE_TO_LANG[getLocale()] ?? config.language;
    render();
  });
  // Follow font-size changes from anywhere — the editor's ⌘+/−/0, or our own
  // clicks (the broadcast loops back; reflecting the same value is a no-op).
  const offFontSize = onEditorFontSizeChange((px) => reflectFontSize?.(px));
  return {
    destroy() {
      off();
      offFontSize();
      updateLine?.destroy();
      reflectFontSize = null;
      host.innerHTML = "";
    },
  };
}

// ── Toggle wiring ────────────────────────────────────────────────────────────
// The title bar's gear and Cmd+, both open and close this view in the launcher
// webview (pure DOM; window lifecycle is Rust's `window_controller`).
// Settings opens in the same window at the same size as home, so opening and
// closing it never moves the window.

const GEAR_ID = "launcher-settings-button";
const PANEL_ID = "launcher-app-settings";

let controller: AppSettingsController | null = null;
let busy = false; // guards against a second toggle racing an in-flight mount

export function isAppSettingsOpen(): boolean {
  const panel = document.getElementById(PANEL_ID);
  return !!panel && !panel.hasAttribute("hidden");
}

/** Attach the gear's click handler. Safe to call once at launcher init. */
export function wireSettingsButton(): void {
  const gear = document.getElementById(GEAR_ID);
  if (!gear) return;
  gear.addEventListener("click", () => {
    void toggleAppSettings();
  });
}

/** Open if closed, close if open. Mounts/destroys the lean view on the panel. */
export async function toggleAppSettings(): Promise<void> {
  if (busy) return; // a previous open/close is still settling
  const panel = document.getElementById(PANEL_ID);
  if (!panel) return;
  const gear = document.getElementById(GEAR_ID);
  busy = true;
  try {
    if (isAppSettingsOpen()) {
      controller?.destroy();
      controller = null;
      panel.setAttribute("hidden", "");
      window.dispatchEvent(new Event("launcher-home"));
      gear?.setAttribute("aria-expanded", "false");
      gear?.setAttribute("aria-label", t('launcher.settings'));
    } else {
      panel.removeAttribute("hidden");
      controller = await mountAppSettings(panel);
      gear?.setAttribute("aria-expanded", "true");
      gear?.setAttribute("aria-label", t('launcher.close_settings'));
    }
  } finally {
    busy = false;
  }
}

/** Open App Settings if it is closed — idempotent (never closes). Used by the
 *  mount-time pending-flag and the in-place `show-app-settings` event, where a
 *  *toggle* would wrongly close an already-open panel. */
export async function showAppSettings(): Promise<void> {
  if (isAppSettingsOpen()) return;
  await toggleAppSettings();
}

/** Cmd+, (or Ctrl+,) opens App Settings — the launcher's view-bound shortcut. */
export async function handleLauncherKeydown(e: KeyboardEvent): Promise<void> {
  if ((e.metaKey || e.ctrlKey) && e.key === ",") {
    e.preventDefault();
    await toggleAppSettings();
  }
}
