/**
 * Reach, shell half: while the editor's caret is on a token's line in the
 * theme stylesheet, every element that token styles on the previewed page is
 * outlined in grey, and a label names the token, its line and how many
 * elements it reaches on this page ("--accent · style.css:14 · 6 here").
 *
 * The frame measures (the bridge's `reach.ts`), once on entering the line and
 * again only when the page under it changes: another page, a rebuild. The
 * outlines follow the page's scroll without measuring again.
 */

import { host } from '../../host';
import { t } from '../../i18n/index';
import { TOKEN_REACH, isLine, type TokenAt } from '../../editor/session/instrument-events';
import type { NavigationManager } from '../navigation-manager';
import { fileName } from '../preview-context-menu';
import { frameOverlay, type Box } from './frame-overlay';

const THEME = '.moss/theme/';

/** The stylesheet's path inside the theme folder, or null for a file that is not one of the theme's stylesheets. */
export function themeSheet(path: string): string | null {
  return path.startsWith(THEME) && path.endsWith('.css') ? path.slice(THEME.length) : null;
}

type OnLine = Extract<TokenAt, { line: number }>;

/** `count` is null for a keyword value, which cannot be counted. */
interface ReachAnswer { count: number | null; rects: Box[]; via: 'rule' | 'root' }

/** "--accent · style.css:14 · 6 here", and where the line's rule was not found, that the probe set the token on the root. */
export function reachLabel(at: OnLine, answer: Pick<ReachAnswer, 'count' | 'via'>): string {
  const parts = [at.token, `${fileName(at.path)}:${at.line}`];
  if (answer.count !== null) parts.push(t('preview.reach_here', { n: String(answer.count) }));
  if (answer.via === 'root') parts.push(t('preview.reach_root'));
  return parts.join(' · ');
}

const isOnLine = (at: Partial<OnLine> | null): at is OnLine =>
  !!at && typeof at.path === 'string' && isLine(at.line) && typeof at.token === 'string' && typeof at.selector === 'string' && Number.isInteger(at.ordinal);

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
    const { sheet, token, ordinal, selector } = at;
    let answer: ReachAnswer | null = null;
    try { answer = (await nav.callBridge('reach.probe', { sheet, token, ordinal, selector })) as ReachAnswer; } catch { /* no bridge, or the page is loading: its request comes */ }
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
    } else if (data?.type === 'moss-reach-request' && at) void probe();
    else if (data?.type === 'moss-navigation') { shown = null; draw(); }
  };
  window.addEventListener('message', onMessage);
  window.addEventListener('resize', draw);
  const off = host.bus.on<Partial<OnLine> | null>(TOKEN_REACH, (next) => {
    const sheet = isOnLine(next) && themeSheet(next.path);
    at = sheet ? { ...(next as OnLine), sheet } : null;
    void probe();
  });

  return {
    refresh: () => { if (at) void probe(); },
    destroy: () => {
      off();
      window.removeEventListener('message', onMessage);
      window.removeEventListener('resize', draw);
      at = null;
      shown = null;
      probes++;
      overlay.clear();
    },
  };
}
