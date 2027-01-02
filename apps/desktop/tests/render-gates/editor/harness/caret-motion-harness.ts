// Mounts the REAL CmEditor (every markdown extension the app ships: styling,
// indicator hangs and atomic ranges, callout, footnotes, block embeds, ...) into the real editor DOM
// nesting, so caret-motion gates measure what the author sees. Also exposes
// `__snap`, the per-keypress probe the gate records after each key.
// As the app's pages do: the desktop's host record before any UI module reads it.
import '../../../../app/platform/desktop-host';
import { EditorView } from '@codemirror/view';
import { syntaxTree } from '@codemirror/language';
import type { DecorationSet } from '@codemirror/view';
import { CmEditor } from "@symbiosis-lab/moss-ui/ui/editor/cm-editor";
import { gotoLine, selectTextNearLine } from "@symbiosis-lab/moss-ui/ui/editor/cm-scroll-sync";
import { selectWholeDocument } from "@symbiosis-lab/moss-ui/ui/editor/cm/select-all";
import { ChipBar } from "@symbiosis-lab/moss-ui/ui/editor/chip-bar";
import { FrontmatterStore } from "@symbiosis-lab/moss-ui/ui/editor/frontmatter-store";

export interface CaretSnap {
  head: number;
  line: number;
  /** view.coordsAtPos(head), the position CM itself reports. */
  coords: { x: number; y: number } | null;
  /** The drawn caret element, if any. */
  caret: null | {
    x: number; y: number; w: number; h: number;
    shown: boolean; // computed display/visibility/opacity
    inScroller: boolean;
    /** x relative to the left edge of the line's text column (negative = in the margin). */
    xInTextColumn: number | null;
  };
  /** head is strictly inside a range hidden by an atomic range or a replace/widget decoration. */
  insideHidden: null | { from: number; to: number; via: 'atomic' | 'replace' };
  scrollTop: number;
}

declare global {
  interface Window {
    /** The open file's path, for a gate that mounts a non-Markdown file. */
    __editorPath?: string;
    __editor: CmEditor;
    __view: EditorView;
    /** `beside` keeps what the page already shows. */
    mountEditor: (doc: string, title?: string, frontmatter?: Record<string, unknown>, beside?: boolean) => void;
    /** The store and what its single writer was last asked to save (only when mounted with front matter). */
    __store?: FrontmatterStore;
    __saved?: Record<string, unknown>;
    /** What the editor does when the menu's Select All signal arrives. */
    __selectWholePage: () => boolean;
    /** Where the shell takes the preview's messages. */
    __gotoLine: typeof gotoLine;
    __selectTextNearLine: typeof selectTextNearLine;
    __snap: () => CaretSnap;
    /** The parser has reached the end of the document (it works in chunks, so lists far down are decorated late). */
    __parsed: () => boolean;
    __locationsRevealed: number;
    /** How many times the editor reported a document change (what auto-save listens to). */
    __changes?: number;
  }
}

window.mountEditor = (doc, title, frontmatter, beside) => {
  const root = '<div class="moss-editor" id="moss-editor-root"><div class="moss-editor-cm" id="cm-host"></div></div>';
  if (beside) document.body.insertAdjacentHTML('beforeend', root);
  else document.body.innerHTML = root;
  // The title is a separate contenteditable above the body, wired the way
  // editor-main.ts wires it: only when asked for, so every other gate keeps
  // the body-only layout.
  let titleEl: HTMLElement | null = null;
  if (title !== undefined) {
    titleEl = document.createElement('h1');
    titleEl.id = 'editor-title';
    titleEl.contentEditable = 'true';
    titleEl.textContent = title;
    document.getElementById('moss-editor-root')!.prepend(titleEl);
  }
  window.__locationsRevealed = 0;
  // Front matter, when the gate has some: the real store and chip bar above the
  // editor, wired to the editor the way editor-main.ts wires them (getFrontmatter
  // reads the store, applyFrontmatter writes through the chip bar).
  let store: FrontmatterStore | null = null;
  let chips: ChipBar | null = null;
  if (frontmatter) {
    const host = document.createElement('div');
    host.id = 'chip-host';
    document.getElementById('moss-editor-root')!.prepend(host);
    store = new FrontmatterStore({ initial: frontmatter, requestSave: async () => { window.__saved = store!.getValues(); } });
    const field = { type: 'string', widget: 'text', priority: 10 };
    chips = new ChipBar({ frontmatter: { fields: { title: field, description: field } } } as never, store);
    chips.render(host);
    window.__store = store;
  }
  const editor = new CmEditor({
    getFrontmatter: () => store?.getValues() ?? {},
    applyFrontmatter: (patch) => {
      if (patch.title !== undefined) chips?.setFieldValue('title', patch.title);
      if (patch.description !== undefined) chips?.setFieldValue('description', patch.description);
      if (patch.inferred !== undefined) chips?.setFieldValue('inferred', patch.inferred ?? undefined);
    },
    onEscapeTop: titleEl
      ? () => {
          titleEl!.focus();
          const range = document.createRange();
          range.selectNodeContents(titleEl!);
          range.collapse(false);
          const sel = document.getSelection()!;
          sel.removeAllRanges();
          sel.addRange(range);
          return true;
        }
      : undefined,
    content: doc,
    container: document.getElementById('cm-host')!,
    onChange: () => { window.__changes = (window.__changes ?? 0) + 1; },
    getFromFile: () => window.__editorPath ?? 'editor-test.md',
    getProjectRoot: () => '/fixture',
    getCurrentArticle: () => ({ title: title ?? 'Current article', path: '花園/觀鳥集/' + 'article'.repeat(20) + '.md', locations: ['台北', '京都'], revealLocations: () => { window.__locationsRevealed++; } }),
  });
  window.__editor = editor;
  window.__view = editor.getView();
};

