import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const mockGetIdentity = vi.hoisted(() => vi.fn());
const mockGetDeploymentStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatusForHost = vi.hoisted(() => vi.fn());
const mockGetDomainView = vi.hoisted(() => vi.fn());
const mockResend = vi.hoisted(() => vi.fn());
const mockProbeDomain = vi.hoisted(() => vi.fn().mockResolvedValue({ status: 'error', error: 'offline' }));
const mockCheckSubscriptionStatus = vi.hoisted(() => vi.fn().mockResolvedValue({ status: 'ok', data: null }));
const mockGetHostingEnvironment = vi.hoisted(() => vi.fn());
const mockGetAssignableDomains = vi.hoisted(() => vi.fn().mockResolvedValue({ status: 'ok', data: [] }));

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
      getDomainView: (...a: unknown[]) => mockGetDomainView(...a),
      resendRegistrantVerification: (...a: unknown[]) => mockResend(...a),
      probeDomain: (...a: unknown[]) => mockProbeDomain(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
      getAssignableDomains: (...a: unknown[]) => mockGetAssignableDomains(...a),
    },
  };
});

import { DeploymentSection, _resetAssignableDomainsCache } from '../deployment';
import { HOSTING_ENV_OK, closeOpenMenus } from './test-helpers';

async function flushPromises(): Promise<void> {
  for (let i = 0; i < 12; i++) await Promise.resolve();
}

const CONFIRM = { verification: { state: 'confirm', ends_on: '2027-01-04' } };

afterEach(closeOpenMenus);

describe('DeploymentSection: the registrant verification line', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    _resetAssignableDomainsCache();
    root = document.createElement('div');
    document.body.appendChild(root);
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'ana@example.com', verified: true } });
    mockGetDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null, deployed_at: null, dns_target: null } });
    mockGetDomainStatus.mockResolvedValue({
      status: 'ok',
      data: { domain: 'myblog.com', dns_configured: true, dns_configured_at: '2024-01-01', deploy_method: 'moss', last_deployment_url: null, last_deployment_at: null, dns_target: null, site_id: 'my-blog' },
    });
    mockGetDomainStatusForHost.mockResolvedValue({ status: 'ok', data: { dns_ok: true, cert_ok: true, last_checked: 1000, first_configured_at: null } });
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
    mockGetDomainView.mockResolvedValue({ status: 'ok', data: CONFIRM });
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.removeChild(root);
  });

  async function mount(): Promise<void> {
    await new DeploymentSection('/some/path').mount(root);
    await flushPromises();
  }
  const row = () => root.querySelector('[data-field="domain"]')!;
  const link = () => row().querySelector<HTMLButtonElement>('[data-domain-action="resend-verification"]');

  it('asks the buyer to confirm, and Send again answers before the registrar does', async () => {
    let answer!: (v: unknown) => void;
    mockResend.mockReturnValue(new Promise((r) => { answer = r; }));
    await mount();

    expect(mockGetDomainView).toHaveBeenCalledWith('myblog.com');
    expect(row().textContent).toContain('Confirm your email by Jan 4, 2027 to keep this domain: press the link our registrar sent to ana@example.com.');
    expect(link()?.textContent).toBe('Send again');

    link()!.click();
    await flushPromises();

    expect(mockResend).toHaveBeenCalledWith('myblog.com');
    expect(row().textContent).toContain('Sent again to ana@example.com.');
    expect(link()).toBeNull();

    answer({ status: 'ok', data: null });
    await flushPromises();
    expect(row().textContent).toContain('Sent again to ana@example.com.');
  });

  it('puts the link back when the send fails', async () => {
    mockResend.mockResolvedValue({ status: 'error', error: 'registrar refused' });
    await mount();

    link()!.click();
    await flushPromises();

    expect(row().textContent).toContain('Confirm your email by Jan 4, 2027');
    expect(link()?.textContent).toBe('Send again');
  });

  it('says nothing for a verified domain or a server without the view', async () => {
    mockGetDomainView.mockResolvedValue({ status: 'ok', data: { verification: { state: 'verified', ends_on: null } } });
    await mount();
    expect(link()).toBeNull();
    expect(row().textContent).not.toMatch(/confirm your email/i);

    mockGetDomainView.mockResolvedValue({ status: 'ok', data: { verification: null } });
    await new DeploymentSection('/some/path').mount(root);
    await flushPromises();
    expect(link()).toBeNull();
  });
});
