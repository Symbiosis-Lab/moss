/**
 * Common Step Definitions
 *
 * Shared Given steps for app launch, preview readiness, and navigation.
 */

import { Given, Before, After, BeforeAll, AfterAll } from '@wdio/cucumber-framework';
import * as fs from 'fs';
import * as path from 'path';
import { fileURLToPath } from 'url';
import {
  injectNavigationTracker,
  removeNavigationTracker,
  waitForPreviewReady,
  clearNavigationEvents,
} from '../helpers/navigation-tracker.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

// Test fixture paths
export const TEST_SITE = path.resolve(__dirname, '../../fixtures/basic-site/input');
export const INDEX_FILE = path.join(TEST_SITE, 'index.md');
export const ABOUT_FILE = path.join(TEST_SITE, 'about.md');

// Store original file contents for restoration
let originalIndexContent: string;
let originalAboutContent: string;
let mainWindowHandle: string | null = null;
let identityGenerated = false;

/**
 * Ensure identity exists for the current project.
 * Identity is required for domain API calls (search, suggest, purchase).
 * This generates a new identity if one doesn't exist.
 */
async function ensureIdentityExists(): Promise<void> {
  if (identityGenerated) return;

  try {
    const hasIdentity = await browser.execute(async () => {
      const win = window as any;
      let invoke;

      // Find the invoke function
      if (win.__TAURI__?.core?.invoke) {
        invoke = win.__TAURI__.core.invoke;
      } else if (win.__TAURI__?.invoke) {
        invoke = win.__TAURI__.invoke;
      } else if (win.__TAURI_INTERNALS__?.invoke) {
        invoke = win.__TAURI_INTERNALS__.invoke;
      }

      if (!invoke) {
        console.log('[Identity] No invoke function found');
        return false;
      }

      try {
        // Check if identity already exists
        const existing = await invoke('has_identity');
        if (existing) {
          console.log('[Identity] Identity already exists');
        } else {
          // Generate new identity
          console.log('[Identity] Generating new identity...');
          await invoke('generate_identity');
          console.log('[Identity] Identity generated successfully');
        }

        // Link a test email so email verification is skipped in domain purchase flow
        try {
          await invoke('link_email_to_identity', { email: 'e2e-test@example.com' });
          console.log('[Identity] Test email linked');
        } catch (emailErr) {
          console.log('[Identity] Could not link email (may already be set):', emailErr);
        }

        return true;
      } catch (e) {
        console.log('[Identity] Error:', e);
        return false;
      }
    });

    if (hasIdentity) {
      identityGenerated = true;
      console.log('[Cucumber] Identity ready for domain API calls');
    }
  } catch (e) {
    console.log('[Cucumber] Could not ensure identity exists:', e);
  }
}

BeforeAll(async function () {
  // Save original content for restoration
  originalIndexContent = fs.readFileSync(INDEX_FILE, 'utf8');
  originalAboutContent = fs.readFileSync(ABOUT_FILE, 'utf8');
  console.log('[Cucumber] Test fixtures saved');
});

AfterAll(async function () {
  // Restore original content
  fs.writeFileSync(INDEX_FILE, originalIndexContent);
  fs.writeFileSync(ABOUT_FILE, originalAboutContent);
  console.log('[Cucumber] Test fixtures restored');
});

Before(async function () {
  // Try to use cached handle if available, with stale handle recovery
  if (mainWindowHandle) {
    try {
      await browser.switchToWindow(mainWindowHandle);
      // Verify it's still valid by getting title
      await browser.getTitle();
      // Ensure identity exists for domain API calls
      await ensureIdentityExists();
      return; // Handle is still good, use it
    } catch {
      // Handle is stale (session died), need to find window again
      console.log('[Cucumber] Cached handle invalid, finding window again...');
      mainWindowHandle = null;
    }
  }

  // Find the main window
  console.log('[Cucumber] Looking for the main preview window...');

  const windowSearchStart = Date.now();
  const windowSearchTimeout = 30000;

  while (!mainWindowHandle && Date.now() - windowSearchStart < windowSearchTimeout) {
    const handles = await browser.getWindowHandles();
    console.log(`[Cucumber] Found ${handles.length} window handles`);

    for (const handle of handles) {
      await browser.switchToWindow(handle);
      const title = await browser.getTitle();
      const childCount = await browser.execute(() => document.body?.childElementCount || 0);

      // Must be the main window with title "moss", not the Plugin Runtime window
      // The Plugin Runtime window has title "moss Plugin Runtime" and should be excluded.
      // The launcher is titled "moss" too, and stays open (hidden) once a site is
      // opened from it, as on Windows (wdio.conf.ts `before`).
      const isLauncher = (await browser.getUrl()).includes('/launcher/');
      if (title === 'moss' && childCount > 0 && !isLauncher) {
        mainWindowHandle = handle;
        console.log(`[Cucumber] Found main window: ${handle}`);
        break;
      }
    }

    if (!mainWindowHandle) {
      await browser.pause(1000);
    }
  }

  if (!mainWindowHandle) {
    throw new Error('Could not find main preview window');
  }

  // Ensure identity exists for domain API calls
  await ensureIdentityExists();
});

