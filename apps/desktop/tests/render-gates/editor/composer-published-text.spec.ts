/**
 * The composer a publish opens shows the post as the site published it. The
 * harness's file and email defaults hold the edited post; its draft seed holds
 * the published one, as the real seed does when the post was edited during
 * the upload. Subject, preview and body must all come from the draft.
 */
import { test, expect } from '../../support/browser-test';

test('the composer shows the published subject, preview and body, not the edited file', async ({ page }) => {
  await page.addInitScript(() => {
    (window as any).__published = {
      subject: 'As published',
      preview: 'The published summary.',
      body: 'As published, before the edit.\n',
    };
  });
  await page.setViewportSize({ width: 690, height: 900 });
  await page.goto('/composer-harness.html?compose=en/on-solitude.md');
  await page.waitForSelector('.moss-composer__body .cm-content');

  await expect(page.locator('#composer-subject')).toHaveValue('As published');
  await expect(page.locator('.moss-composer__field--preview')).toHaveValue('The published summary.');
  const body = page.locator('.moss-composer__body .cm-content');
  await expect(body).toContainText('As published, before the edit.');
  await expect(body).not.toContainText('loneliness');
});
