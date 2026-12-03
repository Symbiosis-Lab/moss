import type { Audience, EmailAudience } from '../../bindings';
import { t, formatNumber } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { openCtxMenu, type CtxMenuEntry, type CtxMenuHandle } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';

/**
 * A subscriber is deliverable iff their status is "confirmed" or "unverified".
 *
 * - "confirmed"  = double opt-in completed via the subscription form.
 * - "unverified" = author-added / imported (author vouches, single opt-in).
 *
 * Excluded: "pending" (double opt-in not completed), "bounced",
 * "complained", "unsubscribed".
 *
 * This mirrors the server-side `resolveAudience` widened deliverability rule.
 */
export function isDeliverable(s: { status: string }): boolean {
  return s.status === 'confirmed' || s.status === 'unverified';
}

/**
 * Map a wire `scope` string to a human-readable language name.
 *
 * Fallback chain:
 *   1. Exact match on `emailAudiences[].scope` → return its `lang`.
 *   2. `scope === ""` → return `""` (single-language site, no suffix needed).
 *   3. No match or empty `emailAudiences` → return `scope` raw (never throws).
 */
export function scopeToHumanName(
  scope: string,
  emailAudiences: EmailAudience[],
): string {
  const match = emailAudiences.find((a) => a.scope === scope);
  if (match) return match.lang;
  if (scope === '') return '';
  return scope;
}

export interface DeliverableCount {
  /** Total deliverable subscribers in scope. */
  total: number;
  /** Deliverable subs whose status is "confirmed". */
  confirmed: number;
  /** Deliverable subs whose status is "unverified" (author-added / imported). */
  addedByYou: number;
  /** Deliverable subs that carry the legacy pre-scope flag. */
  legacy: number;
}

/**
 * Count deliverable subscribers that fall within the given scope.
 *
 * Scope rules:
 *   - `scope === ""` → include ALL deliverable subscribers (single-lang site
 *     or "send to everyone").
 *   - Otherwise → include subs where `s.scope === scope` OR
 *     `s.legacyPreScope === true` (legacy rows fall through to every scope
 *     during the migration window).
 */
export interface DeliverableSubscriber {
  status: string;
  scope: string;
  legacyPreScope?: boolean;
}

function inScopeDeliverable<T extends DeliverableSubscriber>(subs: T[], scope: string): T[] {
  return subs.filter((s) => {
    if (!isDeliverable(s)) return false;
    if (scope === '') return true;
    return s.scope === scope || s.legacyPreScope === true;
  });
}

export function countDeliverable(
  subs: DeliverableSubscriber[],
  scope: string,
): DeliverableCount {
  const inScope = inScopeDeliverable(subs, scope);

  let confirmed = 0;
  let addedByYou = 0;
  let legacy = 0;

  for (const s of inScope) {
    if (s.status === 'confirmed') confirmed++;
    if (s.status === 'unverified') addedByYou++;
    if (s.legacyPreScope === true) legacy++;
  }

  return { total: inScope.length, confirmed, addedByYou, legacy };
}

/** Deliverable subscribers inside `scope`, sorted by address — the people one send could reach. */
export function eligibleIn<T extends DeliverableSubscriber & { email: string }>(subs: T[], scope: string): T[] {
  return inScopeDeliverable(subs, scope).sort((a, b) => a.email.localeCompare(b.email));
}

export interface NetAudience {
  /** Deliverable subscribers in scope, before anyone is left out. */
  gross: number;
  /** Who actually receives the send. */
  total: number;
  /** In-scope, deliverable addresses the sender left out of this send. */
  leftOut: string[];
}

/**
 * The one count every surface reads (TO pill, menu rows, Send button, confirmation).
 * `excluded` holds lower-cased addresses; one that is outside the scope or no longer
 * deliverable is dormant and counts for nothing.
 */
export function netAudience(
  subs: Array<DeliverableSubscriber & { email: string }>,
  scope: string,
  excluded: ReadonlySet<string>,
): NetAudience {
  const eligible = eligibleIn(subs, scope);
  const leftOut = eligible.map((s) => s.email).filter((e) => excluded.has(e.toLowerCase()));
  return { gross: eligible.length, total: eligible.length - leftOut.length, leftOut };
}

/** Drops addresses that are no longer deliverable subscribers, lower-cased and de-duplicated. */
export function pruneLeftOut(
  subs: Array<DeliverableSubscriber & { email: string }>,
  list: readonly string[],
): string[] {
  const live = new Set(subs.filter(isDeliverable).map((s) => s.email.toLowerCase()));
  return [...new Set(list.map((a) => a.toLowerCase()))].filter((a) => live.has(a));
}

