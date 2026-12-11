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
import { copyOf } from './channel-mark';

export type ChoicePage = { folder: string; source: string };

export function postPage(folder: string, source: string): ChoicePage {
  return { folder, source: postInFolder(folder, source) };
}

export async function readChoices(page: ChoicePage): Promise<ChannelChoice[]> {
  const res = await readPostChannels(page.folder, page.source);
  return (res.status === 'ok' && res.data) || [];
}

/** One page's channel buttons: the latest answer from its files, and the writes. */
export class ChannelChoices {
  private seq = 0;
  private saving?: Promise<unknown>;
  private choices = new Map<string, ChannelChoice>();
  private readFrom: string | null = null;

  constructor(private readonly deps: { page(): ChoicePage | null; paint(choices: ChannelChoice[]): void }) {}

  /** Whether the answer held is the page on screen's, not the one before it. */
  get settled(): boolean {
    return this.readFrom === (this.deps.page()?.source ?? null);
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

  note(choices: ChannelChoice[]): void {
    this.choices = new Map(choices.map((c) => [c.channel, c]));
  }

  /** Read the page's channels and paint them; a slower read is dropped. */
  async refresh(): Promise<void> {
    const seq = ++this.seq;
    const page = this.deps.page();
    const choices = page ? await readChoices(page) : [];
    if (seq === this.seq) this.paint(page, choices);
  }

  private paint(page: ChoicePage | null, choices: ChannelChoice[]): void {
    this.readFrom = page?.source ?? null;
    this.deps.paint(choices);
  }

  /** Turn the channel on or off: its choice is written to the page's file. */
  toggle(channel: string, on: boolean): Promise<void> {
    return this.write((p) => setPostChannel(p.folder, p.source, channel, on));
  }

  /** Make its copy go out a second time with the next publish, or take that back. */
  again(channel: string, again: boolean): Promise<void> {
    return this.write((p) => postAgain(p.folder, p.source, channel, again));
  }

  /** Ask for its copy to be deleted from its network, or keep one whose deletion still waits. */
  remove(channel: string, remove: boolean): Promise<void> {
    return this.write((p) => removeCopy(p.folder, p.source, channel, remove));
  }

  private async write(send: (page: ChoicePage) => ReturnType<typeof setPostChannel>): Promise<void> {
    const page = this.deps.page();
    if (!page) return;
    const seq = ++this.seq;
    // Preserve click order on disk as well as on screen. Capture the page
    // before waiting so a later navigation cannot redirect a queued write.
    const previous = this.saving;
    const saving = previous ? previous.then(() => send(page), () => send(page)) : send(page);
    this.saving = saving;
    try {
      const res = await saving;
      if (res.status !== 'ok') throw new Error(res.error);
      if (seq === this.seq) this.paint(page, res.data);
    } catch (e) {
      if (seq !== this.seq) return;
      warn(`[ChannelChoices] not written: ${e}`);
      showToast({ what: t('pubmgr.channel.save_failed'), severity: 'Blocking' });
      void this.refresh();
    } finally {
      if (this.saving === saving) this.saving = undefined;
    }
  }
}
