/**
 * deployment-dropdown.test.ts
 *
 * DOM tests for the picker's groups (plus UX bug fixes):
 *   Layout – EXACT MATCH pinned at top; AVAILABLE shows all items (no cap, scrolls).
 *   Bug fix – Taken creative suggestions filtered from TAKEN section; only taken exact TLDs shown.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

// ── Mocks (must be hoisted before any imports that pull in bindings) ──────────

const mockGetIdentity = vi.hoisted(() => vi.fn());
const mockRequestEmailVerification = vi.hoisted(() => vi.fn());
const mockCheckEmailVerification = vi.hoisted(() => vi.fn());
const mockLinkEmailToIdentity = vi.hoisted(() => vi.fn());
const mockGetDeploymentStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatusForHost = vi.hoisted(() => vi.fn());
const mockGetAssignableDomains = vi.hoisted(() => vi.fn());
const mockAssignDomain = vi.hoisted(() => vi.fn());
const mockSearchDomains = vi.hoisted(() => vi.fn());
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
const mockSaveDomainSelection = vi.hoisted(() => vi.fn());
const mockCheckSubscriptionStatus = vi.hoisted(() => vi.fn());
const mockReconcileIdentityEmail = vi.hoisted(() => vi.fn());
const mockGetMossSetaUrl = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ status: 'ok', data: 'https://api.mosspub.com/' });
  return f;
});
const mockGetHostingEnvironment = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ site_suffix: '.mosspub.com', is_production: true, environment: 'production', site_name: null });
  return f;
});

vi.mock('../../../workflows/domain/domain-payment-widget', () => {
  class DomainPaymentWidget {
    constructor(container: HTMLElement, _options: any) {
      container.innerHTML = '<div data-slot="payment-widget-stub">PaymentWidget</div>';
    }
    destroy() {}
  }
  return { DomainPaymentWidget };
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
      getAssignableDomains: (...a: unknown[]) => mockGetAssignableDomains(...a),
      assignDomain: (...a: unknown[]) => mockAssignDomain(...a),
      searchDomains: (...a: unknown[]) => mockSearchDomains(...a),
      suggestDomainsFast: (...a: unknown[]) => mockSuggestDomainsFast(...a),
      suggestDomainsExtended: (...a: unknown[]) => mockSuggestDomainsExtended(...a),
      saveDomainSelection: (...a: unknown[]) => mockSaveDomainSelection(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      reconcileIdentityEmail: (...a: unknown[]) => mockReconcileIdentityEmail(...a),
      getMossSetaUrl: (...a: unknown[]) => mockGetMossSetaUrl(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
    },
  };
});

import { DeploymentSection, _resetAssignableDomainsCache } from '../deployment';
import { flushPromises, groupLabelled, menuGroups } from './test-helpers';

// ── Shared setup ──────────────────────────────────────────────────────────────

function makeAvailableResult(domain: string, price = 10) {
  return { domain, status: 'available' as const, price, currency: 'USD' };
}

function makeTakenResult(domain: string) {
  return { domain, status: 'taken' as const, price: null, currency: null };
}

/**
 * Mount the section, focus the input, type `query` and flush the debounce so
 * suggestDomainsFast is called. Returns the mounted section + root element.
 */
async function mountAndSearch(
  root: HTMLElement,
  query: string,
  opts?: { ownedDomains?: Array<{ host: string; source: string; assigned_to: null }> },
): Promise<DeploymentSection> {
  const s = new DeploymentSection('/some/path');
  await s.mount(root);
  await flushPromises();

  const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
  input.focus();
  input.dispatchEvent(new Event('focus'));
  await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

  input.value = query;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  // Flush the 250ms debounce inside ComboSearchController
  await vi.advanceTimersByTimeAsync(600);
  await Promise.resolve(); await Promise.resolve();

  return s;
}

// ── Section layout ────────────────────────────────────────────────────────────

