import { test, expect } from '../../support/browser-test';
import { mountController, calls } from './harness/stable-layout-page';
import { watchLayout, expectStill, itemAt } from './harness/stability';

const row = (name: string) => `tr[data-email="${name}@example.com"]`;
const remove = (name: string) => `${row(name)} [data-action="remove"]`;

for (const name of ['a', 'b', 'c']) {
  test(`subscribers remove ${name}: holds the row through confirmation, IPC and concurrent refresh`, async ({ page }) => {
    await mountController(page, 'subscribers');
    const button = page.locator(remove(name));
    const box = (await button.boundingBox())!;
    const point = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    await button.focus();
    await page.evaluate(() => {
      const gate = (window as any).layoutGate;
      gate.hold('email_remove_subscriber');
      gate.savedRows = Array.from(document.querySelectorAll('tr[data-email]'));
      gate.savedButtons = Array.from(document.querySelectorAll('tr[data-email] button'));
    });
    const watch = await watchLayout(page, { items: 'tr[data-email]', key: 'data-email' });
    await button.click();
    await expect(button).toHaveAttribute('aria-busy', 'true');
    await button.dispatchEvent('click');
    await expect(page.locator('.moss-modal--confirm')).toHaveCount(1);
    await page.locator('.moss-modal--confirm [data-action="confirm"]').click();
    await expect.poll(() => calls(page, 'email_remove_subscriber')).toBe(1);
    await button.dispatchEvent('click');
    await page.evaluate(() => (window as any).layoutGate.refreshSubscribers());
    await expect.poll(() => calls(page, 'email_list_subscribers')).toBeGreaterThan(1);
    // Bring the pointer back while IPC is held. The overlay's pointerleave must not close gaps.
    await page.mouse.move(point.x, point.y);
    await page.evaluate(() => (window as any).layoutGate.release('email_remove_subscriber'));
    await expect(page.locator(row(name))).toHaveAttribute('data-removed', 'true');
    await expect(page.locator('.moss-subscribers__count')).toHaveText('2');
    const next = name === 'a' ? 'b' : name === 'b' ? 'c' : null;
    const result = await watch.settle({ until: async () => await calls(page, 'email_list_subscribers') >= 3 });
    expectStill(result, { focusTo: next ? `${next}@example.com` : null });
    expect(await itemAt(page, point, 'tr[data-email]', 'data-email')).toBe(`${name}@example.com`);
    expect(await page.evaluate(() => {
      const gate = (window as any).layoutGate;
      return gate.savedRows.every((node: Element) => node.isConnected)
        && gate.savedButtons.every((node: Element) => node.isConnected);
    })).toBe(true);
    if (next) await expect(page.locator(remove(next))).toBeFocused();
    else await expect(page.locator('.moss-subscribers__table')).toBeFocused();
    await page.mouse.click(point.x, point.y);
    expect(await calls(page, 'email_remove_subscriber')).toBe(1);
    await page.mouse.move(590, 290);
    await expect(page.locator(row(name))).toHaveCount(0);
    await expect(page.locator('tr[data-email]')).toHaveCount(2);
  });
}

test('subscribers cancellation and failed IPC leave the same usable controls; last removal focuses the list', async ({ page }) => {
  await mountController(page, 'subscribers');
  const button = page.locator(remove('a'));
  await button.click();
  await page.locator('.moss-modal--confirm [data-action="cancel"]').click();
  await expect(button).toBeEnabled();
  expect(await calls(page, 'email_remove_subscriber')).toBe(0);
  await page.evaluate(() => (window as any).layoutGate.hold('email_remove_subscriber'));
  await button.click();
  await page.locator('.moss-modal--confirm [data-action="confirm"]').click();
  await expect.poll(() => calls(page, 'email_remove_subscriber')).toBe(1);
  await page.evaluate(() => (window as any).layoutGate.release('email_remove_subscriber', true));
  await expect(button).toBeEnabled();
  await expect(page.locator('[data-slot="subscribers-error"]')).toContainText('held failure');
  for (const name of ['a', 'b', 'c']) {
    await page.locator(remove(name)).click();
    await page.locator('.moss-modal--confirm [data-action="confirm"]').click();
    await expect(page.locator(row(name))).toHaveAttribute('data-removed', 'true');
  }
  await expect(page.locator('.moss-subscribers__count')).toHaveText('0');
  await expect(page.locator('.moss-subscribers__table')).toBeFocused();
  await page.mouse.move(590, 290);
  await expect(page.locator('tr[data-email]')).toHaveCount(0);
  await expect(page.locator('.moss-subscribers__empty-row')).toBeVisible();
});

test('subscribers refresh preserves survivor order, controls and focus while new rows join below', async ({ page }) => {
  await mountController(page, 'subscribers');
  await page.locator(remove('b')).focus();
  const watch = await watchLayout(page, { items: 'tr[data-email]', key: 'data-email' });
  await page.evaluate(() => {
    const gate = (window as any).layoutGate;
    const rows = gate.answers.email_list_subscribers;
    gate.answers.email_list_subscribers = [rows[2], { ...rows[1], status: 'bounced' }, rows[0], { ...rows[0], email: 'd@example.com' }];
    gate.refreshSubscribers();
  });
  const result = await watch.settle({ until: async () => await page.locator(row('d')).count() === 1 });
  expectStill(result, { appears: ['d@example.com'] });
  expect(await page.locator('tr[data-email]').evaluateAll((nodes) => nodes.map((n) => n.getAttribute('data-email'))))
    .toEqual(['a@example.com', 'b@example.com', 'c@example.com', 'd@example.com']);
  await expect(page.locator(`${row('b')} .moss-subscribers__td-status`)).toHaveText('✗');
  await expect(page.locator(remove('b'))).toBeFocused();
});

test('subscribers: an address removed and added again shows once its old row has closed', async ({ page }) => {
  await mountController(page, 'subscribers');
  await page.locator(remove('a')).click();
  await page.locator('.moss-modal--confirm [data-action="confirm"]').click();
  await expect(page.locator(row('a'))).toHaveAttribute('data-removed', 'true');
  await page.mouse.move(590, 290);
  await expect(page.locator(row('a'))).toHaveCount(0);
  // The list still names a: it was added back after the removal.
  await page.evaluate(() => (window as any).layoutGate.refreshSubscribers());
  await expect(page.locator(row('a'))).toHaveCount(1);
  await expect(page.locator(row('a'))).not.toHaveAttribute('data-removed', 'true');
});
