// Hold Cmd (Ctrl on Windows and Linux) over an embed's link text or tile to peek at its popover. Resting on either without
// the key shows a hint that names the gesture. The peek takes no focus and stays while the pointer is on the embed's line or on the
// popover, key held or not; it closes once the pointer has left both and a short grace has passed, so a pointer crossing from the line
// to the popover keeps it. Leaving the page, or the window losing focus, counts as leaving.

import { EditorView, ViewPlugin } from '@codemirror/view';
import { t } from '../../../../i18n/index';
import { hideTooltipOn, showTooltipOn } from '../../../../components/tooltip';
import { isMacPlatform, kbdLabel } from '../../../../utils/kbd-label';
import { openEmbedPopover } from './embed-popover';
import { pictureAt } from './picture-body';
import { closePopover, popoverDom, popoverState } from './popover-shell';

/** How long a pointer may be over neither the line nor the popover before the peek closes. */
export const PEEK_GRACE_MS = 250;
/** How long the pointer rests on the link text or tile before the hint names the key. */
export const HINT_REST_MS = 600;

/** The embed under the pointer, and whether the pointer is on what opens it. */
interface Over { from: number; opener: Element | null }

class Peek {
  private over: Over | null = null;
  private inPopover = false;
  private modHeld = false;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private hintTimer: ReturnType<typeof setTimeout> | null = null;
  private hinted: Element | null = null;
  private readonly doc: Document;

  constructor(private view: EditorView) {
    this.doc = view.dom.ownerDocument;
    this.doc.addEventListener('pointermove', this.onMove);
    this.doc.addEventListener('keydown', this.onKey);
    this.doc.addEventListener('keyup', this.onKey);
    this.doc.addEventListener('pointerout', this.onOut);
    this.doc.defaultView?.addEventListener('blur', this.onLeave);
  }

  /** The platform's peek key, held alone: Command on a Mac, Ctrl elsewhere. */
  private held(e: MouseEvent | KeyboardEvent): boolean {
    return isMacPlatform() ? e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey : e.ctrlKey && !e.metaKey && !e.shiftKey && !e.altKey;
  }

  /** The embed, or a fence's picture attribute, whose line the pointer is on, and the element that opens its peek when the pointer is on its link text or tile (null on the rest of the line). */
  private embedUnder(e: PointerEvent): Over | null {
    const el = e.target as Element | null;
    if (!el || !this.view.contentDOM.contains(el)) return null;
    const tile = el.closest('.cm-tile');
    const row = el.closest('.cm-lp-image-row');
    const anchor = tile ?? row;
    const near = anchor ? this.view.posAtDOM(anchor) : this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    const embed = near === null ? null : pictureAt(this.view.state, near);
    if (!embed) return null;
    const text = this.view.posAtCoords({ x: e.clientX, y: e.clientY });
    const onText = text !== null && text >= embed.from && text <= embed.to;
    return { from: embed.from, opener: anchor ?? (onText ? el : null) };
  }

  private onMove = (e: PointerEvent): void => {
    if (e.pointerType === 'touch' || e.buttons) return;
    const dom = popoverDom(this.view);
    this.inPopover = !!dom && dom.contains(e.target as Node);
    this.over = this.inPopover ? this.over : this.embedUnder(e);
    this.modHeld = this.held(e);
    this.sync();
    this.hint();
  };

  private onKey = (e: KeyboardEvent): void => {
    // A key pressed with the modifier down is a chord (copy, a screenshot), not a hold.
    this.modHeld = ['Meta', 'Control', 'Shift', 'Alt'].includes(e.key) && this.held(e);
    this.sync();
    if (this.modHeld) this.unhint();
  };

  private onOut = (e: PointerEvent): void => { if (!e.relatedTarget) this.onLeave(); };

  private onLeave = (): void => {
    this.over = null;
    this.inPopover = false;
    this.modHeld = false;
    this.unhint();
    this.sync();
  };

  private sync(immediate = false): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const shown = popoverState(this.view);
    if (shown?.mode === 'pinned') return;
    if (this.modHeld && this.over?.opener && !this.inPopover) {
      if (!shown || shown.from !== this.over.from) openEmbedPopover(this.view, this.over.from, 'peek');
      return;
    }
    if (!shown) return;
    if (this.inPopover || this.over?.from === shown.from) return;
    if (immediate) closePopover(this.view);
    else this.timer = setTimeout(() => this.sync(true), PEEK_GRACE_MS);
  }

  /** After a rest on the opener with the key up and nothing open, name the key; gone with the pointer or the peek. */
  private hint(): void {
    const opener = this.modHeld || popoverState(this.view) ? null : this.over?.opener ?? null;
    if (opener === this.hinted && !this.hintTimer) return;
    this.unhint();
    if (!opener) return;
    this.hintTimer = setTimeout(() => {
      this.hintTimer = null;
      this.hinted = opener;
      showTooltipOn(opener, t('popover.peek_hint', { key: kbdLabel('Mod-') }));
    }, HINT_REST_MS);
  }

  private unhint(): void {
    if (this.hintTimer) clearTimeout(this.hintTimer);
    this.hintTimer = null;
    if (this.hinted) hideTooltipOn(this.hinted);
    this.hinted = null;
  }

  destroy(): void {
    if (this.timer) clearTimeout(this.timer);
    this.unhint();
    this.doc.removeEventListener('pointermove', this.onMove);
    this.doc.removeEventListener('keydown', this.onKey);
    this.doc.removeEventListener('keyup', this.onKey);
    this.doc.removeEventListener('pointerout', this.onOut);
    this.doc.defaultView?.removeEventListener('blur', this.onLeave);
  }
}

export const embedPeekExtension = ViewPlugin.fromClass(Peek);
