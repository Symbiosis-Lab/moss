import { beforeEach, describe, expect, test, vi } from 'vitest';
import { adoptCopy, buildCopiesRow, copiesHeadline, copyFromSent, fixCopy, withoutSkipped, type CopyFixContext, type ReceiptCopies } from '../receipt-copies';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { adoptCopyAt, askWhoIsSignedIn, sendCopies, setPostChannel } from '../../../platform/copies';

vi.mock('../../../platform/copies', () => ({ askWhoIsSignedIn: vi.fn(), sendCopies: vi.fn(), adoptCopyAt: vi.fn(), setPostChannel: vi.fn() }));

const copies = (): ReceiptCopies => ({ kind: 'new', post: 'notes/a.md', copies: [{ channel: 'mastodon', name: 'Mastodon', state: 'failed', cause: 'network' }] });

function context() {
  const ctx: CopyFixContext & { current: ReceiptCopies } = {
    current: copies(),
    copies: copies(),
    folder: '/site',
    siteUrl: 'https://example.org',
    openUrl: () => {},
    stepAside: () => {},
    note(update) {
      this.current = update(this.current);
    },
  };
  return ctx;
}

describe('a copy row fix', () => {
  beforeEach(() => vi.clearAllMocks());

  test('a channel left out of a site-less publish has nothing to send until the site is published', () => {
    expect(copyFromSent('mastodon', 'Mastodon', [], 'needs-site').state).toBe('needs-site');
    expect(copyFromSent('mastodon', 'Mastodon', []).state).toBe('skipped');
  });

  test.each(['settings', 'newer_moss', 'not_loaded', 'busy', 'not_recorded'] as const)('a send that could not run says so, with Try again: %s', (why) => {
    const row = copyFromSent('mastodon', 'Mastodon', { unsent: why });
    const shown = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [row] }, { openUrl: () => {} }, true);
    expect(shown.textContent).toContain(t(`copies.held.${why}`, { name: 'Mastodon' }));
    expect(shown.textContent).toContain('Nothing was sent');
    expect(shown.querySelector('[data-action="retry"]')).not.toBeNull();
  });

  test('a post that is not on the site asks for the site first', () => {
    expect(copyFromSent('mastodon', 'Mastodon', { unsent: 'not_published' }).state).toBe('needs-site');
  });

  test.each([[false, []], [true, ['mastodon']]])('Try again on a held copy repeats its request, pressed or not: %s', async (pressed, retry) => {
    vi.mocked(sendCopies).mockResolvedValue({ unsent: 'settings' });
    const ctx = context();
    ctx.copies = ctx.current = { kind: 'new', post: 'notes/a.md', copies: [copyFromSent('mastodon', 'Mastodon', { unsent: 'settings' }, undefined, pressed)] };
    fixCopy('mastodon', 'retry', ctx);
    expect(vi.mocked(sendCopies).mock.lastCall![3].retry).toEqual(retry);
    await vi.waitFor(() => expect(ctx.current.copies[0]).toMatchObject({ state: 'held', pressed }));
  });

  test('Try again on a held copy from an older receipt looks before it posts', () => {
    vi.mocked(sendCopies).mockResolvedValue([]);
    const ctx = context();
    ctx.copies = { kind: 'new', post: 'notes/a.md', copies: [{ channel: 'mastodon', name: 'Mastodon', state: 'held', why: 'failed' }] };
    fixCopy('mastodon', 'retry', ctx);
    expect(vi.mocked(sendCopies).mock.lastCall![3].retry).toEqual([]);
  });

  test('Try again on a copy that was not confirmed asks for that channel again, which makes a new draft', () => {
    vi.mocked(sendCopies).mockResolvedValue([]);
    const ctx = context();
    ctx.copies = { kind: 'edit', post: 'notes/a.md', copies: [{ channel: 'linkedin', name: 'LinkedIn', state: 'not-confirmed' }] };
    fixCopy('linkedin', 'retry', ctx);
    expect(sendCopies).toHaveBeenCalledWith('/site', 'https://example.org', true, { only_source: 'notes/a.md', only_channel: 'linkedin', retry: ['linkedin'] }, expect.any(Function));
  });

  test('Check on an uncertain copy looks it up and posts only when the network has none', () => {
    vi.mocked(sendCopies).mockResolvedValue([]);
    const ctx = context();
    fixCopy('mastodon', 'check', ctx);
    expect(sendCopies).toHaveBeenCalledWith('/site', 'https://example.org', true, { only_source: 'notes/a.md', only_channel: 'mastodon', retry: [] }, expect.any(Function));
  });

  test("Check on a copy held for an account with no name asks the network who is signed in, then sends", async () => {
    const calls: string[] = [];
    vi.mocked(askWhoIsSignedIn).mockImplementation(async () => (calls.push('connect'), true));
    vi.mocked(sendCopies).mockImplementation(async () => (calls.push('send'), []));
    const ctx = context();
    const held = copyFromSent('mastodon', 'Mastodon', [{ channel: 'mastodon', outcome: 'held', why: 'unnamed_account', reason: '' }]);
    ctx.copies = ctx.current = { kind: 'new', post: 'notes/a.md', copies: [held] };
    const row = buildCopiesRow(ctx.copies, { openUrl: () => {} }, true);
    expect(row.querySelector('[data-action="check"]')).not.toBeNull();
    fixCopy('mastodon', 'check', ctx);
    expect(ctx.current.copies[0].state, 'the row answers the press before the network does').toBe('sending');
    await vi.waitFor(() => expect(calls).toEqual(['connect', 'send']));
    await vi.waitFor(() => expect(ctx.current.copies[0], 'nothing was sent, so it is held as before').toEqual(held));
  });

  test("Check whose sign-in could not run sends nothing and opens the channel's settings", async () => {
    vi.mocked(askWhoIsSignedIn).mockResolvedValue(false);
    const emit = vi.spyOn(eventBus, 'emit');
    const ctx = context();
    const held = copyFromSent('mastodon', 'Mastodon', [{ channel: 'mastodon', outcome: 'held', why: 'unnamed_account', reason: '' }]);
    ctx.copies = ctx.current = { kind: 'new', post: 'notes/a.md', copies: [held] };
    fixCopy('mastodon', 'check', ctx);
    await vi.waitFor(() => expect(emit).toHaveBeenCalledWith(Events.OPEN_SETTINGS_MODAL, { section: 'mastodon' }));
    expect(ctx.current.copies[0]).toEqual(held);
    expect(sendCopies).not.toHaveBeenCalled();
  });

  test('Skip writes the post, as the channel button does, and the row reads skipped', async () => {
    vi.mocked(setPostChannel).mockResolvedValue({ status: 'ok', data: [] });
    const ctx = context();
    fixCopy('mastodon', 'skip', ctx);
    await vi.waitFor(() => expect(ctx.current.copies[0].state).toBe('skipped'));
    expect(setPostChannel).toHaveBeenCalledWith('/site', 'notes/a.md', 'mastodon', false);
  });

  test("Skip that could not be written leaves the row as it was", async () => {
    vi.mocked(setPostChannel).mockResolvedValue({ status: 'error', error: 'it is still in the cloud' });
    const ctx = context();
    fixCopy('mastodon', 'skip', ctx);
    await vi.waitFor(() => expect(setPostChannel).toHaveBeenCalled());
    await Promise.resolve();
    expect(ctx.current.copies[0].state).toBe('failed');
  });

  test("It's there records the copy on its row, and an address on another host names the right one", async () => {
    vi.mocked(adoptCopyAt).mockResolvedValueOnce({ status: 'error', error: { 'off-host': { expected: 'example.social' } } });
    const ctx = context();
    expect(await adoptCopy('mastodon', 'https://bsky.app/x', ctx)).toContain('example.social');
    expect(ctx.current.copies[0].state).toBe('failed');

    vi.mocked(adoptCopyAt).mockResolvedValueOnce({ status: 'ok', data: {} });
    expect(await adoptCopy('mastodon', 'https://example.social/@a/1', ctx)).toBeNull();
    expect(ctx.current.copies[0]).toMatchObject({ state: 'posted', url: 'https://example.social/@a/1' });
  });

  test("It's there waits out a send in progress", async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(adoptCopyAt).mockResolvedValueOnce({ status: 'error', error: 'busy' }).mockResolvedValueOnce({ status: 'ok', data: {} });
      const ctx = context();
      const answer = adoptCopy('mastodon', 'https://example.social/@a/1', ctx);
      await vi.advanceTimersByTimeAsync(2000);
      expect(await answer).toBeNull();
      expect(adoptCopyAt).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('a held copy row', () => {
  const actionsOf = (sent: Parameters<typeof copyFromSent>[2]) => {
    const copy = copyFromSent('xcom', 'X', sent);
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [copy] }, { openUrl: () => {} }, true);
    return [...row.querySelectorAll<HTMLElement>('[data-action]')].map((b) => b.dataset.action);
  };
  const held = (why: 'signed_out' | 'page_not_answering') => [{ channel: 'xcom', source_path: 'notes/a.md', outcome: 'held' as const, why }];

  test('signed out offers the sign-in, not a send that cannot succeed', () => {
    expect(actionsOf(held('signed_out'))).toEqual(['reconnect', 'skip']);
  });

  test('held for another reason can be sent again', () => {
    expect(actionsOf(held('page_not_answering'))).toEqual(['retry', 'skip']);
  });
});

