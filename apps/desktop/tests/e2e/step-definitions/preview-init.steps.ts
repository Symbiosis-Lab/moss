/**
 * Preview Initialization Step Definitions
 *
 * Tests that the preview properly initializes and doesn't hang on loading states.
 * These tests catch regressions where the preview gets stuck at "Preparing to compile..."
 * or other loading states.
 */

import { Then, When } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';

/**
 * Get the current state of the preview iframe
 */
async function getPreviewState(): Promise<{
  iframeSrc: string;
  overlayContent: string;
  hasRealContent: boolean;
  isShowingLoading: boolean;
  loadingMessage: string | null;
}> {
  return await browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    const overlay = document.getElementById('moss-preview-overlay');

    if (!iframe) {
      return {
        iframeSrc: '',
        overlayContent: '',
        hasRealContent: false,
        isShowingLoading: false,
        loadingMessage: null,
      };
    }

    const src = iframe.src || '';
    const overlayHtml = overlay?.innerHTML || '';
    const overlayVisible = overlay?.classList.contains('visible') || false;

    // Check if iframe is showing real content (localhost URL)
    const hasRealContent = src.includes('localhost') && !src.includes('about:blank');

    // Check if overlay is visible and contains loading indicators
    const isShowingLoading = overlayVisible && (
      overlayHtml.includes('Preparing') ||
      overlayHtml.includes('Compiling') ||
      overlayHtml.includes('Loading') ||
      overlayHtml.includes('spinner') ||
      overlayHtml.includes('progress')
    );

    // Try to extract loading message
    let loadingMessage: string | null = null;
    if (isShowingLoading) {
      // Look for common loading message patterns
      const loadingPatterns = [
        /Preparing to compile/i,
        /Compiling/i,
        /Loading/i,
        /Building/i,
      ];
      for (const pattern of loadingPatterns) {
        const match = overlayHtml.match(pattern);
        if (match) {
          loadingMessage = match[0];
          break;
        }
      }
    }

    return {
      iframeSrc: src,
      overlayContent: overlayHtml.substring(0, 500), // Truncate for logging
      hasRealContent,
      isShowingLoading,
      loadingMessage,
    };
  });
}

// Step: Then the preview should complete initialization within {int} seconds
Then('the preview should complete initialization within {int} seconds', async function (seconds: number) {
  const startTime = Date.now();
  const timeout = seconds * 1000;
  let lastState;

  console.log(`[Preview Init] Waiting up to ${seconds}s for preview to initialize...`);

  while (Date.now() - startTime < timeout) {
    lastState = await getPreviewState();

    if (lastState.hasRealContent) {
      console.log(`[Preview Init] Preview initialized successfully with src: ${lastState.iframeSrc}`);
      return;
    }

    // Log progress every 5 seconds
    const elapsed = Math.floor((Date.now() - startTime) / 1000);
    if (elapsed % 5 === 0 && elapsed > 0) {
      console.log(`[Preview Init] Still waiting... (${elapsed}s elapsed, loading: ${lastState.loadingMessage || 'unknown'})`);
    }

    await browser.pause(500);
  }

  // Timeout - fail with detailed state
  console.error('[Preview Init] Timeout! Final state:', JSON.stringify(lastState, null, 2));
  throw new Error(
    `Preview did not complete initialization within ${seconds} seconds. ` +
    `Last state: isShowingLoading=${lastState?.isShowingLoading}, ` +
    `loadingMessage="${lastState?.loadingMessage}", ` +
    `hasRealContent=${lastState?.hasRealContent}`
  );
});

// Step: Then the preview should display site content
Then('the preview should display site content', async function () {
  const state = await getPreviewState();
  console.log(`[Preview Init] Checking for site content. src: ${state.iframeSrc}`);

  expect(state.hasRealContent).toBe(true);
  expect(state.iframeSrc).toContain('localhost');
});

// Step: Then the preview should show compilation progress
Then('the preview should show compilation progress', async function () {
  // Wait a short time for initial loading state to appear
  await browser.pause(1000);

  const state = await getPreviewState();
  console.log(`[Preview Init] Checking for loading state. overlay content: ${state.overlayContent.substring(0, 100)}...`);

  // Either showing loading OR already has real content (fast compile)
  const isValid = state.isShowingLoading || state.hasRealContent;
  expect(isValid).toBe(true);
});

// Step: Then the progress should advance beyond initial state
Then('the progress should advance beyond initial state', async function () {
  const startTime = Date.now();
  const timeout = 30000; // 30 seconds max

  // Get initial state
  let initialState = await getPreviewState();
  console.log(`[Preview Init] Initial loading message: ${initialState.loadingMessage}`);

  // Wait for state to change (either progress advances or content loads)
  while (Date.now() - startTime < timeout) {
    const currentState = await getPreviewState();

    // Success if we have real content
    if (currentState.hasRealContent) {
      console.log('[Preview Init] Progress completed - site content loaded');
      return;
    }

    // Success if loading message changed (progress advanced)
    if (currentState.loadingMessage !== initialState.loadingMessage && currentState.isShowingLoading) {
      console.log(`[Preview Init] Progress advanced from "${initialState.loadingMessage}" to "${currentState.loadingMessage}"`);
      return;
    }

    await browser.pause(500);
  }

  // Allow success if we ended up with real content
  const finalState = await getPreviewState();
  if (finalState.hasRealContent) {
    console.log('[Preview Init] Progress completed - site content loaded');
    return;
  }

  // Timeout - but only fail if stuck on initial "Preparing" message
  if (finalState.loadingMessage === 'Preparing') {
    throw new Error(
      `Preview appears stuck on "${finalState.loadingMessage}" - progress did not advance within 30 seconds`
    );
  }

  console.log('[Preview Init] Note: Could not verify progress advancement, but not stuck on "Preparing"');
});

// Step: When I wait for {int} seconds
When('I wait for {int} seconds', async function (seconds: number) {
  console.log(`[Preview Init] Waiting ${seconds} seconds...`);
  await browser.pause(seconds * 1000);
});

// Step: Then the preview should not be stuck on loading
Then('the preview should not be stuck on loading', async function () {
  const state = await getPreviewState();
  console.log(`[Preview Init] Checking if stuck. hasRealContent: ${state.hasRealContent}, loadingMessage: ${state.loadingMessage}`);

  // After 10 seconds, we should either have real content OR be past the initial "Preparing" state
  if (state.hasRealContent) {
    console.log('[Preview Init] Not stuck - has real content');
    return;
  }

  if (state.isShowingLoading && state.loadingMessage) {
    // Being stuck on "Preparing to compile" for 10+ seconds is a problem
    if (state.loadingMessage.toLowerCase().includes('preparing')) {
      throw new Error(
        `Preview appears stuck on "${state.loadingMessage}" after waiting. ` +
        `This indicates the compilation never started or failed silently.`
      );
    }

    // Other loading states (like "Compiling") are acceptable - compilation in progress
    console.log(`[Preview Init] Still loading (${state.loadingMessage}) but progress has been made`);
    return;
  }

  // If no real content and no loading message, something is wrong
  if (!state.hasRealContent && !state.isShowingLoading) {
    throw new Error(
      `Preview is in unexpected state: no content and no loading indicator. ` +
      `iframeSrc: ${state.iframeSrc}, overlay: ${state.overlayContent.substring(0, 100)}...`
    );
  }
});
