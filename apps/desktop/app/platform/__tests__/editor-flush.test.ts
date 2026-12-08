/**
 * The desktop's save handshake (`flushEditor`, and the host's `onSaveRequest`): the shell (or Rust) sends `editor:flush-save`
 * with a token, the editor's webview answers `editor:flush-save-done` with the
 * same token, and the asker waits a bounded time for it.
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';

type Handler = (event: { payload: unknown }) => void | Promise<void>;
const handlers = new Map<string, Set<Handler>>();
const sent: Array<{ event: string; payload: unknown }> = [];
const order: string[] = [];

const emit = vi.fn(async (event: string, payload: unknown) => {
  order.push(`emit ${event}`);
  sent.push({ event, payload });
  for (const h of handlers.get(event) ?? []) await h({ payload });
});
const listen = vi.fn(async (event: string, handler: Handler) => {
  order.push(`listen ${event}`);
  if (!handlers.has(event)) handlers.set(event, new Set());
  handlers.get(event)!.add(handler);
  return () => { handlers.get(event)?.delete(handler); };
});

vi.mock('../listen', () => ({
  emit: (event: string, payload: unknown) => emit(event, payload),
  listen: (event: string, handler: Handler) => listen(event, handler),
}));

import { answerSaveRequests, flushEditor, FLUSH_SAVE_TIMEOUT_MS } from '../editor-flush';

beforeEach(() => {
  handlers.clear();
  sent.length = 0;
  order.length = 0;
});

afterEach(() => vi.useRealTimers());

describe('flushEditor', () => {
  test('is answered by the editor under its own token', async () => {
    const unlisten = await answerSaveRequests(async () => true);
    expect(await flushEditor()).toEqual({ flushed: true, timedOut: false });
    const request = sent.find((e) => e.event === 'editor:flush-save')!;
    const answer = sent.find((e) => e.event === 'editor:flush-save-done')!;
    expect((request.payload as { token: string }).token).toMatch(/^flush-\d+-[a-z0-9]+$/);
    expect(answer.payload).toEqual({ token: (request.payload as { token: string }).token, ok: true });
    unlisten();
  });

  test('listens for the answer before it sends the request', async () => {
    vi.useFakeTimers();
    const flushing = flushEditor();
    await vi.advanceTimersByTimeAsync(FLUSH_SAVE_TIMEOUT_MS + 100);
    await flushing;
    expect(order).toEqual(['listen editor:flush-save-done', 'emit editor:flush-save']);
  });

  test('ignores an answer carrying another token', async () => {
    await listen('editor:flush-save', async () => {
      await emit('editor:flush-save-done', { token: 'someone-else', ok: true });
    });
    vi.useFakeTimers();
    const flushing = flushEditor();
    await vi.advanceTimersByTimeAsync(FLUSH_SAVE_TIMEOUT_MS + 100);
    expect(await flushing).toEqual({ flushed: false, timedOut: true });
  });

  test('times out when no editor answers', async () => {
    vi.useFakeTimers();
    const flushing = flushEditor();
    await vi.advanceTimersByTimeAsync(FLUSH_SAVE_TIMEOUT_MS + 100);
    expect(await flushing).toEqual({ flushed: false, timedOut: true });
  });

  test('waits for a slow editor', async () => {
    await answerSaveRequests(() => new Promise((r) => setTimeout(() => r(true), 50)));
    expect(await flushEditor()).toEqual({ flushed: true, timedOut: false });
  });
});

describe('answerSaveRequests', () => {
  test('answers with the handler verdict', async () => {
    await answerSaveRequests(async () => false);
    await emit('editor:flush-save', { token: 't1' });
    expect(sent.find((e) => e.event === 'editor:flush-save-done')?.payload).toEqual({ token: 't1', ok: false });
  });
});
