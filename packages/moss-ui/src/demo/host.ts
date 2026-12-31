/**
 * The docs demo's host record: the editor in a page with no engine behind it,
 * on a folder in memory. It opens the project for `?lang=`, in that language,
 * or with `?seed=parent` the folder the framing page holds in `__mossSeed`.
 */
import type { MossEvent } from '@symbiosis-lab/moss-ui';
import { fillHost, inPageBus, type Bus } from '../ui/host';
import { demoComments } from './comments';
import { demoTransport } from './engine';
import { folderOf, openProject, seedFrom } from './fixtures';
import { refuse } from './refuse';

const params = new URLSearchParams(location.search);
const lang = params.get('lang') ?? 'en';
const seed = params.get('seed') === 'parent' ? seedFrom(window.parent) : undefined;
// Without this, a broken seed opens the built-in project and looks like it worked.
if (params.get('seed') === 'parent' && !seed) console.warn('moss demo: ?seed=parent, but the framing page has no usable __mossSeed (missing, malformed, or on another origin); opening the built-in project');
const { vault, defaultOpenRel, pictureBase } = seed
  ? { vault: folderOf(seed.name, seed.pages, lang), defaultOpenRel: seed.open, pictureBase: undefined }
  : openProject(lang);

(window as unknown as { __MOSS_LOCALE__: string }).__MOSS_LOCALE__ = lang;
// The editor opens the page its address names, and the preview renders the page it names.
const openAt = (source: string) => history.replaceState(null, '', `${location.pathname}?${new URLSearchParams({ ...(seed && { seed: 'parent' }), lang, source })}`);
// `?file=` opens another page of the project than its own first one: the landing's home page.
openAt(params.get('file') ?? defaultOpenRel);
// The address follows the open page, however it opened (the files, a link, the new-page button):
// the editor says so once a page has loaded. One that moves when it becomes a folder (Create page
// from `[[`) follows after the command's own change. The preview is told again.
export const bus = inPageBus();
export let openPath = '';
const follow = (path: string) => {
  openPath = path.replace(/^\/vault\/[^/]+\//, '');
  openAt(openPath);
  window.dispatchEvent(new Event('moss-demo-change'));
};
bus.on<{ path: string }>('editor:file-ready', ({ path }) => follow(path));
document.addEventListener('editor:file-renamed', (e) => follow((e as CustomEvent<{ newPath: string }>).detail.newPath));

// `?measure=` narrows the text column (the landing's frame).
const measure = Number(params.get('measure'));
if (Number.isFinite(measure) && measure > 0) {
  const style = document.createElement('style');
  style.textContent = `#moss-editor-root{--moss-editor-measure:${measure}px}`;
  document.head.append(style);
}

// A focus inside the frame must not scroll the docs page around it.
const focus = HTMLElement.prototype.focus;
HTMLElement.prototype.focus = function (options) { focus.call(this, { ...options, preventScroll: true }); };

// What the window around the editor builds the site from: the folder's texts.
const engineEvents = inPageBus();
Object.assign(window, { __mossDemoFolder: {
  texts: () => vault.texts(),
  // A title can resolve as missing while the writer is still typing its new page.
  sitePromoted(generation_id: string) {
    engineEvents.emit('moss-event', { kind: 'SitePromoted', payload: { generation_id } } satisfies MossEvent);
  },
} });
// A page opened by `?file=` is one the landing types from empty, so nobody has commented on it yet.
const comments = demoComments(params.has('file') ? '' : `${vault.root}/${vault.rootName}.md`, lang);
const call = demoTransport(vault, comments, seed?.urlOf);

// The editor in the docs' window follows the app: its scroll goes to the window around it, which
// moves the preview pane the way the app's preview bridge does.
bus.on('scroll-sync:editor-to-preview', (sync) => {
  if (window.parent !== window) window.parent.postMessage({ mossScrollSync: sync }, location.origin);
});

const inWindow = window.parent !== window && '__docsWindow' in window.parent;

// A window that shows and hides the panes itself hears the editor's layout button, and answers it.
const framing = inWindow ? (window.parent as unknown as { __docsWindow: { bus?: Bus; openExternal?: (url: string) => void } }).__docsWindow : undefined;
const layoutBus = framing?.bus;
if (layoutBus) {
  for (const name of ['editor:request-full-width', 'editor:request-split']) bus.on(name, () => layoutBus.emit(name));
  // The parent bus outlives a replaced editor. Restore its subscriptions on a history return.
  const connect = () => {
    const off = ['editor:load-source', 'editor:full-width-changed'].map(name =>
      layoutBus.on(name, payload => bus.emit(name, payload)));
    window.addEventListener('pagehide', () => off.forEach(dispose => dispose()), { once: true });
  };
  connect();
  window.addEventListener('pageshow', event => { if (event.persisted) connect(); });
}

fillHost({
  windowControls: 'none',
  folderMenuRows: () => seed?.menu ?? [],
  engine: {
    call: async (cmd, args) => {
      try {
        return await call(cmd, args);
      } finally {
        window.dispatchEvent(new Event('moss-demo-change'));
      }
    },
    on: async (name, handler) => engineEvents.on(name, handler),
  },
  bus,
  comments: comments.moderation,
  sourceAssetBase: pictureBase ?? '/__moss/source',
  openExternal: async (url) => framing?.openExternal ? framing.openExternal(url) : refuse('open_external', 'open-external'),
  pickFiles: async () => {
    refuse('pick_files', 'dialog');
    return [];
  },
});
