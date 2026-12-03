/**
 * deployment-focus.test.ts
 *
 * DOM tests: the dropdown opens on focus only when owned domains exist.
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
    },
  };
});

import { DeploymentSection, _resetAssignableDomainsCache } from '../deployment';

describe('deployment: dropdown trigger', () => {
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

    root = document.createElement('div');
    document.body.appendChild(root);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('stays closed when input is focused with no owned domains and empty query', async () => {
    // Regression #1: with no owned domains, bare focus must NOT open the dropdown.
    // The dropdown only opens on the first keystroke.
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    expect(input).toBeTruthy();

    input.focus();
    input.dispatchEvent(new Event('focus'));
    // Wait for all async work (fetchOwned, etc.) to settle
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    // The dropdown must stay closed — no owned domains to show on focus
    expect(document.querySelector('.ctx-menu')).toBeNull();

    s.unmount();
  });

  it('opens dropdown on focus when owned domains exist', async () => {
    // With at least one owned domain, focusing the input should immediately open
    // the dropdown showing the YOUR DOMAINS section.
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'existing.moss.pub', source: 'moss', assigned_to: null }],
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    expect(input).toBeTruthy();

    input.focus();
    input.dispatchEvent(new Event('focus'));
    // Wait for fetchOwned to complete and renderDropdown to run
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    expect(document.querySelector('.ctx-menu')).not.toBeNull();

    s.unmount();
  });

  it('opens dropdown and re-runs search when input has a value on focus', async () => {
    // User bug: clicking back into a filled input should surface search results
    // for the existing value, not just the owned list (or nothing).
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    expect(input).toBeTruthy();

    // Simulate: user typed 'example.com', then blurred, then clicked back in
    input.value = 'example.com';

    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    // Dropdown should open because currentValue is non-empty
    expect(document.querySelector('.ctx-menu')).not.toBeNull();

    // Confirm a search was triggered for the pre-filled value
    // (suggestDomainsFast is called by setQuery after the debounce)
    await vi.advanceTimersByTimeAsync(300);
    await Promise.resolve(); await Promise.resolve();
    expect(mockSuggestDomainsFast).toHaveBeenCalledWith('example.com');

    s.unmount();
  });

  it('opens dropdown on first keystroke even when focus did not open it (no owned)', async () => {
    // When the user starts typing without owned domains, the dropdown should
    // open on the first non-empty input event.
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const input = root.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    // Confirm still closed
    expect(document.querySelector('.ctx-menu')).toBeNull();

    // First keystroke should open
    input.value = 'a';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    // Synchronous flag flip — dropdown element should appear immediately
    expect(document.querySelector('.ctx-menu')).not.toBeNull();

    s.unmount();
  });
});