test('a copy the network cannot edit links to the one already posted', () => {
  const url = 'https://bsky.app/profile/a/post/1';
  const copy = copyFromSent('bluesky', 'Bluesky', [{ channel: 'bluesky', outcome: 'already_posted', url }]);
  const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [copy] }, { openUrl: () => {} }, true);
  expect(row.querySelector<HTMLElement>('.moss-link')?.dataset.tooltip).toBe(url);
});

describe('copyFromSent outcomes', () => {
  const one = (o: Record<string, unknown>) => copyFromSent('bluesky', 'Bluesky', [{ channel: 'bluesky', ...o } as never]);

  test('a deleted copy says it was deleted, in the reader\'s language, not as a stored sentence', () => {
    const copy = one({ outcome: 'deleted' });
    expect(copy.state).toBe('deleted');
    expect(copy.message).toBeUndefined();
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [copy] }, { openUrl: () => {} }, true);
    expect(row.textContent).toContain('Deleted on Bluesky');
  });

  test('an unchanged copy reads as posted', () => {
    expect(one({ outcome: 'unchanged' }).state).toBe('posted');
  });

  test('an updated copy reads updated, with its link', () => {
    const c = one({ outcome: 'updated', url: 'https://bsky.app/p/1' });
    expect(c.state).toBe('updated');
    expect(c.url).toBe('https://bsky.app/p/1');
  });

  test('an open page whose editor took none of the text says so in its row, which stays open', () => {
    const c = one({ outcome: 'open', refused: { cause: 'content', reason: 'The article was not put into Bluesky' } });
    expect(c.state).toBe('in-editor');
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [c] }, { openUrl: () => {} }, true);
    expect(row.textContent).toContain('The article was not put into Bluesky');
    expect(one({ outcome: 'open' }).message).toBeUndefined();
  });

  test('a draft the editor cut short says about how much is missing, while its page is open and after', () => {
    const cut = { cause: 'cut', reason: 'Bluesky left out part of the text', cut: 3314 };
    const row = (c: ReturnType<typeof one>) => buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [c] }, { openUrl: () => {} }, true);
    const open = one({ outcome: 'open', refused: cut });
    expect(open.state).toBe('in-editor');
    expect(row(open).textContent).toContain('About 3314 characters are missing from the draft in Bluesky');
    const shut = row(one({ outcome: 'refused', ...cut }));
    expect(shut.textContent).toContain('About 3314 characters are missing from the draft in Bluesky');
    expect([...shut.querySelectorAll<HTMLElement>('[data-action]')].map((b) => b.dataset.action)).toEqual(['retry', 'skip']);
    expect(one({ outcome: 'refused', cause: 'cut', reason: 'x' }).message).toContain('Part of the text is missing');
  });

  test('an open page whose fill was refused for no stated reason reads as open, never as advice to try again', () => {
    const c = one({ outcome: 'open', refused: { cause: 'unknown', reason: 'the editor differs' } });
    expect(c.state).toBe('in-editor');
    expect(c.message).toBeUndefined();
  });

  test('a copy that failed for another reason offers the sign-in when its account is signed out now', () => {
    const failed = { ...one({ outcome: 'refused', cause: 'unknown', reason: 'x' }), signedOut: true };
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [failed] }, { openUrl: () => {} }, true);
    expect([...row.querySelectorAll<HTMLElement>('[data-action]')].map((b) => b.dataset.action)).toEqual(['reconnect', 'retry', 'skip']);
  });

  test('an auth refusal fails with the network\'s own reason', () => {
    const c = one({ outcome: 'refused', cause: 'auth', reason: 'Token expired' });
    expect(c.state).toBe('failed');
    expect(c.cause).toBe('auth');
    expect(c.message).toBe('Token expired');
  });

  test('a saved draft names what the editor did not take, by file name', () => {
    const c = one({ outcome: 'handed_off', text: '', open_url: null, missing: ['https://example.org/a/b%20c.png?v=1', 'title'] });
    expect(c.state).toBe('draft-saved');
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [c] }, { openUrl: () => {} }, true);
    expect(row.textContent).toContain('Draft saved in Bluesky · not placed: b c.png, title');
  });

  test('a posted copy names the pictures it went out without, on a row that is open', () => {
    const c = one({ outcome: 'posted', url: 'https://articles.example.net/p/1', missing: ['https://example.org/a/b%20c.png?v=1'] });
    expect(c.state).toBe('posted');
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [c] }, { openUrl: () => {} });
    expect(row.querySelector<HTMLElement>('.receipt-copies')!.hidden).toBe(false);
    expect(row.textContent).toContain('Posted · not placed: b c.png');
    expect(row.querySelector('[data-action]')).toBeNull();
  });

  test.each([
    { outcome: 'posted', url: 'https://articles.example.net/p/1' },
    { outcome: 'handed_off', text: '', open_url: null, scheduled: true },
  ] as const)('a copy that is out names no title, only its pictures: $outcome', (out) => {
    expect(one({ ...out, missing: ['title', 'https://example.org/a.png'] }).missing).toEqual(['a.png']);
    const titled = one({ ...out, missing: ['title'] });
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [titled] }, { openUrl: () => {} });
    expect(row.querySelector<HTMLElement>('.receipt-copies')!.hidden).toBe(true);
    expect(row.textContent).not.toContain('not placed');
  });

  test('a scheduled copy names the pictures it will go out without', () => {
    const c = one({ outcome: 'handed_off', text: '', open_url: null, scheduled: true, missing: ['https://example.org/a.png'] });
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [c] }, { openUrl: () => {} });
    expect(row.textContent).toContain('Scheduled in Bluesky · not placed: a.png');
  });

  test('a signed-out hold is held, and its row offers Reconnect', () => {
    const c = one({ outcome: 'held', why: 'signed_out' });
    expect(c.state).toBe('held');
    expect(c.why).toBe('signed_out');
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [c] }, { openUrl: () => {} }, true);
    expect(row.querySelector('[data-action="reconnect"]')).not.toBeNull();
  });

  test('a channel the page does not name says it is off, with nothing to retry', () => {
    const c = one({ outcome: 'held', why: 'not_named' });
    const row = buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [c] }, { openUrl: () => {} }, true);
    expect(row.textContent).toContain(t('copies.held.not_named'));
    expect(row.querySelector('[data-action]')).toBeNull();
  });
});

