/**
 * deployment-combo.test.ts
 *
 * Integration tests for the domain combo dropdown: search, filtering, section labels,
 * partition, sort, two-phase TLD search, keyboard nav, error row, Escape,
 * click-outside, race-gates, and inline domain reassign confirm/error.
 *
 * Purchase flow (Stripe widget) tests are in deployment-checkout.test.ts.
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
const mockLinkCustomDomain = vi.hoisted(() => vi.fn());
const mockProbeDomain = vi.hoisted(() => vi.fn(async (): Promise<unknown> => ({ status: 'error', error: 'offline' })));
const mockGetDomainCdn = vi.hoisted(() => vi.fn(async (): Promise<unknown> => ({ status: 'error', error: 'offline' })));
// NAME_SUGGEST commands used by the dropdown adapter.
// Default returns empty lookup/suggestions so tests that don't care about
// search results don't hit an undefined return.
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
const mockGetHostingEnvironment = vi.hoisted(() => {
  const f = vi.fn();
  f.mockResolvedValue({ site_suffix: '.mosspub.com', is_production: false, environment: 'staging', site_name: null });
  return f;
});

const mockPaymentWidgetConstructor = vi.hoisted(() => vi.fn());
const mockPaymentWidgetDestroy = vi.hoisted(() => vi.fn());
let mockPaymentWidgetCallbacks: { onSuccess?: (d: string) => void; onCancel?: () => void; onError?: (e: string, r?: boolean) => void } = {};

vi.mock('../../../workflows/domain/domain-payment-widget', () => {
  class DomainPaymentWidget {
    constructor(container: HTMLElement, options: any) {
      mockPaymentWidgetConstructor(container, options);
      mockPaymentWidgetCallbacks = {
        onSuccess: options.onSuccess,
        onCancel: options.onCancel,
        onError: options.onError,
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
      linkCustomDomain: (...a: unknown[]) => mockLinkCustomDomain(...a),
      probeDomain: () => mockProbeDomain(),
      getDomainCdn: () => mockGetDomainCdn(),
      suggestDomainsFast: (...a: unknown[]) => mockSuggestDomainsFast(...a),
      suggestDomainsExtended: (...a: unknown[]) => mockSuggestDomainsExtended(...a),
      saveDomainSelection: (...a: unknown[]) => mockSaveDomainSelection(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      reconcileIdentityEmail: (...a: unknown[]) => mockReconcileIdentityEmail(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
    },
  };
});

import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { DeploymentSection, _resetAssignableDomainsCache } from '../deployment';
import { mountDomainSection, HOSTING_ENV_OK, flushPromises, sectionLabels, menuText, closeOpenMenus } from './test-helpers';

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
  await flushPromises();
  return result;
}

// ── Inline domain reassign confirm/error ───────────────────────────────────────

afterEach(closeOpenMenus);

describe('DeploymentSection — inline domain reassign confirm/error', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: null, verified: false } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: true, url: 'https://my-site.example', deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-site' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: null });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  /** Mount, open the picker with these owned domains, and return the section. */
  async function openPicker(owned: Array<{ host: string; source: string; assigned_to: { id: string } | null }>) {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: owned });
    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    root.querySelector<HTMLElement>('[data-action="domain-combo"]')?.click();
    await vi.waitFor(() => expect(document.querySelector('.ctx-menu')).not.toBeNull());
    return s;
  }
  const rowFor = (host: string) => document.querySelector<HTMLElement>(`[data-action="owned:${host}"]`)!;
  const confirmMenu = () => document.querySelector<HTMLElement>('.ctx-menu');
  const primary = () => document.querySelector<HTMLElement>('[data-action="domain-reassign"]');
  const cancel = () => document.querySelector<HTMLElement>('[data-action="domain-cancel"]');
  const keydown = (key: string) =>
    document.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));

  it.each([null, 'reserved'])('saves an unused name locally before the first push (site %s), with save-only retry', async (site_id) => {
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { site_id, domain: null } });
    mockSaveDomainSelection.mockResolvedValueOnce({ status: 'error', error: 'read only' }).mockResolvedValue({ status: 'ok' });
    const section = await openPicker([{ host: 'mine.org', source: 'moss', assigned_to: null }]);
    rowFor('mine.org').click();
    primary()!.click();
    await vi.waitFor(() => expect(confirmMenu()?.textContent).toContain('read only'));
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { site_id, domain: 'mine.org' } });
    primary()!.click();
    await vi.waitFor(() => expect(root.textContent).toContain('Connects when you publish'));
    expect(mockSaveDomainSelection).toHaveBeenCalledTimes(2);
    expect(mockSaveDomainSelection).toHaveBeenCalledWith('/some/path', 'mine.org');
    expect(mockGetDomainStatusForHost).not.toHaveBeenCalled();
    expect(mockAssignDomain).not.toHaveBeenCalled();
    section.unmount();
    await section.mount(root);
    expect(root.querySelector<HTMLInputElement>('[data-action="domain-combo"]')?.value).toBe('mine.org');
    section.unmount();
  });

  it('a late save failure does not open a retry in the next folder', async () => {
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain: null } });
    let finish!: (value: unknown) => void;
    mockSaveDomainSelection.mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
    const first = await openPicker([{ host: 'mine.org', source: 'moss', assigned_to: null }]);
    rowFor('mine.org').click();
    primary()!.click();
    first.unmount();
    const next = new DeploymentSection('/next');
    await next.mount(root);
    finish({ status: 'error', error: 'stale error' });
    await flushPromises();
    expect(confirmMenu()).toBeNull();
    expect(mockSaveDomainSelection).toHaveBeenCalledExactlyOnceWith('/some/path', 'mine.org');
    next.unmount();
  });

  it('a saved name claimed by another site requires a fresh Switch confirmation', async () => {
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: {
      domain: 'mine.org', site_id: 'my-site', last_deployment_url: 'https://my-site.example',
    } });
    await openPicker([{ host: 'mine.org', source: 'moss', assigned_to: { id: 'other' } }]);
    rowFor('mine.org').click();
    expect(primary()?.textContent).toBe('Switch');
    expect(mockAssignDomain).not.toHaveBeenCalled();
  });

  it('ignores Switch from a detached folder', async () => {
    const first = await openPicker([{ host: 'mine.org', source: 'moss', assigned_to: { id: 'other' } }]);
    expect(mockGetAssignableDomains).toHaveBeenCalledWith('/some/path');
    rowFor('mine.org').click();
    const stale = primary()!;
    first.unmount();
    const next = new DeploymentSection('/next');
    await next.mount(root);
    stale.click();
    expect(mockAssignDomain).not.toHaveBeenCalled();
    next.unmount();
  });

  it('does not authorize a transfer before publish', async () => {
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { site_id: null, domain: null } });
    await openPicker([{ host: 'mine.org', source: 'moss', assigned_to: { id: 'elsewhere' } }]);
    rowFor('mine.org').click();
    primary()!.click();
    expect(confirmMenu()?.textContent).toContain('Publish your site first');
    expect(mockAssignDomain).not.toHaveBeenCalled();
    expect(mockSaveDomainSelection).not.toHaveBeenCalled();
  });

  it('shows pending external DNS after this folder publishes, without starting acceleration', async () => {
    const domain = 'mine.org';
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain, site_id: null } });
    const section = new DeploymentSection('/external');
    await section.mount(root);
    expect(root.textContent).toContain('Connects when you publish');
    const expected = { record_type: 'A', name: '@', value: '203.0.113.9' };
    mockProbeDomain.mockResolvedValueOnce({
      status: 'ok',
      data: { host: domain, records: [{ status: 'missing', expected }], https: { kind: 'silent', reason: 'refused' }, checked_at: 1_770_000_000 },
    });
    mockGetDomainCdn.mockResolvedValueOnce({ status: 'ok', data: { cdn_status: 'disabled', managed: false, records: [] } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { domain, site_id: 's1', deploy_method: 'moss' } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: true } });
    eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { folder: '/other' });
    await flushPromises();
    expect(root.textContent).toContain('Connects when you publish');
    eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { folder: '/external' });
    await vi.waitFor(() => expect(root.textContent).toContain('Finish setting up acceleration'));
    expect(root.textContent).not.toContain('Connects when you publish');
    expect(mockLinkCustomDomain).not.toHaveBeenCalled();
    section.unmount();
  });

  it('keeps an external domain private when Connect precedes publish', async () => {
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false } });
    mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { site_id: null, domain: null } });
    mockSaveDomainSelection.mockResolvedValue({ status: 'ok' });
    await searchRegistered(root);
    document.querySelector<HTMLElement>('[data-action="connect:mine.org"]')!.click();
    primary()!.click();
    await vi.waitFor(() => expect(mockSaveDomainSelection).toHaveBeenCalledWith('/some/path', 'mine.org'));
    expect(mockLinkCustomDomain).not.toHaveBeenCalled();
  });

  it('picking an unassigned domain closes the list and opens a confirm menu (does NOT call assignDomain immediately)', async () => {
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);

    rowFor('myblog.com').click();

    // One menu on screen: the confirmation, not the list under it
    expect(document.querySelectorAll('.ctx-menu').length).toBe(1);
    expect(document.querySelector('[data-action="owned:myblog.com"]')).toBeNull();
    expect(confirmMenu()!.textContent).toContain('myblog.com');
    expect(mockAssignDomain).not.toHaveBeenCalled();
  });

  it('the confirm menu opens with its first answer focused, so Enter confirms', async () => {
    mockAssignDomain.mockResolvedValue({ status: 'ok', data: null });
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();

    expect(document.activeElement).toBe(primary());
    keydown('Enter');

    await vi.waitFor(() => expect(mockAssignDomain).toHaveBeenCalledWith('myblog.com', '/some/path'));
  });

  it('choosing Use in the confirm menu calls assignDomain and refreshes', async () => {
    mockAssignDomain.mockResolvedValue({ status: 'ok', data: null });
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();

    primary()!.click();

    await vi.waitFor(() => expect(mockAssignDomain).toHaveBeenCalledWith('myblog.com', '/some/path'));
    expect(document.querySelector('.ctx-menu')).toBeNull();
  });

  // ── The way in for a domain the user already owns ───────────────────────────
  //
  // A registered domain must not render as an unclickable row that says "taken"
  // and does nothing: that leaves the machinery behind
  // link_custom_domain unreachable from the GUI.

  /** Type a query whose exact match comes back registered. */
  async function searchRegistered(root: HTMLElement): Promise<HTMLInputElement> {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [{ domain: 'mine.org', status: 'taken', price: null, currency: null }],
        suggestions: [],
        available_count: 0,
      },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const input = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();
    input.value = 'mine.org';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();
    return input;
  }

  it('offers to connect a registered domain instead of ending in a dead row', async () => {
    await searchRegistered(root);

    const row = document.querySelector<HTMLElement>('[data-action="connect:mine.org"]')!;
    expect(row.textContent).toBe('Connect mine.org');
    expect(document.querySelector('.ctx-menu [role="menuitem"]')).toBe(row);
    expect(row.getAttribute('role')).toBe('menuitem');
    // Reachable by keyboard, so never inert
    expect(row.getAttribute('aria-disabled')).toBeNull();
  });

  it('offers Connect first where the check gave no answer, and never for a free name', async () => {
    const input = await searchRegistered(root);
    const firstRow = () => document.querySelector('.ctx-menu [role="menuitem"]')?.textContent;
    const type = async (name: string) => {
      input.value = name;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      await vi.advanceTimersByTimeAsync(600);
      await Promise.resolve(); await Promise.resolve();
    };
    mockSuggestDomainsFast.mockResolvedValue({ status: 'error', error: 'offline' });
    await type('www.silent.org');
    expect(firstRow()).toBe('Connect silent.org');

    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'free.org', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    await type('free.org');
    expect(document.querySelector('[data-action^="connect:"]')).toBeNull();
  });

  it('reaches the offer by keyboard and opens its confirm with Enter', async () => {
    const input = await searchRegistered(root);

    // ArrowDown in the search box hands the keyboard to the rows
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
    expect((document.activeElement as HTMLElement).dataset.action).toBe('connect:mine.org');

    keydown('Enter');
    expect(confirmMenu()!.textContent).toContain('mine.org');
    expect(primary()?.textContent).toBe('Connect');
  });

  it('confirming the offer links the domain to this site', async () => {
    mockLinkCustomDomain.mockResolvedValue({ status: 'ok', data: { acceleration_failed: false } });
    await searchRegistered(root);

    document.querySelector<HTMLElement>('[data-action="connect:mine.org"]')!.click();
    primary()!.click();

    await vi.waitFor(() => {
      expect(mockLinkCustomDomain).toHaveBeenCalledWith('mine.org', '/some/path');
    });
    expect(mockAssignDomain).not.toHaveBeenCalled();
  });

  it('shows a connected domain whose acceleration was refused as linked, with the reason beside the link that tries again', async () => {
    const expected = { record_type: 'A', name: '@', value: '203.0.113.9' };
    mockLinkCustomDomain.mockImplementation(async () => {
      const { data } = await mockGetDomainStatus();
      mockGetDomainStatus.mockResolvedValue({ status: 'ok', data: { ...data, domain: 'mine.org', deploy_method: 'moss' } });
      return { status: 'ok', data: { acceleration_failed: true } };
    });
    mockProbeDomain.mockResolvedValueOnce({
      status: 'ok',
      data: { host: 'mine.org', records: [{ status: 'missing', expected }], https: { kind: 'silent', reason: 'refused' }, checked_at: 1_770_000_000 },
    });
    mockGetDomainCdn.mockResolvedValueOnce({ status: 'ok', data: { cdn_status: 'disabled', managed: false, records: [] } });
    await searchRegistered(root);

    document.querySelector<HTMLElement>('[data-action="connect:mine.org"]')!.click();
    primary()!.click();

    await vi.waitFor(() => {
      expect(root.querySelector('.moss-domain-quiet')?.textContent).toBe("Finish setting up acceleration Couldn't start. Try again later.");
    });
    expect(root.querySelector('.moss-domain-ledger')?.textContent).toContain('Linked to your site');
    expect(confirmMenu()).toBeNull();

    mockLinkCustomDomain.mockClear();
    mockLinkCustomDomain.mockResolvedValue({ status: 'ok', data: { acceleration_failed: false } });
    const finish = () => root.querySelector<HTMLButtonElement>('[data-domain-action="quiet"]')!;
    finish().click();
    expect(finish().disabled).toBe(true);
    await vi.waitFor(() => expect(finish().disabled).toBe(false));
    expect(mockLinkCustomDomain.mock.calls).toEqual([['mine.org', '/some/path']]);
    expect(root.querySelector('.moss-domain-quiet')!.textContent).toBe('Finish setting up acceleration');
  });

  it('reports a refused link in the confirm menu, which stays open to retry or cancel', async () => {
    mockLinkCustomDomain.mockResolvedValue({ status: 'error', error: 'Already claimed' });
    await searchRegistered(root);

    document.querySelector<HTMLElement>('[data-action="connect:mine.org"]')!.click();
    primary()!.click();

    await vi.waitFor(() => {
      expect(confirmMenu()?.textContent).toContain('Already claimed');
    });
    expect(confirmMenu()!.querySelector('.ctx-hint--error')).not.toBeNull();
    expect(primary()).not.toBeNull();
    expect(cancel()).not.toBeNull();
  });

  it('choosing Cancel closes the confirm menu without calling assignDomain', async () => {
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();

    cancel()!.click();

    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(mockAssignDomain).not.toHaveBeenCalled();
  });

  it('Escape closes the confirm menu without calling assignDomain', async () => {
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();

    keydown('Escape');

    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(mockAssignDomain).not.toHaveBeenCalled();
  });

  it('Escape and Cancel on the confirm menu return focus to the search box without reopening the list', async () => {
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    const input = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;

    rowFor('myblog.com').click();
    keydown('Escape');
    await flushPromises();
    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(document.activeElement).toBe(input);

    input.blur();
    input.click();
    await vi.waitFor(() => expect(document.querySelector('.ctx-menu')).not.toBeNull());
    rowFor('myblog.com').click();
    cancel()!.click();
    await flushPromises();
    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(document.activeElement).toBe(input);
  });

  it('a second pick while an assign is in flight does not call the command again', async () => {
    mockAssignDomain.mockReturnValue(new Promise(() => {}));
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    const input = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    rowFor('myblog.com').click();
    primary()!.click();
    expect(mockAssignDomain).toHaveBeenCalledTimes(1);
    expect(input.getAttribute('aria-busy')).toBe('true');

    input.blur();
    input.click();
    await vi.waitFor(() => expect(rowFor('myblog.com')).not.toBeNull());
    rowFor('myblog.com').click();

    expect(primary()).toBeNull(); // no second confirmation opened
    expect(mockAssignDomain).toHaveBeenCalledTimes(1);
  });

  it('unmounting closes an open confirm menu', async () => {
    const s = await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();
    expect(primary()).not.toBeNull();
    s.unmount();
    expect(document.querySelector('.ctx-menu')).toBeNull();
  });

  it('the search box names the open menu in aria-controls and drops it on close', async () => {
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    const input = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    const menu = document.querySelector('.ctx-menu')!;
    expect(menu.id).not.toBe('');
    expect(input.getAttribute('aria-controls')).toBe(menu.id);
    expect(input.getAttribute('aria-expanded')).toBe('true');
    keydown('Escape');
    expect(input.hasAttribute('aria-controls')).toBe(false);
    expect(input.getAttribute('aria-expanded')).toBe('false');
  });

  it('an owned unassigned domain gets a soft "Use" answer', async () => {
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();

    expect(confirmMenu()!.textContent).toContain('myblog.com');
    expect(confirmMenu()!.textContent).toContain('for this folder');
    expect(primary()?.textContent).toBe('Use');
    expect(primary()?.classList.contains('danger')).toBe(false);
  });

  it('a domain assigned to another site gets a "Switch" answer (danger) naming the other folder', async () => {
    await openPicker([{ host: 'other.com', source: 'moss', assigned_to: { id: 'other-site' } }]);
    rowFor('other.com').click();

    const text = confirmMenu()!.textContent!;
    expect(text).toContain('other.com');
    expect(text).toContain('to this folder');
    expect(text).toContain('other-site');
    expect(text).toContain('goes back to other-site.');
    expect(primary()?.textContent).toBe('Switch');
    expect(primary()?.classList.contains('danger')).toBe(true);
  });

  it('the already-assigned domain is inert (no confirm menu on click or Enter)', async () => {
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'mine.com', dns_configured: false, dns_configured_at: null, deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-site' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: true, cert_ok: true, last_checked: 1000, first_configured_at: null },
    });
    await openPicker([{ host: 'mine.com', source: 'moss', assigned_to: { id: 'my-site' } }]);

    const row = rowFor('mine.com');
    expect(row.getAttribute('aria-disabled')).toBe('true');
    row.click();

    expect(primary()).toBeNull();
    expect(mockAssignDomain).not.toHaveBeenCalled();
  });

  it('a failed assignDomain reopens the confirm menu with the error on top', async () => {
    mockAssignDomain.mockResolvedValue({ status: 'error', error: 'Domain already taken' });
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();

    primary()!.click();

    await vi.waitFor(() => {
      expect(confirmMenu()?.querySelector('.ctx-hint--error')?.textContent).toContain('Domain already taken');
    });
    // The same answers are on offer, so "Use" doubles as retry
    expect(primary()?.textContent).toBe('Use');
    expect(cancel()).not.toBeNull();
  });

  it('assignDomain throwing is reported the same way', async () => {
    mockAssignDomain.mockRejectedValue(new Error('Network failure'));
    await openPicker([{ host: 'myblog.com', source: 'moss', assigned_to: null }]);
    rowFor('myblog.com').click();

    primary()!.click();

    await vi.waitFor(() => {
      expect(confirmMenu()?.querySelector('.ctx-hint--error')?.textContent).toContain('Network failure');
    });
  });
});

