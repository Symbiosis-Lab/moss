/**
 * Tests for the site-scoped Re-verify affordance on the Deployment tab.
 *
 * There is no standing Email row anymore (local-first: verification UI only
 * appears where an action needs it). Once a site is deployed, the identity
 * fact lives as the Host caption's second line: "{email}" while the folder is
 * signed in, "{email} · signed out · sign in to {url}" once its site has signed
 * it out. That link opens a modal that sends this folder a sign-in link. Signing
 * in revokes nothing elsewhere, and nothing may say it does.
 *
 * Covers:
 *   - line-2 visibility gating (deployed + moss-hosted + identity has email)
 *   - site URL resolution (custom domain substitution)
 *   - modal open + Send calls requestReverify with the address
 *   - revoked-state rendering on the caption line
 *   - Copy avoids em-dashes
 *
 * The inline verification widget itself (input → waiting → verified states)
 * is covered by app/shared/ui/__tests__/email-verify.test.ts.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const mockGetIdentity = vi.hoisted(() => vi.fn());
const mockGetDeploymentStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatus = vi.hoisted(() => vi.fn());
const mockGetDomainStatusForHost = vi.hoisted(() => vi.fn());
const mockCheckSubscriptionStatus = vi.hoisted(() => vi.fn());
const mockReconcileIdentityEmailIfNeeded = vi.hoisted(() => vi.fn());
const mockRequestReverify = vi.hoisted(() => vi.fn());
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
      getDeploymentStatus: (...a: unknown[]) => mockGetDeploymentStatus(...a),
      getDomainStatus: (...a: unknown[]) => mockGetDomainStatus(...a),
      getDomainStatusForHost: (...a: unknown[]) => mockGetDomainStatusForHost(...a),
      checkSubscriptionStatus: (...a: unknown[]) => mockCheckSubscriptionStatus(...a),
      reconcileIdentityEmailIfNeeded: (...a: unknown[]) => mockReconcileIdentityEmailIfNeeded(...a),
      requestReverify: (...a: unknown[]) => mockRequestReverify(...a),
      getHostingEnvironment: (...a: unknown[]) => mockGetHostingEnvironment(...a),
    },
  };
});

import { DeploymentSection } from '../deployment';
import { ReverifyConfirmModal } from '../deployment/reverify-modal';
import { HOSTING_ENV_OK, flushPromises } from './test-helpers';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

function makeDomainStatus(opts: { siteId?: string | null; domain?: string | null } = {}) {
  return {
    status: 'ok',
    data: {
      domain: opts.domain ?? null,
      dns_configured: false,
      dns_configured_at: null,
      deploy_method: null,
      last_deployment_url: null,
      last_deployment_at: null,
      dns_target: null,
      site_id: opts.siteId ?? null,
    },
  };
}

/** The folder's site signed it out: the one state that offers sign-in. */
async function signOut(): Promise<void> {
  const { reconcileStore } = await import('../../../identity/reconcile-store');
  reconcileStore.set({ identity: { pubkey: 'p', email: null }, state: { kind: 'revoked' } });
}

