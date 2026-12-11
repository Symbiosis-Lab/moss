import { test, expect, type Page } from '../../support/browser-test';
import { bodyOf, mountCaretMotion } from './harness/mount-caret-motion';
import { CARET_MOTION_FIXTURE } from './harness/caret-motion-fixture';

/**
 * RENDER GATE: each markdown construct wears its colour role, in both themes,
 * on the REAL editor with the app's real stylesheet
 *
 * Four roles: accent (list marks, task `x`, a link's URL, footnote reference,
 * fence language), body (a link's visible text: the destination is the link,
 * the words are only words), muted (the margin indicators) and faint (`--moss-hl-punct`:
 * every other marker, bracket, URL and fence character). A role is checked as
 * a computed colour, because jsdom has no cascade and the syntax highlighter's
 * own span inside a mark is what used to win it. Every faint role must also
 * stay readable: 3:1 against the editor background.
 *
 * Runs with caret-motion.config.ts (same harness, same fixture):
 *   npx playwright test --config=playwright/caret-motion.config.ts
 */

const DOC = bodyOf(CARET_MOTION_FIXTURE) + '\n\nA [[Other|Shown label]] and [[Some Page]] sit here.\n\nA [![alt words](linked-pic.png)](/about/) too.\n\nEscaped \\*star\\* here.\n\n:::grid 2\nleft cell\n+++\nright cell\n:::\n\nA {==commented prose with a [kept link](https://example.com/kept) and `kept code`==}{>>the second note<<} ends here.\n';

type Role = 'accent' | 'body' | 'muted' | 'faint' | 'secondary';
// [what it is, the text node to find, which occurrence, role]
const ROLES: [string, string, number, Role][] = [
  ['bullet', '-', 0, 'accent'],
  ['number', '1.', 0, 'accent'],
  ['task x', 'x', 0, 'accent'],
  ['heading indicator', '##', 0, 'muted'],
  ['quote indicator', '>', 1, 'muted'],
  ['emphasis marker', '**', 0, 'faint'],
  ['strike marker', '~~', 0, 'faint'],
  ['link text', 'markdown link', 0, 'body'],
  ['link bracket', '[', 0, 'faint'],
  ['link url', 'https://example.com', 0, 'accent'],
  ['wikilink alias label', 'Shown label', 0, 'body'],
  ['wikilink page', 'Some Page', 0, 'accent'],
  ['linked picture path', 'linked-pic.png', 0, 'accent'],
  ['linked picture outer url', '/about/', 0, 'accent'],
  ['code backtick', '`', 0, 'faint'],
  ['fence characters', '```', 0, 'faint'],
  ['fence language', 'js', 0, 'accent'],
  ['math fence', '$$', 0, 'faint'],
  ['table pipe', '|', 0, 'faint'],
  ['footnote reference', '[^1]', 0, 'accent'],
  ['footnote definition label', '[^1]:', 0, 'faint'],
  ['footnote note text', 'The first footnote.', 0, 'secondary'],
  ['comment markup', '{==', 0, 'faint'],
  ['comment note', 'the note', 0, 'faint'],
  ['escape backslash', '\\', 0, 'faint'],
  ['shortcode divider', '+++', 0, 'muted'],
];

const TOKEN: Record<Role, string> = {
  accent: '--moss-color-accent',
  body: '--moss-color-text',
  muted: '--moss-color-muted',
  faint: '--moss-hl-punct',
  secondary: '--moss-color-text-secondary',
};

const settle = (page: Page) => page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));

interface Probe { colour: string; weight: string; size: number; position: string }
const probe = (page: Page, text: string, nth: number): Promise<Probe | null> =>
  page.evaluate(([t, n]) => {
    const w = document.createTreeWalker(document.querySelector('.cm-content')!, NodeFilter.SHOW_TEXT);
    let seen = 0;
    for (let node = w.nextNode(); node; node = w.nextNode()) {
      if ((node.nodeValue ?? '').trim() !== t || seen++ !== n) continue;
      const c = getComputedStyle(node.parentElement!);
      return { colour: c.color, weight: c.fontWeight, size: parseFloat(c.fontSize), position: c.position };
    }
    return null;
  }, [text, nth] as const);