// ── Domain dropdown keyboard navigation ───────────────────────────────────────

describe('Domain dropdown keyboard navigation', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);

    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: null, verified: false } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-site' },
    });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  it('opening dropdown sets aria-expanded="true" on combobox', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'a.com', source: 'moss', assigned_to: null }],
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const combo = root.querySelector<HTMLElement>('[data-action="domain-combo"]');
    expect(combo?.getAttribute('aria-expanded')).toBe('false');

    combo?.click();
    combo?.dispatchEvent(new Event('focus'));
    await vi.waitFor(() => {
      expect(document.querySelector('.ctx-menu')).not.toBeNull();
    });

    expect(combo?.getAttribute('aria-expanded')).toBe('true');
  });

  it('Escape closes the dropdown, reverts value, and sets aria-expanded="false"', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'a.com', source: 'moss', assigned_to: null }],
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    const combo = root.querySelector<HTMLInputElement>('[data-action="domain-combo"]')!;
    combo.click();
    combo.dispatchEvent(new Event('focus'));
    await vi.waitFor(() => {
      expect(document.querySelector('.ctx-menu')).not.toBeNull();
    });

    combo.value = 'something-typed';
    combo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));

    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(combo.getAttribute('aria-expanded')).toBe('false');
    expect(combo.value).toBe('');
  });
});

