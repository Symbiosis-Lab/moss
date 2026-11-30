/**
 * The shell's half of pointing at the page. The frame finds what is under the
 * pointer and walks it (the bridge's `point.ts`); this draws the outline, the
 * label naming the thing and its source line, and the flash on entering, in a
 * layer above the frame, so the previewed page stays the published one.
 * A pick goes to the editor through `EditorLink`, as a caret on the line.
 *
 * The toggle's sticky mode lives here, one per window like the preview: the
 * frame forgets it with every document and asks for it again.
 */

import { engine } from '../engine';
import { t } from '../i18n/index';
import { fileName, sourceKind, translateIframePoint, type PreviewSourceTarget, type SourceKind } from './preview-context-menu';

interface Box { left: number; top: number; width: number; height: number }

let sticky = false;
const stickyListeners = new Set<(on: boolean) => void>();

/** Turn pointing on until it is turned off: what a toggle calls. */
export function setPointSticky(on: boolean): void {
  if (on === sticky) return;
  sticky = on;
  stickyListeners.forEach((listener) => listener(on));
}

export const isPointSticky = (): boolean => sticky;

export function onPointSticky(listener: (on: boolean) => void): () => void {
  stickyListeners.add(listener);
  return () => stickyListeners.delete(listener);
}

/** The frame's message for a pick: the source target of what was clicked or walked to. */
export function isPointPick(data: unknown): data is { type: 'moss-point-pick'; target: PreviewSourceTarget } {
  const d = data as { type?: unknown; target?: { kind?: unknown } } | null;
  return d?.type === 'moss-point-pick' && typeof d.target?.kind === 'string';
}

const NOUN: Record<Exclude<SourceKind, 'field'>, Parameters<typeof t>[0]> = {
  nav: 'preview.point_nav', title: 'preview.point_title', hero: 'preview.point_hero', grid: 'preview.point_grid',
  block: 'preview.point_block', heading: 'preview.point_heading', paragraph: 'preview.point_paragraph',
  image: 'preview.point_image', line: 'preview.point_line', page: 'preview.point_page',
};

/**
 * "Heading · index.md:4": what the thing is, its file (another page's, else the
 * shown page's) and its line or lines in that file, so the label can be handed
 * on as a reference. A target counts lines from the editor's first, and the
 * editor shows a file's frontmatter as fields, not lines: `above` is that block.
 */
export function pointLabel(target: PreviewSourceTarget, pageFile: string | null, above = 0): string {
  const kind = sourceKind(target);
  const noun = kind === 'field' ? target.field ?? '' : t(NOUN[kind]);
  const file = fileName(target.path ?? pageFile);
  const first = target.line ?? target.startLine;
  if (first === undefined) return file ? `${noun} · ${file}` : noun;
  const start = first + above;
  const end = (target.endLine ?? first) + above;
  return file ? `${noun} · ${file}:${end > start ? `${start}–${end}` : start}` : noun;
}

/** Lines as Rust's `str::lines` counts them, which is how the build sets a target's line. */
const lineCount = (text: string): number => text === '' ? 0 : text.replace(/\r\n/g, '\n').replace(/\n$/, '').split('\n').length;

/** How many of a file's lines the editor shows as fields: all of them less the body it loads. */
export async function linesAboveBody(absPath: string): Promise<number> {
  const [raw, parsed] = await Promise.all([engine.readSourceText(absPath), engine.parseFrontmatter(absPath)]);
  return raw.status === 'ok' && parsed.status === 'ok' ? Math.max(0, lineCount(raw.data) - lineCount(parsed.data.body)) : 0;
}

const FLASH_MS = 700;
const LABEL_GAP = 6;

export interface PreviewPoint { destroy(): void }

/**
 * `pageFile` is the shown page's source, project-relative, for labels that name
 * no other file; `linesAbove` answers {@link linesAboveBody} for one of them.
 */
