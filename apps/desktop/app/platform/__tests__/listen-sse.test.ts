/**
 * `platform/listen.ts`'s BROWSER branch: SSE framing, demultiplexing, teardown.
 *
 * This is the frame→handler half of the event carrier. The producer→frame half
 * is `event_stream_delivers_a_published_event_to_a_browser` in
 * `crates/moss-build/src/ops/serve/router_tests.rs`, which drives a real server
 * over real HTTP; there is no point re-mocking it here. What jsdom CAN see, and
 * Rust cannot, is what the module does with the bytes: whether it splits
 * records correctly, routes by name, stops delivering after `unlisten`, and
 * closes the connection when the last subscriber leaves.
 *
 * The stream is synthesized rather than recorded so a partial chunk — a record
 * split mid-JSON across two reads — can be exercised deliberately. That is the
 * case a happy-path recording never produces and a naive parser always fails.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

// `test-setup-desktop.ts` mocks `../listen` globally, because almost every
// other suite only wants its call sites to stop reaching Tauri. This suite is
// about the module itself, so it needs the real one.
vi.unmock('../listen');

// `listen.ts` imports the token helper; a browser test supplies it directly.
vi.mock('../invoke', () => ({ carrierToken: async () => 'test-token' }));

/** Feed chunks into a fake `fetch`, one connection at a time. */
function streamOf(chunks: string[]): Response {
  const encoder = new TextEncoder();
  let i = 0;
  const body = {
    getReader() {
      return {
        read: async () =>
          i < chunks.length
            ? { done: false, value: encoder.encode(chunks[i++]) }
            : // Park forever: a real stream stays open, and returning `done`
              // would send the module into its reconnect path mid-assertion.
              new Promise<never>(() => {}),
        cancel: async () => {},
      };
    },
    cancel: async () => {},
  };
  return { ok: true, status: 200, body } as unknown as Response;
}

const frame = (name: string, payload: unknown) =>
  `data: ${JSON.stringify({ name, payload })}\n\n`;

let listen: typeof import('../listen').listen;
let fetchMock: ReturnType<typeof vi.fn>;

beforeEach(async () => {
  vi.resetModules();
  // Not in Tauri: the browser branch is the subject.
  delete (globalThis as { __TAURI__?: unknown }).__TAURI__;
  fetchMock = vi.fn();
  vi.stubGlobal('fetch', fetchMock);
  ({ listen } = await import('../listen'));
});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** Let the module's fetch → read → dispatch microtask chain settle. */
const settle = () => new Promise((r) => setTimeout(r, 0));

describe('platform/listen over SSE', () => {
  it('delivers a frame to the handler registered for its name', async () => {
    fetchMock.mockResolvedValue(streamOf([frame('moss-event', { kind: 'BuildComplete' })]));
    const seen: unknown[] = [];
    await listen('moss-event', (e) => seen.push(e.payload));
    await settle();

    expect(seen).toEqual([{ kind: 'BuildComplete' }]);
  });

  it('sends the carrier token and asks for an event stream', async () => {
    fetchMock.mockResolvedValue(streamOf([]));
    await listen('moss-event', () => {});
    await settle();

    expect(fetchMock).toHaveBeenCalledWith(
      '/__moss/events',
      expect.objectContaining({
        headers: expect.objectContaining({
          'X-Moss-Token': 'test-token',
          Accept: 'text/event-stream',
        }),
      }),
    );
    // The token must never travel in the URL — it would land in every access log.
    expect(fetchMock.mock.calls[0][0]).not.toContain('test-token');
  });

  it('routes by name: one stream, several subscribers, no cross-talk', async () => {
    fetchMock.mockResolvedValue(
      streamOf([
        frame('moss-event', { kind: 'A' }),
        frame('detached-tasks', [{ id: 1 }]),
        frame('moss-event', { kind: 'B' }),
      ]),
    );
    const bus: unknown[] = [];
    const tasks: unknown[] = [];
    await listen('moss-event', (e) => bus.push(e.payload));
    await listen('detached-tasks', (e) => tasks.push(e.payload));
    await settle();

    expect(bus).toEqual([{ kind: 'A' }, { kind: 'B' }]);
    expect(tasks).toEqual([[{ id: 1 }]]);
    // One connection serves both names.
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it('reassembles a record split across two reads', async () => {
    const whole = frame('moss-event', { kind: 'Split' });
    const cut = Math.floor(whole.length / 2);
    fetchMock.mockResolvedValue(streamOf([whole.slice(0, cut), whole.slice(cut)]));
    const seen: unknown[] = [];
    await listen('moss-event', (e) => seen.push(e.payload));
    await settle();

    expect(seen).toEqual([{ kind: 'Split' }]);
  });

  it('ignores keep-alive comments and unknown field lines', async () => {
    fetchMock.mockResolvedValue(
      streamOf([': keep-alive\n\n', 'event: ignored\nid: 7\n\n', frame('moss-event', { kind: 'C' })]),
    );
    const seen: unknown[] = [];
    await listen('moss-event', (e) => seen.push(e.payload));
    await settle();

    expect(seen).toEqual([{ kind: 'C' }]);
  });

  it('stops delivering after unlisten, and leaves other subscribers alone', async () => {
    let push!: (chunk: string) => void;
    const queue: string[] = [];
    const encoder = new TextEncoder();
    const pending: ((v: { done: false; value: Uint8Array }) => void)[] = [];
    push = (chunk) => {
      const waiter = pending.shift();
      if (waiter) waiter({ done: false, value: encoder.encode(chunk) });
      else queue.push(chunk);
    };
    fetchMock.mockResolvedValue({
      ok: true,
      status: 200,
      body: {
        getReader: () => ({
          read: () =>
            queue.length
              ? Promise.resolve({ done: false, value: encoder.encode(queue.shift()!) })
              : new Promise((r) => pending.push(r as never)),
          cancel: async () => {},
        }),
      },
    } as unknown as Response);

    const a: unknown[] = [];
    const b: unknown[] = [];
    const unlistenA = await listen('moss-event', (e) => a.push(e.payload));
    await listen('moss-event', (e) => b.push(e.payload));
    await settle();

    push(frame('moss-event', { kind: 'first' }));
    await settle();
    unlistenA();
    push(frame('moss-event', { kind: 'second' }));
    await settle();

    expect(a).toEqual([{ kind: 'first' }]);
    expect(b).toEqual([{ kind: 'first' }, { kind: 'second' }]);
  });

  it('aborts the connection when the last subscriber goes away', async () => {
    let signal: AbortSignal | undefined;
    fetchMock.mockImplementation((_url: string, init: RequestInit) => {
      signal = init.signal ?? undefined;
      return Promise.resolve(streamOf([]));
    });
    const unlisten = await listen('moss-event', () => {});
    await settle();
    expect(signal?.aborted).toBe(false);

    unlisten();
    expect(signal?.aborted).toBe(true);
  });

  it('`once` fires a single time', async () => {
    fetchMock.mockResolvedValue(
      streamOf([frame('moss-event', { kind: 'A' }), frame('moss-event', { kind: 'B' })]),
    );
    const { once } = await import('../listen');
    const seen: unknown[] = [];
    await once('moss-event', (e) => seen.push(e.payload));
    await settle();

    expect(seen).toEqual([{ kind: 'A' }]);
  });
});
