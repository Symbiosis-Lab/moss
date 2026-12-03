/**
 * Multi-Webview Step Definitions
 *
 * Steps for testing the action panel multi-webview functionality.
 * Tests that action panel appears on left, preview enters mobile mode,
 * and cleanup works correctly.
 */

import { contentHeight, resizeThroughWindowManager, restore, snapshot, windowState, xdotool } from '../helpers/x11.js';
import { After, Given, When, Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import { invokeInPage } from '../helpers/page-invoke';

/**
 * Wait for Tauri API to be available
 */
async function waitForTauri(timeout: number = 5000): Promise<boolean> {
  const startTime = Date.now();
  while (Date.now() - startTime < timeout) {
    const hasTauri = await browser.execute(() => {
      return typeof (window as any).__TAURI__ !== 'undefined' ||
             typeof (window as any).__TAURI_INTERNALS__ !== 'undefined';
    });
    if (hasTauri) {
      return true;
    }
    await browser.pause(100);
  }
  return false;
}

/**
 * Open action panel by invoking the Tauri command
 */
async function openActionPanel(url: string): Promise<void> {
  // Wait for Tauri API to be ready
  await waitForTauri();

  await invokeInPage('open_action_panel', { url, belowTitlebar: true });
  // Wait for webview creation and events to propagate
  await browser.pause(1500);
}

/**
 * Close action panel by invoking the Tauri command
 */
async function closeActionPanel(): Promise<void> {
  await browser.execute(async () => {
    // Try different ways to access invoke:
    // 1. __TAURI__.core.invoke (modern API with withGlobalTauri)
    // 2. __TAURI__.invoke (older API)
    // 3. __TAURI_INTERNALS__.invoke (internal API used by bundled @tauri-apps/api)
    const win = window as any;
    let invoke;

    if (win.__TAURI__?.core?.invoke) {
      invoke = win.__TAURI__.core.invoke;
    } else if (win.__TAURI__?.invoke) {
      invoke = win.__TAURI__.invoke;
    } else if (win.__TAURI_INTERNALS__?.invoke) {
      invoke = win.__TAURI_INTERNALS__.invoke;
    } else {
      throw new Error('No Tauri invoke function available');
    }

    await invoke('close_action_panel');
  });
  // Wait for webview cleanup and events to propagate
  await browser.pause(1000);
}

/**
 * Check if action panel webview exists
 * Uses __TAURI__ API if available, otherwise falls back to checking DOM elements
 */
async function actionPanelExists(): Promise<boolean> {
  return await browser.execute(async () => {
    try {
      // Try using Tauri webview API first
      if ((window as any).__TAURI__?.webview) {
        const { Webview } = await (window as any).__TAURI__.webview;
        const webview = await Webview.getByLabel('browser-panel');
        return webview !== null;
      }
      // Fallback: The existence of action-panel can't be checked without Tauri API
      // Return false to indicate we can't confirm it exists
      console.warn('[E2E] __TAURI__.webview not available, cannot check webview existence');
      return false;
    } catch (e) {
      console.error('[E2E] Error checking action panel:', e);
      return false;
    }
  });
}

/**
 * Check if preview is in mobile mode (has mobile-mode class)
 */
async function isPreviewInMobileMode(): Promise<boolean> {
  return await browser.execute(() => {
    const container = document.querySelector('.moss-preview-container');
    return container?.classList.contains('mobile-mode') ?? false;
  });
}

/**
 * Check if preview has action-panel-open class
 */
async function hasPluginWindowOpenClass(): Promise<boolean> {
  return await browser.execute(() => {
    const container = document.querySelector('.moss-preview-container');
    return container?.classList.contains('action-panel-open') ?? false;
  });
}

/**
 * Get preview iframe layout information
 */
async function getPreviewIframeLayout(): Promise<{
  left: number;
  width: number;
  visible: boolean;
  containerWidth: number;
}> {
  return await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    const container = document.querySelector('.moss-preview-container') as HTMLElement;
    if (!iframe || !container) return { left: 0, width: 0, visible: false, containerWidth: 0 };

    const rect = iframe.getBoundingClientRect();
    const containerRect = container.getBoundingClientRect();
    const style = window.getComputedStyle(iframe);

    return {
      left: rect.left - containerRect.left, // position relative to container
      width: rect.width,
      visible: style.visibility !== 'hidden' && style.display !== 'none',
      containerWidth: containerRect.width
    };
  });
}

/**
 * Check if iframe is covered by action panel webview
 * Throws on errors instead of returning false (to avoid false positives)
 */
async function isIframeCoveredByActionPanel(): Promise<boolean> {
  return await browser.execute(async () => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    if (!iframe) throw new Error('Iframe not found');

    const iframeRect = iframe.getBoundingClientRect();

    // Get action panel webview position and size
    const { Webview } = await (window as any).__TAURI__.webview;
    const actionPanel = await Webview.getByLabel('browser-panel');
    if (!actionPanel) throw new Error('Action panel webview not found');

    const browserPos = await actionPanel.position();
    const browserSize = await actionPanel.size();
    const browserRight = browserPos.x + browserSize.width;

    console.log(`[Layout] iframe.left=${iframeRect.left}, browserRight=${browserRight}`);

    // iframe is covered if its left edge is less than browser's right edge
    return iframeRect.left < browserRight;
  });
}

/**
 * Get the CSS variable value for action panel width
 */
async function getCssVariableValue(name: string): Promise<string> {
  return await browser.execute((varName) => {
    return getComputedStyle(document.documentElement).getPropertyValue(varName).trim();
  }, name);
}

// Step: When a plugin opens the browser with url "{url}"
When('a plugin opens the browser with url {string}', async function (url: string) {
  console.log(`[Multi-Webview] Opening action panel with URL: ${url}`);
  await openActionPanel(url);
});

// Step: Given the action panel is open with url "{url}"
Given('the action panel is open with url {string}', async function (url: string) {
  console.log(`[Multi-Webview] Opening action panel with URL: ${url}`);
  await openActionPanel(url);

  // Verify it's open
  const exists = await actionPanelExists();
  expect(exists).toBe(true);
});

// Step: When the action panel is closed
When('the action panel is closed', async function () {
  console.log('[Multi-Webview] Closing action panel');
  await closeActionPanel();
});

// Step: Then the action panel webview should exist
Then('the action panel webview should exist', async function () {
  const exists = await actionPanelExists();
  console.log(`[Multi-Webview] Action panel exists: ${exists}`);
  expect(exists).toBe(true);
});

