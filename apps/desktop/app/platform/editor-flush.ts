/**
 * The desktop's save handshake between the editor's webview and whoever
 * closes it: the shell before the panel closes, and Rust before the app quits
 * (`../../crates/moss-desktop/src/system/shutdown.rs` speaks the same two events). The
 * editor's half is the host's `onSaveRequest`.
 */
import type { Unlisten } from '@symbiosis-lab/moss-ui/ui/host';
import { emit, listen } from './listen';

/** Whether the editor wrote its unsaved text before the panel closed. */
export interface FlushResult {
  flushed: boolean;
  timedOut: boolean;
}

const SAVE_REQUEST = 'editor:flush-save';
const SAVE_DONE = 'editor:flush-save-done';

/** Long enough for a slow disk and a large file; when it fires, the unsaved text is lost. */
export const FLUSH_SAVE_TIMEOUT_MS = 5000;

/**
 * The answer's listener is registered before the request is sent: both cross
 * Tauri's IPC, and an editor quicker than the registration would otherwise
 * answer nobody. A closed editor never answers, and the timeout covers it.
 */
export async function flushEditor(): Promise<FlushResult> {
  const token = `flush-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  let flushed = false;
  const unlisten = await listen<{ token: string }>(SAVE_DONE, (event) => {
    if (event.payload?.token === token) flushed = true;
  });
  try {
    await emit(SAVE_REQUEST, { token });
    const deadline = Date.now() + FLUSH_SAVE_TIMEOUT_MS;
    while (!flushed && Date.now() < deadline) await new Promise((r) => setTimeout(r, 25));
  } finally {
    try { unlisten(); } catch { /* already removed */ }
  }
  return { flushed, timedOut: !flushed };
}

export function answerSaveRequests(handler: () => Promise<boolean>): Promise<Unlisten> {
  return listen<{ token: string }>(SAVE_REQUEST, async (event) => {
    const ok = await handler();
    await emit(SAVE_DONE, { token: event.payload?.token, ok });
  });
}
