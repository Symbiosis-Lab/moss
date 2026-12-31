// The "editor" surface adapter: everything demo-frame.js and driver.js need to know about the
// framed editor document (site/home/ui/app-editor.html) to drive it — its named click/context
// targets, its theme attributes, its ready check, and how to frame it. This is the adapter
// interface every surface implements (docs/reference/docs-demo.md, "Surfaces"):
//
//   findTarget(doc, name) -> Element|null      resolves a named target, or null if not yet rendered
//   setTheme(doc, theme) -> void                applies the page's light/dark theme to the framed document
//   frameUrl(locale) -> string                 the URL that opens the framed document
//   waitForReady(doc) -> Promise<void>         resolves once the framed document is interactive

const EDITOR_URL = new URL('../../app-editor.html', import.meta.url);

// app-editor.html's supported locales — the same three strings.js keys its
// UI strings are localized to.
const LOCALES = new Set(['en', 'zh-hant', 'zh-hans']);

/** The last character of the page's text, as a Range: where a reader clicks to keep writing.
 * The editor draws only the lines near the view, and room can follow the last line, so this scrolls
 * the last character drawn into the view (not to the bottom) and answers once it is there. */
export function textEnd(doc) {
  const range = lastCharacter(doc);
  const scroller = doc.querySelector('.cm-scroller');
  if (!range || !scroller) return range;
  const box = range.getBoundingClientRect();
  const view = scroller.getBoundingClientRect();
  const off = box.bottom > view.bottom ? box.bottom - view.bottom : Math.min(box.top - view.top, 0);
  if (Math.abs(off) < 1) return range;
  const before = scroller.scrollTop;
  scroller.scrollTop += off;
  // A scroller already as far as it goes shows all it can.
  return scroller.scrollTop === before ? range : null;
}

function lastCharacter(doc) {
  const lines = [...doc.querySelectorAll('.cm-content .cm-line')].reverse();
  for (const line of lines) {
    const walker = doc.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    let last = null;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) if (node.data) last = node;
    if (!last) continue;
    const range = doc.createRange();
    range.setStart(last, last.data.length - 1);
    range.setEnd(last, last.data.length);
    return range;
  }
  return null;
}

// The sample projects' name for that older version (packages/moss-ui/src/demo/fixtures.ts).
const OLDER_VERSION_NAMES = ['Before the first verse', '寫第一段之前', '写第一段之前'];

const headingGrips = doc => [...doc.querySelectorAll('.cm-hang[data-indicator="heading"][data-grip]')];

const TARGETS = {
  'heading.last': doc => headingGrips(doc).at(-1),
  'heading.previous': doc => headingGrips(doc).at(-2),
  'insert.page': doc => doc.querySelector('.cm-slash-menu [data-name="page"]'),
  'link.title': doc => doc.querySelector('.cm-content'),
  // The + of the empty line the caret is in.
  'insert.plus': (doc) => doc.querySelector('.cm-plus'),
  'folder.open': doc => doc.querySelector('.seg.bc[data-path=""]'),
  'folder.second': doc => doc.querySelector('.seg:not(.bc)[data-path$=".md"]:not([data-path="index.md"])'),
  // The `[[` completion's "Create page" row. The completion appends its Create rows last, page then
  // folder, so it is the next-to-last row in every locale.
  'completion.createPage': (doc) => doc.querySelector('.cm-tooltip-autocomplete li:nth-last-child(2)'),
  'link.destination': doc => doc.querySelector('.cm-line:last-child .cm-lp-link-dest'),
  'text.end': textEnd,

  // The current file's breadcrumb segment — right-clicking it reaches the same file context menu
  // as right-clicking its row (verified interactively: both list `save-as-template` and
  // `versions`), so it is the shortest path to either and needs no tree expansion first. The only
  // `.seg` carrying both `leaf` and `bc`, always present at boot.
  'versions.currentFile': (doc) => doc.querySelector('.seg.leaf.bc'),
  // The "Versions…" row of the context menu `versions.currentFile` opens, by `data-action` rather
  // than by counting from the end of a fixed-looking row order.
  'versions.open': (doc) => doc.querySelector('.ctx-menu [data-action="versions"]'),
  // The older version the sample page is given, found by its name in each language and never by its
  // place in the list, where the version made when the site was last published comes first.
  'versions.older': (doc) => [...doc.querySelectorAll('.moss-versions__row')].find((row) => OLDER_VERSION_NAMES.some((name) => row.textContent.includes(name))) ?? null,
  // Restores the open version. For page scope this needs no confirm modal, and it exits Versions
  // mode on its own once it finishes — no further step is needed to leave it.
  'versions.restore': (doc) => doc.querySelector('.moss-versions__restore'),
};

/** Resolves a named target against the framed document, or `null` if it is not (yet) present —
 * the timing-tolerant half `driver.js` polls with while it waits for a step's target to render.
 * Still throws for an unknown name: that is a scene-authoring bug, not a timing issue. */
export function findTarget(doc, name) {
  const find = TARGETS[name];
  if (!find) throw new Error(`Unknown click target: "${name}"`);
  return find(doc) ?? null;
}

/** Every target name this surface's scenes may use — the set check-demo-scenes.mjs (docs/reference/docs-demo.md,
 *  "Static check") validates a scene's step targets against, without loading a browser. */
export const TARGET_NAMES = new Set(Object.keys(TARGETS));

// The framed document's own dark/light switch (see its `[data-theme]` and
// `[data-chrome-theme]` CSS blocks): `data-theme` covers the app surface, `data-chrome-theme`
// the window-chrome tokens layered on top. Both take the same value — the demo never mixes
// them — which is why demo-frame.js hands this one theme string rather than two.
export function setTheme(doc, theme) {
  doc.documentElement.dataset.theme = theme;
  doc.documentElement.dataset.chromeTheme = theme;
}

/** The URL that opens the framed document in the page's locale, which also picks its project
 * (packages/moss-ui/src/demo/host.ts). */
export function frameUrl(locale) {
  const url = new URL(EDITOR_URL);
  if (LOCALES.has(locale)) url.searchParams.set('lang', locale);
  return url.href;
}

const READY_TIMEOUT_MS = 10000;

/** Resolves once the framed document marks itself ready. */
export function waitForReady(doc) {
  if (doc.documentElement.dataset.ready === '1') return Promise.resolve();
  return new Promise((resolve, reject) => {
    const observer = new MutationObserver(check);
    const timer = setTimeout(() => {
      cleanup();
      reject(new Error('Editor did not become ready in time'));
    }, READY_TIMEOUT_MS);
    function check() {
      if (doc.documentElement.dataset.ready === '1') {
        cleanup();
        resolve();
      }
    }
    function cleanup() {
      observer.disconnect();
      clearTimeout(timer);
    }
    observer.observe(doc.documentElement, { attributes: true, attributeFilter: ['data-ready'] });
    check();
  });
}