/**
 * Build the post-send confirmation message string.
 *
 * Format: "Sent to {N} subscribers ({Lang1} · {count1}, {Lang2} · {count2}) at {HH:MM}"
 *
 * - For `{type:'all'}`: iterates `emailAudiences` to produce per-scope counts;
 *   skips scopes with zero deliverable count. Falls back to plain message when no
 *   audiences are configured.
 * - For `{type:'scope'}`: includes only that one scope's breakdown.
 * - `now` is injected so callers can freeze time in tests.
 *
 * Pure function — no DOM, no I/O, fully unit-testable.
 */
export function formatSendSummary(
  recipientCount: number,
  lockedAudience: Audience | null | undefined,
  subscribers: DeliverableSubscriber[],
  emailAudiences: EmailAudience[],
  now: Date,
): string {
  const timeStr = now.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  // English plurals branch at the call site; Chinese needs no plural.
  const countStr = formatNumber(recipientCount);
  const base =
    recipientCount === 1
      ? t('audience.sent_to_one', { count: countStr })
      : t('audience.sent_to_many', { count: countStr });

  // Determine which scopes to show and build the breakdown string.
  const scopesToShow: Array<{ scope: string; humanName: string }> = [];

  if (lockedAudience?.type === 'scope') {
    // Single-scope send: show just this scope.
    const hn = scopeToHumanName(lockedAudience.value, emailAudiences) || lockedAudience.value;
    scopesToShow.push({ scope: lockedAudience.value, humanName: hn });
  } else if (lockedAudience?.type === 'all') {
    // All-scopes send: include every named audience with a non-zero deliverable count.
    for (const a of emailAudiences) {
      if (a.scope !== '') {
        const hn = scopeToHumanName(a.scope, emailAudiences) || a.scope;
        scopesToShow.push({ scope: a.scope, humanName: hn });
      }
    }
  }

  // Build breakdown segments, filtering out zero-count scopes.
  const segments: string[] = [];
  for (const { scope, humanName } of scopesToShow) {
    const counts = countDeliverable(subscribers, scope);
    if (counts.total > 0) {
      segments.push(
        t('audience.breakdown_segment', { name: humanName, count: formatNumber(counts.total) }),
      );
    }
  }

  const breakdown =
    segments.length > 0
      ? t('audience.breakdown_wrap', { segments: segments.join(t('audience.breakdown_separator')) })
      : '';
  return t('audience.summary', { base, breakdown, time: timeStr });
}

/**
 * Color-band decision for the PREVIEW character counter.
 *
 * Bands:
 *   0–54   → 'amber'   (too short)
 *   55–84  → 'neutral'
 *   85–100 → 'accent'  (sweet zone)
 *   101–130 → 'neutral'
 *   131–150 → 'amber'  (soft warning)
 *   >150   → 'danger'  (too long)
 *
 * Pure function — no DOM, no I/O, fully unit-testable.
 */
export function previewCountBand(len: number): 'amber' | 'neutral' | 'accent' | 'danger' {
  if (len <= 54) return 'amber';
  if (len <= 84) return 'neutral';
  if (len <= 100) return 'accent';
  if (len <= 130) return 'neutral';
  if (len <= 150) return 'amber';
  return 'danger';
}

// ── The composer's TO pill and the menu under it ─────────────────────────────
//
// Level 1 lists the audiences (All, then one per language): the row chooses who
// the send goes to, the chevron drills into that audience's people. Level 2 is
// a checklist, every box on; unticking someone leaves them out of THIS send
// only. The left-out set lives with the composer session (lower-cased
// addresses) and every count comes from `netAudience`. Built entirely on the
// shared ctx-menu (checkbox rows, two-target submenu rows, live levels,
// type-to-filter), so keyboard, dismissal and focus return are the shared
// primitive's, not a second implementation.

/** Past this many people the checklist gets a filter field; below it typing still filters. */
const FILTER_THRESHOLD = 8;

export type AudienceSubscriber = DeliverableSubscriber & { email: string };
export interface AudienceChoice { scope: string; name: string }

