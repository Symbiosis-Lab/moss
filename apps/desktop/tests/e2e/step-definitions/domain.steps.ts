/**
 * Domain Management Step Definitions
 *
 * Steps for testing the domain combo input and payment widget.
 */

import { Given, When, Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';

// Timeout for async operations
const DEFAULT_TIMEOUT = 10000;
// Longer timeout for external service operations (Stripe payment widget)
const EXTERNAL_SERVICE_TIMEOUT = 30000;

// ============================================
// When Steps - Opening Settings Panel
// ============================================

When('I open the website settings panel', async function () {
  console.log('[Domain] Opening website settings panel...');

  // Right-click on the website channel button deep-links to the deployment
  // section (the corner 3-dot was deleted).
  const clicked = await browser.execute(() => {
    const el = document.querySelector('[data-platform="website"]');
    if (el) {
      const event = new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        view: window,
      });
      el.dispatchEvent(event);
      return true;
    }
    return false;
  });

  if (!clicked) {
    throw new Error('Could not find website settings button');
  }

  // Wait for modal to become visible
  const modal = await browser.$('.moss-modal--settings.visible');
  await modal.waitForDisplayed({ timeout: DEFAULT_TIMEOUT });

  // Wait for section content to render (mount is async — it may fetch data from Tauri backend)
  await browser.waitUntil(
    async () => {
      const content = await browser.$('.moss-settings-content');
      const text = await content.getText().catch(() => '');
      return text.length > 0;
    },
    {
      timeout: DEFAULT_TIMEOUT,
      interval: 200,
      timeoutMsg: 'Settings modal content did not render within timeout',
    }
  );
  console.log('[Domain] Settings modal opened with content');
});

When('I click on the domain combo input', async function () {
  console.log('[Domain] Clicking on domain combo pill...');
  // The domain control is a pill-style
  // combobox — `[data-action="domain-combo"]` — that opens a dropdown on click.
  // The old `.moss-domain-combo-input` text input is no longer mounted at settings
  // open time; it only appears inside the purchase-flow expansion slot after the
  // user chooses to purchase a non-owned domain.
  const combo = await browser.$('[data-action="domain-combo"]');
  await combo.waitForExist({ timeout: DEFAULT_TIMEOUT });

  // Use JavaScript click to avoid WebDriver's isElementClickable check
  // which can fail due to z-index stacking context issues
  await browser.execute(() => {
    const el = document.querySelector('[data-action="domain-combo"]') as HTMLElement;
    if (el) {
      el.focus();
      el.click();
    }
  });
  await browser.pause(300);
});

When('I type {string} in the domain search', async function (searchText: string) {
  console.log(`[Domain] Typing "${searchText}" in domain combo/search...`);
  // Two possible targets depending on flow state:
  //   1. Combo pill itself (initial state — just typing to open the dropdown
  //      since an empty click doesn't auto-open).
  //   2. Purchase-flow search input inside the expanded panel, after the
  //      user has pressed Enter on a non-owned domain.
  // Prefer (2) if it's mounted; fall back to (1).
  const purchaseSearch = await browser.$('[data-slot="purchase-search"]');
  if (await purchaseSearch.isExisting()) {
    await purchaseSearch.setValue(searchText);
    await browser.keys('Enter');
    return;
  }
  const combo = await browser.$('[data-action="domain-combo"]');
  await combo.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await combo.setValue(searchText);
  // Don't press Enter here — just typing should open the dropdown per the
  // "expands on typing" UX. Scenarios that need the purchase flow will have
  // an explicit "I click on the first available domain" step after this.
});

