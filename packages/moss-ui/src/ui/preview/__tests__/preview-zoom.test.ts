/**
 * Tests for preview-zoom.ts
 * Covers step math, persistence, and iframe transform application.
 */
import { describe, it, expect, beforeEach } from 'vitest';
import {
  PREVIEW_ZOOM_STEPS,
  PREVIEW_ZOOM_DEFAULT,
  stepZoom,
  loadPreviewZoom,
  savePreviewZoom,
  applyZoomToIframe,
  PreviewZoomController,
} from '../preview-zoom';

// ── stepZoom ──────────────────────────────────────────────────────────────────

describe('stepZoom', () => {
  it('returns default on delta=0 regardless of current factor', () => {
    expect(stepZoom(0.8, 0)).toBe(PREVIEW_ZOOM_DEFAULT);
    expect(stepZoom(1.5, 0)).toBe(PREVIEW_ZOOM_DEFAULT);
    expect(stepZoom(1.0, 0)).toBe(PREVIEW_ZOOM_DEFAULT);
  });

  it('steps up from default (1.0) to next step', () => {
    const result = stepZoom(1.0, 1);
    const defaultIdx = PREVIEW_ZOOM_STEPS.indexOf(1.0);
    expect(result).toBe(PREVIEW_ZOOM_STEPS[defaultIdx + 1]);
  });

  it('steps down from default (1.0) to previous step', () => {
    const result = stepZoom(1.0, -1);
    const defaultIdx = PREVIEW_ZOOM_STEPS.indexOf(1.0);
    expect(result).toBe(PREVIEW_ZOOM_STEPS[defaultIdx - 1]);
  });

  it('clamps at the minimum step (0.8)', () => {
    expect(stepZoom(0.8, -1)).toBe(PREVIEW_ZOOM_STEPS[0]);
  });

  it('clamps at the maximum step (1.5)', () => {
    const max = PREVIEW_ZOOM_STEPS[PREVIEW_ZOOM_STEPS.length - 1];
    expect(stepZoom(max, 1)).toBe(max);
  });

  it('stepping up through all steps produces the full ascending sequence', () => {
    let factor = PREVIEW_ZOOM_DEFAULT;
    const visited: number[] = [factor];
    for (let i = 0; i < PREVIEW_ZOOM_STEPS.length; i++) {
      const next = stepZoom(factor, 1);
      if (next === factor) break;
      visited.push(next);
      factor = next;
    }
    // Every step above the default index should have been visited.
    const defaultIdx = PREVIEW_ZOOM_STEPS.indexOf(PREVIEW_ZOOM_DEFAULT);
    expect(visited.length).toBe(PREVIEW_ZOOM_STEPS.length - defaultIdx);
  });

  it('stepping down through all steps produces the full descending sequence', () => {
    let factor = PREVIEW_ZOOM_DEFAULT;
    const visited: number[] = [factor];
    for (let i = 0; i < PREVIEW_ZOOM_STEPS.length; i++) {
      const next = stepZoom(factor, -1);
      if (next === factor) break;
      visited.push(next);
      factor = next;
    }
    const defaultIdx = PREVIEW_ZOOM_STEPS.indexOf(PREVIEW_ZOOM_DEFAULT);
    expect(visited.length).toBe(defaultIdx + 1);
  });

  it('snaps an out-of-table factor to the nearest step then advances', () => {
    // 1.05 is between 1.0 and 1.1; nearest = 1.0; +1 → 1.1
    const result = stepZoom(1.05, 1);
    expect(result).toBe(1.1);
  });
});

// ── persistence ───────────────────────────────────────────────────────────────

describe('loadPreviewZoom / savePreviewZoom', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('returns default when nothing is stored', () => {
    expect(loadPreviewZoom()).toBe(PREVIEW_ZOOM_DEFAULT);
  });

  it('round-trips a non-default factor', () => {
    savePreviewZoom(1.25);
    expect(loadPreviewZoom()).toBe(1.25);
  });

  it('removes the key when saving default (1.0)', () => {
    savePreviewZoom(0.8);
    savePreviewZoom(PREVIEW_ZOOM_DEFAULT);
    expect(localStorage.getItem('moss-preview-zoom')).toBeNull();
    expect(loadPreviewZoom()).toBe(PREVIEW_ZOOM_DEFAULT);
  });

  it('returns default for corrupt stored value', () => {
    localStorage.setItem('moss-preview-zoom', 'NaN');
    expect(loadPreviewZoom()).toBe(PREVIEW_ZOOM_DEFAULT);
  });
});


function makeIframe(): HTMLIFrameElement {
  return document.createElement('iframe');
}

const zoomOf = (iframe: HTMLIFrameElement) => iframe.style.getPropertyValue('--moss-preview-zoom');

describe('applyZoomToIframe', () => {
  it('hands every non-default step to the stylesheet as --moss-preview-zoom', () => {
    const iframe = makeIframe();
    for (const factor of PREVIEW_ZOOM_STEPS.filter(f => f !== PREVIEW_ZOOM_DEFAULT)) {
      applyZoomToIframe(iframe, factor);
      expect(zoomOf(iframe)).toBe(String(factor));
    }
  });

  it('removes the property at 100%, so the stylesheet draws no transform', () => {
    const iframe = makeIframe();
    applyZoomToIframe(iframe, 0.8);
    applyZoomToIframe(iframe, PREVIEW_ZOOM_DEFAULT);
    expect(zoomOf(iframe)).toBe('');
    expect(iframe.getAttribute('style') ?? '').toBe('');
  });
});

describe('PreviewZoomController', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('starts at the persisted factor and applies it at once', () => {
    savePreviewZoom(1.25);
    const iframe = makeIframe();
    const ctrl = new PreviewZoomController(iframe);
    expect(ctrl.getFactor()).toBe(1.25);
    expect(zoomOf(iframe)).toBe('1.25');
  });

  it('steps up, down and back to 100%', () => {
    const iframe = makeIframe();
    const ctrl = new PreviewZoomController(iframe);
    ctrl.step(1);
    expect(zoomOf(iframe)).toBe('1.1');
    ctrl.step(-1);
    ctrl.step(-1);
    expect(zoomOf(iframe)).toBe('0.9');
    ctrl.step(0);
    expect(ctrl.getFactor()).toBe(PREVIEW_ZOOM_DEFAULT);
    expect(zoomOf(iframe)).toBe('');
  });

  it('persists factor to localStorage on step', () => {
    const iframe = makeIframe();
    const ctrl = new PreviewZoomController(iframe);
    ctrl.step(1);
    expect(loadPreviewZoom()).toBe(ctrl.getFactor());
  });

  it('destroy clears the zoom', () => {
    const iframe = makeIframe();
    const ctrl = new PreviewZoomController(iframe);
    ctrl.step(1);
    ctrl.destroy();
    expect(zoomOf(iframe)).toBe('');
  });

  it('handles null iframe without throwing', () => {
    const ctrl = new PreviewZoomController(null);
    expect(() => ctrl.step(1)).not.toThrow();
    expect(() => ctrl.destroy()).not.toThrow();
  });
});
