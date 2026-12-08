import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

// ── Mocks (must be hoisted before any imports that pull in bindings) ──────────

const mockGetIdentity = vi.hoisted(() => vi.fn());
const mockRequestEmailVerification = vi.hoisted(() => vi.fn());
const mockCheckEmailVerification = vi.hoisted(() => vi.fn());
const mockLinkEmailToIdentity = vi.hoisted(() => vi.fn());
const mockGetDeploymentStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatusForHost = vi.hoisted(() => vi.fn());
// The desktop's own probe; unless a test says otherwise it never concludes.
const mockProbeDomain = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ status: 'error', error: 'offline' });
  return f;
});
const mockGetAssignableDomains = vi.hoisted(() => vi.fn());
const mockAssignDomain = vi.hoisted(() => vi.fn());
const mockSearchDomains = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ status: 'ok', data: { results: [], has_more: false, available_count: 0 } });
  return f;
});
// NAME_SUGGEST commands used by the dropdown adapter. Default empty responses
// so tests that don't set them up don't error on undefined return.
const mockSuggestDomainsFast = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
  return f;
});
const mockSuggestDomainsExtended = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
  return f;
});
// Default to a resolved null so existing tests (which don't care about it)
// don't hit the `.catch(() => null)` chain on an undefined return.
const mockCheckSubscriptionStatus = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ status: 'ok', data: null });
  return f;
});
const mockGetHostingEnvironment = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ site_suffix: '.mosspub.com', is_production: false, environment: 'staging', site_name: null });
  return f;
});

