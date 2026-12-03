/**
 * DeploymentSection — OnionPress rows.
 *
 * The deployment tab shows the rows that describe THIS site's host. With
 * OnionPress selected the site is a self-hosted WordPress-over-Tor stack, so
 * seta's email / domain / subscription rows are replaced by ONE onion row:
 * the address (the publish outcome).
 *
 * Status/Start-Stop, WordPress admin link+credentials, AND Remove all used
 * to live here too. Start/Stop + WP-admin moved to OnionPress's own menu bar
 * app, which keeps its full functionality; Remove moved to the Plugins
 * catalog's standard Uninstall action — see the module comment in
 * `deployment/onionpress-rows.ts` for why moss stopped duplicating any of
 * them.
 *
 * Assertions target `data-field` / `data-action` / `data-slot` hooks and
 * `t()`-resolved copy rather than literal English, so the suite stays honest
 * under a locale switch.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const mockGetIdentity = vi.hoisted(() => vi.fn());
const mockGetDeployTargets = vi.hoisted(() => vi.fn());
const mockSetDeployTarget = vi.hoisted(() => vi.fn());
const mockGetDeploymentStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatusForHost = vi.hoisted(() => vi.fn());
const mockCheckSubscriptionStatus = vi.hoisted(() => vi.fn());
const mockGetHostingEnvironment = vi.hoisted(() => vi.fn());
const mockReconcile = vi.hoisted(() => vi.fn());
const mockStackStatus = vi.hoisted(() => vi.fn());
const mockEnsureReady = vi.hoisted(() => vi.fn());
const mockOpenUrl = vi.hoisted(() => vi.fn());
const mockGetAvailableChannels = vi.hoisted(() => vi.fn());

vi.mock('../../../bindings', async (orig) => {
  const actual = await orig<typeof import('../../../bindings')>();
  return {
    ...actual,
    commands: {
      ...actual.commands,
      getIdentity: (...a: unknown[]) => mockGetIdentity(...a),
      getDeployTargets: (...a: unknown[]) => mockGetDeployTargets(...a),
      setDeployTarget: (...a: unknown[]) => mockSetDeployTarget(...a),
      getDeploymentStatus: (...a: unknown[]) => mockGetDeploymentStatus(...a),
      getDomainStatus: (...a: unknown[]) => mockGetDomainStatus(...a),
      getDomainStatusForHost: (...a: unknown[]) => mockGetDomainStatusForHost(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
      reconcileIdentityEmailIfNeeded: (...a: unknown[]) => mockReconcile(...a),
      onionpressStackStatus: (...a: unknown[]) => mockStackStatus(...a),
      ensureOnionpressReady: (...a: unknown[]) => mockEnsureReady(...a),
      getAvailableChannels: (...a: unknown[]) => mockGetAvailableChannels(...a),
    },
  };
});

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: (...a: unknown[]) => mockOpenUrl(...a),
}));

// Capture the host-persist failure toast without dragging the real toast DOM
// into these tests.
const mockShowToast = vi.hoisted(() => vi.fn());
vi.mock('@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager', async (orig) => {
  const actual = await orig<typeof import('@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager')>();
  return { ...actual, showToast: (...a: unknown[]) => mockShowToast(...a) };
});

import { DeploymentSection } from '../deployment';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { flushPromises } from './test-helpers';
import { listen } from '../../../platform/listen';

/** What set_app_config sends every window once the switch is saved. */
const previewFeaturesSaved = (on: boolean) => {
  for (const [name, handler] of vi.mocked(listen).mock.calls) {
    if (name === 'moss-event') (handler as (e: unknown) => void)({ payload: { kind: 'PreviewFeatures', payload: { on } } });
  }
};

const RUNNING = {
  installed: true,
  running: true,
  version: '1.2.0',
  onion_address: 'abcdef1234567890.onion',
};
const HOST_ROW = { id: 'onionpress', capabilities: ['deploy'], contributions: ['deploy_target', 'stack'] };
const STOPPED = { installed: true, running: false, version: '1.2.0', onion_address: null };

function targets(current: string) {
  return {
    status: 'ok',
    data: {
      targets: [
        { id: 'moss', name: 'moss hosting' },
        { id: 'onionpress', name: 'OnionPress' },
      ],
      current,
    },
  };
}

