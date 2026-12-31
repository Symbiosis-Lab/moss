/**
 * Counts a press on the submit button of a form matching `forms` though the
 * page moved the button away before release: a browser fires no click when press
 * and release land on different elements.
 *
 * The release counts when it falls where the button was at the press, so a
 * press dragged off is still called off. Bound on the document, so a form drawn
 * after load is covered.
 */
export function keepPresses(forms: string, doc: Document = document): void {
  doc.addEventListener('pointerdown', (down) => {
    if (!down.isPrimary || down.button !== 0) return;
    const button = (down.target as Element).closest<HTMLButtonElement | HTMLInputElement>('button, input');
    if (button?.type !== 'submit' || !button.form?.matches(forms)) return;
    const was = button.getBoundingClientRect();
    const held = new AbortController();
    const { signal } = held;
    const drop = () => held.abort();

    window.addEventListener('pointerup', (up) => {
      if (up.pointerId !== down.pointerId) return;
      drop();
      const { clientX: x, clientY: y } = up;
      if (x < was.left || x > was.right || y < was.top || y > was.bottom) return;
      // Not `up.target`: a touch stays captured by the button it began on.
      if (button.contains(doc.elementFromPoint(x, y))) return;
      button.click();
      swallowNextClick();
    }, { signal });

    // The person scrolled, long-pressed, or left. `blur` must not capture: the
    // field they typed in loses focus on every press, and that is no reason.
    for (const type of ['pointercancel', 'contextmenu', 'wheel', 'blur']) {
      window.addEventListener(type, drop, { signal, passive: true });
    }
    window.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') drop();
    }, { signal });
  });
}

/** The browser may still click whatever slid under the pointer. A click from the keyboard has no `detail`. */
function swallowNextClick(): void {
  const over = new AbortController();
  const { signal } = over;
  window.addEventListener('click', (e) => {
    if (e.detail === 0) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    over.abort();
  }, { capture: true, signal });
  window.addEventListener('pointerdown', () => over.abort(), { capture: true, signal });
  window.setTimeout(() => over.abort(), 500);
}
