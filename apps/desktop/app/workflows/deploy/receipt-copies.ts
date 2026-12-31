/**
 * The receipt's Copies line: one summary row for the copies a publish sends to
 * other networks, with a disclosure listing each place in the folder's order.
 */

import { buildReceiptRow, type MarkState } from './receipt-row';
import { eventBus, Events, type OpenFileInEditorEvent, type OpenSettingsModalEvent } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { andList, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createPillInput } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';
import { adoptCopyAt, askWhoIsSignedIn, sendCopies, setPostChannel, stopCopies, type AdoptRefusal, type CopiesAnswer, type HeldWhy, type Sent } from '../../platform/copies';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';

export type CopyState =
  | 'waiting'
  | 'after-email'
  | 'in-editor'
  | 'draft-saved'
  | 'scheduled'
  | 'sending'
  | 'posted'
  | 'updated'
  | 'kept'
  | 'failed'
  | 'uncertain'
  | 'not-confirmed'
  | 'handoff'
  | 'held'
  | 'deleted'
  | 'needs-site'
  | 'skipped';

/** What a place the send said nothing about reads as. */
export type NoAnswer = Extract<CopyState, 'waiting' | 'skipped' | 'needs-site' | 'held'>;

/** Why a network refused, which decides the one fix offered. */
export type CopyCause = 'auth' | 'content' | 'network';

export interface ReceiptCopy {
  channel: string;
  name: string;
  state: CopyState;
  form?: 'thread' | 'teaser';
  parts?: number;
  url?: string;
  cause?: CopyCause;
  message?: string;
  /** What the network's editor did not take, as the person knows it: picture file names, or the title. */
  missing?: string[];
  /** Why a held copy is held. */
  why?: HeldWhy;
  /** A held copy whose send was the author's word to post again, which Try again repeats. */
  pressed?: boolean;
  /** A hand-off's text, for Copy text. */
  text?: string;
  /** The remote outcome still stands when a local write fails. */
  unrecorded?: boolean;
  /** The account is signed out now, whatever the copy failed for: only a sign-in helps. */
  signedOut?: boolean;
}

export interface ReceiptCopies {
  /** `edit`: the publish changed posts that already had copies. */
  kind: 'new' | 'edit';
  copies: ReceiptCopy[];
  /** The first copy this site ever sends to one of these channels. */
  first_to_channel?: boolean;
  /** The post these copies are of, relative to the folder: Edit post opens it. */
  post?: string;
}

export interface CopiesActions {
  openUrl(href: string): void;
  onAction?(channel: string, action: CopyAction): void;
  /** Record a copy the author says exists. Resolves to why it was not recorded, or null. */
  onAdopt?(channel: string, url: string): Promise<string | null>;
  /** End the run as shutting the open place's panel does. */
  onStop?(): void;
}

export const stopRun = (): void => { void stopCopies(); };

/** The place whose page waits for the author. */
export function openPlace(c: ReceiptCopies | null | undefined): string | undefined {
  return c?.copies.find((x) => x.state === 'in-editor')?.name;
}

export type CopyAction = 'retry' | 'reconnect' | 'edit-post' | 'skip' | 'check' | 'post-anyway' | 'adopt' | 'copy-text' | 'open-draft';

/** The copy is in the author's hands, which is no trouble: it is neither counted unsent nor a reason to bring the sheet back. */
const HANDOVER: ReadonlySet<CopyState> = new Set(['handoff', 'in-editor', 'draft-saved']);
const ATTENTION: ReadonlySet<CopyState> = new Set(['failed', 'uncertain', 'not-confirmed', 'held', 'needs-site']);
const WAITING: ReadonlySet<CopyState> = new Set(['waiting', 'after-email']);

/** Whether the copies' rows start open: something went wrong or is missing, or a copy waits in the author's hands. */
export function copiesRowsOpen(c: ReceiptCopies | null | undefined): boolean {
  return Boolean(c?.copies.some((x) => ATTENTION.has(x.state) || HANDOVER.has(x.state) || x.missing));
}

