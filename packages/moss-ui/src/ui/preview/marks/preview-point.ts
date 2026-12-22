/**
 * The shell's half of pointing at the page. The frame finds what is under the
 * pointer and walks it (the bridge's `point.ts`); this draws the outline, the
 * label naming the thing and its source line in a layer
 * above the frame, so the previewed page stays the published one.
 * A pick goes to the editor through `EditorLink`, as a caret on the line, and
 * pins the label on the picked element: a hover label cannot be reached, a
 * pinned one can, and its second part is the only part that takes the pointer.
 *
 * Whether pointing is available at all lives here, one per window like the
 * preview: the frame forgets it with every document and asks again.
 */

import { engine } from '../../engine';
import { CARET_LINE, POINT_RELEASE, type CaretLine } from '../../editor/session/instrument-events';
import { host } from '../../host';
import { t } from '../../i18n/index';
import { THEME_STYLE_PATH, fileName, sourceKind, type PreviewSourceTarget, type SourceKind } from '../preview-context-menu';
import { frameOverlay, type Box } from './frame-overlay';

let editorOpen = false;
let available = false;
const availableListeners = new Set<(on: boolean) => void>();

export function setPointAvailable(open: boolean, previewFeatures = false): void {
  const inspect = open && previewFeatures;
  if (open === editorOpen && inspect === available) return;
  editorOpen = open;
  available = inspect;
  availableListeners.forEach((listener) => listener(open));
}

export const isPointAvailable = (): boolean => available;

