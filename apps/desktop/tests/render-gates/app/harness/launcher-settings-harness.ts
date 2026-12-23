/**
 * Harness for the launcher App Settings geometry gate.
 *
 * Mounts the SHIPPED `mountAppSettings` into the SHIPPED launcher markup —
 * `#launcher-app-settings.launcher__settings` inside `main.launcher` — so the
 * gate measures the real form the real launcher.css styles. Nothing here
 * writes a settings row by hand; a row that stops emitting its class, or a
 * stylesheet that stops centring the preview, fails in the spec.
 *
 * The window is the subject too: the panel is `position:absolute; inset:0`, so
 * the viewport IS the launcher window and the spec sizes it to the two heights
 * that matter (320 recents, and whatever the form reports).
 *
 * The title bar is shipped markup too: the spec lifts `<header
 * class="launcher__bar">` straight out of launcher.html and hands it over as
 * `__LAUNCHER_BAR_HTML__`, so the mark, the wordmark and the gear are the ones
 * the user gets rather than a hand-built likeness of them.
 *
 * The Tauri IPC boundary is stubbed by the spec's esbuild plugin — everything
 * inside it is the shipped module graph.
 */
import './launcher-answers';
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { listen } from '../../../../app/platform/listen';
import { mountAppSettings } from '../../../../app/launcher/app-settings';
import { t, getLocale, setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { AboutSection, UpdateLine } from '../../../../app/platform/launcher-window';

/** The settings form at its tallest carries the longest update line: the
 *  German one for failing checks (Rust words it, `app_strings.rs`; feedback.rs
 *  `the_german_failing_line_is_the_longest_settings_line` holds it longest). */
const LONGEST_LINE: UpdateLine = {
  home: null,
  settings: 'moss 0.15.21 · Suche nach Updates fehlgeschlagen',
  action: { label: 'Erneut versuchen', event: 'update:check', variant: null },
};
(globalThis as { __mossUpdateLine?: UpdateLine | null }).__mossUpdateLine = LONGEST_LINE;

/** The About section in German, its longest wording (Rust words it,
 *  `about_section` over `app_strings.rs`), so the form is measured wrapping. */
const LONGEST_ABOUT: AboutSection = {
  about: 'Über moss',
  name: 'moss',
  version: 'Version 0.15.21',
  shortcuts: 'Tastaturkurzbefehle',
  check: { label: 'Nach Updates suchen…', event: 'update:check', variant: null },
  quit: { label: 'moss beenden', event: 'app:quit', variant: null },
};
(globalThis as { __mossAboutSection?: AboutSection }).__mossAboutSection = LONGEST_ABOUT;

/** The `<header class="launcher__bar">` lifted verbatim out of launcher.html by
 *  the spec. Building it by hand would make the gate measure a
 *  title bar nobody ships — no mark, no wordmark element, and a hardcoded
 *  English word where the real one now carries 青苔. */
declare const __LAUNCHER_BAR_HTML__: string;

// inTauri() (platform/in-tauri.ts) must report true, or every invoke goes to
// the browser carrier, which this page does not have, and the stubbed answers
// in launcher-answers.ts are never asked.
(globalThis as unknown as { __TAURI__: { core: unknown } }).__TAURI__ = { core: {} };

// The engine events the form subscribes to, over the stubbed Tauri event API.
host.engine = {
  call: () => Promise.reject(new Error('no engine in this harness')),
  on: (name, handler) => listen(name, (e) => handler(e.payload as never)),
};

const main = document.createElement('main');
main.className = 'launcher';
main.insertAdjacentHTML('afterbegin', __LAUNCHER_BAR_HTML__);
const panel = document.createElement('div');
panel.id = 'launcher-app-settings';
panel.className = 'launcher__settings';
main.appendChild(panel);
document.body.appendChild(main);
// macOS, the only platform where the webview draws `[mark] moss` itself and so
// the only one where it can collide with the panel's title. launcher.ts sets
// this via applyOwnTitlebarClass() (utils/kbd-label.ts); without it
// `.launcher__title` is `display:none` and the spec would be measuring
// nothing.
document.body.classList.add('own-titlebar');

const toasts = document.createElement('div');
toasts.id = 'moss-toast-container';
document.body.appendChild(toasts);

interface HarnessApi {
  /** Drive the slider to a preset, the way a drag does (real `input` event). */
  setFontSize(px: number): void;
  /** Switch language the way the form's own <select> does — the panel
   *  re-renders, so the layout under test is that language's. */
  setLocale(locale: AppLocale): void;
  /** The live locale — lets the spec skip a switch that would be a no-op. */
  locale(): AppLocale;
}
const api: HarnessApi = {
  setFontSize(px: number) {
    const range = panel.querySelector('.moss-font-slider__range') as HTMLInputElement;
    range.value = String(px);
    range.dispatchEvent(new Event('input', { bubbles: true }));
  },
  setLocale(locale: AppLocale) {
    setLocale(locale);
    applyWordmark();
  },
  locale() {
    return getLocale();
  },
};
(window as unknown as { __launcherSettings: HarnessApi }).__launcherSettings = api;

/** The two lines of `applyStaticStrings` (launcher.ts) the title bar depends on:
 *  the lang the `:lang(zh)` rules read, and the name itself. Copied rather than
 *  imported because launcher.ts calls `init()` at module scope — importing it
 *  would boot the real window. `the_wordmark_element_is_named_the_same_everywhere`
 *  in mark_sync_test.rs is what holds this copy to the shipped one. */
function applyWordmark(): void {
  document.documentElement.lang = getLocale();
  const title = main.querySelector('.launcher__title');
  const name = main.querySelector('.launcher__title .moss-wordmark');
  if (title instanceof HTMLElement && name instanceof HTMLElement) {
    name.textContent = t('launcher.wordmark');
    title.lang = getLocale();
  }
}
applyWordmark();

void mountAppSettings(panel).then(() => {
  document.body.dataset.mounted = 'yes';
});