/** A copy that needs the sheet: not one waiting in the author's hands, and a refusal only when `refused` says the sheet is the run's one place. */
export function copiesInTrouble(c: ReceiptCopies | null | undefined, refused = false): boolean {
  return Boolean(c?.copies.some((x) => ATTENTION.has(x.state) && (refused || x.state !== 'failed')));
}

/** What the channels that refused said, in their marks' words; empty when none did. */
export function copiesRefusal(c: ReceiptCopies | null | undefined): string {
  return (c?.copies ?? []).filter((x) => x.state === 'failed').map((x) => x.message || t(STATUS.failed, { name: x.name })).join(' ');
}

function sentCount(c: ReceiptCopies): number {
  return c.copies.filter((x) => x.state === 'posted' || x.state === 'updated').length;
}

function names(list: ReceiptCopy[]): string {
  return andList(list.map((x) => x.name));
}

/** The toast's clause after "Your site is live": the quiet default. */
export function copiesToastClause(c: ReceiptCopies): string {
  if (c.kind === 'new') {
    const n = sentCount(c);
    return n === 1 ? t('copies.toast_sent_one') : t('copies.toast_sent', { n });
  }
  return summary(c).text;
}

/** The copies' one-line state, for a headline when no site was published. */
export function copiesHeadline(c: ReceiptCopies): string {
  return summary(c).text;
}

function summary(c: ReceiptCopies): { state: MarkState; text: string } {
  const live = c.copies.filter((x) => x.state !== 'skipped');
  if (c.kind === 'edit') {
    const updated = live.filter((x) => x.state === 'updated');
    const kept = live.filter((x) => x.state === 'kept');
    const head = updated.length ? t('copies.updated_on', { names: names(updated) }) : t('copies.none_updated');
    const tail = kept.length ? ` · ${t(kept.length === 1 ? 'copies.kept_one' : 'copies.kept', { names: names(kept) })}` : '';
    return { state: 'done', text: head + tail };
  }
  const needs = live.filter((x) => ATTENTION.has(x.state));
  if (needs.length) {
    const what =
      needs.length > 1 ? t('copies.need_you', { n: needs.length })
      : needs[0].state === 'handoff' ? t('copies.ready_on', { name: needs[0].name })
      : t('copies.needs_you', { name: needs[0].name });
    return { state: 'attention', text: `${t('copies.sent_of', { sent: sentCount(c), total: live.length })} · ${what}` };
  }
  const handed = live.filter((x) => HANDOVER.has(x.state));
  if (handed.length && !live.some((x) => x.state === 'sending')) {
    const say = (x: ReceiptCopy) => x.state === 'handoff' ? t('copies.ready_on', { name: x.name }) : x.state === 'draft-saved' ? t('copies.state.draft_saved', { name: x.name }) : `${x.name} · ${t('copies.state.in_editor')}`;
    return { state: 'pending', text: handed.map(say).join(' · ') };
  }
  const sending = live.findIndex((x) => x.state === 'sending');
  if (sending >= 0) {
    return { state: 'pending', text: t('copies.sending_to', { name: live[sending].name, i: sending + 1, n: live.length }) };
  }
  if (live.length === 0 && c.copies.length > 0) return { state: 'unknown', text: t('publish_receipt.skipped_for_post') };
  if (live.every((x) => WAITING.has(x.state))) {
    return { state: 'pending', text: live.some((x) => x.state === 'after-email') ? t('copies.state.after_email') : t('copies.waiting_live') };
  }
  const n = sentCount(c), scheduled = live.filter((x) => x.state === 'scheduled');
  const sent = n || !scheduled.length ? [n === 1 ? t('copies.sent_one') : t('copies.sent', { n })] : [];
  if (scheduled.length) sent.push(t('copies.state.scheduled', { name: names(scheduled) }));
  return { state: 'done', text: sent.join(' · ') };
}