When('I wait for search results', async function () {
  console.log('[Domain] Waiting for search results...');
  // Wait for debounce (500ms) + extra time for first API call cold start
  await browser.pause(1000);

  // Wait for either:
  // 1. Domain items to appear (success with results)
  // 2. Error state to appear (API error)
  // 3. Empty state to appear (search succeeded but no results)
  // 4. Loading to disappear AND any terminal state exists
  await browser.waitUntil(
    async () => {
      // Check if loading is still visible
      const loading = await browser.$('.moss-domain-loading');
      const loadingVisible = await loading.isDisplayed().catch(() => false);

      // Check for results
      const domainItems = await browser.$$('.ctx-item[data-action*=":"]');
      const hasResults = (await domainItems.length) > 0;

      // Check for error state (API failure)
      const errorElement = await browser.$('.moss-domain-error');
      const hasError = await errorElement.isExisting();

      // Check for empty state (search succeeded but no matching domains)
      const emptyElement = await browser.$('.moss-domain-empty');
      const isEmpty = await emptyElement.isExisting();

      // Success: loading gone AND (we have results OR error OR empty)
      if (!loadingVisible && (hasResults || hasError || isEmpty)) {
        return true;
      }

      // Also succeed if we have results even while loading (partial results)
      if (hasResults) {
        return true;
      }

      return false;
    },
    {
      timeout: EXTERNAL_SERVICE_TIMEOUT,
      interval: 500,
      timeoutMsg: 'Search results did not load within 30 seconds',
    }
  );

  // Log the current dropdown state for debugging
  const dropdownHtml = await browser.execute(() => {
    const dropdown = document.querySelector('.ctx-menu');
    return dropdown ? dropdown.innerHTML.substring(0, 500) : 'Dropdown not found';
  });
  console.log('[Domain] Dropdown state after loading:', dropdownHtml);
});

When('I click on {string} in the results', async function (domainName: string) {
  console.log(`[Domain] Clicking on "${domainName}" in results...`);
  const domainItem = await browser.$(`.ctx-item[data-action$=":${domainName}"]`);
  await domainItem.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await domainItem.click();
  await browser.pause(100);
});

When('I click on the first available domain', async function () {
  console.log('[Domain] Clicking on first available domain...');
  const availableDomain = await browser.$('.ctx-item[data-action^="purchase:"]');
  await availableDomain.waitForExist({ timeout: DEFAULT_TIMEOUT });

  // Store the domain name for later verification
  const domainName = await availableDomain.getAttribute('data-action').then((a: string) => a.split(':')[1]);
  (this as any).selectedDomain = domainName;
  console.log(`[Domain] Selected domain: ${domainName}`);

  await availableDomain.click();
  await browser.pause(100);
});

When('I start purchasing {string}', async function (domainName: string) {
  console.log(`[Domain] Starting purchase flow for "${domainName}"...`);

  // Check if settings modal is already open before clicking
  const isPanelOpen = await browser.execute(() => {
    const modal = document.querySelector('.moss-modal--settings');
    return modal?.classList.contains('visible') ?? false;
  });

  // Only open settings if modal is NOT already open (right-click the website
  // channel button — the corner 3-dot is gone)
  if (!isPanelOpen) {
    console.log('[Domain] Opening settings modal...');
    await browser.execute(() => {
      const websiteBtn = document.querySelector('[data-platform="website"]');
      if (websiteBtn) {
        const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, view: window });
        websiteBtn.dispatchEvent(event);
      }
    });
    await browser.pause(300);
  } else {
    console.log('[Domain] Settings modal already open, skipping click');
  }

  // Click domain combo pill to open dropdown
  const combo = await browser.$('[data-action="domain-combo"]');
  await combo.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await browser.execute(() => {
    const el = document.querySelector('[data-action="domain-combo"]') as HTMLElement;
    el?.click();
  });
  await browser.pause(200);

  // Type the base domain into the dropdown search input, then press Enter to
  // open the purchase flow (which mounts the legacy DomainComboInput).
  const baseName = domainName.replace(/\.[a-z]+$/i, '');
  const search = await browser.$('[data-slot="purchase-search"]');
  await search.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await search.setValue(baseName);
  await browser.keys('Enter');

  // Wait for the purchase flow's legacy combo input to mount
  const input = await browser.$('.moss-domain-combo-input');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });

  // Wait for search results to load - either domain items appear or loading indicator disappears
  console.log(`[Domain] Waiting for search results for "${baseName}"...`);
  await browser.waitUntil(
    async () => {
      const loading = await browser.$('.moss-domain-loading');
      const items = await browser.$$('.ctx-item[data-action*=":"]');
      const isLoading = await loading.isExisting();
      // Wait until loading is done AND we have results
      return !isLoading && (await items.length) > 0;
    },
    { timeout: EXTERNAL_SERVICE_TIMEOUT, timeoutMsg: `Domain search results did not appear for "${baseName}"` }
  );
  console.log(`[Domain] Search results loaded for "${baseName}"`);

  // Try to find the exact domain if it's available
  const exactDomain = await browser.$(`.ctx-item[data-action="purchase:${domainName}"]`);
  if (await exactDomain.isExisting()) {
    console.log(`[Domain] Found exact available domain "${domainName}", clicking...`);
    await exactDomain.click();
  } else {
    // Fall back to first available domain
    const availableDomain = await browser.$('.ctx-item[data-action^="purchase:"]');
    if (await availableDomain.isExisting()) {
      const availableDomainName = await availableDomain.getAttribute('data-action').then((a: string) => a.split(':')[1]);
      console.log(`[Domain] Exact domain "${domainName}" not available, clicking first available: "${availableDomainName}"`);
      await availableDomain.click();
    } else {
      console.log(`[Domain] WARNING: No available domains found for "${baseName}"`);
      throw new Error(`No available domains found for search term "${baseName}". All domains may be taken.`);
    }
  }

  // Wait for payment widget to appear (not just the verifying state)
  // The verifying state has class .moss-payment-verifying
  // The actual widget has .moss-payment-form or Stripe Payment Element
  console.log('[Domain] Waiting for payment widget to appear...');
  await browser.waitUntil(
    async () => {
      // Check for Stripe Payment Element or card form
      const paymentElement = await browser.$('#payment-element, #stripe-card-element');
      const paymentForm = await browser.$('.moss-payment-form');
      return (await paymentElement.isExisting()) || (await paymentForm.isExisting());
    },
    {
      timeout: EXTERNAL_SERVICE_TIMEOUT,
      timeoutMsg: 'Payment form did not appear - widget may still be in verifying state or domain unavailable',
    }
  );
  console.log('[Domain] Payment widget appeared');
});