vi.mock('../../../bindings', async (orig) => {
  const actual = await orig<typeof import('../../../bindings')>();
  return {
    ...actual,
    commands: {
      ...actual.commands,
      getIdentity: (...a: unknown[]) => mockGetIdentity(...a),
      requestEmailVerification: (...a: unknown[]) => mockRequestEmailVerification(...a),
      checkEmailVerification: (...a: unknown[]) => mockCheckEmailVerification(...a),
      linkEmailToIdentity: (...a: unknown[]) => mockLinkEmailToIdentity(...a),
      getDeploymentStatus: (...a: unknown[]) => mockGetDeploymentStatus(...a),
      getDomainStatus: (...a: unknown[]) => mockGetDomainStatus(...a),
      getDomainStatusForHost: (...a: unknown[]) => mockGetDomainStatusForHost(...a),
      probeDomain: (...a: unknown[]) => mockProbeDomain(...a),
      getAssignableDomains: (...a: unknown[]) => mockGetAssignableDomains(...a),
      assignDomain: (...a: unknown[]) => mockAssignDomain(...a),
      searchDomains: (...a: unknown[]) => mockSearchDomains(...a),
      suggestDomainsFast: (...a: unknown[]) => mockSuggestDomainsFast(...a),
      suggestDomainsExtended: (...a: unknown[]) => mockSuggestDomainsExtended(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
    },
  };
});


import { isWaitingForDns } from '../deployment/caption';
import { DeploymentSection, _resetAssignableDomainsCache } from '../deployment';
import { HOSTING_ENV_OK, closeOpenMenus } from './test-helpers';

/**
 * Drain all pending microtasks so background fire-and-forget work settles.
 * Uses Promise.resolve() (not setTimeout) so it works under vi.useFakeTimers().
 */
async function flushPromises(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
}

// ── isWaitingForDns unit tests (primary contract for "Waiting for DNS" regime) ──

afterEach(closeOpenMenus);

describe('isWaitingForDns', () => {
  const NOW = new Date('2024-06-15T12:00:00Z');

  it('returns false when status is null', () => {
    expect(isWaitingForDns(null, NOW)).toBe(false);
  });

  it('returns false when cert_ok is true', () => {
    const firstConfiguredAt = Math.floor((NOW.getTime() - 1 * 60 * 60 * 1000) / 1000);
    expect(
      isWaitingForDns({ cert_ok: true, first_configured_at: firstConfiguredAt }, NOW),
    ).toBe(false);
  });

  it('returns false when first_configured_at is null', () => {
    expect(
      isWaitingForDns({ cert_ok: false, first_configured_at: null }, NOW),
    ).toBe(false);
  });

  it('returns true when cert_ok=false and configured < 24h ago', () => {
    const firstConfiguredAt = Math.floor((NOW.getTime() - 6 * 60 * 60 * 1000) / 1000); // 6h ago
    expect(
      isWaitingForDns({ cert_ok: false, first_configured_at: firstConfiguredAt }, NOW),
    ).toBe(true);
  });

  it('returns false when cert_ok=false and configured >= 24h ago', () => {
    const firstConfiguredAt = Math.floor((NOW.getTime() - 30 * 60 * 60 * 1000) / 1000); // 30h ago
    expect(
      isWaitingForDns({ cert_ok: false, first_configured_at: firstConfiguredAt }, NOW),
    ).toBe(false);
  });
});

// ── computeDomainCaption unit tests ───────────────────────────────────────────

// ── Integration tests — DeploymentSection with domain state ──────────────────

describe('DeploymentSection — Domain field', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);

    // Default: unverified identity, no deployment
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: null, verified: false } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: null } });
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('renders domain pill-combo with placeholder when no domain configured', async () => {
    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const combo = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]');
    expect(combo).not.toBeNull();
    expect(combo?.tagName).toBe('INPUT');
    expect(combo?.getAttribute('placeholder')).toBe('Search for a domain');
    expect(combo?.value).toBe('');
  });

  it('renders configured domain host in the pill-combo input value', async () => {
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: true, dns_configured_at: '2024-01-01', deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: true, cert_ok: true, last_checked: 1000, first_configured_at: null },
    });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://my-blog.mosspub.com', deployed_at: '2024-06-10T10:00:00Z', dns_target: null },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const combo = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]');
    expect(combo?.value).toBe('myblog.com');
  });

  it('shows caption when deployed with custom domain and cert_ok', async () => {
    const deployedAt = new Date(Date.now() - 2 * 60 * 60 * 1000).toISOString(); // 2h ago
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: true, dns_configured_at: '2024-01-01', deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: true, cert_ok: true, last_checked: 1000, first_configured_at: null },
    });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://my-blog.mosspub.com', deployed_at: deployedAt, dns_target: null },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    // The address and the time are the Domain row's: the time follows the
    // state word, and the Host row keeps only the account.
    const caption = root.querySelector('[data-field="domain"] .moss-field-caption');
    expect(caption?.textContent).toBe('Also redirects from my-blog.mosspub.com');
    expect(root.querySelector('[data-field="domain"] .moss-domain-state')?.textContent).toContain('Updated 2 hours ago');
    const hostCaption = root.querySelector('[data-slot="host-captions"]');
    expect(hostCaption?.textContent).not.toContain('myblog.com');
    expect(hostCaption?.textContent).not.toContain('ago');
  });

  it('follows a publish: Publishing…, then Publish failed even when the refetch fails, then the new time', async () => {
    const { reportPublishProgress, resetPublishProgress } = await import('../../../shared/publish-progress');
    resetPublishProgress();
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: true, dns_configured_at: '2024-01-01', deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: true, cert_ok: true, last_checked: 1000, first_configured_at: null },
    });
    const deployed = (msAgo: number) => ({
      status: 'ok',
      data: { has_deployment: true, url: 'https://my-blog.mosspub.com', deployed_at: new Date(Date.now() - msAgo).toISOString(), dns_target: null },
    });
    mockGetDeploymentStatus.mockResolvedValue(deployed(2 * 60 * 60 * 1000));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    const state = () => root.querySelector('[data-field="domain"] .moss-domain-state')?.textContent ?? '';

    reportPublishProgress({ isDeploying: true, status: 'in_progress' });
    expect(state()).toContain('Publishing…');

    mockGetDeploymentStatus.mockRejectedValueOnce(new Error('offline'));
    reportPublishProgress({ isDeploying: false, status: 'error' });
    await flushPromises();
    expect(state()).toContain('Publish failed');
    expect(state()).toContain('Updated 2 hours ago');

    mockGetDeploymentStatus.mockResolvedValue(deployed(5_000));
    reportPublishProgress({ isDeploying: true, status: 'in_progress' });
    reportPublishProgress({ isDeploying: false, status: 'success' });
    await flushPromises();
    expect(state()).not.toContain('Publish failed');
    expect(state()).toContain('Updated just now');
    s.unmount();
  });

  it('shows warning caption with "Waiting for DNS" within 24h', async () => {
    const deployedAt = new Date(Date.now() - 1 * 60 * 60 * 1000).toISOString();
    const firstConfiguredAt = Math.floor((Date.now() - 6 * 60 * 60 * 1000) / 1000);
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: false, dns_configured_at: null, deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: false, cert_ok: false, last_checked: 1000, first_configured_at: firstConfiguredAt },
    });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: null, deployed_at: deployedAt, dns_target: null },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    // No distinct subdomain (dep.url is null) → the warn fragment renders alone.
    const warnEl = root.querySelector('[data-field="domain"] .moss-field-caption--warn');
    expect(warnEl?.textContent).toBe('Waiting for DNS');
  });

  it('no "not reaching" warning for a www CNAME to the CDN host that the probe saw answer', async () => {
    const deployedAt = new Date(Date.now() - 1 * 60 * 60 * 1000).toISOString();
    const twoDaysAgo = Math.floor((Date.now() - 48 * 60 * 60 * 1000) / 1000);
    const a = (name: string) => ({ record_type: 'A', name, value: '192.0.2.10', ttl: 3600 });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: true, dns_configured_at: null, deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: { records: [a('@'), a('www')] }, site_id: 'my-blog' },
    });
    // The server asks for an address and finds the CDN's, not its own.
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: false, cert_ok: false, last_checked: 1000, first_configured_at: twoDaysAgo },
    });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://my-blog.mosspub.com', deployed_at: deployedAt, dns_target: null },
    });
    // The probe counts www's CNAME to the CDN host as its A record, and the page answers.
    mockProbeDomain.mockResolvedValue({
      status: 'ok',
      data: {
        host: 'myblog.com',
        records: [a('@'), a('www')].map((expected) => ({ status: 'found', expected })),
        https: { kind: 'answered', status: 200 },
        checked_at: Math.floor(Date.now() / 1000),
      },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await vi.waitFor(() => expect(mockProbeDomain).toHaveBeenCalled());
    await flushPromises();

    const row = root.querySelector('[data-field="domain"]')?.textContent ?? '';
    expect(row).toContain('Live');
    expect(row).not.toContain('not reaching moss');
    s.unmount();
  });

  it('opens dropdown with owned domains when pill-combo is clicked', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [
        { host: 'myblog.com', source: 'moss', assigned_to: null },
        { host: 'another.com', source: 'moss', assigned_to: { id: 'other-site' } },
      ],
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const combo = root.querySelector<HTMLElement>('[data-action="domain-combo"]');
    combo?.click();

    // Wait for async fetchAssignableDomains
    await vi.waitFor(() => {
      expect(document.querySelector('.ctx-menu')).not.toBeNull();
    });

    const dropdown = document.querySelector('.ctx-menu');
    expect(dropdown).not.toBeNull();

    const items = dropdown?.querySelectorAll('[data-action^="owned:"]');
    expect(items?.length).toBe(2);

    // First item: available
    const firstItem = items?.[0];
    expect(firstItem?.textContent).toContain('myblog.com');
    expect(firstItem?.textContent).toContain('available');

    // Second item: used by "other-site"
    const secondItem = items?.[1];
    expect(secondItem?.textContent).toContain('another.com');
    expect(secondItem?.textContent).toContain('used by "other-site"');
  });

  it('marks the domain this folder already uses as current and inert', async () => {
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: false, dns_configured_at: null, deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: false, cert_ok: false, last_checked: 1000, first_configured_at: null },
    });
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [
        { host: 'myblog.com', source: 'moss', assigned_to: { id: 'my-blog' } },
        { host: 'other.com', source: 'moss', assigned_to: null },
      ],
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const combo = root.querySelector<HTMLElement>('[data-action="domain-combo"]');
    combo?.click();

    await vi.waitFor(() => {
      expect(document.querySelector('.ctx-menu')).not.toBeNull();
    });

    const selectedItem = document.querySelector('.ctx-item[aria-current="true"]');
    expect(selectedItem).not.toBeNull();
    expect(selectedItem?.textContent).toContain('myblog.com');
    expect(selectedItem?.textContent).toContain('in use');
    // The domain this folder already uses cannot be picked again
    expect(selectedItem?.getAttribute('aria-disabled')).toBe('true');
  });

  it('stays closed on focus with no owned domains; type to open (regression #1 fix)', async () => {
    // With 0 owned domains, focus/click alone does not open the dropdown.
    // The first keystroke opens it.
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const combo = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    combo.click();
    combo.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    // Dropdown stays closed — no owned domains to show
    expect(document.querySelector('.ctx-menu')).toBeNull();

    // First keystroke opens it
    combo.value = 'a';
    combo.dispatchEvent(new Event('input', { bubbles: true }));
    const dropdown = document.querySelector('.ctx-menu');
    expect(dropdown).not.toBeNull();
  });

  it('closes dropdown when clicking outside', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'test.com', source: 'moss', assigned_to: null }],
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    // Open dropdown
    const combo = root.querySelector<HTMLElement>('[data-action="domain-combo"]');
    combo?.click();

    await vi.waitFor(() => {
      expect(document.querySelector('.ctx-menu')).not.toBeNull();
    });

    // Press outside — the shared dismisser closes on mousedown, not click.
    await vi.runAllTimersAsync(); // flush the setTimeout(0) that arms the dismisser
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));

    expect(document.querySelector('.ctx-menu')).toBeNull();
  });

  it('unmount cleans up without errors', async () => {
    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    expect(() => s.unmount()).not.toThrow();
    expect(root.innerHTML).toBe('');
  });
});

