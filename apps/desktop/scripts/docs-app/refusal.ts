// The note a docs surface shows when the reader presses something only the app can do. It sits
// beside the pressed control, in whichever frame that control is, says what the press needs in the
// reader's language, and stays until the reader's next input.
import { onRefusal } from '../../tests/render-gates/app/harness/tauri-stub/core';
import { REFUSAL_KINDS, type RefusalKind } from '../../../../packages/moss-ui/src/demo/refuse';
import { mountOverlay, OVERLAY_SIDES, placeOverlay } from '@symbiosis-lab/moss-ui/ui/shared/overlay-layer';
import { string } from '../../../../site/home/ui/demo/strings.js';

const KEY: Record<RefusalKind, string> = {
  'in-app': 'onlyInApp',
  publish: 'refusedPublish',
  send: 'refusedSend',
  'sign-in': 'refusedSignIn',
  dialog: 'refusedDialog',
  'open-external': 'refusedOpenExternal',
};

const isKind = (kind: unknown): kind is RefusalKind => typeof kind === 'string' && (REFUSAL_KINDS as readonly string[]).includes(kind);

/** A refusal posted by a surface in a frame: `{ mossRefusal: { cmd, kind } }`. Anything else is null. */
function postedKind(data: unknown): RefusalKind | null {
  const posted = typeof data === 'object' && data !== null && 'mossRefusal' in data ? data.mossRefusal : null;
  const kind = typeof posted === 'object' && posted !== null && 'kind' in posted ? posted.kind : null;
  return isKind(kind) ? kind : null;
}

/** The control's box in this document's coordinates, adding each pane between it and this document. */
function boxHere(control: Element): DOMRect {
  const box = control.getBoundingClientRect();
  let x = box.left;
  let y = box.top;
  for (let doc = control.ownerDocument; doc !== document; ) {
    const frame = doc.defaultView?.frameElement;
    if (!frame) break;
    doc = frame.ownerDocument;
    const outer = frame.getBoundingClientRect();
    x += outer.left;
    y += outer.top;
  }
  return new DOMRect(x, y, box.width, box.height);
}

/** A menu closes as its row is pressed, so the row's place is kept. Anything else that has gone has no place for a note. */
const IN_MENU = '[role="menu"], [role="listbox"], .ctx-menu, .cm-slash-menu';

const controlOf = (pressed: Element): Element =>
  pressed.closest('button, a, input, select, label, [role="button"], [role="menuitem"], [role="tab"]') ?? pressed;

/** A note on show, until its caller takes it away. */
export interface Note { remove(): void }

/** Shows the note for `kind` beside `pressed`'s control and returns it, for the caller to end on the next input.
 *  `at` is where a menu's row was when pressed, for the row has gone since. */
export function showRefusal(kind: RefusalKind, pressed: Element, lang: string, at?: DOMRect): Note {
  const note = document.createElement('div');
  note.className = 'docs-window-refusal';
  note.setAttribute('role', 'status');
  note.tabIndex = -1;
  note.dataset.kind = kind;
  note.textContent = string(lang, KEY[kind]);
  if (parent !== window && new URLSearchParams(location.search).has('sample')) {
    const link = document.createElement('a');
    link.href = (lang === 'en' ? '/' : '/' + lang + '/') + '#downloads';
    link.target = '_blank';
    link.rel = 'noopener';
    link.style.color = 'inherit';
    link.textContent = lang === 'zh-hant' ? '下載桌面版' : lang === 'zh-hans' ? '下载桌面版' : 'Download for desktop';
    note.append(' · ', link);
  }
  mountOverlay(note);
  const control = controlOf(pressed);
  const box = at && !pressed.isConnected ? at : boxHere(control);
  // On the side the control's own tip takes, which leaves the controls next to it clear.
  const side = control.hasAttribute('data-tooltip')
    ? OVERLAY_SIDES.find((s) => s === control.getAttribute('data-tooltip-position')) ?? 'left'
    : 'bottom';
  const placed = placeOverlay(note, () => box, side, { gap: 6 });
  return {
    remove() {
      placed.stop();
      note.remove();
    },
  };
}

/** Shows each refusal, this page's own or one a pane posts, beside the control last pressed, and
 *  ends it on the next press or key. Returns `watch`, for each pane document to add once loaded. */
export function noteRefusals(lang: string): (doc: Document | null) => void {
  let pressed: Element | null = null;
  let at: DOMRect | undefined;
  let note: Note | null = null;
  const panes = new Set<MessageEventSource>();
  const watch = (doc: Document | null): void => {
    if (doc && doc !== document && doc.defaultView) panes.add(doc.defaultView);
    const input = (event: Event): void => {
      if ((event.target as Element).closest('.docs-window-refusal')) return;
      note?.remove();
      note = null;
      pressed = event.target as Element;
      at = pressed.closest(IN_MENU) ? boxHere(controlOf(pressed)) : undefined;
    };
    doc?.addEventListener('pointerdown', input, { capture: true });
    doc?.addEventListener('keydown', input, { capture: true });
    // Files can arrive without a button press. Keep binary data out of the browser editor.
    const files = (event: DragEvent | ClipboardEvent) => {
      const data = 'clipboardData' in event ? event.clipboardData : event.dataTransfer;
      if (!data?.types.includes('Files') || !(event.target as Element).closest('.cm-content')) return;
      event.preventDefault();
      if (event.type === 'dragover') return;
      event.stopPropagation();
      input(event);
      show('dialog');
    };
    doc?.addEventListener('dragover', files, true);
    doc?.addEventListener('drop', files, true);
    doc?.addEventListener('paste', files, true);
  };
  const show = (kind: RefusalKind): void => {
    if (!pressed || !(pressed.isConnected || at)) return;
    note?.remove();
    note = showRefusal(kind, pressed, lang, at);
    // A press earns one note, so a background command refused later (a poll, a pane's startup
    // call) never lands beside a control that did not cause it.
    pressed = null;
  };
  watch(document);
  onRefusal((r) => show(r.kind));
  addEventListener('message', (event) => {
    const fromPane = event.origin === location.origin && event.source !== null && panes.has(event.source);
    const kind = fromPane ? postedKind(event.data) : null;
    if (kind) show(kind);
  });
  return watch;
}
