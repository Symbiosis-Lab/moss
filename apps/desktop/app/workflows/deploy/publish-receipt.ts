/**
 * PublishReceipt — the surface a publish hands back.
 *
 * A first or notable
 * publish gets the modal (peak-end: the reader watches the verdict settle);
 * a quiet, routine publish gets the toast, same verdict in one line. The
 * predicate (`receiptSize`) is computed from the receipt's own rows, never
 * chosen per surface, so the two sizes cannot drift apart.
 *
 * `showPublishReceipt` is the one entry point; everything else here is what
 * it dispatches to. The modal mirrors `PublishedAddressesModal`'s shape and
 * the toast reuses `addressToastActions` verbatim rather than forking a second
 * action-list builder.
 *
 * Calls `shared/ui/toast/toast-manager`'s `showToast` directly rather than going
 * through `UIUtils.showToast` (app.ts), a bare alias for the same function:
 * `first-publish-modal.ts` imports this module, and importing `app.ts` here
 * would grow the accepted app.ts ⇄ deploy-handler.ts ⇄ first-publish-modal.ts
 * cycle that `interim-no-circular` otherwise rejects.
 */

import { info } from '@symbiosis-lab/moss-ui/ui/log';
import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { showToast, showAck } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { BaseModal } from '@symbiosis-lab/moss-ui/ui/shared/ui/base-modal';
import { t, formatNumber } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createCopyButton } from '@symbiosis-lab/moss-ui/ui/shared/ui/copy-button';
import { pageUrl } from '@symbiosis-lab/moss-ui/ui/shared/page-url';
import {
  addressToastActions,
  createAddressRows,
  showPublishedAddresses,
  type DeployAddressLike,
} from './deploy-addresses';
import { buildReceiptRow, patchInPlace } from './receipt-row';
import { buildPicturesRows, picturesGone, type ReceiptPictures } from './receipt-pictures';
import { shutEmailComposer } from '../../editor/email-composer-panel-view';
import { adoptCopy, buildCopiesRows, copiesHeadline, copiesInTrouble, copiesRefusal, copiesRowsOpen, copiesToastClause, fixCopy, openPlace, stopRun, type CopiesActions, type CopyFixContext, type ReceiptCopies } from './receipt-copies';
import {
  receiptLiveTitle,
  receiptLiveDetail,
  type ReceiptLiveState,
  type PageVerdictKind,
} from '../../shared/publish-verify-strings';

export type PublishTarget = 'moss' | 'onionpress' | 'github-pages' | 'other';
export type PublishReceiptLive = 'unverifiable' | 'checking' | 'live' | 'unreachable_here' | 'outdated' | 'offline' | 'incomplete';

export interface PublishReceiptUploaded {
  files_uploaded: number;
  files_removed: number;
  pages_added: number;
  pages_updated: number;
  pages_moved: number;
  pages_removed: number;
}
export interface PublishReceiptPage {
  kind: 'added' | 'moved' | 'removed';
  title: string;
  path: string;
  old_path?: string | null;
}
export interface PublishReceiptNewsletter {
  armed: boolean;
  subscribers: number;
  /** The email step's outcome once it settled; absent while the receipt asks. */
  outcome?: NewsletterOutcome;
}

/** Strings are English literals until the design is picked. */
export type NewsletterOutcome =
  | { kind: 'open' }
  | { kind: 'sent'; recipients: number }
  | { kind: 'skipped' }
  | { kind: 'stopped' }
  | { kind: 'failed'; message: string };

/** The receipt still asks about the email: armed, and not yet sent or skipped. */
function emailAsks(r: PublishReceipt): boolean {
  return (r.newsletter?.armed ?? false) && !r.newsletter?.outcome;
}

const composerOpen = (r: PublishReceipt): boolean => r.newsletter?.outcome?.kind === 'open';

/** The name of the place open in the panel. */
const placeInPanel = (r: PublishReceipt): string | undefined => (composerOpen(r) ? t('publish_receipt.row_newsletter') : openPlace(r.copies));

function newsletterRow(n: PublishReceiptNewsletter): HTMLElement | null {
  const o = n.outcome;
  if (!o) {
    if (!n.armed) return null;
    return buildReceiptRow('pending', t('publish_receipt.row_newsletter'), n.subscribers === 1 ? t('publish_receipt.newsletter_ready_one') : t('publish_receipt.newsletter_ready', { n: n.subscribers }), 'newsletter');
  }
  const [mark, text]: ['pending' | 'done' | 'unknown' | 'attention', string] =
    o.kind === 'open' ? ['pending', t('copies.state.in_editor')]
    : o.kind === 'sent' ? ['done', o.recipients === 1 ? t('publish_receipt.newsletter_sent_one') : t('publish_receipt.newsletter_sent', { n: o.recipients })]
    : o.kind === 'skipped' ? ['unknown', t('publish_receipt.skipped_for_post')]
    : o.kind === 'stopped' ? ['unknown', t('publish_receipt.newsletter_not_sent')]
    : ['attention', o.message];
  return buildReceiptRow(mark, t('publish_receipt.row_newsletter'), text, 'newsletter');
}
export interface PublishReceiptDomain {
  host: string;
  confirmed: boolean;
}
export interface PublishReceipt {
  target: PublishTarget;
  url: string;
  host: string;
  first_publish: boolean;
  generation_id: string;
  /** What the push sent; null for a Syndicate-only run, which pushes nothing. */
  uploaded: PublishReceiptUploaded | null;
  pages: PublishReceiptPage[];
  /** Served addresses (`/scales.html`) this publish stopped serving that no page in `pages` names, only the ones that fit the cap. */
  removed_public_addresses: string[];
  /** Pages and addresses that did not fit the cap. */
  hidden_rows: number;
  live: PublishReceiptLive;
  newsletter: PublishReceiptNewsletter | null;
  domain: PublishReceiptDomain | null;
  addresses: DeployAddressLike[]; // reuse deploy-addresses.ts's shape (import type), never refork it
  /** Copies sent to other networks after the site is live; absent when the post names no channel. */
  copies?: ReceiptCopies | null;
  /** Pictures from other sites the publish found gone; absent until the hosts answer. */
  pictures?: ReceiptPictures | null;
}

