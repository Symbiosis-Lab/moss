/** Opens the shipped floating boxes at a point, for the overlay-edge gate. */
import { EditorView } from '@codemirror/view';
import { openBlockOptions } from '@symbiosis-lab/moss-ui/ui/editor/cm/block-options';
import { openOverlay } from '@symbiosis-lab/moss-ui/ui/editor/overlay';
import { openCtxMenu } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';
import { openInputPopover } from '@symbiosis-lab/moss-ui/ui/shared/ui/input-popover';

/** One row that opens a much longer and wider list. */
const entries = [{
  kind: 'submenu' as const,
  label: 'More',
  entries: Array.from({ length: 12 }, (_, i) => ({ label: `A choice with a rather long name, number ${i + 1}`, action: () => {} })),
}];

/** A 20px control at a point, for the boxes that hang from one. */
function control(x: number, y: number): HTMLElement {
  const el = document.createElement('button');
  el.style.cssText = `position:fixed;left:${x}px;top:${y - 20}px;width:20px;height:20px;padding:0`;
  return document.body.appendChild(el);
}

Object.assign(globalThis, {
  openInput: (x: number, y: number) => openInputPopover({
    label: 'Link', at: { x, y }, validate: () => 'This address does not look right. Check it and try again.', onSubmit: () => {},
  }),
  openGrowing: (x: number, y: number) => openOverlay({
    className: 'ctx-menu moss-menu growing',
    build: (root) => { root.textContent = 'Short'; },
    position: { kind: 'cursor', x, y },
  }),
  openBlock: (x: number, y: number) => openBlockOptions(
    new EditorView({ doc: ':::grid\nOne\n:::', parent: document.body }), control(x, y), 0,
  ),
  openMenu: (x: number, y: number) => openCtxMenu({ entries, position: { kind: 'point', x, y } }),
  openDropdown: (x: number, y: number) => openCtxMenu({ entries, position: { kind: 'below', anchor: control(x, y), align: 'right' } }),
});
