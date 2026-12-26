/**
 * Tests for gatherComposerContext — specifically that the audience scope is
 * derived from the article path (deriveScopeFromPath SSOT) and NOT
 * overwritten by the stored emailGetSendMode value.
 */

import { describe, it, expect, vi, beforeEach } from 'vitest';

// Hoist all mock factories so they are set up before module import.
const mocks = vi.hoisted(() => ({
  getArticleEmailDefaults: vi.fn(),
  readProjectFile: vi.fn(),
  parseFrontmatter: vi.fn(),
  emailDraftGetOrSeed: vi.fn(),
  getIdentity: vi.fn(),
  emailSiteLangs: vi.fn(),
  emailListSubscribers: vi.fn(),
  emailGetSendMode: vi.fn(),
  emailSyncSubscribers: vi.fn(),
  emailAwaitedReaders: vi.fn(),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/engine", async () => ({ engine: (await import('../../../bindings')).commands }));
vi.mock('../../../bindings', () => ({
  commands: {
    getArticleEmailDefaults: (...a: unknown[]) => mocks.getArticleEmailDefaults(...a),
    readProjectFile: (...a: unknown[]) => mocks.readProjectFile(...a),
    parseFrontmatter: (...a: unknown[]) => mocks.parseFrontmatter(...a),
    emailDraftGetOrSeed: (...a: unknown[]) => mocks.emailDraftGetOrSeed(...a),
    getIdentity: (...a: unknown[]) => mocks.getIdentity(...a),
    emailSiteLangs: (...a: unknown[]) => mocks.emailSiteLangs(...a),
    emailListSubscribers: (...a: unknown[]) => mocks.emailListSubscribers(...a),
    emailGetSendMode: (...a: unknown[]) => mocks.emailGetSendMode(...a),
    emailSyncSubscribers: (...a: unknown[]) => mocks.emailSyncSubscribers(...a),
    emailAwaitedReaders: (...a: unknown[]) => mocks.emailAwaitedReaders(...a),
  },
}));

import { gatherComposerContext, postAudience, pullSubscribers } from '../composer-context';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';

const okNull = { status: 'ok' as const, data: null };
const err = { status: 'error' as const, error: 'not found' };

function setupDefaults(): void {
  mocks.emailAwaitedReaders.mockResolvedValue({ status: 'ok', data: [] });
  mocks.getArticleEmailDefaults.mockResolvedValue({
    status: 'ok',
    data: { title: 'Hello', preview: 'A preview', site_email_local_part: 'newsletter' },
  });
  mocks.readProjectFile.mockResolvedValue({ status: 'ok', data: '# Hello\n\nBody.' });
  mocks.parseFrontmatter.mockResolvedValue({ status: 'error', error: 'no frontmatter' });
  mocks.emailDraftGetOrSeed.mockResolvedValue({
    status: 'ok',
    data: { subject: 'Hello', preview: 'A preview', body: '# Hello\n\nBody.' },
  });
  mocks.getIdentity.mockResolvedValue({ status: 'ok', data: { email: 'user@example.com' } });
  // A two-language site: `en/` and `zh/` are its declared language sections.
  mocks.emailSiteLangs.mockResolvedValue({ status: 'ok', data: [{ scope: 'en', lang: 'English' }, { scope: 'zh', lang: '中文' }] });
  mocks.emailListSubscribers.mockResolvedValue({
    status: 'ok',
    data: [
      { email: 'a@x.com', scope: 'en', status: 'confirmed', subscribedAt: '', legacyPreScope: false },
      { email: 'b@x.com', scope: 'en', status: 'confirmed', subscribedAt: '', legacyPreScope: false },
      { email: 'c@x.com', scope: 'zh', status: 'confirmed', subscribedAt: '', legacyPreScope: false },
    ],
  });
  // emailGetSendMode is NOT called by gatherComposerContext —
  // but we set it up anyway so a stale call would be detectable.
  mocks.emailGetSendMode.mockResolvedValue({ status: 'ok', data: { mode: 'scope', value: 'zh' } });
}

describe('gatherComposerContext: audienceScope = deriveScopeFromPath SSOT', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setupDefaults();
  });

  it('audienceScope equals the path-derived scope for a multi-lang article path', async () => {
    // Article is under "en/" → deriveScopeFromPath returns "en"
    const ctx = await gatherComposerContext('/project', 'en/posts/hello.md', 'https://example.com/en/posts/hello');
    expect(ctx.audienceScope).toBe('en');
    // Must NOT be overwritten by the stored send mode (which was "zh" above)
    expect(ctx.audienceScope).not.toBe('zh');
  });

  it('audienceScope is "" for a single-lang article (no language prefix)', async () => {
    const ctx = await gatherComposerContext('/project', 'posts/hello.md', 'https://example.com/posts/hello');
    expect(ctx.audienceScope).toBe('');
  });

  it('audienceCount uses countDeliverable with the path-derived scope', async () => {
    // Subscribers: 2 × en, 1 × zh. Path = "en/..." → scope="en" → count=2
    const ctx = await gatherComposerContext('/project', 'en/posts/hello.md', 'https://example.com');
    expect(ctx.audienceCount).toBe(2);
  });

  it('audienceCount counts ALL deliverable when scope is "" (single-lang site)', async () => {
    // Path has no lang prefix → scope="" → count all 3 deliverable
    const ctx = await gatherComposerContext('/project', 'posts/hello.md', 'https://example.com');
    expect(ctx.audienceCount).toBe(3);
  });

  it('emailGetSendMode is NOT called by gatherComposerContext (SSOT is path, not stored mode)', async () => {
    await gatherComposerContext('/project', 'en/posts/hello.md', 'https://example.com');
    expect(mocks.emailGetSendMode).not.toHaveBeenCalled();
  });

  it('articleScope is set to the path-derived scope independently of audienceScope', async () => {
    const ctx = await gatherComposerContext('/project', 'en/posts/hello.md', 'https://example.com');
    expect(ctx.articleScope).toBe('en');
    expect(ctx.audienceScope).toBe(ctx.articleScope);
  });
});