// ── Integration tests — domain status polling ─────────────────────

describe('DeploymentSection — domain status polling', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: null, verified: false } });
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  function mockWaitingForDns(firstConfiguredSecondsAgo: number): void {
    const deployedAt = new Date(Date.now() - 60 * 60 * 1000).toISOString();
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://foo.mosspub.com', deployed_at: deployedAt, dns_target: null },
    });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: false, dns_configured_at: null, deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    const firstConfiguredAt = Math.floor((Date.now() - firstConfiguredSecondsAgo * 1000) / 1000);
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: false, cert_ok: false, last_checked: 1000, first_configured_at: firstConfiguredAt },
    });
  }

  it('polls /domains/:host/status every 30s while Waiting for DNS', async () => {
    mockWaitingForDns(6 * 60 * 60); // 6h ago → < 24h

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    // Initial call during mount
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(30_000);
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(30_000);
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(3);

    s.unmount();
  });

  it('does NOT start polling when cert_ok is true', async () => {
    const deployedAt = new Date(Date.now() - 60 * 60 * 1000).toISOString();
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://foo.mosspub.com', deployed_at: deployedAt, dns_target: null },
    });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: true, dns_configured_at: '2024-01-01', deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: true, cert_ok: true, last_checked: 1000, first_configured_at: null },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(60_000);
    // No further polling — still just the initial mount fetch
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);

    s.unmount();
  });

  it('does NOT start polling when first_configured_at is >= 24h old', async () => {
    mockWaitingForDns(30 * 60 * 60); // 30h ago → >= 24h

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(60_000);
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);

    s.unmount();
  });

  it('stops polling when status transitions to cert_ok=true', async () => {
    mockWaitingForDns(6 * 60 * 60);

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);

    // Next tick: cert becomes ok
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: true, cert_ok: true, last_checked: 2000, first_configured_at: Math.floor((Date.now() - 6 * 60 * 60 * 1000) / 1000) },
    });

    await vi.advanceTimersByTimeAsync(30_000);
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(2);

    // Polling should have stopped — no more ticks
    await vi.advanceTimersByTimeAsync(60_000);
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(2);

    s.unmount();
  });

  it('stops polling on unmount', async () => {
    mockWaitingForDns(6 * 60 * 60);

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);

    s.unmount();

    await vi.advanceTimersByTimeAsync(60_000);
    // No further polling after unmount
    expect(mockGetDomainStatusForHost).toHaveBeenCalledTimes(1);
  });
});

