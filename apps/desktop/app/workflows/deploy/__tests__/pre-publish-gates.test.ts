/**
 * The pre-publish gate list, read as data.
 *
 * What each gate DOES is covered end to end through the button in
 * `deploy-handler.test.ts` — that is where a gate's modal, its resume and its
 * failure mode belong. What only this layer can see is the list itself: the
 * order (everything knowable at t=0 asked before the costly probe), that the
 * first gate to hold the publish is the last one asked, and that two gates
 * asking the same question cost one IPC round trip rather than two.
 */

import { describe, it, expect, vi } from 'vitest';
import { checkedScope, prePublishGates, runPrePublishGates, removalGateDeps, type GateDeps } from '../pre-publish-gates';
import type { PublishScope } from '../publish-receipt';
import { CredentialModal } from '../credential-modal';
import { probeModalIfNotReady } from '../setup-probe-modal';
import { eventBus, Events, type PushNoticeEvent, type ClearNoticeEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";

const credentialModals: { needs: unknown; store: (k: string, v: string) => Promise<boolean> }[] = [];
vi.mock('../credential-modal', () => ({
  CredentialModal: vi.fn(function (this: unknown, needs: unknown, store: unknown) {
    credentialModals.push({ needs, store: store as never });
    return { open() {}, isOpen: () => true };
  }),
}));
vi.mock('../setup-probe-modal', () => ({ probeModalIfNotReady: vi.fn(async () => null) }));

/** A vault that publishes cleanly: every gate lets it through. */
function readyDeps(over: Partial<GateDeps> = {}): GateDeps {
  return {
    retry: vi.fn(),
    publishPreflight: vi.fn(async () => false),
    staleSources: vi.fn(async () => []),
    pendingRemovals: vi.fn(async () => ({ removals: [], redirects: [] })),
    addRedirect: vi.fn(async () => null),
    acceptRemovedAddresses: vi.fn(async () => [] as string[] | null),
    unlinkedFolders: vi.fn(async () => []),
    answerUnlinkedFolder: vi.fn(async () => null),
    deployConfig: vi.fn(async () => ({ deploy_method: 'ipfs', site_url: 'https://x.example' })),
    setupNeeds: vi.fn(async () => null),
    storeSecret: vi.fn(async () => true),
    runSetupCheck: vi.fn(async () => ({ status: "ready" as const })),
    startStack: vi.fn(async () => {}),
    openOnionPressWizard: vi.fn(),
    openFirstPublishModal: vi.fn(),
    serverSet: vi.fn(async () => true),
    ...over,
  };
}

describe('the pre-publish gate list', () => {
  it('asks what is knowable at t=0 before it asks the plugin', () => {
    // The probe is the only gate that spawns an engine and talks to a network,
    // so it is the only one that must go last.
    expect(prePublishGates(readyDeps()).map((g) => g.id)).toEqual([
      'publish-preflight',
      'stale-sources',
      'onionpress-first-publish',
      'no-deploy-config',
      'removed-addresses',
      'unlinked-folders',
      'declared-credentials',
      'plugin-probe',
    ]);
  });

  it('lets a configured, set-up vault through', async () => {
    const outcome = await runPrePublishGates(readyDeps());
    expect(outcome.stoppedBy).toBeNull();
    expect(outcome.config).toEqual({ deploy_method: 'ipfs', site_url: 'https://x.example' });
  });

  /** A build that carried a structural source forward
   *  must not publish it silently. */
  it('stops the publish on a carried-forward source, naming it', async () => {
    const deps = readyDeps({ staleSources: async () => ['keeper.md'] });
    const outcome = await runPrePublishGates(deps);
    expect(outcome.stoppedBy?.gate).toBe('stale-sources');
    expect(deps.deployConfig).not.toHaveBeenCalled();
  });

  it('holds the publish on an unexplained removal, and accepting re-fires the click', async () => {
    document.body.innerHTML = '';
    const lost = { path: 'feed.xml', address: '/feed.xml', cause: { kind: 'generated' as const } };
    const deps = readyDeps({ pendingRemovals: async () => ({ removals: [lost], redirects: [] }) });
    const outcome = await runPrePublishGates(deps);
    expect(outcome.stoppedBy?.gate).toBe('removed-addresses');
    // Nothing is on screen until the caller opens the way out.
    expect(document.querySelector('.moss-publish-preflight-row')).toBeNull();

    outcome.stoppedBy!.open();
    expect(document.querySelectorAll('.moss-publish-preflight-row')).toHaveLength(1);
    expect(document.querySelector('.moss-publish-preflight-reference')?.textContent).toBe('x.example/feed.xml');
    expect(deps.acceptRemovedAddresses).not.toHaveBeenCalled();

    document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!.click();
    await vi.waitFor(() => expect(deps.retry).toHaveBeenCalledTimes(1));
    expect(deps.acceptRemovedAddresses).toHaveBeenCalledWith(['feed.xml']);
    document.body.innerHTML = '';
  });

  it.each([
    ['clears the last pending row, re-fires the click once', { removals: [], redirects: [] }, 1],
    ['fails, leaves the publish held', null, 0],
  ])('a redirect that %s', async (_, answer, retries) => {
    document.body.innerHTML = '';
    const moved = { path: 'old/index.html', address: '/old/', cause: { kind: 'moved' as const, to: '/new/' } };
    const deps = readyDeps({
      pendingRemovals: async () => ({ removals: [moved], redirects: [{ from: '/old/', to: '/new/', paths: [moved.path] }] }),
      addRedirect: vi.fn(async () => answer),
    });
    (await runPrePublishGates(deps)).stoppedBy!.open();
    document.querySelector<HTMLButtonElement>('[data-action="redirect"]')!.click();
    await vi.waitFor(() => expect(deps.addRedirect).toHaveBeenCalledWith('/old/', '/new/'));
    await new Promise((r) => setTimeout(r, 0));
    expect(deps.retry).toHaveBeenCalledTimes(retries);
    expect(deps.acceptRemovedAddresses).not.toHaveBeenCalled();
    document.body.innerHTML = '';
  });

  it('does not re-fire the click when the acceptance could not be recorded', async () => {
    document.body.innerHTML = '';
    const deps = readyDeps({
      pendingRemovals: async () => ({ removals: [{ path: 'feed.xml', address: '/feed.xml', cause: { kind: 'generated' as const } }], redirects: [] }),
      acceptRemovedAddresses: vi.fn(async () => null),
    });
    (await runPrePublishGates(deps)).stoppedBy!.open();
    document.querySelector<HTMLButtonElement>('[data-action="publish-anyway"]')!.click();
    await vi.waitFor(() => expect(deps.acceptRemovedAddresses).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 0));
    expect(deps.retry).not.toHaveBeenCalled();
    document.body.innerHTML = '';
  });

  it('asks the removal gate only after the target is known', async () => {
    const deps = readyDeps({
      deployConfig: async () => null,
      pendingRemovals: async () => ({ removals: [{ path: 'feed.xml', address: '/feed.xml', cause: { kind: 'generated' as const } }], redirects: [] }),
    });
    expect((await runPrePublishGates(deps)).stoppedBy?.gate).toBe('no-deploy-config');
  });

  it('opens on Your own server when the folder chose it but has no server yet', async () => {
    const server = { deployConfig: async () => ({ deploy_method: 'server', site_url: null }) };
    const unset = readyDeps({ ...server, serverSet: async () => false });
    const outcome = await runPrePublishGates(unset);
    expect(outcome.stoppedBy?.gate).toBe('no-deploy-config');
    outcome.stoppedBy!.open();
    expect(unset.openFirstPublishModal).toHaveBeenCalledWith({ server: true });
    expect((await runPrePublishGates(readyDeps(server))).stoppedBy).toBeFalsy();
  });

  it('leaves the way out closed until the caller opens it', async () => {
    // The button is handed back first, so the modal never opens over a button
    // still pretending to publish.
    const deps = readyDeps({ deployConfig: async () => null });
    const outcome = await runPrePublishGates(deps);
    expect(outcome.stoppedBy?.gate).toBe('no-deploy-config');
    expect(typeof outcome.stoppedBy?.open).toBe('function');
  });

  const pinata = { key: 'pinata_jwt', label: 'Pinata API token', help_url: null };

  /**
   * The probe's escape hatch for "your token is the problem". moss draws the
   * field — the plugin only names the reserved action — and the modal offers
   * EVERY declared credential, including the stored one being corrected, which
   * the gate above deliberately stopped asking for.
   */
  it('hands the probe a way to collect the declared credentials', async () => {
    credentialModals.length = 0;
    const stored = { ...pinata, stored: true };
    const deps = readyDeps({
      setupNeeds: async () => ({
        plugin: 'ipfs',
        plugin_name: 'IPFS',
        wants_check: true,
        credentials: [stored],
      }),
    });
    await runPrePublishGates(deps);

    const collect = vi.mocked(probeModalIfNotReady).mock.calls.at(-1)![3]!;
    void collect();
    expect(vi.mocked(CredentialModal)).toHaveBeenCalled();
    expect(credentialModals.at(-1)!.needs).toEqual({
      plugin_name: 'IPFS',
      credentials: [stored],
    });

    await credentialModals.at(-1)!.store('pinata_jwt', 'tok');
    expect(deps.storeSecret).toHaveBeenCalledWith('ipfs', 'pinata_jwt', 'tok');
  });

  /**
   * A plugin can return `moss:credentials` while declaring nothing moss could
   * ask for — every declaration filtered out by its `when` clause, or none
   * written at all. An empty modal would report a save the user never made,
   * the probe would re-run and return the same need: the forever-loop this
   * action exists to break, now claiming it was fixed.
   */
  it('refuses to collect when the contribution declares no credential', async () => {
    credentialModals.length = 0;
    vi.mocked(CredentialModal).mockClear();
    const deps = readyDeps({
      setupNeeds: async () => ({
        plugin: 'ipfs',
        plugin_name: 'IPFS',
        wants_check: true,
        credentials: [],
      }),
    });
    await runPrePublishGates(deps);

    const collect = vi.mocked(probeModalIfNotReady).mock.calls.at(-1)![3]!;
    await expect(collect()).resolves.toContain('IPFS');
    expect(vi.mocked(CredentialModal)).not.toHaveBeenCalled();
  });

  /**
   * The gate asks for what is MISSING. A stored credential may still be the
   * wrong one, but discovering that is the plugin's probe, not a modal that
   * would ask for a token on every publish.
   */
  it('asks only for the credentials moss does not hold', async () => {
    credentialModals.length = 0;
    const w3 = { key: 'w3_token', label: 'web3.storage token', help_url: null, stored: false };
    const deps = readyDeps({
      setupNeeds: async () => ({
        plugin: 'ipfs',
        plugin_name: 'IPFS',
        wants_check: false,
        credentials: [{ ...pinata, stored: true }, w3],
      }),
    });
    const outcome = await runPrePublishGates(deps);
    expect(outcome.stoppedBy?.gate).toBe('declared-credentials');

    outcome.stoppedBy!.open();
    expect(credentialModals.at(-1)!.needs).toEqual({
      plugin_name: 'IPFS',
      credentials: [w3],
    });
  });

  /** All stored is ready: the publish goes through without a modal. */
  it('lets a publish through when moss holds every declared credential', async () => {
    const deps = readyDeps({
      setupNeeds: async () => ({
        plugin: 'ipfs',
        plugin_name: 'IPFS',
        wants_check: false,
        credentials: [{ ...pinata, stored: true }],
      }),
    });
    expect((await runPrePublishGates(deps)).stoppedBy).toBeNull();
  });

  it('reads the config once however many gates want it', async () => {
    const deps = readyDeps();
    await runPrePublishGates(deps);
    expect(deps.deployConfig).toHaveBeenCalledTimes(1);
  });
});

