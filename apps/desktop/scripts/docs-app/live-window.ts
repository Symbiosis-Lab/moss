// The moss window around a site built in the page that shows it (moss compiled to WebAssembly): the shipped
// window (shell-window.ts) with its panes, device toggle, back, forward and title working. The page loads
// the editor and the built site into the two frames `__docsWindow` names, and says there how far it has got.
import { answer } from '../../tests/render-gates/app/harness/tauri-stub/core';
import { listen } from '../../tests/render-gates/app/harness/tauri-stub/event';
import { string } from '../../../../site/home/ui/demo/strings.js';
import { editorFrame, lang, openSplit, previewFrame } from './shell-window';
import { applyPreviewTiling, getDividerPosition, hideDivider, initializeDivider, setOnSnapClose, setOnSnapFull, TWO_PANE_MIN_WIDTH } from '../../app/divider';
import { host } from '@symbiosis-lab/moss-ui/ui/host';
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { PreviewScrollbar } from '@symbiosis-lab/moss-ui/ui/preview/scrollbar';
import { NavigationManager } from '@symbiosis-lab/moss-ui/ui/preview/navigation-manager';
import { OverlaySlot } from '@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot';
import { FullWindowScreen, type ScreenContent } from '@symbiosis-lab/moss-ui/ui/preview/screen/surface';
import { followTheme, isDarkTheme, setThemeOverride, type Theme } from '@symbiosis-lab/moss-ui/ui/shared/theme';
import { mossConfirm } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';
import { removeToastById, showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';

host.engine = {
  call: () => Promise.reject(new Error('no engine behind this window')),
  on: (name, handler) => listen(name, (e) => handler((e as { payload: never }).payload)),
};
followTheme();
initTooltips();
editorFrame.title = string(lang, 'frame');
previewFrame.title = string(lang, 'previewFrame');

// ── The panes ────────────────────────────────────────────────────────────────

type Layout = 'closed' | 'split' | 'full';
const editButton = document.getElementById('moss-edit-button')!;
let layout: Layout = 'closed';
let split = 0;

/** As the app lays its panes out: where two do not fit, an open editor covers the window. */
function setLayout(asked: Layout): void {
  const wasFull = layout === 'full';
  if (layout === 'split') split = getDividerPosition() || split;
  layout = asked === 'split' && innerWidth < TWO_PANE_MIN_WIDTH ? 'full' : asked;
  editorFrame.hidden = layout === 'closed';
  // The pencil hides while the editor is open, and the phone-sized preview centres in what the editor leaves.
  editButton.style.display = layout === 'closed' ? '' : 'none';
  previewFrame.parentElement!.classList.toggle('action-panel-open', layout === 'split');
  if (layout === 'split') {
    openSplit(split);
  } else {
    // Both orders matter: hiding the divider forgets that a page filled the window, which only the tiling call undoes.
    if (layout === 'closed') applyPreviewTiling(false, 0);
    hideDivider();
    if (layout === 'full') applyPreviewTiling(false, innerWidth);
  }
  if (wasFull !== (layout === 'full')) host.bus.emit('editor:full-width-changed', { fullWidth: layout === 'full' });
}

setOnSnapClose(() => setLayout('closed'));
setOnSnapFull(() => setLayout('full'));
initializeDivider({ panelInShell: true });
setLayout(innerWidth < TWO_PANE_MIN_WIDTH ? 'closed' : 'split');
addEventListener('resize', () => setLayout(layout));
host.bus.on('editor:request-full-width', () => setLayout('full'));
// In a window too narrow for two panes, "split" goes back to the preview.
host.bus.on('editor:request-split', () => setLayout(innerWidth < TWO_PANE_MIN_WIDTH ? 'closed' : 'split'));

const toggleEditor = (): void => setLayout(layout === 'closed' ? 'split' : 'closed');
editButton.addEventListener('click', toggleEditor);
/** A press on the window's own button, so what it answers shows beside it. */
const press = (button: HTMLElement | null): void => {
  button?.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
  button?.click();
};
const KEYS: Record<string, () => void> = {
  e: toggleEditor,
  ',': () => press(document.getElementById('moss-settings-button')),
  // Every edit is already saved; left alone, the browser offers to save the web page.
  s: () => {},
};
const shortcuts = (event: KeyboardEvent): void => {
  if (!(event.metaKey || event.ctrlKey) || event.shiftKey || event.altKey) return;
  const act = KEYS[event.key.toLowerCase()];
  if (!act) return;
  event.preventDefault();
  act();
};
document.addEventListener('keydown', shortcuts);
for (const frame of [editorFrame, previewFrame]) frame.addEventListener('load', () => frame.contentDocument?.addEventListener('keydown', shortcuts));

// ── The preview ──────────────────────────────────────────────────────────────

// The app's preview server puts a bridge script into each page, which tells the shell where it is. A page built
// here carries none, and being on this origin it needs none.
previewFrame.removeAttribute('src');
const navigation = new NavigationManager(previewFrame);

// Fit the real phone viewport between the editor, titlebar and rail, without reflowing the site.
const container = previewFrame.parentElement!;
const track = document.getElementById('moss-fake-scrollbar')!;
new PreviewScrollbar({
  iframe: previewFrame, track, thumb: document.getElementById('moss-fake-scrollbar-thumb')!,
  titlebar: document.getElementById('moss-titlebar'), previewContainer: container,
});
const phoneSize = new ResizeObserver(() => {
  if (!container.classList.contains('mobile-mode')) return;
  const inset = editorFrame.offsetWidth;
  const title = document.querySelector<HTMLElement>('.moss-titlebar')!.offsetHeight;
  const width = container.clientWidth - inset - 32;
  const height = container.clientHeight - title - 16;
  const zoom = Math.min(1, width / previewFrame.offsetWidth, height / previewFrame.offsetHeight);
  container.style.setProperty('--phone-scale', String(Math.max(0, zoom)));
});
for (const box of [previewFrame, container, editorFrame]) phoneSize.observe(box);

previewFrame.addEventListener('load', () => {
  const page = previewFrame.contentWindow!;
  if (page.location.protocol === 'about:') return;
  const tell = (data: object): void => {
    dispatchEvent(new MessageEvent('message', { data, origin: location.origin, source: page }));
  };
  const root = page.document.documentElement;
  const style = page.document.createElement('style');
  style.textContent = '@media (forced-colors: none) { html { scrollbar-width: none; scrollbar-gutter: auto } html::-webkit-scrollbar { display: none } }';
  page.document.head.append(style);
  const report = () => tell({ type: 'moss-iframe-scroll', scrollTop: page.scrollY,
    scrollHeight: root.scrollHeight, clientHeight: page.innerHeight });
  page.addEventListener('scroll', report);
  page.addEventListener('resize', report);
  const size = new ResizeObserver(report);
  size.observe(page.document.body);
  page.addEventListener('pagehide', () => size.disconnect());
  page.addEventListener('pageshow', event => { if (event.persisted) size.observe(page.document.body); });
  const navigated = (navType?: string): void => tell({ type: 'moss-navigation', url: page.location.href, title: page.document.title, navType });
  const [entry] = page.performance.getEntriesByType('navigation') as PerformanceNavigationTiming[];
  page.addEventListener('hashchange', () => navigated());
  // Refused, back and forward load the page from the window's own history, as in the app for a page with no bridge:
  // after a reload, WebKit's own history of this frame goes back to a blank page.
  page.addEventListener('message', ({ data, source }) => {
    if (source === window && data?.type === 'moss-iframe-scroll-to') page.scrollTo(0, data.scrollTop);
    if (data?.type === 'moss-rpc-call') tell({ type: 'moss-rpc-result', id: data.id, error: 'no bridge in this page' });
  });
  // The site's own light and dark button is the window's too.
  page.document.documentElement.addEventListener('moss-theme-change', (event) => {
    const theme = (event as CustomEvent<{ theme?: Theme }>).detail?.theme;
    if (theme) setThemeOverride(theme);
  });
  syncTheme();
  // A preview can render before its site script loads, or with inline handlers blocked.
  const button = page.document.querySelector<HTMLButtonElement>('.nav-theme-btn');
  if (button && (!button.onclick || !('toggleTheme' in page)) && !root.hasAttribute('data-moss-color-scheme')) {
    button.onclick = () => setThemeOverride(isDarkTheme() ? 'light' : 'dark');
  }
  navigated(entry?.type);
});
function syncTheme(): void {
  const theme = isDarkTheme() ? 'dark' : 'light';
  const page = previewFrame.contentDocument?.documentElement;
  const editor = editorFrame.contentDocument?.documentElement;
  if (page) page.dataset.theme = theme;
  if (editor) editor.dataset.theme = editor.dataset.chromeTheme = theme;
}
editorFrame.addEventListener('load', syncTheme);
new MutationObserver(syncTheme).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });

