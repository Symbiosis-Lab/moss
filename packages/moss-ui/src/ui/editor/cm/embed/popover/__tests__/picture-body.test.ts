import { describe, test, expect, afterEach, beforeEach, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { history, undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { shortcodeBlockConfig, wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { shortcodeBlockField } from '@symbiosis-lab/moss-syntax/cm6';
import { embedPopoverDeps, embedPopoverExtension, openEmbedPopover } from '../embed-popover';
import { closePopover } from '../popover-shell';
import type { PictureBodyDeps } from '../picture-body';
import { refsResolvedEffect } from '../../../../cm-reference-resolver';
import { __resetAssetBustForTests, bumpAssetBust } from '../../../../asset-bust';

const IMAGE = { kind: { kind: 'image' }, resolved: { absolute_path: '/site/img/a.jpg', request_url: 'http://x/a.jpg', mime_type: 'image/jpeg', width: 400, height: 200, size_bytes: 1 } };
const PICTURE = { src: 'img/a.jpg', image_ratio: 2, frames: [{ label: 'hero_desktop', ratio: 2.38 }, { label: 'grid_cell', ratio: 1 }] };

let view: EditorView;
let current: unknown = IMAGE;
let frames: ReturnType<typeof vi.fn>;
let setWidth: ReturnType<typeof vi.fn>;
let queue: FrameRequestCallback[];
let preview: PictureBodyDeps['preview'];
const flush = async () => { const run = queue.splice(0); run.forEach((cb) => cb(0)); await new Promise((r) => setTimeout(r)); };

beforeEach(() => {
  current = IMAGE;
  queue = [];
  preview = undefined;
  setWidth = vi.fn();
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => queue.push(cb));
});
afterEach(() => { __resetAssetBustForTests(); view?.destroy(); document.body.innerHTML = ''; vi.unstubAllGlobals(); });

async function open(embed: string, pictures: unknown[] = [PICTURE], at = '![') {
  const doc = `Intro.\n\n${embed}\n`;
  frames = vi.fn(async (_area, _ratio, ratios: number[]) => ratios.map((r) => ({ x: 10, y: 20, cut: r < 1.5 })));
  const picture: PictureBodyDeps = { pictures: async () => pictures as never, frames: frames as never, preview };
  view = new EditorView({
    state: EditorState.create({
      doc,
      extensions: [history(), shortcodeBlockField, markdown({ extensions: [shortcodeBlockConfig, wikilinkConfig] }), embedPopoverExtension({ resolved: { get: () => current as never }, open: () => {}, setWidth, picture })],
    }),
    parent: document.body,
  });
  forceParsing(view, doc.length, 5000);
  expect(openEmbedPopover(view, doc.indexOf(at), 'pinned')).toBe(true);
  await vi.waitFor(() => expect(document.querySelectorAll('.moss-picture-frame').length).toBe(pictures.length ? 2 : 0));
}
const doc = () => view.state.doc.line(3).text;
const stage = () => {
  const el = document.querySelector<HTMLElement>('.moss-picture-stage')!;
  el.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 100, right: 200, bottom: 100 }) as DOMRect;
  return el;
};
const mouse = (el: Element, type: string, x: number, y: number) => el.dispatchEvent(Object.assign(new MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0 }), { pointerId: 1 }));
const drag = (from: [number, number], to: [number, number], release = true) => {
  const el = stage();
  mouse(el, 'pointerdown', ...from);
  mouse(el, 'pointermove', ...to);
  if (release) mouse(el, 'pointerup', ...to);
};
const key = (el: Element, k: string, init: KeyboardEventInit = {}) => el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init }));
const frameRows = () => [...document.querySelectorAll<HTMLElement>('.moss-picture-frame')];