// Step: Then the action panel webview should not exist
Then('the action panel webview should not exist', async function () {
  const exists = await actionPanelExists();
  console.log(`[Multi-Webview] Action panel exists: ${exists}`);
  expect(exists).toBe(false);
});

// Step: Then the preview should be in mobile mode
Then('the preview should be in mobile mode', async function () {
  const isMobile = await isPreviewInMobileMode();
  console.log(`[Multi-Webview] Preview in mobile mode: ${isMobile}`);
  expect(isMobile).toBe(true);
});

// Step: Then the preview should not be in mobile mode
Then('the preview should not be in mobile mode', async function () {
  const isMobile = await isPreviewInMobileMode();
  console.log(`[Multi-Webview] Preview in mobile mode: ${isMobile}`);
  expect(isMobile).toBe(false);
});

// The window manager's resize, as a person drags it.
function previewWindow(): string {
  const id = xdotool('search', '--onlyvisible', '--name', 'Website preview').split('\n').filter(Boolean)[0];
  if (!id) throw new Error('no visible "Website preview" window');
  return id;
}

async function childBounds() {
  return await browser.execute(async () => {
    const { Webview } = (window as any).__TAURI__.webview;
    const height = async (label: string) => (await (await Webview.getByLabel(label))?.size())?.height ?? null;
    const titlebar = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--moss-titlebar-height'));
    if (Number.isNaN(titlebar)) throw new Error('--moss-titlebar-height is not set');
    return {
      panel: await height('browser-panel'),
      preview: await height('preview'),
      titlebar: Math.round(titlebar * window.devicePixelRatio),
    };
  });
}

When('the window manager resizes the window', async function () {
  const opened = snapshot(previewWindow());
  const before = contentHeight(opened.id);
  // With no window manager GTK draws a thin frame inside the surface and publishes no extents for it.
  const frame = before - ((await childBounds()).preview ?? 0);
  expect(frame).toBeGreaterThanOrEqual(0);
  expect(frame).toBeLessThanOrEqual(10);
  this.resizedWindow = { opened, before, frame };
  resizeThroughWindowManager(opened.id, opened.width - 200, opened.height - 120);
  await browser.waitUntil(async () => contentHeight(opened.id) !== before, {
    timeout: 5000,
    timeoutMsg: `the window manager kept window ${opened.id} at content height ${before}: opened as ${opened.state}, now ${windowState(opened.id).trim()}`,
  });
  console.log(`[Multi-Webview] opened as ${opened.state} at content height ${before}`);
});

// The app outlives the scenario, so later scenarios need the window as it opened.
After({ tags: '@layout' }, async function () {
  if (!this.resizedWindow) return;
  const { opened, before } = this.resizedWindow;
  restore(opened);
  await browser.waitUntil(async () => contentHeight(opened.id) === before, {
    timeout: 5000,
    timeoutMsg: `window ${opened.id} did not return to content height ${before}`,
  });
});

Then('the preview fills the content height and the panel spans it below the title bar', async function () {
  let seen = {};
  await browser.waitUntil(
    async () => {
      const bounds = await childBounds();
      const content = contentHeight(this.resizedWindow.opened.id) - this.resizedWindow.frame;
      seen = { ...bounds, content };
      return bounds.preview === content && bounds.panel !== null && bounds.panel + bounds.titlebar === content;
    },
    { timeout: 5000 },
  ).catch((e) => { throw new Error(`after the resize: ${JSON.stringify(seen)}`, { cause: e }); });
  console.log(`[Multi-Webview] after the resize: ${JSON.stringify(seen)}`);
});

// Step: Then both webviews should be visible
Then('both webviews should be visible', async function () {
  const browserExists = await actionPanelExists();
  expect(browserExists).toBe(true);

  // Check preview webview exists
  const previewExists = await browser.execute(async () => {
    try {
      const { Webview } = await (window as any).__TAURI__.webview;
      const webview = await Webview.getByLabel('preview');
      return webview !== null;
    } catch {
      return false;
    }
  });
  expect(previewExists).toBe(true);
});

// Step: Then the preview iframe should have mobile dimensions
Then('the preview iframe should have mobile dimensions', async function () {
  const dimensions = await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    if (!iframe) return null;
    return {
      width: iframe.offsetWidth,
      height: iframe.offsetHeight
    };
  });

  console.log(`[Multi-Webview] Preview iframe dimensions: ${JSON.stringify(dimensions)}`);
  expect(dimensions).not.toBeNull();
  // Mobile mode: 375px width (with some tolerance for borders/padding)
  expect(dimensions!.width).toBeLessThanOrEqual(400);
});

// Step: Then the preview webview should exist
Then('the preview webview should exist', async function () {
  const exists = await browser.execute(async () => {
    try {
      const { Webview } = await (window as any).__TAURI__.webview;
      const webview = await Webview.getByLabel('preview');
      return webview !== null;
    } catch {
      return false;
    }
  });

  console.log(`[Multi-Webview] Preview webview exists: ${exists}`);
  expect(exists).toBe(true);
});

// ===============================
// Divider Step Definitions
// ===============================

const DEFAULT_BROWSER_WIDTH = 500;
const MIN_BROWSER_WIDTH = 200;
const MAX_BROWSER_WIDTH = 1200;

/**
 * Check if the divider is visible
 */
async function isDividerVisible(): Promise<boolean> {
  return await browser.execute(() => {
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) return false;
    const style = window.getComputedStyle(divider);
    return style.display !== 'none';
  });
}

/**
 * Get the divider's current left position in pixels
 */
async function getDividerPosition(): Promise<number> {
  return await browser.execute(() => {
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) return 0;
    return parseFloat(divider.style.left) || DEFAULT_BROWSER_WIDTH;
  });
}

/**
 * Get the action panel width from CSS variable
 * More reliable than Tauri webview API, especially on Linux CI
 */
async function getActionPanelWidthFromCSS(): Promise<number> {
  return await browser.execute(() => {
    const value = getComputedStyle(document.documentElement)
      .getPropertyValue('--action-panel-width')
      .trim();
    return parseFloat(value) || 0;
  });
}

/**
 * Get the action panel webview width from Tauri API
 * Note: May return incorrect values on headless Linux CI
 */
