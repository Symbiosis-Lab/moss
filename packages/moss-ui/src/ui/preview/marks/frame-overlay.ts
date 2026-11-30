/**
 * A layer the shell lays over the preview frame, for marks that must never be
 * drawn inside the previewed page: pointing's outline and label, reach's
 * outlines, the hero instruments. Boxes arrive in the frame's viewport and are
 * placed through the frame's zoom.
 */

import { translateIframePoint } from '../preview-context-menu';

export interface Box { left: number; top: number; width: number; height: number }

export interface FrameOverlay {
  /** The layer, placed where the frame is now, and how a frame box lands in it. */
  open(): { root: HTMLElement; place: (r: Box) => Box };
  /** An outline around a frame box; the stylesheet sets it off the element's edges. */
  outline(box: Box, className: string): HTMLElement;
  /** Whether the layer is up. */
  readonly root: HTMLElement | null;
  clear(): void;
}

export function frameOverlay(iframe: HTMLIFrameElement, className: string): FrameOverlay {
  let layer: HTMLElement | null = null;

  function open(): { root: HTMLElement; place: (r: Box) => Box } {
    const frame = iframe.getBoundingClientRect();
    if (!layer) {
      layer = document.createElement('div');
      layer.className = className;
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

  return {
    open,
    outline(box, cls) {
      const { root, place } = open();
      const el = document.createElement('div');
      el.className = cls;
      for (const [k, v] of Object.entries(place(box))) el.style.setProperty(`--${k}`, `${v}px`);
      root.append(el);
      return el;
    },
    get root() { return layer; },
    clear() {
      layer?.remove();
      layer = null;
    },
  };
}
