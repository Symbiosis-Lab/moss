/**
 * The send-mode UI is removed (send-mode is
 * abolished in favour of "all confirmed subscribers"). Until the send path is
 * reworked, Rust still resolves the audience from the stored
 * `EmailSendMode` when callers pass `audience: null` (see
 * `email/commands.rs::email_send_article`). Reset any lingering `test`/`scope`
 * value to `all` so a user who toggled it before the UI was removed isn't
 * silently stuck sending to a test address or one scope.
 *
 * Idempotent — safe to call on every folder open (writes only when needed).
 * The `mode !== 'all'` guard is load-bearing: a write touches `.moss/config.toml`,
 * which the file watcher treats as a rebuild trigger, so an unconditional write
 * would recompile the site on every open. With the guard the write — and its
 * one extra recompile — happens at most once per affected site (the first open
 * after this lands); every subsequent open is a no-op.
 * Best-effort: a failed read/write is swallowed (never blocks folder open).
 */
import { commands } from '../../bindings';

export async function normalizeEmailSendMode(projectPath: string): Promise<void> {
  if (!projectPath) return;
  try {
    const res = await commands.emailGetSendMode(projectPath);
    if (res.status === 'ok' && res.data.mode !== 'all') {
      await commands.emailSetSendMode(projectPath, { mode: 'all' });
    }
  } catch {
    // Best-effort (per the doc above): a failed read/write — or, in a test, a
    // command the harness didn't mock — must never block folder open or surface
    // as an unhandled rejection. The app calls this fire-and-forget (`void`).
  }
}
