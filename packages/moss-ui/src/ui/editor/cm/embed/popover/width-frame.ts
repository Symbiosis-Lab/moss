// The box an embed's width is set in, inside the popover: as wide as the embed is on the page, with the handle
// that drags it (a double press on the handle resets it). Pictures, players and files share it.

import type { EditorView } from '@codemirror/view';
import { inShortcodeBody, shortcodeBlockField, shortcodeBodyRanges } from '@symbiosis-lab/moss-syntax/cm6';
import { createResizeController } from '../../../cm-resize-controller';
import { t } from '../../../../i18n/index';
import { embedAt } from '../embed-lines';
import type { PopoverTarget } from './popover-shell';

export interface WidthFrame {
  /** Goes into the body. */
  dom: HTMLElement;
  /** What the box holds. */
  content: HTMLElement;
  /** Sizes the box to the width the embed's line now carries. */
  sync(): void;
  destroy(): void;
}

/** The frame of the embed at `target`, or null where the embed has no width of its own: a fence's picture attribute, or a cell of a fence body, whose cell sizes it. */
export function widthFrame(view: EditorView, target: PopoverTarget, setWidth: (width: string | null) => void): WidthFrame | null {
  const embed = embedAt(view.state, target.from());
  const inFence = !!view.state.field(shortcodeBlockField, false) && inShortcodeBody(shortcodeBodyRanges(view.state), embed?.from ?? 0);
  if (!embed || inFence) return null;
  const dom = document.createElement('div');
  dom.className = 'moss-popover-width';
  const box = dom.appendChild(document.createElement('div'));
  box.className = 'moss-popover-width-box';
  const content = box.appendChild(document.createElement('div'));
  const resize = createResizeController({
    wrapper: box,
    getContentWidth: () => dom.clientWidth,
    onCommit: setWidth,
    ariaLabel: t('editmisc.resize_embed'),
    classPrefix: 'moss-resize',
  });
  box.appendChild(resize.handle);
  return {
    dom, content,
    sync: () => { box.style.width = embedAt(view.state, target.from())?.parts.width ?? '100%'; },
    destroy: () => resize.destroy(),
  };
}
