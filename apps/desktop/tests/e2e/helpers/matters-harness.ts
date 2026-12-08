/**
 * Matters onboarding e2e harness helpers.
 *
 * Co-owns the test-profile escape hatch with the Matters plugin's `src/main.ts`:
 * the plugin reads the `MOSS_MATTERS_TEST_PROFILE` env var via
 * `getPluginEnvVar`, this module's `setupMattersHarnessEnv()` is the
 * canonical place where the harness sets that variable before launching
 * moss. Keeping the var name in one shared constant means the plugin and
 * the harness can never drift.
 *
 * Phase coverage:
 *  - `pickTestProfile()` reads `tests/e2e/config/test-profiles.json` and
 *    returns either the canonical profile (default) or a random pool
 *    member (when `MOSS_MATTERS_HARNESS_POOL=stress`). Logs the picked
 *    name + RNG seed to stdout AND to a JUnit-friendly key so flaky
 *    runs can be triaged by reading the test output.
 *  - `setupMattersHarnessEnv()` returns the env-var bag to spread into
 *    the moss child process (`{ MOSS_MATTERS_TEST_PROFILE: "@sample" }`).
 *  - `MattersTimingRecorder` collects PanelTask `started_at` + phase
 *    completion timestamps from the typed event bus and emits a timing
 *    table at test teardown. Compares against the
 *    `thresholds.totalImportSecondsP90` field in `test-profiles.json`
 *    and fails the test if exceeded.
 *
 * The `MossEvent::PanelTaskUpdate` events that fund `MattersTimingRecorder`
 * are produced by the report_plugin_task_lifecycle command. Production code-path is the test's data source —
 * we are NOT instrumenting separate hooks just for measurement.
 */

import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";

// ──────────────────────────────────────────────────────────────────────
// Shared constants
// ──────────────────────────────────────────────────────────────────────

export const MATTERS_TEST_PROFILE_ENV = "MOSS_MATTERS_TEST_PROFILE";
export const MATTERS_HARNESS_POOL_ENV = "MOSS_MATTERS_HARNESS_POOL";
export const MATTERS_HARNESS_SEED_ENV = "MOSS_MATTERS_HARNESS_SEED";

// ──────────────────────────────────────────────────────────────────────
// Profile config loading
// ──────────────────────────────────────────────────────────────────────

export interface MattersTestProfile {
  userName: string;
  displayLabel: string;
  /** Cached article count refreshed weekly; null if not yet measured. */
  articleCountCached: number | null;
}

export interface MattersProfileConfig {
  canonical: MattersTestProfile;
  pool: MattersTestProfile[];
  thresholds: {
    totalImportSecondsP90: number;
  };
  last_refreshed_at: string;
}

// Resolve this file's directory in both ESM (Playwright loader) and CJS
// (Vitest, ts-node). `__dirname` is undefined in ESM; `import.meta.url`
// is undefined in CJS. The fallback chain handles both without splitting
// the module into two builds. Mirrors the pattern in
// `tests/e2e/helpers/timing-report.ts`.
function getModuleDir(): string {
  const meta = (typeof import.meta !== "undefined" ? import.meta : undefined) as
    | { url?: string }
    | undefined;
  if (meta?.url) return path.dirname(fileURLToPath(meta.url));
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return (globalThis as any).__dirname ?? process.cwd();
}

const DEFAULT_CONFIG_PATH = path.resolve(
  getModuleDir(),
  "..",
  "config",
  "test-profiles.json",
);

/**
 * Load the matters profile config. Defaults to
 * `tests/e2e/config/test-profiles.json` resolved relative to this file
 * so the helper works from any cwd a Playwright spec might run under.
 *
 * Throws (instead of returning a fallback) if the file is missing or
 * malformed — the harness has no useful behavior without the cached
 * counts + thresholds, so failing loudly is better than silently
 * skipping the regression check.
 */
export function loadMattersProfileConfig(
  configPath: string = DEFAULT_CONFIG_PATH,
): MattersProfileConfig {
  const raw = fs.readFileSync(configPath, "utf8");
  const parsed = JSON.parse(raw) as Partial<MattersProfileConfig>;
  if (!parsed.canonical?.userName) {
    throw new Error(
      `[matters-harness] ${configPath} is missing "canonical.userName"`,
    );
  }
  if (!Array.isArray(parsed.pool)) {
    throw new Error(
      `[matters-harness] ${configPath} is missing "pool" array`,
    );
  }
  if (!parsed.thresholds?.totalImportSecondsP90) {
    throw new Error(
      `[matters-harness] ${configPath} is missing "thresholds.totalImportSecondsP90"`,
    );
  }
  return parsed as MattersProfileConfig;
}

// ──────────────────────────────────────────────────────────────────────
// Profile selection
// ──────────────────────────────────────────────────────────────────────

export interface PickedProfile {
  profile: MattersTestProfile;
  /** Selection seed (PRNG state) — emit into JUnit XML for diagnosis. */
  seed: number;
  /** Selection mode: "canonical" or "stress" (random pool member). */
  mode: "canonical" | "stress";
}

/**
 * Lightweight deterministic PRNG (mulberry32). Random pool selection must log the seed so flake reports can
 * be re-run deterministically.
 */
