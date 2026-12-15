/** Opens the shipped floating boxes at a point, for the overlay-edge gate. */
import { openOverlay } from '@symbiosis-lab/moss-ui/ui/editor/overlay';
import { openInputPopover } from '@symbiosis-lab/moss-ui/ui/shared/ui/input-popover';

Object.assign(globalThis, {
  openInput: (x: number, y: number) => openInputPopover({
    label: 'Link', at: { x, y }, validate: () => 'This address does not look right. Check it and try again.', onSubmit: () => {},
  }),
  openGrowing: (x: number, y: number) => openOverlay({
    className: 'ctx-menu moss-menu growing',
    build: (root) => { root.textContent = 'Short'; },
    position: { kind: 'cursor', x, y },
  }),
});
