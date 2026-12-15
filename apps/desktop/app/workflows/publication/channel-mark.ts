/**
 * Which mark a network's button wears for the post on screen, and what a click
 * on a gray or amber one is asked.
 */

import type { Cause, ChannelChoice } from '../../platform/copies';

type ResumeDraft = NonNullable<ChannelChoice['resume_draft']>;

/** One press on one channel in one visit of a page; a later press, or leaving the page, ends it. */
export type Token = { readonly visit: number; readonly channel: string; readonly n: number };
import { refusalWords } from '../deploy/receipt-copies';
import { formatDate, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { ChannelLampState } from './channel-badge';

export type ChannelAsk =
  | { about: 'signed-out'; failed: boolean }
  | { about: 'failed'; cause: Cause | null; reason: string | null }
  | { about: 'out'; url: string | null; since: string | null; scheduled: boolean }
  | { about: 'site'; url: string | null; since: string | null }
  | { about: 'site-failed'; unreachable: boolean }
  | { about: 'mail'; since: string | null }
  | { about: 'mail-failed' };

/** `ask`: a click asks this; without it a click turns the channel on or off. `second`: a click takes the second post back. */
export interface ChannelMark {
  lamp: ChannelLampState;
  ask?: ChannelAsk;
  second?: boolean;
}

/**
 * A press still being answered. `checking`: an enable reads the account first,
 * unlit. `saving`: the press's write is in flight, showing what it writes: on
 * (an unread copy set to go again, sending nothing yet) or off.
 * `selected`: the enable finished, with the draft it chose if any.
 */
export type Intent =
  | { kind: 'idle' }
  | { kind: 'checking'; t: Token }
  | { kind: 'saving'; t: Token; on: boolean }
  | { kind: 'selected'; t: Token; draft: ResumeDraft | null };

/** What a send is asked to do with a channel's copy. */
export type Target = { kind: 'due' } | { kind: 'resume'; draft: ResumeDraft } | { kind: 'retry' };

/** `turn-on` writes the choice; `enable` checks the account, then writes it. */
export type Click = 'turn-on' | 'enable' | 'off' | 'take-back' | { ask: ChannelAsk };

/** `target`: present exactly when the next publish sends this channel's copy. */
export interface Decision {
  pressed: boolean;
  mark: ChannelMark;
  click: Click;
  target?: Extract<Target, { kind: 'due' | 'resume' }>;
}

export interface DecisionFacts {
  choice?: ChannelChoice;
  edited: boolean | null;
  account?: 'in' | 'out';
  intent: Intent;
  /** The draft the running send took from the person's choice. */
  taken?: ResumeDraft;
  /** A sign-in can be asked for and the copy opens the network's editor: an enable checks the account before it writes. */
  editor: boolean;
}

/** moss cannot tell whether the copy went out or which draft it is: turning it on sends it again, the user's call. */
function unsure(choice: ChannelChoice): boolean {
  return choice.rest.at === 'needs' && !choice.rest.failed && !choice.resume_draft;
}

export function sameDraft(a: ResumeDraft | null | undefined, b: ResumeDraft | null | undefined): boolean {
  return a?.uid === b?.uid && a?.channel === b?.channel && a?.account === b?.account && a?.id === b?.id;
}

/** One channel's button for the post on screen: pressed, its mark, what a click does, what a publish sends. */
export function channelDecision(f: DecisionFacts): Decision {
  const { choice, intent } = f;
  if (!choice || choice.origin === 'unavailable') {
    const on = !!choice?.on;
    return { pressed: on, mark: { lamp: 'off' }, click: on ? 'off' : 'turn-on' };
  }
  const going = (d: Omit<Decision, 'target'>, target: Decision['target'] = { kind: 'due' }): Decision =>
    d.pressed && d.mark.lamp === 'pending' ? { ...d, target } : d;
  const signedOut = f.account === undefined ? undefined : f.account === 'out';
  switch (intent.kind) {
    case 'checking': return { pressed: true, mark: { lamp: 'off' }, click: 'off' };
    case 'saving': return intent.on ? { pressed: true, mark: { lamp: 'pending' }, click: 'off' }
      : { pressed: false, mark: { lamp: 'off' }, click: choice.resume_draft || unsure(choice) || f.editor ? 'enable' : 'turn-on' };
    case 'selected': {
      const mark = choice.resume_draft ? { lamp: 'pending' as const } : restingMark(choice, f.edited, signedOut);
      return going({ pressed: true, mark, click: 'off' }, intent.draft ? { kind: 'resume', draft: intent.draft } : { kind: 'due' });
    }
  }
  if (choice.resume_draft && sameDraft(choice.resume_draft, f.taken)) return { pressed: false, mark: { lamp: 'pending' }, click: 'off' };
  const fresh = choice.rest.at === 'goes' && !choice.rest.second && !choice.on;
  if (choice.resume_draft || unsure(choice) || (f.editor && fresh)) return { pressed: false, mark: { lamp: 'off' }, click: 'enable' };
  const mark = restingMark(choice, f.edited, signedOut);
  // Only a channel that is on wears a signed-out mark that did not fail, so its click is a turn-off, which never asks.
  const click: Click = mark.second ? 'take-back'
    : mark.ask && !(mark.ask.about === 'signed-out' && !mark.ask.failed) ? { ask: mark.ask }
    : choice.on ? 'off' : 'turn-on';
  return going({ pressed: choice.on, mark, click });
}

/**
 * `edited`: whether the page changed since its last publish, null while moss
 * doesn't know; then a copy an edit would update stays green, never a false
 * check. `signedOut`: what the channel's account said, undefined until asked.
 */
function restingMark(choice: ChannelChoice, edited: boolean | null, signedOut?: boolean): ChannelMark {
  const { on, origin, rest, edit_goes } = choice;
  if (origin === 'unavailable') return { lamp: 'off' };
  const goes = (second = false): ChannelMark =>
    signedOut ? { lamp: 'attention', ask: { about: 'signed-out', failed: false } } : { lamp: 'pending', second };
  // Turned on while its copy waits to be deleted, a fresh copy follows the deletion.
  if (rest.at === 'removing') return on ? goes() : { lamp: 'waiting' };
  if (rest.at === 'out') {
    if (!edit_goes || edited === false) {
      const { url, since, scheduled } = rest;
      return { lamp: 'current', ask: { about: 'out', url, since, scheduled } };
    }
    return on ? goes() : { lamp: 'current' };
  }
  if (!on) return { lamp: 'off' };
  if (rest.at === 'goes') return goes(rest.second);
  if (edit_goes && edited) return goes();
  return { lamp: 'attention', ask: needs(rest, signedOut) };
}

/** A copy whose state is unread never reaches here: it shows off, and turning it on sends it again. */
function needs(rest: Extract<ChannelChoice['rest'], { at: 'needs' }>, signedOut?: boolean): ChannelAsk {
  return signedOut ?? rest.cause === 'auth'
    ? { about: 'signed-out', failed: true }
    : { about: 'failed', cause: rest.cause, reason: rest.reason };
}

/** The copy a mark's menu opens or removes: one moss posted, or one waiting to be deleted. */
export function copyOf(choice: ChannelChoice): { url: string | null; removing: boolean } | null {
  const { rest } = choice;
  if (rest.at === 'removing') return { url: rest.url || null, removing: true };
  return rest.at === 'out' && rest.since && !rest.scheduled ? { url: rest.url, removing: false } : null;
}

export type ChannelAct = 'cancel' | 'leave-out' | 'sign-in' | 'try-again' | 'again' | { open: string };

export interface ChannelQuestion {
  title: string;
  body?: string;
  /** The last one is the default. */
  choices: Array<[label: string, act: ChannelAct]>;
}

const day = (iso: string | null, key: 'pubmgr.ask.posted_on' | 'pubmgr.ask.published_on' | 'pubmgr.ask.sent_on'): string | undefined => {
  const date = iso ? new Date(iso) : null;
  return date && !Number.isNaN(date.getTime()) ? t(key, { date: formatDate(date, { day: 'numeric', month: 'short' }) }) : undefined;
};

export function channelQuestion(ask: ChannelAsk, name: string): ChannelQuestion {
  const cancel: [string, ChannelAct] = [t('dialog.cancel'), 'cancel'];
  const leaveOut: [string, ChannelAct] = [t('pubmgr.ask.leave_out'), 'leave-out'];
  const retry: [string, ChannelAct] = [t('copies.action.retry'), 'try-again'];
  const again: [string, ChannelAct] = [t('pubmgr.ask.post_again'), 'again'];
  const open = (url: string | null, label: string): Array<[string, ChannelAct]> => (url ? [[label, { open: url }]] : []);
  switch (ask.about) {
    case 'signed-out':
      return { title: t('copies.held.signed_out', { name }), choices: [leaveOut, [t('pubmgr.ask.sign_in'), 'sign-in']] };
    case 'failed':
      return { title: t('pubmgr.ask.not_posted', { name }), body: refusalWords(ask.cause ?? 'unknown', ask.reason ?? '', name), choices: [leaveOut, retry] };
    case 'out': {
      const title = ask.scheduled ? t('copies.state.scheduled', { name }) : t('pubmgr.ask.already_on', { name });
      // An address the page gives but moss never posted has no copy on record to post again.
      const second = ask.since ? [again] : [];
      return { title, body: ask.scheduled ? undefined : day(ask.since, 'pubmgr.ask.posted_on'), choices: [cancel, ...second, ...open(ask.url, t('pubmgr.ask.open_post'))] };
    }
    case 'site':
      return { title: t('pubmgr.ask.already_published'), body: day(ask.since, 'pubmgr.ask.published_on'), choices: [cancel, [t('pubmgr.ask.publish_again'), 'again'], ...open(ask.url, t('pubmgr.ask.open_site'))] };
    case 'site-failed':
      return { title: t(ask.unreachable ? 'pubmgr.ask.not_answering' : 'pubmgr.ask.not_published'), choices: [leaveOut, retry] };
    case 'mail':
      return { title: t('pubmgr.ask.already_sent'), body: day(ask.since, 'pubmgr.ask.sent_on'), choices: [[t('pubmgr.ask.close'), 'cancel']] };
    case 'mail-failed':
      return { title: t('pubmgr.ask.not_sent'), choices: [leaveOut, retry] };
  }
}