describe('a picture replaced on disk', () => {
  const urls = () => [...document.querySelectorAll<HTMLImageElement>('.moss-picture-img, .moss-picture-thumb')].map((i) => i.getAttribute('src'));

  test('an open popover shows the new file once the references are resolved again', async () => {
    await open('![[a.jpg]]');
    expect(urls().every((u) => !u!.includes('_t='))).toBe(true);
    bumpAssetBust(IMAGE.resolved.request_url);
    view.dispatch({ effects: refsResolvedEffect.of() });
    await vi.waitFor(() => expect(urls().length).toBe(3));
    expect(urls().every((u) => /\?_t=\d+$/.test(u!))).toBe(true);
  });

  test('a portrait file replacing a landscape one is framed and cropped as the portrait it is', async () => {
    await open('![[a.jpg]]');
    const PORTRAIT = { kind: { kind: 'image' }, resolved: { ...IMAGE.resolved, width: 200, height: 400, size_bytes: 2 } };
    // The page's pictures now list the portrait.
    view.state.facet(embedPopoverDeps)!.picture!.pictures = async () => [{ ...PICTURE, image_ratio: 0.5 }] as never;
    bumpAssetBust(IMAGE.resolved.request_url);
    current = PORTRAIT;
    view.dispatch({ effects: refsResolvedEffect.of() });
    await vi.waitFor(() => expect(document.querySelectorAll('.moss-picture-frame').length).toBe(2));
    drag([20, 20], [80, 60]);
    await flush();
    expect(doc()).toBe('![[a.jpg|focus:10%,20%,30%,40%]]');
    expect(frames.mock.calls.at(-1)![1], "the frames are computed for the new picture's shape").toBe(0.5);
  });

  describe('focus through the rebuild', () => {
    const replace = async () => {
      const portrait = { kind: { kind: 'image' }, resolved: { ...IMAGE.resolved, width: 200, height: 400, size_bytes: 2 } };
      bumpAssetBust(IMAGE.resolved.request_url);
      current = portrait;
      view.dispatch({ effects: refsResolvedEffect.of() });
      await vi.waitFor(() => expect(document.querySelectorAll('.moss-picture-frame').length).toBe(2));
    };

    test('focus on the stage stays in the popover, and Escape still closes it', async () => {
      await open('![[a.jpg]]');
      stage().focus();
      expect(document.activeElement).toBe(stage());
      await replace();
      const popover = document.querySelector('.moss-popover')!;
      expect(popover.contains(document.activeElement), 'the active element is inside the popover').toBe(true);
      key(document.activeElement!, 'Escape');
      expect(document.querySelector('.moss-popover')).toBeNull();
    });

    test('focus in the editor stays there', async () => {
      await open('![[a.jpg]]');
      view.contentDOM.focus();
      await replace();
      expect(view.dom.contains(document.activeElement)).toBe(true);
    });
  });

  describe('focus through the rebuild', () => {
    const replace = async () => {
      const portrait = { kind: { kind: 'image' }, resolved: { ...IMAGE.resolved, width: 200, height: 400, size_bytes: 2 } };
      bumpAssetBust(IMAGE.resolved.request_url);
      current = portrait;
      view.dispatch({ effects: refsResolvedEffect.of() });
      await vi.waitFor(() => expect(document.querySelectorAll('.moss-picture-frame').length).toBe(2));
    };

    test('focus on the stage stays in the popover, and Escape still closes it', async () => {
      await open('![[a.jpg]]');
      stage().focus();
      expect(document.activeElement).toBe(stage());
      await replace();
      const popover = document.querySelector('.moss-popover')!;
      expect(popover.contains(document.activeElement), 'the active element is inside the popover').toBe(true);
      key(document.activeElement!, 'Escape');
      expect(document.querySelector('.moss-popover')).toBeNull();
    });

    test('focus in the editor stays there', async () => {
      await open('![[a.jpg]]');
      view.contentDOM.focus();
      await replace();
      expect(view.dom.contains(document.activeElement)).toBe(true);
    });
  });

  test('a popover opened afterwards shows the new file at once', async () => {
    bumpAssetBust(IMAGE.resolved.request_url);
    await open('![[a.jpg]]');
    expect(urls().every((u) => /\?_t=\d+$/.test(u!))).toBe(true);
  });
});

