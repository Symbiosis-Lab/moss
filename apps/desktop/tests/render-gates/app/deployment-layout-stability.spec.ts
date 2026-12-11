import { test, expect } from '../../support/browser-test';
import { mountController, calls } from './harness/stable-layout-page';
import { watchLayout, expectStill } from './harness/stability';

const INPUT = '[data-action="domain-combo"]';

test('domain probes preserve the draft, caret, dropdown, setup action and purchase host', async ({ page }) => {
  await page.clock.install();
  await mountController(page, 'deployment');
  await expect(page.locator('[data-setup-action="send-logs"]')).toBeVisible();
  await expect.poll(() => calls(page, 'probe_domain')).toBe(1);
  await page.evaluate(() => (window as any).layoutGate.hold('send_logs'));
  await page.locator('[data-setup-action="send-logs"]').click();
  await page.locator(INPUT).fill('my-new-domain');
  await page.locator(INPUT).evaluate((el: HTMLInputElement) => el.setSelectionRange(3, 6));
  await page.clock.fastForward(300);
  await expect(page.locator('.ctx-menu')).toBeVisible();
  await page.evaluate(() => {
    const gate = (window as any).layoutGate;
    gate.nodes = [document.querySelector('[data-action="domain-combo"]'), document.querySelector('.ctx-menu'),
      document.querySelector('[data-slot="setup-panel"]'), document.querySelector('[data-slot="purchase-flow"]'),
      document.querySelector('[data-setup-action="send-logs"]'), document.querySelector('.moss-domain-stamp')];
  });
  const watch = await watchLayout(page, { items: '[data-slot="domain-panel"], [data-slot="setup-panel"], [data-slot="purchase-flow"]', key: 'data-slot' });
  await page.clock.fastForward(30_000);
  const result = await watch.settle({ until: async () => await calls(page, 'probe_domain') === 2 });
  expectStill(result);
  await expect(page.locator(INPUT)).toHaveValue('my-new-domain');
  expect(await page.locator(INPUT).evaluate((el: HTMLInputElement) => [el.selectionStart, el.selectionEnd])).toEqual([3, 6]);
  await expect(page.locator(INPUT)).toBeFocused();
  await expect(page.locator('.ctx-menu')).toBeVisible();
  expect(await page.evaluate(() => (window as any).layoutGate.nodes.every((node: Element) => node?.isConnected))).toBe(true);
  expect(await calls(page, 'deployment_setup_get_snapshot')).toBe(1);
  await expect(page.locator('[data-setup-action="send-logs"]')).toHaveAttribute('aria-busy', 'true');
  await page.locator('[data-setup-action="send-logs"]').dispatchEvent('click');
  expect(await calls(page, 'send_logs')).toBe(1);
});

test('domain pending inline email verification survives probe ticks and the initial network poll', async ({ page }) => {
  await page.clock.install();
  await mountController(page, 'deployment-email', ['check_subscription_status']);
  await page.locator(INPUT).click();
  await expect(page.locator('.ctx-menu')).toBeVisible();
  await page.getByText('Bought a domain from another folder? Sign in with the same email to see it.').click();
  const email = page.locator('[data-slot="purchase-flow"] input[type="email"]');
  await email.fill('reader@example.com');
  await page.evaluate(() => (window as any).layoutGate.release('check_subscription_status'));
  await expect(page.locator('[data-field="subscription"]')).toBeVisible();
  await expect(email).toBeFocused();
  await page.evaluate(() => (window as any).layoutGate.hold('request_email_verification'));
  await page.locator('[data-action="verify"]').click();
  await email.focus();
  await page.evaluate(() => {
    (window as any).layoutGate.email = document.querySelector('[data-slot="purchase-flow"] input');
  });
  await page.clock.fastForward(30_000);
  await expect.poll(() => calls(page, 'probe_domain')).toBe(2);
  await expect(email).toHaveValue('reader@example.com');
  await expect(email).toBeFocused();
  expect(await page.evaluate(() => (window as any).layoutGate.email.isConnected)).toBe(true);
  await expect(page.locator('[data-action="verify"]')).toBeDisabled();
  await page.locator('[data-action="verify"]').dispatchEvent('click');
  expect(await calls(page, 'request_email_verification')).toBe(1);
  expect(await calls(page, 'deployment_setup_get_snapshot')).toBe(1);
});

test('domain busy-to-resting updates retain subregions and Escape reads the latest committed host', async ({ page }) => {
  await mountController(page, 'domain-panel');
  const busy = {
    host: 'example.com', resting: false, state: { tone: 'pending', label: 'Connecting' }, stamp: 'checked 1 second ago',
    ledger: { steps: [{ label: 'Linked', state: 'done' }, { label: 'Waiting for DNS', state: 'active' }] },
    records: { rows: [{ type: 'A', name: '@', value: '192.0.2.1' }] },
  };
  await page.evaluate((panel) => (window as any).layoutGate.renderDomain({ panel, pillValue: 'example.com' }), busy);
  await page.locator(INPUT).fill('draft.example');
  await page.locator(INPUT).evaluate((el: HTMLInputElement) => el.setSelectionRange(2, 4));
  await page.evaluate(() => {
    (window as any).layoutGate.input = document.querySelector('[data-action="domain-combo"]');
  });
  await page.locator(INPUT).hover();
  const watch = await watchLayout(page, { items: '[data-domain-region]', key: 'data-domain-region' });
  await page.evaluate((panel) => {
    (window as any).layoutGate.renderDomain({ panel: { ...panel, resting: true, state: { tone: 'ok', label: 'Live' } }, pillValue: 'latest.example' });
  }, busy);
  const result = await watch.settle({ until: async () => await page.locator('.moss-domain-state-label').textContent() === 'Live' });
  expectStill(result, { resizes: ['state'] });
  const records = page.locator('[data-domain-region="records"]');
  expect((await records.boundingBox())!.height).toBeGreaterThan(0);
  await page.mouse.move(1, 299);
  await expect(records).toBeHidden();
  await expect(page.locator(INPUT)).toHaveValue('draft.example');
  expect(await page.evaluate(() => (window as any).layoutGate.input.isConnected)).toBe(true);
  await page.locator(INPUT).press('Escape');
  await expect(page.locator(INPUT)).toHaveValue('latest.example');
});

test('domain settling with the pointer elsewhere closes the detail at once', async ({ page }) => {
  await mountController(page, 'domain-panel');
  const busy = {
    host: 'example.com', resting: false, state: { tone: 'pending', label: 'Connecting' },
    records: { rows: [{ type: 'A', name: '@', value: '192.0.2.1' }] },
  };
  await page.evaluate((panel) => (window as any).layoutGate.renderDomain({ panel, pillValue: 'example.com' }), busy);
  await expect(page.locator('[data-domain-region="records"]')).toBeVisible();
  await page.evaluate((panel) => {
    (window as any).layoutGate.renderDomain({ panel: { ...panel, resting: true, state: { tone: 'ok', label: 'Live' } }, pillValue: 'example.com' });
  }, busy);
  await expect(page.locator('[data-domain-region="records"]')).toBeHidden();
});
