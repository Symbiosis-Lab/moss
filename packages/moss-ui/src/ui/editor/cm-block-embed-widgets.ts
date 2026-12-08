// Block embed widgets: the WidgetType classes `cm-block-embeds.ts` places — the image
// and player drawn below an embed's own source line. Each takes
// everything it needs as constructor arguments and never imports `cm-block-embeds.ts`
// (which imports this file), so the pair stays acyclic: the two callback/resolver
// types the widgets share live here and are re-read by the block-embed field.

import { EditorView, WidgetType } from '@codemirror/view';
import { imageNodeAtWidget } from '@symbiosis-lab/moss-syntax/cm6';
import { createResizeController, type ResizeController } from './cm-resize-controller';
import { isFollowChord } from './cm-link-nav';
import {
  imageRowHeight, imageCapWidth, imageDisplayWidth, editorColumnWidth, refreshEditorColumnWidth,
  mediaRowHeight, recordVideoAspect, IMAGE_HEIGHT_CAP, COMPACT_IMAGE_HEIGHT_CAP, type MediaRowShape,
} from './block-row-height';
import { t } from "../i18n/index";
import { count as diagCount } from "../lib/diag";

export type ResolveImageFn = (target: string) => {
  url: string;
  srcset?: string;
  width?: number;
  height?: number;
} | undefined;
export type SetImageWidthFn = (from: number, to: number, width: string | null) => void;

// ── Block widgets: image, media — drawn below the source line ────────

/**
 * Block-level image widget placed in the gap AFTER the source line via
 * `Decoration.widget({ block: true, side: 1 })` anchored at the line-END
 * boundary. Ported from cm-live-preview.ts:525-699. It replaces nothing: the
 * source line stays on screen as text and this renders the picture below it,
 * so a caret walks through every character of the source.
 *
 * The widget deliberately carries NO absolute document positions: `eq()`
 * excludes positions so edits above the image reuse the DOM (no <img> flash).
 * The resize commit resolves the Image node fresh at gesture time via
 * `imageNodeAtWidget`; `intraLineOffset` (the node's offset within its source
 * line, captured at build) survives edits above the line and disambiguates
 * multiple images on one line.
 */
export interface ImageBlockWidgetOptions {
  url: string;
  /** The built rungs to choose from, used only with both intrinsic dimensions. */
  srcset?: string;
  alt: string;
  intrinsicWidth?: number;
  intrinsicHeight?: number;
  intraLineOffset: number;
  width?: string;
  onSetWidth?: SetImageWidthFn;
  /** Set when the embed is the entire text of a link (`[![[x.png]]](/u)`): the
   *  rendered image is ONE clickable unit (the source line keeps its `[` and
   *  `](url)` as text). */
  link?: { href: string };
  /** Cmd/Ctrl+click handler for a linked embed. */
  onNavigate?: (href: string) => void;
  /** Drawn small, with no width of its own: the picture of a line that is structure. */
  compact?: boolean;
}

export class ImageBlockWidget extends WidgetType {
  private rc: ResizeController | null = null;

  private readonly url: string;
  private readonly srcset: string | undefined;
  private readonly alt: string;
  private readonly intrinsicWidth: number | undefined;
  private readonly intrinsicHeight: number | undefined;
  private readonly intraLineOffset: number;
  private readonly width: string | undefined;
  private readonly onSetWidth: SetImageWidthFn | undefined;
  private readonly link: { href: string } | undefined;
  private readonly onNavigate: ((href: string) => void) | undefined;
  private readonly heightCap: number;

  constructor(opts: ImageBlockWidgetOptions) {
    super();
    this.url = opts.url;
    this.srcset = opts.srcset;
    this.alt = opts.alt;
    this.intrinsicWidth = opts.intrinsicWidth;
    this.intrinsicHeight = opts.intrinsicHeight;
    this.intraLineOffset = opts.intraLineOffset;
    this.width = opts.compact ? undefined : opts.width;
    this.onSetWidth = opts.compact ? undefined : opts.onSetWidth;
    this.heightCap = opts.compact ? COMPACT_IMAGE_HEIGHT_CAP : IMAGE_HEIGHT_CAP;
    this.link = opts.link;
    this.onNavigate = opts.onNavigate;
  }

  // `width` MUST be part of identity: without it CM6 reuses the old widget DOM
  // when only the width token changes, so a resize would not repaint. `href`
  // likewise — editing only the URL must not reuse DOM carrying a stale
  // tooltip and a stale navigation target. `srcset` too: a rung the build
  // just finished must reach the <img>.
  eq(other: ImageBlockWidget): boolean {
    return other.url === this.url && other.srcset === this.srcset && other.alt === this.alt
      && other.width === this.width && other.heightCap === this.heightCap
      && other.link?.href === this.link?.href;
  }

  get estimatedHeight(): number {
    return imageRowHeight(this.intrinsicWidth, this.intrinsicHeight, this.width, editorColumnWidth(), this.heightCap);
  }

