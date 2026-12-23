/**
 * Machine-scoped stack-download feed.
 *
 * A "stack" is an external app bundle (OnionPress.app) that moss downloads,
 * stages under `~/.moss/stacks/`, and starts. The Rust `install_channel_stack`
 * command drives that pipeline and reports progress through the DetachedRegistry;
 * a startup forwarder pumps the registry's snapshot to the `detached-tasks`
 * Tauri event (mirroring the `download-progress` precedent). This module turns
 * that feed + the install invoke's terminal result into the SAME surface the
 * catalog consumed from the sim: `getStackDownload` / `subscribeStackDownloads`,
 * plus the ambient hairline + toast choreography.
 *
 * State ownership:
 * - progress (`downloading` phase) comes from the `detached-tasks` feed,
 * - terminal (`succeeded` clears, `failed` sticks) comes from the invoke's
 *   resolve/reject — the registry only knows "running", not "failed".
 *
 * Tauri seam: this module imports NO bindings and NO `@tauri-apps/*` (the
 * interim architecture confines those to already-baselined shell files). The
 * `listen`/invoke are INJECTED via `initStackDownloads`, wired once from
 * `app.ts`. That keeps the module pure — and unit-testable without mocking any
 * Tauri surface.
 *
 * Surface arbitration. The HAIRLINE ADVISORY narrates the install for its whole
 * duration, whether or not the catalog is open, and site work still owns the
 * hairline first. Only the TOASTS are arbitrated: while the catalog is open the
 * tile already carries the terminal state, so an ack/failure toast would say it
 * twice.
 *
 * The hairline is never suppressed by the catalog being open: the tile's ring
 * answers *what state is this tile in* (a picture plus a percent), while the
 * hairline advisory answers *what is moss doing right now* (a sentence naming
 * the stage) — different questions, so one surface being open does not answer
 * for the other.
 */

import { showAck, showToast, removeToastById } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import type { ClearNoticeEvent, PushNoticeEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { t, channelName } from "@symbiosis-lab/moss-ui/ui/i18n/index";

/** `pct: null` = no numeric tick yet (the tile ring shows its indeterminate
 * phase); a number = real percentage from the feed, clamped 0..99 — the last
 * point is held for the install invoke, whose resolve is the only "100". */
export type StackDownloadState = {
  phase: "downloading" | "failed";
  pct: number | null;
  /** Structured "what is happening right now", when the backend reports one. */
  detail?: StackStepDetail | null;
  /** The install invoke's own error text, on a `failed` state. Kept so the
   * advisory can say WHY instead of guessing at the network. */
  error?: string | null;
};

/** Structured step detail under a task's progress float (see
 * `detached_registry::DetachedStepDetail` — camelCase on the wire). The step
 * keys are a Rust contract: `step_detail` in stack_install/start_progress.rs. */
export interface StackStepDetail {
  step: string;
  bytesDone: number | null;
  bytesTotal: number | null;
  pct: number | null;
}

/** Wire shape emitted by the Rust `detached-tasks` forwarder (see
 * `detached_registry::DetachedTaskSnapshot`). Only `stack_install` entries
 * carry a `channelId`. */
export interface DetachedTaskWire {
  id: number;
  kind: string;
  owner: string;
  channelId: string | null;
  label: string;
  progress: number | null;
  detail?: StackStepDetail | null;
}

/** The install invoke, injected so this module never imports bindings.
 * Mirrors the tauri-specta `Result<null, string>` shape. */
export type StackInstaller = (id: string) => Promise<{ status: string; error?: string }>;

/** Everything Tauri-flavoured this module needs, supplied once by the shell. */
export interface StackDownloadDeps {
  /** Subscribe to the `detached-tasks` feed; `cb` receives each snapshot. */
  listen: (cb: (tasks: DetachedTaskWire[]) => void) => void;
  /** Kick a machine-scoped install (`commands.installChannelStack`). */
  installChannelStack: StackInstaller;
  /** Re-discovery probe (`commands.onionpressStackStatus`) — dev console only. */
  onionpressStackStatus: () => Promise<unknown>;
}

const states = new Map<string, StackDownloadState>();
const listeners = new Set<() => void>();

// Ids whose terminal state (succeeded/failed) was decided by the install
// invoke. A late/level-triggered feed snapshot that still lists the task must
// NOT re-paint it as downloading; the id is forgotten once it leaves the feed.
const settled = new Set<string>();

// Ids the feed has actually listed. Only these are cleared on feed-absence —
// an optimistic paint from startStackDownload (whose task hasn't registered
// yet) must not be wiped by a snapshot that predates it.
const feedSeen = new Set<string>();

let catalogVisible = false;
let feedInited = false;
let installer: StackInstaller | null = null;
let statusProbe: (() => Promise<unknown>) | null = null;

function previewManager() {
  return window.mossPreviewManager;
}

/** `43 MB`-style size for the pull readout. Decimal units, matching docker's
 * own log lines and every OS transfer UI. */
function formatStepBytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
  return `${Math.max(1, Math.round(n / 1e3))} kB`;
}