// ── Spotlight-style domain combo ───────────────────────────────────────────────

describe('DeploymentSection — Spotlight domain combo', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    mockSuggestDomainsFast.mockReset();
    mockSuggestDomainsExtended.mockReset();
    // Default: empty suggest responses so tests that don't care about search
    // results don't hit undefined return values.
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockSuggestDomainsExtended.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockGetAssignableDomains.mockReset();
    mockPaymentWidgetCallbacks = {};
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('combo is an editable input with placeholder and empty value when no custom domain', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    expect(input).toBeTruthy();
    expect(input.tagName).toBe('INPUT');
    expect(input.getAttribute('placeholder')).toBe('Search for a domain');
    expect(input.value).toBe('');
    section.unmount();
    container.remove();
  });

  it('combo shows custom domain as value when configured', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    const { section, container } = await mountDomain({ domain: 'mosspub.com' });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    expect(input.value).toBe('mosspub.com');
    section.unmount();
    container.remove();
  });

  it('opens dropdown on focus and shows owned domains; YOUR DOMAINS label appears only when ≥2 sections present', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [
        { host: 'mosspub.com', assigned_to: null, source: 'moss' },
        { host: 'mira-vale.example', assigned_to: null, source: 'moss' },
      ],
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    expect(dropdown).toBeTruthy();
    const items = dropdown.querySelectorAll('.ctx-item');
    expect(items.length).toBe(2);
    // Single section → no labels
    const labelTexts = sectionLabels();
    expect(labelTexts).not.toContain('YOUR DOMAINS');
    section.unmount();
    container.remove();
  });

  it('shows YOUR DOMAINS label when both owned and purchase sections are visible', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'mosspub.com', assigned_to: null, source: 'moss' }],
    });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'mosspub.net', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.value = 'moss';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    const labelTexts = sectionLabels();
    expect(labelTexts).toContain('YOUR DOMAINS');
    expect(labelTexts).toContain('AVAILABLE TO PURCHASE');
    section.unmount();
    container.remove();
  });

  it('stays closed on focus when user owns 0 domains; dropdown opens on first keystroke', async () => {
    // Regression: focus alone does not open the dropdown when there are no owned domains
    // to show.
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    // Dropdown stays closed — no owned domains to show
    expect(document.querySelector('.ctx-menu')).toBeNull();

    // First keystroke opens the dropdown
    input.value = 'a';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    expect(dropdown).toBeTruthy();
    section.unmount();
    container.remove();
  });

  it('typing filters owned list case-insensitively', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [
        { host: 'mosspub.com', assigned_to: null, source: 'moss' },
        { host: 'mira-vale.example', assigned_to: null, source: 'moss' },
      ],
    });
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.value = 'MIRA';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    const items = document.querySelectorAll<HTMLElement>('.ctx-menu .ctx-item');
    const names = Array.from(items).map(el => el.querySelector('.ctx-label')?.textContent);
    expect(names).toEqual(['mira-vale.example']);
    section.unmount();
    container.remove();
  });

  it('shows section labels only when ≥2 sections are simultaneously visible (owned filtered by query)', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'mosspub.com', assigned_to: null, source: 'moss' }],
    });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    // "mosspub.com" filtered out by "acme" → only AVAILABLE section → no labels
    const labels = sectionLabels();
    expect(labels.length).toBe(0);
    expect(menuText()).toContain('acme.com');
    section.unmount();
    container.remove();
  });

  it('omits AVAILABLE TO PURCHASE label when user owns 0 (bare purchase list)', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 },
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    expect(sectionLabels().length).toBe(0);
    expect(menuText()).toContain('acme.com');
    section.unmount();
    container.remove();
  });

  it('Escape reverts typing and closes dropdown', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    const { section, container } = await mountDomain({ domain: 'mosspub.com' });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.value = 'mutated';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));

    expect(input.value).toBe('mosspub.com');
    expect(document.querySelector('.ctx-menu')).toBeNull();
    section.unmount();
    container.remove();
  });

  it('click-outside reverts typed query back to prior value and closes dropdown', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    const { section, container } = await mountDomain({ domain: 'mosspub.com' });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.value = 'mutated';
    input.dispatchEvent(new Event('input', { bubbles: true }));

    await vi.runAllTimersAsync();

    const outside = document.createElement('div');
    document.body.appendChild(outside);
    outside.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    await Promise.resolve();

    expect(input.value).toBe('mosspub.com');
    expect(document.querySelector('.ctx-menu')).toBeNull();

    outside.remove();
    section.unmount();
    container.remove();
  });

  it('stale search response does not clear the in-flight marker for the newer query', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'mosspub.com', assigned_to: null, source: 'moss' }],
    });

    type SuggestResponse = { status: 'ok'; data: { lookup: []; suggestions: []; available_count: 0 } };
    let resolveAcme: (v: SuggestResponse) => void = () => {};
    const acmePromise = new Promise<SuggestResponse>(r => { resolveAcme = r; });
    let resolveBcde: (v: SuggestResponse) => void = () => {};
    const bcdePromise = new Promise<SuggestResponse>(r => { resolveBcde = r; });
    mockSuggestDomainsFast
      .mockReturnValueOnce(acmePromise)
      .mockReturnValueOnce(bcdePromise);

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(500);

    input.value = 'bcde';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(500);

    resolveAcme({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu');
    // While 'bcde' is in-flight, the UI should still indicate a search is
    // happening — either the 'Searching more TLDs…' hint or the skeleton
    // shimmer rows. The stale 'acme' response must NOT produce a definitive
    // "no results" state. Skeleton loader replaced plain "Searching" text
    // in perf+style(deployment): faster debounce, preconnect, skeleton loader.
    const hasSearchingSignal =
      /searching/i.test(dropdown?.textContent ?? '') ||
      dropdown?.querySelector('.moss-skeleton-row') !== null;
    expect(hasSearchingSignal).toBe(true);

    resolveBcde({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    await Promise.resolve(); await Promise.resolve();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('ArrowDown/ArrowUp navigates owned items; Enter activates focused item', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [
        { host: 'mira-vale.example', assigned_to: null, source: 'moss' },
        { host: 'another.net', assigned_to: null, source: 'moss' },
      ],
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    const key = (k: string) =>
      document.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
    const focusedHost = () => (document.activeElement as HTMLElement).dataset.action;

    // The search box keeps focus until ArrowDown hands the keyboard to the rows
    expect(document.activeElement).toBe(input);
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
    expect(focusedHost()).toBe('owned:mira-vale.example');
    key('ArrowDown');
    expect(focusedHost()).toBe('owned:another.net');
    key('ArrowDown'); // wraps
    expect(focusedHost()).toBe('owned:mira-vale.example');
    key('End');
    expect(focusedHost()).toBe('owned:another.net');
    key('Home');
    expect(focusedHost()).toBe('owned:mira-vale.example');
    key('ArrowUp');
    expect(focusedHost()).toBe('owned:another.net');

    key('Enter');
    await Promise.resolve();
    expect(document.querySelector('[data-action="domain-reassign"]')).toBeTruthy();
    expect(document.querySelector('.ctx-menu')!.textContent).toContain('another.net');

    section.unmount();
    container.remove();
  });

  it('Escape from the rows closes the list and puts focus back in the search box without reopening', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'mira-vale.example', assigned_to: null, source: 'moss' }],
    });
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
    expect(document.activeElement).not.toBe(input);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await flushPromises();

    expect(document.querySelector('.ctx-menu')).toBeNull();
    expect(document.activeElement).toBe(input);
    expect(input.getAttribute('aria-expanded')).toBe('false');

    section.unmount();
    container.remove();
  });

  it('shows "Search failed" row when suggest command rejects', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockRejectedValueOnce(new Error('network'));

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu');
    expect(dropdown?.textContent?.toLowerCase()).toMatch(/search failed/);
    const retryBtn = dropdown?.querySelector<HTMLButtonElement>('[data-action="retry-search"]');
    expect(retryBtn).toBeTruthy();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('retry button re-issues suggest command with the same query', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast
      .mockRejectedValueOnce(new Error('network'))
      .mockResolvedValueOnce({ status: 'ok', data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }], suggestions: [], available_count: 1 } });

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const retryBtn = document.querySelector<HTMLButtonElement>('[data-action="retry-search"]')!;
    expect(retryBtn).toBeTruthy();
    retryBtn.click();
    await Promise.resolve(); await Promise.resolve();

    expect(mockSuggestDomainsFast).toHaveBeenCalledTimes(2);
    const txt = document.querySelector<HTMLElement>('.ctx-menu')?.textContent ?? '';
    expect(txt).toContain('acme.com');
    expect(txt.toLowerCase()).not.toMatch(/search failed/);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('error row clears when the user types a different query', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockRejectedValueOnce(new Error('network'));

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();
    expect(menuText()?.toLowerCase()).toMatch(/search failed/);

    input.value = 'other';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    expect(menuText()?.toLowerCase()).not.toMatch(/search failed/);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  // ── Partitioning, sorting, two-phase TLD search ───────────────────

  it('partitions search results into AVAILABLE and TAKEN sections', async () => {
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'owned.com', assigned_to: null, source: 'moss' }],
    });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [
          { domain: 'acme.com',  status: 'available', price: 12, currency: 'USD' },
          { domain: 'acme.io',   status: 'taken',     price: null, currency: null },
          { domain: 'acme.net',  status: 'available', price: 15, currency: 'USD' },
        ],
        suggestions: [],
        available_count: 2,
      },
    });
    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const labels = sectionLabels();
    const availableIdx = labels.findIndex(l => /available/i.test(l ?? ''));
    const takenIdx = labels.findIndex(l => /taken/i.test(l ?? ''));
    expect(availableIdx).toBeGreaterThanOrEqual(0);
    expect(takenIdx).toBeGreaterThan(availableIdx);

    // The registered domain is an offer, not a dead end: it carries the connect
    // action and is NOT disabled, which is what keeps it keyboard-reachable.
    const takenRow = Array.from(document.querySelectorAll<HTMLElement>('.ctx-item'))
      .find(el => el.textContent?.includes('acme.io'))!;
    expect(takenRow.dataset.action).toBe('connect:acme.io');
    expect(takenRow.getAttribute('aria-disabled')).toBeNull();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('sorts available by price ascending; taken appear after available', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [
          { domain: 'acme.net', status: 'available', price: 20, currency: 'USD' },
          { domain: 'acme.io',  status: 'taken',     price: null, currency: null },
          { domain: 'acme.com', status: 'available', price: 12, currency: 'USD' },
          { domain: 'acme.example', status: 'available', price: 15, currency: 'USD' },
        ],
        suggestions: [],
        available_count: 3,
      },
    });
    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const rows = Array.from(document.querySelectorAll<HTMLElement>('.ctx-item'));
    const hosts = rows.map(el => el.querySelector('.ctx-label')?.textContent);
    expect(hosts).toEqual(['acme.com', 'acme.example', 'acme.net', 'Connect acme.io']);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('triggers extended TLD search when available < 10', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    let resolveExtended!: (v: any) => void;
    const extendedPromise = new Promise(r => { resolveExtended = r; });
    // Fast returns 1 available → availableCount < 10 → triggers extended
    mockSuggestDomainsFast.mockResolvedValueOnce({
      status: 'ok',
      data: {
        lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }],
        suggestions: [],
        available_count: 1,
      },
    });
    mockSuggestDomainsExtended.mockImplementationOnce(() => extendedPromise);
    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const firstHosts = Array.from(document.querySelectorAll('.ctx-label')).map(e => e.textContent);
    expect(firstHosts).toContain('acme.com');
    expect(menuText()?.toLowerCase()).toMatch(/searching more/i);

    resolveExtended({
      status: 'ok',
      data: {
        lookup: [{ domain: 'acme.online', status: 'available', price: 8, currency: 'USD' }],
        suggestions: [],
        available_count: 1,
      },
    });
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    const secondHosts = Array.from(document.querySelectorAll('.ctx-label')).map(e => e.textContent);
    // The row already shown keeps its place; the cheaper one arrives below it.
    expect(secondHosts).toEqual(['acme.com', 'acme.online']);
    expect(menuText()?.toLowerCase()).not.toMatch(/searching more/i);

    expect(mockSuggestDomainsFast).toHaveBeenCalledTimes(1);
    expect(mockSuggestDomainsExtended).toHaveBeenCalledTimes(1);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('does not trigger extended search when popular phase yields 10+ available', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    // 10 available in fast lookup → availableCount >= extendedThreshold (10) → no extended
    const lookupResults = Array.from({ length: 10 }, (_, i) => ({
      domain: `acme${i}.com`, status: 'available' as const, price: 10 + i, currency: 'USD' as const,
    }));
    mockSuggestDomainsFast.mockResolvedValueOnce({
      status: 'ok',
      data: { lookup: lookupResults, suggestions: [], available_count: 10 },
    });
    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    expect(mockSuggestDomainsFast).toHaveBeenCalledTimes(1);
    expect(mockSuggestDomainsExtended).not.toHaveBeenCalled();
    expect(menuText()?.toLowerCase()).not.toMatch(/searching more/i);

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('discards stale extended-phase response when query has moved on', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    let resolveExtended: (v: any) => void = () => {};
    // First fast (acme) → 1 available → triggers extended
    mockSuggestDomainsFast
      .mockResolvedValueOnce({
        status: 'ok',
        data: { lookup: [{ domain: 'acme.com', status: 'available', price: 12, currency: 'USD' }],
                suggestions: [], available_count: 1 },
      })
      // Second fast (bcde) → 1 available (extended for bcde not triggered by test)
      .mockResolvedValueOnce({
        status: 'ok',
        data: { lookup: [{ domain: 'bcde.com', status: 'available', price: 20, currency: 'USD' }],
                suggestions: [], available_count: 1 },
      });
    // Extended for acme — we'll resolve it after bcde has taken over
    mockSuggestDomainsExtended
      .mockImplementationOnce(() => new Promise(r => { resolveExtended = r; }));
    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    input.value = 'bcde';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    resolveExtended({
      status: 'ok',
      data: { lookup: [{ domain: 'acme.online', status: 'available', price: 8, currency: 'USD' }],
              suggestions: [], available_count: 1 },
    });
    await Promise.resolve(); await Promise.resolve();

    const hosts = Array.from(document.querySelectorAll('.ctx-label')).map(e => e.textContent);
    expect(hosts).toContain('bcde.com');
    expect(hosts).not.toContain('acme.online');

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('shows "Searching more TLDs…" hint when popular returns empty but extended is in flight', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    let resolveExtended: (v: any) => void = () => {};
    // Fast returns 0 available → triggers extended (0 < 10)
    mockSuggestDomainsFast.mockResolvedValueOnce({
      status: 'ok',
      data: { lookup: [], suggestions: [], available_count: 0 },
    });
    mockSuggestDomainsExtended.mockImplementationOnce(() => new Promise(r => { resolveExtended = r; }));

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    expect(menuText()?.toLowerCase()).toMatch(/searching more/i);

    resolveExtended({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    await Promise.resolve(); await Promise.resolve();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('shows AVAILABLE TO PURCHASE label when no owned domains but taken results exist', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [
          { domain: 'acme.com', status: 'available', price: 12, currency: 'USD' },
          { domain: 'acme.io',  status: 'taken',     price: null, currency: null },
        ],
        suggestions: [],
        available_count: 1,
      },
    });

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const labels = sectionLabels();
    expect(labels).toContain('AVAILABLE TO PURCHASE');
    expect(labels).toContain('TAKEN');

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('still omits AVAILABLE TO PURCHASE label when 0 owned AND 0 taken (bare purchase list unchanged)', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    mockSuggestDomainsFast.mockResolvedValue({
      status: 'ok',
      data: {
        lookup: [
          { domain: 'acme.com', status: 'available', price: 12, currency: 'USD' },
          { domain: 'acme.net', status: 'available', price: 15, currency: 'USD' },
        ],
        suggestions: [],
        available_count: 2,
      },
    });

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve();

    const labels = sectionLabels();
    expect(labels.length).toBe(0);
    expect(menuText()).toContain('acme.com');
    expect(menuText()).toContain('acme.net');

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });

  it('shows "Searching more TLDs…" between OWNED and TAKEN when no AVAILABLE exists yet', async () => {
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });
    let resolveExtended: (v: any) => void = () => {};
    // Fast returns 0 available, 1 taken → triggers extended (0 < 10)
    mockSuggestDomainsFast.mockResolvedValueOnce({
      status: 'ok',
      data: {
        lookup: [{ domain: 'acme.io', status: 'taken', price: null, currency: null }],
        suggestions: [],
        available_count: 0,
      },
    });
    mockSuggestDomainsExtended.mockImplementationOnce(() => new Promise(r => { resolveExtended = r; }));

    vi.useFakeTimers();
    const { section, container } = await mountDomain({ domain: null });
    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve();

    input.value = 'acme';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await vi.advanceTimersByTimeAsync(600);
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    const text = dropdown.textContent ?? '';
    const hintIdx = text.toLowerCase().indexOf('searching more');
    const acmeIoIdx = text.indexOf('acme.io');
    expect(hintIdx).toBeGreaterThan(-1);
    // Hint must appear BEFORE the registered-domain row (there is no section
    // label here — one section renders unlabelled).
    expect(hintIdx).toBeLessThan(acmeIoIdx);

    // Resolve extended cleanly
    resolveExtended({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    await Promise.resolve(); await Promise.resolve();

    vi.useRealTimers();
    section.unmount();
    container.remove();
  });
});