/**
 * `refuseIfContentStale` posts rows
 * into the progress panel's advisory zone, and nothing else clears them — a
 * fixed page's row would ride along on every later publish attempt, and a
 * dismissed row would pop the panel
 * back open on every edit. Both gates clear their own prior rows via
 * CLEAR_NOTICE before pushing the fresh set, on every evaluation.
 */
describe('a channels-only publish uploads no website', () => {
  it('skips the gates about the website: no removal or stale-source stop', async () => {
    const lost = { path: 'feed.xml', address: '/feed.xml', cause: { kind: 'generated' as const } };
    const deps = readyDeps({ pendingRemovals: vi.fn(async () => ({ removals: [lost], redirects: [] })), staleSources: async () => ['keeper.md'] });
    const outcome = await runPrePublishGates(deps, true);
    expect(outcome.stoppedBy).toBeNull();
    expect(deps.pendingRemovals).not.toHaveBeenCalled();
  });

  it('skips the preflight and the deploy plugin gates too', async () => {
    const deps = readyDeps({
      publishPreflight: vi.fn(async () => true),
      setupNeeds: vi.fn(async () => ({ plugin: 'p', plugin_name: 'P', wants_check: true, credentials: [{ key: 'k', label: 'K', stored: false } as never] })),
    });
    expect((await runPrePublishGates(deps, true)).stoppedBy).toBeNull();
    expect(deps.publishPreflight).not.toHaveBeenCalled();
    expect(deps.setupNeeds).not.toHaveBeenCalled();
  });

  it('still asks the gates about where it publishes', async () => {
    const deps = readyDeps({ deployConfig: async () => null });
    expect((await runPrePublishGates(deps, true)).stoppedBy?.gate).toBe('no-deploy-config');
  });
});