After(async function () {
  // Restore files after each scenario
  fs.writeFileSync(INDEX_FILE, originalIndexContent);
  fs.writeFileSync(ABOUT_FILE, originalAboutContent);

  // Clear navigation events and clean up tracker (with error handling)
  try {
    await clearNavigationEvents(browser);
    await removeNavigationTracker(browser);
  } catch {
    // Session may already be invalid, that's OK
    console.log('[Cucumber] Could not clean up tracker (session may be closed)');
  }

  // Clean up action panel state if it was opened during the scenario
  try {
    await browser.execute(async () => {
      const win = window as any;
      let invoke;

      // Find the invoke function
      if (win.__TAURI__?.core?.invoke) {
        invoke = win.__TAURI__.core.invoke;
      } else if (win.__TAURI__?.invoke) {
        invoke = win.__TAURI__.invoke;
      } else if (win.__TAURI_INTERNALS__?.invoke) {
        invoke = win.__TAURI_INTERNALS__.invoke;
      }

      if (invoke) {
        try {
          await invoke('close_action_panel');
          console.log('[Cleanup] Action panel closed');
        } catch {
          // Action panel may not be open, that's OK
        }
      }

      // Reset CSS variables
      document.documentElement.style.setProperty('--action-panel-width', '0px');

      // Remove mobile-mode class if present and clear the persisted preference.
      // The preference is saved to localStorage and survives app restarts, so
      // each spec file (which starts a fresh Tauri session) would inherit the
      // previous spec's mobile mode. Clear it here so every session starts fresh.
      const container = document.querySelector('.moss-preview-container');
      if (container) {
        container.classList.remove('mobile-mode');
        container.classList.remove('action-panel-open');
      }
      localStorage.removeItem('moss-preview-mode');

      // Hide divider
      const divider = document.getElementById('moss-webview-divider');
      if (divider) {
        divider.style.display = 'none';
      }

      // Close settings modal if open (prevents state pollution between scenarios)
      const settingsModal = document.querySelector('.moss-modal--settings');
      if (settingsModal?.classList.contains('visible')) {
        // Use the exposed global to properly close (cleans up focus trap etc)
        const modal = (window as any).mossSettingsModal;
        if (modal && typeof modal.close === 'function') {
          modal.close();
        } else {
          settingsModal.classList.remove('visible');
          const backdrop = document.querySelector('.moss-modal-backdrop');
          if (backdrop) backdrop.classList.remove('visible');
        }
        console.log('[Cleanup] Settings modal closed');
      }
    });
  } catch {
    console.log('[Cucumber] Could not clean up action panel state');
  }

  // Reset window handle so next scenario finds it fresh
  mainWindowHandle = null;
});

// Step: Given the app is launched with a test site
Given('the app is launched with a test site', async function () {
  // App launch is handled by wdio.conf.ts via tauri:options
  // Just verify we're in a window
  const title = await browser.getTitle();
  console.log(`[Cucumber] App launched, window title: ${title}`);
});

// Step: And the preview has loaded successfully
Given('the preview has loaded successfully', async function () {
  console.log('[Cucumber] Waiting for preview to be ready...');
  const isReady = await waitForPreviewReady(browser, 60000);

  if (!isReady) {
    throw new Error('Preview did not become ready within timeout');
  }

  console.log('[Cucumber] Preview is ready, injecting tracker');
  await injectNavigationTracker(browser);
  await clearNavigationEvents(browser);
});

// Step: Given I am viewing the about page
Given('I am viewing the about page', async function () {
  console.log('[Cucumber] Navigating to about page...');

  // Try to find the about link in main window first
  let aboutLink = await browser.$('a[href*="about"]');
  let linkExists = await aboutLink.isExisting();

  if (!linkExists) {
    // Try inside the iframe
    console.log('[Cucumber] About link not found in main window, trying iframe');
    const iframe = await browser.$('#moss-preview-iframe');
    await browser.switchToFrame(iframe);

    aboutLink = await browser.$('a[href*="about"]');
    linkExists = await aboutLink.isExisting();

    if (linkExists) {
      await aboutLink.click();
    }

    await browser.switchToParentFrame();
  } else {
    await aboutLink.click();
  }

  // Wait for iframe to actually load the about page
  // This ensures navigation history is initialized before we proceed
  // Note: We check the iframe's internal location, not the src attribute,
  // because internal navigation doesn't update the src attribute
  console.log('[Cucumber] Waiting for about page to load in iframe...');
  await browser.waitUntil(
    async () => {
      try {
        const iframe = await browser.$('#moss-preview-iframe');
        await browser.switchToFrame(iframe);
        const location = await browser.execute(() => window.location.href);
        await browser.switchToParentFrame();
        return location && location.includes('about');
      } catch {
        await browser.switchToParentFrame();
        return false;
      }
    },
    {
      timeout: 10000,
      timeoutMsg: 'About page did not load in iframe within 10 seconds',
    }
  );

  // Wait a bit more for postMessage navigation events to be processed
  // This ensures NavigationManager has the current URL before file edits
  await browser.pause(500);

  // Clear events after navigation is fully complete
  await clearNavigationEvents(browser);
  console.log('[Cucumber] Now viewing about page, navigation history initialized');
});