export function bindPreviewPoint(iframe: HTMLIFrameElement, pageFile: () => string | null, linesAbove: (file: string) => Promise<number>): PreviewPoint {
  let layer: HTMLElement | null = null;
  let hovered: HTMLElement[] = [];
  let hovers = 0;
  // Per document: a rebuild can change a file's frontmatter.
  const above = new Map<string, Promise<number>>();
  const aboveIn = (file: string | null): Promise<number> => {
    if (!file) return Promise.resolve(0);
    if (!above.has(file)) above.set(file, linesAbove(file).catch(() => 0));
    return above.get(file)!;
  };

  const fromFrame = (e: MessageEvent) => e.source !== null && e.source === iframe.contentWindow;
  const sendSticky = () => iframe.contentWindow?.postMessage({ type: 'moss-point-sticky', on: sticky }, '*');

  /** The layer over the frame, placed where the frame is now. */
  function layerOver(): { root: HTMLElement; place: (r: Box) => Box } {
    const frame = iframe.getBoundingClientRect();
    if (!layer) {
      layer = document.createElement('div');
      layer.className = 'moss-point-layer';
      layer.setAttribute('aria-hidden', 'true');
      document.body.append(layer);
    }
    Object.assign(layer.style, { left: `${frame.left}px`, top: `${frame.top}px`, width: `${frame.width}px`, height: `${frame.height}px` });
    const place = (r: Box): Box => {
      const a = translateIframePoint(iframe, r.left, r.top);
      const b = translateIframePoint(iframe, r.left + r.width, r.top + r.height);
      return { left: a.x - frame.left, top: a.y - frame.top, width: b.x - a.x, height: b.y - a.y };
    };
    return { root: layer, place };
  }

  /** An outline around `box`; the stylesheet sets it off the element's edges. */
  const outline = (root: HTMLElement, box: Box, className: string): HTMLElement => {
    const el = document.createElement('div');
    el.className = className;
    for (const [k, v] of Object.entries(box)) el.style.setProperty(`--${k}`, `${v}px`);
    root.append(el);
    return el;
  };

  function clear(): void {
    layer?.remove();
    layer = null;
    hovered = [];
    above.clear();
  }

  function drawLabel(root: HTMLElement, around: HTMLElement, text: string): HTMLElement {
    const label = document.createElement('div');
    label.className = 'moss-point-label';
    label.textContent = text;
    root.append(label);
    // Above the outline, or below it when the frame's top edge is in the way; never past either side.
    const top = around.offsetTop - label.offsetHeight - LABEL_GAP;
    const left = Math.max(LABEL_GAP, Math.min(around.offsetLeft, root.clientWidth - label.offsetWidth - LABEL_GAP));
    Object.assign(label.style, { left: `${left}px`, top: `${top >= 0 ? top : around.offsetTop + around.offsetHeight + LABEL_GAP}px` });
    return label;
  }

  function hover(at: { target: PreviewSourceTarget; rect: Box } | null): void {
    const seq = ++hovers;
    hovered.forEach((el) => el.remove());
    hovered = [];
    if (!at) return;
    const { root, place } = layerOver();
    const drawn = outline(root, place(at.rect), 'moss-point-outline');
    hovered = [drawn];
    const file = at.target.path ?? pageFile();
    void aboveIn(file).then((n) => {
      if (seq === hovers && layer === root) hovered.push(drawLabel(root, drawn, pointLabel(at.target, file, n)));
    });
  }

  function flash(rects: Box[]): void {
    const { root, place } = layerOver();
    for (const r of rects) {
      const el = outline(root, place(r), 'moss-point-flash');
      setTimeout(() => el.remove(), FLASH_MS);
    }
  }

  const onMessage = (e: MessageEvent) => {
    const data = e.data as { type?: unknown; on?: unknown; flash?: unknown; at?: unknown } | null;
    if (!fromFrame(e) || typeof data?.type !== 'string') return;
    switch (data.type) {
      case 'moss-point-request': above.clear(); sendSticky(); break;
      case 'moss-point':
        if (data.on === true && Array.isArray(data.flash)) flash(data.flash as Box[]);
        else clear();
        break;
      case 'moss-point-hover': hover(data.at as Parameters<typeof hover>[0]); break;
      case 'moss-navigation': clear(); break;
    }
  };
  window.addEventListener('message', onMessage);
  window.addEventListener('resize', clear);
  const offSticky = onPointSticky(sendSticky);

  return {
    destroy: () => {
      window.removeEventListener('message', onMessage);
      window.removeEventListener('resize', clear);
      offSticky();
      clear();
    },
  };
}