/** The headline: a run that pushed no site says what happened to the channels, never that the site was published. */
function receiptTitle(r: PublishReceipt): string {
  if (r.uploaded) return receiptLiveTitle(r.live, r.host);
  return r.copies ? copiesHeadline(r.copies) : t('status.done');
}

/**
 * How many address kinds beyond `domain` a receipt carries — shared by
 * `receiptSize` (the modal/toast predicate) and the inline-rows-vs-link
 * choice below, so both read off the same number rather than two copies of
 * the same `Set`.
 */
function addressKindsBeyondDomain(addresses: readonly DeployAddressLike[]): number {
  return new Set(addresses.map((a) => a.kind).filter((k) => k !== 'domain')).size;
}

/**
 * Modal on a first or notable publish, toast on a quiet one. Computed from the receipt's own rows
 * so the two surfaces can never show a different verdict than each other.
 */
export function receiptSize(r: PublishReceipt): 'modal' | 'toast' {
  if (r.first_publish) return 'modal';
  const notable =
    r.pages.length > 0 ||
    r.removed_public_addresses.length > 0 ||
    emailAsks(r) ||
    (r.domain !== null && !r.domain.confirmed) ||
    r.live !== 'live' ||
    addressKindsBeyondDomain(r.addresses) > 1 ||
    copiesRowsOpen(r.copies) ||
    picturesGone(r.pictures) ||
    (r.copies?.first_to_channel ?? false);
  return notable ? 'modal' : 'toast';
}

/**
 * The Uploaded row's detail text, never a bare zero:
 * a quiet republish (nothing uploaded, nothing removed) reads "Nothing
 * changed", never "0 files uploaded". `PushAnswer` carries no separate "total files on
 * site" count, so the zero-branch string carries no numeric placeholder —
 * `files_uploaded` is provably 0 here (it's the branch's own guard), and
 * templating a value known in advance to always read 0 reproduces the
 * bare-zero violation with nicer words. Any real removal still takes the existing removed
 * wording, so it is never swallowed by the zero case.
 */
export function uploadedDetail(u: PublishReceiptUploaded): string {
  if (u.files_removed > 0) {
    return t('publish_receipt.uploaded_summary_removed', { n: u.files_uploaded, m: u.files_removed });
  }
  if (u.files_uploaded === 0) {
    return t('publish_receipt.uploaded_summary_zero');
  }
  if (u.files_uploaded === 1) return t('publish_receipt.uploaded_summary_one');
  return t('publish_receipt.uploaded_summary', { n: u.files_uploaded });
}

/**
 * Fade-through text swap for `.fading` (style.css): fade out, swap
 * the text at the trough, fade back in. `setTimeout`-then-classList, the
 * same shape as the editor's `is-fading` badge removal (inline-status.ts),
 * not a `transitionend` listener — reduced motion collapses the CSS side to
 * a jump cut but the text still swaps at the same 100ms mark either way.
 */
function fadeSwapText(el: HTMLElement, text: string): void {
  if (el.textContent === text && !el.classList.contains('fading')) return;
  el.classList.add('fading');
  setTimeout(() => {
    el.textContent = text;
    el.classList.remove('fading');
  }, 100);
}

/**
 * The Live row's mark state, keyed on `PublishReceiptLive`
 * (pending/done/attention/unknown are the only four the mark itself
 * understands). `offline` reads `unknown` rather than
 * `attention` because the control probe itself failed — nothing about the
 * SITE is known to be wrong, only that this computer can't ask right now.
 */
const LIVE_MARK: Record<Exclude<ReceiptLiveState, 'unverifiable'>, 'pending' | 'done' | 'attention' | 'unknown'> = {
  checking: 'pending',
  live: 'done',
  unreachable_here: 'attention',
  outdated: 'attention',
  incomplete: 'attention',
  offline: 'unknown',
};

/** `live` crosses Tauri IPC as an untyped string, so an unknown value reads `unknown`, never "undefined". */
function liveMarkState(live: Exclude<ReceiptLiveState, 'unverifiable'>): 'pending' | 'done' | 'attention' | 'unknown' {
  return LIVE_MARK[live] ?? 'unknown';
}

