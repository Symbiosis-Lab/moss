// Cmd-hover on an embed peeks at its popover. The peek takes no focus and stays while the pointer is
// on the embed's line or on the popover, Cmd held or not; it closes once the pointer has left both
// and a short grace has passed, so a pointer crossing from the line to the popover keeps it.

import { EditorView, ViewPlugin } from '@codemirror/view';
import { embedAt } from '../../../cm-block-embeds';
import { openEmbedPopover } from './embed-popover';
import { closePopover, popoverDom, popoverState } from './popover-shell';

/** How long a pointer may be over neither the line nor the popover before the peek closes. */
export const PEEK_GRACE_MS = 250;

class Peek {
  private over: { from: number } | null = null;
  private inPopover = false;
  private modHeld = false;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private readonly doc: Document;

  constructor(private view: EditorView) {
    this.doc = view.dom.ownerDocument;
    this.doc.addEventListener('pointermove', this.onMove);
    this.doc.addEventListener('keydown', this.onKey);
    this.doc.addEventListener('keyup', this.onKey);
    this.doc.documentElement.addEventListener('pointerleave', this.onLeave);
    this.doc.defaultView?.addEventListener('blur', this.onBlur);
  }

  /** The embed under the pointer: its line, its drawn block, or its own text when inline. */
  private embedUnder(e: PointerEvent): { from: number } | null {
    const el = e.target as Element | null;
    if (!el || !this.view.contentDOM.contains(el)) return null;
    const row = el.closest('.cm-lp-image-row');
    const pos = row ? this.view.posAtDOM(row) : this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    const embed = pos === null ? null : embedAt(this.view.state, pos);
    return embed && (embed.inline ? this.pointerOnText(e, embed) : true) ? { from: embed.from } : null;
  }

  /** An inline embed counts only under the pointer's own character, not the rest of its line. */
  private pointerOnText(e: PointerEvent, embed: { from: number; to: number }): boolean {
    const at = this.view.posAtCoords({ x: e.clientX, y: e.clientY }, false);
    return at !== null && at >= embed.from && at <= embed.to;
  }

  private onMove = (e: PointerEvent): void => {
    if (e.pointerType === 'touch' || e.buttons) return;
    const dom = popoverDom(this.view);
    this.inPopover = !!dom && dom.contains(e.target as Node);
    this.over = this.inPopover ? this.over : this.embedUnder(e);
    this.modHeld = e.metaKey || e.ctrlKey;
    this.sync();
  };

  private onKey = (e: KeyboardEvent): void => {
    if (e.key !== 'Meta' && e.key !== 'Control') return;
    this.modHeld = e.type === 'keydown';
    this.sync();
  };

  private onLeave = (): void => { this.over = null; this.inPopover = false; this.sync(); };
  private onBlur = (): void => { this.modHeld = false; };

  private sync(immediate = false): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const shown = popoverState(this.view);
    if (shown?.mode === 'pinned') return;
    if (this.modHeld && this.over && !this.inPopover) {
      if (!shown || shown.from !== this.over.from) openEmbedPopover(this.view, this.over.from, 'peek');
      return;
    }
    if (!shown) return;
    if (this.inPopover || this.over?.from === shown.from) return;
    if (immediate) closePopover(this.view);
    else this.timer = setTimeout(() => this.sync(true), PEEK_GRACE_MS);
  }

  destroy(): void {
    if (this.timer) clearTimeout(this.timer);
    this.doc.removeEventListener('pointermove', this.onMove);
    this.doc.removeEventListener('keydown', this.onKey);
    this.doc.removeEventListener('keyup', this.onKey);
    this.doc.documentElement.removeEventListener('pointerleave', this.onLeave);
    this.doc.defaultView?.removeEventListener('blur', this.onBlur);
  }
}

export const embedPeekExtension = ViewPlugin.fromClass(Peek);