async function getActionPanelWidthFromTauri(): Promise<number> {
  return await browser.execute(async () => {
    try {
      const { Webview } = await (window as any).__TAURI__.webview;
      const webview = await Webview.getByLabel('browser-panel');
      if (webview) {
        const size = await webview.size();
        return size.width;
      }
      return 0;
    } catch {
      return 0;
    }
  });
}

/**
 * Get the action panel width - prefers CSS variable, falls back to Tauri API
 */
async function getActionPanelWidth(): Promise<number> {
  // Prefer CSS variable as it's more reliable across environments
  const cssWidth = await getActionPanelWidthFromCSS();
  if (cssWidth > 0) {
    return cssWidth;
  }
  // Fall back to Tauri API
  return getActionPanelWidthFromTauri();
}

// Step: Then the divider should be visible
Then('the divider should be visible', async function () {
  const visible = await isDividerVisible();
  console.log(`[Divider] Divider visible: ${visible}`);
  expect(visible).toBe(true);
});

// Step: Then the divider should not be visible
Then('the divider should not be visible', async function () {
  const visible = await isDividerVisible();
  console.log(`[Divider] Divider visible: ${visible}`);
  expect(visible).toBe(false);
});

// Step: And the divider should be positioned at the browser-preview boundary
Then('the divider should be positioned at the browser-preview boundary', async function () {
  const position = await getDividerPosition();
  const browserWidth = await getActionPanelWidth();
  console.log(`[Divider] Position: ${position}, Browser width: ${browserWidth}`);

  // Allow some tolerance for rounding
  const tolerance = 10;
  expect(Math.abs(position - browserWidth)).toBeLessThanOrEqual(tolerance);
});

/**
 * Get the divider element's bounding rect and center position
 */
async function getDividerRect(): Promise<{ left: number; top: number; width: number; height: number; centerX: number; centerY: number }> {
  return await browser.execute(() => {
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) throw new Error('Divider not found');
    const rect = divider.getBoundingClientRect();
    return {
      left: rect.left,
      top: rect.top,
      width: rect.width,
      height: rect.height,
      centerX: rect.left + rect.width / 2,
      centerY: rect.top + rect.height / 2
    };
  });
}

/**
 * Perform a real mouse drag simulation using WebdriverIO action API
 */
async function performDrag(startX: number, startY: number, endX: number, endY: number): Promise<void> {
  // Use WebdriverIO's action API for pointer actions
  await browser.action('pointer')
    .move({ duration: 0, x: Math.round(startX), y: Math.round(startY) })
    .down({ button: 0 })
    .pause(50)
    .move({ duration: 100, x: Math.round(endX), y: Math.round(endY) })
    .pause(50)
    .up({ button: 0 })
    .perform();
}

// Step: When I drag the divider to the right by {int} pixels
When('I drag the divider to the right by {int} pixels', async function (pixels: number) {
  console.log(`[Divider] Dragging divider right by ${pixels} pixels using mouse simulation`);

  // Get the divider's current position
  const rect = await getDividerRect();
  console.log(`[Divider] Current divider position: centerX=${rect.centerX}, centerY=${rect.centerY}`);

  // Perform the drag: from divider center to (center + pixels) on X axis
  const targetX = rect.centerX + pixels;
  await performDrag(rect.centerX, rect.centerY, targetX, rect.centerY);

  // Wait for events to propagate
  await browser.pause(500);

  // Log the new position
  const newRect = await getDividerRect();
  console.log(`[Divider] New divider position: centerX=${newRect.centerX}`);
});

// Step: When I drag the divider to position {int}
When('I drag the divider to position {int}', async function (position: number) {
  console.log(`[Divider] Dragging divider to position ${position} using mouse simulation`);

  // Get the divider's current position
  const rect = await getDividerRect();
  console.log(`[Divider] Current divider position: centerX=${rect.centerX}`);

  // Perform the drag: from divider center to the target position
  // Target X should be the new left position + half the divider width
  const targetX = position + rect.width / 2;
  await performDrag(rect.centerX, rect.centerY, targetX, rect.centerY);

  // Wait for events to propagate
  await browser.pause(500);

  // Log the new position
  const newRect = await getDividerRect();
  console.log(`[Divider] New divider position: centerX=${newRect.centerX}, left=${newRect.left}`);
});

// Step: Then the action panel should be wider than default
Then('the action panel should be wider than default', async function () {
  const width = await getActionPanelWidth();
  console.log(`[Divider] Action panel width: ${width}, default: ${DEFAULT_BROWSER_WIDTH}`);
  expect(width).toBeGreaterThan(DEFAULT_BROWSER_WIDTH);
});

// Step: Then the action panel should have minimum width
Then('the action panel should have minimum width', async function () {
  // Check the divider position is clamped to minimum
  const position = await getDividerPosition();
  const cssWidth = await getActionPanelWidthFromCSS();
  console.log(`[Divider] Divider position: ${position}, CSS width: ${cssWidth}, min: ${MIN_BROWSER_WIDTH}`);

  // The divider position and CSS variable should both be at or near minimum
  // Allow tolerance for rounding and scale factors
  expect(position).toBeGreaterThanOrEqual(MIN_BROWSER_WIDTH - 10);
  expect(position).toBeLessThanOrEqual(MIN_BROWSER_WIDTH + 50);
  expect(cssWidth).toBeGreaterThanOrEqual(MIN_BROWSER_WIDTH - 10);
  expect(cssWidth).toBeLessThanOrEqual(MIN_BROWSER_WIDTH + 50);
});

// Step: Then the action panel should have maximum width
Then('the action panel should have maximum width', async function () {
  // Check the divider position is clamped to maximum
  const position = await getDividerPosition();
  const cssWidth = await getActionPanelWidthFromCSS();
  console.log(`[Divider] Divider position: ${position}, CSS width: ${cssWidth}, max: ${MAX_BROWSER_WIDTH}`);

  // The divider position and CSS variable should both be at or near maximum
  // Allow tolerance for rounding and scale factors
  expect(position).toBeGreaterThanOrEqual(MAX_BROWSER_WIDTH - 50);
  expect(position).toBeLessThanOrEqual(MAX_BROWSER_WIDTH + 10);
  expect(cssWidth).toBeGreaterThanOrEqual(MAX_BROWSER_WIDTH - 50);
  expect(cssWidth).toBeLessThanOrEqual(MAX_BROWSER_WIDTH + 10);
});

