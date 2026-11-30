/**
 * Reach, shell half: while the editor's caret is on a token's line in the
 * theme stylesheet, every element that token styles on the previewed page is
 * outlined in grey, and a label names the token, its line and how many
 * elements it reaches on this page ("--accent · style.css:14 · 6 here").
 *
 * The frame measures (the bridge's `reach.ts`), once on entering the line and
 * again only when the page under it changes: another page, a rebuild. The
 * outlines follow the page's scroll without measuring again.
 *
 * While a widget moves a token, the frame shows each value through the line's
 * rule, and the outlines stay. The value a release wrote is held until a
 * rebuilt page arrives: one that still shows an older value (the page's own,
 * or an earlier write) was built before it and is passed over; any other is
 * compared once with the value written, and a difference is logged. Where the
 * line's rule is not found, the value was shown on the root, and the page has
 * no declaration of the line to compare: the first rebuilt page ends the hold.
 */

import { host } from '../../host';
import { t } from '../../i18n/index';
import { TOKEN_REACH, TOKEN_SCRUB, isLine, type TokenAt, type TokenLine, type TokenScrubAt } from '../../editor/session/instrument-events';
import { warn } from '../../log';
import type { NavigationManager } from '../navigation-manager';
import { fileName } from '../preview-context-menu';
import { frameOverlay, type Box } from './frame-overlay';

const THEME = '.moss/theme/';
/** Rebuilt pages that may land still showing the value from before a write (a build that started before it) before the held value is let go. */
const HELD_REFRESHES = 3;

/** The stylesheet's path inside the theme folder, or null for a file that is not one of the theme's stylesheets. */
export function themeSheet(path: string): string | null {
  return path.startsWith(THEME) && path.endsWith('.css') ? path.slice(THEME.length) : null;
}

type OnLine = Extract<TokenAt, { line: number }>;

/** `count` is null for a keyword value, which cannot be counted. */
interface ReachAnswer { count: number | null; rects: Box[]; via: 'rule' | 'root' }
/** What the page's rule declares for the token; with `via: 'root'` there was no rule, and `own` is not the line's. */
interface SetAnswer { own: string; via: ReachAnswer['via'] }

/** "--accent · style.css:14 · 6 here", and where the line's rule was not found, that the probe set the token on the root. */
export function reachLabel(at: OnLine, answer: Pick<ReachAnswer, 'count' | 'via'>): string {
  const parts = [at.token, `${fileName(at.path)}:${at.line}`];
  if (answer.count !== null) parts.push(t('preview.reach_here', { n: String(answer.count) }));
  if (answer.via === 'root') parts.push(t('preview.reach_root'));
  return parts.join(' · ');
}

const isOnLine = (at: Partial<OnLine> | null): at is OnLine =>
  !!at && typeof at.path === 'string' && isLine(at.line) && typeof at.token === 'string' && typeof at.selector === 'string' && Number.isInteger(at.ordinal);

const isScrub = (s: Partial<TokenScrubAt> | null): s is TokenScrubAt => !!s && (s.value === null || typeof s.value === 'string') && isOnLine(s);

/** What the frame needs to find a token's rule: the stylesheet in the theme folder and the line's token. */
type RuleOf = TokenLine & { sheet: string };
const requestOf = ({ sheet, token, ordinal, selector }: RuleOf): RuleOf => ({ sheet, token, ordinal, selector });

/** A value a widget shows: `older` holds the page's own value before it and the writes it supersedes, `written` that the file now holds it. */
interface Shown { rule: RuleOf; value: string; older: string[]; written: boolean; refreshes: number }

const sameValue = (a: string, b: string) => a.replace(/\s+/g, ' ').trim().toLowerCase() === b.replace(/\s+/g, ' ').trim().toLowerCase();

export interface PreviewReach {
  /** The page under the outlines changed (a rebuild landed): measure again. */
  refresh(): void;
  destroy(): void;
}

