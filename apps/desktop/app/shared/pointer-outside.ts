/**
 * Calls `onOutside` on every pointer move that lands outside `area()`: the moment a held footprint
 * may close up. A document listener rather than
 * `pointerleave`, because a dialog opened over the area takes the pointer, and once it closes the
 * area never sees a leave again.
 */
export function onPointerOutside(area: () => Element | null | undefined, onOutside: () => void): () => void {
  const onMove = (event: PointerEvent): void => {
    const el = area();
    if (!el) return;
    const box = el.getBoundingClientRect();
    if (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom) {
      onOutside();
    }
  };
  document.addEventListener('pointermove', onMove);
  return () => document.removeEventListener('pointermove', onMove);
}