function mulberry32(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * Pick a profile from the config. Default mode returns the canonical
 * profile; if `MOSS_MATTERS_HARNESS_POOL=stress` is set, picks a random
 * member from the pool using a seed sourced from
 * `MOSS_MATTERS_HARNESS_SEED` (if set) or `Date.now()`.
 *
 * The picked profile + seed + mode are logged to stdout so failed runs
 * can be reproduced by rerunning with the same seed.
 */
export function pickTestProfile(
  config: MattersProfileConfig = loadMattersProfileConfig(),
  env: NodeJS.ProcessEnv = process.env,
): PickedProfile {
  const stressMode = env[MATTERS_HARNESS_POOL_ENV] === "stress";
  if (!stressMode || config.pool.length === 0) {
    const picked = { profile: config.canonical, seed: 0, mode: "canonical" as const };
    logPickedProfile(picked);
    return picked;
  }
  const seed = env[MATTERS_HARNESS_SEED_ENV]
    ? Number.parseInt(env[MATTERS_HARNESS_SEED_ENV] as string, 10)
    : Date.now();
  const rng = mulberry32(seed);
  const index = Math.floor(rng() * config.pool.length);
  const picked = {
    profile: config.pool[index],
    seed,
    mode: "stress" as const,
  };
  logPickedProfile(picked);
  return picked;
}

function logPickedProfile(picked: PickedProfile): void {
  // The "MATTERS_HARNESS_PICKED" prefix is easy to grep in JUnit XML.
  // Tests can also surface this via test.info().annotations.push(...) so
  // it lands in the Playwright HTML report.
  // eslint-disable-next-line no-console
  console.log(
    `[MATTERS_HARNESS_PICKED] profile=${picked.profile.displayLabel} ` +
      `mode=${picked.mode} seed=${picked.seed}`,
  );
}

// ──────────────────────────────────────────────────────────────────────
// Env-var setup
// ──────────────────────────────────────────────────────────────────────

/**
 * Returns the env-var bag the moss child process must inherit to
 * activate the test-profile escape hatch. Use:
 *
 *   const env = setupMattersHarnessEnv(pickedProfile);
 *   spawn("moss", ["preview", folder], { env: { ...process.env, ...env } });
 *
 * The reason we don't just mutate `process.env` is process isolation —
 * Playwright workers share the parent process and we want each test to
 * pick its own profile without leaking into sibling tests.
 *
 * The profile is exposed as `@<userName>` so the plugin's `@`-strip
 * logic is exercised the same way the user-facing env var works.
 */
export function setupMattersHarnessEnv(
  picked: PickedProfile,
): Record<string, string> {
  return {
    [MATTERS_TEST_PROFILE_ENV]: `@${picked.profile.userName}`,
  };
}

// ──────────────────────────────────────────────────────────────────────
// Timing instrumentation
// ──────────────────────────────────────────────────────────────────────

/**
 * Phase boundary captured from a `MossEvent::PanelTaskUpdate` event.
 *
 * `wallClockMs` is `Date.now()` at the moment the harness saw the event;
 * `startedAtMs` is the task's `PanelTaskWire.started_at_ms` (ms since
 * spawn). Two views on the same lifecycle so the harness can compute
 * both "total time from launch" and "time since spawn" without needing
 * server-side clock sync.
 */
export interface PhaseSample {
  taskId: number;
  scope: string;
  tone: string;
  state: string;
  title?: string;
  message?: string;
  fraction?: number;
  wallClockMs: number;
  startedAtMs: number;
}

/**
 * Collects PanelTask lifecycle events from the typed event bus. The
 * harness subscribes via Playwright's `page.evaluate` to the
 * `MOSS_EVENT_CHANNEL` listener, captures every PanelTaskUpdate, and
 * reports per-phase timings on `finish()`.
 *
 * The instrumentation routes through production events (no extra hooks)
 * (timings come from PanelTask.started_at; production phase boundaries are
 * the test's data source).
 */
export class MattersTimingRecorder {
  private readonly samples: PhaseSample[] = [];
  private readonly startedAt = Date.now();

  /** Accept a sample observed in the test (typically pushed from a webview event listener). */
  record(sample: PhaseSample): void {
    this.samples.push(sample);
  }

  /** Total samples recorded. Useful for "no events" diagnostics. */
  count(): number {
    return this.samples.length;
  }

  /** All samples in order, for callers that want to render their own table. */
  allSamples(): readonly PhaseSample[] {
    return this.samples;
  }

  /**
   * Total wall-clock seconds from harness start until the most recent
   * sample. Used as the regression metric — compared against the
   * `totalImportSecondsP90` threshold in `test-profiles.json`.
   */
  totalSeconds(): number {
    if (this.samples.length === 0) return 0;
    const last = this.samples[this.samples.length - 1];
    return (last.wallClockMs - this.startedAt) / 1000;
  }

  /**
   * Print a stdout-friendly timing table and return the same content as
   * a string the caller can attach to a JUnit annotation.
   */
  report(): string {
    const lines = [
      `=== Matters harness timing (${this.samples.length} samples, total ${this.totalSeconds().toFixed(2)}s) ===`,
      "id\ttone\tscope\tstate\tfraction\ttitle\tt+ms",
    ];
    for (const s of this.samples) {
      lines.push(
        [
          s.taskId,
          s.tone,
          s.scope,
          s.state,
          s.fraction?.toFixed(2) ?? "",
          s.title ?? "",
          s.wallClockMs - this.startedAt,
        ].join("\t"),
      );
    }
    const text = lines.join("\n");
    // eslint-disable-next-line no-console
    console.log(text);
    return text;
  }

  /**
   * Assert total time is under the config's regression threshold. Call
   * after the import flow completes. Throws if exceeded — Playwright
   * catches this and marks the test failed.
   */
  assertUnderThreshold(config: MattersProfileConfig): void {
    const elapsed = this.totalSeconds();
    const limit = config.thresholds.totalImportSecondsP90;
    if (elapsed > limit) {
      throw new Error(
        `Matters import timing regression: ${elapsed.toFixed(2)}s > ${limit}s ` +
          `(p90 threshold from test-profiles.json). ` +
          `Sample count: ${this.samples.length}.`,
      );
    }
  }
}