/**
 * The primary action reads `View page` instead of
 * `View site` when exactly one page was added, the Live check settled (not
 * `incomplete`, whose own primary stays), and no Newsletter row is showing
 * (Newsletter always wins).
 */
export function receiptPrimaryIsViewPage(r: PublishReceipt): boolean {
  if (r.newsletter?.armed) return false;
  if (r.live === 'incomplete') return false;
  return r.pages.filter((p) => p.kind === 'added').length === 1;
}

/**
 * The Website row's cause when a page verdict did not hold, in at most four
 * words. One cause, however many failed:
 * a removed address still served outranks a moved page, which outranks an
 * added one. A removed path the receipt lists among
 * `removed_public_addresses` has no page row, so its wording names the address.
 */
type PageVerdict = { kind: PageVerdictKind; path: string; ok: boolean };

function pageVerdictCause(pages: PageVerdict[], removedAddresses: readonly string[]): string | null {
  const failed = pages.filter((p) => !p.ok);
  const removed = failed.filter((p) => p.kind === 'removed');
  if (removed.some((p) => removedAddresses.includes(p.path))) return t('publish_receipt.cause_address_served');
  if (removed.length) return t('publish_receipt.cause_page_served');
  if (failed.some((p) => p.kind === 'moved')) return t('publish_receipt.cause_not_redirecting');
  if (failed.length) return t('publish_receipt.cause_not_reachable');
  return null;
}

/**
 * The receipt list, one row per place:
 * Uploaded, then the Website row, then Newsletter and the networks' copies.
 * No row per page: a page verdict that did not hold turns the Website row
 * amber with its cause (`PublishReceiptModal.applyLive`).
 *
 * The Website row (`data-row="live"`) renders whenever `r.live !==
 * 'unverifiable'`, the only value a target without verification carries.
 * It opens in the Live check's state and is patched in place.
 *
 * The Newsletter row appears only while armed ("Ready to
 * send to {n} subscribers", plain-ring state since nothing has happened yet
 * — the receipt is asking, not reporting).
 */
function buildReceiptRows(r: PublishReceipt, deps: CopiesActions, copiesOpen?: boolean): HTMLElement {
  const list = document.createElement('ul');
  list.className = 'receipt';
  if (r.uploaded) list.appendChild(buildReceiptRow('done', t('publish_receipt.row_uploaded'), uploadedDetail(r.uploaded), 'uploaded'));
  if (r.live !== 'unverifiable') {
    list.appendChild(buildReceiptRow(
      liveMarkState(r.live),
      t('publish_receipt.row_website'),
      receiptLiveDetail(r.live),
      'live',
    ));
  }
  // The journey's order: the site, then the email, then the networks.
  const newsletter = r.newsletter ? newsletterRow(r.newsletter) : null;
  if (newsletter) list.appendChild(newsletter);
  if (r.copies) for (const row of buildCopiesRows(r.copies, deps, copiesOpen)) list.appendChild(row);
  for (const row of buildPicturesRows(r.pictures, () => PublishReceiptModal.getOpen()?.stepAside())) list.appendChild(row);
  return list;
}

/**
 * The address line: host as an underlined accent
 * link that opens the site, `Copy` beside it. `.receipt-host` is the
 * own class for exactly this role; a plain `createCopyButton` sits beside it
 * rather than `createCodeWithCopy`, which would render the host a second
 * time inside a `<code>` element next to the link already showing it.
 */
function buildAddressLine(r: PublishReceipt, deps: { openUrl(href: string): void }): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'receipt-address';

  const host = document.createElement('button');
  host.type = 'button';
  host.className = 'receipt-host';
  host.textContent = r.host;
  host.addEventListener('click', () => deps.openUrl(r.url));
  wrap.appendChild(host);

  wrap.appendChild(createCopyButton({ value: r.host }));
  return wrap;
}

/**
 * A first publish that returned more than one address kind beyond `domain`
 * shows all of them right away — the reader has never seen these
 * and has no idea one is a CID and another a gateway, the same reasoning
 * `showPublishedAddresses` (deploy-addresses.ts) already applies to a first
 * publish's auto-opened window. Rendered with `createAddressRows`, never a
 * second row-builder, so a plugin's markup can't drift between this receipt
 * and the addresses window. `null` when there's nothing beyond the single
 * address line above (a routine publish gets the "All addresses" link in
 * `buildActions` instead, never both).
 */
function buildInlineAddressRows(
  r: PublishReceipt,
  deps: { openUrl(href: string): void },
): HTMLElement | null {
  if (!r.first_publish || addressKindsBeyondDomain(r.addresses) <= 1) return null;
  const grid = document.createElement('div');
  grid.className = 'moss-info-grid';
  for (const row of createAddressRows(r.addresses, deps)) grid.appendChild(row);
  return grid;
}

/**
 * The receipt's own hand-off to the email leg: `Send email`
 * closes the receipt and opens the composer; `Skip email` settles the row in
 * place, so the sheet stays to show the copies that go next. Supplied by whoever renders a
 * receipt for an article with the email channel armed — `showPublishReceipt`
 * threads it through unopinionated, same as `openUrl`.
 */
