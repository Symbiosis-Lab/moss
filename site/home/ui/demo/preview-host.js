// The page preview the docs' window demo shows beside the editor (app-preview.html): moss's own
// engine, compiled to WebAssembly, renders the page the editor has open from the demo folder's
// texts, the way the Obsidian plugin's preview does. Theme scripts do not run in the pane.
//
// window.__mossPreview.show({ texts, root, rootName, path }) renders `path`; a link clicked in the
// pane opens its page here, and a link that leaves the folder says where it would go instead.
// paneFor(sourceFile) hands out the pane only while it shows that file, as the app's preview
// drops the editor's scroll for a page it is not showing.
// Reader input in the rendered page is announced as `moss-preview-input` on this window.
import init, { MossSite, siteBundle, siteTextPaths } from '../engine/moss_bindings.js';
import { string } from './strings.js';

const pane = document.querySelector('iframe');
const note = document.querySelector('.note');
const locale = new URLSearchParams(location.search).get('lang') ?? 'en';
document.documentElement.lang = locale;
pane.title = string(locale, 'previewFrame');

let folder = null; // { texts, root, rootName }
let shown = null; // the path in the pane
let css = null;
// The page's own scripts stay off by policy rather than by sandbox: WebKit fires no listener at all,
// even this page's, inside a frame sandboxed without scripts, so link clicks and reader input would go unheard.
const NO_SCRIPTS = `<meta http-equiv="Content-Security-Policy" content="script-src 'none'">`;

/** A page's address on the site: its path, lower-cased, spaces as dashes; a folder's home file
 * stands for its folder. Used only to find which page a clicked link means. */
function addressOf(path, rootName) {
  const parts = path.replace(/\.md$/, '').split('/');
  const home = parts.length === 1 ? parts[0] === rootName : parts.at(-1) === parts.at(-2);
  if (home) parts.pop();
  return parts.join('/').toLowerCase().replaceAll(' ', '-');
}

/** A page's title: the `title` in its front matter, else its first heading, else its file's name. */
function titleOf(path, text) {
  const front = text.match(/^---\n([\s\S]*?)\n---/)?.[1].match(/^title:\s*["']?(.+?)["']?\s*$/m)?.[1];
  return front ?? text.match(/^#\s+(.+)$/m)?.[1]?.trim() ?? path.split('/').at(-1).replace(/\.md$/, '');
}

function pageAt(href) {
  const url = new URL(href, 'https://site.invalid/');
  if (url.origin !== 'https://site.invalid') return null;
  const want = decodeURIComponent(url.pathname).replace(/^\/|\/$/g, '');
  const pages = Object.keys(folder.texts).filter((path) => path.endsWith('.md'));
  return pages.find((path) => addressOf(path, folder.rootName) === want)
    ?? pages.find((path) => path.replace(/\.md$/, '') === want) // a wikilink the pane renders by its path
    ?? null;
}

function say(key) {
  note.textContent = key ? string(locale, key) : '';
  note.hidden = !key;
}

// `toEnd`: show the end of the page, where a playing scene has been writing.
function render(path, toEnd = false) {
  const files = Object.keys(folder.texts);
  const texts = {};
  for (const p of JSON.parse(siteTextPaths(JSON.stringify(files)))) texts[p] = folder.texts[p];
  const { bundle } = JSON.parse(siteBundle(JSON.stringify({
    files, texts, config_toml: null, places_toml: null, plugins: [], theme_style_css: null,
  })));
  const site = new MossSite(JSON.stringify(bundle));
  try {
    site.setTexts(JSON.stringify(folder.texts), folder.rootName);
    css ??= site.stylesheet();
    const { html } = JSON.parse(site.preview(path, folder.texts[path] ?? '', '/'));
    const keep = toEnd ? 1e6 : path === shown ? pane.contentWindow?.scrollY ?? 0 : 0;
    const guarded = html.replace(/<head\b[^>]*>/, (head) => `${head}${NO_SCRIPTS}`);
    // The pane shares the docs page's origin, so a page the policy cannot go into is not shown.
    if (guarded === html) throw new Error(`preview: ${path} has no <head> for its no-scripts policy`);
    shown = path;
    pane.addEventListener('load', () => afterLoad(keep), { once: true });
    pane.srcdoc = guarded.replace('</head>', () => `<style>${css}</style></head>`);
  } finally {
    site.free();
  }
}

function afterLoad(scrollY) {
  const doc = pane.contentDocument;
  doc.documentElement.dataset.theme = document.documentElement.dataset.theme;
  pane.contentWindow.scrollTo(0, scrollY);
  doc.addEventListener('click', onPaneClick);
  for (const type of ['pointerdown', 'keydown', 'wheel']) doc.addEventListener(type, onReaderInput, { capture: true, passive: true });
  document.documentElement.dataset.rendered = String(Number(document.documentElement.dataset.rendered ?? 0) + 1);
  document.documentElement.dataset.path = shown;
  // The window's address pill shows the page's title, as the app's does.
  window.dispatchEvent(new CustomEvent('moss-preview-shown', { detail: titleOf(shown, folder.texts[shown] ?? '') }));
}

/** The page around tells a playing scene to stop: the rendered page is a document of its own. */
function onReaderInput(event) {
  if (event.isTrusted) window.dispatchEvent(new Event('moss-preview-input'));
}

function onPaneClick(event) {
  const link = event.target.closest?.('a[href]');
  if (!link) return;
  event.preventDefault();
  const href = link.getAttribute('href');
  if (href.startsWith('#')) {
    pane.contentDocument.getElementById(decodeURIComponent(href.slice(1)))?.scrollIntoView();
    return;
  }
  const page = pageAt(href);
  say(page ? null : 'previewElsewhere');
  if (page) render(page);
}

window.__mossPreview = {
  show({ texts, root, rootName, path, toEnd }) {
    folder = { texts, root, rootName };
    say(null);
    render(path, toEnd);
  },
  setTheme(theme) {
    document.documentElement.dataset.theme = theme;
    if (pane.contentDocument?.documentElement) pane.contentDocument.documentElement.dataset.theme = theme;
  },
  paneFor(sourceFile) {
    return folder && shown && sourceFile === `${folder.root}/${shown}` ? pane.contentWindow : null;
  },
};

await init({ module_or_path: new URL('../engine/moss_bindings_bg.wasm', import.meta.url) });
document.documentElement.dataset.ready = '1';
