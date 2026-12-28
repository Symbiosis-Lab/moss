/**
 * channelBadge — the single source of truth for the control-panel's channel
 * lamp language.
 *
 * Every channel in the rail — website, syndication targets, AND email — maps
 * its state to a ChannelIcon badge through THIS function, so the same logical
 * state always renders the same glyph.
 *
 * ## The five states
 *
 *   no badge             the channel is off
 *   solid green dot      the next publish sends there
 *   check, gray logo     it is already out, with nothing new to send
 *   amber dot with "!"   it waits for the author, and no publish sends it
 *   amber ring           its copy waits to be deleted, once moss is online
 *
 * That is the whole vocabulary, deliberately: in-flight progress belongs to
 * the ship ring around the publish button, and a chip that flickers through
 * glyphs during a publish is noise. What the chip answers, at rest, is one
 * question: *would publishing here do anything?*
 *
 * `channel-icon.ts` owns how each badge *looks*; this module owns what each
 * channel *state* means. Keeping them apart lets the component stay
 * domain-agnostic while the mapping stays consistent across channels.
 */

import type { ChannelIconBadge } from "@symbiosis-lab/moss-ui/ui/components/channel-icon";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

/**
 * `pending` is also the honest answer while moss doesn't know whether something
 * waits: never a false check. `current` holds whether the channel is on or off.
 */
export type ChannelLampState = "off" | "pending" | "current" | "attention" | "waiting";

export function channelBadge(state: ChannelLampState): ChannelIconBadge | undefined {
  switch (state) {
    case "off":
      return undefined;
    case "pending":
      return { kind: "dot" };
    case "current":
      return { kind: "check" };
    case "attention":
      return { kind: "bang" };
    case "waiting":
      return { kind: "circle", tone: "attention" };
  }
}

/**
 * Why a channel is on or off here, where something other than a plain "not
 * chosen" decided it: the folder's list, the post's own list, or a post live
 * before its folder named the channel.
 */
export type ChannelOrigin = "folder" | "post" | "left-out" | "live-before";

/**
 * The chip's hover and screen-reader text: the channel's name, its state in
 * words, and what a click does. Every state is named, because a 14px disc is
 * not self-explanatory to a first-time user. A record of
 * what happened (`current`, `attention`) outranks why the channel is chosen.
 */
export function lampTooltip(channelName: string, lamp: ChannelLampState, origin?: ChannelOrigin | null): string {
  const said = origin && (lamp === "off" || lamp === "pending") ? ORIGIN_KEYS[origin] : null;
  const state = t(said?.state ?? LAMP_STATE_KEY[lamp]);
  const hint = said ? said.hint : LAMP_HINT_KEY[lamp];
  return hint ? t("pubmgr.lamp.tooltip", { name: channelName, state, hint: t(hint) }) : t("pubmgr.lamp.tooltip_short", { name: channelName, state });
}

/** A copy that failed says why, as the summary does, and asks nothing: a click only makes it ready. */
export function failedTooltip(channelName: string, words: string): string {
  return words.includes(channelName) ? words : t("pubmgr.lamp.tooltip_short", { name: channelName, state: words });
}

const ORIGIN_KEYS = {
  folder: { state: "pubmgr.lamp.from_folder", hint: "pubmgr.lamp.hint_skip" },
  post: { state: "pubmgr.lamp.set_on_post", hint: "pubmgr.lamp.hint_remove" },
  "left-out": { state: "pubmgr.lamp.left_out", hint: null },
  "live-before": { state: "pubmgr.lamp.live_before", hint: "pubmgr.lamp.hint_send" },
} as const satisfies Record<ChannelOrigin, { state: string; hint: string | null }>;

const LAMP_STATE_KEY = {
  off: "pubmgr.lamp.off",
  pending: "pubmgr.lamp.pending",
  current: "pubmgr.lamp.current",
  attention: "pubmgr.lamp.attention",
  waiting: "pubmgr.lamp.waiting",
} as const satisfies Record<ChannelLampState, string>;

const LAMP_HINT_KEY = {
  off: "pubmgr.lamp.hint_include",
  pending: "pubmgr.lamp.hint_leave_out",
  current: null,
  attention: null,
  waiting: null,
} as const satisfies Record<ChannelLampState, string | null>;