export interface PublishReceiptNewsletterActions {
  onSendEmail(): void;
  onSkipEmail(): void;
}

/**
 * The deploy handler owns both the newsletter state
 * (`getNewsletterReceiptState`) and the two actions above, but it cannot hand
 * either one to app-feedback.ts's `PublishReceipt` listener directly —
 * `interim-no-circular` already accepts deploy-handler.ts -> publish-receipt.ts
 * as one edge, and app-feedback.ts -> deploy-handler.ts would close a cycle
 * back through this file (app-feedback -> deploy-handler -> publish-receipt
 * -> [this registry] -> app-feedback, if app-feedback imported the handler).
 * The handler's constructor registers itself here ONCE instead; every render
 * call site (`showPublishReceipt`) consults the registry rather than each
 * caller threading the wiring through by hand, so first-publish-modal.ts's
 * own `showPublishReceipt` call picks it up for free.
 */
/** What a receipt shows from the publish that produced it, beyond what Rust built. */
export interface ReceiptRun {
  newsletter: PublishReceiptNewsletter | null;
  /** This post's places after the site and the email, in the run's order; null when it names none. */
  copies: ReceiptCopies | null;
  pictures?: ReceiptPictures | null;
}

export interface ReceiptEmailHooks extends PublishReceiptNewsletterActions {
  /** The run `receipt` reports, found by its generation (later, if its push is still settling); null when none is known. */
  runFor(receipt: PublishReceipt): ReceiptRun | null | Promise<ReceiptRun | null>;
  /**
   * Resolves once any in-flight newsletter arming has settled. A first
   * publish arms on an async chain independent of the first-publish window's
   * own push, so that window awaits this before rendering its receipt.
   */
  awaitArmed(): Promise<void>;
  /** The folder a row's fix sends from. */
  folderPath?(): string;
}

let receiptEmailHooks: ReceiptEmailHooks | null = null;

/** Called once by the deploy handler's constructor; `null` clears it (tests only). */
export function registerReceiptEmailHooks(hooks: ReceiptEmailHooks | null): void {
  receiptEmailHooks = hooks;
}

/**
 * Await any in-flight newsletter arming before rendering a receipt that
 * depends on it. A no-op when no hooks are registered (tests, or a receipt
 * shown before the handler constructs).
 */
export async function awaitReceiptArming(): Promise<void> {
  await receiptEmailHooks?.awaitArmed();
}

/**
 * The actions row: one solid primary (`View site`),
 * one outlined secondary (`Later` on first publish, `Done` otherwise) —
 * `.moss-btn-primary` / `.moss-btn-secondary`, the shared modal footer pair
 * (secondary leading, primary trailing).
 *
 * When the newsletter is armed, a Newsletter row is
 * offering a real decision and the pair overrides to `Send email`/`Skip
 * email` instead — the single-shot handoff, never both pairs at once. Armed
 * without `newsletterActions` falls back to the plain View/Done pair rather
 * than rendering a dead button.
 *
 * Absent an armed newsletter, `receiptPrimaryIsViewPage` can still override
 * the primary to `View page`, pointed at the one Added page's own URL rather
 * than the site root.
 *
 * A later publish (not first) that still returned more than one address kind
 * beyond `domain` gets a plain `All addresses` link ahead of the pair — a
 * first publish already showed every address inline (`buildInlineAddressRows`),
 * so the two never both appear. It opens `PublishedAddressesModal` via
 * `showPublishedAddresses` rather than reaching into that class directly.
 */
function buildActions(
  r: PublishReceipt,
  deps: CopiesActions,
  onDone: () => void,
  newsletterActions: PublishReceiptNewsletterActions | undefined,
  onSkip: () => void,
): HTMLElement {
  const row = document.createElement('div');
  row.className = 'moss-modal-actions';
  const armed = emailAsks(r) && newsletterActions !== undefined;
  const viewPage = !armed && receiptPrimaryIsViewPage(r);
  const place = armed || !deps.onStop ? undefined : placeInPanel(r);

  if (!r.first_publish && addressKindsBeyondDomain(r.addresses) > 1) {
    const allAddresses = document.createElement('button');
    allAddresses.type = 'button';
    allAddresses.className = 'moss-link--subtle';
    allAddresses.setAttribute('data-action', 'all-addresses');
    allAddresses.textContent = t('publish.addresses.all');
    allAddresses.addEventListener('click', () => showPublishedAddresses(r.host, r.addresses));
    row.appendChild(allAddresses);
  }

  // Footer contract: secondary/dismiss leading, default/primary trailing —
  // DOM order is left-to-right in this plain row, so the secondary button is
  // built and appended first.
  const secondary = document.createElement('button');
  secondary.type = 'button';
  secondary.className = 'moss-btn moss-btn-secondary';
  if (armed) {
    secondary.setAttribute('data-action', 'skip-email');
    secondary.textContent = t('publish_receipt.action_skip_email');
    secondary.addEventListener('click', onSkip);
  } else if (place) {
    secondary.setAttribute('data-action', 'stop-run');
    secondary.textContent = t('publish_run.stop_here');
    secondary.addEventListener('click', () => { onDone(); deps.onStop!(); });
  } else {
    secondary.setAttribute('data-action', r.first_publish ? 'later' : 'done');
    secondary.textContent = t(r.first_publish ? 'publish.later' : 'status.done');
    secondary.addEventListener('click', onDone);
  }
  row.appendChild(secondary);

  // A run that pushed no site has no site to view: Done is its only button.
  const action = armed ? 'send-email' : place ? 'back-to-place' : viewPage ? 'view-page' : r.uploaded ? 'view' : null;
  if (action === null) return row;
  const primary = document.createElement('button');
  primary.type = 'button';
  primary.className = 'moss-btn moss-btn-primary';
  primary.setAttribute('data-action', action);
  if (armed) {
    // It opens the email to read; the composer's own Send sends it.
    primary.textContent = t('publish_receipt.action_review_email');
    // Closes the receipt before it opens the composer.
    primary.addEventListener('click', () => { onDone(); newsletterActions!.onSendEmail(); });
  } else if (place) {
    primary.textContent = t('publish_run.back_to', { name: place });
    primary.addEventListener('click', onDone);
  } else if (viewPage) {
    const page = r.pages.find((p) => p.kind === 'added')!;
    const href = pageUrl(r.host, page.path);
    primary.textContent = t('publish_receipt.action_view_page');
    primary.addEventListener('click', () => deps.openUrl(href));
  } else {
    primary.textContent = t('publish.addresses.view');
    primary.addEventListener('click', () => deps.openUrl(r.url));
  }
  row.appendChild(primary);

  return row;
}

