/**
 * Which mark a network's button wears for the post on screen, and what a click
 * on a gray or amber one is asked.
 */

import type { Cause, ChannelChoice } from '../../platform/copies';
import { refusalWords } from '../deploy/receipt-copies';
import { formatDate, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { ChannelLampState } from './channel-badge';

export type ChannelAsk =
  | { about: 'signed-out'; failed: boolean }
  | { about: 'failed'; cause: Cause | null; reason: string | null }
  | { about: 'draft'; url: string }
  | { about: 'unsure' }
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
 * `edited`: whether the page changed since its last publish, null while moss
 * doesn't know; then a copy an edit would update stays green, never a false
 * check. `signedOut`: what the channel's account said, undefined until asked.
 */
export function channelMark(choice: ChannelChoice, edited: boolean | null, signedOut?: boolean): ChannelMark {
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

function needs(rest: Extract<ChannelChoice['rest'], { at: 'needs' }>, signedOut?: boolean): ChannelAsk {
  if (rest.failed) {
    return signedOut ?? rest.cause === 'auth'
      ? { about: 'signed-out', failed: true }
      : { about: 'failed', cause: rest.cause, reason: rest.reason };
  }
  return rest.url ? { about: 'draft', url: rest.url } : { about: 'unsure' };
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
    case 'draft':
      return { title: t('pubmgr.ask.draft_not_updated', { name }), body: t('pubmgr.ask.draft_unread'), choices: [leaveOut, ...open(ask.url, t('copies.action.open_draft'))] };
    case 'unsure':
      return { title: t('pubmgr.ask.may_be_on', { name }), choices: [leaveOut, again] };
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