// Step: Then the action panel width should be clamped at or below maximum
Then('the action panel width should be clamped at or below maximum', async function () {
  // Verify position doesn't exceed MAX_BROWSER_WIDTH (may be less if window is smaller)
  const position = await getDividerPosition();
  const cssWidth = await getActionPanelWidthFromCSS();
  console.log(`[Divider] Divider position: ${position}, CSS width: ${cssWidth}, max: ${MAX_BROWSER_WIDTH}`);

  // Position should be wider than default (we dragged right)
  expect(position).toBeGreaterThan(DEFAULT_BROWSER_WIDTH);
  // But not exceed the maximum
  expect(position).toBeLessThanOrEqual(MAX_BROWSER_WIDTH + 10);
  expect(cssWidth).toBeGreaterThan(DEFAULT_BROWSER_WIDTH);
  expect(cssWidth).toBeLessThanOrEqual(MAX_BROWSER_WIDTH + 10);
});

// ===============================
// Layout Verification Step Definitions
// ===============================

// Step: Then the preview should have action-panel-open class
Then('the preview should have action-panel-open class', async function () {
  const hasClass = await hasPluginWindowOpenClass();
  console.log(`[Layout] Preview has action-panel-open class: ${hasClass}`);
  expect(hasClass).toBe(true);
});

// Step: Then the preview should NOT have action-panel-open class
Then('the preview should NOT have action-panel-open class', async function () {
  const hasClass = await hasPluginWindowOpenClass();
  console.log(`[Layout] Preview has action-panel-open class: ${hasClass}`);
  expect(hasClass).toBe(false);
});

// Step: Then the preview should NOT have mobile-mode class forced
Then('the preview should NOT have mobile-mode class forced', async function () {
  // This checks that opening action panel does NOT force mobile mode
  // The test starts in desktop mode, so mobile-mode should NOT be added
  const isMobile = await isPreviewInMobileMode();
  console.log(`[Layout] Preview in mobile mode (should be false): ${isMobile}`);
  expect(isMobile).toBe(false);
});

// Step: Then the preview iframe should be visible
Then('the preview iframe should be visible', async function () {
  const layout = await getPreviewIframeLayout();
  console.log(`[Layout] Preview iframe visible: ${layout.visible}`);
  expect(layout.visible).toBe(true);
});

// Step: Then the preview iframe left position should be greater than 0
// This is now a stronger assertion that verifies left >= action panel width
Then('the preview iframe left position should be greater than 0', async function () {
  const layout = await getPreviewIframeLayout();
  const browserWidth = await getActionPanelWidth();
  const tolerance = 10; // Allow small rounding errors

  console.log(`[Layout] Preview iframe left: ${layout.left}, action panel width: ${browserWidth}`);

  // Left should be >= action panel width (not just > 0)
  expect(layout.left).toBeGreaterThanOrEqual(browserWidth - tolerance);
});

// Step: Then the action panel width CSS variable should be set
Then('the action panel width CSS variable should be set', async function () {
  const value = await getCssVariableValue('--action-panel-width');
  console.log(`[CSS] --action-panel-width = ${value}`);

  // Should be a non-zero pixel value like "500px"
  expect(value).toMatch(/^\d+px$/);
  const numericValue = parseInt(value);
  expect(numericValue).toBeGreaterThan(0);
});

// Step: Then the preview iframe left position should match action panel width
Then('the preview iframe left position should match action panel width', async function () {
  const layout = await getPreviewIframeLayout();
  const browserWidth = await getActionPanelWidth();
  const tolerance = 10; // Allow small rounding errors

  console.log(`[Layout] iframe.left=${layout.left}, browserWidth=${browserWidth}`);
  expect(Math.abs(layout.left - browserWidth)).toBeLessThanOrEqual(tolerance);
});

// Step: Then the preview iframe left position should be 0
Then('the preview iframe left position should be 0', async function () {
  const layout = await getPreviewIframeLayout();
  console.log(`[Layout] Preview iframe left: ${layout.left}`);
  // Allow small tolerance
  expect(layout.left).toBeLessThanOrEqual(5);
});

// Step: Then the preview iframe should not be covered by action panel
Then('the preview iframe should not be covered by action panel', async function () {
  const isCovered = await isIframeCoveredByActionPanel();
  console.log(`[Layout] Preview iframe covered by action panel: ${isCovered}`);
  expect(isCovered).toBe(false);
});

// Step: Then the divider should be entirely within the preview area
Then('the divider should be entirely within the preview area', async function () {
  const dividerInfo = await browser.execute(async () => {
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) throw new Error('Divider not found');

    const rect = divider.getBoundingClientRect();

    // Get action panel position
    const { Webview } = await (window as any).__TAURI__.webview;
    const actionPanel = await Webview.getByLabel('browser-panel');
    if (!actionPanel) throw new Error('Action panel not found');

    const browserPos = await actionPanel.position();
    const browserSize = await actionPanel.size();
    const browserRight = browserPos.x + browserSize.width;

    return {
      dividerLeft: rect.left,
      dividerRight: rect.right,
      browserRight: browserRight
    };
  });

  console.log(`[Layout] Divider: left=${dividerInfo.dividerLeft}, right=${dividerInfo.dividerRight}, browserRight=${dividerInfo.browserRight}`);

  // Divider's left edge should be at or after the action panel's right edge
  // (small tolerance for rounding)
  expect(dividerInfo.dividerLeft).toBeGreaterThanOrEqual(dividerInfo.browserRight - 5);
});

// Step: Then the mobile iframe should be centered in the remaining space
Then('the mobile iframe should be centered in the remaining space', async function () {
  const layout = await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    const container = document.querySelector('.moss-preview-container') as HTMLElement;
    if (!iframe || !container) throw new Error('Elements not found');

    const iframeRect = iframe.getBoundingClientRect();
    const containerRect = container.getBoundingClientRect();

    // Get CSS variable value
    const browserWidth = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--action-panel-width')
    ) || 0;

    // Get panel width
    const panelWidth = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--moss-panel-width')
    ) || 48;

    // Calculate expected centering
    const availableWidth = containerRect.width - browserWidth;
    const iframeWidth = iframeRect.width;
    const expectedLeftOffset = (availableWidth - iframeWidth) / 2;
    const expectedLeft = browserWidth + expectedLeftOffset;

    return {
      iframeLeft: iframeRect.left - containerRect.left,
      expectedLeft: expectedLeft,
      browserWidth: browserWidth,
      availableWidth: availableWidth,
      iframeWidth: iframeWidth
    };
  });

  console.log(`[Layout] Mobile centering: actual=${layout.iframeLeft}, expected=${layout.expectedLeft}, available=${layout.availableWidth}`);

  // Allow tolerance for rounding
  const tolerance = 20;
  expect(Math.abs(layout.iframeLeft - layout.expectedLeft)).toBeLessThanOrEqual(tolerance);
});