  toDOM(view?: EditorView): HTMLElement {
    refreshEditorColumnWidth(view?.contentDOM);

    const outer = document.createElement('div');
    outer.className = 'cm-lp-image-row';

    const wrapper = document.createElement('div');
    wrapper.className = 'cm-lp-image-block';
    if (this.width) {
      wrapper.style.width = this.width;
    }
    if (this.intrinsicWidth && this.intrinsicHeight) {
      const cap = imageCapWidth(this.intrinsicWidth, this.intrinsicHeight, this.heightCap);
      wrapper.style.maxWidth = `${Math.round(
        this.width ? cap : Math.min(this.intrinsicWidth, cap)
      )}px`;
      wrapper.style.aspectRatio = `${this.intrinsicWidth} / ${this.intrinsicHeight}`;
    } else if (this.heightCap !== IMAGE_HEIGHT_CAP) {
      wrapper.style.maxWidth = `${this.heightCap}px`;
    }

    const img = document.createElement('img');
    img.className = 'cm-lp-image';
    img.alt = this.alt;
    img.style.cssText = 'width:100%;height:auto;display:block;';

    const onLoad = () => {
      diagCount('cm.img.load');
      const unsized = !this.width && !(this.intrinsicWidth && this.intrinsicHeight);
      if (unsized) {
        diagCount('cm.img.load.unsized');
        try { view?.requestMeasure(); } catch (_) {}
      }
    };

    if (this.srcset && this.intrinsicWidth && this.intrinsicHeight) {
      // The width at this toDOM; a later divider drag does not re-run toDOM,
      // so `sizes` keeps this value until the widget is rebuilt.
      img.sizes = `${Math.round(imageDisplayWidth(this.intrinsicWidth, this.intrinsicHeight, this.width, editorColumnWidth(), this.heightCap))}px`;
      img.srcset = this.srcset;
    }
    img.src = this.url;
    img.onload = onLoad;
    wrapper.appendChild(img);

    if (this.onSetWidth) {
      this.rc = createResizeController({
        wrapper,
        getContentWidth: () =>
          outer.getBoundingClientRect().width ||
          Math.max((view?.contentDOM?.offsetWidth ?? 600) - 56, 120),
        onCommit: (w) => {
          if (!view) return;
          const node = imageNodeAtWidget(view, outer, this.intraLineOffset);
          if (node) this.onSetWidth!(node.from, node.to, w);
        },
      });
      wrapper.appendChild(this.rc.handle);
    }

    if (this.link) {
      const href = this.link.href;
      wrapper.classList.add('cm-lp-image-block--linked', 'cm-link-clickable');
      wrapper.addEventListener('click', (e: MouseEvent) => {
        if (!isFollowChord(e)) return;
        e.preventDefault();
        e.stopPropagation();
        this.onNavigate?.(href);
      });
    }

    outer.appendChild(wrapper);
    return outer;
  }

  destroy() {
    if (this.rc) { this.rc.destroy(); this.rc = null; }
  }

  ignoreEvent() { return false; }
}

/** A native player for a resolved video or audio file, with the width handle. */
export interface MediaEmbedBlockWidgetOptions {
  kind: MediaRowShape;
  target: string;
  intraLineOffset: number;
  onSetWidth: (from: number, to: number, w: string | null) => void;
  width?: string;
  src: string;
}

export class MediaEmbedBlockWidget extends WidgetType {
  private rc: ResizeController | null = null;

  private readonly kind: MediaRowShape;
  private readonly target: string;
  private readonly intraLineOffset: number;
  private readonly onSetWidth: (from: number, to: number, w: string | null) => void;
  private readonly width: string | undefined;
  private readonly src: string;

  constructor(opts: MediaEmbedBlockWidgetOptions) {
    super();
    this.kind = opts.kind;
    this.target = opts.target;
    this.intraLineOffset = opts.intraLineOffset;
    this.onSetWidth = opts.onSetWidth;
    this.width = opts.width;
    this.src = opts.src;
  }

  eq(other: MediaEmbedBlockWidget): boolean {
    return other.kind === this.kind
      && other.target === this.target
      && other.src === this.src
      && other.width === this.width;
  }

  get estimatedHeight(): number {
    return mediaRowHeight(this.kind, {
      src: this.src,
      widthToken: this.width,
      columnWidth: editorColumnWidth(),
    });
  }

  toDOM(view?: EditorView): HTMLElement {
    const outer = document.createElement('div');
    outer.className = 'cm-lp-image-row';

    const wrapper = document.createElement('div');
    wrapper.className = 'cm-media-embed-player';
    if (this.width) wrapper.style.width = this.width;

    if (this.kind === 'video') {
      const video = document.createElement('video');
      video.className = 'cm-media-embed-video';
      video.controls = true;
      video.preload = 'metadata';
      video.src = this.src;
      const src = this.src;
      video.addEventListener(
        'loadedmetadata',
        () => recordVideoAspect(src, video.videoWidth, video.videoHeight),
        { once: true },
      );
      wrapper.appendChild(video);
    } else {
      const audio = document.createElement('audio');
      audio.className = 'cm-media-embed-audio';
      audio.controls = true;
      audio.preload = 'metadata';
      audio.src = this.src;
      wrapper.appendChild(audio);
    }

    this.rc = createResizeController({
      wrapper,
      getContentWidth: () =>
        outer.getBoundingClientRect().width ||
        Math.max((view?.contentDOM?.offsetWidth ?? 600) - 56, 120),
      onCommit: (w) => {
        if (!view) return;
        const node = imageNodeAtWidget(view, outer, this.intraLineOffset);
        if (node) this.onSetWidth(node.from, node.to, w);
      },
      ariaLabel: t('editmisc.resize_embed'),
      classPrefix: 'cm-lp-image',
    });
    wrapper.appendChild(this.rc.handle);

    outer.appendChild(wrapper);
    return outer;
  }

  destroy() {
    if (this.rc) { this.rc.destroy(); this.rc = null; }
  }

  ignoreEvent() { return false; }
}
