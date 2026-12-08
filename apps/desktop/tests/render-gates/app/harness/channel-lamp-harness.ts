/**
 * Harness for the channel-lamp render gate.
 *
 * Every mark on screen is drawn by the SHIPPED modules: `channelBadge()` maps
 * the state to a badge and `createChannelIcon()` renders it. Only `already-out`
 * is put on the button here, as `applyButtonState` does. One panel per state,
 * one with a fill-only logo, one that changes state in place, and the question
 * a gray or amber mark asks.
 */

import { channelBadge, type ChannelLampState } from '../../../../app/workflows/publication/channel-badge';
import {
  createChannelIcon,
  updateChannelIconBadge,
} from '@symbiosis-lab/moss-ui/ui/components/channel-icon';
import { channelQuestion, type ChannelAsk } from '../../../../app/workflows/publication/channel-mark';
import { setLocale, type AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { mossChoose } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';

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
  button.classList.toggle('already-out', state === 'current');
  button.dataset.lamp = id;
  const icon = createChannelIcon({ iconSvg, fallbackLetter: 'W', badge: channelBadge(state) });
  button.appendChild(icon);
  rail.appendChild(button);
  return icon;
}

for (const state of STATES) mountChip(state, state);

mountChip('off', 'logo', LOGO);

mountChip('current', 'logo-out', LOGO);

const morphing = mountChip('pending', 'morph');
Object.assign(window, {
  setLamp(state: ChannelLampState) {
    updateChannelIconBadge(morphing, channelBadge(state));
    morphing.parentElement!.classList.toggle('already-out', state === 'current');
  },
  ask(locale: AppLocale, about: ChannelAsk) {
    setLocale(locale);
    const { title, body, choices } = channelQuestion(about, 'Mastodon');
    void mossChoose(title, choices.map(([label]) => label), body);
  },
});
