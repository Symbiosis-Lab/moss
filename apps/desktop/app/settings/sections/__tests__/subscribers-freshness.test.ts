/**
 * Tests for the Subscribers panel's freshness stamp, quiet background
 * failures, the explicit-refresh failure message, and repainting on
 * EMAIL_SUBSCRIBERS_CHANGED.
 *
 * Unlike subscribers-section.test.ts, the event bus here is a real (if tiny)
 * pub/sub, because "the panel re-renders on EMAIL_SUBSCRIBERS_CHANGED" is
 * exactly the thing under test — an inert on()/emit() pair can't prove that.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

const { emailSiteLangs, emailListSubscribers, emailSyncSubscribers, getDeploymentStatus, emailSubscribersCacheAge } = vi.hoisted(() => ({
  emailSiteLangs: vi.fn(),
  emailListSubscribers: vi.fn(),
  emailSyncSubscribers: vi.fn(),
  getDeploymentStatus: vi.fn(),
  emailSubscribersCacheAge: vi.fn(),
}));

vi.mock('../../../bindings', () => ({
  commands: {
    emailSiteLangs, emailListSubscribers, emailSyncSubscribers, getDeploymentStatus, emailSubscribersCacheAge,
    emailGetReplyTo: async () => ({ status: 'ok', data: null }),
    pendingImportMembers: async () => ({ status: 'ok', data: null }),
    getIdentity: async () => ({ status: 'ok', data: null }),
    newsletterStatus: async () => ({ status: 'ok', data: { service: null, seta: null } }),
    getInstalledPluginConfigs: async () => ({ status: 'ok', data: [] }),
  },
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => {
  const listeners = new Map<string, Set<(payload: unknown) => void>>();
  return {
    eventBus: {
      on: (event: string, cb: (payload: unknown) => void) => {
        if (!listeners.has(event)) listeners.set(event, new Set());
        listeners.get(event)!.add(cb);
        return () => listeners.get(event)?.delete(cb);
      },
      emit: (event: string, payload: unknown) => {
        for (const cb of listeners.get(event) ?? []) cb(payload);
      },
    },
    Events: {
      EMAIL_SUBSCRIBERS_CHANGED: 'email:subscribers-changed',
      FIRST_PUBLISH_COMPLETE: 'deploy:firstPublishComplete',
    },
  };
});

vi.mock('@symbiosis-lab/moss-ui/ui/i18n/index', () => ({
  t: (key: string, vars?: Record<string, unknown>) => (vars ? `${key}:${JSON.stringify(vars)}` : key),
  getLocale: () => 'en',
}));
vi.mock('@symbiosis-lab/moss-ui/ui/components/tooltip', () => ({ initTooltips: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/lang-names', () => ({ langName: (s: string) => s }));
vi.mock('../../../platform/listen', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

import { SubscribersSection } from '../subscribers';
import { computeStampLabel } from '../subscribers';

function flushPromises(): Promise<void> {
  return new Promise<void>((resolve) => setTimeout(resolve, 0));
}

function sub(email: string) {
  return { email, scope: '', status: 'confirmed', subscribedAt: '2026-06-01', legacyPreScope: false };
}

describe('computeStampLabel', () => {
  it('renders nothing when neither an in-session success nor a cache mtime is known', () => {
    expect(computeStampLabel({ lastKnownMs: null, failed: false, nowMs: 1000 })).toBe('');
    expect(computeStampLabel({ lastKnownMs: null, failed: true, nowMs: 1000 })).toBe('');
  });

  it('says "updated" with a relative time when the last attempt succeeded', () => {
    const label = computeStampLabel({ lastKnownMs: 0, failed: false, nowMs: 5000 });
    expect(label).toContain('subscribers.stamp_updated');
  });

  it('says "offline" with a relative time when the last attempt failed', () => {
    const label = computeStampLabel({ lastKnownMs: 0, failed: true, nowMs: 5000 });
    expect(label).toContain('subscribers.stamp_offline');
  });
});

describe('SubscribersSection — freshness, quiet failure, and EMAIL_SUBSCRIBERS_CHANGED', () => {
  beforeEach(() => {
    emailSiteLangs.mockReset().mockResolvedValue({ status: 'ok', data: [] });
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [] });
    emailSyncSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: true });
    getDeploymentStatus.mockReset().mockResolvedValue({ status: 'ok', data: { has_deployment: true, url: 'https://example.mosspub.com' } });
    emailSubscribersCacheAge.mockReset().mockResolvedValue({ status: 'ok', data: null });
  });

  it('a background sync failure shows no error and leaves the cached list on screen', async () => {
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('cached@example.com')] });
    emailSyncSubscribers.mockResolvedValue({ status: 'error', error: 'offline' });

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();

    expect(container.textContent).toContain('cached@example.com');
    const errorSlot = container.querySelector<HTMLElement>('[data-slot="subscribers-error"]');
    expect(errorSlot?.hidden).not.toBe(false);
    // No freshness stamp either — nothing has ever succeeded, and quiet
    // failure means no "Offline" callout with no known time behind it.
    expect(container.querySelector('.moss-subscribers__refresh')).toBeNull();
  });

  it('shows the update time as plain text and a refresh button that is the only control', async () => {
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.com')] });
    emailSyncSubscribers.mockResolvedValue({ status: 'ok', data: true });

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();

    const row = container.querySelector('.moss-subscribers__stamp-row')!;
    const text = row.querySelector('.moss-subscribers__stamp')!;
    expect(text.textContent).toContain('subscribers.stamp_updated');
    expect(text.closest('button, a')).toBeNull();
    const buttons = row.querySelectorAll('button');
    expect(buttons).toHaveLength(1);
    expect(buttons[0].getAttribute('aria-label')).toBeTruthy();
    expect(buttons[0].getAttribute('data-tooltip')).toBe(buttons[0].getAttribute('aria-label'));
  });

  it('pressing the refresh button syncs at once and marks itself busy until done', async () => {
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.com')] });
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: true });

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();
    emailSyncSubscribers.mockClear();

    let finish!: (v: { status: 'ok'; data: boolean }) => void;
    emailSyncSubscribers.mockReturnValueOnce(new Promise((r) => { finish = r; }));
    container.querySelector<HTMLButtonElement>('.moss-subscribers__refresh')!.click();
    expect(emailSyncSubscribers).toHaveBeenCalledTimes(1);
    expect(container.querySelector('.moss-subscribers__refresh')!.getAttribute('aria-busy')).toBe('true');

    finish({ status: 'ok', data: false });
    await flushPromises();
    expect(container.querySelector('.moss-subscribers__refresh')!.hasAttribute('aria-busy')).toBe(false);
  });

  it('an explicit (clicked) refresh that fails DOES render a message', async () => {
    // Mount succeeds first (primes a real "last known" time so the stamp
    // exists to click), then the explicit click fails.
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.com')] });
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: true });

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();

    const stamp = container.querySelector<HTMLButtonElement>('.moss-subscribers__refresh');
    expect(stamp).not.toBeNull();

    emailSyncSubscribers.mockResolvedValueOnce({ status: 'error', error: 'server unreachable' });
    stamp!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await flushPromises();

    const errorSlot = container.querySelector<HTMLElement>('[data-slot="subscribers-error"]');
    expect(errorSlot?.hidden).toBe(false);
    expect(errorSlot?.textContent).toContain('server unreachable');
  });

  it('repaints when EMAIL_SUBSCRIBERS_CHANGED fires from OUTSIDE this instance (the once-per-open background sync)', async () => {
    emailListSubscribers.mockResolvedValueOnce({ status: 'ok', data: [] });

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();
    expect(container.textContent).not.toContain('newcomer@example.com');

    // Simulate app.ts's once-per-open sync finishing successfully elsewhere:
    // it has no reference to this section, only the event bus.
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('newcomer@example.com')] });
    const { eventBus, Events } = await import("@symbiosis-lab/moss-ui/ui/context/event-bus");
    eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {});
    await flushPromises();

    expect(container.textContent).toContain('newcomer@example.com');
  });

  // The two cases below both drive the refresh through the freshness stamp
  // (an explicit click) rather than waiting on the real scheduler's 60s
  // cadence, which isn't fake-timer-controllable from outside this section
  // (it uses real window/document listeners by default). The decision under
  // test — "was the list actually reported changed" — is the SAME branch in
  // onSettled() regardless of whether the reason is 'background' or
  // 'explicit'; only the failure-messaging half differs by reason. Driving
  // it via a click is a faithful proxy for that shared branch.
  it('an unchanged refresh leaves a typed value in the add form untouched', async () => {
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.com')] });
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: true }); // mount: establishes the stamp

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();

    container.querySelector<HTMLButtonElement>('[data-action="add"]')!.click();
    const textarea = container.querySelector<HTMLTextAreaElement>('[data-field="emails"]')!;
    textarea.value = 'typed@example.com';
    textarea.dispatchEvent(new Event('input', { bubbles: true }));

    // The next sync reports it changed NOTHING.
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: false });
    const stamp = container.querySelector<HTMLButtonElement>('.moss-subscribers__refresh')!;
    stamp.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await flushPromises();

    // The form is untouched: still open, still holding what was typed.
    expect(container.querySelector<HTMLTextAreaElement>('[data-field="emails"]')?.value).toBe('typed@example.com');
    expect(container.querySelector<HTMLElement>('.moss-subscribers__add-form')?.hidden).toBe(false);
  });

  it('a changed refresh while the add form has content defers the repaint and keeps the content', async () => {
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.com')] });
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: true }); // mount: establishes the stamp

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();

    container.querySelector<HTMLButtonElement>('[data-action="add"]')!.click();
    const textarea = container.querySelector<HTMLTextAreaElement>('[data-field="emails"]')!;
    textarea.value = 'typed@example.com';
    textarea.dispatchEvent(new Event('input', { bubbles: true }));

    // The next sync reports a real change — a new subscriber landed server-side.
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.com'), sub('newcomer@example.com')] });
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: true });
    const stamp = container.querySelector<HTMLButtonElement>('.moss-subscribers__refresh')!;
    stamp.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await flushPromises();

    // Deferred: the form survives with its content, and the new row hasn't
    // been painted in yet (that would have required rebuilding the table).
    expect(container.querySelector<HTMLTextAreaElement>('[data-field="emails"]')?.value).toBe('typed@example.com');
    expect(container.textContent).not.toContain('newcomer@example.com');

    // Clearing the form back to empty is one of the moments a deferred
    // repaint applies itself.
    textarea.value = '';
    textarea.dispatchEvent(new Event('input', { bubbles: true }));
    await flushPromises();

    expect(container.textContent).toContain('newcomer@example.com');
  });

  it('closing a scope editor without a change applies a repaint that arrived while it was open', async () => {
    emailSiteLangs.mockResolvedValue({
      status: 'ok',
      data: [{ scope: 'en', lang: 'en' }, { scope: 'zh', lang: 'zh' }],
    });
    const subA = { email: 'a@example.com', scope: 'en', status: 'confirmed', subscribedAt: '2026-06-01', legacyPreScope: false };
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [subA] });
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: true }); // mount: establishes the stamp

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();

    // Open the scope editor on the one row.
    const langCell = container.querySelector<HTMLElement>('[data-action="edit-scope"]')!;
    langCell.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    const select = langCell.querySelector<HTMLSelectElement>('select.moss-select')!;
    expect(select).not.toBeNull();

    // A background sync arrives while the editor is open and reports a real,
    // server-side change — a new subscriber landed.
    const subNew = { email: 'newcomer@example.com', scope: 'en', status: 'confirmed', subscribedAt: '2026-06-01', legacyPreScope: false };
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [subA, subNew] });
    emailSyncSubscribers.mockResolvedValueOnce({ status: 'ok', data: true });
    const stamp = container.querySelector<HTMLButtonElement>('.moss-subscribers__refresh')!;
    stamp.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await flushPromises();

    // Deferred while the editor is still open: the new row hasn't painted in.
    expect(container.querySelector('[data-action="edit-scope"] select')).not.toBeNull();
    expect(container.textContent).not.toContain('newcomer@example.com');

    // Close the editor without a change — blur with the value it opened
    // with. This must not just discard the repaint that arrived in the
    // meantime.
    select.dispatchEvent(new Event('blur'));
    await flushPromises();

    expect(container.textContent).toContain('newcomer@example.com');
  });
});