describe('the picture body', () => {
  test('an image opens it, with the picture and a row for every frame it sits in', async () => {
    await open('![[a.jpg]]');
    expect(document.querySelector('.moss-picture-stage img')).not.toBeNull();
    expect(frameRows().map((r) => r.dataset.frame)).toEqual(['hero_desktop', 'grid_cell']);
    expect(frameRows()[0].textContent).toContain('Hero');
  });

  test('a picture in no frame has no crop tool, and still shows the picture', async () => {
    await open('![[a.jpg]]', []);
    const el = document.querySelector<HTMLElement>('.moss-picture-stage')!;
    expect(el.querySelector('img')).not.toBeNull();
    expect(frameRows()).toHaveLength(0);
    expect(el.getAttribute('role')).toBeNull();
    expect(el.hasAttribute('tabindex')).toBe(false);
    expect(document.querySelector<HTMLElement>('.moss-picture-whole-label')!.hidden).toBe(true);
    expect(document.querySelector('.moss-picture-none')).toBeNull();
  });

  test('a picture whose spelling the build does not read as framing has no crop tool even in a frame', async () => {
    await open(':::gallery\n![alt](a.jpg)\n:::', [PICTURE], '![alt');
    expect(document.querySelector('.moss-picture-stage')!.getAttribute('role')).toBeNull();
  });

  test('dragging draws the area and writes nothing until release', async () => {
    await open('![[a.jpg]]');
    drag([20, 20], [80, 60], false);
    expect(doc()).toBe('![[a.jpg]]');
    expect(document.querySelector<HTMLElement>('.moss-picture-area')!.style.left).toBe('10%');
    mouse(stage(), 'pointerup', 80, 60);
    expect(doc()).toBe('![[a.jpg|focus:10%,20%,30%,40%]]');
  });

  test('release is one undo step, apart from typing right after it', async () => {
    await open('![[a.jpg]]');
    drag([20, 20], [80, 60]);
    const framed = doc();
    expect(framed).not.toBe('![[a.jpg]]');
    view.dispatch({ changes: { from: view.state.doc.line(3).to, insert: ' x' }, userEvent: 'input.type' });
    expect(undo(view)).toBe(true);
    expect(doc()).toBe(framed);
    expect(undo(view)).toBe(true);
    expect(doc()).toBe('![[a.jpg]]');
  });

  test('the frames are asked of the engine at most once per animation frame, for the latest area', async () => {
    await open('![[a.jpg]]');
    drag([20, 20], [40, 40], false);
    for (const x of [50, 60, 80]) mouse(stage(), 'pointermove', x, 60);
    expect(frames).not.toHaveBeenCalled();
    await flush();
    expect(frames).toHaveBeenCalledTimes(1);
    expect(frames).toHaveBeenCalledWith({ x: 10, y: 20, w: 30, h: 40 }, 2, [2.38, 1]);
  });

  test('a frame that cuts the area is marked, and the engine decides which', async () => {
    await open('![[a.jpg]]');
    drag([20, 20], [80, 60], false);
    await flush();
    const [hero, cell] = frameRows();
    expect(hero.dataset.cut).toBeUndefined();
    expect(cell.dataset.cut).toBe('true');
    expect(cell.textContent).toContain('Cuts');
    expect(hero.querySelector<HTMLImageElement>('img')!.style.objectPosition).toBe('10% 20%');
  });

  test('a press that goes nowhere writes nothing', async () => {
    await open('![[a.jpg]]');
    drag([20, 20], [20, 20]);
    expect(doc()).toBe('![[a.jpg]]');
    expect(document.querySelector('.moss-picture-area:not([hidden])')).toBeNull();
  });

  test('Escape mid-drag restores the line and the picture, and leaves the popover open', async () => {
    await open('![[a.jpg|focus:5%,5%,10%,10%]]');
    drag([20, 20], [80, 60], false);
    key(stage(), 'Escape');
    mouse(stage(), 'pointerup', 80, 60);
    expect(doc()).toBe('![[a.jpg|focus:5%,5%,10%,10%]]');
    expect(document.querySelector<HTMLElement>('.moss-picture-area')!.style.left).toBe('5%');
    expect(document.querySelector('.moss-popover')).not.toBeNull();
    key(stage(), 'Escape');
    expect(document.querySelector('.moss-popover')).toBeNull();
  });

  test('arrow keys move the area, and the line is written once, when the keys let go', async () => {
    await open('![[a.jpg|focus:10%,10%,20%,20%]]');
    const el = stage();
    el.focus();
    key(el, 'ArrowRight');
    key(el, 'ArrowRight');
    key(el, 'ArrowDown', { shiftKey: true });
    expect(doc()).toBe('![[a.jpg|focus:10%,10%,20%,20%]]');
    el.blur();
    expect(doc()).toBe('![[a.jpg|focus:12%,20%,20%,20%]]');
    expect(undo(view)).toBe(true);
    expect(doc()).toBe('![[a.jpg|focus:10%,10%,20%,20%]]');
  });

  test('the keys cannot push the area off the picture', async () => {
    await open('![[a.jpg|focus:80%,0%,20%,20%]]');
    const el = stage();
    el.focus();
    key(el, 'ArrowRight');
    key(el, 'ArrowUp');
    el.blur();
    expect(doc()).toBe('![[a.jpg|focus:80%,0%,20%,20%]]');
  });

  test('a picture with no area is given one by the keys', async () => {
    await open('![[a.jpg]]');
    const el = stage();
    el.focus();
    key(el, 'ArrowLeft');
    el.blur();
    expect(doc()).toBe('![[a.jpg|focus:24%,25%,50%,50%]]');
  });

  test('Alt with an arrow resizes the area', async () => {
    await open('![[a.jpg|focus:10%,10%,20%,20%]]');
    const el = stage();
    el.focus();
    key(el, 'ArrowRight', { altKey: true });
    el.blur();
    expect(doc()).toBe('![[a.jpg|focus:10%,10%,21%,20%]]');
  });

  test('a point opens as a point, shows each frame as the build does, and is never rewritten untouched', async () => {
    await open('![[a.jpg|focus:30%,70%]]');
    expect(document.querySelector('.moss-picture-point')).not.toBeNull();
    expect(document.querySelector('.moss-picture-area:not([hidden])')).toBeNull();
    expect(frames).not.toHaveBeenCalled();
    expect(frameRows()[0].querySelector<HTMLImageElement>('img')!.style.objectPosition).toBe('30% 70%');
    stage().focus();
    stage().blur();
    document.querySelector<HTMLButtonElement>('.moss-popover-done')!.click();
    expect(doc()).toBe('![[a.jpg|focus:30%,70%]]');
  });

  test('a named position opens as its point', async () => {
    await open('![[a.jpg|top-left]]');
    expect(frameRows()[0].querySelector<HTMLImageElement>('img')!.style.objectPosition).toBe('0% 0%');
  });

  test('a named position moved and moved back keeps its name', async () => {
    await open('![[a.jpg|top]]');
    stage().focus();
    key(stage(), 'ArrowRight');
    key(stage(), 'ArrowLeft');
    stage().blur();
    expect(doc()).toBe('![[a.jpg|top]]');
  });

  test('the arrows move a point, and a drag replaces it with an area', async () => {
    await open('![[a.jpg|focus:30%,70%]]');
    const el = stage();
    el.focus();
    key(el, 'ArrowLeft');
    el.blur();
    expect(doc()).toBe('![[a.jpg|focus:29%,70%]]');
    drag([20, 20], [80, 60]);
    expect(doc()).toBe('![[a.jpg|focus:10%,20%,30%,40%]]');
  });

  test('the whole toggle writes |whole and takes it off again, one step each', async () => {
    await open('![[a.jpg|60%]]');
    const box = document.querySelector<HTMLInputElement>('.moss-picture-whole')!;
    box.click();
    expect(doc()).toBe('![[a.jpg|60%|whole]]');
    box.click();
    expect(doc()).toBe('![[a.jpg|60%]]');
    expect(undo(view)).toBe(true);
    expect(doc()).toBe('![[a.jpg|60%|whole]]');
  });

  test('every control has a name a screen reader can say', async () => {
    await open('![[a.jpg|focus:10%,10%,20%,20%]]');
    expect(stage().getAttribute('aria-label')).toBeTruthy();
    expect(stage().tabIndex).toBe(0);
    expect(document.querySelector('.moss-picture-whole')!.closest('label')!.textContent).toContain('whole');
    expect(stage().getAttribute('aria-valuetext')).toBe('10% 10% 20% 20%');
  });

  test('without the engine the body is the plain file preview', async () => {
    view = new EditorView({
      state: EditorState.create({ doc: '![[a.jpg]]', extensions: [markdown({ extensions: [wikilinkConfig] }), embedPopoverExtension({ resolved: { get: () => current as never }, open: () => {}, setWidth: () => {} })] }),
      parent: document.body,
    });
    forceParsing(view, 10, 5000);
    openEmbedPopover(view, 0, 'pinned');
    expect(document.querySelector('.moss-picture-stage')).toBeNull();
    expect(document.querySelector('.cm-asset-hover')).not.toBeNull();
  });

  test("a hero's image attribute opens it, and the area and whole are written inside the attribute", async () => {
    await open(':::hero {image=a.jpg align=left}\n# Title\n:::', [PICTURE], 'image=');
    drag([20, 20], [80, 60]);
    expect(doc()).toBe(':::hero {image="a.jpg|focus:10%,20%,30%,40%" align=left}');
    const box = document.querySelector<HTMLInputElement>('.moss-picture-whole')!;
    box.checked = true;
    box.dispatchEvent(new Event('change'));
    expect(doc()).toBe(':::hero {image="a.jpg|focus:10%,20%,30%,40% whole" align=left}');
  });

  test.each([
    ['an embed', '![[a.jpg]]', '![[a.jpg|focus:10%,20%,30%,40%]]', '![[a.jpg|focus:10%,20%,30%,40% whole]]'],
    ['a markdown picture with alt text', '![Two herons](a.jpg)', '![Two herons|focus:10%,20%,30%,40%](a.jpg)', '![Two herons|focus:10%,20%,30%,40% whole](a.jpg)'],
  ])("the area and whole of a hero's %s are written inside its brackets", async (_name, before, area, whole) => {
    await open(`:::hero\n${before}\n# Title\n:::`, [PICTURE], '![');
    const line = () => view.state.doc.line(4).text;
    drag([20, 20], [80, 60]);
    expect(line()).toBe(area);
    const box = document.querySelector<HTMLInputElement>('.moss-picture-whole')!;
    box.checked = true;
    box.dispatchEvent(new Event('change'));
    expect(line()).toBe(whole);
  });

  test("a hero's markdown picture with settings after its path has no crop tool, so none is written between its brackets", async () => {
    await open(':::hero\n![Two herons](a.jpg|cover)\n# Title\n:::', [PICTURE], '![');
    expect(document.querySelector('.moss-picture-stage')!.getAttribute('role')).toBeNull();
    drag([20, 20], [80, 60]);
    expect(view.state.doc.line(4).text).toBe('![Two herons](a.jpg|cover)');
  });

  test("a hero's marked area is shown when the popover opens", async () => {
    await open(':::hero {image="a.jpg|focus:10%,20%,30%,40%"}\n# Title\n:::', [PICTURE], 'image=');
    const area = document.querySelector<HTMLElement>('.moss-picture-area')!;
    expect(area.hidden).toBe(false);
    expect([area.style.left, area.style.top, area.style.width, area.style.height]).toEqual(['10%', '20%', '30%', '40%']);
  });

  describe('on the previewed page', () => {
    const HERO = ':::hero {image=a.jpg}\n# Title\n:::';
    let show: ReturnType<typeof vi.fn>;
    beforeEach(() => {
      show = vi.fn();
      preview = { ratio: vi.fn(async () => 2.4), show: show as never };
    });

    test("a drag shows the area in the preview's own frame as it goes, and release holds what it wrote", async () => {
      await open(HERO, [PICTURE], 'image=');
      drag([20, 20], [80, 60], false);
      await flush();
      expect(frames).toHaveBeenLastCalledWith({ x: 10, y: 20, w: 30, h: 40 }, 2, [2.38, 1, 2.4]);
      expect(show).toHaveBeenLastCalledWith(3, '10% 20%');
      mouse(stage(), 'pointerup', 80, 60);
      expect(show).toHaveBeenLastCalledWith(3, '10% 20%', true);
    });

    test('an undo after a release lets the held position go, even with the popover closed', async () => {
      const release = async (from: [number, number], to: [number, number]) => { drag(from, to, false); await flush(); mouse(stage(), 'pointerup', ...to); };
      await open(HERO, [PICTURE], 'image=');
      await release([20, 20], [80, 60]);
      expect(show).toHaveBeenLastCalledWith(3, '10% 20%', true);
      view.dispatch({ changes: { from: 0, insert: 'Typed. ' } });
      expect(show).toHaveBeenLastCalledWith(3, null);
      await release([100, 70], [180, 90]);
      expect(show).toHaveBeenLastCalledWith(3, '10% 20%', true);
      closePopover(view);
      show.mockClear();
      view.dispatch({ changes: { from: view.state.doc.length, insert: 'Below.' } });
      expect(undo(view)).toBe(true);
      expect(show).not.toHaveBeenCalled();
      expect(undo(view)).toBe(true);
      expect(show).toHaveBeenLastCalledWith(3, null);
    });

    test("Escape puts the page's own position back, and opening alone shows nothing", async () => {
      await open(HERO, [PICTURE], 'image=');
      await flush();
      expect(show).not.toHaveBeenCalled();
      drag([20, 20], [80, 60], false);
      await flush();
      key(stage(), 'Escape');
      expect(show).toHaveBeenLastCalledWith(3, null, undefined);
      expect(doc()).toBe(':::hero {image=a.jpg}');
    });
  });
});

