/** Switching away from the email composer waits for the editor to write its pending save. */
import { test, expect, vi } from 'vitest';

import type { FlushResult } from '../../platform/editor-flush';

let answer: (result: FlushResult) => void;
const flush = vi.fn(() => new Promise<FlushResult>((r) => { answer = r; }));
vi.mock('../../platform/editor-flush', () => ({ flushEditor: () => flush() }));

const emit = vi.hoisted(() => vi.fn());
vi.mock('../../platform/listen', () => ({ emit }));

import { EmailComposerPanelView } from '../email-composer-panel-view';

test('flush resolves only once the editor has answered', async () => {
  let done = false;
  const flushing = new EmailComposerPanelView().flush().then(() => { done = true; });
  await Promise.resolve();
  expect(flush).toHaveBeenCalledTimes(1);
  expect(done).toBe(false);
  answer({ flushed: true, timedOut: false });
  await flushing;
  expect(done).toBe(true);
});

test('a composer taken out of the panel says it was shut', () => {
  new EmailComposerPanelView().unmount();
  expect(emit.mock.calls).toEqual([['email-room-closed', {}]]);
});
