import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { kbdLabel } from "@symbiosis-lab/moss-ui/ui/utils/kbd-label";
import { APP_KEYS } from './app-keys';
import { markDragRegion } from '@symbiosis-lab/moss-ui/ui/window-drag';

export type LoginKind = 'matters' | 'ghost';
/** The view needs presentation data only, never a navigation identifier. */
export interface PanelChromeView {
  name: string;
  address: { host: string; secure: boolean; display: string } | null;
  plugin_icon: string | null;
  favicon: string | null;
}

const svg = (body: string) => `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
const PLUGIN = svg('<rect x="4" y="4" width="16" height="16" rx="4"/><path d="M8 12h8M12 8v8"/>');

/** `published`: the author says it is out on this place, and the send goes on. */
export interface PanelSkip { name: string; skip(): void; published(): void }

/** The toolbar persists across updates so navigation never steals button focus. */
export function mountPanelChrome(section: HTMLElement, name: string, login: LoginKind | null,
  actions: { reload(): Promise<void>; showPreview(): void; publicOnly(): void }, fallbackMark?: string) {
  section.replaceChildren();
  const [panelLabel, reloadLabel, notSecure, secure] =
    [t('panel.toolbar'), t('app.reload'), t('panel.not_secure'), t('panel.secure')];
  const toolbar = document.createElement('div');
  toolbar.className = 'moss-panel-chrome';
  toolbar.dataset.login = login ?? '';
  toolbar.setAttribute('role', 'toolbar');
  toolbar.setAttribute('aria-label', panelLabel);
  markDragRegion(toolbar);
  const reserve = document.createElement('span');
  reserve.className = 'moss-panel-chrome__reserve';
  markDragRegion(reserve);
  const identity = document.createElement('div');
  identity.className = 'moss-panel-chrome__identity';
  const controls = document.createElement('div');
  controls.className = 'moss-panel-chrome__actions';
  const button = (label: string, icon: string, action: () => void) => {
    const el = document.createElement('button');
    el.type = 'button';
    el.className = 'moss-icon-button';
    el.setAttribute('aria-label', label);
    el.dataset.tooltip = label;
    el.innerHTML = icon;
    el.addEventListener('click', action);
    controls.append(el);
    return el;
  };
  if (login === 'ghost') {
    const publicOnly = button(t('launcher.import.public_only'), '', actions.publicOnly);
    publicOnly.className = 'moss-link moss-panel-chrome__public';
    publicOnly.textContent = t('launcher.import.public_only');
  }
  const reload = button(reloadLabel, svg('<path d="M20 7v5h-5M19 12a7 7 0 1 0-2 5"/>'), () => {
    reload.disabled = true;
    void actions.reload()
      .catch(console.warn).finally(() => { reload.disabled = false; });
  });
  reload.dataset.action = 'reload';
  const split = button(t('toolbar.toggle_full_width'),
    svg('<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/>'), actions.showPreview);
  split.dataset.action = 'show-preview';
  split.dataset.tooltipKbd = kbdLabel(APP_KEYS.fullWidth);
  // A toast the covered titlebar cuts short is read whole in the split. Its
  // tooltip is the native one, which draws above the page.
  const shelf = document.getElementById('moss-toast-container');
  const cutMessage = (event: Event) => {
    const message = (event.target as Element).closest<HTMLElement>('.moss-toast-message');
    return message && message.scrollWidth > message.clientWidth ? message : null;
  };
  const nameCutToast = (event: Event) => {
    const cut = cutMessage(event);
    if (cut) cut.title = cut.textContent ?? '';
    else (event.target as Element).closest('.moss-toast-message')?.removeAttribute('title');
  };
  const showWholeToast = (event: Event) => {
    if ((event.target as Element).closest('a, button') || !split.offsetParent) return;
    if (cutMessage(event)) actions.showPreview();
  };
  shelf?.addEventListener('pointerover', nameCutToast);
  shelf?.addEventListener('click', showWholeToast);
  let skip: HTMLButtonElement | null = null;
  let published: HTMLButtonElement | null = null;
  toolbar.append(reserve, identity, controls);
  section.append(toolbar);

  let disposed = false;
  let previous = '';
  let failedIcon: string | null = null;
  const paint = (state: PanelChromeView) => {
    const signature = JSON.stringify(state);
    if (signature === previous) return;
    previous = signature;
    identity.replaceChildren();
    const mark = document.createElement('span');
    mark.className = 'moss-panel-chrome__mark';
    const fallback = () => {
      mark.replaceChildren();
      if (state.plugin_icon) {
        const img = document.createElement('img');
        img.alt = '';
        img.src = `data:image/svg+xml,${encodeURIComponent(state.plugin_icon)}`;
        img.addEventListener('error', () => { mark.innerHTML = fallbackMark || PLUGIN; });
        mark.append(img);
      } else {
        mark.innerHTML = fallbackMark || PLUGIN;
      }
    };
    fallback();
    if (state.address && state.favicon && state.favicon !== failedIcon) {
      const image = document.createElement('img');
      image.alt = '';
      image.referrerPolicy = 'no-referrer';
      image.addEventListener('load', () => {
        if (!disposed && identity.contains(mark)) mark.replaceChildren(image);
      });
      image.addEventListener('error', () => { failedIcon = state.favicon; });
      image.src = state.favicon;
    }
    identity.append(mark);
    if (state.address) {
      const lock = document.createElement('span');
      lock.className = 'moss-panel-chrome__security';
      lock.dataset.secure = String(state.address.secure);
      lock.setAttribute('aria-label', state.address.secure ? secure : notSecure);
      lock.innerHTML = svg(`<rect x="5" y="10" width="14" height="11" rx="2"/><path d="${state.address.secure ? 'M8 10V7a4 4 0 0 1 8 0v3' : 'M16 10V7a4 4 0 0 0-8 0'}"/>`);
      if (!state.address.secure) lock.append(document.createTextNode(notSecure));
      identity.append(lock);
    }
    const label = document.createElement('span');
    label.className = 'moss-panel-chrome__label';
    label.textContent = state.address?.host || state.name || name;
    if (state.address) {
      label.dataset.tooltip = state.address.display;
    } else {
      label.id = 'moss-plugin-title';
    }
    identity.append(label);
  };
  paint({ address: null, name, plugin_icon: null, favicon: null });

  // Both side columns take the wider side's width so the identity stays centred.
  // Set on the body: the toast over a covering page ends where the buttons start.
  const fit = () => {
    const side = Math.max(reserve.getBoundingClientRect().width, controls.getBoundingClientRect().width);
    document.body.style.setProperty('--panel-chrome-side', `${side}px`);
  };
  const resize = new ResizeObserver(fit);
  resize.observe(controls, { box: 'border-box' });
  resize.observe(reserve);
  return {
    update: paint,
    /** The place open here in a publish, which Skip passes over; null outside one. */
    setSkip(place: PanelSkip | null) {
      skip?.remove();
      published?.remove();
      skip = published = null;
      if (!place) return;
      const el = button(t('publish_run.skip_place', { name: place.name }), '', () => {
        el.disabled = done.disabled = true;
        place.skip();
      });
      el.className = 'moss-link moss-panel-chrome__skip';
      el.textContent = t('copies.action.skip');
      const done = button(t('copies.action.published_place', { name: place.name }), '', () => {
        el.disabled = done.disabled = true;
        place.published();
      });
      done.className = 'moss-link moss-panel-chrome__skip-like moss-panel-chrome__published';
      done.textContent = t('copies.action.published');
      controls.prepend(done, el);
      skip = el;
      published = done;
    },
    dispose() {
      disposed = true;
      resize.disconnect();
      shelf?.removeEventListener('pointerover', nameCutToast);
      shelf?.removeEventListener('click', showWholeToast);
      document.body.style.removeProperty('--panel-chrome-side');
    },
  };
}