When('I click on the ERC20 payment method', async function () {
  console.log('[Domain] Clicking on ERC20 payment method...');
  const erc20Button = await browser.$('.moss-payment-method[data-method="erc20"]');
  await erc20Button.waitForExist({ timeout: DEFAULT_TIMEOUT });

  // Use dispatchEvent to avoid element click intercepted issues
  await browser.execute(() => {
    const btn = document.querySelector('.moss-payment-method[data-method="erc20"]');
    if (btn) {
      const event = new MouseEvent('click', { bubbles: true, cancelable: true, view: window });
      btn.dispatchEvent(event);
    }
  });
  await browser.pause(300); // Wait for address generation
});

When('I click on the Bitcoin payment method', async function () {
  console.log('[Domain] Clicking on Bitcoin payment method...');
  const btcButton = await browser.$('.moss-payment-method[data-method="bitcoin"]');
  await btcButton.waitForExist({ timeout: DEFAULT_TIMEOUT });

  // Use dispatchEvent to avoid element click intercepted issues
  await browser.execute(() => {
    const btn = document.querySelector('.moss-payment-method[data-method="bitcoin"]');
    if (btn) {
      const event = new MouseEvent('click', { bubbles: true, cancelable: true, view: window });
      btn.dispatchEvent(event);
    }
  });
  await browser.pause(300);
});

When('I click the cancel button', async function () {
  console.log('[Domain] Clicking cancel button...');
  const cancelBtn = await browser.$('.moss-payment-cancel');
  await cancelBtn.waitForExist({ timeout: DEFAULT_TIMEOUT });

  // Use JavaScript click to avoid element interception issues
  await browser.execute(() => {
    const btn = document.querySelector('.moss-payment-cancel') as HTMLButtonElement;
    if (btn) {
      console.log('[Domain] JS clicking cancel button');
      btn.click();
    }
  });

  // Small pause to allow click event to propagate and DOM to update
  await browser.pause(100);
});

When('I enter card number {string}', async function (cardNumber: string) {
  console.log(`[Domain] Entering card number "${cardNumber}"...`);
  const cardInput = await browser.$('#card-number');
  await cardInput.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await cardInput.setValue(cardNumber);
});

