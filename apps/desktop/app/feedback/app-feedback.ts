/**
 * The shell's side of Rust-sent feedback: the toast mount for the preview and
 * the launcher, plus the folder-scoped queue only the preview drains.
 *
 * Leaf-only deps:
 *   - ../shared/ui/toast/app-toast-render  (the one toast mount, shared with the editor panel)
 *   - ../bindings                          (the two take commands, MossEvent type)
 *   - ../workflows/deploy/publish-receipt  (showPublishReceipt; its own import graph is
 *     leaf-light too — BaseModal, toast-manager, deploy-addresses, i18n, no editor/
 *     AssetRegistry/preview deps)
 *
 * This module is intentionally free of editor/AssetRegistry/preview imports
 * so it can be imported safely by both the preview app shell (app.ts) and the
 * launcher bundle.
 */

import { listen, type UnlistenFn } from "../platform/listen";
import { installHostToastRuntime } from "@symbiosis-lab/moss-ui/ui/utils/open-external";
import { commands } from "../bindings";
import { showPublishReceipt } from "../workflows/deploy/publish-receipt";
import { queueOrRun } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/overlay-toast-gate";
import { mountToasts, renderQueued, type ToastPayload, type ToastSurface } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/app-toast-render";

/** A Rust-built toast button was clicked: Rust runs the action its key names. */
const runToastAction = (key: string): void => void commands.toastAction(key);

/**
 * Toast ids this surface has vetoed. Consulted at RENDER time (`gate`), which
 * both queue drains (this surface's own and the workspace's) go through.
 *
 * Deliberately per-webview (module state): a reload clears it. That is correct —
 * whatever UI justified the veto (e.g. the article-send progress card) died in
 * the same reload, so the toast becomes the user's only feedback and must show.
 */
const suppressedToastIds = new Set<string>();

/** Veto renders of `id` on this surface until `releaseFeedbackToast`. */
export function suppressFeedbackToast(id: string): void {
  suppressedToastIds.add(id);
}

/** Lift a `suppressFeedbackToast` veto. */
export function releaseFeedbackToast(id: string): void {
  suppressedToastIds.delete(id);
}

/**
 * Query a `suppressFeedbackToast` veto. For a caller that writes to
 * `toast-manager` directly (e.g. deploy-handler's `publish-verdict` toasts,
 * which aren't Rust-sent and so never pass through `gate` at all) — checking
 * this before writing keeps that direct write honoring the same veto.
 */
export function isFeedbackToastSuppressed(id: string): boolean {
  return suppressedToastIds.has(id);
}

/**
 * The queue key for a ShowToast payload: its own `id` when it has one,
 * otherwise its content — variant (ack vs. severity) + message text. Two
 * id-less toasts queued back to back with the same variant and text are the
 * same repeated attempt (a retried background task, say), not two distinct
 * toasts, so they dedupe the same way two calls sharing a real id do.
 */
function toastQueueKey(payload: ToastPayload): string {
  return payload.id ?? `${payload.ack ? "ack" : payload.severity}:${payload.what}`;
}

/**
 * When the shell draws a Rust-sent toast: a background result is queued while
 * the waiting overlay is up (`overlay-toast-gate.ts`) and flushed once it
 * drops. The answer to the person's own action (`user_initiated`: a menu
 * command such as Send Logs) is drawn at once, since a wait can last and
 * they are watching for it.
 *
 * A patch queues under an `update:`-prefixed key, so one queued in the same
 * overlay-up window as its own toast (same payload `id`) never dedupe-collides
 * with it: both survive and flush in order, toast then patch.
 */
function gate(payload: ToastPayload, patch: boolean, draw: () => void): void {
  const when = payload.user_initiated ? (_key: string, run: () => void) => run() : queueOrRun;
  if (patch) return when(`update:${payload.id}`, draw);
  when(toastQueueKey(payload), () => {
    if (payload.id && suppressedToastIds.has(payload.id)) return;
    draw();
  });
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/**
 * The surface mounting this feedback module. Scope determines which Rust-side
 * queues the mount drains:
 *   - 'preview'  — the workspace shell: drains its own queue AND the workspace
 *     queue (folder results held while no folder window was open).
 *   - 'launcher' — the app's home surface: drains ONLY its own queue.
 *     Workspace results must never render here (a deploy
 *     toast on the launcher reads as noise from a folder it knows nothing
 *     about).
 */
export type FeedbackSurface = "preview" | "launcher";

/**
 * Mount the toast surface (plus, on a 'preview' mount, the workspace queue).
 *
 * Returns the UnlistenFn handles (two for 'launcher', three for 'preview') so
 * the caller can tear them down when the webview is destroyed (mirrors how
 * app.ts manages its other listeners).
 */
export async function mountAppFeedback(surface: FeedbackSurface): Promise<UnlistenFn[]> {
  // Every surface mounted here can show a toast with a link, so it needs the system opener.
  installHostToastRuntime();
  const toasts: ToastSurface = {
    label: surface,
    listen: (name, handler) => listen(name, (e) => handler(e.payload)),
    take: (mounted) => commands.takePendingToasts(mounted),
    onAction: runToastAction,
    gate,
  };
  const unlisten = await mountToasts(toasts);
  if (surface !== "preview") return unlisten;

  // Workspace-scoped results (a publish receipt; a folder toast that finished
  // with no folder window open) ride their own queue, which only the preview
  // drains: on Rust's ping (near-instant on a live shell) and once at mount,
  // the catch-up for a ping that landed while this webview was booting. The
  // ping listener is registered FIRST so a ping arriving mid-drain is not lost.
  // Rust counterpart: feedback_router::WORKSPACE_FEEDBACK_PING.
  const drainWorkspace = async (): Promise<void> => {
    for (const event of await commands.previewTakeWorkspaceFeedback()) {
      if (event.kind === "PublishReceipt") showPublishReceipt(event.payload);
      else renderQueued(toasts, event);
    }
  };
  const unlistenPing = await listen(WORKSPACE_FEEDBACK_PING, () => {
    void drainWorkspace().catch(() => {});
  });
  void drainWorkspace().catch(() => {});
  return [...unlisten, unlistenPing];
}

/** Plain Tauri event name Rust pings after queueing workspace feedback. */
const WORKSPACE_FEEDBACK_PING = "workspace-feedback-pending";