describe('DeploymentSection — site-scoped re-verify on the Host caption', () => {
  let root: HTMLElement;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    mockReconcileIdentityEmailIfNeeded.mockResolvedValue({
      status: 'ok',
      data: { pubkey: 'p', email: null, verified: false },
    });
    // Deployed: caption line 2 only renders identity evidence once the site
    // has a deployment (local-first — no standing verification display).
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: true, url: 'https://harbor.mosspub.com', deployed_at: new Date().toISOString(), dns_target: null },
    });
    mockGetDomainStatusForHost.mockResolvedValue({
      status: 'ok',
      data: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null },
    });
    mockCheckSubscriptionStatus.mockResolvedValue({
      status: 'ok',
      data: { plan: 'trial', active: true, daysRemaining: 10 },
    });
    mockGetHostingEnvironment.mockResolvedValue(HOSTING_ENV_OK);
    root = document.createElement('div');
    document.body.appendChild(root);
  });

  afterEach(async () => {
    vi.useRealTimers();
    // Clean up any modal leaked from tests.
    document.querySelectorAll('.moss-modal, .moss-modal-backdrop').forEach((el) => el.remove());
    document.body.removeChild(root);
    // Reset the process-wide reconcileStore so revoked-state cases from
    // one test don't bleed into the next.
    const { reconcileStore } = await import('../../../identity/reconcile-store');
    reconcileStore.reset();
  });

  it('there is no Email row; a signed-in folder shows its address and no sign-in link', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    // No standing Email or Identity row exists.
    expect(root.querySelector('[data-field="email"]')).toBeNull();
    expect(root.querySelector('[data-field="identity"]')).toBeNull();
    // The identity fact is the Host caption's second line.
    const line2 = root.querySelector('[data-slot="host-captions"] [data-slot="host-line2"]');
    expect(line2).not.toBeNull();
    expect(line2!.textContent).toBe('user@example.com');
    expect(root.querySelector('[data-action="reverify"]')).toBeNull();
  });

  it('neither the link nor its modal claims other folders lose access', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    await signOut();

    const btn = root.querySelector<HTMLButtonElement>('[data-slot="host-captions"] [data-action="reverify"]');
    expect(btn).not.toBeNull();
    expect(btn!.getAttribute('data-tooltip')).toBeNull();
    btn!.click();
    const modal = document.querySelector('.moss-modal-body')!.textContent ?? '';
    expect(modal).toContain('user@example.com');
    expect(modal).not.toMatch(/lose access|revoke|sole control/i);
  });

  it('a signed-out folder on a GitHub-hosted site (no site_id) keeps the email fact and gets no sign-in link', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: null }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    await signOut();

    expect(root.querySelector('[data-slot="host-line2"]')!.textContent).toBe('user@example.com · signed out');
    expect(root.querySelector('[data-action="reverify"]')).toBeNull();
  });

  it('shows no identity line when the site has never deployed (local-first)', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));
    mockGetDeploymentStatus.mockResolvedValue({
      status: 'ok',
      data: { has_deployment: false, url: null, deployed_at: null, dns_target: null },
    });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    expect(root.querySelector('[data-slot="host-line2"]')).toBeNull();
    expect(root.textContent).not.toContain('user@example.com');
  });

  it('the signed-out folder\'s sign-in link opens the modal, naming the site and the last address', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    await signOut();

    const btn = root.querySelector<HTMLButtonElement>('[data-slot="host-captions"] [data-action="reverify"]')!;
    btn.click();

    const modal = document.querySelector('.moss-reverify-modal');
    expect(modal).not.toBeNull();
    const body = modal!.textContent ?? '';
    expect(body).toContain('harbor.mosspub.com');
    expect(body).toContain('user@example.com');
    // Em-dash ban: no U+2014 in user-facing copy.
    expect(body).not.toContain('—');
  });

  it('substitutes custom domain in modal copy when custom_domains is present', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(
      makeDomainStatus({ siteId: 'harbor', domain: 'harbortheatre.example' }),
    );

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    await signOut();

    root.querySelector<HTMLButtonElement>('[data-slot="host-captions"] [data-action="reverify"]')!.click();
    const modal = document.querySelector('.moss-reverify-modal')!;
    const text = modal.textContent ?? '';
    expect(text).toContain('harbortheatre.example');
    expect(text).not.toContain('mosspub.com');
  });

  it('Send re-verify email calls requestReverify with the address', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));
    mockRequestReverify.mockResolvedValue({ status: 'ok', data: 'session-abc' });

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    await signOut();

    root.querySelector<HTMLButtonElement>('[data-slot="host-captions"] [data-action="reverify"]')!.click();
    const sendBtn = document.querySelector<HTMLButtonElement>('[data-action="send-reverify"]');
    expect(sendBtn).not.toBeNull();
    sendBtn!.click();
    // Flush microtasks for the async handler.
    await Promise.resolve();
    await Promise.resolve();

    expect(mockRequestReverify).toHaveBeenCalledTimes(1);
    expect(mockRequestReverify).toHaveBeenCalledWith('user@example.com');
  });

  it('double-clicking Send only fires requestReverify once', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));
    // Never-resolving promise keeps the modal in the "sending" state so a
    // second click would otherwise have a window to re-trigger the call.
    let resolveSend: ((v: unknown) => void) | null = null;
    mockRequestReverify.mockReturnValue(new Promise((r) => { resolveSend = r; }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    await signOut();

    root.querySelector<HTMLButtonElement>('[data-slot="host-captions"] [data-action="reverify"]')!.click();
    const sendBtn = document.querySelector<HTMLButtonElement>('[data-action="send-reverify"]')!;
    sendBtn.click();
    sendBtn.click();
    sendBtn.click();
    await Promise.resolve();
    await Promise.resolve();

    expect(mockRequestReverify).toHaveBeenCalledTimes(1);

    // Clean up the dangling promise so vitest doesn't complain about it.
    if (resolveSend) (resolveSend as (v: unknown) => void)({ status: 'ok', data: 'session-abc' });
  });

  it('renders "access revoked" on the caption line after reconcile detects revocation', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    await signOut();

    const line2 = root.querySelector('[data-slot="host-line2"]');
    expect(line2).not.toBeNull();
    expect(line2!.textContent).toBe('user@example.com · signed out · sign in to harbor.mosspub.com');
    const link = line2!.querySelector<HTMLButtonElement>('[data-action="reverify"]')!;
    expect(link.textContent).toBe('sign in to harbor.mosspub.com');
    expect([...link.classList]).toEqual(['moss-link', 'moss-caption-link']);
    // The full explanation rides the tooltip on the warn fragment.
    const warn = line2!.querySelector('.moss-caption-warn');
    expect(warn?.getAttribute('data-tooltip')).toBe('This folder was signed out of its site.');
    // No em-dashes in the revoked copy.
    expect(line2!.textContent).not.toContain('—');
    expect(warn?.getAttribute('data-tooltip')).not.toContain('—');
  });

  it('reconcile failure renders the retry line with a cooldown countdown, then unlocks', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();

    // Simulate a failed reconcile: set() stamps the retry cooldown.
    const { reconcileStore } = await import('../../../identity/reconcile-store');
    reconcileStore.set({
      identity: { pubkey: 'p', email: 'user@example.com' },
      state: { kind: 'network_error', reason: 'offline' },
    });

    const captions = root.querySelector('[data-slot="host-captions"]');
    expect(captions?.textContent).toContain("Couldn't reach seta");
    const retry = root.querySelector<HTMLButtonElement>('[data-action="retry-reconcile"]');
    expect(retry).not.toBeNull();
    expect(retry!.disabled).toBe(true);
    expect(retry!.textContent).toMatch(/retry \(\d+s\)/);

    // The auto-unlock repaint fires when the cooldown lapses.
    await vi.advanceTimersByTimeAsync(61_000);
    const unlocked = root.querySelector<HTMLButtonElement>('[data-action="retry-reconcile"]');
    expect(unlocked).not.toBeNull();
    expect(unlocked!.disabled).toBe(false);
    expect(unlocked!.textContent).toBe('retry');
  });

  it('modal heading asks to sign in to the site', async () => {
    mockGetIdentity.mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'user@example.com' } });
    mockGetDomainStatus.mockResolvedValue(makeDomainStatus({ siteId: 'harbor' }));

    const s = new DeploymentSection('/some/path');
    await s.mount(root);
    await flushPromises();
    await signOut();

    root.querySelector<HTMLButtonElement>('[data-slot="host-captions"] [data-action="reverify"]')!.click();
    const heading = document.querySelector('.moss-modal-title')!;
    expect(heading.textContent).toBe('Sign in to harbor.mosspub.com?');
  });
});