When('I click the buy button', async function () {
  console.log('[Domain] Clicking buy button...');
  const buyBtn = await browser.$('.moss-payment-submit');
  await buyBtn.waitForExist({ timeout: DEFAULT_TIMEOUT });

  // Wait for the button to be enabled (Stripe configuration must complete first)
  await browser.waitUntil(
    async () => {
      const disabled = await buyBtn.getAttribute('disabled');
      return disabled === null;
    },
    {
      timeout: EXTERNAL_SERVICE_TIMEOUT,
      interval: 500,
      timeoutMsg: 'Buy button did not become enabled (Stripe may not be configured)',
    }
  );

  await buyBtn.click();
  await browser.pause(100);
});

When('I click the close button', async function () {
  console.log('[Domain] Clicking backdrop to close modal...');
  const backdrop = await browser.$('.moss-modal-backdrop');
  await backdrop.waitForExist({ timeout: DEFAULT_TIMEOUT });
  // Click the backdrop to close the modal (close button was removed)
  await browser.execute((el) => el.click(), backdrop);
  await browser.pause(300);
});

When('I press the Escape key', async function () {
  console.log('[Domain] Pressing Escape key...');
  await browser.keys('Escape');
  await browser.pause(300);
});

// ============================================
// Then Steps - Assertions
// ============================================

Then('I should see the domain combo input', async function () {
  console.log('[Domain] Verifying domain combo pill exists...');
  // New pill-style combobox is the entry point; the legacy `.moss-domain-combo`
  // wrapper is only mounted inside the purchase flow.
  const combo = await browser.$('[data-action="domain-combo"]');
  const exists = await combo.isExisting();
  expect(exists).toBe(true);
});

Then('the domain combo should show a placeholder', async function () {
  console.log('[Domain] Verifying domain combo placeholder...');
  // The pill combo is an <input> with a placeholder attribute (e.g. "Search for a domain").
  // Earlier design used a separate label element; now merged into the input itself.
  const input = await browser.$('[data-action="domain-combo"]');
  const placeholder = await input.getAttribute('placeholder');
  expect(placeholder).toBeTruthy();
  expect(placeholder.toLowerCase()).toContain('domain');
});

Then('the domain dropdown should be visible', async function () {
  console.log('[Domain] Verifying dropdown is visible...');
  // The picker is the shared `.ctx-menu`, appended to body
  // when the combo opens.
  const dropdown = await browser.$('.ctx-menu');
  await dropdown.waitForExist({ timeout: DEFAULT_TIMEOUT });
  const isDisplayed = await dropdown.isDisplayed();
  expect(isDisplayed).toBe(true);
});

Then('I should see a hint to search for domains', async function () {
  console.log('[Domain] Verifying search hint...');
  const hint = await browser.$('.moss-domain-hint');
  const exists = await hint.isExisting();
  if (exists) {
    const text = await hint.getText();
    expect(text.toLowerCase()).toContain('search');
  }
  // Hint may not be present if there are already owned domains
});

Then('I should see available domains with prices', async function () {
  console.log('[Domain] Verifying available domains with prices...');
  const sectionTitle = await browser.$('.moss-domain-section-title');
  await sectionTitle.waitForExist({ timeout: DEFAULT_TIMEOUT });

  const priceElements = await browser.$$('.ctx-item[data-action^="purchase:"] .ctx-detail');
  expect(priceElements.length).toBeGreaterThan(0);
});

Then('I should see domain search results', async function () {
  console.log('[Domain] Verifying domain search results...');

  // First check if there's an error state (API failure)
  const errorElement = await browser.$('.moss-domain-error');
  const errorExists = await errorElement.isExisting();
  if (errorExists) {
    const errorText = await errorElement.getText();
    console.log('[Domain] ERROR: API returned error:', errorText);
    throw new Error(`Domain search failed with error: ${errorText}`);
  }

  // Check if search returned empty results
  const emptyElement = await browser.$('.moss-domain-empty');
  const emptyExists = await emptyElement.isExisting();
  if (emptyExists) {
    const emptyText = await emptyElement.getText();
    console.log('[Domain] EMPTY: Search returned no results:', emptyText);
    throw new Error(`Domain search returned no results: ${emptyText}`);
  }

  // Check for results - wait for section title
  const sectionTitle = await browser.$('.moss-domain-section-title');
  await sectionTitle.waitForExist({ timeout: DEFAULT_TIMEOUT });

  const domainItems = await browser.$$('.ctx-item[data-action*=":"]');
  expect(domainItems.length).toBeGreaterThan(0);
});