describe('stale-sources gate clears its own rows on every evaluation', () => {
  /** Record every PUSH_NOTICE/CLEAR_NOTICE task name fired during a callback. */
  function recordNotices(): { pushed: string[]; cleared: string[]; stop(): void } {
    const pushed: string[] = [];
    const cleared: string[] = [];
    const offPush = eventBus.on<PushNoticeEvent>(Events.PUSH_NOTICE, (e) => pushed.push(e.task));
    const offClear = eventBus.on<ClearNoticeEvent>(Events.CLEAR_NOTICE, (e) => cleared.push(e.task));
    return { pushed, cleared, stop: () => { offPush(); offClear(); } };
  }

  it('stale-sources performs a clear-then-push cycle', async () => {
    const rec = recordNotices();
    try {
      await runPrePublishGates(readyDeps({ staleSources: async () => ['keeper.md'] }));
      expect(rec.pushed).toEqual(['deploy:stale-source:keeper.md', 'deploy:stale-sources']);

      rec.pushed.length = 0;
      rec.cleared.length = 0;
      const outcome = await runPrePublishGates(readyDeps({ staleSources: async () => [] }));
      expect(outcome.stoppedBy).toBeNull();
      expect(new Set(rec.cleared)).toEqual(
        new Set(['deploy:stale-source:keeper.md', 'deploy:stale-sources']),
      );
      expect(rec.pushed).toEqual([]);
    } finally {
      rec.stop();
    }
  });
});

