/**
 * The shell's half of pointing at the page. The frame finds what is under the
 * pointer and walks it (the bridge's `point.ts`); this draws the outline, the
 * label naming the thing and its source line, and the flash on entering, in a
 * layer above the frame, so the previewed page stays the published one.
 * A pick goes to the editor through `EditorLink`, as a caret on the line, and
 * pins the label on the picked element: a hover label cannot be reached, a
 * pinned one can, and its second part is the only part that takes the pointer.
 *
 * The toggle's sticky mode lives here, one per window like the preview: the
 * frame forgets it with every document and asks for it again.
 */

import { engine } from '../../engine';
import { host } from '../../host';
import { t } from '../../i18n/index';
import { THEME_STYLE_PATH, fileName, sourceKind, type PreviewSourceTarget, type SourceKind } from '../preview-context-menu';
import { frameOverlay, type Box } from './frame-overlay';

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

/** The shell's bus event for a click on the label's second part; its payload is the target to open. */
export const POINT_OPEN = 'preview:point-open';

/** Where an owner's style is drawn from, as the frame reports it: the theme rule, and the token its colour or font reads. */
export interface PointStyle { selector: string; token?: string }

/**
 * What the label's second part opens. A nav item or a listing card is ordered
 * by its page's row in the file tree; any other owner by the theme: the token
 * it is drawn with, else the rule.
 */
export function originTarget(target: PreviewSourceTarget, style: PointStyle | null | undefined): PreviewSourceTarget | null {
  if (target.path && (sourceKind(target) === 'nav' || target.kind === 'page')) return { kind: 'tree', reveal: target.path };
  return style ? { kind: 'style', path: THEME_STYLE_PATH, selector: style.selector, ...(style.token && { token: style.token }) } : null;
}

export const originLabel = (origin: PreviewSourceTarget): string =>
  origin.kind === 'tree' ? t('preview.point_in_tree') : t('preview.point_style', { origin: origin.token ?? origin.selector ?? '' });

const FLASH_MS = 700;
/** How long the label outlives the pointer leaving its element, so the pointer can cross to its second part. */
const LABEL_GRACE_MS = 400;
const LABEL_GAP = 6;

export interface PreviewPoint { destroy(): void }

/**
 * `pageFile` is the shown page's source, project-relative, for labels that name
 * no other file; `linesAbove` answers {@link linesAboveBody} for one of them.
 */
