/**
 * channelBadge — the single source of truth for the control-panel's channel
 * lamp language.
 *
 * Every channel in the rail — website, syndication targets, AND email — maps
 * its state to a ChannelIcon badge through THIS function, so the same logical
 * state always renders the same glyph.
 *
 * ## The four states
 *
 *   no badge          the channel is not selected
 *   hollow green ring the channel is selected and something is waiting to publish
 *   solid green dot   the channel is selected and everything is up to date
 *   solid amber dot   the last attempt failed — this needs attention
 *
 * That is the whole vocabulary, deliberately: in-flight progress belongs to
 * the ship ring around the publish button, and a chip that flickers through
 * glyphs during a publish is noise. What the chip answers, at rest, is one
 * question — *would publishing here do anything?*
 *
 * ## Selection is the outermost gate
 *
 * `off` is not one option among four; it wins over everything. A chip the user
 * has switched off shows no badge no matter what the channel's history is.
 * Callers must resolve selection BEFORE consulting any transient override —
 * see `applyButtonState` in publication-manager.ts — or a "published" dot
 * shows on a channel the user just unchecked.
 *
 * `channel-icon.ts` owns how each badge *looks*; this module owns what each
 * channel *state* means. Keeping them apart lets the component stay
 * domain-agnostic while the mapping stays consistent across channels.
 */

import type { ChannelIconBadge } from "@symbiosis-lab/moss-ui/ui/components/channel-icon";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

/**
 * The normalized lamp state of a single channel in the rail.
 *
 *  - `off`       — not selected → no badge. Outranks every other state.
 *  - `pending`   — selected, and there is something to publish → hollow ring.
 *                  Also the honest answer whenever we do not yet know: an
 *                  unclassified change set renders as the ring, never as a
 *                  false "all clear".
 *  - `current`   — selected, and nothing is waiting → filled green dot.
 *  - `attention` — the last publish to this channel failed → filled amber dot.
 *                  Survives navigation; cleared by the next publish attempt.
 */
export type ChannelLampState = "off" | "pending" | "current" | "attention";

export function channelBadge(state: ChannelLampState): ChannelIconBadge | undefined {
  switch (state) {
    case "off":
      return undefined;
    case "pending":
      return { kind: "circle" };
    case "current":
      return { kind: "dot" };
    case "attention":
      // The same disc as `current`, repainted — so a channel that fails morphs
      // green → amber in place rather than swapping in a foreign glyph.
      return { kind: "dot", tone: "attention" };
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
 * words, and what a click does. Every state is named, because a hollow ring
 * or a 14px disc is not self-explanatory to a first-time user. A record of
 * what happened (`current`, `attention`) outranks why the channel is chosen.
 */
export function lampTooltip(channelName: string, lamp: ChannelLampState, origin?: ChannelOrigin | null): string {
  const said = origin && (lamp === "off" || lamp === "pending") ? ORIGIN_KEYS[origin] : null;
  const state = t(said?.state ?? LAMP_STATE_KEY[lamp]);
  const hint = said ? said.hint : LAMP_HINT_KEY[lamp];
  return hint ? t("pubmgr.lamp.tooltip", { name: channelName, state, hint: t(hint) }) : t("pubmgr.lamp.tooltip_short", { name: channelName, state });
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
} as const satisfies Record<ChannelLampState, string>;

const LAMP_HINT_KEY = {
  off: "pubmgr.lamp.hint_include",
  pending: "pubmgr.lamp.hint_leave_out",
  current: "pubmgr.lamp.hint_leave_out",
  attention: "pubmgr.lamp.hint_retry",
} as const satisfies Record<ChannelLampState, string>;