function copyMark(s: CopyState): MarkState {
  switch (s) {
    case 'sending':
    case 'in-editor':
    case 'handoff':
    case 'draft-saved':
      return 'pending';
    case 'posted':
    case 'updated':
    case 'scheduled':
      return 'done';
    case 'failed':
    case 'uncertain':
    case 'not-confirmed':
    case 'held':
    case 'needs-site':
    case 'deleted':
      return 'attention';
    default:
      return 'unknown';
  }
}

function formNote(x: ReceiptCopy): string {
  if (x.form === 'thread') return t('copies.form_thread', { n: x.parts ?? 2 });
  if (x.form === 'teaser') return t('copies.form_teaser');
  return '';
}

const ACTION_LABEL = {
  retry: 'copies.action.retry',
  reconnect: 'copies.action.reconnect',
  'edit-post': 'copies.action.edit_post',
  skip: 'copies.action.skip',
  check: 'copies.action.check',
  'post-anyway': 'copies.action.post_anyway',
  adopt: 'copies.action.adopt',
  'copy-text': 'copies.action.copy_text',
  'open-draft': 'copies.action.open_draft',
} as const satisfies Record<CopyAction, string>;

function actionsFor(x: ReceiptCopy): CopyAction[] {
  return fixesFor(x).filter((a) => (a !== 'open-draft' || x.url) && (a !== 'copy-text' || x.text));
}

function fixesFor(x: ReceiptCopy): CopyAction[] {
  switch (x.state) {
    case 'failed':
      if (x.cause === 'auth' || x.signedOut) return ['reconnect', 'retry', 'skip'];
      if (x.cause === 'content') return ['edit-post', 'skip'];
      return ['retry', 'skip'];
    case 'uncertain':
      return ['check', 'post-anyway', 'adopt'];
    case 'not-confirmed':
      return ['retry', 'adopt'];
    case 'handoff':
      return ['copy-text', 'adopt'];
    case 'held':
      // Signed out: sending again cannot succeed until the channel's Settings signs it in.
      // Off for this post: only turning the channel on sends it.
      if (x.why === 'not_named') return [];
      if (x.why === 'unnamed_account') return ['check', 'skip'];
      return x.why === 'signed_out' ? ['reconnect', 'skip'] : ['retry', 'skip'];
    case 'draft-saved':
      return x.missing ? ['open-draft', 'skip'] : [];
    case 'scheduled':
      return ['open-draft', 'adopt'];
    default:
      return [];
  }
}

function buildActionLinks(copy: ReceiptCopy, actions: CopyAction[], deps: CopiesActions): HTMLElement {
  const wrap = document.createElement('span');
  wrap.className = 'receipt-copy-actions';
  for (const a of actions) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'moss-link';
    b.dataset.action = a;
    b.textContent = t(ACTION_LABEL[a]);
    b.addEventListener('click', () => {
      if (a === 'adopt') wrap.replaceWith(adoptForm(copy, deps, (form) => form.replaceWith(wrap)));
      else deps.onAction?.(copy.channel, a);
    });
    wrap.appendChild(b);
  }
  return wrap;
}

/**
 * It's there, opened: where the author pastes the copy's address, so moss
 * adopts the copy instead of posting a second one.
 */
function adoptForm(x: ReceiptCopy, deps: CopiesActions, back: (form: HTMLElement) => void): HTMLElement {
  const form = document.createElement('form');
  form.className = 'receipt-copy-adopt';
  const label = t('copies.adopt.label', { name: x.name });
  const input = createPillInput({ type: 'url', placeholder: 'https://…', ariaLabel: label });
  input.required = true;
  const save = document.createElement('button');
  save.type = 'submit';
  save.className = 'moss-link';
  save.textContent = t('copies.adopt.save');
  const cancel = document.createElement('button');
  cancel.type = 'button';
  cancel.className = 'moss-link--subtle';
  cancel.textContent = t('dialog.cancel');
  cancel.addEventListener('click', () => back(form));
  const why = document.createElement('span');
  why.className = 'receipt-copy-adopt-error';
  why.setAttribute('role', 'alert');
  form.append(input, save, cancel, why);
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const url = input.value.trim();
    void deps.onAdopt?.(x.channel, url).then((err) => {
      why.textContent = err ?? '';
    });
  });
  queueMicrotask(() => input.focus());
  return form;
}

