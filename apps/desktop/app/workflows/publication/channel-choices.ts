/**
 * What a channel button reads and writes: a post's `syndicate:`. The rules
 * are in the engine; this only carries a page across the seam.
 */

import { postAgain, readPostChannels, removeCopy, setPostChannel, type ChannelChoice } from '../../platform/copies';
import { postInFolder } from '../deploy/receipt-copies';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { warn } from '@symbiosis-lab/moss-ui/ui/log';
import type { ChannelOrigin } from './channel-badge';
import { copyOf, type Intent, type Token } from './channel-mark';

export type ChoicePage = { folder: string; source: string };
/** What the channel's account said; `asked` is false once it may have changed. */
type Account = { readonly out?: boolean; readonly asked: boolean };
export type ChoiceWrite =
  | { kind: 'rejected' }
  | { kind: 'committed'; page: ChoicePage }
  | { kind: 'unknown'; page: ChoicePage };

export function postPage(folder: string, source: string): ChoicePage {
  return { folder, source: postInFolder(folder, source) };
}

function samePage(a: ChoicePage | null, b: ChoicePage | null): boolean {
  return a?.folder === b?.folder && a?.source === b?.source;
}

/** One page's channel buttons: the latest answer from its files, and the writes. */
export class ChannelChoices {
  private seq = 0;
  private saving?: Promise<unknown>;
  private choices = new Map<string, ChannelChoice>();
  private readFrom: ChoicePage | null = null;
  private visitN = 0;
  private presses = new Map<string, { n: number; intent: Intent }>();
  private accounts = new Map<string, Account>();

  constructor(private readonly deps: { page(): ChoicePage | null; paint(choices: ChannelChoice[]): void }) {}

  /** Whether the answer held is the page on screen's, not the one before it. */
  get settled(): boolean {
    return !!this.readFrom && samePage(this.readFrom, this.deps.page());
  }

  get writing(): boolean {
    return !!this.saving;
  }

  of(channel: string): ChannelChoice | undefined {
    return this.choices.get(channel);
  }

  /** Whether any channel holds a copy of this page, posted or waiting to be deleted. */
  hasCopy(): boolean {
    return [...this.choices.values()].some((c) => copyOf(c));
  }

  /** The channels whose copy waits to be deleted. */
  removing(): string[] {
    return [...this.choices.values()].filter((c) => c.rest.at === 'removing').map((c) => c.channel);
  }

  originOf(channel: string): ChannelOrigin | undefined {
    const origin = this.choices.get(channel)?.origin;
    return origin === 'folder' || origin === 'post' || origin === 'left-out' || origin === 'live-before' ? origin : undefined;
  }

  /** Why the channel cannot take this page, as the engine says it; undefined when it can. */
  reasonOf(channel: string): string | undefined {
    const choice = this.choices.get(channel);
    return choice?.origin === 'unavailable' ? (choice.reason ?? '') : undefined;
  }

  /** A page opened, or opened again: every answer, press and account read in flight ends here. */
  reset(): void {
    this.seq++;
    this.visitN++;
    this.readFrom = null;
    this.choices.clear();
    this.presses.clear();
    this.accounts.clear();
  }

  get visit(): number {
    return this.visitN;
  }

  /** A press on the channel: it ends the one before it, whose effects check `owns` after every await. */
  begin(channel: string, intent: Intent = { kind: 'idle' }): Token {
    const n = (this.presses.get(channel)?.n ?? 0) + 1;
    this.presses.set(channel, { n, intent });
    return { visit: this.visitN, channel, n };
  }

  owns(t: Token): boolean {
    return t.visit === this.visitN && this.presses.get(t.channel)?.n === t.n;
  }

  /** Move a press on; false when a later press or another visit owns the channel. */
  hold(t: Token, intent: Intent): boolean {
    if (!this.owns(t)) return false;
    this.presses.set(t.channel, { n: t.n, intent });
    return true;
  }

  intentOf(channel: string): Intent {
    return this.presses.get(channel)?.intent ?? { kind: 'idle' };
  }

  /** Whether the channel's account is signed in, as last answered this visit. */
  accountOf(channel: string): 'in' | 'out' | undefined {
    const out = this.accounts.get(channel)?.out;
    return out === undefined ? undefined : out ? 'out' : 'in';
  }

