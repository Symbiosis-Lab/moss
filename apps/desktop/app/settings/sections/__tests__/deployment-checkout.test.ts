/**
 * deployment-checkout.test.ts
 *
 * Purchase flow tests: purchase-flow slot presence, clicking a purchasable row,
 * mounting the Stripe payment widget, unverified-email guard, successful purchase,
 * and cancel/dismiss flow.
 *
 * Combo/search tests are in deployment-combo.test.ts.
 * Caption/field rendering tests are in deployment-domain.test.ts.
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
// NAME_SUGGEST commands used by the combo adapter.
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
const mockGetLastRegistrant = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ status: 'ok', data: null });
  return f;
});
const mockGetHostingEnvironment = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ site_suffix: '.mosspub.com', is_production: false, environment: 'staging', site_name: null });
  return f;
});

const mockPaymentWidgetConstructor = vi.hoisted(() => vi.fn());
const mockPaymentWidgetDestroy = vi.hoisted(() => vi.fn());
let mockPaymentWidgetCallbacks: { onSuccess?: (d: string, error?: string) => void; onCancel?: () => void; onError?: (e: string, r?: boolean) => void; onProcessing?: (on: boolean) => void } = {};

vi.mock('../../../workflows/domain/domain-payment-widget', () => {
  class DomainPaymentWidget {
    constructor(container: HTMLElement, options: any) {
      mockPaymentWidgetConstructor(container, options);
      mockPaymentWidgetCallbacks = {
        onSuccess: options.onSuccess,
        onCancel: options.onCancel,
        onError: options.onError,
        onProcessing: options.onProcessing,
      };
      container.innerHTML = '<div data-slot="payment-widget-stub">PaymentWidget</div>';
    }
    destroy() { mockPaymentWidgetDestroy(); }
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
      suggestDomainsFast: (...a: unknown[]) => mockSuggestDomainsFast(...a),
      suggestDomainsExtended: (...a: unknown[]) => mockSuggestDomainsExtended(...a),
      saveDomainSelection: (...a: unknown[]) => mockSaveDomainSelection(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      reconcileIdentityEmail: (...a: unknown[]) => mockReconcileIdentityEmail(...a),
      getLastRegistrant: (...a: unknown[]) => mockGetLastRegistrant(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
    },
  };
});

import { DeploymentSection, _resetAssignableDomainsCache } from '../deployment';
import { mountDomainSection, HOSTING_ENV_OK, flushPromises } from './test-helpers';

/** Mount with a verified identity (email: 'a@b.com', verified: true). */
async function mountDomain(opts?: { domain?: string | null }) {
  mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
  mockReconcileIdentityEmail.mockResolvedValue(null);
  const result = await mountDomainSection(DeploymentSection, {
    mockGetIdentity,
    mockGetDeploymentStatus,
    mockGetDomainStatus,
    mockGetDomainStatusForHost,
    mockGetHostingEnvironment,
  }, opts);
  // Flush the background network poll (runInitialPoll) so the section's
  // post-poll re-render completes before the test starts interacting.
  await flushPromises();
  return result;
}

// ── Purchase flow expansion slot ───────────────────────────────────────────────

