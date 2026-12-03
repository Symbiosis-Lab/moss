/**
 * What a catalog tile says — its name, why it will not run, and the strings
 * the install ring cycles through.
 *
 * Split out of `plugin-catalog.ts` because none of it touches the section's
 * state: every function here is a pure map from a row (plus, for the tooltip,
 * one live bit) to text. The section renders and drives; this decides wording.
 */


/**
 * The row a label is written from — structurally a subset of `AvailablePlugin`,
 * spelled out rather than imported so this module stays off the Tauri seam
 * (`interim-bindings-tauri-importers`). Wording needs no command, and a text
 * function that cannot reach the backend cannot start calling it.
 */
export type LabelRow = {
  id: string;
  // Optional because the generated type is: an older cached row deserialized
  // without it has no published name, and `rowName` falls back to the key.
  display_name?: string | null;
  installed?: boolean;
  // Three refusals reach a tile — the registry withdrew this version, the
  // installed copy needs a newer moss, or the user has not allowed a plugin
  // that came with the folder — and every wording decision treats them
  // identically: badge it, name it for assistive tech, outrank the ring's
  // caption. Only the click asks which one, because only one has a remedy
  // that is a click.
  refusal?: RefusalLike | null;
};
import type { RingLabels } from "@symbiosis-lab/moss-ui/ui/components/install-ring";
import { t, channelName, refusalTooltip, type RefusalLike } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { getStackDownload, stackDownloadLabel } from "../stack-download";

/**
 * The label for a catalog row.
 *
 * A plugin moss ships has a `channels.name.<id>` key and is called by it,
 * however localized the locale is — its `name` from Rust is English. A row
 * that carries a `display_name` is one Rust decided the key would misname:
 * a plugin moss does not ship, which can never have a key, or a folder's own
 * bytes under an id moss does ship. Deciding that here from `origin` as well
 * made the same rule exist twice, and the publish rail read the Rust one
 * while this read its own.
 */
export function rowName(channel: LabelRow): string {
  return channelName(channel.id, channel.display_name ?? null);
}

/**
 * The text beside the ring. The percent is VISIBLE, never hover-only
 * — but only where a percent is real: where the
 * backend reports no denominator the caption stays empty and the verb lives
 * in the tooltip. The ARC is identical either way; only the text declines to
 * invent a number.
 */
export function ringLabels(name: string, installing: boolean): RingLabels {
  return {
    busy: (pct) => pct === null
      ? (installing ? t('channels.adding', { name }) : t('channels.removing', { name }))
      : t('channels.downloading_tooltip', { name, percent: String(pct) }),
    // Never nothing. Where a percent is real it is the caption; where none
    // is, the caption is the VERB — otherwise an uninstall showed a turning
    // ring with no text at all, and install vs remove was distinguishable
    // only by hue, which is state-by-colour-alone.
    caption: (pct) => pct === null
      ? t(installing ? 'channels.adding_caption' : 'channels.removing_caption')
      : t('channels.installing_caption', { percent: String(pct) }),
    rest: installing ? t('channels.click_to_remove', { name }) : t('channels.click_to_add', { name }),
    failedCaption: t('channels.install_failed_caption'),
    failedTooltip: t('channels.download_failed_tooltip', { name }),
  };
}

/**
 * What one tile says about itself.
 *
 * `pending` rather than a reach back into the section's state: this is the
 * whole tooltip, and it is decidable from the row plus the one bit of live
 * state the row cannot carry.
 */
export function tooltipText(channel: LabelRow, pending: boolean): string {
  const name = rowName(channel);
  // Ahead of every other state: whatever this tile was about to say, the user
  // needs to know the plugin will not run. The reason is the registry's own
  // published English and is framed by a translated sentence rather than
  // translated itself; the remedy differs by kind, which is why the two
  // wordings stay separate keys.
  if (channel.refusal) {
    return refusalTooltip(channel.refusal, name);
  }
  const download = getStackDownload(channel.id);
  if (download) {
    return download.phase === 'downloading'
      ? stackDownloadLabel(channel.id, download)
      : t('channels.download_failed_tooltip', { name });
  }
  if (pending) {
    return channel.installed
      ? t('channels.removing', { name })
      : t('channels.adding', { name });
  }
  if (channel.installed) {
    // Not overridden when an update is offered: this string is the tile's
    // accessible name, and it says what pressing the tile does. The badge
    // points at the plugin's settings page; the page carries the offer.
    return t('channels.click_to_remove', { name });
  }
  return t('channels.click_to_add', { name });
}