const STATUS = {
  waiting: 'copies.state.waiting',
  'after-email': 'copies.state.after_email',
  'in-editor': 'copies.state.in_editor',
  'draft-saved': 'copies.state.draft_saved',
  scheduled: 'copies.state.scheduled',
  sending: 'copies.state.sending',
  posted: 'copies.state.posted',
  updated: 'copies.state.updated',
  kept: 'copies.state.kept',
  failed: 'copies.state.failed',
  uncertain: 'copies.state.uncertain',
  'not-confirmed': 'copies.state.not_confirmed',
  handoff: 'copies.state.handoff',
  held: 'copies.state.held',
  deleted: 'copies.state.deleted',
  'needs-site': 'copies.state.needs_site',
  skipped: 'publish_receipt.skipped_for_post',
} as const satisfies Record<CopyState, string>;

function copyDetail(x: ReceiptCopy, deps: CopiesActions): HTMLElement {
  const detail = document.createElement('span');
  detail.className = 'receipt-detail';
  const line1 = document.createElement('span');
  line1.className = 'receipt-detail-line1';
  const text = document.createElement('span');
  text.textContent = (x.state === 'failed' || x.state === 'held' || x.state === 'in-editor') && x.message ? x.message : t(x.state === 'draft-saved' && x.missing ? 'copies.state.draft_incomplete' : STATUS[x.state], { name: x.name });
  if (x.missing) text.textContent += ' · ' + t('copies.not_placed', { list: x.missing.join(', ') });
  if (x.unrecorded) text.textContent += ' · ' + t('copies.state.local_save_failed');
  line1.appendChild(text);
  const note = formNote(x);
  if (note && (x.state === 'posted' || x.state === 'sending' || WAITING.has(x.state))) {
    const n = document.createElement('span');
    n.className = 'receipt-copy-form';
    n.textContent = note;
    line1.appendChild(n);
  }
  detail.appendChild(line1);
  if (x.url && (x.state === 'posted' || x.state === 'updated' || x.state === 'kept')) {
    const link = document.createElement('button');
    link.type = 'button';
    link.className = 'moss-link';
    link.dataset.tooltip = x.url;
    link.textContent = `${new URL(x.url).host.replace(/^www\./, '')} ↗`;
    link.addEventListener('click', () => deps.openUrl(x.url!));
    line1.appendChild(link);
  }
  const actions = actionsFor(x);
  if (actions.length) detail.appendChild(buildActionLinks(x, actions, deps));
  return detail;
}

/**
 * The Copies line: a summary row, then one row per place on the receipt's own
 * grid. It opens itself when a place needs the author, so the failed line and
 * its fix are on screen without a click.
 */
export function buildCopiesRow(c: ReceiptCopies, deps: CopiesActions, open = copiesRowsOpen(c)): HTMLElement {
  const s = summary(c);
  const group = document.createElement('li');
  group.className = 'receipt-copies-group';
  group.dataset.row = 'copies';

  const line1 = document.createElement('span');
  line1.className = 'receipt-detail receipt-detail-line1';
  const text = document.createElement('span');
  text.className = 'receipt-copies-summary';
  text.textContent = s.text;
  line1.appendChild(text);
  const toggle = document.createElement('button');
  toggle.type = 'button';
  toggle.className = 'moss-link--subtle';
  toggle.setAttribute('aria-expanded', String(open));
  toggle.textContent = t(open ? 'copies.hide' : 'copies.details');
  line1.appendChild(toggle);
  const head = buildReceiptRow(s.state, t('copies.row_label'), line1);
  group.appendChild(head);

  const list = document.createElement('ul');
  list.className = 'receipt-copies';
  list.hidden = !open;
  for (const x of c.copies) list.appendChild(buildReceiptRow(copyMark(x.state), x.name, copyDetail(x, deps), `copy-${x.channel}`));
  group.appendChild(list);

  toggle.addEventListener('click', () => {
    list.hidden = !list.hidden;
    toggle.setAttribute('aria-expanded', String(!list.hidden));
    toggle.textContent = t(list.hidden ? 'copies.details' : 'copies.hide');
  });
  return group;
}