function hiddenAt(view: EditorView, head: number): CaretSnap['insideHidden'] {
  let hit: CaretSnap['insideHidden'] = null;
  for (const set of view.state.facet(EditorView.atomicRanges)) {
    const ranges = set(view);
    ranges.between(0, view.state.doc.length, (from, to) => {
      if (!hit && from < head && head < to) hit = { from, to, via: 'atomic' };
    });
  }
  if (hit) return hit;
  for (const src of view.state.facet(EditorView.decorations)) {
    const set: DecorationSet = typeof src === 'function' ? src(view) : src;
    set.between(0, view.state.doc.length, (from, to, deco) => {
      if (!hit && (deco.spec as { widget?: unknown }).widget && from < head && head < to) {
        hit = { from, to, via: 'replace' };
      }
    });
  }
  return hit;
}

window.__selectWholePage = () => selectWholeDocument(window.__editor);
window.__gotoLine = gotoLine;
window.__selectTextNearLine = selectTextNearLine;
window.__parsed = () => syntaxTree(window.__view.state).length === window.__view.state.doc.length;

window.__snap = (): CaretSnap => {
  const view = window.__view;
  // Flush the cursor layer synchronously (no rAF round trip per key). CM runs
  // `measure()` itself on every frame but leaves it out of the public typings.
  (view as unknown as { measure(): void }).measure();
  const head = view.state.selection.main.head;
  const c = view.coordsAtPos(head);
  const el = (document.querySelector('.cm-cursor-primary') ?? document.querySelector('.cm-cursor')) as HTMLElement | null;
  let caret: CaretSnap['caret'] = null;
  if (el) {
    const r = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    const sr = view.scrollDOM.getBoundingClientRect();
    const lineEl = view.domAtPos(view.state.doc.lineAt(head).from).node;
    const lineDom = (lineEl.nodeType === 1 ? (lineEl as HTMLElement) : lineEl.parentElement)?.closest('.cm-line') as HTMLElement | null;
    let col: number | null = null;
    if (lineDom) {
      const ls = getComputedStyle(lineDom);
      // The column is the content element's inset, not the line box: a hung list line's box is moved right by its hanging indent.
      col = view.contentDOM.getBoundingClientRect().left + parseFloat(ls.paddingLeft || '0');
    }
    caret = {
      x: r.left, y: r.top, w: r.width, h: r.height,
      shown: s.display !== 'none' && s.visibility !== 'hidden' && Number(s.opacity) > 0,
      inScroller: r.left >= sr.left - 0.5 && r.right <= sr.right + 0.5 && r.top >= sr.top - 0.5 && r.bottom <= sr.bottom + 0.5,
      xInTextColumn: col === null ? null : r.left - col,
    };
  }
  return {
    head,
    line: view.state.doc.lineAt(head).number,
    coords: c ? { x: c.left, y: c.top } : null,
    caret,
    insideHidden: hiddenAt(view, head),
    scrollTop: view.scrollDOM.scrollTop,
  };
};