function onPointAvailable(listener: (on: boolean) => void): () => void {
  availableListeners.add(listener);
  return () => availableListeners.delete(listener);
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
  /** The pinned owner's marks: its outline, and its label once the file's frontmatter is known. */
  let pinned: { key: string; rect: string; outline: HTMLElement; label: HTMLElement | null; secondPart: boolean } | null = null;
  let hovers = 0;
  let dropTimer: ReturnType<typeof setTimeout> | undefined;
  // Per document: a rebuild can change a file's frontmatter.
  const above = new Map<string, Promise<number>>();
  const aboveIn = (file: string | null): Promise<number> => {
    if (!file) return Promise.resolve(0);
    if (!above.has(file)) above.set(file, linesAbove(file).catch(() => 0));
    return above.get(file)!;
  };

  const fromFrame = (e: MessageEvent) => e.source !== null && e.source === iframe.contentWindow;
  const sendAvailable = () => iframe.contentWindow?.postMessage({ type: 'moss-point-available', on: available, editorOpen }, '*');
  // Save and refresh can arrive in either order. Undoing a line break can
  // leave the preview unchanged, so a later gesture may check it directly.
  let pending: (CaretLine & { refreshed: boolean }) | null = null;
  const sendCaret = ({ path, line }: CaretLine) => {
    const file = pageFile();
    if (!editorOpen || !file) return;
    iframe.contentWindow?.postMessage({ type: 'moss-point-line', line, ...(line !== null && path !== file && { file: path }) }, '*');
  };
  let checkId = 0;
  function caret(at: CaretLine): void {
    if (!editorOpen) return;
    if (at.pending === 'saved') {
      if (pending?.path === at.path && pending.pending === 'editing') {
        pending.pending = 'saved';
        if (pending.refreshed) checkRenderedLine();
      }
      return;
    }
    checkId++;
    if (at.pending === 'editing') {
      pending = { ...at, refreshed: false };
      sendCaret(at);
    } else if (pending?.path === at.path) {
      pending.line = at.line;
      pending.text = at.text;
      if (pending.pending === 'saved' && at.line !== null) checkRenderedLine();
    } else {
      pending = null;
      sendCaret(at);
    }
  }
  function refreshed(): void {
    if (!pending) return;
    pending.refreshed = true;
    if (pending.pending === 'saved') checkRenderedLine();
  }
  function checkRenderedLine(): void {
    if (!pending?.line || pending.path !== pageFile()) {
      pending = null;
      return;
    }
    // An earlier build can arrive after save. Ask for rendered text so the
    // source itself never has to be posted to a page running site scripts.
    iframe.contentWindow?.postMessage({ type: 'moss-point-check', line: pending.line, id: ++checkId }, '*');
  }
  function checked(id: unknown, text: unknown): void {
    if (id !== checkId || pending?.pending !== 'saved' || !pending.line || pending.path !== pageFile() || typeof text !== 'string') return;
    const expected = pending.text?.replace(/^\s*(?:#{1,6}|>|[-*+]|\d+[.)])\s+/, '').trim().replace(/\s+/g, ' ');
    const actual = text.trim().replace(/\s+/g, ' ');
    if (!expected || expected !== actual) return;
    sendCaret(pending);
    // One matching line cannot vouch for other addresses before a refresh.
    if (pending.refreshed) pending = null;
    else pending.line = null;
  }

  function clear(): void {
    clearTimeout(dropTimer);
    hovers++;
    overlay.clear();
    hovered = [];
    pinned = null;
    above.clear();
  }

  /** Remove what `drop` removes now, or, while the pinned label has a second part to reach, after a grace. */
  function leave(drop: () => void): void {
    clearTimeout(dropTimer);
    if (pinned?.secondPart) dropTimer = setTimeout(drop, LABEL_GRACE_MS);
    else drop();
  }

  /** The label above the outline, or below it when the frame's top edge is in the way; never past either side. */
  function placeLabel(label: HTMLElement, around: HTMLElement): void {
    const root = overlay.root!;
    const top = around.offsetTop - label.offsetHeight - LABEL_GAP;
    const left = Math.max(LABEL_GAP, Math.min(around.offsetLeft, root.clientWidth - label.offsetWidth - LABEL_GAP));
    Object.assign(label.style, { left: `${left}px`, top: `${top >= 0 ? top : around.offsetTop + around.offsetHeight + LABEL_GAP}px` });
  }

  /** The label's first part, and for a pinned label its second, the one place the layer takes the pointer. */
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
    }
    root.append(label);
    placeLabel(label, around);
    return label;
  }

  type Owner = { target: PreviewSourceTarget; rect: Box; style?: PointStyle | null };

  /** Once `at`'s file's frontmatter is known, hand `label` the label drawn around `drawn`. */
  function name(at: Owner, drawn: HTMLElement, origin: PreviewSourceTarget | null, label: ((el: HTMLElement) => void) | null, current: () => boolean): void {
    const root = overlay.root!;
    if (label) {
      const file = at.target.path ?? pageFile();
      void aboveIn(file).then((n) => {
        if (current() && overlay.root === root) label(drawLabel(root, drawn, pointLabel(at.target, file, n), origin));
      });
    }
  }

  /**
   * The pinned owner stays drawn, with its label and the label's second part,
   * until another is pinned or the frame unpins. The same owner scrolled only
   * moves its outline and label; the second part is not rebuilt.
   */
  function pin(at: Owner | null): void {
    if (!at) {
      pinned?.outline.remove();
      pinned?.label?.remove();
      pinned = null;
      return;
    }
    const key = JSON.stringify([at.target, at.style]);
    const rect = JSON.stringify(at.rect);
    if (pinned?.key === key) {
      if (pinned.rect === rect) return;
      overlay.move(pinned.outline, at.rect);
      pinned.rect = rect;
      if (pinned.label) placeLabel(pinned.label, pinned.outline);
      return;
    }
    pinned?.outline.remove();
    pinned?.label?.remove();
    const origin = originTarget(at.target, at.style);
    const outline = overlay.outline(at.rect, 'moss-point-outline');
    const mine = { key, rect, outline, label: null as HTMLElement | null, secondPart: origin !== null };
    pinned = mine;
    name(at, outline, origin, (el) => { mine.label = el; }, () => pinned === mine);
  }

  function hover(at: Owner | null, pinAt: Owner | null): void {
    const seq = ++hovers;
    clearTimeout(dropTimer);
    pin(pinAt);
    hovered.forEach((el) => el.remove());
    hovered = [];
    // Under a pin the hover only outlines; the pinned label stays where it was drawn.
    if (at) {
      const outline = overlay.outline(at.rect, 'moss-point-outline');
      hovered.push(outline);
      name(at, outline, null, pinAt ? null : (el) => hovered.push(el), () => seq === hovers);
    }
  }

  const release = () => {
    if (available) iframe.contentWindow?.postMessage({ type: 'moss-point-release' }, '*');
  };
  const onKeyUp = (e: KeyboardEvent) => { if (e.key === 'Alt') release(); };
  const onMessage = (e: MessageEvent) => {
    const data = e.data as { type?: unknown; on?: unknown; at?: unknown; pin?: unknown; id?: unknown; text?: unknown } | null;
    if (!fromFrame(e) || typeof data?.type !== 'string') return;
    switch (data.type) {
      case 'moss-point-request': above.clear(); sendAvailable(); refreshed(); break;
      case 'moss-morph-applied': refreshed(); break;
      case 'moss-point-checked': checked(data.id, data.text); break;
      case 'moss-source-target':
      case 'moss-point-pick': if (pending) pending.line = null; break;
      case 'moss-point':
        if (!data.on) leave(clear);
        break;
      case 'moss-point-hover': hover((data.at ?? null) as Owner | null, (data.pin ?? null) as Owner | null); break;
      case 'moss-navigation': clear(); break;
    }
  };
  window.addEventListener('message', onMessage);
  window.addEventListener('resize', clear);
  window.addEventListener('keyup', onKeyUp, true);
  const offRelease = host.bus.on(POINT_RELEASE, release);
  const offAvailable = onPointAvailable(on => { if (!on) pending = null; sendAvailable(); });
  const offCaret = host.bus.on<CaretLine>(CARET_LINE, caret);

  return {
    destroy: () => {
      window.removeEventListener('message', onMessage);
      window.removeEventListener('resize', clear);
      window.removeEventListener('keyup', onKeyUp, true);
      offRelease();
      offAvailable();
      offCaret();
      clear();
    },
  };
}
