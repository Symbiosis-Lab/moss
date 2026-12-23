/**
 * UI Redesign Step Definitions
 *
 * Steps for verifying the publication panel UI redesign:
 * - Website button is marked as primary
 * - Settings modal opens from right-click on the website button
 * - Website settings opens to domain section
 */

import { Given, When, Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';

// Helper to get website button element
async function getWebsiteButton() {
  return await $('[data-platform="website"]');
}

// Helper to get syndicator buttons
async function getSyndicatorButtons() {
  return await $$('.moss-syndication-buttons .moss-syndication-button');
}

// Helper to get settings modal
async function getSettingsModal() {
  return await $('.moss-modal--settings');
}

// Step: Then the website button should have the "primary" class
Then('the website button should have the {string} class', async function (className: string) {
  // Use waitUntil so async state updates (e.g. settings-active applied after a
  // click handler resolves) are given time to propagate before the assertion.
  // The prior approach read the class attribute exactly once immediately after
  // a 100 ms pause, which was racy on loaded CI runners.
  const expectedFragment = className === 'primary' ? 'moss-syndication-button-primary' : className;

  await browser.waitUntil(
    async () => {
      const button = await getWebsiteButton();
      const classes = await button.getAttribute('class').catch(() => '');
      return (classes ?? '').includes(expectedFragment);
    },
    {
      timeout: 5000,
      interval: 100,
      timeoutMsg: `Website button did not receive class "${expectedFragment}" within 5s`,
    }
  );
});

// Step: Then the website button should not have the "enabled" class
Then('the website button should not have the {string} class', async function (className: string) {
  // Use waitUntil so state removals (applied async after click/event handling)
  // are given time to settle before the assertion.
  await browser.waitUntil(
    async () => {
      const button = await getWebsiteButton();
      const classes = await button.getAttribute('class').catch(() => '');
      return !(classes ?? '').includes(className);
    },
    {
      timeout: 5000,
      interval: 100,
      timeoutMsg: `Website button still had class "${className}" after 5s`,
    }
  );
});

// Step: When I click the website button main area
When('I click the website button main area', async function () {
  // Use JavaScript click to avoid "element click intercepted" errors
  // This can happen if tooltips or other elements are overlaying the button
  await browser.execute(() => {
    const button = document.querySelector('[data-platform="website"]') as HTMLButtonElement;
    if (button) {
      button.click();
    }
  });
  await browser.pause(100);
});

// Step: When I right-click the website button
When('I right-click the website button', async function () {
  // The corner 3-dot was replaced by right-click on the channel button
  // — dispatch a contextmenu event.
  await browser.execute(() => {
    const websiteButton = document.querySelector('[data-platform="website"]');
    if (websiteButton) {
      const event = new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        view: window,
      });
      websiteButton.dispatchEvent(event);
    }
  });
  // Wait for settings modal to open
  await browser.pause(300);
});

// Step: Then the settings modal should be visible
Then('the settings modal should be visible', async function () {
  const modal = await getSettingsModal();
  const hasVisibleClass = await modal.getAttribute('class');
  expect(hasVisibleClass).toContain('visible');
});

// Step: Then the settings panel should be visible (alias for backward compat)
Then('the settings panel should be visible', async function () {
  const modal = await getSettingsModal();
  const hasVisibleClass = await modal.getAttribute('class');
  expect(hasVisibleClass).toContain('visible');
});

// Step: Then the settings modal should not be visible
Then('the settings modal should not be visible', async function () {
  const modal = await getSettingsModal();
  const hasVisibleClass = await modal.getAttribute('class');
  expect(hasVisibleClass).not.toContain('visible');
});

// Step: Then syndicator buttons should have the "settings-inactive" class
Then('syndicator buttons should have the {string} class', async function (className: string) {
  const buttons = await getSyndicatorButtons();
  for (const button of buttons) {
    const classes = await button.getAttribute('class');
    expect(classes).toContain(className);
  }
});

// Step: Then syndicator buttons should not have the "settings-inactive" class
Then('syndicator buttons should not have the {string} class', async function (className: string) {
  const buttons = await getSyndicatorButtons();
  for (const button of buttons) {
    const classes = await button.getAttribute('class');
    expect(classes).not.toContain(className);
  }
});

// Step: When I click the settings modal close button
When('I click the settings modal close button', async function () {
  const backdrop = await $('.moss-modal-backdrop');
  // Click the backdrop to close the modal (close button was removed)
  await browser.execute((el) => el.click(), backdrop);
  // Wait for modal to close
  await browser.pause(300);
});

// Step: When I click the settings panel close button (alias for backward compat)
When('I click the settings panel close button', async function () {
  const backdrop = await $('.moss-modal-backdrop');
  await browser.execute((el) => el.click(), backdrop);
  await browser.pause(300);
});

// Step: Then the settings modal should contain "Domain"
Then('the settings modal should contain {string}', async function (text: string) {
  // Wait for section content to render (mount is async)
  await browser.waitUntil(
    async () => {
      const content = await $('.moss-settings-content');
      const contentText = await content.getText().catch(() => '');
      return contentText.includes(text);
    },
    {
      timeout: 10000,
      interval: 200,
      timeoutMsg: `Settings modal content did not contain "${text}" within timeout`,
    }
  );
});

// Step: Then the settings panel should contain "Domain" (alias for backward compat)
Then('the settings panel should contain {string}', async function (text: string) {
  // Wait for section content to render (mount is async)
  await browser.waitUntil(
    async () => {
      const content = await $('.moss-settings-content');
      const contentText = await content.getText().catch(() => '');
      return contentText.includes(text);
    },
    {
      timeout: 10000,
      interval: 200,
      timeoutMsg: `Settings modal content did not contain "${text}" within timeout`,
    }
  );
});

// Step: And the settings modal should not contain "Site Name"
Then('the settings modal should not contain {string}', async function (text: string) {
  const content = await $('.moss-settings-content');
  const contentText = await content.getText();
  expect(contentText).not.toContain(text);
});

// Step: And the settings panel should not contain "Site Name" (alias for backward compat)
Then('the settings panel should not contain {string}', async function (text: string) {
  const content = await $('.moss-settings-content');
  const contentText = await content.getText();
  expect(contentText).not.toContain(text);
});

// Step: Given I navigate to a non-article page
Given('I navigate to a non-article page', async function () {
  // Navigate to a non-article page like /about or homepage
  // This triggers the PREVIEW_URL_CHANGED event with isArticle: false
  await browser.execute(() => {
    const win = window as any;
    if (win.__MOSS_EVENT_BUS__) {
      win.__MOSS_EVENT_BUS__.emit('PREVIEW_URL_CHANGED', {
        urlPath: '/about',
        isArticle: false,
      });
    }
  });
  await browser.pause(100);
});

// Step: Then syndicator buttons should be disabled
Then('syndicator buttons should be disabled', async function () {
  const buttons = await getSyndicatorButtons();
  for (const button of buttons) {
    const isDisabled = await button.getAttribute('disabled');
    expect(isDisabled).not.toBeNull();
  }
});

// Step: But the website button should not be disabled
Then('the website button should not be disabled', async function () {
  const button = await getWebsiteButton();
  const isDisabled = await button.getAttribute('disabled');
  expect(isDisabled).toBeNull();
});