let receiptTitleIdCounter = 0;

export class PublishReceiptModal extends BaseModal {
  // BaseModal keeps its own open-instance record private; this mirrors it.
  private static openInstance: PublishReceiptModal | null = null;

  private readonly titleId = `moss-receipt-title-${receiptTitleIdCounter++}`;

  // While the email asks, any way the sheet ends must settle it, or the run
  // waits on a click that never comes. Done, Review email and Skip email mark
  // this first, so `close()` skips the email only on a bare dismiss (Esc, the
  // backdrop).
  private emailLegSettled = false;

  /** The latest page verdicts' cause, or `null` while every page held. */
  private pageCause: string | null = null;

  constructor(
    private receipt: PublishReceipt,
    private deps: CopiesActions,
    private newsletterActions?: PublishReceiptNewsletterActions,
  ) {
    super();
    if (lastVerdict?.generation === receipt.generation_id) this.pageCause = pageVerdictCause(lastVerdict.pages, receipt.removed_public_addresses);
    this.container.classList.add('moss-modal--receipt');
    this.container.setAttribute('aria-labelledby', this.titleId);
  }

  private handleActionDone(): void {
    this.emailLegSettled = true;
    this.close();
  }

  /**
   * Skip settles the email row in place: `onSkipEmail` records the outcome,
   * which repaints this sheet synchronously (`noteEmail` → `applyRun`). A run
   * that records none has nothing more to show, so the sheet closes.
   */
  private handleSkip(): void {
    this.emailLegSettled = true;
    this.newsletterActions?.onSkipEmail();
    if (emailAsks(this.receipt)) this.close();
  }

  private actions(r: PublishReceipt): HTMLElement {
    return buildActions(r, this.deps, () => this.handleActionDone(), this.newsletterActions, () => this.handleSkip());
  }

  /** On itself, so a mouse click that opened the sheet paints no ring on its first link. */
  protected initialFocus(): HTMLElement {
    this.container.tabIndex = -1;
    return this.container;
  }

  open(): void {
    super.open();
    // `super.open()` can no-op (another live instance already owns the
    // screen — base-modal.ts's own re-entrancy guard) without this instance
    // ever becoming open; only claim the slot when it actually did.
    if (this._isOpen) PublishReceiptModal.openInstance = this;
    // The email question is what the sheet asks: start there, not on the site link.
    if (this._isOpen && emailAsks(this.receipt) && this.newsletterActions) {
      this.container.querySelector<HTMLButtonElement>('[data-action="send-email"]')?.focus();
    }
  }

  close(): void {
    const emailPending =
      this._isOpen &&
      emailAsks(this.receipt) &&
      this.newsletterActions !== undefined &&
      !this.emailLegSettled;
    if (emailPending) this.emailLegSettled = true;
    super.close();
    if (PublishReceiptModal.openInstance === this) PublishReceiptModal.openInstance = null;
    if (emailPending) this.newsletterActions!.onSkipEmail();
  }

  /** The open receipt modal, or `null` — the `applyPublishVerdictToReceipt`. */
  static getOpen(): PublishReceiptModal | null {
    return PublishReceiptModal.openInstance?._isOpen ? PublishReceiptModal.openInstance : null;
  }

  reports(generation: string): boolean {
    return this.receipt.generation_id === generation;
  }

