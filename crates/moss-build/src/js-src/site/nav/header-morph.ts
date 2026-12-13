/**
 * header-morph.ts — the row turning back into the header near the top.
 *
 * Each part's drawn place is a function of the scroll between two boxes
 * measured once: its box in the row (fixed in the window) and its box at rest
 * (fixed in the page). A part in both is moved and scaled; a part on one side
 * only rides its nearest shared neighbour and fades; the row's word and the
 * page's title travel one path. The row's own ground and its row-only parts
 * stay on a stand-in, an inert copy of the row, while the header itself is at
 * rest underneath. The paths are keyframes on the page's scroll timeline, so
 * the compositor draws them where the engine has one; elsewhere `seek` drives
 * them from the scroll handler. Transform and opacity only, so no frame lays
 * anything out.
 */

type Box = { x: number; y: number; w: number; h: number; size: number };
type Frame = Keyframe & { transform?: string; opacity?: number };

declare const ScrollTimeline: (new (options: { source: Element | null; axis?: string }) => AnimationTimeline) | undefined;

/** Samples across the zone; a path is quadratic in the scroll, and 24
 *  straight pieces keep it within half a pixel. */
const STEPS = 24;
/** The row's word fades out over the first tenth of the title's path and
 *  the title fades in after it: the two faces never show at once. */
const WORD_OUT = 0.1;
const TITLE_IN = 0.25;

const clamp = (v: number): number => Math.max(0, Math.min(1, v));
const smooth = (t: number): number => {
  const c = clamp(t);
  return c * c * (3 - 2 * c);
};
const shown = (e: Element): boolean => e.getClientRects().length > 0 && e.getBoundingClientRect().width > 0;

/** The page's title: the first or second top-level block of the article
 *  (after a kicker), inside the lead section on a sectioned page. */
export function pageTitle(): HTMLElement | null {
  const article = document.querySelector("main > article");
  const lead = article?.querySelector(":scope > section.moss-section") ?? article;
  if (!lead || getComputedStyle(article!).writingMode !== "horizontal-tb") return null;
  return ([...lead.children].slice(0, 2).find((c) => c.matches("h1:not(.visually-hidden)")) as HTMLElement) ?? null;
}

/** The first or last line's box of a block's text, in the window. */
export function firstLine(el: Element, last = false): DOMRect | null {
  const range = document.createRange();
  range.selectNodeContents(el);
  const lines = range.getClientRects();
  return lines[last ? lines.length - 1 : 0] ?? null;
}

/** An inert copy of the row, fixed where the row is: what only the row has
 *  stays on it while the header itself goes to rest. */
export function rowStandIn(header: HTMLElement): HTMLElement {
  const frame = document.createElement("div");
  frame.className = "moss-row-stand-in";
  frame.setAttribute("aria-hidden", "true");
  frame.inert = true;
  const copy = header.cloneNode(true) as HTMLElement;
  for (const el of [copy, ...copy.querySelectorAll("[id]")]) el.removeAttribute("id");
  frame.append(copy);
  document.body.append(frame);
  return frame;
}

/** The parts that move, in both the header and its copy, in the same order. */
const PARTS = ".nav-left > *, .nav-links:not(.mobile-open) > *, .nav-icons > *, .nav-right > :not(.nav-links, .nav-icons), .nav-content > :not(.nav-left, .nav-right)";

export interface Morph {
  /** Draws the parts at scroll `y` where no scroll timeline does. */
  seek(y: number): void;
  end(): void;
}

/**
 * Lays the header at rest (`toRest`) under a stand-in of the row and ties
 * every part to the scroll over `[0, zone]`: at `zone` all is the row, at 0
 * all is the header at rest.
 */
