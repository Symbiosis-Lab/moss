/**
 * Harness for the channel-lamp render gate.
 *
 * Every lamp on screen is drawn by the SHIPPED modules: `channelBadge()` maps
 * the state to a badge and `createChannelIcon()` renders it, exactly as the
 * publish rail does. Nothing here writes a `channel-icon-badge--*` class by
 * hand — hand-written markup would assert the harness against itself.
 *
 * Four panels, one per lamp state, a fifth with a fill-only logo, and a sixth
 * that starts on `pending` and exposes a morph hook. The morph matters because ring and dot are ONE element
 * posed two ways: a state change that swaps the node instead of re-posing it
 * still looks right in a screenshot and is wrong in motion, and it is the only
 * thing that can strand a stale tone class on a recovered channel.
 */

import { channelBadge, type ChannelLampState } from '../../../../app/workflows/publication/channel-badge';
import {
  createChannelIcon,
  updateChannelIconBadge,
} from '@symbiosis-lab/moss-ui/ui/components/channel-icon';

const GLOBE = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a15 15 0 0 1 0 18a15 15 0 0 1 0-18"/></svg>`;

/** A logo that is all fill: no stroke of its own, as most channels' marks are. */
const LOGO = `<svg viewBox="0 0 24 24" fill="#0085FF"><path d="M4 4h16v16H4z"/></svg>`;

// The rail's own container: its buttons set the ink the icons inherit.
const rail = document.createElement('div');
rail.className = 'moss-control-panel moss-glass-surface';
document.body.appendChild(rail);

const STATES: ChannelLampState[] = ['off', 'pending', 'current', 'attention'];

function mountChip(state: ChannelLampState, id: string, iconSvg = GLOBE): HTMLElement {
  const button = document.createElement('button');
  button.className = 'moss-syndication-button';
  button.dataset.lamp = id;
  const icon = createChannelIcon({ iconSvg, fallbackLetter: 'W', badge: channelBadge(state) });
  button.appendChild(icon);
  rail.appendChild(button);
  return icon;
}

for (const state of STATES) mountChip(state, state);

mountChip('off', 'logo', LOGO);

// The morph subject: one chip whose badge is re-posed in place.
const morphing = mountChip('pending', 'morph');
(window as unknown as { setLamp(state: ChannelLampState): void }).setLamp = (state) => {
  updateChannelIconBadge(morphing, channelBadge(state));
};
