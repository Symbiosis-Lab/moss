/**
 * Layout Step Definitions
 *
 * Steps for verifying the preview webview layout is correct on initial load.
 * These tests catch bugs where the webview is offset or doesn't fill the window.
 */

import { Then, When } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import { reopenEditorPanel, switchToEditorWindow, switchToMainWindow } from './file-tree-sash.steps.js';

/**
 * Get preview webview position using Tauri API
 */
async function getPreviewPosition(): Promise<{ x: number; y: number } | null> {
  return await browser.execute(async () => {
    try {
      const win = window as any;
      if (win.__TAURI__?.webview?.Webview) {
        const { Webview } = win.__TAURI__.webview;
        const webview = await Webview.getByLabel('preview');
        if (webview) {
          const pos = await webview.position();
          return { x: pos.x, y: pos.y };
        }
      }
      return null;
    } catch (e) {
      console.error('[Layout] Error getting preview position:', e);
      return null;
    }
  });
}

/**
 * Get preview webview size using Tauri API
 */
async function getPreviewSize(): Promise<{ width: number; height: number } | null> {
  return await browser.execute(async () => {
    try {
      const win = window as any;
      if (win.__TAURI__?.webview?.Webview) {
        const { Webview } = win.__TAURI__.webview;
        const webview = await Webview.getByLabel('preview');
        if (webview) {
          const size = await webview.size();
          return { width: size.width, height: size.height };
        }
      }
      return null;
    } catch (e) {
      console.error('[Layout] Error getting preview size:', e);
      return null;
    }
  });
}

// Step: Then the preview webview should be at position 0,0
Then('the preview webview should be at position {int},{int}', async function (expectedX: number, expectedY: number) {
  const position = await getPreviewPosition();

  console.log(`[Layout] Preview webview position: ${JSON.stringify(position)}`);

  expect(position).not.toBeNull();
  expect(position!.x).toBe(expectedX);
  expect(position!.y).toBe(expectedY);
});

// Step: Then the preview webview size should be positive
Then('the preview webview size should be positive', async function () {
  const previewSize = await getPreviewSize();

  console.log(`[Layout] Preview size: ${JSON.stringify(previewSize)}`);

  expect(previewSize).not.toBeNull();
  // Verify the webview has a reasonable size (not zero or negative)
  expect(previewSize!.width).toBeGreaterThan(0);
  expect(previewSize!.height).toBeGreaterThan(0);
});

/**
 * Get the visual bounding rect of the document body.
 * This catches visual offset bugs that the Tauri API might miss.
 */