  /**
   * In-place update for the Live verdict: only
   * `data-state` and text change on the nodes `buildReceiptRows` built, so
   * the mark's transition and the pending arc's spin animate a stable
   * element. The title swaps through the same `.fading` fade-through, so the
   * headline settles as part of the mark's morph. With no Website row
   * (opened `unverifiable`) only the title updates. The per-page verdicts turn
   * the row amber with the cause when one did not hold; an empty list (the
   * control probe never confirmed the generation) leaves the cause as it was.
   */
  applyLive(state: Exclude<ReceiptLiveState, 'unverifiable'>, pages: PageVerdict[] = []): void {
    this.receipt = { ...this.receipt, live: state };
    if (pages.length > 0) this.pageCause = pageVerdictCause(pages, this.receipt.removed_public_addresses);
    this.paintWebsiteRow();
    this.paintTitle();
  }

  private paintTitle(): void {
    const title = this.container.querySelector<HTMLElement>('.moss-modal-title');
    if (title) fadeSwapText(title, receiptTitle(this.receipt));
  }

  /**
   * The run moved on: patch the rows in place, so focus stays where it was and
   * an open Copies list stays open (it also opens when a place starts needing
   * the author). The footer is rebuilt once the email stops asking.
   */
  applyRun(r: PublishReceipt): void {
    const asked = emailAsks(this.receipt);
    const before = placeInPanel(this.receipt);
    const copies = this.container.querySelector<HTMLElement>('ul.receipt-copies');
    const open = copies ? !copies.hidden || (copiesRowsOpen(r.copies) && !copiesRowsOpen(this.receipt.copies)) : undefined;
    this.receipt = r;
    const list = this.container.querySelector('ul.receipt');
    if (list) patchInPlace(list, buildReceiptRows(r, this.deps, open));
    this.paintWebsiteRow();
    this.paintTitle();
    if ((asked && !emailAsks(r)) || before !== placeInPanel(r)) {
      const footer = this.container.querySelector('.moss-modal-actions');
      const hadFocus = footer?.contains(document.activeElement) ?? false;
      const next = this.actions(r);
      footer?.replaceWith(next);
      // The pressed button is gone; the one now in its place takes the focus.
      if (hadFocus) next.querySelector<HTMLButtonElement>('.moss-btn-secondary')?.focus();
    }
  }

  /** Make way for a surface a row's fix opens; the sheet stays while the email still asks. */
  stepAside(): void {
    if (!emailAsks(this.receipt) || !this.newsletterActions || this.emailLegSettled) this.close();
  }

  private paintWebsiteRow(root: ParentNode = this.container): void {
    const row = root.querySelector<HTMLElement>('[data-row="live"]');
    if (!row || this.receipt.live === 'unverifiable') return;
    const mark = row.querySelector<SVGSVGElement>('svg.mark');
    if (mark) mark.dataset.state = this.pageCause ? 'attention' : liveMarkState(this.receipt.live);
    const detailEl = row.querySelector<HTMLElement>('.receipt-detail');
    if (detailEl) detailEl.textContent = this.pageCause ?? receiptLiveDetail(this.receipt.live);
  }

  renderContent(): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'moss-stack';

    const title = document.createElement('h2');
    title.className = 'moss-modal-title';
    title.id = this.titleId;
    title.textContent = receiptTitle(this.receipt);
    wrap.appendChild(title);

    if (this.receipt.uploaded) wrap.appendChild(buildAddressLine(this.receipt, this.deps));
    const inlineAddresses = buildInlineAddressRows(this.receipt, this.deps);
    if (inlineAddresses) wrap.appendChild(inlineAddresses);
    wrap.appendChild(buildReceiptRows(this.receipt, this.deps));
    this.paintWebsiteRow(wrap);

    if (this.receipt.first_publish) {
      const fine = document.createElement('p');
      fine.className = 'fineprint';
      fine.textContent = t('publish_receipt.first_publish_note');
      wrap.appendChild(fine);
    }

    wrap.appendChild(this.actions(this.receipt));

    return wrap;
  }
}

/**
 * The one entry point. Chooses the surface via `receiptSize` and dispatches
 * — a caller never decides modal-vs-toast itself. `newsletterActions` is
 * optional and only read when the receipt's own `newsletter.armed` is true;
 * a caller that never arms the newsletter never needs to pass it.
 */
export function showPublishReceipt(
  receipt: PublishReceipt,
  newsletterActions?: PublishReceiptNewsletterActions,
  run?: ReceiptRun | null,
): void {
  // Rust never learns the email or the places; an explicit `run` or `newsletterActions` wins over the registry's.
  const hooks = receiptEmailHooks;
  const known = run !== undefined ? run : hooks?.runFor(receipt);
  if (known instanceof Promise) {
    void known.then((settled) => showPublishReceipt(receipt, newsletterActions, settled));
    return;
  }
  const patched = known === undefined ? receipt : { ...receipt, newsletter: known?.newsletter ?? null, copies: known?.copies ?? receipt.copies, pictures: known?.pictures ?? receipt.pictures };
  startRun(patched, newsletterActions);

  if (receiptSize(patched) === 'modal') {
    openRunSheet();
    return;
  }

  const toastActions = addressToastActions(patched.addresses, {
    viewUrl: patched.url,
    onShowAll: () => showPublishedAddresses(patched.host, patched.addresses),
  });
  showToast(
    { what: patched.copies && patched.uploaded ? `${receiptTitle(patched)} · ${copiesToastClause(patched.copies)}` : receiptTitle(patched), severity: 'ShippedDegraded' },
    toastActions.length ? { actions: toastActions } : {},
  );
}