describe('removalGateDeps', () => {
  it('binds the folder, and reads an error as "not recorded"', async () => {
    const commands = {
      getPendingRemovals: vi.fn(async () => ({ removals: [], redirects: [] })),
      addRedirect: vi.fn(),
      readyToPublishFolder: vi.fn(),
      acceptRemovedAddresses: vi.fn()
        .mockResolvedValueOnce({ status: 'ok' as const, data: ['gone.xml'] })
        .mockResolvedValueOnce({ status: 'error' as const, error: 'no' }),
    };
    const deps = removalGateDeps('/site', commands);
    await deps.pendingRemovals();
    expect(commands.getPendingRemovals).toHaveBeenCalledWith('/site');
    expect(await deps.acceptRemovedAddresses(['a.xml'])).toEqual(['gone.xml']);
    expect(commands.acceptRemovedAddresses).toHaveBeenCalledWith('/site', ['a.xml']);
    expect(await deps.acceptRemovedAddresses(['a.xml'])).toBeNull();
  });

  it('answers a redirect with what is pending after the rebuild its write needs', async () => {
    const ok = { status: 'ok' as const, data: null };
    const failed = { status: 'error' as const, error: 'no' };
    const still = { removals: [{ path: 'old/index.html', address: '/old/', cause: { kind: 'generated' as const } }], redirects: [] };
    const none = { removals: [], redirects: [] };
    let written = false;
    let built = false;
    const commands = {
      getPendingRemovals: vi.fn(async () => (built ? none : still)),
      addRedirect: vi.fn(async () => { written = true; return ok; }),
      readyToPublishFolder: vi.fn(async () => { built = written; return ok; }),
      acceptRemovedAddresses: vi.fn(),
    };
    const deps = removalGateDeps('/site', commands as Parameters<typeof removalGateDeps>[1]);
    expect(await deps.addRedirect('/old/', '/new/')).toEqual(none);
    expect(commands.addRedirect).toHaveBeenCalledWith('/site', '/old/', '/new/');
    commands.readyToPublishFolder.mockResolvedValueOnce(failed as never);
    expect(await deps.addRedirect('/old/', '/new/')).toBeNull();
    commands.addRedirect.mockResolvedValueOnce(failed as never);
    expect(await deps.addRedirect('/old/', '/new/')).toBeNull();
  });
});

describe('checkedScope', () => {
  const draft = { uid: 'page-a', channel: 'linkedin', id: '12345', account: 'synthetic' };
  const press = (visit: number, more: Partial<PublishScope> = {}): PublishScope => ({
    platforms: ['website', 'linkedin'], onArticle: true, sourcePath: '/site/posts/a.md',
    copiesDue: ['linkedin'], editors: ['linkedin'], resumeDraft: draft, visit, ...more,
  });

  it('lets a retry through as it was pressed', () => {
    const pressed = press(1, { retry: ['linkedin'] });
    expect(checkedScope(pressed, press(3, { platforms: ['website'], copiesDue: [], resumeDraft: undefined }))).toBe(pressed);
  });

  it('keeps what was pressed on a page that was left and opened again, and sends by name', () => {
    const pressed = press(1);
    const now = press(3, { platforms: ['website'], copiesDue: [], editors: [], resumeDraft: undefined });
    expect(checkedScope(pressed, now)).toEqual({ ...pressed, byName: true });
  });

  it('withdraws a target the same visit no longer has', () => {
    const now = press(1, { platforms: ['website'], copiesDue: [], editors: [], resumeDraft: undefined });
    expect(checkedScope(press(1), now)).toMatchObject({ platforms: ['website'], copiesDue: [], resumeDraft: undefined, byName: true });
  });
});
