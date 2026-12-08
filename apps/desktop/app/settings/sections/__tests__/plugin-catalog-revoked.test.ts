/**
 * The tile of a plugin that will not run — withdrawn, or too new for this moss.
 *
 * The backend decides WHAT is revoked and refuses to load it; this is the half
 * that decides whether the user ever finds out. A user whose plugin just
 * stopped working is exactly the user every other catalog rule would hide the
 * row from — unready, uninstalled, preview off — so the tile has to be present,
 * marked without hovering, and able to say why.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

const mockGetAvailableChannels = vi.hoisted(() => vi.fn());
const mockGetChannelIcon = vi.hoisted(() => vi.fn());
const mockInstallPlugin = vi.hoisted(() => vi.fn());

vi.mock('../../../bindings', async (orig) => {
  const actual = await orig<typeof import('../../../bindings')>();
  return {
    ...actual,
    commands: {
      ...actual.commands,
      getAvailableChannels: (...a: unknown[]) => mockGetAvailableChannels(...a),
      getChannelIcon: (...a: unknown[]) => mockGetChannelIcon(...a),
      installPlugin: (...a: unknown[]) => mockInstallPlugin(...a),
      getAppConfig: async () => ({ status: 'error', error: 'not read here' }),
    },
  };
});

import { PluginCatalogSection } from '../plugin-catalog';
import type { AvailablePlugin } from '../../../bindings';
import { channel } from './fixtures/channel';


async function renderCatalog(roster: AvailablePlugin[]): Promise<HTMLElement> {
  mockGetAvailableChannels.mockResolvedValue({ status: 'ok', data: roster });
  mockGetChannelIcon.mockResolvedValue({ status: 'error', error: 'no icon' });

  const container = document.createElement('div');
  document.body.appendChild(container);
  const section = new PluginCatalogSection();
  await section.mount(container);
  (container as unknown as { __section: PluginCatalogSection }).__section = section;
  return container;
}

describe('PluginCatalogSection — a revoked plugin', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('wears an at-rest mark and explains itself, and its neighbours do neither', async () => {
    const container = await renderCatalog([
      channel({ id: 'matters', refusal: { kind: 'revoked', reason: 'leaked reader email addresses' } }),
      channel({ id: 'github', refusal: null }),
    ]);

    const revoked = container.querySelector<HTMLElement>('[data-plugin-id="matters"]');
    const fine = container.querySelector<HTMLElement>('[data-plugin-id="github"]');

    // Visible without hovering: the amber filled disc, not a tooltip-only fact.
    expect(revoked!.querySelector('.channel-icon-badge--dot')).not.toBeNull();
    expect(fine!.querySelector('.channel-icon-badge--dot')).toBeNull();

    // And it carries the registry's own reason, on both the sighted and the
    // assistive channel. Asserting the whole sentence, not just the reason
    // inside it: `toContain(reason)` alone would still pass if the framing
    // collapsed to a bare `return channel.refusal.reason`, losing the
    // translated explanation and the plugin's name with it.
    const expected = 'Matters was withdrawn by the plugin registry and will not run: leaked reader email addresses';
    for (const attr of ['data-tooltip', 'aria-label']) {
      expect(revoked!.getAttribute(attr)).toBe(expected);
    }
    expect(fine!.getAttribute('data-tooltip')).not.toContain('leaked');
  });

  it('is not the only reason a tile is marked: a floor this moss fails says its own sentence', async () => {
    const container = await renderCatalog([
      channel({
        id: 'matters',
        refusal: { kind: 'incompatible', needs: '99.0.0', host: '0.11.7' },
      }),
    ]);

    const stopped = container.querySelector<HTMLElement>('[data-plugin-id="matters"]');
    expect(stopped!.querySelector('.channel-icon-badge--dot')).not.toBeNull();

    // Its own framing, because the remedy is its own: this one comes back when
    // moss is updated, and reusing the withdrawal sentence would tell the user
    // to remove a plugin that is fine. The whole sentence, asserted whole:
    // Rust sends two version numbers and no prose, so a second English
    // sentence appearing inside this one is the bug this shape prevents.
    const tooltip = stopped!.getAttribute('data-tooltip')!;
    expect(tooltip).toBe(
      'Matters needs moss 99.0.0 or newer and will not run until you update. This is moss 0.11.7.',
    );
    expect(stopped!.getAttribute('aria-label')).toBe(tooltip);
  });

  it('cannot be installed by clicking it anyway', async () => {
    const container = await renderCatalog([
      channel({ id: 'matters', installed: false, refusal: { kind: 'revoked', reason: 'leaked reader email addresses' } }),
    ]);

    // Observing the state machine, not the animation: `installPlugin` fires
    // only after `ring.run`'s choreography, so an assertion on the mock would
    // pass on a microtask flush whether or not the click was refused. The
    // pending-action set is written synchronously the moment the click is
    // ACCEPTED, so its emptiness is the refusal.
    const section = (container as unknown as { __section: PluginCatalogSection }).__section;
    const pending = (section as unknown as { pendingActions: Set<string> }).pendingActions;

    container.querySelector<HTMLElement>('[data-plugin-id="matters"]')!.click();
    await Promise.resolve();

    // Without the guard the ring plays its whole success choreography and the
    // tile flips to installed, for a plugin the next load refuses with nothing
    // on screen to say why.
    expect([...pending]).toEqual([]);
    expect(mockInstallPlugin).not.toHaveBeenCalled();
  });
});

/**
 * An offer wears the same hue as a refusal and a different shape — outline
 * where the refusal is filled — because both are facts about the plugin rather
 * than steps in installing it, but only one of them is something wrong.
 */
