/**
 * Preview Step Definitions
 *
 * When/Then steps for preview iframe interactions and assertions.
 */

import { When, Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import * as fs from 'fs';
import {
  getNavigationEvents,
  clearNavigationEvents,
  getIframeSrc,
  getUrlText,
  waitForPreviewReady,
} from '../helpers/navigation-tracker.js';
import { INDEX_FILE } from './common.steps.js';

// Store original content for modifications
let storedOriginalContent: string | null = null;

// Step: When I edit the index.md file with new content
When('I edit the index.md file with new content', async function () {
  console.log('[Cucumber] Editing index.md file...');

  // Wait for system to stabilize before modification
  // The previous test's afterEach may have restored files, triggering a rebuild
  // We wait until no new navigation events occur for 2 seconds
  console.log('[Cucumber] Waiting for system to stabilize (no events for 2s)...');

  let lastEventCount = 0;
  const stabilizeStart = Date.now();
  let stableTime = stabilizeStart;
  const MAX_STABILIZE_WAIT = 15000; // 15 seconds max to stabilize
  const STABLE_PERIOD = 2000; // Need 2 seconds of no events

  while (Date.now() - stabilizeStart < MAX_STABILIZE_WAIT) {
    const events = await getNavigationEvents(browser);
    if (events.length !== lastEventCount) {
      lastEventCount = events.length;
      stableTime = Date.now();
      console.log(`[Cucumber] Event during stabilization (total: ${events.length})`);
    } else if (Date.now() - stableTime >= STABLE_PERIOD) {
      console.log(`[Cucumber] System stabilized after ${Date.now() - stabilizeStart}ms`);
      break;
    }
    await browser.pause(200);
  }

  // Clear any pending events
  await clearNavigationEvents(browser);

  // Read current content and store it
  storedOriginalContent = fs.readFileSync(INDEX_FILE, 'utf8');

  // Add visible content change with timestamp
  const timestamp = Date.now();
  const modifiedContent = storedOriginalContent + `\n\n## E2E Test Section\n\nContent added at ${timestamp}.\n`;
  fs.writeFileSync(INDEX_FILE, modifiedContent);

  console.log('[Cucumber] File modified, waiting for file watcher...');
});

// Step: When I toggle the device preview mode
When('I toggle the device preview mode', async function () {
  console.log('[Cucumber] Toggling device preview mode...');

  // Wait for system to stabilize before interaction
  // The previous scenario's afterEach restores files, which triggers a rebuild
  // We wait until no new navigation events occur for 2 seconds
  console.log('[Cucumber] Waiting for system to stabilize (no events for 2s)...');

  let lastEventCount = 0;
  const stabilizeStart = Date.now();
  let stableTime = stabilizeStart;
  const MAX_STABILIZE_WAIT = 15000; // 15 seconds max to stabilize
  const STABLE_PERIOD = 2000; // Need 2 seconds of no events

  while (Date.now() - stabilizeStart < MAX_STABILIZE_WAIT) {
    const events = await getNavigationEvents(browser);
    if (events.length !== lastEventCount) {
      lastEventCount = events.length;
      stableTime = Date.now();
      console.log(`[Cucumber] Event during stabilization (total: ${events.length})`);
    } else if (Date.now() - stableTime >= STABLE_PERIOD) {
      console.log(`[Cucumber] System stabilized after ${Date.now() - stabilizeStart}ms`);
      break;
    }
    await browser.pause(200);
  }

  // Clear any pending events after stabilization
  await clearNavigationEvents(browser);

  const deviceToggle = await browser.$('.moss-device-toggle');
  const exists = await deviceToggle.isExisting();

  if (exists) {
    await deviceToggle.click();
    await browser.pause(1000);

    // Toggle back
    await deviceToggle.click();
    await browser.pause(1000);

    console.log('[Cucumber] Device toggle clicked twice');
  } else {
    console.log('[Cucumber] Device toggle not found, skipping interaction');
  }
});

When("the window's page reloads", async function () {
  await browser.execute(() => {
    document.documentElement.dataset.beforeReload = '';
    window.location.reload();
  });
  await browser.waitUntil(
    async () => browser.execute(() => document.readyState === 'complete' && !('beforeReload' in document.documentElement.dataset)),
    { timeout: 20000, timeoutMsg: 'the page did not reload' },
  );
  if (!(await waitForPreviewReady(browser, 60000))) throw new Error('the reloaded page never got its site back');
});

// Step: Then the preview iframe should show a localhost URL
Then('the preview iframe should show a localhost URL', async function () {
  const iframeSrc = await getIframeSrc(browser);
  console.log(`[Cucumber] Iframe src: ${iframeSrc}`);

  expect(iframeSrc).toMatch(/localhost:\d+/);
});

// Step: And the URL bar should display the current path
Then('the URL bar should display the current path', async function () {
  const urlText = await getUrlText(browser);
  console.log(`[Cucumber] URL text: ${urlText}`);

  expect(urlText.length).toBeGreaterThan(0);
});

// Step: Then the preview should refresh exactly once
Then('the preview should refresh exactly once', async function () {
  console.log('[Cucumber] Waiting for exactly one refresh...');

  // Poll for navigation event with timeout
  const MAX_WAIT = 20000;
  const POLL_INTERVAL = 200;
  const startTime = Date.now();
  let events = await getNavigationEvents(browser);

  while (Date.now() - startTime < MAX_WAIT) {
    events = await getNavigationEvents(browser);
    if (events.length >= 1) {
      break;
    }
    await browser.pause(POLL_INTERVAL);
  }

  const waitedMs = Date.now() - startTime;
  console.log(`[Cucumber] After waiting ${waitedMs}ms: ${events.length} navigation events`);

  expect(events.length).toBe(1);
});

// Step: And the preview should show the localhost URL
Then('the preview should show the localhost URL', async function () {
  const events = await getNavigationEvents(browser);

  if (events.length > 0) {
    expect(events[0].url).toMatch(/localhost:\d+/);
  }
});

// Step: Then the preview should not refresh
Then('the preview should not refresh', async function () {
  console.log('[Cucumber] Verifying no refresh occurred...');

  // Poll for 5 seconds and fail-fast if any event arrives, rather than
  // sleeping a fixed interval and asserting at the end.  The prior
  // browser.pause(5000) was racy: on a loaded CI runner the pause could
  // outlast an in-flight navigation event that arrived *after* the pause
  // completed, causing a spurious pass.  Polling lets us also detect a
  // late event sooner and report it immediately.
  const POLL_INTERVAL = 200;
  const OBSERVE_WINDOW_MS = 5000;
  const start = Date.now();

  while (Date.now() - start < OBSERVE_WINDOW_MS) {
    const events = await getNavigationEvents(browser);
    if (events.length > 0) {
      console.log(`[Cucumber] Unexpected navigation event after ${Date.now() - start}ms`);
      expect(events.length).toBe(0); // fail immediately with a useful count
      return;
    }
    await browser.pause(POLL_INTERVAL);
  }

  const finalEvents = await getNavigationEvents(browser);
  console.log(`[Cucumber] Navigation events after ${OBSERVE_WINDOW_MS}ms window: ${finalEvents.length}`);
  expect(finalEvents.length).toBe(0);
});