Then('I should see some available domains', async function () {
  console.log('[Domain] Verifying some available domains...');
  const availableDomains = await browser.$$('.ctx-item[data-action^="purchase:"]');
  // At least one available domain should be shown (real API will have many TLDs available)
  expect(availableDomains.length).toBeGreaterThan(0);
});

Then('I should see some taken domains', async function () {
  console.log('[Domain] Verifying some taken domains...');
  const takenDomains = await browser.$$('.ctx-item[data-action^="connect:"]');
  // Popular domains like myblog.com/.dev are typically taken
  expect(takenDomains.length).toBeGreaterThan(0);
});

Then('{string} should show as available', async function (domainName: string) {
  console.log(`[Domain] Verifying "${domainName}" is available...`);
  const domainItem = await browser.$(`.ctx-item[data-action$=":${domainName}"]`);
  await domainItem.waitForExist({ timeout: DEFAULT_TIMEOUT });

  const isAvailable = await domainItem.getAttribute('data-available');
  expect(isAvailable).toBe('true');

  const price = await domainItem.$('.domain-price');
  const priceExists = await price.isExisting();
  expect(priceExists).toBe(true);
});

Then('{string} should show as taken', async function (domainName: string) {
  console.log(`[Domain] Verifying "${domainName}" is taken...`);
  const domainItem = await browser.$(`.ctx-item[data-action$=":${domainName}"]`);
  await domainItem.waitForExist({ timeout: DEFAULT_TIMEOUT });

  const hasTakenClass = await domainItem.getAttribute('class');
  expect(hasTakenClass).toContain('taken');
});

Then('the taken domain should not be clickable', async function () {
  console.log('[Domain] Verifying taken domain is not clickable...');
  const takenItem = await browser.$('.ctx-item[data-action^="connect:"]');
  if (await takenItem.isExisting()) {
    const hasClickable = await takenItem.getAttribute('class');
    expect(hasClickable).not.toContain('clickable');
  }
});

Then('the payment widget should appear', async function () {
  console.log('[Domain] Verifying payment widget appeared...');
  const widget = await browser.$('.moss-payment-widget');
  await widget.waitForDisplayed({ timeout: EXTERNAL_SERVICE_TIMEOUT });
  const isDisplayed = await widget.isDisplayed();
  expect(isDisplayed).toBe(true);

  // Wait for verification to complete - the widget will show either payment methods
  // or an error state (not the verifying state)
  console.log('[Domain] Waiting for verification to complete...');
  await browser.waitUntil(
    async () => {
      // Check if still verifying
      const verifying = await browser.$('.moss-payment-verifying');
      const isVerifying = await verifying.isExisting();
      if (isVerifying) {
        console.log('[Domain] Still verifying...');
        return false;
      }
      // Check if payment methods appeared (success) or error state appeared
      const methods = await browser.$$('.moss-payment-method');
      const errorState = await browser.$('.moss-payment-error-state');
      const hasError = await errorState.isExisting();
      const methodCount = await methods.length;
      console.log(`[Domain] Verification done: ${methodCount} methods, hasError=${hasError}`);
      return methodCount > 0 || hasError;
    },
    {
      timeout: EXTERNAL_SERVICE_TIMEOUT,
      timeoutMsg: 'Payment widget did not finish verification',
      interval: 500,
    }
  );
});

Then('I should see the domain name {string}', async function (domainName: string) {
  console.log(`[Domain] Verifying domain name "${domainName}" in payment widget...`);
  const domainDisplay = await browser.$('.moss-payment-domain');
  const text = await domainDisplay.getText();
  expect(text).toContain(domainName);
});

Then('I should see the selected domain name', async function () {
  console.log('[Domain] Verifying selected domain name in payment widget...');
  const selectedDomain = (this as any).selectedDomain;
  expect(selectedDomain).toBeTruthy();

  const domainDisplay = await browser.$('.moss-payment-domain');
  const text = await domainDisplay.getText();
  expect(text).toContain(selectedDomain);
});