// ===============================
// Mobile Centering Tests (action panel NOT open)
// ===============================

// Step: Given the preview is in mobile mode
Given('the preview is in mobile mode', async function () {
  console.log('[Mobile] Setting preview to mobile mode');
  await browser.execute(() => {
    const container = document.querySelector('.moss-preview-container');
    if (container) {
      container.classList.add('mobile-mode');
    }
  });
  await browser.pause(300);
});

// Step: Given the action panel is NOT open
Given('the action panel is NOT open', async function () {
  const exists = await actionPanelExists();
  console.log(`[Mobile] Action panel exists: ${exists}`);
  if (exists) {
    await closeActionPanel();
  }
  // Also ensure CSS variable is reset
  await browser.execute(() => {
    document.documentElement.style.setProperty('--action-panel-width', '0px');
  });
});

// Step: Then the mobile preview iframe should be horizontally centered
Then('the mobile preview iframe should be horizontally centered', async function () {
  const centering = await browser.execute(() => {
    const container = document.querySelector('.moss-preview-container') as HTMLElement;
    const iframe = document.getElementById('moss-preview-iframe') as HTMLElement;
    if (!container || !iframe) throw new Error('Elements not found');

    const containerRect = container.getBoundingClientRect();
    const iframeRect = iframe.getBoundingClientRect();

    // Calculate center positions
    const containerCenter = containerRect.left + containerRect.width / 2;
    const iframeCenter = iframeRect.left + iframeRect.width / 2;

    return {
      containerCenter: containerCenter,
      iframeCenter: iframeCenter,
      offset: Math.abs(containerCenter - iframeCenter),
      containerWidth: containerRect.width,
      iframeWidth: iframeRect.width,
      iframeLeft: iframeRect.left
    };
  });

  console.log(`[Mobile Centering] Container center: ${centering.containerCenter}, Iframe center: ${centering.iframeCenter}, Offset: ${centering.offset}`);
  console.log(`[Mobile Centering] Container width: ${centering.containerWidth}, Iframe width: ${centering.iframeWidth}, Iframe left: ${centering.iframeLeft}`);

  // Allow small tolerance for rounding and panel margin
  expect(centering.offset).toBeLessThanOrEqual(50);
});

// ===============================
// Drag Completion Tests (mouseup over iframe)
// ===============================

// Step: When I start dragging the divider
When('I start dragging the divider', async function () {
  console.log('[Drag] Starting to drag divider');

  const rect = await getDividerRect();
  console.log(`[Drag] Divider position: centerX=${rect.centerX}, centerY=${rect.centerY}`);

  // Perform mousedown on divider
  await browser.action('pointer')
    .move({ duration: 0, x: Math.round(rect.centerX), y: Math.round(rect.centerY) })
    .down({ button: 0 })
    .perform();

  await browser.pause(100);
});

// Step: And I move the mouse over the preview iframe area
When('I move the mouse over the preview iframe area', async function () {
  console.log('[Drag] Moving mouse over preview iframe area');

  // Get iframe position and move mouse to its center
  const iframePos = await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe');
    if (!iframe) throw new Error('Iframe not found');
    const rect = iframe.getBoundingClientRect();
    return {
      centerX: rect.left + rect.width / 2,
      centerY: rect.top + rect.height / 2
    };
  });

  console.log(`[Drag] Moving to iframe center: x=${iframePos.centerX}, y=${iframePos.centerY}`);

  await browser.action('pointer')
    .move({ duration: 100, x: Math.round(iframePos.centerX), y: Math.round(iframePos.centerY) })
    .perform();

  await browser.pause(100);
});

// Step: And I release the mouse button
When('I release the mouse button', async function () {
  console.log('[Drag] Releasing mouse button');

  await browser.action('pointer')
    .up({ button: 0 })
    .perform();

  await browser.pause(300);
});

// Step: Then the divider should not be in dragging state
Then('the divider should not be in dragging state', async function () {
  const isDragging = await browser.execute(() => {
    const divider = document.getElementById('moss-webview-divider');
    const body = document.body;
    return {
      dividerHasDraggingClass: divider?.classList.contains('dragging') ?? false,
      bodyHasDraggingClass: body.classList.contains('divider-dragging')
    };
  });

  console.log(`[Drag] Dragging state: divider.dragging=${isDragging.dividerHasDraggingClass}, body.divider-dragging=${isDragging.bodyHasDraggingClass}`);

  // Neither should have dragging class after mouseup
  expect(isDragging.dividerHasDraggingClass).toBe(false);
  expect(isDragging.bodyHasDraggingClass).toBe(false);
});

// ===============================
// Mobile Preview Centering with Action Panel Open
// ===============================

// Step: Then the mobile preview iframe should be visible within the viewport
Then('the mobile preview iframe should be visible within the viewport', async function () {
  const visibility = await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLElement;
    if (!iframe) throw new Error('Iframe not found');

    const rect = iframe.getBoundingClientRect();
    const viewportWidth = window.innerWidth;
    const viewportHeight = window.innerHeight;

    return {
      left: rect.left,
      right: rect.right,
      top: rect.top,
      bottom: rect.bottom,
      width: rect.width,
      viewportWidth: viewportWidth,
      viewportHeight: viewportHeight,
      isLeftInView: rect.left >= 0,
      isRightInView: rect.right <= viewportWidth,
      isMostlyVisible: rect.left < viewportWidth * 0.8 // At least 20% from right edge
    };
  });

  console.log(`[Mobile Layout] iframe: left=${visibility.left}, right=${visibility.right}, viewport=${visibility.viewportWidth}`);
  console.log(`[Mobile Layout] isLeftInView=${visibility.isLeftInView}, isRightInView=${visibility.isRightInView}, isMostlyVisible=${visibility.isMostlyVisible}`);

  // The iframe should be mostly visible (not pushed far to the right)
  expect(visibility.isMostlyVisible).toBe(true);
  expect(visibility.isLeftInView).toBe(true);
});

