/**
 * Publish-verification strings — the ONE module every surface that narrates
 * the verification window reads. The `publish-verify` advisory, the progress panel's receipt swap,
 * both final-state toasts and the first-publish modal all compose their text
 * here, so the wording ladder cannot drift between surfaces the user sees
 * minutes apart.
 *
 * Pure: imports only i18n. No bindings, no @tauri-apps — safe for the modal
 * (types-only deps) and the panel alike.
 *
 * Two dash characters are LOAD-BEARING (not typography):
 *   - The notice splitter folds everything after the first " — " (em dash)
 *     into the collapsible detail (`groupNotices`, progress-panel-stage.ts).
 *     `terminalReason` uses it deliberately: head = title, detail = body +
 *     diagnosis.
 *   - The 90s escalation sentence therefore uses an EN dash (–) so the whole
 *     sentence — elapsed included — stays visible at rest.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

/**
 * The elapsed threshold at which the checking narrative escalates from
 * "Checking…" to "Still checking – …" (the original ladder).
 */
export const ESCALATE_AFTER_SECS = 90;

/** `m:ss` elapsed, wall-clock honest, never padded to hours. */
export function formatElapsed(elapsedSecs: number): string {
  const total = Math.max(0, Math.floor(elapsedSecs));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}

/**
 * The checking advisory's `reason` for the current rung: head sentence by
 * elapsed (and bootstrap pct when the payload reports one), with elapsed
 * riding after "·" as resting text (never a tooltip).
 *
 * The joins are NO-BREAK spaces (U+00A0), not ordinary spaces: the notice head
 * wraps now (.moss-notice-reason), and a breakable join could strand "· 1:23"
 * alone on a line, detached from the sentence it measures. Welded to the last
 * word, the ticker wraps together with it or not at all.
 */
export function checkingReason(
  elapsedSecs: number,
  bootstrapPct: number | null,
): string {
  const head =
    elapsedSecs >= ESCALATE_AFTER_SECS
      ? bootstrapPct != null && bootstrapPct < 100
        ? t('publish_verify.tor_connecting', { pct: String(bootstrapPct) })
        : t('publish_verify.still_checking')
      : t('publish_verify.checking');
  return `${head}\u00A0·\u00A0${formatElapsed(elapsedSecs)}`;
}

/** Terminal advisory head / brief NeedsAction toast title. */
export function terminalTitle(): string {
  return t('publish_verify.terminal_title');
}

/**
 * The per-code diagnosis line (the original ladder, verbatim):
 * `"down"` is the supervisor's own receiver-not-answering sentinel
 * (STACK_DOWN_CODE), `"takeover"` the failover belt, `null` no verdict at
 * all; everything else is a transport-level code (`"000:rc=*"`, …).
 */
export function diagnosisFor(httpCode: string | null | undefined): string {
  if (httpCode == null) return t('publish_verify.diag_no_verdict');
  if (httpCode === 'down') return t('publish_verify.diag_down');
  if (httpCode === 'takeover') return t('publish_verify.diag_takeover');
  return t('publish_verify.diag_transport');
}

/**
 * The terminal advisory's full `reason`: title, then — after the em-dash
 * delimiter the notice splitter keys on — the body and the diagnosis as the
 * collapsible detail.
 */
export function terminalReason(httpCode: string | null | undefined): string {
  return `${terminalTitle()} — ${t('publish_verify.terminal_body')} ${diagnosisFor(httpCode)}`;
}

/** The one success sentence: "Your site is live." (the live toast + modal). */
export function liveTitle(): string {
  return t('onionpress.success.title');
}

/** Modal title while the verdict is still `checking`. */
export function checkingTitle(): string {
  return t('onionpress.success.title_checking');
}

/** Modal title at the terminal `unreachable` verdict. */
export function notLiveTitle(): string {
  return t('onionpress.success.title_not_live');
}

/** Modal subline naming Tor's own bootstrap as the wait, with live pct. */
export function torConnectingSubline(pct: number): string {
  return t('onionpress.success.subline_tor_connecting', { pct: String(pct) });
}

/** Modal terminal note: the check outlives the window. */
export function modalKeepWatching(): string {
  return t('publish_verify.modal_keep_watching');
}

/** Every value `PublishReceipt.live` can hold. Declared here
 * rather than imported from publish-receipt.ts so this module stays a leaf
 * — publish-receipt.ts is the one importing FROM here, and a type-only
 * import back would still be a cycle a bundler has to break at runtime. */
export type ReceiptLiveState =
  | 'unverifiable'
  | 'checking'
  | 'live'
  | 'unreachable_here'
  | 'outdated'
  | 'offline'
  | 'incomplete';

/**
 * The receipt modal's title (design end-states table), one function for
 * every value `PublishReceipt.live` can hold. `checking` reuses the existing
 * narration key (`publish_verify.checking`) rather than minting near-
 * duplicate copy; `live` keeps the receipt's own pre-existing
 * `publish.success_title` (target-neutral: `onionpress.success.title`'s
 * Chinese names Tor explicitly — "你的洋葱网站已上线" — so it can't be
 * reused for a moss-hosted site); `unverifiable` reuses the pre-verification
 * "Published to {host}." title moss showed before this task. The word
 * "live" appears only in the checking and live titles — every settled
 * non-live title says what happened without claiming a verdict this
 * computer couldn't confirm.
 */
export function receiptLiveTitle(state: ReceiptLiveState, host: string): string {
  switch (state) {
    case 'unverifiable':
      return t('publish_receipt.published_to', { host });
    case 'checking':
      return t('publish_verify.checking');
    case 'live':
      return t('publish.success_title');
    case 'unreachable_here':
      return t('publish_verify.title_unreachable_here');
    case 'outdated':
      return t('publish_verify.title_outdated');
    case 'offline':
      return t('publish_verify.title_offline');
    case 'incomplete':
      return t('publish_verify.title_incomplete');
  }
}

/**
 * The Live row's second line. Never called for `unverifiable` — the row
 * itself doesn't render for that state ("no Live row" until moss
 * hosting has real verification).
 */
export function receiptLiveDetail(
  state: Exclude<ReceiptLiveState, 'unverifiable'>,
): string {
  switch (state) {
    case 'checking':
      return t('publish_verify.detail_checking');
    case 'live':
      return t('publish_verify.detail_live');
    case 'unreachable_here':
      return t('publish_verify.detail_unreachable_here');
    case 'outdated':
      return t('publish_verify.detail_outdated');
    case 'offline':
      return t('publish_verify.detail_offline');
    case 'incomplete':
      return t('publish_verify.detail_incomplete');
  }
}

/** A page verdict's kind — declared here for the same leaf-module reason
 * `ReceiptLiveState` is. */
export type PageVerdictKind = 'added' | 'moved' | 'removed';
