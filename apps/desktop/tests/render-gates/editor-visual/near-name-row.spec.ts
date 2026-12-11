import { test, expect } from '../../support/browser-test';
import type { EditorView } from '@codemirror/view';
import { ARTICLE, ARTICLE_URL, inSite } from '../mock-site';

/**
 * A picture the folder does not have, with the same name under another
 * extension beside it: the card offers "Use <that file>", and the press
 * rewrites the path alone. Only a host that can write a reference form offers
 * the row, so this is the one gate that sees it: the harness loads the app's
 * `desktop-host.ts`.
 */

type HarnessWindow = Window & { __harness?: { view: EditorView; setContent(content: string): void } };

// Beside the open page, so the press writes the bare name.
const NEAR = inSite(ARTICLE).replace(/[^/]+$/, 'slide-06.png');
const LONG = 'writing/2024/new-york-dharma-gates/pictures/originals/slide-06.webp';
const body = (name: string) => `Before.\n\n![[${name}|800x450]]\n\nAfter.\n`;

test('a missing picture with a near name offers that file, and the press writes it', async ({ page }) => {
  // The resolver's answer for a name the folder has under another extension.
  await page.addInitScript((candidates) => {
    (window as any).__patchCommands = (commands: any) => {
      const resolve = commands.editorResolveReferences;
      commands.editorResolveReferences = async (targets: { text: string }[], from: string) => {
        const r = await resolve(targets, from);
        targets.forEach((t, i) => {
          if (t.text === 'slide-06.jpg') Object.assign(r.data[i], { kind: { kind: 'not-found' }, resolved: null, candidates });
        });
        return r;
      };
    };
  }, [NEAR, LONG]);
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as HarnessWindow).__harness));
  await page.evaluate((text) => (window as HarnessWindow).__harness!.setContent(text), body('slide-06.jpg'));

  const mark = page.locator('.cm-problem--blocks');
  await expect(mark).toHaveText('slide-06.jpg');
  await mark.click();
  await page.keyboard.press('ControlOrMeta+k');

  const buttons = page.locator('.cm-reference-card--editable .cm-reference-card-actions button');
  await expect(buttons).toHaveCount(4);
  await expect(buttons.first()).toHaveText(`Use ${NEAR}`);

  // A path longer than the card wraps inside it.
  const edges = await page.locator('.cm-reference-card').evaluate((card) => ({
    card: card.getBoundingClientRect().right,
    buttons: [...card.querySelectorAll('.cm-reference-card-actions button')].map((b) => b.getBoundingClientRect().right),
  }));
  for (const right of edges.buttons) expect(right, 'a button runs past the card').toBeLessThanOrEqual(edges.card);

  // The path changes; the width beside it stays.
  await buttons.first().click();
  await expect.poll(() => page.evaluate(() => (window as HarnessWindow).__harness!.view.state.doc.toString())).toBe(body('slide-06.png'));
  await expect(mark).toHaveCount(0);
});
