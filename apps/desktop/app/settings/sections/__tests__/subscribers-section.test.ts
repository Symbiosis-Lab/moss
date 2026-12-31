/**
 * Tests for SubscribersSection's local-first + background-pull behavior.
 *
 * The bug this locks: the subscriber list only ever downloaded from the server
 * as a side-effect of a WRITE op (add/remove/set-scope/import). Merely opening
 * the Subscribers panel never pulled, so a site whose audience was collected
 * server-side (the public `:::subscribe` form) showed an empty list until the
 * owner happened to perform a write.
 *
 * Fix mirrors AnalyticsSection: mount paints the local cache immediately, then
 * fires a background `emailSyncSubscribers` pull and repaints on success.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

const { emailSiteLangs, emailListSubscribers, emailSyncSubscribers, getDeploymentStatus, emailSubscribersCacheAge, emailGetReplyTo, emailSetReplyTo, getIdentity, pendingImportMembers, addImportMembers, discardImportMembers, readersToAdd } = vi.hoisted(() => ({
  emailSiteLangs: vi.fn(),
  emailListSubscribers: vi.fn(),
  emailSyncSubscribers: vi.fn(),
  getDeploymentStatus: vi.fn(),
  emailSubscribersCacheAge: vi.fn(),
  emailGetReplyTo: vi.fn(),
  emailSetReplyTo: vi.fn(),
  getIdentity: vi.fn(),
  pendingImportMembers: vi.fn().mockResolvedValue({ status: 'ok', data: null }),
  addImportMembers: vi.fn(),
  discardImportMembers: vi.fn(),
  readersToAdd: vi.fn().mockResolvedValue({ status: 'ok', data: { count: 0, when: 'daily_limit', not_added: [] } }),
}));

vi.mock('../../../bindings', () => ({
  commands: { emailSiteLangs, emailListSubscribers, emailSyncSubscribers, getDeploymentStatus, emailSubscribersCacheAge, emailGetReplyTo, emailSetReplyTo, getIdentity,
    pendingImportMembers, addImportMembers, discardImportMembers, readersToAdd,
    newsletterStatus: async () => ({ status: 'ok', data: { service: null, seta: null } }),
    getInstalledPluginConfigs: async () => ({ status: 'ok', data: [] }),
  },
}));

const { emitSpy, onSpy } = vi.hoisted(() => ({ emitSpy: vi.fn(), onSpy: vi.fn().mockReturnValue(() => {}) }));
vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { emit: emitSpy, on: onSpy, off: vi.fn() },
  Events: { EMAIL_SUBSCRIBERS_CHANGED: 'email:subscribers-changed', FIRST_PUBLISH_COMPLETE: 'deploy:firstPublishComplete' },
}));

// t() returns the key so assertions can key off stable substrings; interpolation
// is irrelevant to these tests.
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/index', () => ({
  t: (k: string, vars?: { count?: unknown }) => vars?.count !== undefined && /daily_limit|at_publish|when_online|when_back_online|not_added_o/.test(k) ? `${k} ${vars.count}` : k,
  getLocale: () => 'en', formatNumber: (n: number) => n.toLocaleString('en'),
}));
vi.mock('@symbiosis-lab/moss-ui/ui/components/tooltip', () => ({ initTooltips: vi.fn() }));
vi.mock('@symbiosis-lab/moss-ui/ui/i18n/lang-names', () => ({ langName: (s: string) => s }));
// mount()'s dynamic import of the Tauri event runtime.
vi.mock('../../../platform/listen', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

import { SubscribersSection } from '../subscribers';

function flushPromises(): Promise<void> {
  return new Promise<void>((resolve) => setTimeout(resolve, 0));
}

function sub(email: string, status = 'confirmed') {
  return { email, scope: '', status, subscribedAt: '2026-06-01', legacyPreScope: false };
}

describe('SubscribersSection local-first + background pull', () => {
  beforeEach(() => {
    emailSiteLangs.mockReset().mockResolvedValue({ status: 'ok', data: [] });
    emailListSubscribers.mockReset();
    emailSyncSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: true });
    getDeploymentStatus.mockReset().mockResolvedValue({ status: 'ok', data: { has_deployment: true, url: 'https://example.mosspub.com' } });
    emailSubscribersCacheAge.mockReset().mockResolvedValue({ status: 'ok', data: null });
    emailGetReplyTo.mockReset().mockResolvedValue({ status: 'ok', data: null });
    emailSetReplyTo.mockReset().mockResolvedValue({ status: 'ok', data: null });
    getIdentity.mockReset().mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'owner@harbor-mail.example' } });
    emitSpy.mockReset();
    onSpy.mockReset().mockReturnValue(() => {});
  });

  it('pulls from the server on mount (the view no longer depends on a write op)', async () => {
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [] });

    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(document.createElement('div'));
    await flushPromises();

    expect(emailSyncSubscribers).toHaveBeenCalledWith('/vault');
  });

  it('paints the local cache first, then repaints with the pulled audience', async () => {
    // Local cache empty on first read (never synced); after the pull the second
    // read returns the server-collected subscriber.
    emailListSubscribers
      .mockResolvedValueOnce({ status: 'ok', data: [] })
      .mockResolvedValue({ status: 'ok', data: [sub('reader@example.com')] });

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);

    // Immediately after mount: painted from the (empty) local cache — no pulled
    // subscriber yet.
    expect(container.textContent).not.toContain('reader@example.com');

    await flushPromises(); // let the background pull + repaint run

    expect(container.textContent).toContain('reader@example.com');
  });

  it('a background pull failure is quiet: no error, no banner, the cached list survives', async () => {
    // Supersedes the old "surfaces the offline hint" behavior: a background
    // refresh failing is now "no news", not an error the user has to read.
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('cached@example.com')] });
    emailSyncSubscribers.mockResolvedValue({ status: 'error', error: 'offline' });

    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    await flushPromises();

    // The locally-cached row survives a failed pull.
    expect(container.textContent).toContain('cached@example.com');
    expect(container.querySelector('.moss-settings-poll-hint')).toBeNull();
    const errorSlot = container.querySelector<HTMLElement>('[data-slot="subscribers-error"]');
    expect(errorSlot?.hidden).not.toBe(false);
  });

  describe('pre-deploy: no site_id means no sync attempt', () => {
    it('never calls emailSyncSubscribers or shows the offline hint before the first deploy', async () => {
      getDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null } });
      emailListSubscribers.mockResolvedValue({ status: 'ok', data: [] });

      const container = document.createElement('div');
      const section = new SubscribersSection({ projectPath: '/vault' });
      await section.mount(container);
      await flushPromises();

      expect(emailSyncSubscribers).not.toHaveBeenCalled();
      expect(container.querySelector('.moss-settings-poll-hint')).toBeNull();
    });

    it('retries immediately once FIRST_PUBLISH_COMPLETE fires', async () => {
      getDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null } });
      emailListSubscribers.mockResolvedValue({ status: 'ok', data: [] });

      const container = document.createElement('div');
      const section = new SubscribersSection({ projectPath: '/vault' });
      await section.mount(container);
      await flushPromises();
      expect(emailSyncSubscribers).not.toHaveBeenCalled();

      // Simulate the deploy-handler firing FIRST_PUBLISH_COMPLETE.
      const handler = onSpy.mock.calls.find(([event]) => event === 'deploy:firstPublishComplete')?.[1];
      expect(handler).toBeDefined();
      handler!({});
      await flushPromises();

      expect(emailSyncSubscribers).toHaveBeenCalledWith('/vault');
    });

    it('does not double-sync when FIRST_PUBLISH_COMPLETE fires during mount (race)', async () => {
      getDeploymentStatus.mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null } });
      emailListSubscribers.mockResolvedValue({ status: 'ok', data: [] });

      // Simulate a publish landing in the window between subscribing to
      // FIRST_PUBLISH_COMPLETE and mount()'s remaining awaits (dynamic
      // import + listen calls) resolving: fire the handler synchronously
      // the instant it's registered. Keyed by event name (not "once") since
      // mount() now registers an EMAIL_SUBSCRIBERS_CHANGED listener first —
      // an Once here would attach to the wrong subscription.
      onSpy.mockImplementation((event: string, cb: (e: unknown) => void) => {
        if (event === 'deploy:firstPublishComplete') cb({});
        return () => {};
      });

      const container = document.createElement('div');
      const section = new SubscribersSection({ projectPath: '/vault' });
      await section.mount(container);
      await flushPromises();

      // Exactly one sync — the tail-end mount() check must not re-fire a
      // second one after the handler already ran.
      expect(emailSyncSubscribers).toHaveBeenCalledTimes(1);
    });
  });
});

describe('SubscribersSection Reply-to field', () => {
  beforeEach(() => {
    emailSiteLangs.mockReset().mockResolvedValue({ status: 'ok', data: [] });
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [] });
    emailSyncSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: false });
    getDeploymentStatus.mockReset().mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null } });
    emailSubscribersCacheAge.mockReset().mockResolvedValue({ status: 'ok', data: null });
    emailGetReplyTo.mockReset().mockResolvedValue({ status: 'ok', data: 'desk@harbor-mail.example' });
    emailSetReplyTo.mockReset().mockResolvedValue({ status: 'ok', data: null });
    getIdentity.mockReset().mockResolvedValue({ status: 'ok', data: { pubkey: 'p', email: 'owner@harbor-mail.example' } });
  });

  async function mounted() {
    const container = document.createElement('div');
    document.body.appendChild(container);
    await new SubscribersSection({ projectPath: '/vault' }).mount(container);
    const input = container.querySelector<HTMLInputElement>('.moss-subscribers__reply-to input')!;
    return { container, input };
  }

  it('shows the folder\'s Reply-to, with the login email as its placeholder', async () => {
    const { container, input } = await mounted();
    expect(container.querySelector('.moss-subscribers__reply-to label')?.textContent).toBe('subscribers.reply_to');
    expect(input.type).toBe('email');
    expect(input.value).toBe('desk@harbor-mail.example');
    expect(input.placeholder).toBe('owner@harbor-mail.example');
  });

  it('saves a change, and a cleared field as blank', async () => {
    const { input } = await mounted();
    input.value = ' team@harbor-mail.example ';
    input.dispatchEvent(new Event('change'));
    await flushPromises();
    input.value = '';
    input.dispatchEvent(new Event('change'));
    await flushPromises();
    expect(emailSetReplyTo.mock.calls).toEqual([['/vault', 'team@harbor-mail.example'], ['/vault', '']]);
  });

  it('does not save an address the field refuses', async () => {
    const { input } = await mounted();
    input.value = 'not an address';
    input.dispatchEvent(new Event('change'));
    await flushPromises();
    expect(emailSetReplyTo).not.toHaveBeenCalled();
  });

  it('a background repaint waits while the field has focus', async () => {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const section = new SubscribersSection({ projectPath: '/vault' });
    await section.mount(container);
    const input = container.querySelector<HTMLInputElement>('.moss-subscribers__reply-to input')!;
    input.focus();
    input.value = 'half-typed@';
    (section as unknown as { requestRepaint(): void }).requestRepaint();
    await flushPromises();
    expect(container.querySelector('.moss-subscribers__reply-to input')).toBe(input);
  });

  it('says so when the save fails', async () => {
    emailSetReplyTo.mockResolvedValue({ status: 'error', error: 'disk full' });
    const { container, input } = await mounted();
    input.value = 'team@harbor-mail.example';
    input.dispatchEvent(new Event('change'));
    await flushPromises();
    expect(container.querySelector('[data-slot="subscribers-error"]')?.textContent).toBe('subscribers.reply_to_failed');
  });
});

describe('SubscribersSection readers an import left waiting', () => {
  beforeEach(() => {
    emailSiteLangs.mockReset().mockResolvedValue({ status: 'ok', data: [] });
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [] });
    emailSyncSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: false });
    getDeploymentStatus.mockReset().mockResolvedValue({ status: 'ok', data: { has_deployment: false, url: null } });
    emailSubscribersCacheAge.mockReset().mockResolvedValue({ status: 'ok', data: null });
    emailGetReplyTo.mockReset().mockResolvedValue({ status: 'ok', data: null });
    getIdentity.mockReset().mockResolvedValue({ status: 'ok', data: null });
    emitSpy.mockReset();
    onSpy.mockReset().mockReturnValue(() => {});
    pendingImportMembers.mockReset().mockResolvedValue({ status: 'ok', data: { id: 'list-1', readers: 12 } });
    addImportMembers.mockReset().mockResolvedValue({ status: 'ok', data: 12 });
    discardImportMembers.mockReset().mockResolvedValue({ status: 'ok', data: null });
  });

  async function mounted() {
    const container = document.createElement('div');
    await new SubscribersSection({ projectPath: '/vault' }).mount(container);
    await flushPromises();
    return { container, banner: container.querySelector<HTMLElement>('.moss-subscribers__waiting')! };
  }

  it.each([0, 2])('can settle a file with no subscribers and %i withdrawals', async withdrawals => {
    pendingImportMembers.mockResolvedValueOnce({ status: 'ok', data: { id: 'csv', readers: 0, withdrawals } });
    const { banner } = await mounted();
    expect(banner.hidden).toBe(false);
    expect(banner.textContent).toContain('subscribers.waiting_discard');
    expect(banner.textContent).toContain(withdrawals ? 'subscribers.withdrawals' : 'subscribers.none_eligible');
    expect(banner.querySelectorAll('button')).toHaveLength(withdrawals ? 2 : 1);
    if (withdrawals) {
      banner.querySelector('button')!.click();
      await flushPromises();
      expect(addImportMembers).toHaveBeenCalledExactlyOnceWith('/vault', 'csv');
    }
  });

  it('offers no Add for a legacy Ghost file without verified consent', async () => {
    pendingImportMembers.mockResolvedValueOnce({ status: 'ok', data: { id: 'old', readers: 2, needs_sign_in: true } });
    const { banner } = await mounted();
    expect(banner.textContent).toContain('subscribers.waiting_sign_in');
    expect(banner.querySelectorAll('button')).toHaveLength(1);
    expect(banner.textContent).toContain('subscribers.waiting_discard');
  });

  // A Ghost import kept its readers, and Subscribers never said so.
  it('shows the readers a Ghost import left waiting, and Add makes them subscribers', async () => {
    const { banner } = await mounted();
    expect(pendingImportMembers).toHaveBeenCalledWith('/vault');
    expect(banner.hidden).toBe(false);
    expect(banner.textContent).toContain('launcher.import.readers_waiting_other');

    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.test')] });
    const [add] = banner.querySelectorAll('button');
    add.click();
    await flushPromises();

    expect(addImportMembers).toHaveBeenCalledExactlyOnceWith('/vault', 'list-1');
    expect(banner.hidden).toBe(true);
    expect(emailListSubscribers).toHaveBeenCalledTimes(2);
    expect(emitSpy).toHaveBeenCalledWith('email:subscribers-changed', {});
  });

  it('keeps the notice and says why when Add fails', async () => {
    addImportMembers.mockResolvedValue({ status: 'error', data: undefined, error: 'offline' });
    const { container, banner } = await mounted();
    banner.querySelector('button')!.click();
    await flushPromises();
    expect(banner.hidden).toBe(false);
    expect(container.querySelector('[data-slot="subscribers-error"]')?.textContent).toBe('offline');
  });

  it('shows nothing when no readers are waiting', async () => {
    pendingImportMembers.mockResolvedValue({ status: 'ok', data: null });
    const { banner } = await mounted();
    expect(banner.hidden).toBe(true);
    expect(banner.childElementCount).toBe(0);
  });
});

describe('readers added without another step', () => {
  it.each([
    [1, 'daily_limit', 'subscribers.daily_limit_one 1'], [10000, 'daily_limit', 'subscribers.daily_limit_other 10,000'],
    [1, 'at_publish', 'subscribers.at_publish_one 1'], [10000, 'at_publish', 'subscribers.at_publish_other 10,000'],
    [1, 'when_online', 'subscribers.when_online_one 1'], [12, 'when_online', 'subscribers.when_online_other 12'],
    [1, 'when_back_online', 'subscribers.when_back_online_one 1'], [12, 'when_back_online', 'subscribers.when_back_online_other 12'],
  ])('are counted above the list until they are added: %i, %s', async (count, when, words) => {
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [sub('a@example.test')] });
    readersToAdd.mockResolvedValue({ status: 'ok', data: { count, when, not_added: [] } });
    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/gate/folder' });
    await section.mount(container);
    await flushPromises();
    const slot = container.querySelector<HTMLElement>('[data-slot="readers-to-add"]')!;
    expect([slot.hidden, slot.textContent]).toEqual([false, words]);
    readersToAdd.mockResolvedValue({ status: 'ok', data: { count: 0, when: 'daily_limit', not_added: [] } });
    await section.refresh();
    await flushPromises();
    expect(slot.hidden).toBe(true);
  });

  it('head the list before the first publish instead of counting none', async () => {
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [sub('a@example.test', 'queued'), sub('b@example.test', 'queued')] });
    readersToAdd.mockReset().mockResolvedValue({ status: 'ok', data: { count: 2, when: 'at_publish', not_added: [] } });
    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/gate/folder' });
    await section.mount(container);
    await flushPromises();
    const words = (selector: string) => container.querySelector(selector)!.textContent;
    const slot = container.querySelector<HTMLElement>('[data-slot="readers-to-add"]')!;
    expect([words('.moss-subscribers__count'), words('.moss-subscribers__summary'), slot.hidden])
      .toEqual(['subscribers.at_publish_other 2', '', true]);

    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.test'), sub('b@example.test')] });
    readersToAdd.mockResolvedValue({ status: 'ok', data: { count: 0, when: 'daily_limit', not_added: [] } });
    await section.refresh();
    await flushPromises();
    expect(words('.moss-subscribers__count')).toBe('2');
  });

  it('have the site asked again when the author opens the list, not when it is drawn again', async () => {
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [sub('a@example.test')] });
    readersToAdd.mockReset().mockResolvedValue({ status: 'ok', data: { count: 12, when: 'when_online', not_added: [] } });
    const section = new SubscribersSection({ projectPath: '/gate/folder' });
    await section.mount(document.createElement('div'));
    await flushPromises();
    await section.refresh();
    await flushPromises();
    const opened = () => readersToAdd.mock.calls.map((call: unknown[]) => call[1]);
    expect(opened()[0]).toBe(true);
    expect(opened().length).toBeGreaterThan(1);
    expect(opened().slice(1)).not.toContain(true);
    const before = opened().length;
    section.unmount();
    await section.mount(document.createElement('div'));
    await flushPromises();
    expect(opened()[before]).toBe(true);
  });
});

describe('readers the newsletter service left out', () => {
  const readers = [{ email: 'bounced@example.test', reason: 'undeliverable' }, { email: '<b>odd', reason: 'malformed' }];
  const answer = (not_added: typeof readers) => readersToAdd.mockResolvedValue({ status: 'ok', data: { count: 0, when: 'daily_limit', not_added } });

  it('are one line that opens to each address and its reason, and stays open after a refresh', async () => {
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [sub('a@example.test')] });
    answer(readers);
    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/gate/folder' });
    await section.mount(container);
    await flushPromises();
    const slot = () => container.querySelector<HTMLElement>('[data-slot="readers-not-added"]')!;
    const head = () => slot().querySelector('button')!;
    expect([slot().hidden, head().textContent, head().getAttribute('aria-expanded')]).toEqual([false, 'subscribers.not_added_other 2', 'false']);
    head().click();
    const rows = () => [...slot().querySelectorAll('li')].map((li) => li.textContent);
    const said = ['bounced@example.test subscribers.not_added_undeliverable', '<b>odd subscribers.not_added_malformed'];
    expect(rows()).toEqual(said);

    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.test'), sub('b@example.test')] });
    await section.refresh();
    await flushPromises();
    expect([head().getAttribute('aria-expanded'), rows()]).toEqual(['true', said]);

    answer(readers.slice(0, 1));
    await section.refresh();
    await flushPromises();
    expect(head().textContent).toBe('subscribers.not_added_one 1');

    answer([]);
    await section.refresh();
    await flushPromises();
    expect(slot().hidden).toBe(true);
  });

  it('leave the line once they are in the list, however they were added', async () => {
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: [sub('a@example.test')] });
    answer([{ email: 'Full@example.test', reason: 'site_limit' }, { email: 'unsure@example.test', reason: 'retry_exhausted' }]);
    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/gate/folder' });
    await section.mount(container);
    await flushPromises();
    const slot = container.querySelector<HTMLElement>('[data-slot="readers-not-added"]')!;
    expect(slot.textContent).toBe('subscribers.not_added_other 2');

    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('a@example.test'), sub('full@example.test')] });
    await section.refresh();
    await flushPromises();
    expect(slot.textContent).toBe('subscribers.not_added_one 1');

    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('full@example.test'), sub('unsure@example.test')] });
    await section.refresh();
    await flushPromises();
    expect(slot.hidden).toBe(true);
  });

  // A refused reader stays in the folder's saved list, so the list still holds a queued row for them.
  const open = async (rows: ReturnType<typeof sub>[], not_added: typeof readers) => {
    emailListSubscribers.mockReset().mockResolvedValue({ status: 'ok', data: rows });
    answer(not_added);
    const container = document.createElement('div');
    const section = new SubscribersSection({ projectPath: '/gate/folder' });
    await section.mount(container);
    await flushPromises();
    return {
      section,
      line: () => container.querySelector<HTMLElement>('[data-slot="readers-not-added"]')!,
      rows: () => [...container.querySelectorAll<HTMLElement>('tr[data-email]')].map((row) => row.dataset.email),
      summary: () => container.querySelector('.moss-subscribers__summary')!.textContent,
      text: () => container.textContent,
    };
  };

  it('is one refused address of a 3,002 reader import: not added, and not waiting', async () => {
    const added = Array.from({ length: 3001 }, (_, i) => sub(`reader-${i}@big.test`, i < 41 ? 'unsubscribed' : 'confirmed'));
    const panel = await open([...added, sub('reader@example.com', 'queued')], [{ email: 'reader@example.com', reason: 'malformed' }]);
    expect(panel.line().hidden).toBe(false);
    expect(panel.line().textContent).toBe('subscribers.not_added_one 1');
    expect(panel.rows()).toHaveLength(3001);
    expect(panel.rows()).not.toContain('reader@example.com');
    expect(panel.summary()).toBe('');
  }, 30_000); // 3,001 drawn rows pass the default 5 s on a CI runner

  it.each(['undeliverable', 'malformed', 'site_limit', 'retry_exhausted'])('for %s are not waiting, and a reader under way still is', async (reason) => {
    const rows = [sub('a@example.test'), sub('refused@example.test', 'queued'), sub('waits@example.test', 'queued')];
    const panel = await open(rows, [{ email: 'refused@example.test', reason }]);
    panel.line().querySelector('button')!.click();
    expect(panel.line().querySelector('li')!.textContent).toBe(`refused@example.test subscribers.not_added_${reason}`);
    expect(panel.rows()).toEqual(['a@example.test', 'waits@example.test']);
    expect(panel.summary()).toBe('subscribers.status_queued 1');
  });

  it('do not take along readers who unsubscribed or bounced before', async () => {
    const rows = [sub('left@example.test', 'unsubscribed'), sub('bounced@example.test', 'bounced'), sub('odd@example.test', 'queued')];
    const panel = await open(rows, [{ email: 'bounced@example.test', reason: 'undeliverable' }, { email: 'odd@example.test', reason: 'malformed' }]);
    expect(panel.line().textContent).toBe('subscribers.not_added_one 1');
    expect(panel.rows()).toEqual(['left@example.test', 'bounced@example.test']);
  });

  it('count a bounce the service knows of together with a malformed address', async () => {
    const rows = [sub('a@example.test'), sub('bounced@example.test', 'queued'), sub('odd@example.test', 'queued')];
    const panel = await open(rows, [{ email: 'bounced@example.test', reason: 'undeliverable' }, { email: 'odd@example.test', reason: 'malformed' }]);
    expect(panel.line().textContent).toBe('subscribers.not_added_other 2');
    expect([panel.rows(), panel.summary()]).toEqual([['a@example.test'], '']);
  });

  it('leave the line when the author adds a refused address again and the service accepts it', async () => {
    const refused = [{ email: 'full@example.test', reason: 'site_limit' }];
    const panel = await open([sub('full@example.test', 'queued')], refused);
    expect([panel.line().hidden, panel.rows()]).toEqual([false, []]);
    emailListSubscribers.mockResolvedValue({ status: 'ok', data: [sub('full@example.test')] });
    await panel.section.refresh();
    await flushPromises();
    expect([panel.line().hidden, panel.rows()]).toEqual([true, ['full@example.test']]);
  });

  it('do not come back as waiting while a refresh asks again', async () => {
    const panel = await open([sub('odd@example.test', 'queued')], [{ email: 'odd@example.test', reason: 'malformed' }]);
    expect([panel.rows(), panel.text()?.includes('subscribers.empty')]).toEqual([[], true]);
    readersToAdd.mockReturnValue(new Promise(() => {}));
    await panel.section.refresh();
    await flushPromises();
    expect([panel.line().hidden, panel.rows(), panel.summary()]).toEqual([false, [], '']);

    answer([]);
    await panel.section.refresh();
    await flushPromises();
    expect([panel.line().hidden, panel.rows(), panel.summary()]).toEqual([true, ['odd@example.test'], 'subscribers.status_queued 1']);
  });
});