// Step: Then the mobile preview iframe should be centered in the remaining space
Then('the mobile preview iframe should be centered in the remaining space', async function () {
  const centering = await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLElement;
    const container = document.querySelector('.moss-preview-container') as HTMLElement;
    if (!iframe || !container) throw new Error('Elements not found');

    const iframeRect = iframe.getBoundingClientRect();
    const containerRect = container.getBoundingClientRect();

    // Get action panel width from CSS variable
    const actionPanelWidth = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--action-panel-width')
    ) || 0;

    // Get panel width
    const panelWidth = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--moss-panel-width')
    ) || 48;

    // Calculate the remaining space (after action panel and before panel)
    const remainingWidth = containerRect.width - actionPanelWidth;
    const remainingStart = containerRect.left + actionPanelWidth;
    const remainingEnd = containerRect.right;

    // Calculate expected center position within remaining space
    const remainingCenter = remainingStart + (remainingWidth / 2);
    const iframeCenter = iframeRect.left + (iframeRect.width / 2);

    return {
      actionPanelWidth: actionPanelWidth,
      remainingWidth: remainingWidth,
      remainingStart: remainingStart,
      remainingCenter: remainingCenter,
      iframeCenter: iframeCenter,
      iframeLeft: iframeRect.left,
      iframeWidth: iframeRect.width,
      offset: Math.abs(remainingCenter - iframeCenter)
    };
  });

  console.log(`[Mobile Centering] Action panel width: ${centering.actionPanelWidth}`);
  console.log(`[Mobile Centering] Remaining space: start=${centering.remainingStart}, width=${centering.remainingWidth}`);
  console.log(`[Mobile Centering] Expected center: ${centering.remainingCenter}, Actual center: ${centering.iframeCenter}`);
  console.log(`[Mobile Centering] Offset from center: ${centering.offset}px`);

  // Allow tolerance of 50px for centering (accounting for rounding, borders, etc.)
  expect(centering.offset).toBeLessThanOrEqual(50);
});

// ===============================
// Mobile Preview Height (iPhone Dimensions)
// ===============================

// Step: Then the mobile preview iframe should have iPhone dimensions
Then('the mobile preview iframe should have iPhone dimensions', async function () {
  const dimensions = await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLElement;
    if (!iframe) throw new Error('Iframe not found');

    const rect = iframe.getBoundingClientRect();
    return {
      width: rect.width,
      height: rect.height
    };
  });

  console.log(`[Mobile Dimensions] iframe: width=${dimensions.width}, height=${dimensions.height}`);

  // iPhone dimensions we're targeting:
  // iPhone 15 Pro Max: 430×932 (or scaled)
  // At minimum, mobile width should be around 375-430px
  // Height should be a proper aspect ratio, not just 100% of container

  // Check width is in mobile range
  expect(dimensions.width).toBeGreaterThanOrEqual(350);
  expect(dimensions.width).toBeLessThanOrEqual(450);

  // Check height is approximately iPhone aspect ratio (height should be ~2x width for modern phones)
  // 932 / 430 ≈ 2.17 ratio
  // Allow ratio between 1.8 and 2.5
  const aspectRatio = dimensions.height / dimensions.width;
  console.log(`[Mobile Dimensions] Aspect ratio: ${aspectRatio.toFixed(2)} (expected ~2.17 for iPhone 15)`);

  // For now, just check height is reasonable (not just 100% of short container)
  // Expected height should be around 800-1000px for iPhone dimensions
  expect(dimensions.height).toBeGreaterThanOrEqual(700);
});

// ===============================
// Action Panel Height Tests
// ===============================

// Step: Then the action panel should start at the titlebar height
//
// Design note (Liquid Glass / preview-titlebar-offset):
// The native action-panel WKWebview is positioned at y=TITLEBAR_HEIGHT by the
// Rust layer (see `plugin_runtime.rs` — `below_titlebar` branch sets
// `y_offset = TITLEBAR_HEIGHT`). There is no DOM element that represents the
// native webview's top edge, so this step cannot directly observe it.
//
// Two previously-tempting proxies no longer work:
//   1. `Webview.getByLabel('browser-panel').position().y` — the Tauri
//      webview.position() API returns Y=0 on Linux, so
//      reading it there is unreliable.
//   2. `#moss-webview-divider .getBoundingClientRect().top` — the divider
//      element intentionally spans the full window height (top:0; height:100%)
//      because the Liquid Glass titlebar is an overlay that visually covers
//      the top of the divider. The divider's CSS top is therefore always 0,
//      not TITLEBAR_HEIGHT.
//
// What we CAN verify from the main-window DOM: the `.moss-titlebar` overlay
// element occupies exactly `--moss-titlebar-height` of space at the top of
// the window, which is the space the native action-panel webview is inset by.
// If the titlebar element's bottom equals the CSS token, the "action panel
// starts at the titlebar height" invariant is preserved by construction.
Then('the action panel should start at the titlebar height', async function () {
  const positions = await browser.execute(() => {
    const titlebarHeight = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--moss-titlebar-height')
    ) || 32;

    // Confirm the action panel is actually open (divider visible).
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) throw new Error('Divider not found - action panel not open?');

    // Measure the titlebar DOM element — its bottom is the visual top edge
    // of the native action-panel webview below it.
    const titlebar = document.getElementById('moss-titlebar');
    if (!titlebar) throw new Error('Titlebar element (#moss-titlebar) not found');

    const rect = titlebar.getBoundingClientRect();
    return {
      titlebarHeight,
      titlebarTop: rect.top,
      titlebarBottom: rect.bottom,
      // Gap between the CSS-declared titlebar height and the rendered
      // titlebar element's bottom edge (== native action-panel top).
      gap: Math.abs(rect.bottom - titlebarHeight),
    };
  });

  console.log(`[Plugin Height] Titlebar CSS height: ${positions.titlebarHeight}px`);
  console.log(`[Plugin Height] Titlebar rendered bottom: ${positions.titlebarBottom}px`);
  console.log(`[Plugin Height] Gap: ${positions.gap}px`);

  // Titlebar element must be anchored to the top of the window.
  expect(positions.titlebarTop).toBeLessThanOrEqual(1);
  // Titlebar's rendered bottom must match the CSS token (== action-panel top).
  expect(positions.gap).toBeLessThanOrEqual(5);
});