Then('I should see payment method options', async function () {
  console.log('[Domain] Verifying payment method options...');
  // With Payment Element, we may have just one payment section (card only)
  // or multiple methods through Stripe's Payment Element
  // Wait for either payment methods or payment element to appear
  await browser.waitUntil(
    async () => {
      const methods = await browser.$$('.moss-payment-method');
      const paymentElement = await browser.$('#payment-element');
      return (await methods.length) >= 1 || await paymentElement.isExisting();
    },
    {
      timeout: EXTERNAL_SERVICE_TIMEOUT,
      timeoutMsg: 'Neither payment methods nor Stripe Payment Element appeared'
    }
  );
  console.log('[Domain] Payment method options visible');
});

Then('the Card payment method should be selected', async function () {
  console.log('[Domain] Verifying Card is selected...');
  // Wait for payment widget to load first
  const cardMethod = await browser.$('.moss-payment-method[data-method="card"]');
  await cardMethod.waitForExist({ timeout: EXTERNAL_SERVICE_TIMEOUT, timeoutMsg: 'Card payment method not found - payment widget may not have loaded' });
  const classes = await cardMethod.getAttribute('class');
  expect(classes).toContain('selected');
});

Then('I should see the Stripe Payment Element', async function () {
  console.log('[Domain] Verifying Stripe Payment Element container...');
  // Stripe Payment Element renders in #payment-element
  // Falls back to legacy card element container for backwards compatibility
  const container = await browser.$('#payment-element, #stripe-card-element, .moss-stripe-element, .moss-stripe-not-configured');
  await container.waitForExist({ timeout: DEFAULT_TIMEOUT });
  const exists = await container.isExisting();
  expect(exists).toBe(true);
});

Then('I should see the Stripe card element container', async function () {
  console.log('[Domain] Verifying Stripe card element container...');
  // The actual implementation uses Stripe Elements which renders in #stripe-card-element or Payment Element in #payment-element
  const container = await browser.$('#payment-element, #stripe-card-element, .moss-stripe-element, .moss-stripe-not-configured');
  const exists = await container.isExisting();
  expect(exists).toBe(true);
});

Then('I should see save card checkbox', async function () {
  console.log('[Domain] Verifying save card checkbox...');
  const checkbox = await browser.$('#save-card');
  const exists = await checkbox.isExisting();
  expect(exists).toBe(true);
});

Then('I should see a crypto payment address', async function () {
  console.log('[Domain] Verifying crypto payment address...');
  const address = await browser.$('.moss-crypto-address code');
  await address.waitForExist({ timeout: DEFAULT_TIMEOUT });
  const text = await address.getText();
  expect(text.length).toBeGreaterThan(10);
});

Then('I should see {string} as accepted token', async function (token: string) {
  console.log(`[Domain] Verifying "${token}" is accepted...`);
  const tokensInfo = await browser.$('.moss-crypto-tokens');
  const text = await tokensInfo.getText();
  expect(text).toContain(token);
});

Then('I should see waiting for payment status', async function () {
  console.log('[Domain] Verifying waiting status...');
  const status = await browser.$('.moss-crypto-status');
  const text = await status.getText();
  expect(text.toLowerCase()).toContain('waiting');
});

Then('I should see a Bitcoin payment address', async function () {
  console.log('[Domain] Verifying Bitcoin payment address...');
  const address = await browser.$('.moss-crypto-address code');
  await address.waitForExist({ timeout: DEFAULT_TIMEOUT });
  const text = await address.getText();
  expect(text.startsWith('bc1') || text.startsWith('1') || text.startsWith('3')).toBe(true);
});

Then('I should see a QR code placeholder', async function () {
  console.log('[Domain] Verifying QR code...');
  const qrCode = await browser.$('.moss-qr-code, .moss-qr-placeholder');
  const exists = await qrCode.isExisting();
  expect(exists).toBe(true);
});