/**
 * The last publish's Live verdict. It can land before its receipt is shown, and
 * every repaint and reopen of the sheet reads `lastRun`, so the verdict is kept
 * here and folded into the run rather than painted only onto an open sheet.
 */
let lastVerdict: { generation: string; state: Exclude<ReceiptLiveState, 'unverifiable'>; pages: PageVerdict[] } | null = null;

function withVerdict(r: PublishReceipt): PublishReceipt {
  if (!lastVerdict || r.live === 'unverifiable') return r;
  const { generation, state } = lastVerdict;
  const taken = generation === r.generation_id;
  info(`[RECEIPT] verdict ${state} for ${generation}, receipt ${r.generation_id}: ${taken ? 'shown' : "refused, it is another publish's"}`);
  return taken ? { ...r, live: state } : r;
}

/** The run the last receipt reported, which the sheet reopens on. */
let lastRun: { receipt: PublishReceipt; actions?: PublishReceiptNewsletterActions } | null = null;

/** The one place a run is made, also for a run with no site push (Syndicate only). */
export function startRun(receipt: PublishReceipt, newsletterActions?: PublishReceiptNewsletterActions): void {
  const hooks = receiptEmailHooks;
  const actions = newsletterActions ?? (hooks ? { onSendEmail: hooks.onSendEmail, onSkipEmail: hooks.onSkipEmail } : undefined);
  lastRun = { receipt: withVerdict(receipt), actions };
}

/** The receipt of a channel-only run: no site was pushed, so nothing is uploaded or verified. */
export function channelOnlyReceipt(url: string, run: ReceiptRun): PublishReceipt {
  return { target: 'other', url, host: new URL(url).host, first_publish: false, generation_id: '', uploaded: null, pages: [], removed_public_addresses: [], hidden_rows: 0, live: 'unverifiable', domain: null, addresses: [], newsletter: run.newsletter, copies: run.copies };
}

/**
 * The page a publish is for. Replaced whole on every navigation, so a publish
 * that takes it at the click keeps its post and channels across its awaits.
 */
export interface PublishScope {
  readonly platforms: readonly string[];
  readonly onArticle: boolean;
  /** The post's source file, resolved at the navigation; null off a post. */
  readonly sourcePath: string | null;
  /** Which opening of that page the scope was read from. */
  readonly visit?: number;
  /** The post's chosen channels whose copy a publish would send; the rest stand up to date. */
  readonly copiesDue: readonly string[];
  /** The page changed since the site was last published; null while moss doesn't know. */
  readonly edited?: boolean | null;
  /** Those of `copiesDue` whose send opens the network's editor, so the panel opens on the press. */
  readonly editors?: readonly string[];
  /** The channels that are on and wait for the author, signed out or failed, none of them in `platforms`. */
  readonly asking?: ReadonlyArray<{ channel: string; signedOut: boolean; failed?: string }>;
  /** Some channel is on, even with nothing to send. */
  readonly anyOn?: boolean;
  /** The run goes on after a stop, with only these channels. */
  readonly left?: boolean;
  /** Send to each channel by name: another one the post is set for waits for the author. */
  readonly byName?: boolean;
  /** The channels whose refused or uncertain copy the author said to send again. */
  readonly retry?: readonly string[];
}

/** What a publish's receipt reads from its run: its page, its email if one was armed, and its pictures found gone. */
export interface RunForReceipt {
  scope: PublishScope | null;
  newsletter: PublishReceiptNewsletter | null;
  pictures: ReceiptPictures | null;
}

/** A publish's copies: where they link to, and whether moss fetches each page first. */
export interface ShipCopies {
  siteUrl: string;
  /** False only after a host's Live verdict; every other publish returns before proof that its pages serve. */
  checkPages: boolean;
}

/** A new publish starts: the last run's sheet is not this one's. */
export function forgetRun(): void {
  lastRun = null;
}

/** The run moved on: remember it, and repaint the sheet when it is open. With `generation`, only that publish's run. False when no run took the patch. */
export function updateRunReceipt(patch: Partial<PublishReceipt>, generation?: string): boolean {
  if (!lastRun || (generation !== undefined && lastRun.receipt.generation_id !== generation)) return false;
  lastRun.receipt = { ...lastRun.receipt, ...patch };
  PublishReceiptModal.getOpen()?.applyRun(lastRun.receipt);
  return true;
}

