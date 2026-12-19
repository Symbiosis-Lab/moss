// The popover's body for a picture: the area every frame must keep in view, drawn on the picture,
// and each frame the page places the picture in, showing what it keeps. The windows come from the
// engine (`frame_area`), never from here; the line is written once, when the gesture ends.

import { isolateHistory } from '@codemirror/commands';
import type { EditorState } from '@codemirror/state';
import { ViewPlugin, type EditorView, type ViewUpdate } from '@codemirror/view';
import { extractImageTargets } from '@symbiosis-lab/moss-syntax/cm6';
import { engine } from '../../../../engine';
import type { Area, FrameKind, Framed, PagePicture } from '../../../../../engine.generated';
import type { Bus } from '../../../../host';
import { t } from '../../../../i18n/index';
import { embedAt } from '../embed-lines';
import type { AssetReferenceEnvelope } from '../../../asset-preview';
import { bustedAssetUrl } from '../../../source-asset-url';
import { areaOfPosition, heroAttrs, pictureFraming, pictureWithPosition, pictureWithWhole, pointOfPosition, type Point } from '../../image-position';
import {
  HERO_FRAME, HERO_FRAME_REQUEST, HERO_IMAGE_FOCUS, type HeroFrame, type HeroFrameRequest, type HeroImageFocus,
} from '../../../session/instrument-events';
import type { FileEventsCoordinator } from '../../../editor-file-events';
import type { PopoverBody, PopoverTarget } from './popover-shell';
import type { WidthFrame } from './width-frame';
import { factsAt, toolsFor } from './picture-tools';

export interface PictureBodyDeps {
  /** The pictures of the open page with the frames it places them in; a save still waiting is written first. */
  pictures(): Promise<PagePicture[]>;
  /** Calls back after each rebuild, until the returned function runs: the frames are the last build's, one behind an edit. */
  onRebuilt?(run: () => void): () => void;
  /** Where each frame of `ratios` shows `area`, and whether it cuts it. */
  frames(area: Area, imageRatio: number, ratios: number[]): Promise<Framed[]>;
  /**
   * The picture on the page the preview shows, named by its line: the ratio of the frame it is drawn in there, and a
   * position shown on it while the gesture lasts. `null` puts the page's own back; `held` keeps what a release wrote
   * until the rebuilt page shows it. Absent where nothing is previewed.
   */
  preview?: { ratio(line: number): Promise<number | null>; show(line: number, position: string | null, held?: boolean): void };
}

const PREVIEW_ANSWER_MS = 1000;

/** The preview through the shell, which can see it. */
export function busPreview(bus: Bus, path: () => string): NonNullable<PictureBodyDeps['preview']> {
  return {
    ratio: (line) => new Promise((resolve) => {
      const done = (ratio: number | null) => { off(); clearTimeout(timer); resolve(ratio); };
      const off = bus.on<HeroFrame>(HERO_FRAME, (f) => { if (f.line === line && f.height > 0) done(f.width / f.height); });
      const timer = setTimeout(() => done(null), PREVIEW_ANSWER_MS);
      bus.emit(HERO_FRAME_REQUEST, { path: path(), line } satisfies HeroFrameRequest);
    }),
    show: (line, position, held) => bus.emit(HERO_IMAGE_FOCUS, { path: path(), line, position, ...(held && { held }) } satisfies HeroImageFocus),
  };
}

/** The open page's pictures and the engine's frame computation. */
export function enginePictures(opts: { file(): string | null; saveNow?: () => Promise<unknown>; preview?: PictureBodyDeps['preview']; fileEvents?: FileEventsCoordinator }): PictureBodyDeps {
  return {
    preview: opts.preview,
    onRebuilt: (run) => opts.fileEvents?.onSitePromoted(run) ?? (() => {}),
    async pictures() {
      const file = opts.file();
      if (!file) return [];
      await opts.saveNow?.();
      const result = await engine.pageFacts(file);
      return result.status === 'ok' ? result.data.pictures : [];
    },
    async frames(area, imageRatio, ratios) {
      const result = await engine.frameArea(area, imageRatio, ratios);
      return result.status === 'ok' ? result.data : [];
    },
  };
}