  /** Ask the account once a visit, and again after `forgetAccounts`; a late answer is dropped. */
  async readAccount(channel: string, read: () => Promise<boolean | null>): Promise<boolean> {
    const was = this.accounts.get(channel);
    if (was?.asked) return false;
    const asking: Account = { out: was?.out, asked: true };
    this.accounts.set(channel, asking);
    const out = await read();
    if (this.accounts.get(channel) !== asking || out === null || out === was?.out) return false;
    this.accounts.set(channel, { out, asked: true });
    return true;
  }

  /** What a sign-in just showed; the read it replaces is dropped. */
  setAccount(channel: string, out: boolean): void {
    this.accounts.set(channel, { out, asked: true });
  }

  /** An account may have changed: ask again, keeping the last answer on screen until then. */
  forgetAccounts(): void {
    for (const [channel, { out }] of this.accounts) this.accounts.set(channel, { out, asked: false });
  }

  /** Read the page's channels and paint them; a slower read is dropped. */
  async refresh(): Promise<'ready' | 'unresolved' | 'failed' | 'superseded'> {
    // A read cannot supersede a write with the file from before it.
    const before = this.seq;
    if (this.saving) await this.saving;
    if (before !== this.seq) return 'superseded';
    const seq = ++this.seq;
    const page = this.deps.page();
    const res = page && await readPostChannels(page.folder, page.source).catch(() => null);
    if (seq !== this.seq || !samePage(page, this.deps.page())) return 'superseded';
    const rows = res?.status === 'ok' ? res.data : null;
    this.paint(rows ? page : null, rows ?? []);
    if (rows) return 'ready';
    return !page || res?.status === 'ok' ? 'unresolved' : 'failed';
  }

  private paint(page: ChoicePage | null, choices: ChannelChoice[]): void {
    this.readFrom = page;
    this.choices = new Map(choices.map((c) => [c.channel, c]));
    this.deps.paint(choices);
  }

  /** Turn the channel on or off: its choice is written to the page's file. */
  toggle(channel: string, on: boolean): Promise<ChoiceWrite> {
    return this.write((p) => setPostChannel(p.folder, p.source, channel, on));
  }

  /** Turn the channel on and make its copy go out a second time with the next publish, or take that back. */
  again(channel: string, again: boolean): Promise<ChoiceWrite> {
    return this.write((p) => postAgain(p.folder, p.source, channel, again));
  }

  /** Ask for its copy to be deleted from its network, or keep one whose deletion still waits. */
  remove(channel: string, remove: boolean): Promise<ChoiceWrite> {
    return this.write((p) => removeCopy(p.folder, p.source, channel, remove));
  }

  private async write(send: (page: ChoicePage) => ReturnType<typeof setPostChannel>): Promise<ChoiceWrite> {
    const page = this.deps.page();
    if (!page) return { kind: 'rejected' };
    const seq = ++this.seq;
    // Preserve click order on disk as well as on screen. Capture the page
    // before waiting so a later navigation cannot redirect a queued write.
    const previous = this.saving;
    const saving = (previous ? previous.then(() => send(page)) : send(page))
      .catch((error) => ({ status: 'error' as const, error }));
    this.saving = saving;
    const res = await saving;
    if (this.saving === saving) this.saving = undefined;

    // A stale reply still invalidates its page, even if the author has left.
    if (samePage(page, this.readFrom)) this.readFrom = null;
    const current = samePage(page, this.deps.page());
    if (res.status === 'ok') {
      if (current && seq === this.seq) this.paint(page, res.data);
      return { kind: 'committed', page };
    }

    // The engine can fail on readback after saving. Neither an error string
    // nor a lost reply proves it is safe to repeat the operation.
    warn(`[ChannelChoices] write unconfirmed: ${res.error}`);
    if (current) {
      showToast({ what: t('pubmgr.channel.save_failed'), severity: 'Blocking' }, { id: 'channel-save-failed' });
      if (seq === this.seq) {
        this.paint(null, []);
        void this.refresh();
      }
    }
    return { kind: 'unknown', page };
  }
}