describe('the scope is a language only when the site declares it', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setupDefaults();
  });

  it('a one-language site whose newsletter folder is `td/` sends to every subscriber', async () => {
    mocks.emailSiteLangs.mockResolvedValue({ status: 'ok', data: [] });
    const ctx = await gatherComposerContext('/project', 'td/tide-notes-4.md', 'https://example.com/td/tide-notes-4');
    expect(ctx.articleScope).toBe('');
    expect(ctx.audienceCount).toBe(3);
  });

  it('a declared section the name pattern misses (`zh-hans/`) is the scope', async () => {
    mocks.emailSiteLangs.mockResolvedValue({ status: 'ok', data: [{ scope: 'en', lang: 'English' }, { scope: 'zh-hans', lang: '简体中文' }] });
    const ctx = await gatherComposerContext('/project', 'zh-hans/posts/hello.md', 'https://example.com');
    expect(ctx.articleScope).toBe('zh-hans');
  });

  it('when the language list cannot be read, a language-like folder still narrows the send', async () => {
    mocks.emailSiteLangs.mockResolvedValue({ status: 'error', error: 'no build' });
    const ctx = await gatherComposerContext('/project', 'en/posts/hello.md', 'https://example.com');
    expect(ctx.articleScope).toBe('en');
    expect(ctx.audienceCount).toBe(2);
  });
});

// ── fromName seeded from site_email_local_part (not hostname) ──────────

describe('fromName seeded from site_email_local_part', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setupDefaults();
  });

  it('fromName is seeded from site_email_local_part, not the URL hostname', async () => {
    // setupDefaults sets site_email_local_part = 'newsletter'
    // URL hostname would be 'example' (first label of example.com)
    const ctx = await gatherComposerContext('/project', 'posts/hello.md', 'https://example.com/posts/hello');
    expect(ctx.fromName).toBe('newsletter');
    // Must NOT be the hostname-derived value
    expect(ctx.fromName).not.toBe('example');
  });

  it('fromName matches site_email_local_part when it differs from hostname', async () => {
    mocks.getArticleEmailDefaults.mockResolvedValue({
      status: 'ok',
      data: { title: 'Post', preview: '', site_email_local_part: 'my-custom-slug' },
    });
    const ctx = await gatherComposerContext('/project', 'posts/hello.md', 'https://myblog.com/posts/hello');
    expect(ctx.fromName).toBe('my-custom-slug');
  });

  it('fromName falls back to "newsletter" (the fallback siteEmailLocalPart) when defaults fail', async () => {
    mocks.getArticleEmailDefaults.mockResolvedValue({ status: 'error', error: 'not found' });
    const ctx = await gatherComposerContext('/project', 'posts/hello.md', 'https://example.com');
    // siteEmailLocalPart falls back to 'newsletter' → fromName = 'newsletter'
    expect(ctx.fromName).toBe('newsletter');
  });

  it('siteName is still available (derived from URL hostname, not changed)', async () => {
    const ctx = await gatherComposerContext('/project', 'posts/hello.md', 'https://example.com/posts/hello');
    // siteName comes from URL parsing, unchanged
    expect(ctx.siteName).toBe('example');
  });
});

describe('the draft body comes from Rust, frontmatter-free', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setupDefaults();
  });

  it('uses the draft body as returned and never reads or splits the article itself', async () => {
    mocks.emailDraftGetOrSeed.mockResolvedValue({
      status: 'ok',
      data: { subject: '', preview: '', body: 'Body text.' },
    });
    const ctx = await gatherComposerContext('/proj', 'posts/a.md', 'https://example.com/posts/a/');
    expect(ctx.body).toBe('Body text.');
    expect(ctx).not.toHaveProperty('seedFrontmatterBlock');
    expect(mocks.readProjectFile).not.toHaveBeenCalled();
    expect(mocks.parseFrontmatter).not.toHaveBeenCalled();
    expect(mocks.emailDraftGetOrSeed).toHaveBeenCalledWith('/proj', 'posts/a.md');
  });

  it('passes on that a saved draft may hold members-only text', async () => {
    mocks.emailDraftGetOrSeed.mockResolvedValue({ status: 'ok', data: { subject: '', preview: '', body: '', may_hold_members_text: true } });
    expect((await gatherComposerContext('/proj', 'posts/a.md', 'u')).mayHoldMembersText).toBe(true);
  });

  it('keeps every left-out address, whatever the list says of the reader', async () => {
    mocks.emailDraftGetOrSeed.mockResolvedValue({
      status: 'ok',
      data: { subject: '', preview: '', body: '', left_out: ['held@x.com', 'gone@x.com'] },
    });
    mocks.emailListSubscribers.mockResolvedValue({
      status: 'ok',
      data: [{ email: 'held@x.com', scope: '', status: 'held', subscribedAt: '' }],
    });
    expect((await gatherComposerContext('/proj', 'posts/a.md', 'u')).leftOut).toEqual(['held@x.com', 'gone@x.com']);
  });
});