// ── Overlay positioning ──────────────────────────────────────────────────────

// ── Polling state-machine tests ────────────────────────────────────
//
// These exercise the interactions between mount retry, exponential
// backoff, and the Page Visibility pause. A helper fires ticks
// deterministically with `vi.useFakeTimers()` so we can assert cadence.

describe('DeploymentSection domain polling', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    _resetAssignableDomainsCache();

    // Host is configured in the domain deployment config; "Waiting for DNS" regime
    // (cert_ok:false, configured within 24h) keeps polling active.
    const firstConfiguredAt = Math.floor((Date.now() - 6 * 60 * 60 * 1000) / 1000);
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: 'x@y.com', verified: true } });
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://foo.mosspub.com', deployed_at: new Date().toISOString() },
    });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: {
        domain: 'mira-vale.example',
        dns_configured: false,
        dns_configured_at: null,
        deploy_method: 'moss',
        last_deployment_url: null,
        last_deployment_at: null,
        dns_target: null,
        site_id: 'my-site',
      },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: false, cert_ok: false, last_checked: 1000, first_configured_at: firstConfiguredAt },
    });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);

    vi.useFakeTimers();
    root = document.createElement('div');
    document.body.appendChild(root);
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => false });
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('when initial domain-status fetch returns null, mount retry kicks in and succeeds', async () => {
    // First call to getDomainStatusForHost fails (mount path); second succeeds.
    mockGetDomainStatusForHost
      .mockResolvedValueOnce({ status: 'error', error: 'boom' })
      .mockResolvedValue({
        status: 'ok',
        data: { dns_ok: false, cert_ok: false, last_checked: 1000,
                first_configured_at: Math.floor((Date.now() - 6 * 60 * 60 * 1000) / 1000) },
      });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    // Let mount-time async work settle.
    await vi.advanceTimersByTimeAsync(0);

    const callsAfterMount = mockGetDomainStatusForHost.mock.calls.length;
    // Advance past the MOUNT_RETRY_DELAY (10s).
    await vi.advanceTimersByTimeAsync(10_100);
    expect(mockGetDomainStatusForHost.mock.calls.length).toBeGreaterThan(callsAfterMount);
  });

  it('waits 30s after one failed poll, 60s after two, and 30s again once one succeeds', async () => {
    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await vi.advanceTimersByTimeAsync(0);
    const baseline = mockGetDomainStatusForHost.mock.calls.length;
    const calls = () => mockGetDomainStatusForHost.mock.calls.length - baseline;

    mockGetDomainStatusForHost
      .mockResolvedValueOnce({ status: 'error', error: 'seta 502' })
      .mockResolvedValueOnce({ status: 'error', error: 'seta 502' });
    await vi.advanceTimersByTimeAsync(30_000);
    expect(calls()).toBe(1);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(calls()).toBe(2);
    await vi.advanceTimersByTimeAsync(59_000);
    expect(calls()).toBe(2);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(calls()).toBe(3);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(calls()).toBe(4);
  });

  it('polling pauses when the tab is hidden and resumes on visibilitychange', async () => {
    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await vi.advanceTimersByTimeAsync(0);
    const baselineCalls = mockGetDomainStatusForHost.mock.calls.length;

    // Simulate the tab going hidden.
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
    document.dispatchEvent(new Event('visibilitychange'));

    // Advance 90s while hidden — normally 3 ticks would fire, but we should see 0.
    await vi.advanceTimersByTimeAsync(90_000);
    expect(mockGetDomainStatusForHost.mock.calls.length).toBe(baselineCalls);

    // Back to visible — next tick should fire within 30s.
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => false });
    document.dispatchEvent(new Event('visibilitychange'));

    await vi.advanceTimersByTimeAsync(30_100);
    expect(mockGetDomainStatusForHost.mock.calls.length).toBeGreaterThan(baselineCalls);
  });
});