/** Up to three networks get a row each; four or more fold into one summary row. */
export const MAX_COPY_ROWS = 3;

export function buildCopiesRows(c: ReceiptCopies, deps: CopiesActions, open?: boolean): HTMLElement[] {
  if (c.kind !== 'new' || c.copies.length > MAX_COPY_ROWS) return [buildCopiesRow(c, deps, open)];
  return c.copies.map((x) => buildReceiptRow(copyMark(x.state), x.name, copyDetail(x, deps), `copy-${x.channel}`));
}

/** The engine's answer for one copy (bindings' `Sent`), narrowed to what a row reads. */
export interface CopySent {
  channel: string;
  outcome: Sent['outcome'];
  url?: string;
  text?: string;
  open_url?: string | null;
  /** What the network's editor did not take: picture addresses, and "title". */
  missing?: string[];
  scheduled?: boolean;
  cause?: string;
  reason?: string;
  /** About how many characters the network's draft lacks, with the cause `cut`. */
  cut?: number | null;
  /** An open page whose editor took none of the text. */
  refused?: { cause: string; reason: string; cut?: number | null } | null;
  /** A held copy's kind; `reason` is its detail, which the log keeps. */
  why?: HeldWhy;
  write_back?: string | null;
  /** An unconfirmed copy moss cannot look up: only the author can tell. */
  author_looks?: boolean;
}

/**
 * A page's source path as the engine names it: relative to the folder, with
 * `/`. Navigation reports it absolute, joined with the system's separator
 * (`C:\site\posts/a.md` on Windows).
 */
export function postInFolder(folder: string, source: string): string {
  const slash = (p: string) => p.replace(/\\/g, "/");
  const root = `${slash(folder).replace(/\/+$/, "")}/`;
  const path = slash(source);
  return path.startsWith(root) ? path.slice(root.length) : path;
}

/** A skipped place's draft, refusal or hold is nothing to act on; that it went out, or may have, still is. */
export function withoutSkipped<T extends CopiesAnswer>(sent: T, skipped: ReadonlySet<string>): T {
  const left = (s: Sent) => ['open', 'sending', 'refused', 'held'].includes(s.outcome) || (s.outcome === 'handed_off' && !s.scheduled);
  return (Array.isArray(sent) ? sent.filter((s) => !skipped.has(s.channel) || !left(s)) : sent) as T;
}

/**
 * One place's row from what its send did. A send names one post, so its answers
 * are told apart by channel, never by path: the engine may spell the path its own
 * way, or give the one from before a rename. The last answer wins; `null` is a
 * send that broke, which may have posted, and `unsent` one that could not run.
 * `noRecord` is what a channel with no answer reads as:
 * `waiting` while the send still runs, `needs-site` when its copy waits for the
 * site to be published, `held` when it was due and nothing says why it did not
 * go, otherwise `skipped`. `pressed`: the send was asked to post it again.
 */