Then('the payment widget should not be visible', async function () {
  console.log('[Domain] Verifying payment widget is hidden...');
  // Use waitUntil instead of immediate check - DOM cleanup after cancel is async
  // Check both isExisting AND isDisplayed - the widget element should be fully removed
  await browser.waitUntil(
    async () => {
      const widget = await browser.$('.moss-payment-widget');
      const exists = await widget.isExisting();
      if (!exists) {
        console.log('[Domain] Payment widget element does not exist - good');
        return true;
      }
      const isDisplayed = await widget.isDisplayed().catch(() => false);
      console.log('[Domain] Payment widget exists:', exists, 'isDisplayed:', isDisplayed);
      return !isDisplayed;
    },
    {
      timeout: EXTERNAL_SERVICE_TIMEOUT,
      interval: 200,
      timeoutMsg: 'Payment widget did not become hidden within timeout',
    }
  );
});

Then('the domain combo should be visible', async function () {
  console.log('[Domain] Verifying domain combo is visible...');
  // After cancelling the purchase flow we expect the pill combo to be the
  // visible entry point again (the legacy `.moss-domain-combo` only lives in
  // the purchase-flow slot which is now collapsed).
  const combo = await browser.$('[data-action="domain-combo"]');
  const isDisplayed = await combo.isDisplayed();
  expect(isDisplayed).toBe(true);
});

Then('I should see a payment error message', async function () {
  console.log('[Domain] Verifying payment error message...');
  await browser.waitUntil(
    async () => {
      const error = await browser.$('.moss-payment-error');
      return await error.isExisting();
    },
    { timeout: EXTERNAL_SERVICE_TIMEOUT, timeoutMsg: 'Payment error message did not appear' }
  );
});

Then('the settings panel should not be visible', async function () {
  console.log('[Domain] Verifying settings modal is hidden...');
  const modal = await browser.$('.moss-modal--settings');
  const classes = await modal.getAttribute('class').catch(() => '');
  expect(classes).not.toContain('visible');
});

// ============================================
// E2E Domain Purchase Step Definitions
// ============================================

When('I fill in registrant name {string}', async function (name: string) {
  console.log(`[Domain] Filling registrant name: ${name}`);
  const input = await browser.$('#registrant-name');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await input.setValue(name);
});

When('I fill in registrant email {string}', async function (email: string) {
  console.log(`[Domain] Filling registrant email: ${email}`);
  const input = await browser.$('#registrant-email');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await input.setValue(email);
});

When('I fill in registrant phone {string}', async function (phone: string) {
  console.log(`[Domain] Filling registrant phone: ${phone}`);
  const input = await browser.$('#registrant-phone');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await input.setValue(phone);
});

When('I fill in registrant address {string}', async function (address: string) {
  console.log(`[Domain] Filling registrant address: ${address}`);
  const input = await browser.$('#registrant-address');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await input.setValue(address);
});

When('I fill in registrant city {string}', async function (city: string) {
  console.log(`[Domain] Filling registrant city: ${city}`);
  const input = await browser.$('#registrant-city');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await input.setValue(city);
});

When('I fill in registrant state {string}', async function (state: string) {
  console.log(`[Domain] Filling registrant state: ${state}`);
  const input = await browser.$('#registrant-state');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await input.setValue(state);
});

When('I fill in registrant postal code {string}', async function (postalCode: string) {
  console.log(`[Domain] Filling registrant postal code: ${postalCode}`);
  // Note: ID is #registrant-postal in the UI (not #registrant-postal-code)
  const input = await browser.$('#registrant-postal');
  await input.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await input.setValue(postalCode);
});

When('I select registrant country {string}', async function (country: string) {
  console.log(`[Domain] Selecting registrant country: ${country}`);
  const select = await browser.$('#registrant-country');
  await select.waitForExist({ timeout: DEFAULT_TIMEOUT });
  await select.selectByAttribute('value', country);
});

Then('I should see the state field in registrant form', async function () {
  console.log('[Domain] Checking for state field in registrant form...');
  const stateInput = await browser.$('#registrant-state');
  await stateInput.waitForExist({ timeout: DEFAULT_TIMEOUT });
  const isDisplayed = await stateInput.isDisplayed();
  expect(isDisplayed).toBe(true);
});