/** Open the sheet on the run as it stands now; false when no run has a sheet to show. */
export function openRunSheet(): boolean {
  if (!lastRun) return false;
  if (PublishReceiptModal.getOpen()) return true;
  const openUrl = (href: string) => {
    void openExternal(href).catch(() => {});
  };
  const fixContext = (): CopyFixContext | null => {
    const run = lastRun;
    if (!run?.receipt.copies) return null;
    return {
      copies: run.receipt.copies,
      folder: receiptEmailHooks?.folderPath?.() ?? null,
      siteUrl: run.receipt.url,
      openUrl,
      stepAside: () => PublishReceiptModal.getOpen()?.stepAside(),
      note: (update) => {
        if (lastRun === run && run.receipt.copies) updateRunReceipt({ copies: update(run.receipt.copies) });
      },
    };
  };
  const onAction: CopiesActions['onAction'] = (channel, action) => {
    const ctx = fixContext();
    if (ctx) fixCopy(channel, action, ctx);
  };
  const onAdopt: CopiesActions['onAdopt'] = async (channel, url) => {
    const ctx = fixContext();
    return ctx ? adoptCopy(channel, url, ctx) : null;
  };
  new PublishReceiptModal(lastRun.receipt, { openUrl, onAction, onAdopt, onStop: () => (lastRun && composerOpen(lastRun.receipt) ? shutEmailComposer() : stopRun()) }, lastRun.actions).open();
  return true;
}

/**
 * The post-publish verdict, for the moss-hosting states only (OnionPress's
 * `unreachable` stays in `deploy-handler.ts`). It is kept for the run, then
 * patched into an open sheet; with no sheet open, a settled `publish` verdict
 * becomes an attention toast, and `live`, `checking` and `resume` are not news.
 * Takes only the fields it reads: this file may not import bindings.ts
 * (.dependency-cruiser.cjs).
 */
export function applyPublishVerdictToReceipt(verdict: {
  state: Exclude<ReceiptLiveState, 'unverifiable'> | 'unreachable';
  url: string;
  pages: PageVerdict[];
  origin: 'publish' | 'resume';
  generation: string;
}): void {
  if (verdict.state === 'unreachable') return;
  // A later check of the same publish answers for its receipt too.
  if (verdict.origin === 'publish' || lastVerdict?.generation === verdict.generation) {
    // An empty page list (the probe never confirmed the generation) keeps the last one's pages.
    const pages = verdict.pages.length > 0 || lastVerdict?.generation !== verdict.generation ? verdict.pages : lastVerdict.pages;
    lastVerdict = { generation: verdict.generation, state: verdict.state, pages };
    if (lastRun) lastRun.receipt = withVerdict(lastRun.receipt);
  }
  const modal = PublishReceiptModal.getOpen();
  if (modal) {
    if (modal.reports(verdict.generation)) modal.applyLive(verdict.state, verdict.pages);
    return;
  }
  if (verdict.state === 'live' || verdict.state === 'checking') return;
  if (verdict.origin !== 'publish') return;
  const host = verdict.url.replace(/^https?:\/\//, '').split(/[/?]/)[0];
  showAck(receiptLiveTitle(verdict.state, host), {
    awaitAttention: true,
    inlineLink: { label: host, url: verdict.url },
  });
}

/** What to say of a letter held after its first readers; null when it reached nobody or everybody. */
export const partlySent = ({ sent, failed }: { sent: number; failed: number }): string | null =>
  sent > 0 && failed > 0 ? t('copies.sent_of', { sent: formatNumber(sent), total: formatNumber(sent + failed) }) : null;

export function noteEmail(outcome: NewsletterOutcome): void {
  const r = lastRun?.receipt ?? null;
  if (!r?.newsletter) return;
  updateRunReceipt({ newsletter: { ...r.newsletter, outcome } });
}

/** The rows `copies` names; a run that goes on after a stop keeps the others of its post. */
export function noteCopies(copies: ReceiptCopies): void {
  const had = lastRun?.receipt.copies;
  if (had?.kind !== copies.kind || had.post !== copies.post) return void updateRunReceipt({ copies });
  const fresh = new Map(copies.copies.map((x) => [x.channel, x]));
  const rows = had.copies.map((x) => fresh.get(x.channel) ?? x);
  updateRunReceipt({ copies: { ...copies, copies: [...rows, ...copies.copies.filter((x) => !rows.includes(x))] } });
}

/**
 * At the run's end, with the sheet closed: it comes back when something is
 * unresolved, or when the last network's turn is over (`sendEnded`), whatever
 * each copy ended as. Otherwise, after a step that took the panel (`announceDone`),
 * a toast that can open it says what a channel refused, or else that every
 * step held. A channel's page still open in the panel (`panelOpen`) is the
 * hand-over: nothing opens over it.
 */
export function returnRunSheet(announceDone: boolean, panelOpen = false, sendEnded = false): void {
  const r = lastRun?.receipt ?? null;
  if (!r || PublishReceiptModal.getOpen() || panelOpen) return;
  if (r.newsletter?.outcome?.kind === 'failed' || copiesInTrouble(r.copies, !!r.newsletter) || picturesGone(r.pictures)) {
    openRunSheet();
    return;
  }
  // The last network's turn is over: what was sent shows, however each copy ended.
  if (sendEnded && r.copies?.copies.some((x) => ['posted', 'updated', 'not-confirmed', 'handoff', 'scheduled'].includes(x.state))) {
    openRunSheet();
    return;
  }
  if (!announceDone) return;
  showToast(
    { what: copiesRefusal(r.copies) || t('publish_run.all_done'), severity: 'ShippedDegraded' },
    { actions: [{ label: t('publish_run.see_all'), onClick: () => openRunSheet() }] },
  );
}
