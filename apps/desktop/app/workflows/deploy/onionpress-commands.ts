/**
 * OnionPress naming + status command CONTRACT (types only).
 *
 * These describe the moss-side Tauri commands implemented in Rust:
 * each drives the headless OnionPress
 * CLI on the staged app via `execute_binary` and parses one JSON line.
 *
 *   onionpress_status_probe()          → { running, onion_address }
 *   onionpress_name_suggest()          → { name }
 *   onionpress_name_check({ name })    → { available, reason, suggestions }
 *   onionpress_name_register({ name }) → { ok, name?, address?, url?, error?, suggestions? }
 *
 * This module is deliberately PURE (types + one pure predicate) — no
 * `bindings`/`@tauri-apps` import —
 * so it stays off the interim-bindings-tauri-importers allowlist. The concrete
 * implementation (which calls `commands.onionpress*` + `commands.deploySite`)
 * is built in deploy-handler.ts (already an allowlisted bindings importer) and
 * injected into the modal; the modal is unit-tested with plain fakes.
 *
 * NOTE for integration: `onionpress_name_register` MUST persist
 * `[deployment].site_url = url` server-side so the pre-deploy rebuild bakes the
 * onion address into the canonical/OG/RSS. The register call is the name-flow's
 * persistence point; the plugin deploy result re-persists as a backstop.
 */

/** Mirrors the generated bindings `Result<T, string>` union (kept local so this
 * file needs no bindings import). */
export type Result<T> = { status: 'ok'; data: T } | { status: 'error'; error: string };

/**
 * A live reading of the machine-scoped OnionPress stack task, for the
 * modal's 'starting' step. `detail` mirrors the wire `StackStepDetail`
 * (type-only import — this module stays value-import-free).
 */
export interface StackStartProgress {
  /** 0..99 — the same integer percent the install tile shows; null before the
   * first numeric tick (the tile ring's indeterminate phase). */
  pct: number | null;
  detail: import('../../settings/sections/stack-download').StackStepDetail | null;
}

/**
 * Recognize a Tor hidden-service URL. Mirrors the Rust `is_onion_url` check
 * in `stack_install.rs`. Lives on the OnionPress workflow side, not in
 * shared/: the toast layer knows only the generic routed-opener seam
 * (`UrlOpenRoute` in toast-runtime.ts); app.ts installs this predicate
 * beside the Tor-aware backend opener (`commands.openOnionUrl`).
 */
export function isOnionUrl(url: string): boolean {
  try {
    const { protocol, hostname } = new URL(url);
    return (
      (protocol === 'http:' || protocol === 'https:') &&
      hostname.replace(/\.$/, '').toLowerCase().endsWith('.onion')
    );
  } catch {
    return false;
  }
}

/** `/status`-equivalent receiver liveness (empty-state gate). */
export interface OnionStatus {
  running: boolean;
  onion_address: string | null;
  /**
   * Tor's live bootstrap percentage (0-100), or absent/`null` when unknown
   * (stack down, or a receiver build old enough to omit the field). The name
   * step consults this to tell "Tor is still connecting" apart
   * from "the registry is unreachable but Tor is fine" when a name check
   * fails. Optional (rather than required) so existing fakes/tests that
   * don't care about bootstrap state don't need to thread a value through.
   */
  bootstrap_pct?: number | null;
  /**
   * Whether the site is reachable through the live Tor network right now,
   * distinct from `running`, which only means the local
   * containers came up. `null`/absent when unknown: stack down, a receiver
   * build old enough to omit the field, or its own reachability check
   * hasn't completed a cycle yet. Never read `null`/absent as "confirmed
   * unreachable" — only an explicit `false` means that. Optional for the
   * same fake/test-compatibility reason as `bootstrap_pct`.
   */
  onion_reachable?: boolean | null;
  /** The code behind `onion_reachable`, for diagnostics. */
  onion_http_code?: string | null;
  /**
   * The staged app is behind the release this moss build pins —
   * including installs old enough to carry no version stamp at all. The
   * update itself is applied by `onionpressEnsureReady`; this flag only tells
   * the probe step to route through it instead of publishing to the old
   * stack. Optional for the same fake/test-compatibility reason as above.
   */
  update_available?: boolean;
}

export interface OnionNameSuggest {
  name: string;
}

/**
 * These mirror the generated wire shapes (`NameCheck` / `NameRegister` in
 * bindings.ts) FIELD-FOR-FIELD, optionality included, so the deploy-handler
 * adapters can pass the raw command results straight through — a stricter
 * mirror here forced field-copying adapters whose only job was defaulting.
 * The modal handles the absent cases itself (`?? ''`, `|| fallback`,
 * `=== false`).
 */