describe('readers who are still uploading', () => {
  const queued = (n: number) => ({ email: `reader${n}@example.test`, status: 'queued', scope: '' });
  const rows = Array.from({ length: 99 }, (_, n) => queued(n));
  beforeEach(() => {
    vi.clearAllMocks();
    setupDefaults();
    mocks.emailListSubscribers.mockResolvedValue({ status: 'ok', data: rows });
    mocks.emailAwaitedReaders.mockResolvedValue({ status: 'ok', data: rows.map((r) => r.email) });
  });

  it('count from the start, in the composer and beside the post, and can be left out', async () => {
    mocks.emailDraftGetOrSeed.mockResolvedValue({ status: 'ok', data: { subject: 's', preview: '', body: '', left_out: ['reader5@example.test'] } });
    const ctx = await gatherComposerContext('/site', 'first.md', 'https://example.com');
    expect(ctx.audienceCount).toBe(99);
    expect(ctx.leftOut).toEqual(['reader5@example.test']);
    expect((await postAudience('/site', null))?.count).toBe(99);
  });

  it('count when their upload ends while the two lists are read', async () => {
    // The upload ends as soon as either list has been read.
    let uploaded = false;
    const read = <T,>(before: T, after: T) => async () => {
      const data = uploaded ? after : before;
      uploaded = true;
      return { status: 'ok', data };
    };
    mocks.emailListSubscribers.mockImplementation(read(rows, rows.map((r) => ({ ...r, status: 'unverified' }))));
    mocks.emailAwaitedReaders.mockImplementation(read(rows.map((r) => r.email), []));
    expect((await postAudience('/site', null))?.count).toBe(99);
  });

  it('leaves out of the count whoever a letter does not wait for', async () => {
    mocks.emailAwaitedReaders.mockResolvedValue({ status: 'ok', data: ['reader1@example.test'] });
    expect((await postAudience('/site', null))?.count).toBe(1);
    mocks.emailAwaitedReaders.mockResolvedValue({ status: 'error', error: 'x' });
    expect((await postAudience('/site', null))?.count).toBe(0);
  });
});

describe('postAudience: the readers one send of a post reaches', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setupDefaults();
  });

  it('counts the post\'s language section, as the composer does, and the whole list off a post', async () => {
    expect(await postAudience('/site', 'zh/a.md')).toEqual({ count: 1, scope: 'zh' });
    expect(await postAudience('/site', 'en/a.md')).toEqual({ count: 2, scope: 'en' });
    expect(await postAudience('/site', null)).toEqual({ count: 3, scope: '' });
  });

  it('is null when the list cannot be read, never a confident zero', async () => {
    mocks.emailListSubscribers.mockResolvedValue(err);
    expect(await postAudience('/site', 'zh/a.md')).toBeNull();
  });
});

describe('pullSubscribers', () => {
  it('a pull that lands tells every count on screen; one that fails says nothing', async () => {
    const heard = vi.fn();
    const off = eventBus.on(Events.EMAIL_SUBSCRIBERS_CHANGED, heard);
    mocks.emailSyncSubscribers.mockResolvedValue({ status: 'ok', data: 1 });
    await pullSubscribers('/site');
    expect(heard).toHaveBeenCalledTimes(1);
    mocks.emailSyncSubscribers.mockResolvedValue(err);
    await pullSubscribers('/site');
    expect(heard).toHaveBeenCalledTimes(1);
    off();
  });

  it('a pull that lands after the wait gave up still tells every count on screen', async () => {
    vi.useFakeTimers();
    const heard = vi.fn();
    const off = eventBus.on(Events.EMAIL_SUBSCRIBERS_CHANGED, heard);
    let land!: (v: unknown) => void;
    mocks.emailSyncSubscribers.mockReturnValue(new Promise((r) => { land = r; }));
    const waiting = pullSubscribers('/site');
    await vi.advanceTimersByTimeAsync(5000);
    await waiting;
    expect(heard).not.toHaveBeenCalled();
    land({ status: 'ok', data: 1 });
    await vi.advanceTimersByTimeAsync(0);
    expect(heard).toHaveBeenCalledTimes(1);
    off();
    vi.useRealTimers();
  });
});
