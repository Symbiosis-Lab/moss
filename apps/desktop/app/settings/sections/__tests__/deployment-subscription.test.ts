import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

// ── Mocks (must be hoisted before any imports that pull in bindings) ──────────

const mockGetIdentity = vi.hoisted(() => vi.fn());
const mockGetDeploymentStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatusForHost = vi.hoisted(() => vi.fn());
const mockGetAssignableDomains = vi.hoisted(() => vi.fn());
const mockCheckSubscriptionStatus = vi.hoisted(() => vi.fn());
const mockGetHostingEnvironment = vi.hoisted(() => vi.fn());

vi.mock('../../../bindings', async (orig) => {
  const actual = await orig<typeof import('../../../bindings')>();
  return {
    ...actual,
    commands: {
      ...actual.commands,
      getIdentity: (...a: unknown[]) => mockGetIdentity(...a),
      getDeploymentStatus: (...a: unknown[]) => mockGetDeploymentStatus(...a),
      getDomainStatus: (...a: unknown[]) => mockGetDomainStatus(...a),
      getDomainStatusForHost: (...a: unknown[]) => mockGetDomainStatusForHost(...a),
      getAssignableDomains: (...a: unknown[]) => mockGetAssignableDomains(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
    },
  };
});

import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { DeploymentSection, _resetAssignableDomainsCache } from '../deployment';
import { HOSTING_ENV_OK, flushPromises } from './test-helpers';

afterEach(() => setLocale('en'));

// ── Shared setup ───────────────────────────────────────────────────────────────

function baseSetup() {
  mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'a@b.com', verified: true } });
  mockGetDeploymentStatus.mockResolvedValue({
    status: 'ok',
    data: { has_deployment: true, url: 'https://foo.mosspub.com', deployed_at: new Date().toISOString(), dns_target: null },
  });
  mockGetDomainStatus.mockResolvedValue({
    status: 'ok',
    data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: null },
  });
  mockGetDomainStatusForHost.mockResolvedValue({
    status: 'ok',
    data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null },
  });
  mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
  mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
}

describe('renderSubscriptionContent — Subscribed (paid active)', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);
    baseSetup();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('paid active plan shows "Subscribed" with no parenthetical plan name', async () => {
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'paid', active: true, daysRemaining: null, storageMb: 500, bandwidthMb: 1000 },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises(); // drain background poll microtasks

    const subField = root.querySelector('[data-field="subscription"]');
    expect(subField).not.toBeNull();

    const subBody = subField!.querySelector('.moss-field-body');
    expect(subBody).not.toBeNull();
    const subText = subBody!.textContent ?? '';
    expect(subText).toContain('Subscribed');
    expect(subText).not.toContain('(');
    expect(subText.toLowerCase()).not.toContain('paid');
  });
});

describe('renderSubscriptionContent — trial branches', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);
    baseSetup();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('active trial with 5 days remaining shows "seta trial: 5 days remaining"', async () => {
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'trial', active: true, daysRemaining: 5, storageMb: 500, bandwidthMb: 1000 },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises(); // drain background poll microtasks

    const subField = root.querySelector('[data-field="subscription"]');
    expect(subField?.querySelector('.moss-field-body')?.textContent).toBe('seta trial: 5 days remaining');
  });

  it.each([
    ['en', 'Trial ended. moss hosting is free during the beta.'],
    ['zh-hans', '试用已结束。测试期间，青苔托管免费。'],
    ['zh-hant', '試用已結束。測試期間，青苔託管免費。'],
  ] as const)('inactive trial says hosting is free during the beta, with no link (%s)', async (locale, text) => {
    setLocale(locale);
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'trial', active: false, daysRemaining: null, storageMb: 500, bandwidthMb: 1000 },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises(); // drain background poll microtasks

    const subBody = root.querySelector('[data-field="subscription"] .moss-field-body');
    expect(subBody?.textContent).toBe(text);
    expect(subBody?.querySelector('.moss-link, a')).toBeNull();
  });
});