describe('DeploymentSection — purchase flow expansion slot', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    mockPaymentWidgetCallbacks = {};
    root = document.createElement('div');
    document.body.appendChild(root);

    // Default mocks: unverified, no deployment
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: null, verified: false } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: null } });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockSuggestDomainsExtended.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('renders a hidden purchase-flow slot in the domain field body on mount', async () => {
    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const slot = root.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    expect(slot).not.toBeNull();
    expect(slot?.hidden).toBe(true);
  });

  it('purchase flow slot exists and is hidden by default', async () => {
    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    const slot = root.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    expect(slot?.hidden).toBe(true);
  });

  it('unmount cleans up without errors even if purchase flow never opened', async () => {
    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    // Unmount — should not throw
    expect(() => s.unmount()).not.toThrow();
    expect(root.innerHTML).toBe('');
  });

  it('clicking a purchasable domain row opens the purchase flow (verify hint for unverified user)', async () => {
    // Default beforeEach: unverified user
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'new-domain.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);

    // Type to trigger the debounced search (no owned domains → focus doesn't open dropdown)
    const combo = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]');
    combo?.focus();
    combo?.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    // Type to trigger the debounced search
    combo!.value = 'new-domain.com';
    combo!.dispatchEvent(new Event('input', { bubbles: true }));

    // Advance timers past the 500ms debounce
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve();
    await Promise.resolve();

    // Wait for a purchase item to appear
    await vi.waitFor(() => {
      const items = document.querySelectorAll('[data-action^="purchase:"]');
      expect(items.length).toBeGreaterThan(0);
    });

    // Click the purchase item
    const purchaseItem = document.querySelector<HTMLElement>('[data-action^="purchase:"]');
    purchaseItem?.click();
    await Promise.resolve();

    // Dropdown should close
    expect(document.querySelector('.ctx-menu')).toBeNull();

    // purchase-flow slot should become visible (startCheckout called synchronously)
    const slot = root.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    expect(slot).not.toBeNull();
    expect(slot?.hidden).toBe(false);

    // Unverified user → shows verify hint, NOT a payment widget
    expect(slot?.textContent?.toLowerCase()).toMatch(/sign this folder in/);
  });
});

// ── Stripe payment widget integration ─────────────────────────────────────────