export function copyFromSent(channel: string, name: string, sent: readonly CopySent[] | { unsent: HeldWhy } | null, noRecord: NoAnswer = 'skipped', pressed = false): ReceiptCopy {
  if (sent === null) return { channel, name, state: 'uncertain' };
  if ('unsent' in sent) {
    if (sent.unsent === 'not_published') return { channel, name, state: 'needs-site' };
    return { channel, name, state: 'held', why: sent.unsent, message: heldWords(sent.unsent, name), pressed };
  }
  const s = sent.filter((x) => x.channel === channel).at(-1);
  if (!s) return noRecord === 'held' ? { channel, name, state: 'held', message: t('copies.held.stopped'), pressed } : { channel, name, state: noRecord };
  const copy = copyState(s, name);
  if (copy.state === 'held') copy.pressed = pressed;
  if (s.write_back) copy.unrecorded = true;
  return { channel, name, ...copy };
}

/** What one copy's last answer means, for its row and its ring segment alike. */
export function copyState(s: CopySent, name: string): Omit<ReceiptCopy, 'channel' | 'name'> {
  // Whoever published the draft gave it a title; only its pictures may still be missing.
  const out = s.outcome === 'posted' || s.scheduled;
  const left = (s.missing ?? []).filter((what) => !(out && what === 'title'));
  const missing = left.length ? { missing: left.map(missingName) } : {};
  switch (s.outcome) {
    case 'sending':
      return { state: 'sending' };
    case 'open':
      // The editor is the author's now: only the network's own words about the post stay, and that its draft is cut short, since the author could publish it.
      return s.refused && (s.refused.cause === 'cut' || ((s.refused.cause === 'auth' || s.refused.cause === 'content') && s.refused.reason)) ? { state: 'in-editor', message: refusalWords(s.refused.cause, s.refused.reason, name, s.refused.cut) } : { state: 'in-editor' };
    case 'posted':
    case 'updated':
      return { state: s.outcome, url: s.url, ...missing };
    case 'unchanged':
      return { state: 'posted' };
    case 'already_posted':
      return { state: 'kept', url: s.url };
    case 'handed_off':
      if (s.scheduled) return { state: 'scheduled', url: s.open_url ?? undefined, ...missing };
      if (s.text) return { state: 'handoff', url: s.open_url ?? undefined, text: s.text };
      return { state: 'draft-saved', url: s.open_url ?? undefined, ...missing };
    case 'refused':
      return { state: 'failed', cause: s.cause === 'auth' || s.cause === 'content' ? s.cause : 'network', message: refusalWords(s.cause, s.reason ?? '', name, s.cut) };
    case 'unconfirmed':
      return { state: s.author_looks ? 'not-confirmed' : 'uncertain' };
    case 'held':
      return { state: 'held', why: s.why, message: heldWords(s.why, name) };
    case 'deleted':
      return { state: 'deleted' };
  }
}

