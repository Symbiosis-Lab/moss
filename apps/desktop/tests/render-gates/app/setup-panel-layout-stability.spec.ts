import { test, expect } from '../../support/browser-test';
import { mountController, calls } from './harness/stable-layout-page';
import { watchLayout, expectStill } from './harness/stability';

for (const [action, command] of [
  ['recheck', 'deployment_setup_recheck'], ['dismiss', 'deployment_setup_dismiss'], ['send-logs', 'send_logs'],
]) {
  test(`setup ${action}: held IPC survives snapshots and the 30s redraw, then recovers`, async ({ page }) => {
    await page.clock.install();
    await mountController(page);
    const control = page.locator(`[data-setup-action="${action}"]`);
    const label = await control.textContent();
    await page.evaluate((cmd) => (window as any).layoutGate.hold(cmd), command);
    const watch = await watchLayout(page, { items: '[data-setup-action]', key: 'data-setup-action' });
    await control.click();
    await expect(control).toHaveAttribute('aria-busy', 'true');
    await expect(control).toHaveText(label!);
    await page.evaluate(() => {
      const gate = (window as any).layoutGate;
      gate.emit('deployment-setup-state', gate.snapshot);
    });
    await page.clock.fastForward(30_000);
    await expect(control).toHaveAttribute('aria-busy', 'true');
    // dispatchEvent bypasses native disabled suppression, and tests the anchor too.
    await control.dispatchEvent('click');
    expect(await calls(page, command)).toBe(1);
    await page.evaluate((cmd) => (window as any).layoutGate.release(cmd, true), command);
    expectStill(await watch.settle({ until: async () => (await control.getAttribute('aria-busy')) === 'false' }));
    await expect(control).toHaveText(label!);
    await control.click();
    await expect.poll(() => calls(page, command)).toBe(2);
    await expect(control).toHaveAttribute('aria-busy', 'false');
  });
}

test('setup: a held action finishing after unmount cannot repaint or restart the timer', async ({ page }) => {
  await page.clock.install();
  await mountController(page);
  await page.evaluate(() => (window as any).layoutGate.hold('send_logs'));
  await page.locator('[data-setup-action="send-logs"]').click();
  await page.evaluate(() => {
    (window as any).layoutGate.unmount();
    (window as any).layoutGate.release('send_logs', true);
  });
  await page.clock.fastForward(60_000);
  await expect(page.locator('#controller')).toBeEmpty();
});
