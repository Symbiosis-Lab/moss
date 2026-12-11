// The note a docs surface shows when the reader presses something only the app can do. It sits
// beside the pressed control, in whichever frame that control is, says what the press needs in the
// reader's language, and stays until the reader's next input.
import { onRefusal, REFUSAL_KINDS, type RefusalKind } from '../../tests/render-gates/app/harness/tauri-stub/core';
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

/** Shows the note for `kind` beside `pressed`'s control and returns it, for the caller to end on the next input. */
export function showRefusal(kind: RefusalKind, pressed: Element, lang: string): HTMLElement {
  const control = pressed.closest('button, a, input, select, label, [role="button"], [role="menuitem"], [role="tab"]') ?? pressed;
  const note = document.createElement('div');
  note.className = 'docs-window-refusal';
  note.setAttribute('role', 'status');
  note.tabIndex = -1;
  note.dataset.kind = kind;
  note.textContent = string(lang, KEY[kind]);
  document.body.append(note);
  const box = boxHere(control);
  const left = Math.min(Math.max(8, box.left + box.width / 2 - note.offsetWidth / 2), innerWidth - note.offsetWidth - 8);
  note.style.left = `${left}px`;
  const below = box.bottom + 6;
  note.style.top = `${below + note.offsetHeight <= innerHeight ? below : box.top - 6 - note.offsetHeight}px`;
  return note;
}

/** Shows each refusal, this page's own or one a pane posts, beside the control last pressed, and
 *  ends it on the next press or key. Returns `watch`, for each pane document to add once loaded. */
export function noteRefusals(lang: string): (doc: Document | null) => void {
  let pressed: Element | null = null;
  let note: HTMLElement | null = null;
  const panes = new Set<MessageEventSource>();
  const watch = (doc: Document | null): void => {
    if (doc && doc !== document && doc.defaultView) panes.add(doc.defaultView);
    const input = (event: Event): void => {
      note?.remove();
      note = null;
      pressed = event.target as Element;
    };
    doc?.addEventListener('pointerdown', input, { capture: true });
    doc?.addEventListener('keydown', input, { capture: true });
  };
  const show = (kind: RefusalKind): void => {
    if (!pressed?.isConnected) return;
    note?.remove();
    note = showRefusal(kind, pressed, lang);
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
