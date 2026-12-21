/** The receipt's row and its four-state mark, shared by every receipt section (publish-receipt.ts, receipt-copies.ts). */

const SVG_NS = 'http://www.w3.org/2000/svg';

export type MarkState = 'pending' | 'done' | 'attention' | 'unknown';

/**
 * The four-state mark: a circle stroke, a
 * check polyline and an attention bar, one SVG per receipt row. Only the
 * markup — the CSS (`.mark`, `.mark-ring`, `.mark-check`, `.mark-bar`,
 * including the pending arc's spin and the `data-state` transitions) lives
 * in style.css.
 */
export function buildMark(state: MarkState): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, 'svg') as SVGSVGElement;
  svg.setAttribute('class', 'mark');
  svg.setAttribute('viewBox', '0 0 14 14');
  svg.setAttribute('aria-hidden', 'true');
  svg.dataset.state = state;

  const ring = document.createElementNS(SVG_NS, 'circle');
  ring.setAttribute('class', 'mark-ring');
  ring.setAttribute('cx', '7');
  ring.setAttribute('cy', '7');
  ring.setAttribute('r', '5.5');

  const check = document.createElementNS(SVG_NS, 'polyline');
  check.setAttribute('class', 'mark-check');
  check.setAttribute('points', '4.2,7.3 6.1,9.1 9.8,4.9');

  const bar = document.createElementNS(SVG_NS, 'line');
  bar.setAttribute('class', 'mark-bar');
  bar.setAttribute('x1', '7');
  bar.setAttribute('y1', '4.6');
  bar.setAttribute('x2', '7');
  bar.setAttribute('y2', '7.6');

  svg.append(ring, check, bar);
  return svg;
}

/**
 * One `.receipt-row`: mark, label, detail. `rowKind`
 * tags the `<li>` with `data-row`, the key `patchInPlace` matches rows by.
 */
export function buildReceiptRow(
  state: MarkState,
  label: string,
  detail: string | HTMLElement,
  rowKind?: string,
): HTMLElement {
  const row = document.createElement('li');
  row.className = 'receipt-row';
  if (rowKind) row.dataset.row = rowKind;
  row.appendChild(buildMark(state));
  const labelEl = document.createElement('span');
  labelEl.className = 'receipt-label';
  labelEl.textContent = label;
  row.appendChild(labelEl);
  if (typeof detail === 'string') {
    const detailEl = document.createElement('span');
    detailEl.className = 'receipt-detail';
    detailEl.textContent = detail;
    row.appendChild(detailEl);
  } else {
    row.appendChild(detail);
  }
  return row;
}

/** A reused node keeps its listeners, so it is reused only for the same row, fix and link. */
const IDENTITY = ['data-row', 'data-action', 'data-tooltip'];

function sameNode(a: Node, b: Node): boolean {
  if (a.nodeName !== b.nodeName) return false;
  if (!(a instanceof Element)) return true;
  return IDENTITY.every((k) => a.getAttribute(k) === (b as Element).getAttribute(k));
}

/**
 * Make `old` read as `next` while keeping every node the two share, so the
 * focused control and the mark's `data-state` transition survive a repaint.
 * `next`'s nodes are moved into `old` where nothing matches.
 */
export function patchInPlace(old: Node, next: Node): void {
  if (old.isEqualNode(next)) return;
  if (!(old instanceof Element)) {
    old.nodeValue = next.nodeValue;
    return;
  }
  const want = next as Element;
  for (const { name } of [...old.attributes]) if (!want.hasAttribute(name)) old.removeAttribute(name);
  for (const { name, value } of [...want.attributes]) if (old.getAttribute(name) !== value) old.setAttribute(name, value);
  const children = [...want.childNodes];
  children.forEach((child, i) => {
    const cur = old.childNodes[i];
    if (cur && sameNode(cur, child)) patchInPlace(cur, child);
    else old.insertBefore(child, cur ?? null);
  });
  while (old.childNodes.length > children.length) old.lastChild!.remove();
}
