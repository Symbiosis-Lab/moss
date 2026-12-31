// Pure vocabulary + line formatting for `[preview-refresh]` (PreviewManager's
// refresh-decision diagnostic log). Split out from preview-manager.ts so the
// closed outcome/trigger vocabulary — and the two things derived from it that
// touch no manager state — have a single owner other tests and call sites can
// import, instead of living as private members of an already-large manager.

import { extractPathFromUrl } from './path-matcher';
import type { Paint } from '../host';

/** What began a refresh decision — `PreviewManager.refresh()`'s own `source`
 *  values, plus `newPageWait-recheck` for the `handleFileChangeEvent` branch
 *  that reloads the awaited page directly instead of running smart-diff. */
export type RefreshTrigger = 'file-changed' | 'other' | 'newPageWait-recheck';

/** How a refresh decision resolved — logged once per decision so a release
 *  log, which otherwise says nothing about morph or reload, can name the
 *  broken link behind a stale pane. */
export type RefreshOutcome =
  | 'morph-applied'
  | 'assets-swapped'
  | 'morph-failed→reload'
  | 'reload'
  | 'iframe-nav-fallback'
  | 'deferred(first navigation)'
  | 'skipped(no page)'
  | 'skipped(navigation pending)'
  | 'skipped(navigation moved)'
  | 'none(page unaffected)'
  | 'redirect-home'
  | 'url-moved'
  | 'page-recheck';

/**
 * Every case in which the preview reloads a page it could have morphed, and so the whole
 * list of them: a refresh that reloads names one of these in its log line. `fault` is a
 * morph that was tried and broke; the rest are reloads by design. A new case belongs here
 * first, with the reason a morph cannot do it.
 */
export const RELOAD_REASONS = {
  'author-script': { fault: false, why: 'the page runs a script of the site\'s own that does something, and the page could not be merged in place; the detail names the cause (not-settled, never-settled, mutation-observer, listener, observer, shadow-root, canvas, script-wrote)' },
  'script-changed': { fault: false, why: 'the rebuilt page runs a script the shown page never ran, which a morph would not execute' },
  'linked-file-changed': { fault: false, why: 'a file the page loads (a script, a video, a font) changed under the same address, and a morph keeps the element that loaded the old bytes' },
  'morph-disabled': { fault: false, why: 'the morph kill-switch is set' },
  'no-bridge': { fault: true, why: 'the page has no bridge to morph it' },
  'morph-timeout': { fault: true, why: 'the bridge did not answer the morph in time' },
  'morph-error': { fault: true, why: 'the bridge could not fetch or apply the rebuilt page' },
} as const;

export type ReloadReason = keyof typeof RELOAD_REASONS;

/** Why a refresh reloads, and what names it (the scripts, the files). */
export interface ReloadWhy {
  reason: ReloadReason;
  detail?: string;
}

/** How the bridge fetches a changed file again where the page uses it, with no reload; null when only a reload can. */
export function swapKindOf(path: string): 'image' | 'stylesheet' | null {
  if (/\.(png|jpe?g|gif|webp|avif|svg)$/i.test(path)) return 'image';
  return /\.css$/i.test(path) ? 'stylesheet' : null;
}

/** What a decision compared against. `action` is `getFileChangeAction`'s
 *  verdict, `'reload-linked'` when the event named a file the page loads, or a
 *  stand-in (`'recheck'`) for the newPageWait branch, which bypasses
 *  smart-diff; `'refresh'` for a direct call. `path` is the currentPath compared against;
 *  `shown` is the page on screen, logged when a pending navigation makes it differ.
 *  `changedCount` is `changed_output_files.length`, 0 for a call with no
 *  event of its own. */
export interface RefreshDecisionContext {
  action: string;
  path: string | null;
  shown?: string | null;
  changedCount: number;
  /** Already a second try at a change whose navigation settled first; it gets no third. */
  retry?: boolean;
}

/** Render one `[preview-refresh]` line — the only place its shape is
 *  written, so the manager and this module's own tests stay in sync. */
export function formatRefreshDecisionLine(
  trigger: RefreshTrigger,
  ctx: RefreshDecisionContext,
  outcome: RefreshOutcome,
  why?: ReloadWhy,
): string {
  const shown = ctx.shown && ctx.shown !== ctx.path ? ` shown=${ctx.shown}` : '';
  return `[preview-refresh] trigger=${trigger} action=${ctx.action} path=${ctx.path ?? 'null'}${shown} changed=${ctx.changedCount} outcome=${outcome}${why ? ` reason=${why.reason}${why.detail ? ` detail=${why.detail}` : ''}` : ''}`;
}

/** Decision context for a `refresh()` call with no smart-diff verdict of its
 *  own (the deferred first-navigation refresh, the redirect/rename `'other'`
 *  fallbacks). */
export function implicitRefreshContext(currentUrl: string | null): RefreshDecisionContext {
  return { action: 'refresh', path: currentUrl ? extractPathFromUrl(currentUrl) : null, changedCount: 0 };
}

/** The paint a refresh made, in the host's words; none when nothing painted. */
export function paintOf(outcome: RefreshOutcome): Paint | undefined {
  switch (outcome) {
    case 'morph-applied':
    case 'assets-swapped': return 'morph';
    case 'morph-failed→reload': return 'morph_failed_reload';
    case 'reload':
    case 'iframe-nav-fallback': return 'reload';
    default: return undefined;
  }
}
