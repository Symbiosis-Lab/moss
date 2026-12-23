// The "preview" surface adapter: the page preview (site/home/ui/app-preview.html), moss's engine
// as WebAssembly rendering the page the editor has open. Same interface as surfaces/editor.js,
// plus `show`, which hands the pane the folder's texts and the page to render.

const PREVIEW_URL = new URL('../../app-preview.html', import.meta.url);
const LOCALES = new Set(['en', 'zh-hant', 'zh-hans']);

const TARGETS = {
  // The first link in the page's text: a reader clicking it opens that page in the pane.
  'preview.link': (doc) => doc.querySelector('iframe')?.contentDocument?.querySelector('article a[href]'),
};

export function findTarget(doc, name) {
  const find = TARGETS[name];
  if (!find) throw new Error(`Unknown preview target: "${name}"`);
  return find(doc) ?? null;
}

export const TARGET_NAMES = new Set(Object.keys(TARGETS));

export function setTheme(doc, theme) {
  doc.defaultView.__mossPreview?.setTheme(theme);
}

export function frameUrl(locale) {
  const url = new URL(PREVIEW_URL);
  if (LOCALES.has(locale)) url.searchParams.set('lang', locale);
  return url.href;
}

const READY_TIMEOUT_MS = 15000;

/** Resolves once the engine has loaded. */
export function waitForReady(doc) {
  return new Promise((resolve, reject) => {
    const started = Date.now();
    (function poll() {
      if (doc.documentElement?.dataset.ready === '1') return resolve();
      if (Date.now() - started > READY_TIMEOUT_MS) return reject(new Error('Preview did not become ready in time'));
      setTimeout(poll, 50);
    })();
  });
}

/** Renders `path` from the folder's texts. */
export function show(doc, folder) {
  doc.defaultView.__mossPreview.show(folder);
}
