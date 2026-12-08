/**
 * Navigation Tracker Helper
 *
 * Tracks iframe navigation events for E2E testing by monitoring iframe src
 * attribute changes via MutationObserver.
 *
 * This tracks the SOURCE OF TRUTH for preview refreshes: when the parent window
 * sets iframe.src to trigger a reload. This is different from the internal
 * 'moss-navigation' postMessage events, which are for navigation history
 * tracking and fire AFTER the page loads.
 *
 * By tracking only src changes, we:
 * 1. Measure actual refreshes (not internal signals)
 * 2. Avoid race conditions between src change and postMessage
 * 3. Get synchronous detection (MutationObserver fires immediately)
 */

interface NavigationEvent {
  url: string;
  timestamp: number;
  source: 'srcChange';
}

/**
 * Injects a navigation event tracker into the app window.
 * Tracks iframe src changes via MutationObserver - the source of truth for refreshes.
 */
export async function injectNavigationTracker(browser: WebdriverIO.Browser): Promise<void> {
  await browser.execute(() => {
    // Initialize storage for navigation events
    (window as any).__mossNavigationEvents = [];
    (window as any).__mossLastIframeSrc = '';

    // Track iframe src attribute changes using MutationObserver
    // This is the SOURCE OF TRUTH for preview refreshes - when parent sets iframe.src
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    if (iframe) {
      (window as any).__mossLastIframeSrc = iframe.src;

      (window as any).__mossSrcObserver = new MutationObserver((mutations) => {
        for (const mutation of mutations) {
          if (mutation.type === 'attributes' && mutation.attributeName === 'src') {
            const newSrc = iframe.src;
            const lastSrc = (window as any).__mossLastIframeSrc;

            // Only track if src actually changed and it's a real URL (not about:blank)
            if (newSrc !== lastSrc && newSrc && !newSrc.includes('about:blank')) {
              (window as any).__mossNavigationEvents.push({
                url: newSrc,
                timestamp: Date.now(),
                source: 'srcChange',
              });
              console.log('[E2E] Navigation event (srcChange):', newSrc);
            }
            (window as any).__mossLastIframeSrc = newSrc;
          }
        }
      });

      (window as any).__mossSrcObserver.observe(iframe, {
        attributes: true,
        attributeFilter: ['src'],
      });
    }

    console.log('[E2E] Navigation tracker injected');
  });
}

/**
 * Get all captured navigation events
 */
export async function getNavigationEvents(browser: WebdriverIO.Browser): Promise<NavigationEvent[]> {
  return browser.execute(() => {
    return (window as any).__mossNavigationEvents || [];
  });
}

/**
 * Clear captured navigation events
 */
export async function clearNavigationEvents(browser: WebdriverIO.Browser): Promise<void> {
  await browser.execute(() => {
    (window as any).__mossNavigationEvents = [];
    console.log('[E2E] Navigation events cleared');
  });
}

/**
 * Remove the navigation tracker and clean up
 */
export async function removeNavigationTracker(browser: WebdriverIO.Browser): Promise<void> {
  await browser.execute(() => {
    if ((window as any).__mossSrcObserver) {
      (window as any).__mossSrcObserver.disconnect();
      delete (window as any).__mossSrcObserver;
    }
    delete (window as any).__mossNavigationEvents;
    delete (window as any).__mossLastIframeSrc;
    console.log('[E2E] Navigation tracker removed');
  });
}

/**
 * Wait for a specific number of navigation events with timeout
 * Returns events after waiting (may be less than count if timeout expires)
 */
export async function waitForNavigationEvents(
  browser: WebdriverIO.Browser,
  count: number,
  timeout: number = 10000
): Promise<NavigationEvent[]> {
  const startTime = Date.now();

  while (Date.now() - startTime < timeout) {
    const events = await getNavigationEvents(browser);
    if (events.length >= count) {
      return events;
    }
    await browser.pause(100);
  }

  // Return whatever we have after timeout
  return getNavigationEvents(browser);
}

/**
 * Wait for the preview to be ready (URL text shows a path, not just "/")
 * This is more reliable than waiting for navigation events since
 * the initial load may have happened before tracker injection.
 */
export async function waitForPreviewReady(
  browser: WebdriverIO.Browser,
  timeout: number = 30000
): Promise<boolean> {
  const startTime = Date.now();
  let lastDebugLog = 0;

  while (Date.now() - startTime < timeout) {
    const state = await browser.execute(() => {
      const urlText = document.getElementById('moss-url-text');
      const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;

      return {
        urlTextExists: !!urlText,
        urlTextContent: urlText?.textContent || '',
        iframeExists: !!iframe,
        iframeSrc: iframe?.src || '',
        documentTitle: document.title,
        bodyChildCount: document.body?.childElementCount || 0,
      };
    });

    // Log debug info every 5 seconds
    if (Date.now() - lastDebugLog > 5000) {
      console.log('[E2E] waitForPreviewReady state:', JSON.stringify(state));
      lastDebugLog = Date.now();
    }

    // Check if URL text has content (not just "/" which is initial state)
    const hasUrlContent = state.urlTextContent && state.urlTextContent !== '/';

    // Check if iframe has a real src (not about:blank and not blob:)
    const hasRealSrc = state.iframeSrc &&
      !state.iframeSrc.includes('about:blank') &&
      state.iframeSrc.includes('localhost');

    if (hasUrlContent || hasRealSrc) {
      console.log('[E2E] Preview is ready:', JSON.stringify(state));
      return true;
    }

    await browser.pause(200);
  }

  // Log final state on timeout
  const finalState = await browser.execute(() => {
    const urlText = document.getElementById('moss-url-text');
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;

    return {
      urlTextExists: !!urlText,
      urlTextContent: urlText?.textContent || '',
      iframeExists: !!iframe,
      iframeSrc: iframe?.src || '',
      documentTitle: document.title,
      bodyChildCount: document.body?.childElementCount || 0,
    };
  });
  console.log('[E2E] Preview ready timeout. Final state:', JSON.stringify(finalState));
  return false;
}

/**
 * Get the current iframe src
 */
export async function getIframeSrc(browser: WebdriverIO.Browser): Promise<string> {
  return browser.execute(() => {
    const iframe = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    return iframe?.src || '';
  });
}

/**
 * Get the current URL text displayed in the title bar
 */
export async function getUrlText(browser: WebdriverIO.Browser): Promise<string> {
  return browser.execute(() => {
    const urlText = document.getElementById('moss-url-text');
    return urlText?.textContent || '';
  });
}
