/**
 * The docs demo's host record: the editor in a page with no engine behind it,
 * on a folder in memory. It opens the project for `?lang=`, in that language.
 */
import { fillHost, inPageBus } from '../ui/host';
import { demoTransport } from './engine';
import { openProject } from './fixtures';

const lang = new URLSearchParams(location.search).get('lang') ?? 'en';
const { vault, defaultOpenRel } = openProject(lang);

(window as unknown as { __MOSS_LOCALE__: string }).__MOSS_LOCALE__ = lang;
// The editor opens the page its address names.
history.replaceState(null, '', `${location.pathname}?${new URLSearchParams({ lang, source: defaultOpenRel })}`);

// A focus inside the frame must not scroll the docs page around it.
const focus = HTMLElement.prototype.focus;
HTMLElement.prototype.focus = function (options) { focus.call(this, { ...options, preventScroll: true }); };

// What the docs page's preview pane renders from (site/home/ui/demo/surfaces/window.js): the
// folder's texts, read again after every command the editor sends.
(window as unknown as { __mossDemoFolder: unknown }).__mossDemoFolder = { rootName: vault.rootName, texts: () => vault.texts() };
const call = demoTransport(vault);

fillHost({
  engine: {
    call: async (cmd, args) => {
      try {
        return await call(cmd, args);
      } finally {
        window.dispatchEvent(new Event('moss-demo-change'));
      }
    },
    on: async () => () => {},
  },
  bus: inPageBus(),
  sourceAssetBase: '/__moss/source',
  openExternal: async (url) => { window.open(url, '_blank', 'noopener,noreferrer'); },
  pickFiles: async () => [],
});