export function beginMorph(header: HTMLElement, zone: number, rowHeight: number, toRest: () => void): Morph {
  const root = document.documentElement;
  const parts = [...header.querySelectorAll<HTMLElement>(PARTS)];
  const size = (e: Element): number => parseFloat(getComputedStyle(e).fontSize);
  const box = (e: Element, dy = 0): Box | null => {
    if (!shown(e)) return null;
    const r = e.getBoundingClientRect();
    return { x: r.left, y: r.top + dy, w: r.width, h: r.height, size: size(e) };
  };
  // The row's boxes are read from its copy, which stands where the row
  // stands at rest: the row itself may still be sliding in.
  const frame = rowStandIn(header);
  const copies = [...frame.querySelectorAll<HTMLElement>(PARTS)];
  const row = copies.map((e) => box(e));
  const word = frame.querySelector<HTMLElement>(".nav-left > [data-row-word]");
  const label = word && shown(word) ? (word.querySelector(".breadcrumb-label") ?? word) : null;
  const wordLine = label && firstLine(label);
  const more = frame.querySelector<HTMLElement>(".nav-left > .moss-breadcrumb-more");

  toRest();
  header.setAttribute("data-row-morph", "");
  // A row still sliding in would hold its parts off their place at rest.
  for (const a of header.getAnimations({ subtree: true })) a.finish();
  // A transform skips an inline box (a plain name flowing beside the floated
  // controls). On one line an inline block lays out the same; a part that
  // wraps, or that the switch would move, keeps still and fades instead.
  const lifted: HTMLElement[] = [];
  const still = parts.map((e) => {
    if (getComputedStyle(e).display !== "inline") return false;
    const before = firstLine(e);
    if (e.getClientRects().length !== 1 || !before) return true;
    e.style.setProperty("display", "inline-block");
    const after = firstLine(e)!;
    if (Math.abs(after.left - before.left) > 0.5 || Math.abs(after.top - before.top) > 0.5) {
      e.style.removeProperty("display");
      return true;
    }
    lifted.push(e);
    return false;
  });
  const y0 = window.scrollY;
  const rest = parts.map((e) => box(e, y0));
  const title = wordLine ? pageTitle() : null;
  const titleLine = title && firstLine(title);

  const animations: Animation[] = [];
  const tracks: Array<{ el: HTMLElement; at: (y: number) => Frame }> = [];
  const breaks: number[] = [];

  /** A part from `r` in the window to `q` in the page: where its start edge,
   *  its centre and its scale are. It moves down over the scroll from `clock`
   *  to 0, and across, scales and fades over the scroll from `across`. */
  const path = (r: Box, q: Box, clock: number, across = clock) => (y: number) => {
    const v = clamp(1 - y / clock);
    const s = clamp(1 - y / across);
    const k0 = r.size / q.size;
    const k = k0 + (1 - k0) * s;
    const x = r.x + (q.x - r.x) * s;
    const c = r.y + r.h / 2 + (q.y - y + q.h / 2 - (r.y + r.h / 2)) * v;
    return { s, k, x, c, dx: x - q.x, dy: c - k * q.h / 2 - (q.y - y), rx: x - r.x, ry: c - (r.y + r.h / 2) };
  };
  // A part's clock starts where its place at rest meets the row's centre, so
  // its vertical motion is continuous at both ends.
  const clockOf = (r: Box, q: Box): number => Math.min(zone, Math.max(8, q.y + q.h / 2 - (r.y + r.h / 2)));
  // The title travels from where its first line meets the row. The zone
  // reaches past it for a title of several lines, which stays in the row
  // until then.
  const titleClock = titleLine ? Math.max(8, Math.min(zone, titleLine.bottom + y0 - rowHeight)) : 0;
  // What folded into the row's `…` comes out of it across the title's whole
  // travel, and the path's other words make room for it on the same clock;
  // each meets its place at rest only at the end, so it moves down last.
  const moreBox = more ? box(more) : null;
  const acrossOf = (el: Element, clock: number): number =>
    moreBox && el.parentElement?.matches(".nav-left") ? Math.max(titleClock, clock) : clock;
  type Path = ReturnType<typeof path>;
  const clocks: number[] = [];
  const firstOut = Math.min(...parts.map((e, i) => (rest[i] && !row[i] && e.parentElement?.matches(".nav-left") ? rest[i]!.x : Infinity)));
  const paths: Array<Path | null> = parts.map((_, i) => {
    const r = row[i], q = rest[i];
    if (!r || !q || still[i]) return null;
    clocks.push(clockOf(r, q));
    return path(r, q, clocks[clocks.length - 1], acrossOf(parts[i], clocks[clocks.length - 1]));
  });
  breaks.push(...clocks);
  const last = Math.max(8, ...clocks);
  const near = (i: number): number => {
    const parent = parts[i].parentElement;
    let best = -1;
    for (let d = 1; d < parts.length && best < 0; d++) {
      for (const j of [i - d, i + d]) {
        if (best < 0 && paths[j] && parts[j].parentElement === parent) best = j;
      }
    }
    if (best >= 0) return best;
    for (let d = 1; d < parts.length; d++) for (const j of [i - d, i + d]) if (paths[j]) return j;
    return -1;
  };

  // A word the row cut short (an ellipsis) would cover its neighbour at full
  // length: the cut copy travels with it and gives way to it.
  const cut = parts.map((_, i) => !!paths[i] && row[i]!.w < rest[i]!.w * (row[i]!.size / rest[i]!.size) - 2);

  let fromMore: Path | null = null;
  const lone = new Set<HTMLElement>();
  const trackOf = new Map<HTMLElement, (y: number) => Frame>();
  const add = (el: HTMLElement, at: (y: number) => Frame): void => {
    tracks.push({ el, at });
    trackOf.set(el, at);
  };
  const isSep = (el: HTMLElement): boolean => el.matches(".breadcrumb-separator");
  const seps: Array<() => void> = [];
  parts.forEach((el, i) => {
    const q = rest[i];
    if (!q) return;
    if (!paths[i]) lone.add(el);
    const own = (): void => {
      if (paths[i]) {
        const p = paths[i]!;
        const fade = cut[i] ? (y: number) => ({ opacity: smooth((p(y).s - 0.3) / 0.7) }) : () => ({});
        return add(el, (y) => ({ transformOrigin: "0 0", transform: `translate(${p(y).dx}px, ${p(y).dy}px) scale(${p(y).k})`, ...fade(y) }));
      }
      if (moreBox && el.parentElement?.matches(".nav-left")) {
        // They leave as one line, spaced as at rest, so none crosses another.
        const p = path({ ...moreBox, x: moreBox.x + q.x - firstOut }, q, clockOf(moreBox, q), acrossOf(el, clockOf(moreBox, q)));
        fromMore ??= p;
        breaks.push(clockOf(moreBox, q));
        return add(el, (y) => ({ transformOrigin: "0 0", transform: `translate(${p(y).dx}px, ${p(y).dy}px) scale(${p(y).k})`, opacity: smooth((p(y).s - 0.3) / 0.7) }));
      }
      const n = near(i);
      const p = n >= 0 ? paths[n]! : null;
      add(el, (y) => ({ transform: p ? `translate(${p(y).dx}px, ${p(y).dy}px)` : "none", opacity: smooth(((p ? p(y).s : 1 - y / last) - 0.3) / 0.7) }));
    };
    if (isSep(el)) seps.push(() => fromNeighbour(el, i) || own());
    else own();
  });
  // What only the row has rides its neighbour out of the stand-in and fades;
  // what the header has too is drawn by the header.
  copies.forEach((el, i) => {
    if (!row[i]) return;
    if (!paths[i]) lone.add(el);
    if (el === word) return;
    const own = (): void => {
      if (paths[i] && !cut[i]) return el.style.setProperty("visibility", "hidden");
      const p = cut[i] ? paths[i] : el === more && fromMore ? fromMore : near(i) >= 0 ? paths[near(i)]! : null;
      add(el, (y) => ({ transform: p ? `translate(${p(y).rx}px, ${p(y).ry}px)` : "none", opacity: 1 - smooth((p ? p(y).s : 1 - y / last) / 0.6) }));
    };
    if (isSep(el)) seps.push(() => fromNeighbour(el, i) || own());
    else own();
  });
  // The row's ground and reading line leave with the last part to leave it.
  const ground = document.createElement("div");
  ground.className = "moss-row-stand-in-ground";
  frame.querySelector(".main-nav")?.prepend(ground);
  for (const el of [ground, frame.querySelector<HTMLElement>(".moss-nav-island-progress")]) {
    if (el) tracks.push({ el, at: (y) => ({ opacity: clamp(y / last) }) });
  }

  // The title: out of the row's word, scaled, never resized. It drops
  // straight until its top clears the row's foot and then travels across,
  // so it never crosses the path's words and never turns back.
  let rule: HTMLElement | null = null;
  if (title && titleLine && label && wordLine) {
    const h = title.getBoundingClientRect();
    const l: Box = { x: titleLine.left, y: titleLine.top + y0, w: titleLine.width, h: titleLine.height, size: size(title) };
    const w: Box = { x: wordLine.left, y: wordLine.top, w: wordLine.width, h: wordLine.height, size: size(label) };
    const clock = titleClock;
    const k0 = w.size / l.size;
    const down = (s: number): number =>
      w.y + w.h / 2 + (l.y - clock * (1 - s) + l.h / 2 - (w.y + w.h / 2)) * (1 - (1 - s) * (1 - s));
    // Growing in place would swing its far end out and back, so it keeps the
    // word's size until it travels.
    let clear = 0;
    while (clear < 1 && down(clear) - (k0 * l.h) / 2 < rowHeight) clear += 1 / 128;
    if (clear >= 1) clear = 0;
    breaks.push(clock * (1 - WORD_OUT), clock * (1 - TITLE_IN), clock * (1 - clear));
    const arc = (y: number) => {
      const s = clamp(1 - y / clock);
      const u = clamp((s - clear) / (1 - clear));
      return { s, x: w.x + (l.x - w.x) * u, k: k0 + (1 - k0) * u, c: down(s) };
    };
    title.setAttribute("data-row-morph-title", "");
    // The rule under the title belongs to the page: a copy of it stays.
    const style = getComputedStyle(title);
    const hideRule = parseFloat(style.borderBottomWidth) > 0 ? { borderBottomColor: "transparent" } : {};
    const origin = `${l.x - h.left}px ${l.y - y0 - h.top}px`;
    tracks.push({ el: title, at: (y) => {
      const a = arc(y);
      return { ...hideRule, transformOrigin: origin, transform: `translate(${a.x - l.x}px, ${a.c - a.k * l.h / 2 - (l.y - y)}px) scale(${a.k})`, opacity: smooth((a.s - WORD_OUT) / (TITLE_IN - WORD_OUT)) };
    } });
    const e = word!.getBoundingClientRect();
    const wordOrigin = `${w.x - e.left}px ${w.y + w.h / 2 - e.top}px`;
    tracks.push({ el: word!, at: (y) => {
      const a = arc(y);
      return { transformOrigin: wordOrigin, transform: `translate(${a.x - w.x}px, ${a.c - (w.y + w.h / 2)}px) scale(${a.k / k0})`, opacity: 1 - smooth(a.s / WORD_OUT) };
    } });
    // The separator before the word fades with it and stays where it is.
    trackOf.set(word!, (y) => ({ opacity: 1 - smooth(arc(y).s / WORD_OUT) }));
    if (hideRule.borderBottomColor) {
      rule = document.createElement("div");
      rule.className = "moss-row-morph-rule";
      rule.style.cssText = `left:${h.left + window.scrollX}px;top:${h.bottom + y0 - parseFloat(style.borderBottomWidth)}px;inline-size:${h.width}px;border-top:${style.borderBottomWidth} ${style.borderBottomStyle} ${style.borderBottomColor}`;
      document.body.append(rule);
    }
  } else if (word) {
    add(word, (y) => ({ opacity: clamp(y / last) }));
  }

  // A separator moves with the crumb it introduces. It comes and goes with
  // that crumb when it is on one side only, or else, when the separator
  // itself is on one side only, with the crumb it follows. One on both sides
  // keeps its own path, unless in the row it introduces the row's word.
  function fromNeighbour(sep: HTMLElement, i: number): boolean {
    const step = (n: Element | null, next: boolean): HTMLElement | null => {
      while (n && !shown(n)) n = next ? n.nextElementSibling : n.previousElementSibling;
      return n as HTMLElement | null;
    };
    const both = !!paths[i];
    if (both && step(copies[i].nextElementSibling, true) !== word) return false;
    const next = step(sep.nextElementSibling, true);
    const partner = [next, both ? null : step(sep.previousElementSibling, false)].find((n) => n && lone.has(n));
    const fade = partner && trackOf.get(partner);
    if (!fade) return false;
    const move = (next && trackOf.get(next)) || fade;
    tracks.push({ el: sep, at: (y) => ({ ...move(y), opacity: fade(y).opacity ?? 1 }) });
    return true;
  }
  for (const resolve of seps) resolve();

  const timeline = typeof ScrollTimeline === "function" ? new ScrollTimeline({ source: document.scrollingElement, axis: "block" }) : null;
  let max = 0;
  function play(): void {
    for (const a of animations.splice(0)) a.cancel();
    max = root.scrollHeight - root.clientHeight;
    if (max <= 0) return;
    const ys = [...new Set([...Array.from({ length: STEPS + 1 }, (_, i) => (zone * i) / STEPS), ...breaks])]
      .filter((y) => y >= 0 && y <= zone && y < max)
      .sort((a, b) => a - b);
    ys.push(max);
    for (const t of tracks) {
      const frames = ys.map((y) => ({ ...t.at(y), offset: y / max }));
      const a = t.el.animate(frames, timeline ? { timeline, fill: "both" } : { duration: 1000, fill: "both" });
      if (!timeline) a.pause();
      animations.push(a);
    }
  }
  play();

  return {
    seek(y: number): void {
      if (root.scrollHeight - root.clientHeight !== max) play();
      if (timeline) return;
      for (const a of animations) a.currentTime = (1000 * y) / max;
    },
    end(): void {
      for (const a of animations.splice(0)) a.cancel();
      for (const e of lifted) e.style.removeProperty("display");
      frame.remove();
      rule?.remove();
      title?.removeAttribute("data-row-morph-title");
      header.removeAttribute("data-row-morph");
    },
  };
}