describe('the width of a picture, set in its popover', () => {
  const box = () => document.querySelector<HTMLElement>('.moss-popover-width-box');
  const handle = () => box()!.querySelector('.moss-resize-handle')!;
  const press = (type: string, x: number) => Object.assign(new MouseEvent(type, { bubbles: true, clientX: x }), { pointerId: 1 });
  function dragBy(dx: number): void {
    Object.defineProperty(box()!.parentElement!, 'clientWidth', { value: 400 });
    box()!.getBoundingClientRect = () => ({ width: 200 }) as DOMRect;
    handle().dispatchEvent(press('pointerdown', 0));
    window.dispatchEvent(press('pointermove', dx));
    window.dispatchEvent(press('pointerup', dx));
  }

  test('the picture sits in a box as wide as it is on the page, and dragging the handle writes the width once', async () => {
    await open('![[a.jpg|50%]]');
    expect(box()!.style.width).toBe('50%');
    expect(box()!.querySelector('.moss-picture-stage')).not.toBeNull();
    dragBy(40);
    expect(setWidth.mock.calls).toEqual([[view, view.state.doc.line(3).from, '60%']]);
  });

  test('two quick presses on the handle reset the width', async () => {
    await open('![[a.jpg|50%]]');
    for (let i = 0; i < 2; i++) { handle().dispatchEvent(press('pointerdown', 0)); window.dispatchEvent(press('pointerup', 0)); }
    expect(setWidth).toHaveBeenCalledWith(view, view.state.doc.line(3).from, null);
  });

  test('a picture in a grid cell has the width box, as the build lays it out at the width', async () => {
    await open(':::grid 2\n![[a.jpg]]\n+++\nCell.\n:::', [PICTURE], '![[');
    expect(box()).not.toBeNull();
  });

  test('a markdown picture in a callout has no width box, because the build ignores its width there', async () => {
    await open('> [!note]\n> ![alt](a.jpg)', [PICTURE], '![alt');
    expect(box()).toBeNull();
    expect(document.querySelector('.moss-picture-stage')).not.toBeNull();
  });

  test('a picture of a gallery cell or a hero attribute has no width of its own', async () => {
    await open(':::gallery\n![[a.jpg]]\n:::', [PICTURE], '![[');
    expect(box()).toBeNull();
    expect(document.querySelector('.moss-picture-stage')).not.toBeNull();
    closePopover(view);
    view.destroy();
    await open(':::hero {image=a.jpg}\n# Title\n:::', [PICTURE], 'image=');
    expect(box()).toBeNull();
  });
});