describe('DeploymentSection — Caption clickable host', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: null, verified: false } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: null } });
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('without a custom domain, the Domain caption links the published address and says when it was updated', async () => {
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://example.mosspub.com', deployed_at: new Date(Date.now() - 2 * 60 * 60 * 1000).toISOString(), dns_target: null },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const caption = root.querySelector('[data-field="domain"] .moss-field-caption');
    expect(caption).not.toBeNull();
    expect(caption!.textContent).toBe('example.mosspub.com · Updated 2 hours ago');

    const anchor = caption!.querySelector<HTMLAnchorElement>('a[data-action="open-deployed-host"]');
    expect(anchor).not.toBeNull();
    expect(anchor!.textContent).toBe('example.mosspub.com');
    expect(anchor!.classList.contains('moss-link')).toBe(true);
  });
});

// ── Dropdown rendering — price, hint, error ──────────────────────────────────

describe('DeploymentSection — purchase item rendering', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'a@b.com', verified: true } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-site' } });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
    // Default empty suggest responses; overridden per test in typeAndSearch.
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockSuggestDomainsExtended.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  // typeAndSearch uses the NAME_SUGGEST adapter (suggestDomainsFast).
  // Results use the suggest wire format: { lookup, suggestions } with status ('available'/'taken').
  type SuggestData = { lookup: Array<{ domain: string; status: string; price: number | null; currency: string | null }>; suggestions: Array<{ domain: string; status: string; price: number | null; currency: string | null }>; available_count?: number };
  async function typeAndSearch(
    query: string,
    searchResult: { status: 'ok'; data: SuggestData } | { status: 'error'; error: string } | Error,
  ): Promise<HTMLElement> {
    if (searchResult instanceof Error) {
      mockSuggestDomainsFast.mockRejectedValue(searchResult);
    } else {
      mockSuggestDomainsFast.mockResolvedValue(searchResult);
    }

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.value = query;
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    return document.querySelector<HTMLElement>('.ctx-menu')!;
  }

  it('renders backend-supplied price in its currency', async () => {
    const dropdown = await typeAndSearch('foo', {
      status: 'ok',
      data: {
        lookup: [{ domain: 'foo.com', status: 'available', price: 12.34, currency: 'USD' }],
        suggestions: [],
        available_count: 1,
      },
    });

    const item = dropdown.querySelector('.ctx-item');
    expect(item).not.toBeNull();
    const html = item!.outerHTML;
    expect(html).toContain('$12.34');
    // Must not render the bare "available" string as the price label.
    const status = item!.querySelector('.ctx-detail')!;
    expect(status.textContent?.trim()).not.toBe('available');
  });

  it('falls back to bare "available" label when server returns null price (transient registry hiccup)', async () => {
    // The server is expected to always enrich available domains with a price
    // via enrichSearchResultsWithPrices. This test covers the unreachable-in-
    // practice branch: if the price cache is cold or the registry errored,
    // the UI degrades to a usable label rather than showing "undefined".
    const dropdown = await typeAndSearch('foo', {
      status: 'ok',
      data: {
        lookup: [{ domain: 'foo.com', status: 'available', price: null, currency: null }],
        suggestions: [],
        available_count: 1,
      },
    });

    const item = dropdown.querySelector('.ctx-item');
    expect(item).not.toBeNull();
    const status = item!.querySelector('.ctx-detail')!;
    expect(status.textContent).toBe('available');
  });

  it('renders calm hint (no red, no retry) for trailing hyphen input — and does not call suggest commands', async () => {
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.value = 'tide-';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    expect(dropdown).not.toBeNull();

    // Hint row exists
    const hint = dropdown.querySelector('.ctx-hint');
    expect(hint).not.toBeNull();
    expect(hint!.textContent).toContain('Trailing hyphen not allowed');

    // No red error variant, no retry button
    expect(dropdown.querySelector('.ctx-hint--error')).toBeNull();
    expect(dropdown.querySelector('[data-action="retry-search"]')).toBeNull();

    // API was NOT called
    expect(mockSuggestDomainsFast).toHaveBeenCalledTimes(0);
  });

  it('renders server error path as red with retry and no raw JSON leakage', async () => {
    const dropdown = await typeAndSearch('foo', {
      status: 'error',
      error: "Couldn't check that domain. Try again in a moment.",
    });

    const err = dropdown.querySelector('.ctx-hint--error');
    expect(err).not.toBeNull();
    expect(err!.textContent).toContain("Try again in a moment");


    // Retry button present
    const retry = dropdown.querySelector('[data-action="retry-search"]');
    expect(retry).not.toBeNull();

    // Raw noise absent
    const html = dropdown.innerHTML;
    expect(html).not.toContain('API error');
    expect(html).not.toContain('400');
    expect(html).not.toContain('{');
  });
});