/**
 * One short localized line naming what the installer is doing, from the wire
 * step key — "Pulling images (43 MB / 210 MB)…", "Waiting for Tor to
 * bootstrap — 45%". `null` for no detail or a key this build doesn't know
 * (a newer backend degrades to the plain percent line).
 */
export function describeStackStep(detail: StackStepDetail | null | undefined): string | null {
  if (!detail) return null;
  switch (detail.step) {
    case "queued":
      return t("channels.step.queued");
    case "connecting":
      return t("channels.step.connecting");
    case "downloading":
      return detail.bytesTotal && detail.bytesTotal > 0
        ? t("channels.step.downloading_bytes", {
            done: formatStepBytes(detail.bytesDone ?? 0),
            total: formatStepBytes(detail.bytesTotal),
          })
        : t("channels.step.downloading");
    case "stopping":
      return t("channels.step.stopping");
    case "mounting":
      return t("channels.step.mounting");
    case "copying":
      return t("channels.step.copying");
    case "provisioning":
      return t("channels.step.provisioning");
    case "preparing":
      return t("channels.step.preparing");
    case "pulling":
      return detail.bytesTotal && detail.bytesTotal > 0
        ? t("channels.step.pulling_bytes", {
            done: formatStepBytes(detail.bytesDone ?? 0),
            total: formatStepBytes(detail.bytesTotal),
          })
        : t("channels.step.pulling");
    case "containers":
      return t("channels.step.containers");
    case "tor":
      return t("channels.step.tor");
    case "waiting":
      return detail.pct != null
        ? t("channels.step.waiting_pct", { pct: String(detail.pct) })
        : t("channels.step.waiting");
    case "ready":
      return t("channels.step.ready");
    default:
      return null;
  }
}

/** The tile-tooltip / hairline-hover line for a downloading stack: name +
 * percent, plus the live step when the backend reports one. A null pct is a
 * task with no numeric claim yet — the line carries the stage text alone,
 * never a fabricated "0%". */
export function stackDownloadLabel(id: string, state: StackDownloadState): string {
  const name = channelName(id);
  const step = describeStackStep(state.detail);
  // Before the first tick there is no percent. Printing "0%" reads as a
  // measurement that says the work has not started — so say the verb instead,
  // the same rule the tile's ring follows for its caption.
  if (state.pct === null) {
    const verb = t("channels.adding", { name });
    return step ? t("channels.verb_step_join", { verb, step }) : verb;
  }
  const percent = String(state.pct);
  return step
    ? t("channels.downloading_step_tooltip", { name, percent, step })
    : t("channels.downloading_tooltip", { name, percent });
}

function driveAmbient(id: string, state: StackDownloadState): void {
  const pm = previewManager();
  if (!pm) return;
  // Mirrors the tile tooltip (name + percent + live step). Beyond the hairline
  // fill + hover tooltip, the PreviewManager facade also surfaces this same
  // label as a TEXTUAL task row in the progress panel — the number is never
  // hover-only. A null pct passes through as-is:
  // the facade renders it indeterminate, matching the tile ring.
  const label = stackDownloadLabel(id, state);
  if (!pm.isAmbientDownloadActive() && !pm.beginAmbientDownload(label)) return;
  pm.setAmbientDownloadProgress(state.pct === null ? null : state.pct / 100, label);
}