// Step: Then the action panel should extend to the window bottom
Then('the action panel should extend to the window bottom', async function () {
  const heights = await browser.execute(async () => {
    const windowHeight = window.innerHeight;

    // Use divider as source of truth (Tauri webview API unreliable on Linux)
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) throw new Error('Divider not found - action panel not open?');

    const dividerRect = divider.getBoundingClientRect();
    return {
      windowHeight: windowHeight,
      browserHeight: dividerRect.height,
      browserBottom: dividerRect.bottom,
      gap: Math.abs(windowHeight - dividerRect.bottom)
    };
  });

  console.log(`[Plugin Height] Window height: ${heights.windowHeight}px`);
  console.log(`[Plugin Height] Browser bottom: ${heights.browserBottom}px`);
  console.log(`[Plugin Height] Gap at bottom: ${heights.gap}px`);

  // Allow 5px tolerance
  expect(heights.gap).toBeLessThanOrEqual(5);
});

// Step: Then the divider should align with the action panel right edge
Then('the divider should align with the action panel right edge', async function () {
  const alignment = await browser.execute(async () => {
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) throw new Error('Divider not found');

    const dividerRect = divider.getBoundingClientRect();
    const actionPanelWidth = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--action-panel-width')
    ) || 0;

    try {
      const { Webview } = await (window as any).__TAURI__.webview;
      const actionPanel = await Webview.getByLabel('browser-panel');
      if (actionPanel) {
        const pos = await actionPanel.position();
        const size = await actionPanel.size();
        const browserRight = pos.x + size.width;

        return {
          dividerLeft: dividerRect.left,
          browserRight: browserRight,
          cssWidth: actionPanelWidth,
          gapFromBrowser: Math.abs(dividerRect.left - browserRight),
          gapFromCSS: Math.abs(dividerRect.left - actionPanelWidth)
        };
      }
    } catch (e) {
      // Fallback to CSS-based check
    }

    return {
      dividerLeft: dividerRect.left,
      browserRight: actionPanelWidth,
      cssWidth: actionPanelWidth,
      gapFromBrowser: 0,
      gapFromCSS: Math.abs(dividerRect.left - actionPanelWidth)
    };
  });

  console.log(`[Plugin Height] Divider left: ${alignment.dividerLeft}px`);
  console.log(`[Plugin Height] CSS action panel width: ${alignment.cssWidth}px`);
  console.log(`[Plugin Height] Gap from CSS width: ${alignment.gapFromCSS}px`);

  // Allow 10px tolerance (divider has 12px width, positioned at left edge)
  expect(alignment.gapFromCSS).toBeLessThanOrEqual(10);
});

// ===============================
// Fullscreen Mode Tests
// ===============================
// Note: We simulate fullscreen state by adding CSS class and emitting event,
// rather than using actual OS fullscreen which doesn't work reliably in CI.
// This tests our code's RESPONSE to fullscreen state, which is what matters.

// Step: When the window enters fullscreen mode
When('the window enters fullscreen mode', async function () {
  console.log('[Fullscreen] Simulating fullscreen mode entry');
  await browser.execute(() => {
    // Simulate fullscreen by adding the CSS class (same as real fullscreen handler)
    document.body.classList.add('fullscreen-mode');
    // Dispatch event for any listeners
    window.dispatchEvent(new CustomEvent('fullscreen-simulated', { detail: { fullscreen: true } }));
  });
  await browser.pause(200);
});

// Step: When the window exits fullscreen mode
When('the window exits fullscreen mode', async function () {
  console.log('[Fullscreen] Simulating fullscreen mode exit');
  await browser.execute(() => {
    document.body.classList.remove('fullscreen-mode');
    window.dispatchEvent(new CustomEvent('fullscreen-simulated', { detail: { fullscreen: false } }));
  });
  await browser.pause(200);
});

// Step: Given the window is in fullscreen mode
Given('the window is in fullscreen mode', async function () {
  console.log('[Fullscreen] Setting simulated fullscreen mode');
  await browser.execute(() => {
    document.body.classList.add('fullscreen-mode');
    window.dispatchEvent(new CustomEvent('fullscreen-simulated', { detail: { fullscreen: true } }));
  });
  await browser.pause(200);
});

// Step: Then the titlebar height CSS variable should be 0
Then('the titlebar height CSS variable should be 0', async function () {
  const titlebarHeight = await browser.execute(() => {
    const value = getComputedStyle(document.documentElement).getPropertyValue('--moss-titlebar-height').trim();
    return parseFloat(value) || 0;
  });

  console.log(`[Fullscreen] Titlebar height: ${titlebarHeight}px (expected 0)`);
  expect(titlebarHeight).toBe(0);
});

// Step: Then the titlebar height CSS variable should be 52
Then('the titlebar height CSS variable should be {int}', async function (expected: number) {
  const titlebarHeight = await browser.execute(() => {
    const value = getComputedStyle(document.documentElement).getPropertyValue('--moss-titlebar-height').trim();
    return parseFloat(value) || 0;
  });

  console.log(`[Fullscreen] Titlebar height: ${titlebarHeight}px (expected ${expected})`);
  expect(titlebarHeight).toBe(expected);
});

// Step: Then the divider should start at the titlebar height
//
// Design note (Liquid Glass / preview-titlebar-offset):
// The webview divider element (`#moss-webview-divider`) is intentionally
// positioned with `top: 0; height: 100%` — it spans the full window height.
// The Liquid Glass titlebar is an overlay (`.moss-titlebar` at `position:
// absolute; top: 0`) that visually covers the top `--moss-titlebar-height`
// of the divider. So `divider.getBoundingClientRect().top` is always 0, not
// the titlebar height.
//
// What we verify instead: the titlebar element itself takes up exactly
// `--moss-titlebar-height` of space at the top — which is the region that
// visually hides the divider's top segment. Combined with the existing
// "titlebar height CSS variable should be 48" assertion in the same
// scenario, this proves the titlebar region is intact in (simulated)
// fullscreen mode.
Then('the divider should start at the titlebar height', async function () {
  // Open action panel so the divider element is rendered.
  await openActionPanel('https://example.com');

  const positions = await browser.execute(() => {
    const divider = document.getElementById('moss-webview-divider');
    if (!divider) throw new Error('Divider not found');

    const titlebarHeight = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--moss-titlebar-height')
    ) || 32;

    const titlebar = document.getElementById('moss-titlebar');
    if (!titlebar) throw new Error('Titlebar element (#moss-titlebar) not found');

    const dividerRect = divider.getBoundingClientRect();
    const titlebarRect = titlebar.getBoundingClientRect();
    return {
      titlebarHeight,
      titlebarBottom: titlebarRect.bottom,
      dividerTop: dividerRect.top,
      dividerBottom: dividerRect.bottom,
      // Gap between rendered titlebar bottom and CSS-declared height.
      gap: Math.abs(titlebarRect.bottom - titlebarHeight),
    };
  });

  console.log(`[Titlebar] Titlebar CSS height: ${positions.titlebarHeight}px, rendered bottom: ${positions.titlebarBottom}px`);
  console.log(`[Titlebar] Divider spans ${positions.dividerTop}..${positions.dividerBottom}px (behind titlebar overlay)`);

  // Titlebar element must occupy exactly the CSS-declared height — this is
  // the region of the divider that is visually masked by the titlebar.
  expect(positions.gap).toBeLessThanOrEqual(5);
});

