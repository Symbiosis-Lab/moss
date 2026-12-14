/**
 * The docs demo's host record: the editor in a page with no engine behind it,
 * on a folder in memory. It opens the project for `?lang=`, in that language,
 * or with `?seed=parent` the folder the framing page holds in `__mossSeed`.
 */
import { fillHost, inPageBus } from '../ui/host';
import { demoComments } from './comments';
import { demoTransport } from './engine';
import { folderOf, openProject, seedFrom } from './fixtures';
import { refuse } from './refuse';

const params = new URLSearchParams(location.search);
const lang = params.get('lang') ?? 'en';
const seed = params.get('seed') === 'parent' ? seedFrom(window.parent) : undefined;
// Without this, a broken seed opens the built-in project and looks like it worked.
if (params.get('seed') === 'parent' && !seed) console.warn('moss demo: ?seed=parent, but the framing page has no usable __mossSeed (missing, malformed, or on another origin); opening the built-in project');
const { vault, defaultOpenRel } = seed
  ? { vault: folderOf(seed.name, seed.pages, lang), defaultOpenRel: seed.open }
  : openProject(lang);

(window as unknown as { __MOSS_LOCALE__: string }).__MOSS_LOCALE__ = lang;
// The editor opens the page its address names, and the preview renders the page it names.
const openAt = (source: string) => history.replaceState(null, '', `${location.pathname}?${new URLSearchParams({ ...(seed && { seed: 'parent' }), lang, source })}`);
openAt(defaultOpenRel);
// The address follows the open page: one picked from the files or a link, and one that moves when
// it becomes a folder (Create page from `[[`), after the command's own change; the preview is told again.
const follow = (path: string) => {
  openAt(path.replace(/^\/vault\/[^/]+\//, ''));
  window.dispatchEvent(new Event('moss-demo-change'));
};
document.addEventListener('editor:file-selected', (e) => follow((e as CustomEvent<{ filePath: string }>).detail.filePath));
document.addEventListener('editor:file-renamed', (e) => follow((e as CustomEvent<{ newPath: string }>).detail.newPath));

// A focus inside the frame must not scroll the docs page around it.
const focus = HTMLElement.prototype.focus;
HTMLElement.prototype.focus = function (options) { focus.call(this, { ...options, preventScroll: true }); };

// What the docs page's preview pane renders from (site/home/ui/demo/surfaces/window.js): the
// folder's texts, read again after every command the editor sends.
(window as unknown as { __mossDemoFolder: unknown }).__mossDemoFolder = { root: vault.root, rootName: vault.rootName, texts: () => vault.texts() };
const comments = demoComments(`${vault.root}/${vault.rootName}.md`, lang);
const call = demoTransport(vault, comments);

// The editor in the docs' window follows the app: its scroll goes to the window around it, which
// moves the preview pane the way the app's preview bridge does.
const bus = inPageBus();
bus.on('scroll-sync:editor-to-preview', (sync) => {
  if (window.parent !== window) window.parent.postMessage({ mossScrollSync: sync }, location.origin);
});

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
  bus,
  comments: comments.moderation,
  sourceAssetBase: '/__moss/source',
  openExternal: async () => refuse('open_external', 'open-external'),
  pickFiles: async () => {
    refuse('pick_files', 'dialog');
    return [];
  },
});
