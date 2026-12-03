/**
 * PluginCatalogSection — adopting a freshly installed channel as the host.
 *
 * "Add a host…" in the Host row jumps to the catalog's hosts view. Clicking
 * a tile's plus there installs the channel — and until this behaviour existed,
 * left the site's host unchanged, so the user had to reopen the same dropdown
 * they had just used and pick the thing they had only just installed.
 *
 * The hosts view is the consent signal: only `onAddHost` opens it (`app.ts`), so
 * it distinguishes "I am choosing a host" from "I am browsing plugins".
 * These tests pin both directions of that, plus the rule that adoption may
 * never turn a completed install into a failure.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

const mockInstallPlugin = vi.hoisted(() => vi.fn());
const mockSetDeployTarget = vi.hoisted(() => vi.fn());
const mockStartStackDownload = vi.hoisted(() => vi.fn());
const mockGetStackDownload = vi.hoisted(() => vi.fn());

vi.mock('../../../bindings', async (orig) => {
  const actual = await orig<typeof import('../../../bindings')>();
  return {
    ...actual,
    commands: {
      ...actual.commands,
      installPlugin: (...a: unknown[]) => mockInstallPlugin(...a),
      setDeployTarget: (...a: unknown[]) => mockSetDeployTarget(...a),
    },
  };
});

vi.mock('../stack-download', async (orig) => {
  const actual = await orig<typeof import('../stack-download')>();
  return {
    ...actual,
    startStackDownload: (...a: unknown[]) => mockStartStackDownload(...a),
    getStackDownload: (...a: unknown[]) => mockGetStackDownload(...a),
  };
});

import { PluginCatalogSection } from '../plugin-catalog';
import { DEPLOY_TARGET_CHANGED } from '../deployment/host-row';
import type { AvailablePlugin } from '../../../bindings';
import { channel } from './fixtures/channel';

/** A deploy-capable, stack-backed channel — OnionPress's shape. */
function onionpress(overrides: Partial<AvailablePlugin> = {}): AvailablePlugin {
  return channel({
    id: 'onionpress',
    installed: false,
    // A plugin channel that moss ships: `source` says it needs a plugin at
    // all, `origin` says whose bytes. The fixture said `source: 'bundled'`,
    // which is a `PluginOrigin` value in a `ChannelSource` field — a cast was
    // the only reason it compiled.
    source: 'plugin',
    origin: 'bundled',
    requires_stack: true,
    capabilities: ['deploy'],
    contributions: ['deploy_target', 'stack'],
    ...overrides,
  });
}

/** Reach the private action under test. It is private because nothing outside
 *  the tile's click closure may call it; the test is that closure's stand-in,
 *  reading the door's choice at the press as the closure does. */
function install(section: PluginCatalogSection, channel: AvailablePlugin): Promise<boolean> {
  const inner = section as unknown as {
    adoptHosts: boolean;
    performChannelAction(c: AvailablePlugin, build: unknown, adopt: boolean): Promise<boolean>;
  };
  return inner.performChannelAction(channel, undefined, inner.adoptHosts);
}

describe('PluginCatalogSection — host adoption after install', () => {
  let section: PluginCatalogSection;

  beforeEach(() => {
    vi.clearAllMocks();
    mockInstallPlugin.mockResolvedValue({ status: 'ok', data: null });
    mockSetDeployTarget.mockResolvedValue({ status: 'ok', data: null });
    // No live download record: `stackSettled` reads "gone = finished".
    mockGetStackDownload.mockReturnValue(undefined);
    section = new PluginCatalogSection();
  });

  it('adopts the channel as the host when the catalog was opened from Add a host', async () => {
    section.show('hosts', { adoptHosts: true });
    const changed = vi.fn();
    document.addEventListener(DEPLOY_TARGET_CHANGED, changed);

    await expect(install(section, onionpress())).resolves.toBe(true);

    expect(mockSetDeployTarget).toHaveBeenCalledWith('onionpress');
    expect(changed).toHaveBeenCalledTimes(1);
    document.removeEventListener(DEPLOY_TARGET_CHANGED, changed);
  });

  it('leaves the host alone when the user was merely browsing the catalog', async () => {
    // The resting view: the entry point was the toolbar, not the Host row.
    await expect(install(section, onionpress())).resolves.toBe(true);
    expect(mockSetDeployTarget).not.toHaveBeenCalled();
  });

  it('leaves the host alone on the Hosts segment: choosing a filter is not choosing a host', async () => {
    section.show('hosts');
    await expect(install(section, onionpress())).resolves.toBe(true);
    expect(mockSetDeployTarget).not.toHaveBeenCalled();
  });

  it('a segment chosen after Add a host closes the door', async () => {
    section.show('hosts', { adoptHosts: true });
    section.show('all');
    await expect(install(section, onionpress())).resolves.toBe(true);
    expect(mockSetDeployTarget).not.toHaveBeenCalled();
  });

  it('does not adopt a channel that cannot deploy', async () => {
    section.show('hosts', { adoptHosts: true });
    await install(section, onionpress({ id: 'matters', capabilities: ['syndicate'], contributions: ['channel'], requires_stack: false }));
    expect(mockSetDeployTarget).not.toHaveBeenCalled();
  });

  it('does not name a host whose stack never came up', async () => {
    section.show('hosts', { adoptHosts: true });
    // A failed stack is the one case where the channel exists but cannot
    // publish. Pointing the site at it would be worse than not adopting.
    mockGetStackDownload.mockReturnValue({ phase: 'failed', pct: 0.4 });

    await expect(install(section, onionpress())).resolves.toBe(false);
    expect(mockSetDeployTarget).not.toHaveBeenCalled();
  });

  it('still reports the install as succeeded when adoption fails', async () => {
    section.show('hosts', { adoptHosts: true });
    mockSetDeployTarget.mockResolvedValue({ status: 'error', error: 'config write failed' });
    const err = vi.spyOn(console, 'error').mockImplementation(() => {});

    // The ring has already shown this install as done. Adoption costs the user
    // one dropdown click when it fails; it must not repaint that as an error.
    await expect(install(section, onionpress())).resolves.toBe(true);
    expect(err).toHaveBeenCalled();
    err.mockRestore();
  });

  it('survives a rejecting setDeployTarget, not just an error Result', async () => {
    section.show('hosts', { adoptHosts: true });
    mockSetDeployTarget.mockRejectedValue(new Error('ipc died'));
    const err = vi.spyOn(console, 'error').mockImplementation(() => {});

    await expect(install(section, onionpress())).resolves.toBe(true);
    expect(err).toHaveBeenCalled();
    err.mockRestore();
  });
});
