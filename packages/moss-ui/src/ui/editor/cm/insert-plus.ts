// The `+` in the margin of an empty line: the visible door to the insert menu
// (cm-slash-menu.ts). It sits in the column of the hung `#` and `:::`, found by
// cm-hangs.ts. At rest it shows on the caret's empty line; hovering any empty
// line reveals it (CSS). Pressing it types the provisional `/` the menu filters on.
// The widget holds no text node: the glyph is an SVG, so the line's text, a
// copy and a screen reader never meet a `+`.

import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { RangeSetBuilder, type EditorState, type Extension } from '@codemirror/state';
import { emptyLinesIn } from '../cm-hangs';
import { openSlashMenu, removeTriggerAndClose, slashMenuField } from '../cm-slash-menu';
import { t } from '../../i18n/index';
import { kbdLabel, INSERT_KEY } from '../../utils/kbd-label';

const SVG_NS = 'http://www.w3.org/2000/svg';

function plusGlyph(): SVGElement {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '2');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(SVG_NS, 'path');
  path.setAttribute('d', 'M12 5v14M5 12h14');
  svg.appendChild(path);
  return svg;
}

class PlusWidget extends WidgetType {
  constructor(private caret: boolean, private open: boolean) { super(); }
  eq(other: PlusWidget): boolean { return other.caret === this.caret && other.open === this.open; }
  ignoreEvent(): boolean { return true; }
  toDOM(view: EditorView): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-plus' + (this.caret ? ' cm-plus--caret' : '') + (this.open ? ' cm-plus--open' : '');
    el.append(plusGlyph());
    el.setAttribute('role', 'button');
    el.setAttribute('aria-label', t('insert.title'));
    el.dataset.tooltip = t('insert.title');
    el.dataset.tooltipKbd = kbdLabel(INSERT_KEY);
    const release = () => el.classList.remove('cm-plus--pressed');
    el.addEventListener('pointerdown', () => el.classList.add('cm-plus--pressed'));
    for (const ev of ['pointerup', 'pointerleave', 'pointercancel']) el.addEventListener(ev, release);
    el.addEventListener('mousedown', (e) => {
      e.preventDefault();
      const line = view.state.doc.lineAt(view.posAtDOM(el));
      if (this.open) removeTriggerAndClose(view);
      else openSlashMenu(view, line.to);
    });
    return el;
  }
}

const LINE = Decoration.line({ class: 'cm-hung' });

/** The line the menu is open on, whose only text is its `/query` trigger: it still counts as the empty line it was. */
function menuLine(state: EditorState): number | null {
  const menu = state.field(slashMenuField, false);
  if (!menu?.active) return null;
  const line = state.doc.lineAt(menu.triggerFrom);
  return line.text.trim() === '/' + menu.query ? line.from : null;
}

function plusDecorations(view: EditorView): DecorationSet {
  const { state } = view;
  const caretLine = state.doc.lineAt(state.selection.main.head).from;
  const open = menuLine(state);
  const starts = new Set<number>();
  const { from: vFrom, to: vTo } = view.viewport;
  for (const from of emptyLinesIn(state, state.doc.lineAt(vFrom).from, state.doc.lineAt(vTo).to)) starts.add(from);
  if (open !== null && open >= vFrom && open <= vTo) starts.add(open);
  const builder = new RangeSetBuilder<Decoration>();
  for (const from of [...starts].sort((a, b) => a - b)) {
    builder.add(from, from, LINE);
    const isCaret = from === caretLine && state.selection.main.empty;
    builder.add(from, from, Decoration.widget({ widget: new PlusWidget(isCaret, from === open), side: -1 }));
  }
  return builder.finish();
}

/** Typing hides every `+` (CSS, on `.cm-typing`); a pause or the pointer moving brings them back. */
const TYPING_PAUSE_MS = 700;
const typingFade = ViewPlugin.fromClass(class {
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly back = () => { clearTimeout(this.timer); this.view.dom.classList.remove('cm-typing'); };
  constructor(private view: EditorView) { window.addEventListener('pointermove', this.back); }
  update(u: ViewUpdate) {
    if (!u.docChanged || !u.transactions.some((tr) => tr.isUserEvent('input.type'))) return;
    this.view.dom.classList.add('cm-typing');
    clearTimeout(this.timer);
    this.timer = setTimeout(this.back, TYPING_PAUSE_MS);
  }
  destroy() { clearTimeout(this.timer); window.removeEventListener('pointermove', this.back); }
});

export function insertPlusExtension(): Extension {
  return [typingFade, ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) { this.decorations = plusDecorations(view); }
      update(u: ViewUpdate) {
        if (u.docChanged || u.selectionSet || u.viewportChanged || u.startState.field(slashMenuField, false) !== u.state.field(slashMenuField, false)) {
          this.decorations = plusDecorations(u.view);
        }
      }
    },
    { decorations: (v) => v.decorations },
  )];
}