async function getBodyBoundingRect(): Promise<{ x: number; y: number; width: number; height: number } | null> {
  return await browser.execute(() => {
    try {
      const body = document.body;
      if (body) {
        const rect = body.getBoundingClientRect();
        return { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
      }
      return null;
    } catch (e) {
      console.error('[Layout] Error getting body bounding rect:', e);
      return null;
    }
  });
}

// Step: Then the content should start at the left edge of the window
Then('the content should start at the left edge of the window', async function () {
  const bodyRect = await getBodyBoundingRect();

  console.log(`[Layout] Body bounding rect: ${JSON.stringify(bodyRect)}`);

  expect(bodyRect).not.toBeNull();
  // The body should start at x=0 (no gap on the left)
  // Allow small tolerance for potential browser chrome
  expect(bodyRect!.x).toBeLessThanOrEqual(5);
});

/**
 * Measure the nav pill's center relative to the preview area midpoint.
 *
 * Layout invariant: elements that
 * are "centered in the preview" use --moss-safe-center-x = calc(50% -
 * control-column-width/2). The nav pill is absolutely positioned at that
 * location and centered on itself via translateX(-50%), so its visual
 * center equals (window_width - control_column_width) / 2.
 *
 * If this ever drifts, something has been added to the titlebar or the
 * control column's width has changed without updating the token.
 */
async function getNavPillCenterVsPreview(): Promise<{
  navPillCenterX: number;
  previewMidpointX: number;
  deltaPx: number;
  windowWidth: number;
  controlColumnWidth: number;
} | null> {
  return await browser.execute(() => {
    try {
      const navPill = document.querySelector('.moss-nav-pill') as HTMLElement | null;
      if (!navPill) {
        console.error('[Layout] .moss-nav-pill not found');
        return null;
      }
      const pillRect = navPill.getBoundingClientRect();
      const navPillCenterX = pillRect.left + pillRect.width / 2;

      // Resolve --moss-control-column-width at runtime (it's a calc(), so
      // read it from a throwaway element's computed width rather than
      // parsing the calc expression).
      const probe = document.createElement('div');
      probe.style.cssText = 'position:absolute;width:var(--moss-control-column-width);visibility:hidden;pointer-events:none;';
      document.body.appendChild(probe);
      const controlColumnWidth = probe.getBoundingClientRect().width;
      probe.remove();

      const windowWidth = window.innerWidth;
      const previewMidpointX = (windowWidth - controlColumnWidth) / 2;
      const deltaPx = navPillCenterX - previewMidpointX;

      console.log('[Layout] Nav pill center vs preview midpoint:', {
        navPillCenterX, previewMidpointX, deltaPx, windowWidth, controlColumnWidth,
      });

      return { navPillCenterX, previewMidpointX, deltaPx, windowWidth, controlColumnWidth };
    } catch (e) {
      console.error('[Layout] Error measuring nav pill vs preview:', e);
      return null;
    }
  });
}

/**
 * Measure the horizontal centers of the nav pill and the mobile preview frame.
 *
 * Invariant I1 corollary: every preview-centered element must agree on
 * where the preview midpoint is. The nav pill uses --moss-safe-center-x;
 * the mobile phone frame inherits the same midpoint from the preview
 * container (margin-right: var(--moss-control-column-width), left: 50%).
 * If the mobile override that drops margin-right is reintroduced, this
 * test catches the drift immediately.
 */
async function getNavPillAndPhoneCenters(): Promise<{
  navPillCenterX: number;
  phoneFrameCenterX: number;
  deltaPx: number;
} | null> {
  return await browser.execute(() => {
    try {
      const navPill = document.querySelector('.moss-nav-pill') as HTMLElement | null;
      const phone = document.querySelector('.moss-preview-container.mobile-mode #moss-preview-iframe') as HTMLElement | null;
      if (!navPill || !phone) {
        console.error('[Layout] Missing nav pill or mobile iframe', {
          hasNavPill: !!navPill,
          hasPhone: !!phone,
          mobileModeOn: !!document.querySelector('.moss-preview-container.mobile-mode'),
        });
        return null;
      }
      const pillRect = navPill.getBoundingClientRect();
      const phoneRect = phone.getBoundingClientRect();
      const navPillCenterX = pillRect.left + pillRect.width / 2;
      const phoneFrameCenterX = phoneRect.left + phoneRect.width / 2;
      const deltaPx = navPillCenterX - phoneFrameCenterX;
      console.log('[Layout] Nav pill vs mobile phone centers:', {
        navPillCenterX, phoneFrameCenterX, deltaPx,
      });
      return { navPillCenterX, phoneFrameCenterX, deltaPx };
    } catch (e) {
      console.error('[Layout] Error measuring nav pill vs phone:', e);
      return null;
    }
  });
}

// Step: Then the navigation pill should be centered on the preview midpoint
Then('the navigation pill should be centered on the preview midpoint', async function () {
  const result = await getNavPillCenterVsPreview();
  expect(result).not.toBeNull();
  // 1px tolerance for sub-pixel layout rounding on HiDPI.
  expect(Math.abs(result!.deltaPx)).toBeLessThanOrEqual(1);
  // Sanity: control column width must be positive and preview must extend across the window.
  expect(result!.controlColumnWidth).toBeGreaterThan(0);
  expect(result!.windowWidth).toBeGreaterThan(result!.controlColumnWidth);
});

// Step: When the user toggles to mobile preview mode
When('the user toggles to mobile preview mode', async function () {
  await browser.execute(() => {
    const toggle = document.querySelector('.moss-device-toggle') as HTMLButtonElement | null;
    if (!toggle) throw new Error('.moss-device-toggle not found');
    toggle.click();
  });
  // Give the toggle's CSS transition a frame to apply.
  await browser.pause(50);
});

// Step: Then the nav pill and the mobile preview frame should share a horizontal center
Then('the nav pill and the mobile preview frame should share a horizontal center', async function () {
  const result = await getNavPillAndPhoneCenters();
  expect(result).not.toBeNull();
  expect(Math.abs(result!.deltaPx)).toBeLessThanOrEqual(1);
});

/** Matches MIN_PANEL_WIDTH in ../../crates/moss-desktop/src/system/utils/geometry.rs. */
const MIN_PREVIEW_WIDTH = 390;

async function viewportOf(switchTo: () => Promise<void>): Promise<{ w: number; h: number }> {
  await switchTo();
  return await browser.execute(() => ({ w: window.innerWidth, h: window.innerHeight }));
}

When('I open the editor', async function () {
  await reopenEditorPanel();
});

Then('the editor webview should leave the preview room beside it', async function () {
  // The preview keeps the full window width and only moves its origin, so its
  // own width is the window's.
  const editor = await viewportOf(switchToEditorWindow);
  const preview = await viewportOf(switchToMainWindow);
  expect(editor.w).toBeGreaterThan(0);
  expect(editor.w).toBeLessThanOrEqual(preview.w - MIN_PREVIEW_WIDTH);
});

Then('the preview webview should be as tall as the editor', async function () {
  const editor = await viewportOf(switchToEditorWindow);
  const preview = await viewportOf(switchToMainWindow);
  expect(Math.abs(preview.h - editor.h)).toBeLessThanOrEqual(2);
});

/** Whether a page draws: its visibility, and animation frames over 300 ms. */
async function drawState(): Promise<{ visibility: string; frames: number; inset: string }> {
  return await browser.executeAsync((done: (v: { visibility: string; frames: number; inset: string }) => void) => {
    let frames = 0;
    let id = 0;
    const tick = () => { frames += 1; id = requestAnimationFrame(tick); };
    id = requestAnimationFrame(tick);
    setTimeout(() => cancelAnimationFrame(id), 300);
    setTimeout(() => done({
      visibility: document.visibilityState,
      frames,
      inset: getComputedStyle(document.documentElement).getPropertyValue('--preview-width-inset').trim(),
    }), 300);
  });
}

Then('the preview is drawn beside the editor', async function () {
  // A webview the native layer hid reports `hidden` and draws no frames, and a
  // morph it never finished leaves the inset short of the editor's edge.
  const editor = await viewportOf(switchToEditorWindow);
  await switchToMainWindow();
  let last: Awaited<ReturnType<typeof drawState>> | undefined;
  await browser.waitUntil(async () => {
    last = await drawState();
    return last.visibility === 'visible' && last.frames > 0 && Math.abs(parseFloat(last.inset) - editor.w) <= 1;
  }, { timeout: 5000 }).catch(() => {
    throw new Error(`preview not drawn beside the ${editor.w}px editor: ${JSON.stringify(last)}`);
  });
});

Then('the editor stays beside the preview once the open morph settles', async function () {
  // The narrow-window rule can fire on a resize after the morph and take the
  // editor full-width, so a single look right after opening is not enough;
  // this assumes such a resize arrives within 1.5 s.
  const deadline = Date.now() + 1500;
  while (Date.now() < deadline) {
    const editor = await viewportOf(switchToEditorWindow);
    const preview = await viewportOf(switchToMainWindow);
    expect(editor.w).toBeLessThanOrEqual(preview.w - MIN_PREVIEW_WIDTH);
    await browser.pause(150);
  }
});