/**
 * The modal contract's in-flight dismiss lock: a short round trip the user could abandon mid-flight locks
 * Escape/backdrop behind a busy state, so a response that arrives after the
 * user walked away cannot act on a dead surface. ReverifyConfirmModal had no
 * such guard before this — Escape closed it while `requestReverify` was
 * still pending, and the eventual response still called `onSent` and tried
 * to rerender wiped content.
 */
describe('ReverifyConfirmModal — in-flight dismiss lock', () => {
  function openModal(onSent = vi.fn()) {
    const modal = new ReverifyConfirmModal({
      email: 'user@example.com',
      siteUrl: 'harbor.mosspub.com',
      onSent,
    });
    modal.open();
    return { modal, onSent };
  }

  function pressEscape(): void {
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
  }

  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  it('Escape closes it once the request settles, and a stale Escape-during-flight cannot abandon it', async () => {
    let resolveRequest!: (v: { status: 'ok'; data: string }) => void;
    mockRequestReverify.mockReturnValue(new Promise((r) => { resolveRequest = r; }));

    const { modal, onSent } = openModal();
    document.querySelector<HTMLButtonElement>('[data-action="send-reverify"]')!.click();
    await flushPromises();

    // The request is in flight now ('sending'). Escape must be a no-op.
    pressEscape();
    expect(modal.isOpen()).toBe(true);

    resolveRequest({ status: 'ok', data: 'session-123' });
    await flushPromises();

    // Settled: onSent fired, and Escape now works normally.
    expect(onSent).toHaveBeenCalledWith('session-123');
    pressEscape();
    expect(modal.isOpen()).toBe(false);
  });

  it('a response arriving after destroy() does not call onSent for the gone modal', async () => {
    let resolveRequest!: (v: { status: 'ok'; data: string }) => void;
    mockRequestReverify.mockReturnValue(new Promise((r) => { resolveRequest = r; }));

    const { modal, onSent } = openModal();
    document.querySelector<HTMLButtonElement>('[data-action="send-reverify"]')!.click();
    await flushPromises();

    // destroy() force-closes regardless of dismissable() — a host teardown,
    // not a user gesture — so the isOpen() guard in sendReverify() is what
    // has to catch this, not the dismissable() lock.
    modal.destroy();
    resolveRequest({ status: 'ok', data: 'session-456' });
    await flushPromises();

    expect(onSent).not.toHaveBeenCalled();
  });
});