export interface OnionNameCheck {
  available: boolean;
  reason?: string;
  suggestions?: string[];
  /**
   * False when the registry could not be reached — `available: false` then
   * means "unknown", not "taken". Availability is ADVISORY: claiming is the
   * authoritative act, so an unknown answer must never block the user (on a
   * network where Tor is blocked, every name looks taken otherwise). A
   * MISSING flag stays authoritative: only an explicit `false` unblocks.
   */
  reachable?: boolean;
}

export interface OnionNameRegister {
  ok: boolean;
  name?: string | null;
  /** `<addr>.onion` on success. */
  address?: string | null;
  /** `http://<addr>.onion/` on success. */
  url?: string | null;
  error?: string | null;
  suggestions?: string[] | null;
}

/** Normalized outcome of the plugin publish (deploy) step. */
export interface OnionDeployOutcome {
  ok: boolean;
  url: string | null;
  message: string | null;
}

/**
 * Re-exported rather than hand-mirrored: a hand-mirrored copy would silently
 * fall out of date whenever `PublishVerdict` grows a field. Imported from `utils/moss-events.ts` (which itself
 * re-exports it from bindings.ts) rather than from bindings.ts directly, so
 * this file's own bindings-free rule (see the name-check mirrors above,
 * and `depcruise-baseline.json`'s shrink-only policy) stays intact — no new
 * `interim-bindings-tauri-importers` edge.
 */
import type { PublishVerdict } from '@symbiosis-lab/moss-ui/ui/utils/moss-events';
export type { PublishVerdict };

/**
 * The command surface the OnionPress publish modal depends on. Injected so the
 * modal is unit-testable with plain fakes and imports no bindings/tauri seam.
 */
export interface OnionPressCommands {
  onionpressStatusProbe(): Promise<Result<OnionStatus>>;
  /**
   * Bring an INSTALLED stack to a publishable state — start it if it is down,
   * provision WordPress + the moss receiver if that has not happened yet.
   * moss owns the stack's lifecycle, so a stopped stack is moss's job to
   * start, never an instruction handed to the user. Resolves with
   * `installed: false` only when there is nothing to recover.
   */
  onionpressEnsureReady(): Promise<Result<{ installed: boolean; running: boolean }>>;
  /**
   * Subscribe to the live progress of the machine-scoped OnionPress task
   * while `onionpressEnsureReady` runs, so the 'starting' step can SAY what
   * the wait is (pulling images, waiting for Tor) instead of spinning
   * silently. `null` readings mean no task is currently reporting. Optional:
   * fakes and older callers omit it, and the step keeps its static label.
   */
  subscribeStackProgress?(cb: (p: StackStartProgress | null) => void): () => void;
  /**
   * Subscribe to `publish-verdict` transitions so the success screen renders
   * the supervisor's live/unreachable/checking verdict instead of running its
   * own probe loop. Optional for the same reason as
   * `subscribeStackProgress`: fakes and the claim-mode caller may omit it, and
   * the screen keeps its resting "checking" copy.
   */
  subscribePublishVerdict?(cb: (v: PublishVerdict) => void): () => void;
  onionpressNameSuggest(): Promise<Result<OnionNameSuggest>>;
  /**
   * The name to open the field with, derived from the folder: the backend's
   * own `derive_site_id_from_root` (via `get_hosting_environment`), NOT a
   * client-side basename split. It is the value seta's first-publish uses at
   * its priority 3 and the one `moss deploy` mints, so no two entry points
   * propose different names for one folder — which matters because claiming
   * is irreversible. Deliberately not `onionpressNameSuggest`: that picks
   * random words from a bundled list and knows nothing about the folder.
   */
  onionpressDefaultName(): Promise<Result<{ name: string }>>;
  onionpressNameCheck(name: string): Promise<Result<OnionNameCheck>>;
  onionpressNameRegister(name: string): Promise<Result<OnionNameRegister>>;
  /**
   * Open a .onion URL, preferring a browser that can actually reach Tor.
   *
   * Prefers Tor Browser when it's installed; falls through to the OS's
   * default opener otherwise (see `open_onion_url` in stack_install.rs).
   * Resolves with the opener used (`opened_with: "tor-browser" |
   * "os-default"`), or rejects if even the OS opener fails to launch.
   */
  onionpressOpenUrl(url: string): Promise<Result<{ opened_with: string }>>;
  /** Run the plugin deploy (routes to the onionpress plugin once selected). */
  deploy(): Promise<OnionDeployOutcome>;
}
