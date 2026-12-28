/**
 * Moves the sections of a built page and reports every block whose look
 * changed: a theme that styles a block by its place among the page's blocks
 * shows here, whatever its selector.
 *
 * It moves DOM nodes rather than rebuilding moved Markdown. Each section (a
 * heading and the blocks up to the next heading of its level) and the
 * preamble before the first heading is moved first, then last; after each
 * move every body block and its descendants are recorded and compared with
 * the page as built, then the order is restored. A property that sets only
 * the seam between two blocks may change, so it is not recorded: the list is
 * the one the theme lint reads. Padding on a side whose border is 0 before and
 * after counts as seam too, as it does in the lint.
 *
 * A moved element is compared with itself. A difference names it by tag and
 * the first 60 characters of its text, and one without text, such as a Copy
 * button, also by the nearest element around it that has some. Geometry is the
 * inline size and offset, rounded to 1px, and skipped for positioned elements,
 * which a script may place.
 */
import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';

const SEAM_PROPERTIES: string[] = readFileSync(
  new URL('../../../crates/moss-build/src/build/theme_lint/seam-properties.txt', import.meta.url),
  'utf8',
)
  .split('\n')
  .map((l) => l.trim())
  .filter((l) => l && !l.startsWith('#'));

const RECORDED = [
  'font-family', 'font-size', 'font-weight', 'font-style', 'line-height', 'letter-spacing',
  'color', 'background-color', 'text-align', 'display', 'visibility', 'opacity', 'position',
  'padding-top', 'padding-bottom', 'padding-left', 'padding-right',
  'margin-top', 'margin-bottom', 'border-top-width', 'border-top-style', 'border-bottom-width', 'border-bottom-style',
].filter((p) => !SEAM_PROPERTIES.includes(p));

/**
 * One property of one element that differs after a move. In a footer, moss's
 * mark stays last and joins the line of the block before it, so a move that
 * changes that block marks its differences: `colophon` inside the mark,
 * `left` on the block that was before it, `joined` on the one that now is.
 */
export interface Difference {
  moved: string;
  block: string;
  property: string;
  before: string;
  after: string;
  join?: 'colophon' | 'left' | 'joined';
}

/** Fonts loaded and transitions off, so a recording is the settled page. */
export async function settle(page: Page): Promise<void> {
  await page.waitForLoadState('load');
  await page.addStyleTag({ content: '*, *::before, *::after { transition: none !important; animation: none !important; }' });
  await page.evaluate(() => document.fonts.ready);
}

/**
 * Every difference a move makes, over the sections of `container`
 * (`article.container`, or `footer.container`, whose blocks move one by one).
 */
export async function reorderDiffs(page: Page, container = 'article.container'): Promise<Difference[]> {
  await settle(page);
  return page.evaluate(
    async ({ container, recorded }) => {
      const root = document.querySelector(container);
      if (!root) throw new Error(`no ${container} on ${location.pathname}`);
      const chrome = (el: Element) => el.matches('.moss-article-title, .moss-folder-title, .moss-eyebrow');
      const frames = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

      const name = (el: Element): string => {
        const text = (el.textContent ?? '').trim().replace(/\s+/g, ' ').slice(0, 60);
        const own = `${el.tagName.toLowerCase()} "${text}"`;
        return text || el === root ? own : `${own} in ${name(el.parentElement!)}`;
      };

      const record = () => {
        const out = new Map<Element, Record<string, string>>();
        const left = root.getBoundingClientRect().left;
        for (const el of root.querySelectorAll('*')) {
          const style = getComputedStyle(el);
          const values: Record<string, string> = {};
          for (const p of recorded) values[p] = style.getPropertyValue(p);
          for (const side of ['top', 'bottom']) values[`~border-${side}`] = style.getPropertyValue(`border-${side}-width`);
          if (style.position === 'static' || style.position === 'relative') {
            const box = el.getBoundingClientRect();
            values['inline-size'] = String(Math.round(box.width));
            values['inline-offset'] = String(Math.round(box.left - left));
          }
          out.set(el, values);
        }
        return out;
      };

      const original = [...root.children];
      const colophon = root.querySelector(':scope > .moss-colophon');
      const body = original.filter((el) => !chrome(el) && el !== colophon);
      const sections: Element[][] = [];
      if (container.startsWith('footer')) {
        sections.push(...body.map((el) => [el]));
      } else {
        const levels = body.map((el) => /^H([1-6])$/.exec(el.tagName)?.[1]).filter(Boolean).map(Number);
        const level = levels.length ? Math.min(...levels) : 0;
        for (const el of body) {
          if (!sections.length || el.tagName === `H${level}`) sections.push([]);
          sections[sections.length - 1].push(el);
        }
      }
      const restore = () => root.append(...original);
      const before = record();
      const out: Difference[] = [];
      const anchor = original.filter(chrome).at(-1) ?? null;
      const beforeMark = colophon?.previousElementSibling ?? null;
      for (const section of sections.length > 1 ? sections : []) {
        const title = (section[0].textContent ?? '').trim().slice(0, 40);
        for (const where of ['first', 'last'] as const) {
          if (where === 'first') (anchor ? anchor.after(...section) : root.prepend(...section));
          else (colophon ? colophon.before(...section) : root.append(...section));
          await frames();
          const nowBeforeMark = colophon?.previousElementSibling ?? null;
          const join = (el: Element): Difference['join'] => {
            if (nowBeforeMark === beforeMark) return undefined;
            if (colophon!.contains(el)) return 'colophon';
            if (el === beforeMark) return 'left';
            if (el === nowBeforeMark) return 'joined';
            return undefined;
          };
          for (const [el, values] of record()) {
            const was = before.get(el);
            if (!was) continue;
            for (const [property, value] of Object.entries(values)) {
              const side = /^padding-(top|bottom)$/.exec(property)?.[1];
              const borderless = side && was[`~border-${side}`] === '0px' && values[`~border-${side}`] === '0px';
              if (!property.startsWith('~') && !borderless && was[property] !== value) out.push({ moved: `${title} ${where}`, block: name(el), property, before: was[property], after: value, join: join(el) });
            }
          }
          restore();
          await frames();
        }
      }
      return out;
    },
    { container, recorded: RECORDED },
  );
}