/** The reference at `pos`: an embed, or the asset attribute of the fence opening on that line, spanning its whole `key=value`. */
export function pictureAt(state: EditorState, pos: number): { from: number; to: number; target: string; wiki?: boolean } | null {
  const embed = embedAt(state, pos);
  if (embed) return { from: embed.from, to: embed.to, target: embed.parts.target, wiki: embed.parts.syntax === 'wikilink-embed' };
  const line = state.doc.lineAt(pos);
  const ref = extractImageTargets(state).find((r) => r.attr && r.from >= line.from && r.to <= line.to);
  const attr = ref && heroAttrs(line.text).attrs.find((a) => line.from + a.from <= ref.from && ref.to <= line.from + a.to);
  return attr ? { from: line.from + attr.from, to: line.from + attr.to, target: ref.target } : null;
}

const FRAME_NAME: Record<FrameKind, Parameters<typeof t>[0]> = {
  hero_desktop: 'popover.picture.frame.hero_desktop',
  hero_phone: 'popover.picture.frame.hero_phone',
  listing_card: 'popover.picture.frame.listing_card',
  listing_card_narrow: 'popover.picture.frame.listing_card_narrow',
  listing_card_lead: 'popover.picture.frame.listing_card_lead',
  grid_cell: 'popover.picture.frame.grid_cell',
};

/** What is marked on the picture: nothing, a point (an older `focus:x%,y%`, or a name) or an area. */
type Framing = { point: Point } | { area: Area } | null;

const CENTRED: Area = { x: 25, y: 25, w: 50, h: 50 };
const STEP: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

function framingOf(word: string | null): Framing {
  const area = word && areaOfPosition(word);
  if (area) return { area };
  const point = word && pointOfPosition(word);
  return point ? { point } : null;
}

const wordOf = (f: NonNullable<Framing>): string =>
  'area' in f ? `focus:${f.area.x}%,${f.area.y}%,${f.area.w}%,${f.area.h}%` : `focus:${f.point.x}%,${f.point.y}%`;

const same = (a: Framing, b: Framing): boolean => (a && b ? wordOf(a) === wordOf(b) : a === b);

const el = (tag: string, cls: string, parent?: Element) => {
  const e = document.createElement(tag);
  e.className = cls;
  parent?.append(e);
  return e;
};

/**
 * What a release wrote, held on the previewed page until the rebuild shows it. An edit at or above the picture (an
 * undo, or typing that shifts its line) makes the held position wrong or its line stale, so it is let go and the
 * page's own shows until the rebuild. Owned by the view, not the body: a release can be followed by closing the popover.
 */
export const previewHold = ViewPlugin.fromClass(class {
  private held: { line: number; to: number; preview: NonNullable<PictureBodyDeps['preview']> } | null = null;

  constructor(private readonly view: EditorView) {}

  hold(line: number, preview: NonNullable<PictureBodyDeps['preview']>): void {
    this.held = { line, to: this.view.state.doc.line(line).to, preview };
  }

  update(u: ViewUpdate): void {
    const h = this.held;
    if (!h || !u.docChanged) return;
    let hit = false;
    for (const tr of u.transactions) {
      tr.changes.iterChangedRanges((fromA) => { if (fromA <= h.to) hit = true; });
      h.to = tr.changes.mapPos(h.to);
    }
    if (!hit) return;
    this.held = null;
    h.preview.show(h.line, null);
  }
});

/**
 * The picture on the previewed page while a gesture lasts: the ratio of its frame there, once the preview answers,
 * and the position shown on it. The gesture's end holds what it wrote until the page is rebuilt, or puts the page's own back.
 */
function livePreview(view: EditorView, preview: PictureBodyDeps['preview'], line: () => number | null) {
  let ratio: number | null = null;
  let shown: string | null = null;
  const at = line();
  if (preview && at) void preview.ratio(at).then((r) => { ratio = r; }, () => {});
  return {
    ratio: () => ratio,
    show(p: Point): void {
      const l = line();
      if (!preview || !l) return;
      shown = `${Math.round(p.x)}% ${Math.round(p.y)}%`;
      preview.show(l, shown);
    },
    end(wrote: boolean): void {
      const l = line();
      if (shown && preview && l) {
        preview.show(l, wrote ? shown : null, wrote || undefined);
        if (wrote) view.plugin(previewHold)?.hold(l, preview);
      }
      shown = null;
    },
  };
}