describe('PluginCatalogSection — an update is published', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('marks the tile at rest without offering to take the update here, or renaming its click', async () => {
    const container = await renderCatalog([
      channel({ id: 'matters', installed: true, version: '1.0.0', update_available: '1.4.0' }),
      channel({ id: 'github', installed: true, version: '1.0.0' }),
    ]);

    const offered = container.querySelector<HTMLElement>('[data-plugin-id="matters"]');
    const current = container.querySelector<HTMLElement>('[data-plugin-id="github"]');

    // Outline, not filled: nothing is wrong with this plugin.
    expect(offered!.querySelector('.channel-icon-badge--circle')).not.toBeNull();
    expect(offered!.querySelector('.channel-icon-badge--dot')).toBeNull();
    expect(current!.querySelector('.channel-icon-badge--circle')).toBeNull();

    // The badge is the whole of the tile's news. The tooltip is this tile's
    // accessible name and its click still removes the plugin, so it goes on
    // saying so — a badged tile is the last one that should stop naming its
    // own destructive action. The version is named on the settings page.
    expect(offered!.getAttribute('data-tooltip')).toContain('Remove ');
    expect(current!.getAttribute('data-tooltip')).toContain('Remove ');
  });

  it('lets a refusal outrank an offer, because a plugin that will not run gains nothing from a newer one', async () => {
    const container = await renderCatalog([
      channel({
        id: 'matters',
        installed: true,
        version: '1.0.0',
        update_available: '1.4.0',
        refusal: { kind: 'revoked', reason: 'leaked reader email addresses' },
      }),
    ]);

    const tile = container.querySelector<HTMLElement>('[data-plugin-id="matters"]');
    expect(tile!.querySelector('.channel-icon-badge--dot')).not.toBeNull();
    expect(tile!.getAttribute('data-tooltip')).toContain('leaked reader email addresses');
  });

  it('carries no ring when the click cannot install it, so the badge has the corner to itself', async () => {
    const container = await renderCatalog([
      // Refused and NOT installed: `handleChannelAction` returns early, so the
      // ring would rest a plus under the amber badge for a click that is dead.
      channel({ id: 'matters', installed: false, refusal: { kind: 'revoked', reason: 'withdrawn' } }),
      // Refused but installed: removal is still the remedy, so the minus stays.
      channel({ id: 'github', installed: true, refusal: { kind: 'revoked', reason: 'withdrawn' } }),
    ]);

    const dead = container.querySelector<HTMLElement>('[data-plugin-id="matters"]');
    const removable = container.querySelector<HTMLElement>('[data-plugin-id="github"]');
    expect(dead!.querySelector('.install-ring')).toBeNull();
    expect(removable!.querySelector('.install-ring')).not.toBeNull();
    // The warning survives either way — it is the reason the tile is shown.
    expect(dead!.querySelector('.channel-icon-badge--dot')).not.toBeNull();
  });
});