describe('ReverifyConfirmModal — a folder with no address on record', () => {
  function openModal() {
    const modal = new ReverifyConfirmModal({ email: null, siteUrl: 'her-blog.pages.example.org' });
    modal.open();
    return modal;
  }
  const field = () => document.querySelector<HTMLInputElement>('[data-field="reverify-email"]')!;
  const send = () => document.querySelector<HTMLButtonElement>('[data-action="send-reverify"]')!.click();

  beforeEach(() => {
    vi.useFakeTimers();
    mockRequestReverify.mockReset();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  it('refuses an empty address before anything is sent, and says why', async () => {
    openModal();
    send();
    await flushPromises();
    expect(mockRequestReverify).not.toHaveBeenCalled();
    expect(document.querySelector('.reverify-error-slot')!.textContent).toBe(t('publish.email_invalid'));
    expect(document.querySelector<HTMLButtonElement>('[data-action="send-reverify"]')!.disabled).toBe(false);
  });

  it('sends the link to the address typed, names it once sent, and names the site while sending', async () => {
    let answer!: (v: { status: 'ok'; data: string }) => void;
    mockRequestReverify.mockReturnValue(new Promise((r) => { answer = r; }));
    openModal();
    field().value = 'writer@example.com';
    send();
    await flushPromises();
    expect(mockRequestReverify).toHaveBeenCalledWith('writer@example.com');
    const sending = document.querySelector('[data-slot="reverify-modal"]')!.textContent!;
    expect(sending).toContain('her-blog.pages.example.org');
    expect(sending).not.toContain('mosspub.com');

    answer({ status: 'ok', data: 'session-1' });
    await flushPromises();
    expect(document.querySelector('[data-slot="reverify-modal"]')!.textContent).toContain('writer@example.com');
  });
});