// --- The failure advisory ------------------------------------------------------
//
// A stack install that fails has a REASON (the launcher's stderr, the invoke's
// `error`), and the user needs it: a generic toast blaming their connection
// would hide, say, a launcher refusing to start because another
// `onionpress start` was already booting.

/** The advisory key this module owns, one per channel (paired CLEAR_NOTICE). */
function noticeTask(id: string): string {
  return `stack-install:${id}`;
}

/**
 * Reason codes moss's own Rust prefixes to an install error
 * (`stack_install::start_refusal`), mapped to the sentence the user reads.
 * The CODE is the contract, not the vendor's wording — so the sentence is
 * localized and a launcher that rephrases itself does not silently change
 * moss's UI. An unrecognized prefix is not a code: it stays part of the detail.
 */
const FAILURE_REASONS = {
  "already-starting": "channels.fail.already_starting",
} as const satisfies Record<string, Parameters<typeof t>[0]>;

/**
 * Split an install error into the localized head the advisory leads with and
 * the raw evidence under it. Mirrors how the panel already composes an
 * failure notice (`preview.publish_failed — Connection reset by peer`): moss
 * says what happened in the user's language, and the machine's own words stay
 * attached rather than being paraphrased away.
 *
 * A RECOGNIZED code drops the vendor text. That text is what moss understood
 * well enough to translate, so repeating it adds nothing the head does not
 * already say, in worse language — the launcher's own refusal line is
 * `start: refused — PID 4823 is already starting this stack`. It stays in the
 * error string, so `moss.log` keeps the pid; the user gets the sentence. The
 * evidence rail is for what moss could NOT explain, which is exactly the
 * unrecognized branch below.
 */
export function stackFailureNotice(
  id: string,
  error?: string | null,
): { head: string; detail: string | null } {
  const name = channelName(id);
  const raw = error?.trim() || null;
  const code = raw?.match(/^([a-z][a-z0-9-]*): /);
  if (code && code[1] in FAILURE_REASONS) {
    const key = FAILURE_REASONS[code[1] as keyof typeof FAILURE_REASONS];
    return { head: t(key, { name }), detail: null };
  }
  return { head: t("channels.download_failed_toast", { name }), detail: raw };
}

/** Post the failure into the hairline advisory's notices rail. Sticky: an
 * ordinary rebuild mid-install must not wipe a verdict the user has not seen,
 * and only a retry or a success clears it. */
function pushFailureNotice(id: string, error?: string | null): void {
  const { head, detail } = stackFailureNotice(id, error);
  eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
    task: noticeTask(id),
    item: null,
    reason: detail ? `${head} — ${detail}` : head,
    severity: "NeedsAction",
    // The stack is machine-scoped, not part of the user's site — the same
    // scope the panel already gives a runtime that will not come up.
    scope: "Environment",
    sticky: true,
  });
}

function clearFailureNotice(id: string): void {
  eventBus.emit<ClearNoticeEvent>(Events.CLEAR_NOTICE, { task: noticeTask(id) });
}

function emit(): void {
  for (const fn of listeners) fn();
}

function toastId(id: string): string {
  return `stack-download-${id}`;
}

export function getStackDownload(id: string): StackDownloadState | undefined {
  return states.get(id);
}

