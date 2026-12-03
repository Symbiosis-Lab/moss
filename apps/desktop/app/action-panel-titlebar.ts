/** The titlebar toolbar over a browser panel: mounting, native identity refresh, and login dismissal. */
import { mountPanelChrome, type LoginKind, type PanelSkip } from './shared/action-panel-chrome';
import { readPanelChrome, reloadPanel, setPageFullWidth } from './platform/action-panel';
import { cancelGhostImport } from './platform/site-creation';
import { invoke } from './platform/invoke';
import { hideLoginFailureOverlay } from './login-failure-overlay';
import { markDragRegion } from '@symbiosis-lab/moss-ui/ui/window-drag';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

/**
 * The Matters brand mark from the Matters plugin's `icon.svg`, beside the word
 * "Matters". A brand identity, so it keeps its own colours in light and dark; a
 * `currentColor` version loses the gold disc and reads as a green dot.
 */
const LOGIN_CHROME_MATTERS_ICON_SVG =
  '<svg width="16" height="16" viewBox="0 0 385.45 265" preserveAspectRatio="xMidYMid meet" fill="none" aria-hidden="true">' +
  '<defs>' +
  '<linearGradient id="lchrome-mg" x1="181.63" y1="-2654.34" x2="358.94" y2="-2793.05" ' +
  'gradientTransform="translate(0 -2587.71) scale(1 -1)" gradientUnits="userSpaceOnUse">' +
  '<stop offset="0" stop-color="#d7eae1"/><stop offset="1" stop-color="#79b1a6"/></linearGradient>' +
  '<linearGradient id="lchrome-mo" x1="62.75" y1="-2647.18" x2="215.96" y2="-2806.64" ' +
  'gradientTransform="translate(0 -2587.71) scale(1 -1)" gradientUnits="userSpaceOnUse">' +
  '<stop offset="0" stop-color="#f4e2bc"/><stop offset="1" stop-color="#bf9f5e"/></linearGradient>' +
  '</defs>' +
  // The gold disc overlaps the green one.
  '<path fill="url(#lchrome-mg)" fill-rule="evenodd" d="M265.83,251.75c66.07,0,119.62-53.39,119.62-119.25S331.9,13.25,265.83,13.25s-119.62,53.39-119.62,119.25,53.55,119.25,119.62,119.25Z"/>' +
  '<path fill="url(#lchrome-mo)" fill-rule="evenodd" d="M132.92,265c73.41,0,132.92-59.32,132.92-132.5S206.33,0,132.92,0,0,59.32,0,132.5s59.5,132.5,132.92,132.5Z"/>' +
  '</svg>';

let shownLogin: LoginKind | null = null;
let panelChrome: ReturnType<typeof watchPanelChrome> | null = null;

/** Keep native identity fresh only while this slot owns the toolbar. */
function watchPanelChrome(view: ReturnType<typeof mountPanelChrome>) {
  let disposed = false;
  let version = 0;
  let running = false;
  const read = async () => {
    running = true;
    const request = version;
    try {
      const state = await readPanelChrome();
      if (!disposed && request === version && state) view.update(state);
    } catch (error) {
      console.warn('[panel-chrome]', error);
    } finally {
      running = false;
      if (!disposed && request !== version) void read();
    }
  };
  const refresh = () => {
    version++;
    if (!running) void read();
  };
  // Native events invalidate immediately. Poll for same-document URL and
  // favicon changes, with at most one read in flight.
  const timer = setInterval(refresh, 1000);
  refresh();
  return {
    refresh,
    setSkip: view.setSkip,
    dispose() {
      disposed = true;
      clearInterval(timer);
      view.dispose();
    },
  };
}

export function refreshActionPanelChrome(): void { panelChrome?.refresh(); }

export function dismissLoginPanel(): void {
  // Set login_dismissed before closing so the auto-open-once latch in
  // spawn_process_hooks won't re-fire on the next rebuild for this folder.
  // Best-effort: a failed write is non-fatal (the in-session TS latch
  // still prevents immediate re-open).
  if (shownLogin === 'ghost') {
    void cancelGhostImport();
    return;
  }
  void invoke('set_login_dismissed', { pluginId: 'matters' }).catch(() => { /* non-fatal */ });
  void invoke('browser_chrome_action', { action: 'close' });
}

export function isLoginChromeActive(): boolean {
  return shownLogin !== null;
}

/** The publish's open place, kept here because its page and its toolbar arrive in either order. */
let skipPlace: PanelSkip | null = null;

export function setPanelSkip(place: PanelSkip | null): void {
  skipPlace = place;
  panelChrome?.setSkip(place);
}

/** Whether a page, not the editor, is in the panel. */
export function isBrowserChromeActive(): boolean {
  return panelChrome !== null;
}

/** Close the page in the panel; the panel has no close button, so dragging it shut lands here. */
export function closeBrowserPanel(): void {
  if (shownLogin) dismissLoginPanel();
  else void invoke('browser_chrome_action', { action: 'close' }).catch(console.warn);
}

/** Restore the empty shell placeholder after the toolbar unmounts. */
function restorePlainTitleSpan(section: HTMLElement): HTMLSpanElement {
  section.innerHTML = '';
  const plainTitle = document.createElement('span');
  plainTitle.className = 'moss-plugin-title';
  plainTitle.id = 'moss-plugin-title';
  // A bare drag surface (matches the static span in index.html): the plain
  // plugin-title strip moves the window; exact-target keeps it independent of
  // the section it lives in.
  markDragRegion(plainTitle);
  section.appendChild(plainTitle);
  return plainTitle;
}

/** Show one toolbar for every browser occupant in the existing titlebar. */
export function showActionPanelTitlebar(title: string, login: LoginKind | null = null): void {
  const section = document.getElementById('moss-titlebar-plugin-section');
  const divider = document.getElementById('moss-titlebar-divider');
  shownLogin = section ? login : null;
  panelChrome?.dispose();
  panelChrome = null;
  if (section) {
    panelChrome = watchPanelChrome(mountPanelChrome(section, login === 'matters' ? t('channels.name.matters') : title, login, {
      // The host decides how the page comes back; a failure view would cover it.
      reload: () => { hideLoginFailureOverlay(); return reloadPanel(); },
      showPreview: () => setPageFullWidth(false),
      publicOnly: () => { void cancelGhostImport(true); },
    }, login === 'matters' ? LOGIN_CHROME_MATTERS_ICON_SVG : undefined));
    panelChrome.setSkip(skipPlace);
    section.style.display = 'flex';
  }
  if (divider) divider.style.display = 'block';
  // One body class drives both the opaque titlebar and the preview inset, so they
  // stay in step; without the opaque bar the wallpaper shows above the panel.
  document.body.classList.add('moss-action-panel-below-titlebar');
}

export function hideActionPanelTitlebar(): void {
  panelChrome?.dispose();
  panelChrome = null;
  shownLogin = null;
  const section = document.getElementById('moss-titlebar-plugin-section');
  const divider = document.getElementById('moss-titlebar-divider');
  if (section) {
    section.style.display = 'none';
    // Clear the text too: a hidden span keeps its content, and anything that
    // shows the section again would flash the closed panel's title.
    const plainTitle = document.getElementById('moss-plugin-title');
    if (plainTitle) plainTitle.textContent = '';
    // Restore the plain title after closing the login chrome.
    if (section.querySelector('.moss-panel-chrome')) {
      restorePlainTitleSpan(section);
    }
  }
  if (divider) divider.style.display = 'none';
  document.body.classList.remove('moss-action-panel-below-titlebar');
}