/** The stage is a slider only while the crop tool is there. */
function stageAttrs(stage: HTMLElement, on: boolean): void {
  const attrs: [string, string][] = [['tabindex', '0'], ['role', 'slider'], ['aria-label', t('popover.picture.stage_aria')], ['aria-valuemin', '0'], ['aria-valuemax', '100']];
  for (const [k, v] of attrs) if (on) stage.setAttribute(k, v); else stage.removeAttribute(k);
  if (!on) { stage.removeAttribute('aria-valuenow'); stage.removeAttribute('aria-valuetext'); }
}

/** What the picture's body was built from: a file replaced on disk has another token, and may have another shape. */
const fileKey = (file: AssetReferenceEnvelope['resolved']): string =>
  file ? `${bustedAssetUrl(file.request_url)}|${file.width}x${file.height}|${file.size_bytes}` : '';

/** The picture body, built again whenever the file under it is replaced: its ratio, its page facts and its frames all belong to one file, and a gesture on the old one ends without writing. */
export function pictureBody(
  view: EditorView, target: PopoverTarget, deps: PictureBodyDeps,
  envelope: () => AssetReferenceEnvelope | undefined, fallback: () => PopoverBody, widthFrame: () => WidthFrame | null,
): PopoverBody {
  const host = el('div', 'moss-picture-host');
  let built = '', inner: OnePicture | PopoverBody;
  const mount = (): void => {
    const doc = host.ownerDocument;
    // Focus inside the old body falls to the page when it goes: the popover takes it at once, the crop stage once the page facts make it focusable. Focus elsewhere stays.
    const panel = host.closest<HTMLElement>('.moss-popover');
    const had = host.contains(doc.activeElement);
    built = fileKey(envelope()?.resolved);
    inner = onePicture(view, target, deps, envelope, fallback, widthFrame, had ? panel ?? undefined : undefined);
    host.replaceChildren(inner.dom);
    if (had) panel?.focus({ preventScroll: true });
  };
  mount();
  return {
    dom: host,
    refresh: () => {
      if (fileKey(envelope()?.resolved) === built) { inner.refresh?.(); return; }
      if ('abandon' in inner) inner.abandon();
      inner.destroy?.();
      mount();
    },
    destroy: () => inner.destroy?.(),
  };
}

interface OnePicture extends PopoverBody { abandon(): void }