// ── What the page has to say ─────────────────────────────────────────────────

const waiting = document.getElementById('moss-preview-overlay')!;
// The frame is loaded by the page, after its service worker is up.
const openExternal = (url: string): void => {
  if (/^(https?|mailto):/i.test(url)) window.open(url, '_blank', 'noopener');
};
answer('open_external', ({ url }) => openExternal(url as string));

// As long as the app waits for one page before it offers Try again.
const STALLED_MS = 20_000;
let retry: (() => void) | undefined;
let stall: ReturnType<typeof setTimeout> | undefined;
const slot = new OverlaySlot();
const screen = new FullWindowScreen({ retryPage: () => retry?.(), retryOpen: () => retry?.() });

/** One of the app's screens over the preview, on its blueprint grid, or null once there is a page to show. */
function wait(content: ScreenContent | null, { done, again }: { done?: number; again?: () => void } = {}): void {
  clearTimeout(stall);
  retry = again;
  if (!content) {
    screen.drop();
    slot.clear(waiting);
    return;
  }
  screen.show(slot.raise(waiting), content);
  // In the app these screens can own the window; here the editor beside them is already in use.
  for (const el of [waiting, document.body]) el.classList.remove('home-gate-active');
  if (done !== undefined) waiting.querySelector<HTMLElement>('.moss-waiting-screen__meter-fill')!.style.width = `${done * 100}%`;
  if (content.kind === 'page-pending' && !content.stalled) stall = setTimeout(() => wait({ ...content, stalled: true }, { again }), STALLED_MS);
}

// Toasts draw into this box and are dropped without it.
const toasts = document.createElement('div');
toasts.id = 'moss-toast-container';
document.body.append(toasts);

/** A toast that stays until the reader closes it or it is taken away with null. Each `about` has its own. */
function notice(about: string, text: string | null): void {
  const id = `docs-window-${about}`;
  if (text) showToast({ what: text, severity: 'NeedsAction' }, { id, persistent: true });
  else removeToastById(id);
}

wait({ kind: 'starting' });
Object.assign(window, { __docsWindow: { editorFrame, previewFrame, setLayout, renamePage: navigation.renamePage.bind(navigation), bus: host.bus, wait, notice, confirm: mossConfirm, openExternal } });
document.documentElement.dataset.ready = '1';
