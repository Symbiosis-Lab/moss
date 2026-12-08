export interface Finding { kind: 'clip' | 'ellipsis' | 'spill' | 'offscreen' | 'overlap' | 'scrollbar' | 'error'; el: string; detail: string }
export interface Audit { scrollers: number; findings: Finding[] }

/**
 * The layout audit under width pressure. Runs inside one frame
 * through `frame.evaluate`, so it is self-contained: nothing outside its body exists there.
 * Marks each failing element with data-audit so the shot can outline it.
 * It measures what a person sees: the text's own glyph boxes, not an element's padding box, and
 * an element's own box only where it is visible (a background or a border).
 */
export function detect(): Audit {
  const out: Finding[] = [];
  const name = (el: Element): string => {
    const h = el as HTMLElement;
    const cls = typeof h.className === 'string' && h.className ? '.' + h.className.trim().split(/\s+/).slice(0, 2).join('.') : '';
    const row = h.closest?.('[data-row]')?.getAttribute('data-row');
    const text = (h.innerText ?? '').trim().replace(/\s+/g, ' ').slice(0, 40);
    return `${el.tagName.toLowerCase()}${h.id ? '#' + h.id : ''}${cls}${row ? ` [row ${row}]` : ''}${text ? ` “${text}”` : ''}`;
  };
  const laidOut = (el: Element): boolean => {
    const s = getComputedStyle(el);
    if (s.display === 'none' || s.visibility === 'hidden') return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const shown = (el: Element): boolean => laidOut(el) && Number(getComputedStyle(el).opacity) !== 0;
  // Screen-reader-only text is clipped on purpose.
  const srOnly = (el: Element): boolean => {
    for (let e: Element | null = el; e; e = e.parentElement) {
      const s = getComputedStyle(e);
      if ((s.clip && s.clip !== 'auto') || (s.position === 'absolute' && e.clientWidth <= 1 && e.clientHeight <= 1)) return true;
    }
    return false;
  };
  // A wrapped text has one rect per line fragment; their union spans both lines' full width.
  // `within` cuts each rect to the boxes between its text and `within` that hide overflow: a
  // range reports its whole run, so an ellipsized name would otherwise reach past its row.
  const textRects = (el: Element, within?: Element): DOMRect[] => {
    const out: DOMRect[] = [];
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const p = n.parentElement;
      if (!n.textContent!.trim() || !p || !(within ? laidOut(p) : shown(p)) || srOnly(p)) continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      for (const q of range.getClientRects()) {
        let l = q.left, r = q.right;
        for (let a: Element | null = within ? p : null; a && a !== within?.parentElement; a = a.parentElement) {
          if (getComputedStyle(a).overflowX === 'visible') continue;
          const b = a.getBoundingClientRect();
          l = Math.max(l, b.left);
          r = Math.min(r, b.right);
        }
        if (r > l) out.push(new DOMRect(l, q.top, r - l, q.height));
      }
    }
    return out;
  };
  const textBox = (el: Element): DOMRect | null => {
    const rs = textRects(el);
    if (!rs.length) return null;
    const l = Math.min(...rs.map((q) => q.left)), r = Math.max(...rs.map((q) => q.right));
    const t = Math.min(...rs.map((q) => q.top)), b = Math.max(...rs.map((q) => q.bottom));
    return new DOMRect(l, t, r - l, b - t);
  };
  const visibleBox = (s: CSSStyleDeclaration): boolean =>
    (s.backgroundColor !== 'rgba(0, 0, 0, 0)' && s.backgroundColor !== 'transparent') || parseFloat(s.borderLeftWidth) > 0 || parseFloat(s.borderTopWidth) > 0;
  const mark = (el: Element, f: Finding): void => { (el as HTMLElement).dataset.audit = f.kind; out.push(f); };
  const hasText = (el: Element): boolean => [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim());
  const CONTAINER = 'li, .moss-modal-actions, .moss-composer__titlebar, .moss-modal, .moss-toast, [role=dialog], .moss-titlebar, .moss-tooltip, #moss-panel, .moss-composer__footer, header, footer, form';
  const els = [...document.querySelectorAll('body *')].filter((el) => !el.closest('svg') && el.tagName !== 'IFRAME' && el.id !== 'moss-publish-status' && shown(el) && !srOnly(el));
  for (const el of els) {
    const s = getComputedStyle(el);
    const inline = s.display === 'inline';
    const r = el.getBoundingClientRect();
    if (!inline && (s.overflowX === 'hidden' || s.overflowX === 'clip') && el.scrollWidth > el.clientWidth + 1) {
      const t = textBox(el);
      if (t && (t.right > r.right + 1 || t.left < r.left - 1)) {
        mark(el, { kind: s.textOverflow === 'ellipsis' ? 'ellipsis' : 'clip', el: name(el), detail: `text ${Math.round(t.left)}…${Math.round(t.right)} in a box ${Math.round(r.left)}…${Math.round(r.right)}` });
        continue;
      }
    }
    if (!inline && s.overflowX === 'visible' && hasText(el) && visibleBox(s)) {
      const t = textBox(el);
      if (t && (t.right > r.right + 1 || t.left < r.left - 1)) {
        mark(el, { kind: 'spill', el: name(el), detail: `text ${Math.round(t.width)}px in a ${Math.round(r.width)}px box` });
        continue;
      }
    }
    // Below the fold is scrolling content; only floating chrome must fit the window's height.
    const floating = !!el.closest('.moss-modal, #moss-toast-container, .moss-tooltip, [role=dialog], .moss-titlebar, .moss-composer__titlebar');
    const control = el.matches('button, a, [data-action]');
    const seen = control ? r : hasText(el) ? textBox(el) : null;
    if (seen && (seen.left < -1 || seen.right > innerWidth + 1 || (floating && (seen.bottom > innerHeight + 1 || seen.top < -1)))) {
      mark(el, { kind: 'offscreen', el: name(el), detail: `${Math.round(seen.left)}…${Math.round(seen.right)} × ${Math.round(seen.top)}…${Math.round(seen.bottom)} in ${innerWidth}×${innerHeight}` });
      continue;
    }
    const box = el.parentElement?.closest(CONTAINER);
    if (box && (hasText(el) || control)) {
      const b = box.getBoundingClientRect();
      const bs = getComputedStyle(box);
      const scrolls = /auto|scroll/.test(bs.overflowX + bs.overflowY);
      const own = control ? r : textBox(el);
      if (own && !scrolls && (own.left < b.left - 1 || own.right > b.right + 1)) {
        mark(el, { kind: 'spill', el: name(el), detail: `${Math.round(own.left)}…${Math.round(own.right)} outside ${name(box).split(' ')[0]} ${Math.round(b.left)}…${Math.round(b.right)}` });
      }
    }
  }
  // Overlap: text and controls that cover each other within one layer (glyph boxes for text).
  for (const layer of document.querySelectorAll('.moss-modal, #moss-toast-container, #moss-panel, .moss-titlebar, .moss-composer, .proto-phone-screen')) {
    const leaves = [...layer.querySelectorAll('button, a, [data-action], span, p, h1, h2, h3, label, input')]
      .filter((e) => shown(e) && !srOnly(e) && !e.closest('svg') && (hasText(e) || e.matches('button, a, input')) && ![...e.children].some((c) => c.matches('button, a')));
    const boxes = leaves.map((e) => (e.matches('button, a, input') ? [e.getBoundingClientRect()] : textRects(e)));
    for (let i = 0; i < leaves.length; i++) {
      for (let j = i + 1; j < leaves.length; j++) {
        const a = leaves[i], c = leaves[j];
        if (a.contains(c) || c.contains(a)) continue;
        let w = 0, h = 0;
        for (const p of boxes[i]) for (const q of boxes[j]) {
          const pw = Math.min(p.right, q.right) - Math.max(p.left, q.left);
          const ph = Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top);
          if (pw > 2 && ph > 2 && pw * ph > w * h) { w = pw; h = ph; }
        }
        if (w > 2 && h > 2) mark(a, { kind: 'overlap', el: name(a), detail: `covers ${name(c)} by ${Math.round(w)}×${Math.round(h)}` });
      }
    }
  }

  // Scroll bar: in every box that scrolls vertically, a control must end more than the bar's width
  // (plus half a pixel, so a fractional layout cannot round under it) from the box's client edge.
  // A classic bar or a stable gutter sits outside that edge and an overlay bar is drawn inside it,
  // so the same margin clears both. An overlay bar takes no layout width; it counts as 15px,
  // NSScroller's regular width, the track an overlay thumb grows into under the pointer.
  // A control hidden by opacity until hover is measured: it shows under the bar when revealed.
  const OVERLAY_BAR_PX = 15;
  const CONTROL = 'button, a, input, select, textarea, [data-action], [role=button], [role=menuitem], [role=option], [role=treeitem], [role=switch], [role=checkbox]';
  const noBar = (el: Element): boolean => {
    if (getComputedStyle(el).getPropertyValue('scrollbar-width') === 'none') return true;
    try { return getComputedStyle(el, '::-webkit-scrollbar').display === 'none'; } catch { return false; }
  };
  // A control as wide as half the row is the row itself: only what it draws can sit under the bar,
  // its own fill or border, or else its text and the visible boxes and images inside it.
  const drawn = (c: Element, rowWide: boolean): { left: number; right: number } | null => {
    if (!rowWide || visibleBox(getComputedStyle(c))) return c.getBoundingClientRect();
    const rs = textRects(c, c);
    for (const m of c.querySelectorAll('*')) {
      if (laidOut(m) && !m.parentElement?.closest('svg') && (m.matches('svg, img') || visibleBox(getComputedStyle(m)))) rs.push(m.getBoundingClientRect());
    }
    if (!rs.length) return null;
    return { left: Math.min(...rs.map((q) => q.left)), right: Math.max(...rs.map((q) => q.right)) };
  };
  let scrollers = 0;
  for (const box of els) {
    const s = getComputedStyle(box);
    if (!/auto|scroll/.test(s.overflowY) || box.scrollHeight <= box.clientHeight + 1 || noBar(box)) continue;
    const el = box as HTMLElement;
    const classic = Math.max(0, el.offsetWidth - el.clientWidth - parseFloat(s.borderLeftWidth) - parseFloat(s.borderRightWidth));
    const bar = classic > 0.5 ? classic : OVERLAY_BAR_PX;
    scrollers++;
    const r = box.getBoundingClientRect();
    const rtl = s.direction === 'rtl';
    const edge = rtl ? r.left + box.clientLeft : r.left + box.clientLeft + box.clientWidth;
    for (const c of box.querySelectorAll(CONTROL)) {
      if (!laidOut(c) || getComputedStyle(c).display === 'inline' || c.parentElement?.closest(CONTROL)) continue;
      const own = drawn(c, c.getBoundingClientRect().width >= box.clientWidth / 2);
      if (!own) continue;
      const gap = rtl ? own.left - edge : edge - own.right;
      if (gap < bar + 0.5) {
        mark(c, { kind: 'scrollbar', el: name(c), detail: `ends ${Math.round(gap)}px from the scroll edge of ${name(box).split(' ')[0]}; the ${Math.round(bar)}px ${classic > 0.5 ? 'classic' : 'overlay'} bar needs more` });
      }
    }
  }
  return { scrollers, findings: out };
}
