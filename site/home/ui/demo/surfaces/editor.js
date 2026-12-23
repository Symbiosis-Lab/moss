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

/** The first word of the page's text, as a Range: the text has no element per word. */
function firstWord(doc) {
  const walker = doc.createTreeWalker(doc.querySelector('.cm-content') ?? doc.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const word = /[\p{L}\p{N}]+/u.exec(node.data);
    if (!word) continue;
    const range = doc.createRange();
    range.setStart(node, word.index);
    range.setEnd(node, word.index + word[0].length);
    return range;
  }
  return null;
}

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

const TARGETS = {
  // The root breadcrumb segment ("Click the site root in the breadcrumb to expand the file tree"
  // — Meet the editor, "Find and create pages"). `[data-path=""]` is the project root's own path,
  // present at boot alongside the folder and leaf segments already on the frozen anchor's spine
  // (the open file sits one level inside a folder, so the spine is root → folder →
  // leaf). Clicking it mounts the root's own non-spine children into `.nav-body` — for this
  // fixture, only its home file (verified interactively; the spine's own folder segment is not
  // duplicated as a row here).
  'tree.breadcrumb': (doc) => doc.querySelector('.seg.bc[data-path=""]'),

  // The first markdown row mounted into the tree body, whatever it is — used both to "click a page
  // to open it" once the root is expanded (Meet the editor, "Find and create pages") and, after a
  // right-click elsewhere reveals sibling rows, generically as "a page". `[data-path$=".md"]`
  // is locale-independent (the extension, not the filename, is what marks a row as a page) and
  // never matches the currently open file or an on-spine folder — both are excluded from `.nav-body`
  // by the frozen anchor (verified interactively).
  'tree.pageRow': (doc) => doc.querySelector('.nav-body [data-path$=".md"]'),

  // The titlebar's ➕: creates a page in the currently browsed
  // folder immediately and opens it, caret on the placeholder heading — no tree expansion needed
  // first (verified interactively; its target is the create-flow's own anchor, not a tree
  // selection).
  'create.newPageButton': (doc) => doc.querySelector('#editor-create-btn'),
  // The ▾ beside it: opens the "New Page options" menu (New
  // Page, New Folder, one row per saved template, Manage Templates… once any exist).
  'create.caret': (doc) => doc.querySelector('#editor-create-caret'),
  // The caret menu's own "New Folder" row (`id: "new-folder"` in the menu's own item list, so
  // `data-action="new-folder"` — same ctx-menu.ts convention as every other row below).
  'create.newFolderAction': (doc) => doc.querySelector('.ctx-menu [data-action="new-folder"]'),
  // The inline rename/create `<input>` a plain "New Page"/"New Folder" context-menu action opens
  // in the tree — REPLACES the placeholder row rather than
  // sitting beside it, so this is the only element to find once it appears.
  'tree.renameInput': (doc) => doc.querySelector('input.moss-tree-rename-input'),

  // Every ctx-menu row now carries `data-action`, the row's own i18n key rendered as a DOM
  // attribute — stable across locales, unlike matching a row's translated text or
  // its position among sibling rows.
  'templates.saveAsTemplateAction': (doc) => doc.querySelector('.ctx-menu [data-action="save-as-template"]'),
  // The name prompt save-as-template opens: a real `<input>`,
  // reused below as the template's own rename/delete prompts would use the same class — only one
  // `.input-popover` is ever open at a time, so the generic selector is unambiguous.
  'templates.nameInput': (doc) => doc.querySelector('.input-popover .pop-input'),
  // A saved template's row in the caret menu: `id` is
  // `template:<id>`, matched by prefix rather than hardcoding the id template storage assigns.
  'templates.fromTemplateRow': (doc) => doc.querySelector('.ctx-menu [data-action^="template:"]'),

  // "Click **+** to add a property" (Meet the editor, "Set page properties"). The add-property
  // menu's search box also matches a field's untranslated key, so typing the key reaches a field in
  // every locale.
  'properties.add': (doc) => doc.querySelector('.chip-unified-btn'),
  'properties.search': (doc) => doc.querySelector('.omenu-search'),

  // An on/off field is its own switch. A new one shows "—"; one click sets it off, the next on.
  'properties.nav': (doc) => doc.querySelector('.chip[data-key="nav"]'),
  'properties.date': (doc) => doc.querySelector('.chip[data-key="date"]'),
  'properties.dateInput': (doc) => doc.querySelector('.pop-input[type="date"]'),
  // The one red row of a chip's right-click menu.
  'properties.removeField': (doc) => doc.querySelector('.ctx-menu .danger'),

  // The + of the empty line the caret is in.
  'insert.plus': (doc) => doc.querySelector('.cm-plus'),
  'insert.callout': (doc) => doc.querySelector('.cm-slash-menu [data-name="callout"]'),
  // The `[[` completion's "Create page" row. The completion appends its Create rows last, page then
  // folder, so it is the next-to-last row in every locale.
  'completion.createPage': (doc) => doc.querySelector('.cm-tooltip-autocomplete li:nth-last-child(2)'),
  'text.word': firstWord,
  'text.end': textEnd,
  'format.bold': (doc) => doc.querySelector('.insert-bar.visible [data-fmt="bold"]'),

  // The folder at the end of the path, where New Folder leaves the reader. It is closed, which
  // tells it from the folder it was made in, the end of the path until the tree redraws.
  'tree.openFolder': (doc) => doc.querySelector('.seg.bc-current[aria-expanded="false"]:not(:has(input))'),
  'tree.createHomeFile': (doc) => doc.querySelector('.ctx-menu [data-action="create-home-file"]'),

  // The current file's breadcrumb segment — right-clicking it reaches the same file context menu
  // as right-clicking its row (verified interactively: both list `save-as-template` and
  // `versions`), so it is the shortest path to either and needs no tree expansion first. The only
  // `.seg` carrying both `leaf` and `bc`, always present at boot.
  'versions.currentFile': (doc) => doc.querySelector('.seg.leaf.bc'),
  // The "Versions…" row of the context menu `versions.currentFile` opens, by `data-action` rather
  // than by counting from the end of a fixed-looking row order.
  'versions.open': (doc) => doc.querySelector('.ctx-menu [data-action="versions"]'),
  // The ✚ toggle that reveals the save-a-version field.
  'versions.saveToggle': (doc) => doc.querySelector('.moss-versions__save-toggle'),
  // The confirm button. The name field beside it is optional (a placeholder, not a required
  // value), so the versions scene never types into it before confirming.
  'versions.saveConfirm': (doc) => doc.querySelector('.moss-versions__save-confirm'),
  // The version just saved, prepended to the top of the list.
  'versions.firstRow': (doc) => doc.querySelector('.moss-versions__row:first-child'),
  // Restores the open version. For page scope this needs no confirm modal, and it exits Versions
  // mode on its own once it finishes — no further step is needed to leave it.
  'versions.restore': (doc) => doc.querySelector('.moss-versions__restore'),

  // The comment count under the home page, which opens its comments; then the Spam of the last
  // one, the sample's spam.
  'comments.toggle': (doc) => doc.querySelector('.pc-bar:not([hidden]) .pc-toggle'),
  'comments.spam': (doc) => doc.querySelector('.pc-bar[data-open] .pc-row:last-child:not(.is-hidden) .pc-actions button:last-child'),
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