// ── Email-gate footer link ─────────────────────────────────────────────────────
//
// These tests mount DeploymentSection manually (not via mountDomain) because
// mountDomainSection always overrides identity to verified: true. We need
// unverified state, so we set mocks before mount ourselves.

describe('DeploymentSection — email-gate footer link', () => {
  let container: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    mockSuggestDomainsFast.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockSuggestDomainsExtended.mockResolvedValue({ status: 'ok', data: { lookup: [], suggestions: [], available_count: 0 } });
    mockGetAssignableDomains.mockReset();
    mockPaymentWidgetCallbacks = {};
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: null, dns_configured: false, dns_configured_at: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 's1' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null } });
    mockCheckSubscriptionStatus.mockResolvedValue({ status: 'ok', data: null });
    mockReconcileIdentityEmail.mockResolvedValue(null);
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
    container = document.createElement('div');
    document.body.appendChild(container);
  });

  afterEach(() => {
    vi.useRealTimers();
    container.remove();
  });

  it('shows "Already purchased a domain?" footer link when email is unverified', async () => {
    // Mount manually with unverified identity (mountDomain helper always sets verified: true)
    // With no owned domains, focus alone doesn't open the dropdown (regression #1 fix).
    // Type a character to open it, then verify the footer link appears.
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: null, verified: false } });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    const section = new DeploymentSection('/some/path');
    await section.mount(container);

    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve();
    // Type to open the dropdown (no owned → focus doesn't open)
    input.value = 'a';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    expect(dropdown).toBeTruthy();
    const link = dropdown.querySelector<HTMLElement>('[data-action="focus-email"]')!;
    expect(link).toBeTruthy();
    expect(link.textContent?.toLowerCase()).toMatch(/bought a domain.*sign in/);

    section.unmount();
  });

  it('does NOT show the footer link when email is verified', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: 'a@b.com', verified: true } });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    const section = new DeploymentSection('/some/path');
    await section.mount(container);

    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve();
    // Type to open the dropdown (no owned → focus doesn't open)
    input.value = 'a';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    expect(dropdown).toBeTruthy();
    const link = dropdown.querySelector<HTMLElement>('[data-action="focus-email"]');
    expect(link).toBeNull();

    section.unmount();
  });

  it('clicking the footer link closes dropdown and mounts the inline verify widget', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: null, verified: false } });
    mockGetAssignableDomains.mockResolvedValue({ status: 'ok', data: [] });

    const section = new DeploymentSection('/some/path');
    await section.mount(container);
    // Flush background poll so the section re-renders before we grab DOM references.
    // Without this, flushPromises() would fire later and replace the DOM, making the
    // scrollSpy stub a no-op on the detached old element.
    await flushPromises();

    // jsdom: scrollIntoView is not implemented; stub it on the post-poll element.
    // The link scrolls the purchase-flow slot (where the inline verify mounts).
    const slot = container.querySelector<HTMLElement>('[data-slot="purchase-flow"]')!;
    expect(slot).toBeTruthy();
    const scrollSpy = vi.fn();
    slot.scrollIntoView = scrollSpy;

    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve();
    // Type to open the dropdown (no owned → focus doesn't open)
    input.value = 'a';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await Promise.resolve(); await Promise.resolve();

    const link = document.querySelector<HTMLElement>('[data-action="focus-email"]')!;
    expect(link).toBeTruthy();
    link.click();
    await Promise.resolve();

    expect(scrollSpy).toHaveBeenCalled();
    // Dropdown should be closed
    expect(document.querySelector('.ctx-menu')).toBeNull();
    // The inline verify widget is mounted in the (now visible) purchase slot,
    // with its email input focused.
    expect(slot.hidden).toBe(false);
    const verifyInput = slot.querySelector<HTMLInputElement>('input[type="email"]');
    expect(verifyInput).toBeTruthy();
    expect(document.activeElement).toBe(verifyInput);

    section.unmount();
  });

  it('footer link renders alongside YOUR DOMAINS when email is unverified (owned domains somehow cached)', async () => {
    // Edge case: email unverified but some owned data cached locally. Link should still appear.
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { email: null, verified: false } });
    mockGetAssignableDomains.mockResolvedValue({
      status: 'ok',
      data: [{ host: 'foo.com', assigned_to: null, source: 'moss' }],
    });

    const section = new DeploymentSection('/some/path');
    await section.mount(container);

    const input = container.querySelector<HTMLInputElement>('input[data-action="domain-combo"]')!;
    input.focus();
    input.dispatchEvent(new Event('focus'));
    await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();

    const dropdown = document.querySelector<HTMLElement>('.ctx-menu')!;
    expect(dropdown).toBeTruthy();
    // Owned section rendered
    expect(dropdown.textContent).toContain('foo.com');
    // Footer link also present
    expect(dropdown.querySelector('[data-action="focus-email"]')).toBeTruthy();

    section.unmount();
  });
});
