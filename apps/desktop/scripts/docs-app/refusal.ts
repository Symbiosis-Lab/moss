// The note a docs surface shows when the reader presses something only the app can do. It sits
// beside the pressed control, in whichever frame that control is, says what the press needs in the
// reader's language, and stays until the reader's next input.
import { REFUSAL_KINDS, type RefusalKind } from '../../tests/render-gates/app/harness/tauri-stub/core';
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
export function postedKind(data: unknown): RefusalKind | null {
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