export interface AudiencePillOptions {
  subscribers: AudienceSubscriber[];
  choices: AudienceChoice[];
  /** Lower-cased addresses left out of this send; the pill mutates it. */
  excluded: Set<string>;
  getScope(): string;
  setScope(scope: string): void;
  /** Paints "English · 127 subscribers" (CJK-aware) into `host`. */
  paintLabel(host: HTMLElement, choice: AudienceChoice, count: number): void;
  /** After the scope or the left-out set changed: the composer repaints Send etc. */
  onChange(): void;
}

export interface AudiencePill {
  el: HTMLButtonElement;
  /** Re-read counts (after the scope or the set changed elsewhere). */
  refresh(): void;
  destroy(): void;
}

export function mountAudiencePill(host: HTMLElement, opts: AudiencePillOptions): AudiencePill {
  const { subscribers, choices, excluded } = opts;
  const num = (n: number) => formatNumber(n);
  const net = (scope: string) => netAudience(subscribers, scope, excluded);
  const choiceOf = (scope: string) => choices.find((c) => c.scope === scope) ?? choices[0];

  const pill = document.createElement("button");
  pill.type = "button";
  pill.className = "moss-composer__to-pill";
  pill.setAttribute("data-action", "audience");
  pill.setAttribute("aria-haspopup", "menu");
  pill.setAttribute("aria-expanded", "false");
  pill.setAttribute("aria-label", t("composer.sendToAudienceAria"));
  const label = document.createElement("span");
  label.className = "moss-composer__to-label";
  const out = document.createElement("span");
  out.className = "moss-composer__to-leftout";
  pill.append(label, out);
  host.appendChild(pill);

  const paint = (): void => {
    const c = choiceOf(opts.getScope());
    const n = net(c.scope);
    opts.paintLabel(label, c, n.total);
    out.textContent = n.leftOut.length > 0 ? t("composer.leftOutSuffix", { count: num(n.leftOut.length) }) : "";
  };

  /** "129", or "127 of 129" once someone is unticked. */
  const detailOf = (scope: string): string => {
    const n = net(scope);
    return n.leftOut.length > 0
      ? t("composer.audienceNOfM", { receiving: num(n.total), total: num(n.gross) })
      : num(n.gross);
  };

  const people = (c: AudienceChoice): CtxMenuEntry[] => {
    const list = eligibleIn(subscribers, c.scope);
    const entries: CtxMenuEntry[] = [];
    if (list.some((p) => excluded.has(p.email.toLowerCase()))) {
      entries.push({
        label: t("composer.selectAll"), id: "select-all", keepOpen: true,
        action: () => { for (const p of list) excluded.delete(p.email.toLowerCase()); paint(); opts.onChange(); },
      });
    }
    for (const p of list) {
      const key = p.email.toLowerCase();
      entries.push({
        kind: "checkbox", label: p.email, id: key, checked: !excluded.has(key),
        // In the All list the language tells two otherwise alike rows apart.
        detail: c.scope === "" ? choices.find((x) => x.scope === p.scope)?.name : undefined,
        onToggle: (on) => { if (on) excluded.delete(key); else excluded.add(key); paint(); opts.onChange(); },
      });
    }
    return entries;
  };

  const audiences = (): CtxMenuEntry[] => choices.map((c): CtxMenuEntry => {
    const choose = () => { opts.setScope(c.scope); paint(); opts.onChange(); };
    const id = `audience:${c.scope || "all"}`;
    const count = eligibleIn(subscribers, c.scope).length;
    if (count === 0) return { label: c.name, id, detail: "0", action: choose };
    return {
      kind: "submenu", label: c.name, id, current: c.scope === opts.getScope(),
      detail: () => detailOf(c.scope), action: choose,
      entries: () => people(c),
      filter: { hint: t("composer.audienceFilterHint"), empty: t("composer.audienceNoMatch"), field: count > FILTER_THRESHOLD },
    };
  });

  let menu: CtxMenuHandle | null = null;
  pill.addEventListener("click", (ev) => {
    if (menu) { menu.close(); return; }
    pill.setAttribute("aria-expanded", "true");
    menu = openCtxMenu({
      entries: audiences,
      position: { kind: "below", anchor: pill },
      outsideAnchor: pill,
      className: "ctx-menu--list",
      ariaLabel: t("composer.audienceMenuAria"),
      // Enter/Space on the button arrive as a click with detail 0.
      focusFirst: ev.detail === 0,
      logSurface: "composer-audience",
      onClose: () => { menu = null; pill.setAttribute("aria-expanded", "false"); },
    });
  });

  paint();
  return {
    el: pill,
    refresh: paint,
    destroy() { menu?.close(); pill.remove(); },
  };
}
