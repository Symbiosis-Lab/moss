/** Reach's label, which files are the theme's stylesheets, and how a widget's value is shown and held on the preview. */
import { afterEach, beforeAll, describe, expect, test, vi } from 'vitest';
import { history, undo } from '@codemirror/commands';
import { css } from '@codemirror/lang-css';
import { EditorState, Transaction } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { host } from '../../../host';
import { warn } from '../../../log';
import { TOKEN_SCRUB, type TokenScrubAt } from '../../../editor/session/instrument-events';
import { tokenReach } from '../../../editor/cm/token-reach';
import { bindPreviewReach, reachLabel, themeSheet, type PreviewReach } from '../preview-reach';

// jsdom implements no layout; CM6's deferred measure pass calls Range.getClientRects and needs a harmless answer, not a throw.
beforeAll(() => {
  const emptyRect = { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) } as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => emptyRect;
});

describe('reach', () => {
  test('acts on the theme folder stylesheets only', () => {
    expect(themeSheet('.moss/theme/style.css')).toBe('style.css');
    expect(themeSheet('.moss/theme/css/print.css')).toBe('css/print.css');
    expect(themeSheet('assets/style.css')).toBeNull();
    expect(themeSheet('.moss/theme/script.js')).toBeNull();
  });

  test('labels the token, its line and its count here, and says when it was measured on the root', () => {
    const at = { path: '.moss/theme/style.css', line: 14, token: '--accent', selector: ':root', ordinal: 0 };
    expect(reachLabel(at, { count: 6, via: 'rule' })).toBe('--accent · style.css:14 · 6 here');
    expect(reachLabel(at, { count: 0, via: 'root' })).toBe('--accent · style.css:14 · 0 here · measured on :root');
    expect(reachLabel(at, { count: null, via: 'rule' })).toBe('--accent · style.css:14');
  });
});

/** A previewed page whose line rule declares the token as `own`, or that has no such rule (`root`); `live` is the value a widget shows over it. */
function frame(own: string, via: 'rule' | 'root') {
  const page = { own, live: null as string | null };
  const callBridge = vi.fn(async (method: string, _req?: unknown, value?: string | null) => {
    if (method !== 'reach.set') return null;
    page.live = value ?? null;
    return { own: page.own, via };
  });
  return { page, nav: { callBridge } };
}

const LINE = { path: '.moss/theme/style.css', line: 3, token: '--gap', selector: ':root', ordinal: 0 };
const scrub = (value: string | null, written?: true) => host.bus.emit(TOKEN_SCRUB, { ...LINE, value, ...(written && { written }) } satisfies TokenScrubAt);
const settled = () => new Promise((r) => setTimeout(r, 0));

describe("a widget's value on the preview", () => {
  let bound: PreviewReach | null = null;
  afterEach(() => { bound?.destroy(); bound = null; vi.mocked(warn).mockClear(); });
  const bind = (own: string, via: 'rule' | 'root' = 'rule') => {
    const f = frame(own, via);
    bound = bindPreviewReach(f.nav, document.body.appendChild(document.createElement('iframe')));
    return f;
  };

  test('is shown while it moves, and put back when the gesture ends without a write', async () => {
    const { page } = bind('var(--space-2)');
    scrub('var(--space-3)');
    await settled();
    expect(page.live).toBe('var(--space-3)');
    scrub(null);
    await settled();
    expect(page.live).toBeNull();
  });

  test('a written value is held over a page built before the write, and let go once a rebuilt page shows it', async () => {
    const { page } = bind('var(--space-2)');
    scrub('var(--space-3)');
    scrub('var(--space-3)', true);
    await settled();
    bound!.refresh();
    await settled();
    expect(page.live, 'an older page: the written value is shown again').toBe('var(--space-3)');
    page.own = 'var(--space-3)';
    bound!.refresh();
    await settled();
    expect(page.live).toBeNull();
    // Let go: an undo's rebuild shows the page's own value, not the one written before.
    page.own = 'var(--space-2)';
    bound!.refresh();
    await settled();
    expect([page.live, vi.mocked(warn).mock.calls.length]).toEqual([null, 0]);
  });

  test('a page built before the write is passed over in one call, never putting its own value back', async () => {
    const { nav } = bind('var(--space-2)');
    scrub('var(--space-3)', true);
    await settled();
    nav.callBridge.mockClear();
    bound!.refresh();
    await settled();
    expect(nav.callBridge.mock.calls.filter(([m]) => m === 'reach.set').map(([, , v]) => v)).toEqual(['var(--space-3)']);
  });

  test('a page built after an earlier write of the same gesture is passed over too', async () => {
    const { page } = bind('var(--space-1)');
    scrub('var(--space-2)', true);
    scrub('var(--space-3)', true);
    await settled();
    page.own = 'var(--space-2)';
    bound!.refresh();
    await settled();
    expect([page.live, vi.mocked(warn).mock.calls.length]).toEqual(['var(--space-3)', 0]);
    page.own = 'var(--space-3)';
    bound!.refresh();
    await settled();
    expect([page.live, vi.mocked(warn).mock.calls.length]).toEqual([null, 0]);
  });

  test('an edit of the written line before its rebuild lands, an undo here, lets the written value go', async () => {
    const { page } = bind('var(--space-2)');
    const doc = ':root {\n  --gap: var(--space-2);\n}\n';
    const reach = tokenReach(() => LINE.path, host.bus);
    const view = new EditorView({ state: EditorState.create({ doc, extensions: [css(), history(), reach.extension] }) });
    const from = doc.indexOf('var(--space-2)');
    view.dispatch({ changes: { from, to: from + 'var(--space-2)'.length, insert: 'var(--space-3)' }, userEvent: 'input.instrument' });
    reach.onScrub(view, { at: from, value: 'var(--space-3)', written: true });
    await settled();
    view.dispatch({ changes: { from: view.state.doc.length, insert: 'p {}\n' }, userEvent: 'input.type', annotations: Transaction.addToHistory.of(false) });
    await settled();
    expect(page.live, 'an edit on another line').toBe('var(--space-3)');
    undo(view);
    await settled();
    // The write's rebuild and the undo's land as one page, which shows the line's own value.
    bound!.refresh();
    await settled();
    view.destroy();
    expect([page.live, vi.mocked(warn).mock.calls.length]).toEqual([null, 0]);
  });

  test('where the line rule is not found, a written value is let go on the first rebuilt page, uncompared', async () => {
    const { page } = bind('', 'root');
    scrub('var(--space-3)', true);
    await settled();
    expect(page.live).toBe('var(--space-3)');
    bound!.refresh();
    await settled();
    expect([page.live, vi.mocked(warn).mock.calls.length]).toEqual([null, 0]);
  });

  test('a rebuilt page that differs from the written value is logged once, and the page keeps its own', async () => {
    const { page } = bind('var(--space-2)');
    scrub('var(--space-3)', true);
    await settled();
    page.own = 'var(--space-1)';
    bound!.refresh();
    await settled();
    bound!.refresh();
    await settled();
    expect(page.live).toBeNull();
    expect(vi.mocked(warn).mock.calls.map(([m]) => m)).toEqual(['[reach] the rebuilt page shows --gap: var(--space-1), not the written var(--space-3)']);
  });
});
