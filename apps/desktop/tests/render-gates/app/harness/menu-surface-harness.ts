/**
 * Harness for the menu-surface gate: the three menus the app shell opens,
 * each built by the shipped module. Bundled to an IIFE by the spec.
 */
import { openCtxMenu } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';
import { openInputPopover } from '@symbiosis-lab/moss-ui/ui/shared/ui/input-popover';
import { UrlAutocomplete } from '@symbiosis-lab/moss-ui/ui/preview/url-autocomplete';
import { fillHost, host } from '@symbiosis-lab/moss-ui/ui/host';

const pages = ['Home', 'About', 'Notes'].map((title) => ({ title, url_path: title === 'Home' ? '/' : `/${title.toLowerCase()}/`, source_path: `${title.toLowerCase()}.md` }));
fillHost({ ...host, engine: { call: async () => pages } } as unknown as Parameters<typeof fillHost>[0]);

const pill = document.createElement('button');
pill.className = 'moss-btn';
pill.textContent = 'Host';
pill.style.cssText = 'position:fixed;left:40px;top:40px';
const bar = document.createElement('div');
bar.style.cssText = 'position:fixed;left:40px;top:40px;width:360px';
document.body.append(pill, bar);

Object.assign(window, {
  menus: {
    context: () =>
      openCtxMenu({
        position: { kind: 'below', anchor: pill },
        entries: [
          { label: 'moss', action() {} },
          { label: 'GitHub Pages', action() {} },
          { kind: 'separator' },
          { label: 'Disconnect', danger: true, action() {} },
        ],
      }),
    input: () => openInputPopover({ label: 'Link address', at: { x: 40, y: 90 }, type: 'url', placeholder: 'https://', onSubmit() {} }),
    address: () => {
      pill.remove();
      new UrlAutocomplete(bar, { onSelect() {}, onCancel() {} });
    },
  },
});