describe('renderSubscriptionContent — no subscription', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);
    baseSetup();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('inactive paid plan shows "No subscription"', async () => {
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'paid', active: false, daysRemaining: null, storageMb: 0, bandwidthMb: 0 },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises(); // drain background poll microtasks

    const subField = root.querySelector('[data-field="subscription"]');
    expect(subField?.querySelector('.moss-field-body')?.textContent).toBe('No subscription');
  });

  it('missing active field falls back to expiresAt (future = active)', async () => {
    // Defense in depth: a server that omits `active` shouldn't make a
    // subscribed user look unsubscribed. Fallback derives active from expiresAt.
    // Bindings emit u64 as string (specta bigint safety).
    const future = String(Math.floor(Date.now() / 1000) + 86_400);
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'paid', active: null, daysRemaining: null, storageMb: 500, bandwidthMb: 1000, expiresAt: future },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises(); // drain background poll microtasks

    const subField = root.querySelector('[data-field="subscription"]');
    expect(subField?.querySelector('.moss-field-body')?.textContent).toBe('Subscribed');
  });

  it('missing active + past expiresAt renders as not subscribed', async () => {
    // The other half of the fallback: an expired subscription where the
    // server omitted `active` must show "No subscription", not "Subscribed".
    const past = String(Math.floor(Date.now() / 1000) - 86_400);
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'paid', active: null, daysRemaining: null, storageMb: 500, bandwidthMb: 1000, expiresAt: past },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises(); // drain background poll microtasks

    const subField = root.querySelector('[data-field="subscription"]');
    expect(subField?.querySelector('.moss-field-body')?.textContent).toBe('No subscription');
  });

  it('explicit active=false overrides valid future expiresAt (server wins)', async () => {
    // Lock in precedence: when the server reports `active: false`, we
    // trust it even if `expiresAt` would say otherwise. Prevents a
    // future refactor from silently flipping the order.
    const future = String(Math.floor(Date.now() / 1000) + 86_400);
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'paid', active: false, daysRemaining: null, storageMb: 500, bandwidthMb: 1000, expiresAt: future },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises(); // drain background poll microtasks

    const subField = root.querySelector('[data-field="subscription"]');
    expect(subField?.querySelector('.moss-field-body')?.textContent).toBe('No subscription');
  });
});

// ── Local-first proof ─────────────────────────────────────────────────────────

describe('local-first — subscription row absent before network resolves', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('mount() renders immediately without waiting for network calls', async () => {
    // The local disk reads resolve quickly — mount awaits them pre-paint so
    // the first frame carries the domain/deployment facts.
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'a@b.com', verified: true } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain: null, dns_configured: false, site_id: 'my-site' } });
    mockGetHostingEnvironment.mockResolvedValue({ site_suffix: '.mosspub.com' });

    // The one genuinely-network call NEVER resolves (simulate slow network).
    mockCheckSubscriptionStatus.mockReturnValue(new Promise(() => {/* never resolves */}));

    const s = new DeploymentSection('/some/path');
    const mountPromise = s.mount(root);

    // mount() should resolve quickly (awaits local reads, never the network)
    await mountPromise;

    // The DOM should have rendered SOMETHING (email row) without waiting for network
    const grid = root.querySelector('.moss-info-grid');
    expect(grid).not.toBeNull();

    // Subscription row should NOT be present yet (network hasn't resolved)
    const subField = root.querySelector('[data-field="subscription"]');
    expect(subField).toBeNull();

    // Cleanup: let the test end without resolving the network
    s.unmount();
  });

  it('shows the offline hint when every network call returns an error result (not null)', async () => {
    // Regression for the anyData guard: a `{status:'error'}` return is non-null,
    // so a naive "all returned null" check would miss it and silently re-render
    // with empty model state. The guard must key off USABLE data, not non-null.
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'a@b.com', verified: true } });

    const err = { status: 'error', error: 'boom' };
    mockGetDeploymentStatus.mockResolvedValue(err);
    mockGetDomainStatus.mockResolvedValue(err);
    mockCheckSubscriptionStatus.mockResolvedValue(err);
    // getHostingEnvironment is flat (no Result wrapper); a failure surfaces as a
    // rejection that the section's `.catch(() => null)` turns into null.
    mockGetHostingEnvironment.mockRejectedValue(new Error('boom'));
    mockGetDomainStatusForHost.mockResolvedValue(err);

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    // Drain the background poll so its failure branch runs.
    await flushPromises();

    // Offline hint must be present — the error was NOT silently swallowed.
    const hint = root.querySelector('.moss-settings-poll-hint');
    expect(hint).not.toBeNull();

    // And no subscription row, because no usable data ever arrived.
    expect(root.querySelector('[data-field="subscription"]')).toBeNull();

    s.unmount();
  });
});