test.each(['handed_off', 'posted', 'deleted', 'unconfirmed'] as const)('a local save error preserves the %s result on the receipt', (outcome) => {
  const answer = { channel: 'social', source_path: 'a.md', outcome };
  const rowText = (write_back?: string) => {
    const copy = copyFromSent('social', 'Social', [{ ...answer, write_back }]);
    return buildCopiesRow({ kind: 'new', post: 'a.md', copies: [copy] }, { openUrl: () => {} }, true).querySelector('.receipt-copies .receipt-detail-line1 span')!.textContent!;
  };
  const message = rowText('internal details');
  expect(message).toContain(rowText());
  expect(message).toContain('couldn’t save');
  expect(message).not.toContain('internal details');
});

describe('a skipped copy', () => {
  const answer = (outcome: 'posted' | 'refused') => [{ channel: 'xcom', source_path: 'notes/a.md', outcome, url: 'https://x.example/1', missing: [], cause: 'network' as const, reason: 'no' }];
  const stateAfterSkip = (outcome: 'posted' | 'refused') => copyFromSent('xcom', 'X', withoutSkipped(answer(outcome), new Set(['xcom']))).state;

  test('that turns out published shows as posted, not hidden', () => {
    expect(stateAfterSkip('posted')).toBe('posted');
  });

  test('that was refused is nothing to act on', () => {
    expect(stateAfterSkip('refused')).toBe('skipped');
  });
});

describe('an unconfirmed copy row', () => {
  const rowOf = (author_looks: boolean) => {
    const copy = copyFromSent('xcom', 'X', [{ channel: 'xcom', outcome: 'unconfirmed', author_looks }]);
    return buildCopiesRow({ kind: 'new', post: 'notes/a.md', copies: [copy] }, { openUrl: () => {} }, true);
  };
  const actions = (row: HTMLElement) => [...row.querySelectorAll<HTMLElement>('[data-action]')].map((b) => b.dataset.action);

  test('moss cannot look up says to check the network, with Try again and adopt', () => {
    const row = rowOf(true);
    expect(row.textContent).toContain(t('copies.state.not_confirmed', { name: 'X' }));
    expect(actions(row)).toEqual(['retry', 'adopt']);
  });

  test('of an API keeps its own words and buttons', () => {
    const row = rowOf(false);
    expect(row.textContent).toContain(t('copies.state.uncertain', { name: 'X' }));
    expect(row.textContent).not.toContain(t('copies.state.not_confirmed', { name: 'X' }));
    expect(actions(row)).toEqual(['check', 'post-anyway', 'adopt']);
  });
});