describe('DeploymentSection — Stripe payment widget', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    mockPaymentWidgetCallbacks = {};
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockSuggestDomainsFast.mockReset();
    mockSuggestDomainsExtended.mockReset();
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockSuggestDomainsExtended.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockGetAssignableDomains.mockReset();
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('clicking a purchasable row mounts the Stripe payment widget in the purchase-flow slot', async () => {
    // mountDomain sets verified: true — use it directly (email: 'a@b.com', verified: true)
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:acme.com')!;
    expect(purchaseRow).toBeTruthy();
    purchaseRow.click();

    // Wait for the dynamic import to resolve and widget to mount
    await vi.waitFor(() => {
      expect(mockPaymentWidgetConstructor).toHaveBeenCalledTimes(1);
    });

    const [, opts] = mockPaymentWidgetConstructor.mock.calls[0];
    expect(opts.domain).toBe('acme.com');
    expect(opts.price).toBe(12);
    expect(opts.currency).toBe('USD');
    expect(opts.verifiedEmail).toBe('a@b.com');

    // Widget mounted in the purchase-flow slot, NOT a second combo
    const slot = container.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    expect(slot?.hidden).toBe(false);
    expect(slot?.querySelector('[data-slot="payment-widget-stub"]')).toBeTruthy();
    // No second DomainComboInput rendered
    expect(slot?.querySelectorAll('input[data-action="domain-combo"]').length).toBe(0);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('clicking purchasable with unverified email shows an inline error (no widget mount)', async () => {
    // Override identity to unverified BEFORE mounting
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: null, verified: false } });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    // Mount manually (not via mountDomain helper which overrides identity to verified)
    const container = document.createElement('div');
    document.body.appendChild(container);
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 's1' },
    });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    const section = new DeploymentSection('/some/path');
    await section.mount(container);

    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:acme.com')!;
    expect(purchaseRow).toBeTruthy();
    purchaseRow.click();
    await Promise.resolve(); await Promise.resolve();

    expect(mockPaymentWidgetConstructor).not.toHaveBeenCalled();
    const slot = container.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    expect(slot?.hidden).toBe(false);
    expect(slot?.textContent?.toLowerCase()).toMatch(/sign this folder in/);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it.each(['save', 'cancel'])('keeps a registered purchase on reopen until %s', async action => {
    // mountDomain sets verified: true (email: 'a@b.com')
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    mockSaveDomainSelection.mockResolvedValue({ status: 'ok', data: null });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:acme.com')!;
    purchaseRow.click();

    // Wait for dynamic import and widget instantiation
    await vi.waitFor(() => {
      expect(mockPaymentWidgetCallbacks.onSuccess).toBeTruthy();
    });

    mockPaymentWidgetCallbacks.onSuccess!('acme.com', 'read only');
    expect(document.querySelector('.ctx-menu')?.textContent).toContain('acme.com is registered');
    expect(document.querySelector('.ctx-menu')?.textContent).toContain('read only');
    section.unmount();
    await section.mount(container);
    expect(document.querySelector('.ctx-menu')?.textContent).toContain('acme.com is registered');
    expect(mockPaymentWidgetConstructor).toHaveBeenCalledTimes(1);
    const button = action === 'save' ? 'domain-reassign' : 'domain-cancel';
    document.querySelector<HTMLElement>(`[data-action="${button}"]`)!.click();
    await vi.advanceTimersByTimeAsync(0);
    if (action === 'save') expect(mockSaveDomainSelection).toHaveBeenCalledExactlyOnceWith(expect.any(String), 'acme.com');
    else expect(mockSaveDomainSelection).not.toHaveBeenCalled();
    section.unmount();
    await section.mount(container);
    expect(document.querySelector('.ctx-menu')).toBeNull();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('cancelling checkout unmounts the payment widget and hides the slot', async () => {
    // mountDomain sets verified: true (email: 'a@b.com')
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:acme.com')!;
    purchaseRow.click();

    // Wait for dynamic import and widget instantiation
    await vi.waitFor(() => {
      expect(mockPaymentWidgetCallbacks.onCancel).toBeTruthy();
    });

    mockPaymentWidgetCallbacks.onCancel!();
    await Promise.resolve();

    expect(mockPaymentWidgetDestroy).toHaveBeenCalled();
    const slot = container.querySelector<HTMLElement>('[data-slot="purchase-flow"]');
    expect(slot?.hidden).toBe(true);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  // A buyer picked one name, changed the search to another without picking it,
  // and paid: the open checkout charged the first name.
  it('changing the search after a pick cancels the open checkout, so paying buys the name picked next', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockImplementation(async (q: string) => {
      const domain = q.startsWith('second') ? 'second-pick.example' : 'first-pick.example';
      return { status: 'ok', data: { lookup: [{ domain, status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 } };
    });
    mockSaveDomainSelection.mockResolvedValue({ status: 'ok', data: null });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    const search = async (value: string) => {
      input.focus();
      input.dispatchEvent(new Event('focus'));
      await Promise.resolve();
      input.value = value;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      await vi.advanceTimersByTimeAsync(600);
      await Promise.resolve(); await Promise.resolve();
    };
    const pick = (domain: string) => {
      const row = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
        .find(el => el.dataset.action === `purchase:${domain}`);
      expect(row).toBeTruthy();
      row!.click();
    };

    await search('first-pick');
    pick('first-pick.example');
    await vi.waitFor(() => expect(mockPaymentWidgetConstructor).toHaveBeenCalledTimes(1));
    expect(mockPaymentWidgetConstructor.mock.calls[0][1].domain).toBe('first-pick.example');

    const stale = mockPaymentWidgetCallbacks.onSuccess!;
    await search('second-pick');

    // The first name's checkout (and with it its payment intent) is gone.
    expect(mockPaymentWidgetDestroy).toHaveBeenCalledTimes(1);
    const slot = container.querySelector<HTMLElement>('[data-slot="purchase-flow"]')!;
    expect(slot.hidden).toBe(true);
    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(false);

    pick('second-pick.example');
    await vi.waitFor(() => expect(mockPaymentWidgetConstructor).toHaveBeenCalledTimes(2));
    expect(mockPaymentWidgetConstructor.mock.calls[1][1].domain).toBe('second-pick.example');

    stale('first-pick.example', 'stale error');
    expect(slot.hidden).toBe(false);
    expect(document.body.textContent).not.toContain('stale error');
    mockPaymentWidgetCallbacks.onSuccess!('second-pick.example');
    await Promise.resolve(); await Promise.resolve();
    expect(mockSaveDomainSelection).not.toHaveBeenCalled();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it.each([null, 'read only'])('locks search through teardown until payment settles (save error %s)', async saveError => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'first-pick.example', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    mockSaveDomainSelection.mockResolvedValue({ status: 'ok', data: null });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();
    input.value = 'first-pick';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();
    Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:first-pick.example')!.click();
    await vi.waitFor(() => expect(mockPaymentWidgetCallbacks.onProcessing).toBeTruthy());

    // Buy pressed; the charge is in flight.
    mockPaymentWidgetCallbacks.onProcessing!(true);
    expect(input.readOnly).toBe(true);

    // Neither a keystroke that reaches the handler anyway nor a click back into
    // the box tears the checkout down or offers another name.
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.blur();
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(600);
    expect(mockPaymentWidgetDestroy).not.toHaveBeenCalled();
    expect(document.querySelector('[data-action^="purchase:"]')).toBeNull();
    expect(container.querySelector<HTMLElement>('[data-slot="purchase-flow"]')!.hidden).toBe(false);

    // A status refresh mid-payment redraws the domain row; the new box is locked too.
    await (section as unknown as { refresh(): Promise<void> }).refresh();
    expect(container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!.readOnly).toBe(true);

    section.unmount();
    if (!saveError) {
      await section.mount(container);
      expect(container.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!.readOnly).toBe(true);
    }
    mockPaymentWidgetCallbacks.onSuccess!('first-pick.example', saveError ?? undefined);
    if (saveError) await section.mount(container);
    await vi.waitFor(() => expect(container.querySelector<HTMLInputElement>('[data-action="domain-combo"]')?.readOnly).toBe(false));
    if (saveError) expect(document.body.textContent).toContain(saveError);
    expect(mockSaveDomainSelection).not.toHaveBeenCalled();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('a declined card unlocks the search again', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'first-pick.example', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();
    input.value = 'first-pick';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();
    Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:first-pick.example')!.click();
    await vi.waitFor(() => expect(mockPaymentWidgetCallbacks.onProcessing).toBeTruthy());

    mockPaymentWidgetCallbacks.onProcessing!(true);
    mockPaymentWidgetCallbacks.onProcessing!(false);
    expect(input.readOnly).toBe(false);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('reopening the picker without a new pick keeps the open checkout and its name', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'first-pick.example', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();
    input.value = 'first-pick';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();
    Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:first-pick.example')!.click();
    await vi.waitFor(() => expect(mockPaymentWidgetConstructor).toHaveBeenCalledTimes(1));

    // Twice into the picker and out again, picking nothing.
    for (let i = 0; i < 2; i++) {
      input.blur();
      input.focus();
      input.dispatchEvent(new Event('focus'));
      await vi.advanceTimersByTimeAsync(600);
      await Promise.resolve(); await Promise.resolve();
      document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
      await Promise.resolve();
    }

    expect(mockPaymentWidgetDestroy).not.toHaveBeenCalled();
    expect(mockPaymentWidgetConstructor.mock.calls[0][1].domain).toBe('first-pick.example');
    expect(input.value).toBe('first-pick.example');
    const slot = container.querySelector<HTMLElement>('[data-slot="purchase-flow"]')!;
    expect(slot.hidden).toBe(false);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  // ── 3A: selected domain persists in pill input during purchase flow ─────────

  it('keeps selected domain in pill input and marks pending-purchase when clicking available', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'tide-um.example', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'tide-um';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:tide-um.example')!;
    expect(purchaseRow).toBeTruthy();
    purchaseRow.click();

    // Immediately after click: pill input shows the full selected host
    // (not reverted by closeDropdown) and carries the pending-purchase hook.
    expect(input.value).toBe('tide-um.example');
    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(true);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('drops pending-purchase class and reverts input on cancel', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'tide-um.example', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'tide-um';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:tide-um.example')!;
    purchaseRow.click();

    // Wait for widget instantiation (dynamic import)
    await vi.waitFor(() => {
      expect(mockPaymentWidgetCallbacks.onCancel).toBeTruthy();
    });

    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(true);
    expect(input.value).toBe('tide-um.example');

    // User cancels the checkout
    mockPaymentWidgetCallbacks.onCancel!();
    await Promise.resolve();

    // Class dropped; input reverted to committed host (empty here — no prior domain)
    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(false);
    expect(input.value).toBe('');

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('drops pending-purchase class and reverts input on payment error', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'tide-um.example', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'tide-um';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:tide-um.example')!;
    purchaseRow.click();

    // Wait for widget instantiation (dynamic import)
    await vi.waitFor(() => {
      expect(mockPaymentWidgetCallbacks.onError).toBeTruthy();
    });

    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(true);
    expect(input.value).toBe('tide-um.example');

    // Payment fails — widget fires onError
    mockPaymentWidgetCallbacks.onError!('Card declined', false);
    await Promise.resolve();

    // Class dropped; input reverted to committed host (empty here — no prior domain)
    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(false);
    expect(input.value).toBe('');

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });
});

// ── Inline verify gate → checkout re-entry ────────────────────────────────────
//
// The unverified purchase path mounts the shared inline email-verify widget in
// the purchase slot; on success onInlineVerified() must transition the flow
// state out of email-gate AND re-enter startCheckout with the stashed
// {host, price, currency}. A regression here wedges the flow in email-gate
// while the suite stays green — these tests pin the re-entry contract.

describe('DeploymentSection — inline verify gate re-entry', () => {
  let container: HTMLElement;
  let section: DeploymentSection;

  beforeEach(async () => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    mockPaymentWidgetCallbacks = {};
    container = document.createElement('div');
    document.body.appendChild(container);

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: null, verified: false } });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    mockSuggestDomainsExtended.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 's1' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
    mockGetLastRegistrant.mockResolvedValue({ status: 'error', error: 'none' });

    section = new DeploymentSection('/some/path');
    await section.mount(container);
    await flushPromises();
  });

  afterEach(() => {
    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  /** Search for acme.com and click its purchase row → inline gate mounts. */
  async function openGate(): Promise<HTMLElement> {
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();
    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const purchaseRow = Array.from(document.querySelectorAll<HTMLElement>('[data-action^="purchase:"]'))
      .find(el => el.dataset.action === 'purchase:acme.com')!;
    expect(purchaseRow).toBeTruthy();
    purchaseRow.click();
    await Promise.resolve(); await Promise.resolve();

    const slot = container.querySelector<HTMLElement>('[data-slot="purchase-flow"]')!;
    expect(slot.hidden).toBe(false);
    expect(slot.querySelector('[data-slot="email-verify"]')).toBeTruthy();
    expect(mockPaymentWidgetConstructor).not.toHaveBeenCalled();
    return slot;
  }

  it('completing inline verification re-enters checkout with the stashed selection', async () => {
    const slot = await openGate();
    mockRequestEmailVerification.mockResolvedValue({ status: 'ok', data: null });
    mockCheckEmailVerification.mockResolvedValue({ status: 'ok', data: { status: 'verified' } });
    mockLinkEmailToIdentity.mockResolvedValue({ status: 'ok' });

    const emailInput = slot.querySelector<HTMLInputElement>('input[type="email"]')!;
    emailInput.value = 'buyer@example.com';
    slot.querySelector<HTMLButtonElement>('[data-action="verify"]')!.click();
    // request flow (pubkey → send) is async; flush before the poll tick
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
    await vi.advanceTimersByTimeAsync(3000);

    await vi.waitFor(() => {
      expect(mockPaymentWidgetConstructor).toHaveBeenCalledTimes(1);
    });
    const [, opts] = mockPaymentWidgetConstructor.mock.calls[0];
    expect(opts.domain).toBe('acme.com');
    expect(opts.price).toBe(12);
    expect(opts.currency).toBe('USD');
    expect(opts.verifiedEmail).toBe('buyer@example.com');
    // The gate widget is gone; the payment widget owns the slot.
    expect(slot.querySelector('[data-slot="email-verify"]')).toBeNull();
  });

  it('cancelling the inline gate closes the slot and reverts the pending pill', async () => {
    const slot = await openGate();
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(true);

    slot.querySelector<HTMLButtonElement>('[data-action="cancel-verify-flow"]')!.click();
    await Promise.resolve();

    expect(slot.hidden).toBe(true);
    expect(slot.querySelector('[data-slot="email-verify"]')).toBeNull();
    expect(mockPaymentWidgetConstructor).not.toHaveBeenCalled();
    expect(input.classList.contains('moss-pill-input--pending-purchase')).toBe(false);
    expect(input.value).toBe('');
  });
});