/** A picture by its file name, or the title, as the person knows them. */
function missingName(what: string): string {
  if (what === 'title') return t('copies.missing.title');
  const last = what.split(/[?#]/)[0].split('/').filter(Boolean).pop() ?? what;
  try { return decodeURIComponent(last); } catch { return last; }
}

const REFUSED_WORDS = { network: 'copies.state.unreachable', rate: 'copies.state.rate', cut: 'copies.state.cut' } as const;

/**
 * Why nothing was posted. Auth and content refusals carry the network's own
 * words about the post; every other cause's reason is transport or plugin
 * detail, said plainly.
 */
export function refusalWords(cause: string | undefined, reason: string, name: string, cut?: number | null): string {
  if (cause === 'cut' && cut) return t('copies.state.cut_count', { name, count: String(cut) });
  return (cause === 'auth' || cause === 'content') && reason ? reason : t(REFUSED_WORDS[cause as keyof typeof REFUSED_WORDS] ?? 'copies.state.refused', { name });
}

const HELD_WORDS = {
  not_published: 'copies.held.not_published',
  over_limit: 'copies.held.over_limit',
  page_not_answering: 'copies.state.held',
  not_recorded: 'copies.held.not_recorded',
  other_account: 'copies.held.other_account',
  unnamed_account: 'copies.held.unnamed_account',
  stopped: 'copies.held.stopped',
  signed_out: 'copies.held.signed_out',
  not_named: 'copies.held.not_named',
  failed: 'copies.held.failed',
  busy: 'copies.held.busy',
  settings: 'copies.held.settings',
  newer_moss: 'copies.held.newer_moss',
  not_loaded: 'copies.held.not_loaded',
} as const satisfies Record<HeldWhy, string>;

function heldWords(why: HeldWhy | undefined, name: string): string {
  return t(HELD_WORDS[why ?? 'failed'], { name });
}

/** This post's places before or while they go, in the run's order. */
export function plannedCopies(places: Array<[channel: string, name: string]>, emailArmed: boolean, state?: CopyState, post?: string): ReceiptCopies {
  const s: CopyState = state ?? (emailArmed ? 'after-email' : 'waiting');
  return { kind: 'new', post, copies: places.map(([channel, name]) => ({ channel, name, state: s })) };
}

/** What a row's fix needs from the run sheet, handed in so this file reaches nothing back in it. */
export interface CopyFixContext {
  copies: ReceiptCopies;
  folder: string | null;
  /** The address the publish reported, which the copy links to. */
  siteUrl: string;
  openUrl(href: string): void;
  /** Make way for the surface the fix opens. */
  stepAside(): void;
  /** Repaint the run with the copies as they stand now; ignored once a newer run took over. */
  note(update: (copies: ReceiptCopies) => ReceiptCopies): void;
}

export function fixCopy(channel: string, action: CopyAction, ctx: CopyFixContext): void {
  const copy = ctx.copies.copies.find((x) => x.channel === channel);
  switch (action) {
    case 'open-draft':
      if (copy?.url) ctx.openUrl(copy.url);
      return;
    case 'copy-text':
      if (copy?.text) void navigator.clipboard.writeText(copy.text).catch(() => {});
      return;
    case 'edit-post':
      if (!ctx.copies.post) return;
      ctx.stepAside();
      eventBus.emit<OpenFileInEditorEvent>(Events.OPEN_FILE_IN_EDITOR, { path: ctx.copies.post });
      return;
    case 'reconnect':
      openChannelSettings(channel, ctx);
      return;
    case 'check':
      resend(channel, [], ctx, copy?.why === 'unnamed_account' ? () => askWhoIsSignedIn(channel) : undefined);
      return;
    // Naming the channel presses it: a refused copy is sent again and a draft moss
    // cannot find is filled anew. A held row repeats the request that did not
    // run, which without a press looks for the copy before it posts.
    case 'retry':
      resend(channel, copy?.state === 'held' && !copy.pressed ? [] : [channel], ctx);
      return;
    case 'post-anyway':
      resend(channel, [channel], ctx);
      return;
    case 'skip':
      if (ctx.folder && ctx.copies.post) void skip(channel, ctx.folder, ctx.copies.post, ctx);
      return;
  }
}

const ADOPT_BUSY_TRIES = 20;
const ADOPT_BUSY_WAIT_MS = 1500;

function adoptRefusalText(why: AdoptRefusal): string {
  if (typeof why === 'object') {
    return 'off-host' in why
      ? t('copies.adopt.wrong_host', { host: why['off-host'].expected })
      : t('copies.adopt.already_recorded', { url: why['already-posted'].url });
  }
  return t(why === 'busy' ? 'copies.adopt.busy' : 'copies.adopt.failed');
}

/**
 * The row's "It's there": record the copy at `url`, posting nothing. Waits out
 * a send in progress. Resolves to why it was not recorded, or null.
 */
export async function adoptCopy(channel: string, url: string, ctx: CopyFixContext): Promise<string | null> {
  if (!ctx.folder || !ctx.copies.post) return t('copies.adopt.failed');
  for (let tries = 0; ; tries++) {
    const res = await adoptCopyAt(ctx.folder, ctx.copies.post, channel, url);
    if (res.status === 'ok') {
      ctx.note((c) => ({ ...c, copies: c.copies.map((x) => (x.channel === channel ? { ...x, state: 'posted', url, unrecorded: Boolean(res.data.write_back) } : x)) }));
      window.mossPublicationManager?.refreshChannels();
      return null;
    }
    if (res.error !== 'busy' || tries >= ADOPT_BUSY_TRIES) return adoptRefusalText(res.error);
    await new Promise((resolve) => setTimeout(resolve, ADOPT_BUSY_WAIT_MS));
  }
}

/** Leave one channel out of this post: the same write as its button on the pill. */
async function skip(channel: string, folder: string, post: string, ctx: CopyFixContext): Promise<void> {
  const res = await setPostChannel(folder, post, channel, false);
  if (res.status !== 'ok') {
    showToast({ what: t('pubmgr.channel.save_failed'), severity: 'Blocking' });
    return;
  }
  ctx.note((c) => ({ ...c, copies: c.copies.map((x) => (x.channel === channel ? { ...x, state: 'skipped' } : x)) }));
  window.mossPublicationManager?.refreshChannels();
}

/** A channel's settings section is named by its plugin id, which is the channel. */
function openChannelSettings(channel: string, ctx: CopyFixContext): void {
  ctx.stepAside();
  eventBus.emit<OpenSettingsModalEvent>(Events.OPEN_SETTINGS_MODAL, { section: channel });
}

/**
 * Send this post's copy on one channel again, its row reading as sending from
 * the press on. With `signIn`, only after it; one that could not run sends
 * nothing and opens the channel's settings. An uncertain copy is looked up first, so
 * Check sends only when the network says it has none. A send that answers
 * nothing for the channel puts the row back.
 */
function resend(channel: string, retry: string[], ctx: CopyFixContext, signIn?: () => Promise<boolean>): void {
  const post = ctx.copies.post;
  if (!post || !ctx.folder) return;
  const told: Sent[] = [];
  const was = ctx.copies.copies.find((x) => x.channel === channel);
  const put = (row: (x: ReceiptCopy) => ReceiptCopy) => ctx.note((c) => ({ ...c, copies: c.copies.map((x) => (x.channel === channel ? row(x) : x)) }));
  const putBack = () => put((x) => (x.state === 'sending' ? was ?? x : x));
  const paint = (sent: CopiesAnswer) => {
    const unanswered = Array.isArray(sent) && !sent.some((s) => s.channel === channel);
    if (unanswered) putBack();
    else put((x) => copyFromSent(channel, x.name, sent, undefined, retry.includes(channel)));
  };
  put((x) => ({ channel, name: x.name, state: 'sending' }));
  const request = { only_source: post, only_channel: channel, retry };
  const { folder, siteUrl } = ctx;
  const send = async () => {
    if (signIn && !(await signIn())) {
      putBack();
      openChannelSettings(channel, ctx);
      return;
    }
    paint(await sendCopies(folder, siteUrl, true, request, (s) => {
      told.push(s);
      paint(told);
    }));
    window.mossPublicationManager?.refreshChannels();
  };
  void send();
}

/** What went wrong with the send itself, not the author's choice or a limit; a hold with no reason is one too. */
const HELD_FAILED: ReadonlySet<HeldWhy | undefined> = new Set([undefined, 'failed', 'not_recorded', 'settings', 'newer_moss', 'not_loaded', 'busy']);

/**
 * A channel's ring segment from its row: failed when the copy was refused,
 * could not be sent, or may or may not exist; green when it is out; skipped
 * otherwise (a draft waiting for the author, kept, deleted, or nothing due).
 */
export function channelOutcome({ state, why }: ReceiptCopy): "sent" | "failed" | "skipped" {
  if (state === 'failed' || state === 'uncertain' || state === 'not-confirmed' || (state === 'held' && HELD_FAILED.has(why))) return "failed";
  return state === 'posted' || state === 'updated' ? "sent" : "skipped";
}