/** A token's value as the computed colour a browser reports for it. */
const tokenColour = (page: Page, token: string) =>
  page.evaluate((v) => {
    const el = document.createElement('i');
    el.style.color = `var(${v})`;
    document.body.append(el);
    const c = getComputedStyle(el).color;
    el.remove();
    return c;
  }, token);

const rgb = (s: string) => (s.match(/\d+(\.\d+)?/g) ?? []).slice(0, 3).map(Number);
const luminance = ([r, g, b]: number[]) => {
  const lin = (c: number) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
};
const contrast = (a: string, b: string) => {
  const [hi, lo] = [luminance(rgb(a)), luminance(rgb(b))].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

for (const theme of ['light', 'dark'] as const) {
  test.describe(`source colours, ${theme}`, () => {
    test.beforeEach(async ({ page }) => {
      await page.emulateMedia({ colorScheme: theme });
      // Tall enough that every line is rendered: the probe reads the DOM.
      await mountCaretMotion(page, DOC, { width: 900, height: 7000 });
      // After the mount: the harness page replaces the document an init script would have marked.
      await page.evaluate((th) => document.documentElement.setAttribute('data-theme', th), theme);
      await settle(page);
      // The theme really applied: a dark editor background is dark, a light one light.
      const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      expect(luminance(rgb(bg)) < 0.5, `${theme} background ${bg}`).toBe(theme === 'dark');
    });

    for (const [what, text, nth, role] of ROLES) {
      test(`${what} is ${role}`, async ({ page }) => {
        const p = await probe(page, text, nth);
        expect(p, `"${text}" is on screen`).not.toBeNull();
        expect(p!.colour).toBe(await tokenColour(page, TOKEN[role]));
      });
    }

    test('a paired shortcode fence\'s hung colons wear the heading indicator colour', async ({ page }) => {
      const indicator = (await probe(page, '##', 0))!.colour;
      for (const nth of [0, 1]) {
        expect((await probe(page, ':::', nth))!.colour, `fence colons #${nth}`).toBe(indicator);
      }
    });

    test('list marks, indicators and the task x are normal weight; the table header is bold', async ({ page }) => {
      for (const [text, nth] of [['-', 0], ['1.', 0], ['x', 0], ['##', 0], ['>', 1]] as const) {
        expect((await probe(page, text, nth))!.weight, text).toBe('400');
      }
      expect(Number((await probe(page, 'Column A', 0))!.weight)).toBeGreaterThanOrEqual(600);
    });

    test('a footnote reference is small and raised', async ({ page }) => {
      const body = (await probe(page, 'A sentence with a footnote.', 0))!;
      const ref = (await probe(page, '[^1]', 0))!;
      expect(ref.size).toBeLessThan(body.size);
      expect(ref.position).toBe('relative');
    });

    test('shortcode fence characters stay in the text column', async ({ page }) => {
      for (const [text, nth] of [[':::', 0], [':::', 1], ['+++', 0]] as const) {
        expect((await probe(page, text, nth))!.position, text).not.toBe('absolute');
      }
    });

    test('every faint role stays readable: 3:1 against the editor background', async ({ page }) => {
      const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      for (const role of ['faint', 'muted', 'accent'] as const) {
        expect(contrast(await tokenColour(page, TOKEN[role]), bg), role).toBeGreaterThanOrEqual(3);
      }
    });

    test('faint markup is clearly fainter than the body text: a luminance gap, on the way to the background', async ({ page }) => {
      const bg = luminance(rgb(await page.evaluate(() => getComputedStyle(document.body).backgroundColor)));
      const text = luminance(rgb((await probe(page, 'A sentence with a footnote.', 0))!.colour));
      const faint = luminance(rgb(await tokenColour(page, TOKEN.faint)));
      expect(Math.abs(faint - text), `faint ${faint.toFixed(3)} vs body ${text.toFixed(3)}`).toBeGreaterThanOrEqual(0.15);
      expect(Math.min(text, bg) < faint && faint < Math.max(text, bg), 'faint lies between the body text and the background').toBe(true);
    });

    test('a link\'s every bracket and parenthesis is faint, not only the first', async ({ page }) => {
      const faint = await tokenColour(page, TOKEN.faint);
      const colours = await page.evaluate(() => {
        const line = [...document.querySelectorAll('.cm-line')].find((l) => l.textContent?.includes('markdown link'))!;
        const w = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
        const out: [string, string][] = [];
        for (let n = w.nextNode(); n; n = w.nextNode()) out.push([n.nodeValue!, getComputedStyle(n.parentElement!).color]);
        return out.filter(([t]) => /^[\[\]()]+$/.test(t.trim()));
      });
      expect(colours.length, 'the link has its four marks').toBeGreaterThanOrEqual(4);
      for (const [t, c] of colours) expect(c, `"${t}"`).toBe(faint);
    });

    test('a link\'s URL is the clickable part: link colour, smaller than its text, underlined only while the chord is held', async ({ page }) => {
      const text = (await probe(page, 'markdown link', 0))!;
      const url = (await probe(page, 'https://example.com', 0))!;
      expect(url.size, 'URL smaller than the text').toBeLessThan(text.size);
      const decoration = () => page.evaluate(() => {
        const w = document.createTreeWalker(document.querySelector('.cm-content')!, NodeFilter.SHOW_TEXT);
        for (let n = w.nextNode(); n; n = w.nextNode()) if ((n.nodeValue ?? '').trim() === 'https://example.com') return getComputedStyle(n.parentElement!.closest('.cm-lp-link-dest')!).textDecorationLine;
        return null;
      });
      expect(await decoration(), 'not underlined at rest').toBe('none');
      await page.evaluate(() => document.querySelector('.cm-editor')!.classList.add('cm-meta-held'));
      expect(await decoration(), 'underlined while ⌘ is held').toBe('underline');
      const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      for (const [what, c] of [['URL', url.colour], ['text', text.colour]]) expect(contrast(c, bg), `${what} ${c} on ${bg}`).toBeGreaterThanOrEqual(3);
    });

    test('commented text keeps the body colour, and a link or code inside it keeps its own', async ({ page }) => {
      const prose = (await probe(page, 'commented prose with a', 0))!;
      const link = (await probe(page, 'https://example.com/kept', 0))!;
      const bodyColour = (await probe(page, 'A sentence with a footnote.', 0))!.colour;
      expect(prose.colour, 'not forced to a fixed dark colour').toBe(bodyColour);
      expect(link.colour).toBe(await tokenColour(page, TOKEN.accent));
      // The text reads on the wash behind it, in both themes.
      const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      const wash = await page.evaluate(() => getComputedStyle(document.querySelector('.cm-criticmarkup-highlight')!).backgroundColor);
      const [wr, wg, wb, wa = 1] = (wash.match(/[\d.]+/g) ?? []).map(Number);
      const [br, bgg, bb] = rgb(bg);
      const blended = `rgb(${wr * wa + br * (1 - wa)}, ${wg * wa + bgg * (1 - wa)}, ${wb * wa + bb * (1 - wa)})`;
      expect(contrast(prose.colour, blended), `${prose.colour} on ${blended}`).toBeGreaterThanOrEqual(4.5);
    });

    test('a footnote reference with a word label is styled like [^1]', async ({ page }) => {
      const ref = await probe(page, '[^long]', 0);
      expect(ref!.colour).toBe(await tokenColour(page, TOKEN.accent));
    });
  });
}