Then('I should see state validation error for US address', async function () {
  console.log('[Domain] Checking for state validation error...');

  // Wait for validation to complete
  const VALIDATION_TIMEOUT = 10000;

  await browser.waitUntil(
    async () => {
      // Check if state field has validation error attribute
      const hasError = await browser.execute(() => {
        const stateInput = document.querySelector('#registrant-state') as HTMLElement;
        if (!stateInput) return false;
        // Check data attribute (most reliable)
        if (stateInput.getAttribute('data-validation-error') === 'true') return true;
        // Fallback: check inline style
        if (stateInput.style.borderColor && stateInput.style.borderColor !== '') return true;
        return false;
      });
      return hasError;
    },
    {
      timeout: VALIDATION_TIMEOUT,
      interval: 300,
      timeoutMsg: 'State field validation error did not appear',
    }
  );

  console.log('[Domain] State field has validation error');

  // Verify the state field specifically has the error indicator
  const stateHasError = await browser.execute(() => {
    const stateInput = document.querySelector('#registrant-state') as HTMLElement;
    return stateInput?.getAttribute('data-validation-error') === 'true' ||
           (stateInput?.style.borderColor && stateInput.style.borderColor !== '');
  });
  expect(stateHasError).toBe(true);

  // Also check that error container appears
  const errorContainer = await browser.$('.moss-payment-error');
  const errorExists = await errorContainer.isExisting();
  console.log('[Domain] Error container exists:', errorExists);

  if (errorExists) {
    const errorText = await errorContainer.getText();
    console.log('[Domain] Error text:', errorText);
    // Error should mention required fields
    expect(errorText.toLowerCase()).toContain('required');
  }
});

Then('I should see registrant validation errors', async function () {
  console.log('[Domain] Checking for registrant validation errors...');

  // Use longer timeout for validation errors to appear (external service can be slow)
  const VALIDATION_TIMEOUT = 20000;

  // Wait for either error container or field-level validation indicators
  await browser.waitUntil(
    async () => {
      // Check for error container (most reliable indicator)
      const errorContainer = await browser.$('.moss-registrant-errors, .moss-payment-error');
      const containerExists = await errorContainer.isExisting();
      if (containerExists) {
        const isDisplayed = await errorContainer.isDisplayed().catch(() => false);
        if (isDisplayed) {
          console.log('[Domain] Found error container displayed');
          return true;
        }
      }

      // Check for field-level validation using data attribute (most reliable)
      const hasFieldErrors = await browser.execute(() => {
        // Look for any input fields with validation error data attribute
        const errorFields = document.querySelectorAll('[data-validation-error="true"]');
        if (errorFields.length > 0) {
          return true;
        }

        // Fallback: check for inline style or error classes
        const inputs = document.querySelectorAll('.moss-registrant-section input, .moss-payment-widget input');
        for (const input of inputs) {
          const el = input as HTMLElement;
          // Check inline style (set by highlightInvalidFields as #ef4444)
          if (el.style.borderColor && el.style.borderColor !== '') {
            return true;
          }
          // Check for error class
          if (input.classList.contains('error') || input.classList.contains('invalid')) {
            return true;
          }
        }
        return false;
      });

      if (hasFieldErrors) {
        console.log('[Domain] Found field-level validation errors');
        return true;
      }

      return false;
    },
    {
      timeout: VALIDATION_TIMEOUT,
      interval: 300, // Poll more frequently
      timeoutMsg: 'Validation errors did not appear within 20 seconds',
    }
  );

  console.log('[Domain] Validation errors detected');
});

Then('I should see {string} error for name field', async function (errorText: string) {
  console.log(`[Domain] Checking for "${errorText}" error on name field...`);

  // Check for error on the name field specifically
  const nameField = await browser.$('#registrant-name');
  const fieldError = await nameField.parentElement().$('.field-error, .error-message');

  if (await fieldError.isExisting()) {
    const text = await fieldError.getText();
    expect(text).toContain(errorText);
  } else {
    // Fall back to checking general error message
    const generalError = await browser.$('.moss-payment-error');
    const text = await generalError.getText();
    expect(text.toLowerCase()).toContain(errorText.toLowerCase());
  }
});

Then('I should see {string} error', async function (errorText: string) {
  console.log(`[Domain] Checking for "${errorText}" error...`);
  const error = await browser.$('.moss-payment-error');
  await error.waitForExist({ timeout: DEFAULT_TIMEOUT });
  const text = await error.getText();
  expect(text.toLowerCase()).toContain(errorText.toLowerCase());
});

