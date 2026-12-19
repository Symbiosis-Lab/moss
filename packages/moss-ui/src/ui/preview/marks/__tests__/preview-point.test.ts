/**
 * The shell's half of pointing: the label it draws and the toggle's command.
 */
import { describe, expect, test, vi } from 'vitest';
import { host } from '../../../host';
import { bindPreviewPoint, isPointAvailable, isPointPick, originLabel, originTarget, pointAvailable, pointLabel, setPointAvailable } from '../preview-point';
import { CARET_LINE, POINT_RELEASE } from '../../../editor/session/instrument-events';

describe('pointLabel', () => {
  test('names the thing, its file and its line', () => {
    expect(pointLabel({ kind: 'body-line', line: 2, element: 'h1' }, 'posts/index.md')).toBe('Heading · index.md:2');
    expect(pointLabel({ kind: 'body-range', startLine: 4, endLine: 9, element: 'section.moss-hero' }, 'index.md')).toBe('Hero · index.md:4–9');
    expect(pointLabel({ kind: 'body-line', line: 7, element: 'p', path: 'notes/first.md' }, 'index.md')).toBe('Paragraph · first.md:7');
  });

  test('counts the frontmatter the editor shows as fields, so the line is the line in the file', () => {
    expect(pointLabel({ kind: 'body-line', line: 1, element: 'h2' }, 'index.md', 3)).toBe('Heading · index.md:4');
    expect(pointLabel({ kind: 'body-range', startLine: 5, endLine: 9, element: 'div.moss-grid' }, 'index.md', 3)).toBe('Grid · index.md:8–12');
  });

  test('a field is named by itself and has no line; a page alone names its file', () => {
    expect(pointLabel({ kind: 'frontmatter', field: 'date' }, 'index.md')).toBe('date · index.md');
    expect(pointLabel({ kind: 'page', path: 'about.md' }, 'index.md')).toBe('Page · about.md');
    expect(pointLabel({ kind: 'body-line', line: 3, element: 'li' }, null)).toBe('Line');
  });
});

describe('the label\'s second part', () => {
  const style = { selector: 'h1', token: '--moss-color-text' };

  test('on content it names the token the style is drawn with, else the rule, and opens the theme there', () => {
    const heading = { kind: 'body-line', line: 2, element: 'h1' };
    const withToken = originTarget(heading, style)!;
    expect(withToken).toStrictEqual({ kind: 'style', path: '.moss/theme/style.css', selector: 'h1', token: '--moss-color-text' });
    expect(originLabel(withToken)).toBe('Style · --moss-color-text');
    const rule = originTarget(heading, { selector: '.moss-hero h1' })!;
    expect(rule).toStrictEqual({ kind: 'style', path: '.moss/theme/style.css', selector: '.moss-hero h1' });
    expect(originLabel(rule)).toBe('Style · .moss-hero h1');
    expect(originTarget(heading, null)).toBeNull();
  });

  test('on a nav item or a listing card it is the file tree, whatever the theme says', () => {
    const nav = originTarget({ kind: 'frontmatter', field: 'nav', path: 'About.md', element: 'a' }, style)!;
    expect(nav).toStrictEqual({ kind: 'tree', reveal: 'About.md' });
    expect(originLabel(nav)).toBe('In the file tree');
    expect(originTarget({ kind: 'page', path: 'notes/first.md', element: 'a' }, style)).toStrictEqual({ kind: 'tree', reveal: 'notes/first.md' });
  });
});

test('isPointPick takes only a pick with a target', () => {
  expect(isPointPick({ type: 'moss-point-pick', target: { kind: 'body-line', line: 1 } })).toBe(true);
  expect(isPointPick({ type: 'moss-point-pick' })).toBe(false);
  expect(isPointPick({ type: 'moss-source-target', target: { kind: 'body-line' } })).toBe(false);
});

test('pointing is available while the editor is open and preview features are on, and not otherwise', () => {
  expect(pointAvailable(true, true)).toBe(true);
  expect(pointAvailable(true, false)).toBe(false);
  expect(pointAvailable(false, true)).toBe(false);
  expect(pointAvailable(false, false)).toBe(false);
});