export function subscribeStackDownloads(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

export function setStackDownloadSurfaceVisible(visible: boolean): void {
  catalogVisible = visible;
  if (visible) {
    // The tile joins the narration; it does not replace it. The hairline pass
    // KEEPS running — cancelling it here is what made the reported install
    // silent, and it also meant closing the catalog mid-install restarted the
    // bar from nothing instead of continuing the one arc the user was already
    // watching. Only the toasts stand down: the tile now carries that state.
    for (const id of states.keys()) removeToastById(toastId(id));
  } else {
    for (const [id, s] of states.entries()) {
      if (s.phase === "downloading") {
        driveAmbient(id, s);
        break;
      }
    }
  }
}

// --- State transitions (drive the ambient/toast choreography; no Tauri) -------

/** Paint (or advance) a downloading tile at `pct` (0..99; null = no tick yet). */
export function applyDownloading(id: string, pct: number | null, detail?: StackStepDetail | null): void {
  states.set(id, {
    phase: "downloading",
    pct: pct === null ? null : Math.min(99, Math.max(0, Math.round(pct))),
    detail: detail ?? null,
  });
  emit();
  // Unconditional: the advisory narrates whether or not the catalog is open.
  driveAmbient(id, states.get(id)!);
}

/** Terminal failure: sticky failed tile, a hairline advisory that says WHY, and
 * (catalog-closed) a blocking toast to announce it. The advisory is the record
 * and runs either way; the toast is the announcement and stands down when the
 * tile the user is looking at already carries the ✗. */
export function applyFailed(id: string, error?: string | null): void {
  const pct = states.get(id)?.pct ?? null;
  states.set(id, { phase: "failed", pct, error: error ?? null });
  emit();
  previewManager()?.endAmbientDownload(false);
  pushFailureNotice(id, error);
  if (!catalogVisible) {
    showToast(
      { what: stackFailureNotice(id, error).head, severity: "Blocking" },
      { id: toastId(id), persistent: true, dismissible: true },
    );
  }
}

/** Terminal success: clear the tile + (catalog-closed) end the pass + ack.
 * `torConnecting` softens the ack — the stack came up, but its receiver says
 * Tor hasn't finished bootstrapping, so the .onion address isn't live YET. */
export function applySucceeded(id: string, torConnecting = false): void {
  states.delete(id);
  emit();
  previewManager()?.endAmbientDownload(true);
  clearFailureNotice(id);
  if (!catalogVisible) {
    showAck(
      torConnecting
        ? t("channels.ready_tor_connecting", { name: channelName(id) })
        : t("channels.ready", { name: channelName(id) }),
    );
  }
}

/**
 * POSITIVE evidence only that Tor is still connecting: the stack must be
 * running and its receiver must either say `onion_reachable: false` outright
 * or report a bootstrap below 100%. An unreachable/failed probe, a missing
 * field, or an old receiver all mean "unknown" — and unknown must never
 * soften a success ack (it would read as a fault the user should wait on).
 */
async function torStillConnecting(): Promise<boolean> {
  const probe = statusProbe;
  if (!probe) return false;
  try {
    const res = (await probe()) as {
      status?: string;
      data?: {
        running?: boolean;
        bootstrap_pct?: number | null;
        onion_reachable?: boolean | null;
      } | null;
    } | null;
    if (!res || res.status !== "ok" || !res.data?.running) return false;
    const { bootstrap_pct: pct, onion_reachable: reachable } = res.data;
    return reachable === false || (pct != null && pct < 100);
  } catch {
    return false;
  }
}

/** Feed the `detached-tasks` snapshot into the store. */
export function ingestDetachedTasks(tasks: DetachedTaskWire[]): void {
  // Several StackInstall tasks can share one channel (an install with an
  // ensure/recover queued behind it). Fold them preferring NUMERIC progress,
  // merged by max — last-wins let a progress-less sibling repaint a live
  // install back to its indeterminate state.
  const byChannel = new Map<string, DetachedTaskWire>();
  for (const task of tasks) {
    if (task.kind !== "stack_install" || !task.channelId) continue;
    const cur = byChannel.get(task.channelId);
    const better =
      !cur || (task.progress !== null && (cur.progress === null || task.progress > cur.progress));
    if (better) byChannel.set(task.channelId, task);
  }
  for (const [channelId, task] of byChannel) {
    if (settled.has(channelId)) continue; // terminal owns it
    const cur = states.get(channelId);
    if (!cur || cur.phase === "downloading") {
      // A null wire progress stays null — the ring's indeterminate phase, not
      // a fabricated 0%.
      applyDownloading(channelId, task.progress === null ? null : task.progress * 100, task.detail ?? null);
    }
  }
  // Feed-absence is terminal for feed-driven state: a task leaves the snapshot
  // only when its scope dropped (done, one way or the other). Without this, a
  // task that never resolved an invoke of ours — an ensure/recover — left its
  // channel painted "installing" forever. The invoke's own resolve/reject (when
  // there is one) still runs the real success/failure choreography after this.
  for (const id of [...feedSeen]) {
    if (byChannel.has(id)) continue;
    feedSeen.delete(id);
    if (settled.has(id)) continue;
    if (states.get(id)?.phase === "downloading") {
      states.delete(id);
      emit();
      previewManager()?.endAmbientDownload(false);
    }
  }
  for (const id of byChannel.keys()) feedSeen.add(id);
  // A settled task that has left the feed can be forgotten (a re-trigger starts
  // clean).
  for (const id of [...settled]) if (!byChannel.has(id)) settled.delete(id);
}

// --- Install orchestration (invoke injected) ----------------------------------

/** Kick off (or retry) a real machine-scoped stack install. Progress arrives
 * via the `detached-tasks` feed; this promise's resolve/reject is the terminal
 * authority (the registry can't express "failed"). No-op-to-failed if the
 * installer was never wired. */
export function startStackDownload(id: string): Promise<void> {
  const run = installer;
  settled.delete(id);
  // A retry starts clean: the previous verdict is no longer the current one,
  // and a sticky notice outlives the panel re-render that would otherwise
  // have dropped it.
  clearFailureNotice(id);
  applyDownloading(id, states.get(id)?.pct ?? null);
  if (!run) {
    applyFailed(id);
    settled.add(id);
    return Promise.resolve();
  }
  return run(id)
    .then(
      async (res) => {
        if (res.status === "error") return applyFailed(id, res.error);
        // The install's own bring_up tolerates a Tor that hasn't finished
        // bootstrapping (starting the stack must not block on a slow
        // network) — so ask the receiver whether the .onion is actually
        // live yet and soften the ack when it says no.
        applySucceeded(id, id === "onionpress" && (await torStillConnecting()));
      },
      (err: unknown) => applyFailed(id, err == null ? null : String(err)),
    )
    .finally(() => settled.add(id));
}

/** A failed tile retries in place — the tile IS the retry affordance. */
export function retryStackDownload(id: string): void {
  void startStackDownload(id);
}

/** Wire the feed + install invoke once, from the shell. Idempotent for the
 * listener; re-supplying deps just refreshes the installer. */
export function initStackDownloads(deps: StackDownloadDeps): void {
  installer = deps.installChannelStack;
  statusProbe = deps.onionpressStackStatus;
  if (!feedInited) {
    feedInited = true;
    deps.listen((tasks) => ingestDetachedTasks(tasks));
  }
  // Dev console demo (replaces the old `__mossSim`). With
  // MOSS_ONIONPRESS_LOCAL_DMG set, `install` exercises the whole
  // download→stage→start flow against a local DMG — no fork release needed:
  //   __mossStack.install('onionpress')
  //   await __mossStack.status()
  if (import.meta.env.DEV) {
    window.__mossStack = {
      install: (id: string) => void startStackDownload(id),
      status: () => deps.onionpressStackStatus(),
    };
  }
}

/** Test-only: reset all module state. */
export function _resetStackDownloadsForTest(): void {
  states.clear();
  listeners.clear();
  settled.clear();
  feedSeen.clear();
  catalogVisible = false;
  feedInited = false;
  installer = null;
  statusProbe = null;
}

/** Test-only: inject the install invoke without wiring the whole feed. */
export function _setInstallerForTest(fn: StackInstaller | null): void {
  installer = fn;
}

/** Test-only: inject the status probe behind the degraded-success check. */
export function _setStatusProbeForTest(fn: (() => Promise<unknown>) | null): void {
  statusProbe = fn;
}

declare global {
  interface Window {
    __mossStack?: {
      install: (id: string) => void;
      status: () => Promise<unknown>;
    };
  }
}
