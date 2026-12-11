/**
 * The docs demo's host record: the editor in a page with no engine behind it,
 * on a folder in memory. It opens the project for `?lang=`, in that language.
 */
import { fillHost, inPageBus } from '../ui/host';
import { demoComments } from './comments';
import { demoTransport } from './engine';
import { openProject } from './fixtures';
import { refuse } from './refuse';

const lang = new URLSearchParams(location.search).get('lang') ?? 'en';
const { vault, defaultOpenRel } = openProject(lang);

(window as unknown as { __MOSS_LOCALE__: string }).__MOSS_LOCALE__ = lang;
// The editor opens the page its address names, and the preview renders the page it names.
const openAt = (source: string) => history.replaceState(null, '', `${location.pathname}?${new URLSearchParams({ lang, source })}`);
openAt(defaultOpenRel);
// The open page moves when it becomes a folder (Create page from `[[`); the address follows it,
// after the command's own change, so the preview is told again.
document.addEventListener('editor:file-renamed', ((e: CustomEvent<{ newPath: string }>) => {
  openAt(e.detail.newPath.replace(/^\/vault\/[^/]+\//, ''));
  window.dispatchEvent(new Event('moss-demo-change'));
}) as EventListener);

// A focus inside the frame must not scroll the docs page around it.
const focus = HTMLElement.prototype.focus;
HTMLElement.prototype.focus = function (options) { focus.call(this, { ...options, preventScroll: true }); };

// What the docs page's preview pane renders from (site/home/ui/demo/surfaces/window.js): the
// folder's texts, read again after every command the editor sends.
(window as unknown as { __mossDemoFolder: unknown }).__mossDemoFolder = { rootName: vault.rootName, texts: () => vault.texts() };
const comments = demoComments(`${vault.root}/${vault.rootName}.md`, lang);
const call = demoTransport(vault, comments);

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
  comments: comments.moderation,
  sourceAssetBase: '/__moss/source',
  openExternal: async () => refuse('open_external', 'open-external'),
  pickFiles: async () => {
    refuse('pick_files', 'dialog');
    return [];
  },
});