describe('DeploymentSection — OnionPress rows', () => {
  let root: HTMLElement;
  let section: DeploymentSection;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    mockGetIdentity.mockResolvedValue({
      status: 'ok',
      data: { pubkey: 'p', email: 'a@b.com', verified: true },
    });
    mockReconcile.mockResolvedValue({
      status: 'ok',
      data: { pubkey: 'p', email: null, verified: false },
    });
    // seta-side companions: only reached on the moss branch.
    mockGetDeploymentStatus.mockResolvedValue(null);
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: {
        domain: null,
        dns_configured: false,
        dns_configured_at: null,
        deploy_method: null,
        last_deployment_url: null,
        last_deployment_at: null,
        dns_target: null,
        site_id: 's1',
      },
    });
    mockGetDomainStatusForHost.mockResolvedValue(null);
    mockCheckSubscriptionStatus.mockResolvedValue(null);
    mockGetHostingEnvironment.mockResolvedValue(null);

    mockGetDeployTargets.mockResolvedValue(targets('onionpress'));
    mockSetDeployTarget.mockResolvedValue({ status: 'ok', data: null });
    mockStackStatus.mockResolvedValue({ status: 'ok', data: RUNNING });
    mockEnsureReady.mockResolvedValue({ status: 'ok', data: RUNNING });
    mockGetAvailableChannels.mockResolvedValue({ status: 'ok', data: [HOST_ROW] });

    root = document.createElement('div');
    document.body.appendChild(root);
  });

  afterEach(() => {
    section?.unmount();
    vi.useRealTimers();
    root.remove();
  });

  async function mountSection(): Promise<void> {
    section = new DeploymentSection('/tmp/site');
    await section.mount(root);
    await flushPromises();
  }

  const q = (sel: string) => root.querySelector<HTMLElement>(sel);

  // ── Which rows the tab draws ────────────────────────────────────────────

  describe('row selection', () => {
    it('renders the onion address row when the current target is onionpress', async () => {
      await mountSection();

      expect(q('[data-field="onion-address"]')).not.toBeNull();
    });

    it('does NOT re-implement the menu bar app: no status, no Start/Stop, no credentials', async () => {
      await mountSection();

      expect(q('[data-field="onionpress-status"]')).toBeNull();
      expect(q('[data-field="onionpress-wordpress"]')).toBeNull();
      expect(q('[data-action="onionpress-stop"]')).toBeNull();
      expect(q('[data-action="onionpress-start"]')).toBeNull();
    });

    it('drops seta rows that describe a service an onion site does not use', async () => {
      await mountSection();

      expect(q('[data-field="domain"]')).toBeNull();
      expect(q('[data-field="subscription"]')).toBeNull();
      // The Host row stays — it is how the user switches back.
      expect(q('[data-field="host"]')).not.toBeNull();
    });

    it('renders seta rows and no onion rows when the current target is moss', async () => {
      mockGetDeployTargets.mockResolvedValue(targets('moss'));
      await mountSection();

      expect(q('[data-field="domain"]')).not.toBeNull();
      expect(q('[data-field="onion-address"]')).toBeNull();
      expect(mockStackStatus).not.toHaveBeenCalled();
    });

    // Generalized from an onionpress-only assertion: the poll describes moss
    // hosting specifically, so it must be skipped for ANY non-moss target,
    // not just onionpress — a plugin target (e.g. ipfs) has nothing for seta
    // to say either. Both calls are made to fail outright (not just return
    // null) and a domain is configured, so — without the `!== 'moss'` gate —
    // both would run, fail, and raise the offline hint.
    it.each(['onionpress', 'ipfs'])(
      'does not poll seta status endpoints for a non-moss target (%s), and never shows the offline hint',
      async (targetId) => {
        mockGetDeployTargets.mockResolvedValue(targets(targetId));
        mockGetDomainStatus.mockResolvedValue({
          status: 'ok',
          data: {
            domain: 'example.com',
            dns_configured: false,
            dns_configured_at: null,
            deploy_method: null,
            last_deployment_url: null,
            last_deployment_at: null,
            dns_target: null,
            site_id: 's1',
          },
        });
        mockCheckSubscriptionStatus.mockRejectedValue(new Error('offline'));
        mockGetDomainStatusForHost.mockRejectedValue(new Error('offline'));

        await mountSection();

        // getDeploymentStatus is a LOCAL config read that mount now resolves
        // pre-paint for every target; the seta endpoints are the network ones.
        expect(mockCheckSubscriptionStatus).not.toHaveBeenCalled();
        expect(mockGetDomainStatusForHost).not.toHaveBeenCalled();
        expect(root.querySelector('.moss-settings-poll-hint')).toBeNull();
      },
    );

    it('a FAILED setDeployTarget reverts the trigger, toasts, and does NOT remount the tab', async () => {
      // The old wiring was `void setDeployTarget(id).then(() => refresh())` —
      // an error-shaped Result silently snapped back with no message, and a
      // rejection left the trigger permanently claiming an unpersisted host.
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
      mockSetDeployTarget.mockResolvedValue({ status: 'error', error: 'config write failed' });
      await mountSection();

      (q('[data-action="host-trigger"]') as HTMLElement).click();
      const mossOption = Array.from(document.querySelectorAll('.ctx-item')).find((o) =>
        o.textContent?.includes('moss hosting'),
      ) as HTMLElement;
      mossOption.click();
      await flushPromises();

      expect(mockSetDeployTarget).toHaveBeenCalledWith('moss');
      // The failure is surfaced, not silent.
      expect(mockShowToast).toHaveBeenCalledWith(
        expect.objectContaining({ what: t('appsettings.save_failed') }),
      );
      // No remount onto a target that never persisted: the onion rows stay…
      expect(q('[data-field="onion-address"]')).not.toBeNull();
      expect(q('[data-field="email"]')).toBeNull();
      // …and the trigger fell back to the persisted target.
      const trigger = q('[data-action="host-trigger"]')!;
      expect(trigger.textContent).toContain('OnionPress');
      expect(trigger.textContent).not.toContain('moss hosting');
      errSpy.mockRestore();
    });
  });

  describe('Add a host…', () => {
    const addHost = () => document.querySelector('[data-action="add-host"]');

    it('is offered when the catalog lists a host', async () => {
      await mountSection();
      (q('[data-action="host-trigger"]') as HTMLElement).click();
      expect(addHost()).not.toBeNull();
    });

    it('is not offered when the catalog lists no host, so it never opens an empty view', async () => {
      mockGetAvailableChannels.mockResolvedValue({ status: 'ok', data: [{ id: 'matters', capabilities: ['syndicate'], contributions: ['channel'] }] });
      await mountSection();
      (q('[data-action="host-trigger"]') as HTMLElement).click();
      expect(addHost()).toBeNull();
      expect(document.querySelector('.ctx-menu [role="separator"]')).toBeNull();
    });

    it('comes back when Preview features turns on and the catalog then lists a host', async () => {
      mockGetAvailableChannels.mockResolvedValue({ status: 'ok', data: [] });
      await mountSection();
      mockGetAvailableChannels.mockResolvedValue({ status: 'ok', data: [HOST_ROW] });
      previewFeaturesSaved(true);
      await flushPromises();
      (q('[data-action="host-trigger"]') as HTMLElement).click();
      expect(addHost()).not.toBeNull();
    });

    it('applies only the latest read when an older one lands last', async () => {
      let resolveFirst: (v: unknown) => void = () => {};
      mockGetAvailableChannels.mockReturnValueOnce(new Promise((r) => { resolveFirst = r; }));
      await mountSection();
      mockGetAvailableChannels.mockResolvedValue({ status: 'ok', data: [HOST_ROW] });
      previewFeaturesSaved(true);
      await flushPromises();
      resolveFirst({ status: 'ok', data: [] });
      await flushPromises();
      (q('[data-action="host-trigger"]') as HTMLElement).click();
      expect(addHost()).not.toBeNull();
    });

    it('is offered when the catalog could not be read', async () => {
      mockGetAvailableChannels.mockRejectedValue(new Error('no project'));
      await mountSection();
      (q('[data-action="host-trigger"]') as HTMLElement).click();
      expect(addHost()).not.toBeNull();
    });
  });

  // ── 1. Address ───────────────────────────────────────────────────────────

  describe('address row', () => {
    it('shows the .onion address with a copy button carrying the address', async () => {
      await mountSection();

      expect(q('[data-slot="onion-address"]')?.textContent).toBe(RUNNING.onion_address);
      const copy = q('[data-slot="onionpress-address"] .moss-copy-btn');
      expect(copy).not.toBeNull();
      expect(copy?.getAttribute('aria-label')).toBe(t('onionpress.settings.address.copy'));
    });

    it('labels the address for what it actually does (any Tor browser)', async () => {
      await mountSection();

      const caption = q('[data-slot="onionpress-address"] .moss-field-caption');
      expect(caption?.textContent).toBe(t('onionpress.success.address_caption'));
    });

    it('says the address is pending rather than showing an empty value', async () => {
      mockStackStatus.mockResolvedValue({ status: 'ok', data: STOPPED });
      await mountSection();

      expect(q('[data-slot="onion-address"]')).toBeNull();
      expect(q('[data-slot="onion-address-pending"]')?.textContent).toBe(
        t('onionpress.settings.address.pending'),
      );
    });
  });

  // ── Teardown ─────────────────────────────────────────────────────────────

  describe('unmount', () => {
    it('clears every onion row from the container', async () => {
      await mountSection();
      expect(q('[data-field="onion-address"]')).not.toBeNull();

      section.unmount();

      expect(root.innerHTML).toBe('');
      expect(q('[data-field="onion-address"]')).toBeNull();
    });

    it('a stale status probe resolving after unmount does not redraw a detached grid', async () => {
      let settle: (v: unknown) => void = () => {};
      mockStackStatus.mockReturnValue(new Promise((r) => { settle = r; }));
      await mountSection();
      section.unmount();

      settle({ status: 'ok', data: RUNNING });
      await flushPromises();

      expect(root.innerHTML).toBe('');
    });
  });
});
