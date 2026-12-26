/** The tab that asked for a link opens once it is pressed, wherever that is. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

const MINUTE = 60_000;
const answer = (status: number, body?: unknown) => new Response(body ? JSON.stringify(body) : null, { status });
const waiting = () => answer(204);

describe('waiting for the mailed link', () => {
  let asks: ReturnType<typeof vi.fn<typeof fetch>>;
  let reload: ReturnType<typeof vi.fn>;
  let waitForLink: () => void;
  let seen: DocumentVisibilityState;

  const see = (state: DocumentVisibilityState) => {
    seen = state;
    document.dispatchEvent(new Event('visibilitychange'));
  };
  const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);

  // An hour on for each test, so no earlier test's module still has a link to wait for.
  let start = Date.now();
  beforeEach(async () => {
    vi.useFakeTimers({ now: (start += 60 * MINUTE) });
    vi.resetModules();
    seen = 'visible';
    vi.spyOn(document, 'visibilityState', 'get').mockImplementation(() => seen);
    asks = vi.fn<typeof fetch>(async () => waiting());
    reload = vi.fn();
    vi.stubGlobal('fetch', asks);
    vi.stubGlobal('location', { reload });
    ({ waitForLink } = await import('../reader.js'));
  });
  afterEach(() => {
    window.dispatchEvent(new Event('pagehide'));
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  test('asks every 3 seconds while seen, every 15 while hidden, and at once when seen again', async () => {
    waitForLink();
    await pass(9000);
    expect(asks.mock.calls.map(([url]) => url)).toEqual(Array(3).fill('/_moss/account/pending'));
    see('hidden');
    await pass(30_000);
    expect(asks).toHaveBeenCalledTimes(5);
    see('visible');
    await pass(0);
    expect(asks).toHaveBeenCalledTimes(6);
  });

  test('a signed-in answer reloads once and ends the asking', async () => {
    asks.mockResolvedValueOnce(waiting()).mockResolvedValueOnce(answer(200, { signed_in: true }));
    waitForLink();
    await pass(MINUTE);
    see('visible');
    await pass(MINUTE);
    expect(reload).toHaveBeenCalledTimes(1);
    expect(asks).toHaveBeenCalledTimes(2);
  });

  test('a link pressed without approving leaves the page shut and ends the asking', async () => {
    asks.mockResolvedValueOnce(answer(410));
    waitForLink();
    await pass(MINUTE);
    expect(asks).toHaveBeenCalledTimes(1);
    expect(reload).not.toHaveBeenCalled();
  });

  test('a refusal or a dead network waits for the next turn', async () => {
    asks.mockResolvedValueOnce(answer(429)).mockRejectedValueOnce(new TypeError('offline'));
    waitForLink();
    await pass(8999);
    expect(asks).toHaveBeenCalledTimes(2);
    await pass(1);
    expect(asks).toHaveBeenCalledTimes(3);
  });

  test('stops with the link, after 15 minutes', async () => {
    waitForLink();
    await pass(15 * MINUTE);
    const made = asks.mock.calls.length;
    expect(made).toBeLessThanOrEqual(300);
    see('visible');
    await pass(MINUTE);
    expect(asks).toHaveBeenCalledTimes(made);
  });

  test('a second ask keeps one loop', async () => {
    waitForLink();
    waitForLink();
    await pass(9000);
    expect(asks).toHaveBeenCalledTimes(3);
  });

  test('rests while the page is put away and goes on when it comes back', async () => {
    waitForLink();
    window.dispatchEvent(new Event('pagehide'));
    see('hidden');
    await pass(MINUTE);
    expect(asks).not.toHaveBeenCalled();
    seen = 'visible';
    window.dispatchEvent(new Event('pageshow'));
    await pass(3000);
    expect(asks).toHaveBeenCalledTimes(2);
  });
});
