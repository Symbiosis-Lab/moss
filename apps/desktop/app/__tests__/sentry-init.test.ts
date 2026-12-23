/**
 * The shell's crash-reporting client: what it starts with, the person's
 * answer, and the keys a report may hold.
 */

import { describe, test, expect, vi, beforeEach } from 'vitest';

const { sentryInitMock } = vi.hoisted(() => ({ sentryInitMock: vi.fn() }));
vi.mock('@sentry/browser', () => ({ init: sentryInitMock }));

import { initSentry, _resetForTesting } from '../sentry-init';

type Event = Record<string, any>;
let on = true;
const maySend = async () => on;

function start(release?: string) {
  initSentry('https://a@b.com/1', maySend, release);
  const opts = sentryInitMock.mock.calls[0][0];
  return { opts, beforeSend: opts.beforeSend as (e: Event) => Promise<Event | null> };
}

beforeEach(() => {
  _resetForTesting();
  sentryInitMock.mockClear();
  on = true;
});

describe('initSentry', () => {
  test('starts once, errors only, with no session or dropped-event reports', () => {
    const { opts } = start('moss@9.9.9');
    initSentry('https://a@b.com/1', maySend);
    expect(sentryInitMock).toHaveBeenCalledOnce();
    expect(opts).toMatchObject({
      dsn: 'https://a@b.com/1',
      release: 'moss@9.9.9',
      tracesSampleRate: 0,
      autoSessionTracking: false,
      sendClientReports: false,
    });
  });

  test('collects no breadcrumbs', () => {
    const { opts } = start();
    expect(opts.maxBreadcrumbs).toBe(0);
    const named = (...names: string[]) => names.map((name) => ({ name }));
    expect(opts.integrations(named('Breadcrumbs', 'GlobalHandlers'))).toEqual(named('GlobalHandlers'));
  });
});

describe("the person's answer", () => {
  test('is read as each event goes, so a new answer holds at once', async () => {
    const { beforeSend } = start();
    const event = { exception: { values: [{ type: 'Error' }] } };
    expect(await beforeSend(event)).not.toBeNull();
    on = false;
    expect(await beforeSend(event)).toBeNull();
    on = true;
    expect(await beforeSend(event)).not.toBeNull();
  });

  test('an answer that cannot be read, or an event that cannot be rebuilt, sends nothing', async () => {
    const { beforeSend } = start();
    const broken = { get exception(): never { throw new Error('broken'); } };
    expect(await beforeSend(broken)).toBeNull();
    _resetForTesting();
    sentryInitMock.mockClear();
    initSentry('https://a@b.com/1', async () => { throw new Error('no config'); });
    const unread = sentryInitMock.mock.calls[0][0].beforeSend;
    expect(await unread({ exception: { values: [{ type: 'Error' }] } })).toBeNull();
  });

  test('an answer that never comes sends nothing', async () => {
    vi.useFakeTimers();
    initSentry('https://a@b.com/1', () => new Promise(() => {}));
    const event = { exception: { values: [{ type: 'Error' }] } };
    const held = sentryInitMock.mock.calls[0][0].beforeSend(event);
    await vi.advanceTimersByTimeAsync(5000);
    expect(await Promise.race([held, Promise.resolve('waiting')])).toBeNull();
    vi.useRealTimers();
  });
});

describe('what a report may hold', () => {
  const TITLE = 'Leaving the harbour';

  test('only named keys leave, inside each container too', async () => {
    const bundle = 'tauri://localhost/assets/index-a1b2.js';
    const out = await start().beforeSend({
      event_id: 'e1', level: 'error', timestamp: 1, platform: 'javascript', release: 'moss@1', environment: 'production',
      sdk: { name: 'sentry', version: '8', packages: [{ name: TITLE }] },
      message: TITLE, transaction: TITLE, server_name: TITLE, fingerprint: [TITLE], logentry: { message: TITLE },
      user: { id: TITLE }, tags: { page: TITLE }, extra: { page: TITLE }, contexts: { os: { name: TITLE }, page: { t: TITLE } },
      breadcrumbs: [{ message: TITLE }], modules: { [TITLE]: '1' },
      request: { url: TITLE, query_string: TITLE, headers: { 'User-Agent': 'WebKit', Referer: TITLE } },
      exception: {
        values: [{
          type: 'TypeError', value: TITLE, module: TITLE, mechanism: { type: TITLE, data: { page: TITLE } },
          stacktrace: { frames: [{ filename: bundle, abs_path: TITLE, module: TITLE, function: 'Xe', lineno: 12, colno: 3, vars: { page: TITLE }, context_line: TITLE, pre_context: [TITLE] }] },
        }],
      },
    });
    expect(out).toEqual({
      type: undefined, event_id: 'e1', level: 'error', timestamp: 1, platform: 'javascript', release: 'moss@1', environment: 'production',
      sdk: { name: 'sentry', version: '8' },
      request: { headers: { 'User-Agent': 'WebKit' } },
      exception: { values: [{ type: 'TypeError', stacktrace: { frames: [{ filename: bundle, function: 'Xe', lineno: 12, colno: 3 }] } }] },
    });
  });

  test("an error's name passes only from the engine's list", async () => {
    const out = await start().beforeSend({ exception: { values: [{ type: 'Leaving' }, { type: 'RangeError' }, {}] } });
    expect(out!.exception.values.map((e: Event) => e.type)).toEqual(['Error', 'RangeError', 'Error']);
  });

  test("a frame outside the app's bundle keeps nothing", async () => {
    const frame = (filename: string) => ({ filename, function: 'leaving', lineno: 3 });
    const out = await start().beforeSend({
      exception: { values: [{ type: 'Error', stacktrace: { frames: [
        frame('http://localhost:4321/garden/first-draft/'),
        frame('tauri://localhost/assets/index-a1b2.js?v=notes.md'),
        frame('moss-plugin://localhost/assets/index.js'),
        { filename: 'tauri://localhost/assets/a.js', function: 'the harbour', lineno: 3 },
        {},
      ] } }] },
    });
    expect(out!.exception.values[0].stacktrace.frames).toEqual([
      { filename: '<other>' }, { filename: '<other>' }, { filename: '<other>' },
      { filename: 'tauri://localhost/assets/a.js', function: '<other>', lineno: 3 },
      { filename: '<other>' },
    ]);
  });

  test('a message without an error sends nothing', async () => {
    expect(await start().beforeSend({ message: TITLE })).toBeNull();
  });
});
