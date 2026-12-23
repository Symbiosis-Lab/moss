/**
 * Mounts the shipped browser-panel toolbar (`shared/action-panel-chrome.ts`)
 * in a titlebar section of a given width, the way action-panel-titlebar.ts does.
 */
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { UI_STRINGS, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/ui-strings';
import { mountPanelChrome, type LoginKind, type PanelChromeView } from '../../../../app/shared/action-panel-chrome';

let pressed = 0;
let shown = 0;

type Address = PanelChromeView['address'];

(window as unknown as { __panelChrome: unknown }).__panelChrome = {
  get counts() { return [pressed, shown]; },
  /** A toast with two actions: the locale's longest toast sentence, or a given one. */
  toast(what: string | { longest: AppLocale }, id: string) {
    const words = typeof what === 'string' ? what
      : Object.entries(UI_STRINGS[what.longest]).filter(([k]) => k.includes('toast')).map(([, v]) => v).sort((a, b) => b.length - a.length)[0];
    showToast({ what: words, severity: 'NeedsAction' }, {
      id, persistent: true,
      actions: [{ label: 'Aktualisieren und neu starten', variant: 'primary', onClick: () => { pressed += 1; } }, { label: 'Versionshinweise', variant: 'secondary', onClick: () => {} }],
    });
  },
  mount(width: number, address: Address, login: LoginKind | null) {
    document.body.replaceChildren();
    const section = document.createElement('div');
    section.id = 'moss-titlebar-plugin-section';
    section.style.cssText = `display:flex;height:38px;--action-panel-width:${width}px`;
    const shelf = document.createElement('div');
    shelf.id = 'moss-toast-container';
    document.body.append(section, shelf);
    const noop = () => {};
    const view = mountPanelChrome(section, 'Matters', login, { reload: async () => {}, showPreview: () => { shown += 1; }, publicOnly: noop });
    view.update({ name: 'Matters', address, plugin_icon: null, favicon: null });
  },
};