describe('the frame is told whether pointing is available', () => {
  function bound() {
    const iframe = document.createElement('iframe');
    document.body.append(iframe);
    const sent = vi.spyOn(iframe.contentWindow!, 'postMessage');
    const point = bindPreviewPoint(iframe, () => 'index.md', async () => 0);
    const fromFrame = (data: unknown) => window.dispatchEvent(new MessageEvent('message', { source: iframe.contentWindow, data }));
    return { iframe, sent, point, fromFrame, end: () => { point.destroy(); iframe.remove(); setPointAvailable(false); } };
  }

  test('reports availability once per change without requesting a flash', () => {
    const { sent, fromFrame, end } = bound();
    setPointAvailable(false);
    fromFrame({ type: 'moss-point-request' });
    expect(sent).toHaveBeenCalledWith({ type: 'moss-point-available', on: false }, '*');
    setPointAvailable(true);
    expect(isPointAvailable()).toBe(true);
    expect(sent).toHaveBeenLastCalledWith({ type: 'moss-point-available', on: true }, '*');
    setPointAvailable(true);
    expect(sent.mock.calls.filter(([m]) => (m as { on?: boolean }).on)).toHaveLength(1);
    fromFrame({ type: 'moss-point-request' });
    expect(sent).toHaveBeenLastCalledWith(expect.objectContaining({ type: 'moss-point-line' }), '*');
    end();
  });

  test('the caret line goes to the frame as the editor reports it, with the file when it is not the shown page', () => {
    const heard = new Map<string, (payload: unknown) => void>();
    const was = host.bus;
    host.bus = { ...was, on: ((name: string, cb: (payload: unknown) => void) => { heard.set(name, cb); return () => heard.delete(name); }) as typeof was.on };
    const { sent, end } = bound();
    host.bus = was;
    setPointAvailable(true);
    heard.get(POINT_RELEASE)!({});
    expect(sent).toHaveBeenLastCalledWith({ type: 'moss-point-release' }, '*');
    sent.mockClear();
    window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Alt' }));
    expect(sent).toHaveBeenLastCalledWith({ type: 'moss-point-release' }, '*');
    heard.get(CARET_LINE)!({ path: 'index.md', line: 6 });
    expect(sent).toHaveBeenLastCalledWith({ type: 'moss-point-line', line: 6 }, '*');
    heard.get(CARET_LINE)!({ path: 'footer.md', line: 2 });
    expect(sent).toHaveBeenLastCalledWith({ type: 'moss-point-line', line: 2, file: 'footer.md' }, '*');
    heard.get(CARET_LINE)!({ path: '', line: null });
    expect(sent).toHaveBeenLastCalledWith({ type: 'moss-point-line', line: null }, '*');
    end();
  });

  test('the element the caret line produced is outlined where the frame says, and drawn once for one box', () => {
    const { fromFrame, end } = bound();
    const box = { left: 4, top: 8, width: 40, height: 12 };
    fromFrame({ type: 'moss-point-caret', at: box });
    fromFrame({ type: 'moss-point-caret', at: box });
    expect(document.querySelectorAll('.moss-point-caret')).toHaveLength(1);
    fromFrame({ type: 'moss-point-caret', at: null });
    expect(document.querySelectorAll('.moss-point-caret')).toHaveLength(0);
    fromFrame({ type: 'moss-point-caret', at: box });
    fromFrame({ type: 'moss-point', on: false });
    expect(document.querySelectorAll('.moss-point-caret')).toHaveLength(0);
    end();
  });
});