describe('deployment: dropdown section layout', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'a@b.com', verified: true } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-site' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockSuggestDomainsExtended.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    root = document.createElement('div');
    document.body.appendChild(root);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  // ── EXACT MATCH pinning ─────────────────────────────────────────────────────

  it('renders EXACT MATCH section above AVAILABLE when exact_match is present', async () => {
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        exact_match: { domain: 'acme.com', status: 'available', price: 15.00, currency: 'USD' },
        lookup: [
          makeAvailableResult('acme.net', 12),
          makeAvailableResult('acme.example', 11),
        ],
        suggestions: [],
        available_count: 3,
      },
    });

    const s = await mountAndSearch(root, 'acme');

    // EXACT MATCH comes before AVAILABLE, and holds the exact domain
    const labels = menuGroups().map(g => g.label);
    expect(labels).toContain('EXACT MATCH');
    expect(labels).toContain('AVAILABLE TO PURCHASE');
    expect(labels.indexOf('EXACT MATCH')).toBeLessThan(labels.indexOf('AVAILABLE TO PURCHASE'));
    expect(groupLabelled('EXACT MATCH')!.names).toEqual(['acme.com']);

    s.unmount();
  });

  it('does NOT render EXACT MATCH section when exact_match is absent', async () => {
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [makeAvailableResult('acme.net', 12)],
        suggestions: [],
        available_count: 1,
      },
    });

    const s = await mountAndSearch(root, 'acme');

    expect(groupLabelled('EXACT MATCH')).toBeUndefined();
    expect(document.querySelector('[data-action="purchase:acme.net"]')).not.toBeNull();

    s.unmount();
  });

  it('exact match domain is excluded from AVAILABLE section (no duplication)', async () => {
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        exact_match: { domain: 'acme.com', status: 'available', price: 15.00, currency: 'USD' },
        // acme.com also appears in the lookup array (server may echo it)
        lookup: [
          makeAvailableResult('acme.com', 15),
          makeAvailableResult('acme.net', 12),
        ],
        suggestions: [],
        available_count: 2,
      },
    });

    const s = await mountAndSearch(root, 'acme');

    // acme.com should only appear once (in exact group), not duplicated in available
    expect(groupLabelled('AVAILABLE TO PURCHASE')!.names).toEqual(['acme.net']);
    expect(groupLabelled('EXACT MATCH')!.names).toEqual(['acme.com']);

    s.unmount();
  });

  it('renders EXACT MATCH label when ≥2 sections are visible', async () => {
    // With exact + available sections both present (3 total: exact + available + taken),
    // labels must appear for all sections.
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'existing.moss.pub', source: 'moss', assigned_to: null }],
    });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        exact_match: { domain: 'exact-query.com', status: 'available', price: 10, currency: 'USD' },
        // Additional available result so there are ≥2 sections (exact + available → 3 with owned)
        lookup: [makeAvailableResult('exact-query.net', 12)],
        suggestions: [],
        available_count: 2,
      },
    });

    const s = await mountAndSearch(root, 'exact-query');

    const labelTexts = menuGroups().map(g => g.label);

    // At least 'EXACT MATCH' should appear as a label (≥2 sections visible)
    expect(labelTexts).toContain('EXACT MATCH');

    s.unmount();
  });

  // ── AVAILABLE (no cap; all items rendered, dropdown scrolls) ────────────────

  it('shows all available items in AVAILABLE (no cap; overflow scrolls)', async () => {
    // 12 available items — all render under AVAILABLE, none in TAKEN
    const lookup = Array.from({ length: 12 }, (_, i) => makeAvailableResult(`acme-${i}.com`, 10 + i));
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup, suggestions: [], available_count: 12 },
    });

    const s = await mountAndSearch(root, 'acme');

    // All 12 items are in the one group — no cap — and nothing spills into TAKEN
    const groups = menuGroups();
    expect(groups.length).toBe(1);
    expect(groups[0].names.length).toBe(12);
    expect(groupLabelled('TAKEN')).toBeUndefined();

    s.unmount();
  });

  it('shows all available results in AVAILABLE when few results (no TAKEN section for overflow)', async () => {
    // Exactly 8 results — all in AVAILABLE, TAKEN only if there are taken domains
    const lookup = Array.from({ length: 8 }, (_, i) => makeAvailableResult(`pick-${i}.com`, 12));
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup, suggestions: [], available_count: 8 },
    });

    const s = await mountAndSearch(root, 'pick');

    const groups = menuGroups();
    expect(groups.length).toBe(1);
    expect(groups[0].names.length).toBe(8);
    expect(groupLabelled('TAKEN')).toBeUndefined();

    s.unmount();
  });

  // ── Taken creative suggestion filter ─────────────────────────────────────────

  it('filters out taken creative suggestions, keeps taken exact TLD lookups', async () => {
    // lookup: exact TLD availability — both taken; user implicitly asked about these
    // suggestions: one available creative variant (keep), one taken creative variant (filter out)
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [
          makeTakenResult('test123.com'),
          makeTakenResult('test123.io'),
        ],
        suggestions: [
          makeAvailableResult('test123hub.com', 14),
          makeTakenResult('globaltest123.org'),
        ],
        available_count: 1,
      },
    });

    const s = await mountAndSearch(root, 'test123');

    // AVAILABLE group: only the available creative suggestion (test123hub.com)
    expect(groupLabelled('AVAILABLE TO PURCHASE')!.names).toEqual(['test123hub.com']);

    // TAKEN group: only the two taken exact TLD lookups — globaltest123.org is filtered
    expect(groupLabelled('TAKEN')!.names).toEqual(['Connect test123.com', 'Connect test123.io']);
    expect(document.querySelector('.ctx-menu')!.textContent).not.toContain('globaltest123.org');

    s.unmount();
  });

  it('all four groups render, in order, each led by its label', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'mine.moss.pub', source: 'moss', assigned_to: null }],
    });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        exact_match: { domain: 'mine.com', status: 'available', price: 10, currency: 'USD' },
        lookup: [
          makeAvailableResult('mine.net', 11),
          makeTakenResult('mine.org'),
        ],
        suggestions: [],
        available_count: 2,
      },
    });

    const s = await mountAndSearch(root, 'mine');

    // All four groups are present, in order, each led by its label
    expect(menuGroups().map(g => g.label)).toEqual(['YOUR DOMAINS', 'EXACT MATCH', 'AVAILABLE TO PURCHASE', 'TAKEN']);

    s.unmount();
  });
});