export function bindPreviewReach(nav: Pick<NavigationManager, 'callBridge'>, iframe: HTMLIFrameElement): PreviewReach {
  const overlay = frameOverlay(iframe, 'moss-reach-layer');
  let at: (OnLine & { sheet: string }) | null = null;
  let shown: { label: string; rects: Box[] } | null = null;
  let probes = 0;
  let scrub: Shown | null = null;

  /** Show `value` for the rule's token, or the page's own for null; answers the page's own value, null when the page did not answer. */
  async function show(rule: RuleOf, value: string | null): Promise<SetAnswer | null> {
    try { return (await nav.callBridge('reach.set', requestOf(rule), value)) as SetAnswer; } catch { return null; }
  }

  async function onScrub(next: TokenScrubAt, sheet: string): Promise<void> {
    const rule = requestOf({ ...next, sheet });
    const same = scrub && JSON.stringify(scrub.rule) === JSON.stringify(rule);
    if (next.value === null) {
      if (same) scrub = null;
      await show(rule, null);
      return;
    }
    // One list per rule, shared along the gesture, so the page's own value lands in it whichever answer comes first.
    const older = same ? scrub!.older : [];
    if (same && scrub!.written) older.push(scrub!.value);
    const shown: Shown = { rule, value: next.value, older, written: next.written === true, refreshes: 0 };
    scrub = shown;
    const answer = await show(rule, next.value);
    if (!same && answer?.via === 'rule') older.push(answer.own);
  }

  /** A rebuilt page landed: keep a moving value on it, and let a written one go once compared. */
  async function settle(): Promise<void> {
    const s = scrub;
    if (!s) return;
    // One call keeps the value on the page and answers what the page declares under it, so an older page never paints its own.
    const answer = await show(s.rule, s.value);
    // No answer: the page is loading, and its request comes.
    if (!s.written || answer === null || scrub !== s) return;
    const { own, via } = answer;
    const missed = via === 'rule' && !sameValue(own, s.value);
    if (missed && s.older.some((v) => sameValue(own, v)) && ++s.refreshes < HELD_REFRESHES) return;
    scrub = null;
    await show(s.rule, null);
    if (missed) void warn(`[reach] the rebuilt page shows ${s.rule.token}: ${own}, not the written ${s.value}`);
  }

  /** The page changed: settle a widget's value on it, then measure. */
  const remeasure = () => void settle().then(() => { if (at) void probe(); });

  function draw(): void {
    overlay.clear();
    if (!shown) return;
    for (const r of shown.rects) overlay.outline(r, 'moss-reach-outline');
    const label = document.createElement('div');
    label.className = 'moss-reach-label';
    label.textContent = shown.label;
    overlay.open().root.append(label);
  }

  async function probe(): Promise<void> {
    const mine = ++probes;
    shown = null;
    draw();
    if (!at) {
      void nav.callBridge('reach.clear').catch(() => {});
      return;
    }
    let answer: ReachAnswer | null = null;
    try { answer = (await nav.callBridge('reach.probe', requestOf(at))) as ReachAnswer; } catch { /* no bridge, or the page is loading: its request comes */ }
    if (mine !== probes || !at || !answer) return;
    shown = { label: reachLabel(at, answer), rects: answer.rects };
    draw();
  }

  const onMessage = (e: MessageEvent) => {
    if (e.source === null || e.source !== iframe.contentWindow) return;
    const data = e.data as { type?: unknown; rects?: unknown } | null;
    if (data?.type === 'moss-reach-boxes' && shown && Array.isArray(data.rects)) {
      shown.rects = data.rects as Box[];
      draw();
    } else if (data?.type === 'moss-reach-request') remeasure();
    else if (data?.type === 'moss-navigation') { shown = null; draw(); }
  };
  window.addEventListener('message', onMessage);
  window.addEventListener('resize', draw);
  const off = host.bus.on<Partial<OnLine> | null>(TOKEN_REACH, (next) => {
    const sheet = isOnLine(next) && themeSheet(next.path);
    at = sheet ? { ...(next as OnLine), sheet } : null;
    // The caret left a line mid-gesture: the widget is gone, and with it the value it moved.
    if (scrub && !scrub.written) { void show(scrub.rule, null); scrub = null; }
    void probe();
  });
  const offScrub = host.bus.on<Partial<TokenScrubAt> | null>(TOKEN_SCRUB, (next) => {
    const sheet = isScrub(next) && themeSheet(next.path);
    if (sheet) void onScrub(next as TokenScrubAt, sheet);
  });

  return {
    refresh: remeasure,
    destroy: () => {
      off();
      offScrub();
      window.removeEventListener('message', onMessage);
      window.removeEventListener('resize', draw);
      at = null;
      shown = null;
      scrub = null;
      probes++;
      overlay.clear();
    },
  };
}