describe('the drawn label', () => {
  const emit = vi.fn();
  host.bus = { ...host.bus, emit };

  /** The frame's hover message for `owner`, as a hover or, with `pinned`, as the pick that pins it. */
  async function hover(owner: unknown, pinned = false) {
    const iframe = document.createElement('iframe');
    document.body.append(iframe);
    const point = bindPreviewPoint(iframe, () => 'index.md', async () => 0);
    const data = pinned ? { type: 'moss-point-hover', at: null, pin: owner } : { type: 'moss-point-hover', at: owner };
    window.dispatchEvent(new MessageEvent('message', { source: iframe.contentWindow, data }));
    await vi.waitFor(() => expect(document.querySelector('.moss-point-label')).not.toBeNull());
    return { label: document.querySelector('.moss-point-label') as HTMLElement, point };
  }
  const rect = { left: 0, top: 0, width: 10, height: 10 };

  test('a pinned heading gets a second part that opens the theme at its token', async () => {
    emit.mockClear();
    const { label, point } = await hover({ target: { kind: 'body-line', line: 4, element: 'h1' }, rect, style: { selector: 'h1', token: '--moss-color-text' } }, true);
    expect(label.querySelector('.moss-point-label-name')?.textContent).toBe('Heading · index.md:4');
    const second = label.querySelector('button') as HTMLButtonElement;
    expect(second.textContent).toBe('Style · --moss-color-text');
    second.click();
    expect(emit).toHaveBeenCalledWith('preview:point-open', { kind: 'style', path: '.moss/theme/style.css', selector: 'h1', token: '--moss-color-text' });
    point.destroy();
  });

  test('a pinned nav item gets "In the file tree", which reveals its page', async () => {
    emit.mockClear();
    const { label, point } = await hover({ target: { kind: 'frontmatter', field: 'nav', path: 'About.md', element: 'a' }, rect, style: { selector: 'a' } }, true);
    const second = label.querySelector('button') as HTMLButtonElement;
    expect(second.textContent).toBe('In the file tree');
    second.click();
    expect(emit).toHaveBeenCalledWith('preview:point-open', { kind: 'tree', reveal: 'About.md' });
    point.destroy();
  });

  test('a hover label is plain text: it has no second part to click', async () => {
    const { label, point } = await hover({ target: { kind: 'frontmatter', field: 'nav', path: 'About.md', element: 'a' }, rect });
    expect(label.querySelector('.moss-point-label-name')?.textContent).toBe('Nav item · About.md');
    expect(label.querySelector('button')).toBeNull();
    point.destroy();
  });

  test('a pinned owner with no theme rule has only its first part', async () => {
    const { label, point } = await hover({ target: { kind: 'body-line', line: 4, element: 'p' }, rect, style: null }, true);
    expect(label.querySelector('button')).toBeNull();
    point.destroy();
  });

  describe('a pinned label', () => {
    const nav = { target: { kind: 'frontmatter', field: 'nav', path: 'About.md', element: 'a' }, rect, style: { selector: 'a' } };
    const heading = { target: { kind: 'body-line', line: 4, element: 'h1' }, rect: { ...rect, top: 40 }, style: { selector: 'h1' } };

    async function pinned() {
      const iframe = document.createElement('iframe');
      document.body.append(iframe);
      const point = bindPreviewPoint(iframe, () => 'index.md', async () => 0);
      const send = (data: unknown) => window.dispatchEvent(new MessageEvent('message', { source: iframe.contentWindow, data: { type: 'moss-point-hover', ...(data as object) } }));
      send({ at: null, pin: nav });
      await vi.waitFor(() => expect(document.querySelector('.moss-point-label')).not.toBeNull());
      return { point, send };
    }
    const names = () => Array.from(document.querySelectorAll('.moss-point-label-name'), (n) => n.textContent);

    test('stays on the picked element while hover outlines another, which gets no label', async () => {
      const { point, send } = await pinned();
      const second = document.querySelector('.moss-point-label-origin');
      send({ at: heading, pin: nav });
      await new Promise((r) => setTimeout(r, 20));
      expect(names()).toEqual(['Nav item · About.md']);
      expect(document.querySelector('.moss-point-label-origin')).toBe(second);
      expect(document.querySelectorAll('.moss-point-outline')).toHaveLength(2);
      point.destroy();
    });

    test('a click on its second part is the label\'s and goes no further', async () => {
      emit.mockClear();
      const { point } = await pinned();
      const reached = vi.fn();
      document.body.addEventListener('click', reached);
      (document.querySelector('.moss-point-label-origin') as HTMLElement).click();
      document.body.removeEventListener('click', reached);
      expect(emit).toHaveBeenCalledWith('preview:point-open', { kind: 'tree', reveal: 'About.md' });
      expect(reached).not.toHaveBeenCalled();
      point.destroy();
    });

    test('is not redrawn when only its box moves, as on scroll: the label and its second part stay, the outline follows', async () => {
      const { point, send } = await pinned();
      const label = document.querySelector('.moss-point-label');
      const second = document.querySelector('.moss-point-label-origin');
      const outline = document.querySelector('.moss-point-outline');
      send({ at: null, pin: { ...nav, rect: { ...rect, top: 30 } } });
      expect(document.querySelector('.moss-point-label')).toBe(label);
      expect(document.querySelector('.moss-point-label-origin')).toBe(second);
      expect(document.querySelector('.moss-point-outline')).toBe(outline);
      expect(document.querySelectorAll('.moss-point-outline')).toHaveLength(1);
      point.destroy();
    });

    test('exposes the pinned label to assistive tech: nothing focusable sits under aria-hidden, and the button has its name', async () => {
      const { point } = await pinned();
      const layer = document.querySelector('.moss-point-layer')!;
      expect(layer.hasAttribute('aria-hidden')).toBe(false);
      expect(layer.querySelectorAll('[aria-hidden="true"] button, [aria-hidden="true"] a, [aria-hidden="true"][tabindex]')).toHaveLength(0);
      expect(layer.querySelector('.moss-point-label-origin')?.textContent).toBe('In the file tree');
      point.destroy();
    });

    test('goes when the frame unpins', async () => {
      const { point, send } = await pinned();
      send({ at: null, pin: null });
      expect(document.querySelector('.moss-point-label')).toBeNull();
      point.destroy();
    });
  });
});