function onePicture(
  view: EditorView, target: PopoverTarget, deps: PictureBodyDeps,
  envelope: () => AssetReferenceEnvelope | undefined, fallback: () => PopoverBody, widthFrame: () => WidthFrame | null,
  refocus?: HTMLElement,
): OnePicture | PopoverBody {
  const file = envelope()?.resolved;
  if (!file?.mime_type.startsWith('image/')) return fallback();

  const dom = el('div', 'moss-picture');
  const stage = el('div', 'moss-picture-stage');
  const src = bustedAssetUrl(file.request_url);
  const img = el('img', 'moss-picture-img', stage) as HTMLImageElement;
  img.src = src;
  img.alt = '';
  img.draggable = false;
  const areaBox = el('div', 'moss-picture-area', stage);
  const dot = el('div', 'moss-picture-point', stage);
  const list = el('ul', 'moss-picture-frames');
  list.setAttribute('aria-label', t('popover.picture.frames_aria'));
  const wholeLabel = el('label', 'moss-picture-whole-label');
  const whole = el('input', 'moss-picture-whole', wholeLabel) as HTMLInputElement;
  whole.type = 'checkbox';
  wholeLabel.append(t('popover.picture.whole'));
  const facts = factsAt(view.state, target.from());
  const frame = facts && toolsFor(facts, 0).resize ? widthFrame() : null;
  frame?.content.append(stage);
  dom.append(frame ? frame.dom : stage, list, wholeLabel);
  frame?.sync();

  let picture: PagePicture | null = null;
  let rows: { li: HTMLElement; img: HTMLImageElement; cut: HTMLElement }[] = [];
  let written: Framing = null;
  let shown: Framing = null;
  let gesture: 'drag' | 'keys' | null = null;
  let anchor: Point = { x: 0, y: 0 };
  let gone = false, scheduled = false, answered = 0, cropOn = false;
  // The crop tool exists only for a picture the page crops, and only once the engine has said so.
  const setCrop = (on: boolean): void => { cropOn = on; stageAttrs(stage, on); for (const part of [wholeLabel, areaBox, dot]) part.hidden = !on; };
  setCrop(false);

  const pictureNow = () => {
    const found = pictureAt(view.state, target.from());
    return found && { from: found.from, to: found.to, md: view.state.doc.sliceString(found.from, found.to) };
  };
  const lineNow = () => { const found = pictureNow(); return found ? view.state.doc.lineAt(found.from).number : null; };
  const live = livePreview(view, deps.preview, lineNow);
  const showLive = (at: Point): void => { if (gesture) live.show(at); };
  const readDoc = () => {
    const found = pictureNow();
    const read = found ? pictureFraming(found.md) : { word: null, whole: false };
    written = framingOf(read.word);
    whole.checked = read.whole;
    list.classList.toggle('is-whole', read.whole);
  };
  const write = (md: string) => {
    const found = pictureNow();
    if (found && md !== found.md) view.dispatch({ changes: { from: found.from, to: found.to, insert: md }, userEvent: 'input.instrument', annotations: isolateHistory.of('full') });
  };

  const imageRatio = () => picture?.image_ratio || (file.width && file.height ? file.width / file.height : 1);

  const paintFrames = (at: Framed[] | null, at50: Point | null): void => {
    rows.forEach((row, i) => {
      const w = at?.[i];
      const pos = w ? { x: w.x, y: w.y } : at50 ?? { x: 50, y: 50 };
      row.img.style.objectPosition = `${pos.x}% ${pos.y}%`;
      if (w?.cut) row.li.dataset.cut = 'true'; else delete row.li.dataset.cut;
      row.cut.textContent = w?.cut ? t('popover.picture.cut') : '';
    });
  };

  // The engine is asked once per animation frame at most, for the latest area; an older answer is dropped.
  const ask = (): void => {
    if (scheduled || (!rows.length && !live.ratio())) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      if (gone || !picture || !shown || !('area' in shown)) return;
      const current = shown.area, mine = ++answered;
      const ratios = picture.frames.map((f) => f.ratio), previewRatio = live.ratio();
      if (previewRatio) ratios.push(previewRatio);
      void deps.frames(current, imageRatio(), ratios).then((out) => {
        if (gone || mine !== answered || out.length !== ratios.length) return;
        paintFrames(out.slice(0, rows.length), null);
        if (previewRatio) showLive(out[rows.length]);
      }, () => {});
    });
  };

  const paint = (): void => {
    if (!cropOn) return;
    const f = shown;
    const box = f && 'area' in f ? f.area : null;
    areaBox.hidden = !box;
    if (box) Object.assign(areaBox.style, { left: `${box.x}%`, top: `${box.y}%`, width: `${box.w}%`, height: `${box.h}%` });
    const point = f && 'point' in f ? f.point : null;
    dot.hidden = !point;
    if (point) Object.assign(dot.style, { left: `${point.x}%`, top: `${point.y}%` });
    stage.setAttribute('aria-valuenow', String(box?.x ?? point?.x ?? 0));
    stage.setAttribute('aria-valuetext', box ? `${box.x}% ${box.y}% ${box.w}% ${box.h}%` : point ? `${point.x}% ${point.y}%` : '');
    if (box) ask();
    else {
      answered++;
      paintFrames(null, point);
      if (point) showLive(point);
    }
  };

  const show = (next: Framing): void => { shown = next; paint(); };
  const reset = (): void => { gesture = null; live.end(false); readDoc(); show(written); };

  const commit = (): void => {
    const was = gesture;
    gesture = null;
    const found = was && !same(shown, written) ? pictureNow() : null;
    if (found && shown) write(pictureWithPosition(found.md, wordOf(shown)));
    live.end(!!found);
  };

  const at = (e: MouseEvent): Point => {
    const r = stage.getBoundingClientRect();
    return { x: clamp(Math.round(((e.clientX - r.left) / (r.width || 1)) * 100), 0, 100), y: clamp(Math.round(((e.clientY - r.top) / (r.height || 1)) * 100), 0, 100) };
  };
  const between = (a: Point, b: Point): Framing => {
    const w = Math.abs(b.x - a.x), h = Math.abs(b.y - a.y);
    return w > 0 && h > 0 ? { area: { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w, h } } : written;
  };

  stage.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || !cropOn) return;
    e.preventDefault();
    gesture = 'drag';
    anchor = at(e);
    stage.focus({ preventScroll: true });
    stage.setPointerCapture?.((e as PointerEvent).pointerId);
  });
  stage.addEventListener('pointermove', (e) => { if (gesture === 'drag') show(between(anchor, at(e))); });
  const release = (e: MouseEvent) => {
    if (gesture !== 'drag') return;
    show(between(anchor, at(e)));
    commit();
  };
  stage.addEventListener('pointerup', release);
  stage.addEventListener('pointercancel', () => { if (gesture === 'drag') reset(); });

  stage.addEventListener('keydown', (e) => {
    if (e.isComposing || !cropOn) return;
    if (e.key === 'Escape') {
      // With nothing in progress the key goes on to close the popover.
      if (!gesture) return;
      reset();
    } else if (e.key === 'Enter' && gesture === 'keys') {
      commit();
    } else if (STEP[e.key] && !e.ctrlKey && !e.metaKey) {
      const [dx, dy] = STEP[e.key], by = e.shiftKey ? 10 : 1;
      const base = shown ?? { area: CENTRED };
      if ('point' in base && e.altKey) return;
      gesture = 'keys';
      if ('point' in base) {
        show({ point: { x: clamp(base.point.x + dx * by, 0, 100), y: clamp(base.point.y + dy * by, 0, 100) } });
      } else {
        const a = base.area;
        show({ area: e.altKey
          ? { ...a, w: clamp(a.w + dx * by, 1, 100 - a.x), h: clamp(a.h + dy * by, 1, 100 - a.y) }
          : { ...a, x: clamp(a.x + dx * by, 0, 100 - a.w), y: clamp(a.y + dy * by, 0, 100 - a.h) } });
      }
    } else {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  });
  stage.addEventListener('blur', () => { if (gesture === 'keys') commit(); });

  whole.addEventListener('change', () => {
    const found = pictureNow();
    if (found) write(pictureWithWhole(found.md, whole.checked));
  });

  const build = (found: PagePicture | null): void => {
    picture = found;
    list.replaceChildren();
    rows = (found?.frames ?? []).map((frame) => {
      const li = el('li', 'moss-picture-frame', list);
      li.dataset.frame = frame.label;
      const window = el('div', 'moss-picture-window', li);
      window.style.aspectRatio = String(frame.ratio);
      const thumb = el('img', 'moss-picture-thumb', window) as HTMLImageElement;
      thumb.src = src;
      thumb.alt = '';
      el('span', 'moss-picture-frame-name', li).textContent = t(FRAME_NAME[frame.label]);
      const cut = el('span', 'moss-picture-cut', li);
      return { li, img: thumb, cut };
    });
    setCrop(!!facts && toolsFor(facts, rows.length).crop);
    if (refocus && cropOn && stage.ownerDocument.activeElement === refocus) stage.focus({ preventScroll: true });
    list.hidden = !rows.length || !cropOn;
    paint();
  };

  list.hidden = true;
  readDoc();
  show(written);
  const load = (): void => {
    const ask = deps.pictures();
    void ask.then((all) => { if (!gone) build(all.find((p) => file.absolute_path.endsWith(`/${p.src}`)) ?? null); }, () => { if (!gone) build(null); });
  };
  load();
  // The engine lists the pictures of the last build: a hero typed a moment ago has no frame until that build lands, so ask again then.
  const unlisten = deps.onRebuilt?.(() => { if (!gesture) load(); });

  return {
    dom,
    refresh: () => { frame?.sync(); if (!gesture) { readDoc(); show(written); } },
    abandon: () => { gesture = null; live.end(false); },
    destroy: () => { gone = true; unlisten?.(); frame?.destroy(); if (gesture === 'keys') commit(); },
  };
}