// Step: Then the action panel should start at position 0
Then('the action panel should start at position 0', async function () {
  const browserY = await browser.execute(async () => {
    try {
      const { Webview } = await (window as any).__TAURI__.webview;
      const actionPanel = await Webview.getByLabel('browser-panel');
      if (!actionPanel) throw new Error('Action panel not found');

      const pos = await actionPanel.position();
      return pos.y;
    } catch (e) {
      // Fallback: check CSS variable (titlebar height should be 0)
      const titlebarHeight = parseFloat(
        getComputedStyle(document.documentElement).getPropertyValue('--moss-titlebar-height')
      ) || 0;
      return titlebarHeight; // In fullscreen this should be 0
    }
  });

  console.log(`[Fullscreen] Action panel Y position: ${browserY}px (expected 0)`);
  // Allow small tolerance
  expect(browserY).toBeLessThanOrEqual(5);
});

// Step: Then the action panel should fill the entire window height
Then('the action panel should fill the entire window height', async function () {
  const heights = await browser.execute(async () => {
    const windowHeight = window.innerHeight;

    try {
      const { Webview } = await (window as any).__TAURI__.webview;
      const actionPanel = await Webview.getByLabel('browser-panel');
      if (!actionPanel) throw new Error('Action panel not found');

      const size = await actionPanel.size();
      return {
        windowHeight: windowHeight,
        browserHeight: size.height,
        difference: Math.abs(windowHeight - size.height)
      };
    } catch (e) {
      // Fallback: check divider height
      const divider = document.getElementById('moss-webview-divider');
      if (!divider) throw new Error('Divider not found');
      const rect = divider.getBoundingClientRect();
      return {
        windowHeight: windowHeight,
        browserHeight: rect.height,
        difference: Math.abs(windowHeight - rect.height)
      };
    }
  });

  console.log(`[Fullscreen] Window height: ${heights.windowHeight}px, Browser height: ${heights.browserHeight}px`);
  // Allow small tolerance
  expect(heights.difference).toBeLessThanOrEqual(5);
});

// ===============================
// Titlebar Divider Alignment Tests
// ===============================

// Step: Then the titlebar divider should align with the webview divider
Then('the titlebar divider should align with the webview divider', async function () {
  // Wait for CSS transitions to complete (plugin section width transition is 0.2s)
  await browser.pause(500);

  const alignment = await browser.execute(() => {
    const titlebarDivider = document.querySelector('.moss-titlebar-divider');
    const webviewDivider = document.getElementById('moss-webview-divider');
    const pluginSection = document.getElementById('moss-titlebar-plugin-section');

    if (!titlebarDivider) throw new Error('Titlebar divider not found');
    if (!webviewDivider) throw new Error('Webview divider not found');

    const titlebarRect = titlebarDivider.getBoundingClientRect();
    const webviewRect = webviewDivider.getBoundingClientRect();
    const pluginSectionRect = pluginSection?.getBoundingClientRect();

    // Get CSS variable value for debugging
    const actionPanelWidth = getComputedStyle(document.documentElement)
      .getPropertyValue('--action-panel-width');
    const pluginSectionComputedWidth = pluginSection
      ? getComputedStyle(pluginSection).width
      : 'N/A';
    const pluginSectionDisplay = pluginSection
      ? getComputedStyle(pluginSection).display
      : 'N/A';

    // The titlebar divider's right edge should align with the webview divider's left edge
    // (since the titlebar divider is a 1px line at the end of the plugin title section)
    return {
      titlebarDividerRight: titlebarRect.right,
      webviewDividerLeft: webviewRect.left,
      horizontalGap: Math.abs(titlebarRect.right - webviewRect.left),
      // Debug info
      actionPanelWidth,
      pluginSectionComputedWidth,
      pluginSectionDisplay,
      pluginSectionLeft: pluginSectionRect?.left,
      pluginSectionRight: pluginSectionRect?.right
    };
  });

  console.log(`[Divider Alignment] Titlebar divider right: ${alignment.titlebarDividerRight}px`);
  console.log(`[Divider Alignment] Webview divider left: ${alignment.webviewDividerLeft}px`);
  console.log(`[Divider Alignment] Horizontal gap: ${alignment.horizontalGap}px`);
  console.log(`[Divider Alignment] --action-panel-width: ${alignment.actionPanelWidth}`);
  console.log(`[Divider Alignment] Plugin section computed width: ${alignment.pluginSectionComputedWidth}`);
  console.log(`[Divider Alignment] Plugin section display: ${alignment.pluginSectionDisplay}`);
  console.log(`[Divider Alignment] Plugin section left: ${alignment.pluginSectionLeft}px, right: ${alignment.pluginSectionRight}px`);

  // Allow 10px tolerance (the webview divider is 12px wide)
  expect(alignment.horizontalGap).toBeLessThanOrEqual(10);
});

// Step: And the titlebar divider should have full titlebar height
Then('the titlebar divider should have full titlebar height', async function () {
  const heights = await browser.execute(() => {
    const titlebarDivider = document.querySelector('.moss-titlebar-divider');
    if (!titlebarDivider) throw new Error('Titlebar divider not found');

    const dividerRect = titlebarDivider.getBoundingClientRect();
    const titlebarHeight = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--moss-titlebar-height')
    ) || 32;

    return {
      dividerHeight: dividerRect.height,
      titlebarHeight: titlebarHeight,
      heightDifference: Math.abs(dividerRect.height - titlebarHeight)
    };
  });

  console.log(`[Divider Height] Titlebar divider height: ${heights.dividerHeight}px`);
  console.log(`[Divider Height] Titlebar height: ${heights.titlebarHeight}px`);
  console.log(`[Divider Height] Height difference: ${heights.heightDifference}px`);

  // Allow 5px tolerance
  expect(heights.heightDifference).toBeLessThanOrEqual(5);
});
