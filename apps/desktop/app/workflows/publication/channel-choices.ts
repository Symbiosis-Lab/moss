/**
 * What a channel button reads and writes: a post's `syndicate:`. The rules
 * are in the engine; this only carries a page across the seam.
 */

import { readPostChannels, setPostChannel, type ChannelChoice } from '../../platform/copies';
import { postInFolder } from '../deploy/receipt-copies';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { warn } from '@symbiosis-lab/moss-ui/ui/log';
import type { ChannelOrigin } from './channel-badge';

export type ChoicePage = { folder: string; source: string };

export function postPage(folder: string, source: string): ChoicePage {
  return { folder, source: postInFolder(folder, source) };
}

export async function readChoices(page: ChoicePage): Promise<ChannelChoice[]> {
  const res = await readPostChannels(page.folder, page.source);
  return (res.status === 'ok' && res.data) || [];
}

/** Set one channel on the post. Resolves to its choices after the write, or throws why not. */
export async function writeChoice(page: ChoicePage, channel: string, on: boolean): Promise<ChannelChoice[]> {
  const res = await setPostChannel(page.folder, page.source, channel, on);
  if (res.status === 'ok') return res.data;
  throw new Error(res.error);
}

/** One page's channel buttons: the latest answer from its files, and the writes. */
export class ChannelChoices {
  private seq = 0;
  private origins = new Map<string, ChannelOrigin>();
  private copied = new Set<string>();
  private unavailable = new Map<string, string>();

  constructor(private readonly deps: { page(): ChoicePage | null; paint(choices: ChannelChoice[]): void }) {}

  originOf(channel: string): ChannelOrigin | undefined {
    return this.origins.get(channel);
  }

  isCopied(channel: string): boolean {
    return this.copied.has(channel);
  }

  /** Why the channel cannot take this page, as the engine says it; undefined when it can. */
  reasonOf(channel: string): string | undefined {
    return this.unavailable.get(channel);
  }

  note(choices: ChannelChoice[]): void {
    this.origins.clear();
    this.copied.clear();
    this.unavailable.clear();
    for (const { channel, origin, reason } of choices) {
      if (origin === 'copied') this.copied.add(channel);
      else if (origin === 'unavailable') this.unavailable.set(channel, reason ?? '');
      else if (origin !== 'not-included' && origin !== 'unknown') this.origins.set(channel, origin);
    }
  }

  /** Read the page's channels and paint them; a slower read is dropped. */
  async refresh(): Promise<void> {
    const seq = ++this.seq;
    const page = this.deps.page();
    const choices = page ? await readChoices(page) : [];
    if (seq === this.seq) this.deps.paint(choices);
  }

  /** A channel button's click: write the choice to the page's file. */
  async toggle(channel: string, on: boolean): Promise<void> {
    const page = this.deps.page();
    if (!page) return;
    const seq = ++this.seq;
    try {
      const choices = await writeChoice(page, channel, on);
      if (seq === this.seq) this.deps.paint(choices);
    } catch (e) {
      warn(`[ChannelChoices] not written: ${e}`);
      showToast({ what: t('pubmgr.channel.save_failed'), severity: 'Blocking' });
      void this.refresh();
    }
  }
}