export function bindPreviewPoint(iframe: HTMLIFrameElement, pageFile: () => string | null, linesAbove: (file: string) => Promise<number>): PreviewPoint {
  const overlay = frameOverlay(iframe, 'moss-point-layer');
  let hovered: HTMLElement[] = [];
  let pinned: HTMLElement[] = [];
  let pinKey = '';
  let hovers = 0;
  let dropTimer: ReturnType<typeof setTimeout> | undefined;
  let clickable = false;
  // Per document: a rebuild can change a file's frontmatter.
  const above = new Map<string, Promise<number>>();
  const aboveIn = (file: string | null): Promise<number> => {
    if (!file) return Promise.resolve(0);
    if (!above.has(file)) above.set(file, linesAbove(file).catch(() => 0));
    return above.get(file)!;
  };

  const fromFrame = (e: MessageEvent) => e.source !== null && e.source === iframe.contentWindow;
  const sendSticky = () => iframe.contentWindow?.postMessage({ type: 'moss-point-sticky', on: sticky }, '*');

  function clear(): void {
    clearTimeout(dropTimer);
    clickable = false;
    overlay.clear();
    hovered = [];
    pinned = [];
    pinKey = '';
    above.clear();
  }

  /** Remove what `drop` removes now, or, while the label has a second part to reach, after a grace. */
  function leave(drop: () => void): void {
    clearTimeout(dropTimer);
    if (clickable) dropTimer = setTimeout(drop, LABEL_GRACE_MS);
    else drop();
  }

  function drawLabel(root: HTMLElement, around: HTMLElement, text: string, origin: PreviewSourceTarget | null): HTMLElement {
    const label = document.createElement('div');
    label.className = 'moss-point-label';
    const name = document.createElement('span');
    name.className = 'moss-point-label-name';
    name.textContent = text;
    label.append(name);
    if (origin) {
      const second = document.createElement('button');
      second.type = 'button';
      second.className = 'moss-point-label-origin';
      second.textContent = originLabel(origin);
      second.addEventListener('pointerenter', () => clearTimeout(dropTimer));
      second.addEventListener('pointerleave', () => leave(clear));
      second.addEventListener('click', (e) => { e.stopPropagation(); host.bus.emit(POINT_OPEN, origin); clear(); });
      label.append(second);
      clickable = true;
    }
    root.append(label);
    // Above the outline, or below it when the frame's top edge is in the way; never past either side.
    const top = around.offsetTop - label.offsetHeight - LABEL_GAP;
    const left = Math.max(LABEL_GAP, Math.min(around.offsetLeft, root.clientWidth - label.offsetWidth - LABEL_GAP));
    Object.assign(label.style, { left: `${left}px`, top: `${top >= 0 ? top : around.offsetTop + around.offsetHeight + LABEL_GAP}px` });
    return label;
  }

  type Owner = { target: PreviewSourceTarget; rect: Box; style?: PointStyle | null };

  /** Outline `at` and, once its file's frontmatter is known, name it; the drawn elements are kept by `keep`. */
  function show(at: Owner, label: boolean, keep: (el: HTMLElement) => void, current: () => boolean): void {
    const drawn = overlay.outline(at.rect, 'moss-point-outline');
    const root = overlay.root!;
    keep(drawn);
    if (!label) return;
    const file = at.target.path ?? pageFile();
    void aboveIn(file).then((n) => {
      if (current() && overlay.root === root) keep(drawLabel(root, drawn, pointLabel(at.target, file, n), originTarget(at.target, at.style)));
    });
  }

  /** The pinned owner stays drawn, with its label, until another is pinned or the frame unpins. */
  function pin(at: Owner | null): void {
    const key = at ? JSON.stringify(at) : '';
    if (key === pinKey) return;
    pinKey = key;
    pinned.forEach((el) => el.remove());
    pinned = [];
    clickable = false;
    if (at) show(at, true, (el) => pinned.push(el), () => key === pinKey);
  }

  function hover(at: Owner | null, pinAt: Owner | null): void {
    const seq = ++hovers;
    clearTimeout(dropTimer);
    pin(pinAt);
    const drop = () => { hovers++; hovered.forEach((el) => el.remove()); hovered = []; };
    if (!at) {
      if (pinAt) drop();
      else leave(() => { clickable = false; drop(); });
      return;
    }
    hovered.forEach((el) => el.remove());
    hovered = [];
    // Under a pin the hover only outlines; the pinned label stays where it was drawn.
    if (!pinAt) clickable = false;
    show(at, !pinAt, (el) => hovered.push(el), () => seq === hovers);
  }

  function flash(rects: Box[]): void {
    for (const r of rects) {
      const el = overlay.outline(r, 'moss-point-flash');
      setTimeout(() => el.remove(), FLASH_MS);
    }
  }

  const onMessage = (e: MessageEvent) => {
    const data = e.data as { type?: unknown; on?: unknown; flash?: unknown; at?: unknown; pin?: unknown } | null;
    if (!fromFrame(e) || typeof data?.type !== 'string') return;
    switch (data.type) {
      case 'moss-point-request': above.clear(); sendSticky(); break;
      case 'moss-point':
        if (data.on === true && Array.isArray(data.flash)) flash(data.flash as Box[]);
        else leave(clear);
        break;
      case 'moss-point-hover': hover((data.at ?? null) as Owner | null, (data.pin ?? null) as Owner | null); break;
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