// ── Skeleton loader rows ──────────────────────────────────────────────────────

describe('deployment: skeleton loader during popular-inflight', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'a@b.com', verified: true } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-site' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    root = document.createElement('div');
    document.body.appendChild(root);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('shows skeleton rows during popular-inflight before any results', async () => {
    // Mount with a remote mock that never resolves, so state stays popular-inflight
    mockSuggestDomainsFast.mockReturnValue(new Promise(() => {})); // never resolves
    mockSuggestDomainsExtended.mockReturnValue(new Promise(() => {}));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    // Advance past the debounce so the search fires (but never resolves)
    await vi.advanceTimersByTimeAsync(300);
    await Promise.resolve(); await Promise.resolve();

    // 3 skeleton rows should be in the dropdown
    const skeletonRows = document.querySelectorAll('.moss-skeleton-row');
    expect(skeletonRows.length).toBe(3);

    s.unmount();
  });
});

// ── Adapter-level filter integration test ────────────────────────────────────

describe('deployment: adapter drops taken creative suggestions before reaching render', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'a@b.com', verified: true } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-site' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    root = document.createElement('div');
    document.body.appendChild(root);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('adapter drops taken creative suggestions before they reach the controller', async () => {
    // Mock commands.suggestDomainsFast to return a raw NAME_SUGGEST payload:
    //   lookup: two taken exact TLDs — user implicitly asked about these, keep them
    //   suggestions: one available creative variant (keep) + one taken creative variant (drop)
    // The adapter closure in handleComboFocus filters suggestions to available-only
    // before handing to ComboSearchController / render. This test exercises the real
    // adapter closure, not a pre-filtered mock — so the filter is genuinely invoked.
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [
          { domain: 'test123.com', status: 'taken', price: null, currency: null },
          { domain: 'test123.io', status: 'taken', price: null, currency: null },
        ],
        suggestions: [
          { domain: 'test123hub.com', status: 'available', price: 10, currency: 'USD' },
          { domain: 'globaltest123.org', status: 'taken', price: null, currency: null },
        ],
        available_count: 1,
      },
    });

    const s = await mountAndSearch(root, 'test123');

    // AVAILABLE group must contain the one available creative suggestion
    expect(groupLabelled('AVAILABLE TO PURCHASE')!.names).toEqual(['test123hub.com']);

    // TAKEN group must contain the two taken exact TLD lookups
    expect(groupLabelled('TAKEN')!.names).toEqual(['Connect test123.com', 'Connect test123.io']);

    // The taken creative suggestion must NOT appear anywhere in the DOM —
    // it was filtered at the adapter before reaching the controller or render.
    expect(document.body.innerHTML).not.toContain('globaltest123.org');

    s.unmount();
  });
});
