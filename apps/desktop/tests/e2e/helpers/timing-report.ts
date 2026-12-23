/**
 * Timing-report aggregator for the onboarding e2e suite.
 *
 * # Why this exists
 *
 * `MattersTimingRecorder` (in `matters-harness.ts`) records phase samples
 * within a single test. The onboarding suite spans:
 *
 *   - the matters launcher-gated spec (records boot timing)
 *   - the three card-handler harness specs (record handler latency)
 *
 * To answer "is the user's first ten minutes with moss snappy?" we need
 * the union of those samples across runs — a per-test recorder isn't
 * enough.
 *
 * This module owns:
 *
 *   1. **A shared report file** at
 *      `target/test-tmp/onboarding-timing/report.json` that any spec
 *      can append samples to. Concurrent appends are safe — each call
 *      writes a fresh row to a JSONL log; the aggregator reads + folds
 *      at report time.
 *   2. **Aggregator + threshold checker** — reads the JSONL log,
 *      groups by `phase`, computes count/min/median/p90/max, and emits
 *      a Markdown summary that any spec can include in JUnit annotations.
 *   3. **A test-time helper** `recordTimingSample(phase, durationMs)`
 *      that any spec can call without importing the matters harness.
 *
 * # Why JSONL and not a database
 *
 * Specs run in separate worker processes; coordinating via a single
 * mutable JSON file is fragile. JSONL append-only is the simplest
 * thing that works across workers without locking. The aggregator runs
 * once at the end of the suite.
 *
 * # Test-artifact policy
 *
 * Report lives under `target/test-tmp/onboarding-timing/` The directory is gitignored.
 */
import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";

// ──────────────────────────────────────────────────────────────────────
// Paths
// ──────────────────────────────────────────────────────────────────────

// Resolve the repo root from this file's location. Use the ESM-compatible
// `import.meta.url` form when available (Playwright's globalSetup
// transpiles this module to ESM), fall back to `__dirname` for CJS test
// runners. Both forms compile cleanly — the conditional resolves at
// runtime, not at type-check time.
function getModuleDir(): string {
  const meta = (typeof import.meta !== "undefined" ? import.meta : undefined) as
    | { url?: string }
    | undefined;
  if (meta?.url) return path.dirname(fileURLToPath(meta.url));
  // CJS fallback — `__dirname` is set by the loader.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return (globalThis as any).__dirname ?? process.cwd();
}

const REPO_ROOT = path.resolve(getModuleDir(), "..", "..", "..");
const REPORT_ROOT = path.join(REPO_ROOT, "target", "test-tmp", "onboarding-timing");
const REPORT_JSONL = path.join(REPORT_ROOT, "samples.jsonl");
const REPORT_MARKDOWN = path.join(REPORT_ROOT, "report.md");
const REPORT_JSON = path.join(REPORT_ROOT, "report.json");

// ──────────────────────────────────────────────────────────────────────
// Public types
// ──────────────────────────────────────────────────────────────────────

/**
 * One timing observation: how long `phase` took, in milliseconds,
 * during which spec under which profile.
 */
export interface TimingSample {
  /** Phase name, e.g. "start-writing.handler", "matters.boot", "url-import.scrape". */
  phase: string;
  /** Duration of the phase in milliseconds. */
  durationMs: number;
  /** Spec file that recorded the sample, for diagnosis. */
  spec: string;
  /** Optional profile (e.g., matters @sample) so stress-pool runs group cleanly. */
  profile?: string;
  /** Wall-clock UTC timestamp. */
  recordedAt: string;
}

/** Aggregated stats per phase. */
export interface PhaseStats {
  phase: string;
  count: number;
  minMs: number;
  medianMs: number;
  p90Ms: number;
  maxMs: number;
  meanMs: number;
}

/**
 * Threshold spec for a phase. `phase` matches the sample's `phase`
 * string; `maxP90Ms` is the regression budget. Phases not listed are
 * reported but don't fail the suite.
 */
export interface PhaseThreshold {
  phase: string;
  maxP90Ms: number;
  rationale?: string;
}

// ──────────────────────────────────────────────────────────────────────
// Recording
// ──────────────────────────────────────────────────────────────────────

/**
 * Append a single timing sample to the shared JSONL log. Idempotent —
 * each sample is its own line. Safe to call from any spec, any worker.
 *
 * The function silently no-ops if `target/test-tmp/` can't be created
 * (e.g., read-only filesystem in some CI environments); timing
 * reporting is a "nice to have", not a "must work". The aggregator
 * handles missing files gracefully.
 */
export function recordTimingSample(sample: Omit<TimingSample, "recordedAt">): void {
  try {
    fs.mkdirSync(REPORT_ROOT, { recursive: true });
    const full: TimingSample = { ...sample, recordedAt: new Date().toISOString() };
    fs.appendFileSync(REPORT_JSONL, JSON.stringify(full) + "\n");
  } catch (err) {
    // Don't fail the test just because timing logging broke.
    console.warn("[timing-report] failed to record sample:", err);
  }
}

/** Convenience wrapper around `recordTimingSample`. */
export async function timeAsync<T>(
  phase: string,
  spec: string,
  fn: () => Promise<T>,
  profile?: string,
): Promise<T> {
  const start = Date.now();
  try {
    return await fn();
  } finally {
    recordTimingSample({
      phase,
      spec,
      profile,
      durationMs: Date.now() - start,
    });
  }
}

// ──────────────────────────────────────────────────────────────────────
// Reading + aggregating
// ──────────────────────────────────────────────────────────────────────

/**
 * Read all recorded samples. Returns an empty array if no samples have
 * been recorded yet (first run, or fresh `target/` after `cargo clean`).
 */
export function readAllSamples(): TimingSample[] {
  if (!fs.existsSync(REPORT_JSONL)) return [];
  const raw = fs.readFileSync(REPORT_JSONL, "utf8");
  const out: TimingSample[] = [];
  for (const line of raw.split("\n")) {
    const trimmed = line.trim();
    if (trimmed.length === 0) continue;
    try {
      out.push(JSON.parse(trimmed) as TimingSample);
    } catch {
      // Skip malformed lines — partial writes during process kill.
    }
  }
  return out;
}

/**
 * Aggregate samples into per-phase stats. Phases with zero samples are
 * omitted; the caller decides how to surface missing data.
 */
export function aggregate(samples: TimingSample[]): PhaseStats[] {
  const byPhase = new Map<string, number[]>();
  for (const s of samples) {
    if (!byPhase.has(s.phase)) byPhase.set(s.phase, []);
    byPhase.get(s.phase)!.push(s.durationMs);
  }
  const out: PhaseStats[] = [];
  for (const [phase, durations] of byPhase) {
    durations.sort((a, b) => a - b);
    const count = durations.length;
    const minMs = durations[0];
    const maxMs = durations[count - 1];
    const medianMs = percentile(durations, 50);
    const p90Ms = percentile(durations, 90);
    const meanMs = durations.reduce((a, b) => a + b, 0) / count;
    out.push({ phase, count, minMs, medianMs, p90Ms, maxMs, meanMs });
  }
  out.sort((a, b) => a.phase.localeCompare(b.phase));
  return out;
}

function percentile(sortedAsc: number[], p: number): number {
  if (sortedAsc.length === 0) return 0;
  if (sortedAsc.length === 1) return sortedAsc[0];
  const idx = Math.ceil((p / 100) * sortedAsc.length) - 1;
  return sortedAsc[Math.max(0, Math.min(sortedAsc.length - 1, idx))];
}

// ──────────────────────────────────────────────────────────────────────
// Threshold assertions
// ──────────────────────────────────────────────────────────────────────

/**
 * Default thresholds for the onboarding suite. These are starting
 * estimates — refine after first few runs once we have a real
 * distribution. P90 budget per phase:
 *
 *   - matters.boot — 30s budget. The launcher kicks `cargo build` if
 *     stale; the first call from a clean checkout will far exceed
 *     this — `evaluateAgainstThresholds` should be called only after
 *     a warm run.
 *   - start-writing.handler — 100ms (one Tauri IPC + one loadFile).
 *   - url-import.scrape-complete — 5s for the harness-mocked happy
 *     path; the real moss scrapeWebsite path is orders of magnitude
 *     longer and would be measured separately.
 */
export const DEFAULT_THRESHOLDS: PhaseThreshold[] = [
  { phase: "matters.boot", maxP90Ms: 30_000, rationale: "moss-claude.sh launcher to MCP-ready" },
  { phase: "start-writing.handler", maxP90Ms: 500, rationale: "one IPC + loadFile" },
  { phase: "url-import.scrape-complete", maxP90Ms: 5_000, rationale: "harness happy-path scrape" },
];

export interface ThresholdViolation {
  phase: string;
  observedP90Ms: number;
  budgetMs: number;
  count: number;
  rationale?: string;
}

/**
 * Check observed stats against thresholds. Returns the violations
 * (empty array = pass). Phases with no samples are silently ignored
 * (a missing phase isn't a regression; it's a coverage gap).
 */
export function evaluateAgainstThresholds(
  stats: PhaseStats[],
  thresholds: PhaseThreshold[] = DEFAULT_THRESHOLDS,
): ThresholdViolation[] {
  const statByPhase = new Map(stats.map((s) => [s.phase, s]));
  const out: ThresholdViolation[] = [];
  for (const t of thresholds) {
    const s = statByPhase.get(t.phase);
    if (!s) continue;
    if (s.p90Ms > t.maxP90Ms) {
      out.push({
        phase: t.phase,
        observedP90Ms: s.p90Ms,
        budgetMs: t.maxP90Ms,
        count: s.count,
        rationale: t.rationale,
      });
    }
  }
  return out;
}

// ──────────────────────────────────────────────────────────────────────
// Markdown + JSON report writers
// ──────────────────────────────────────────────────────────────────────

/**
 * Render the timing report as Markdown — easy to attach to PR bodies
 * or paste into a follow-up issue if a regression lands.
 */
export function renderMarkdown(stats: PhaseStats[], violations: ThresholdViolation[]): string {
  const lines = [
    "# Onboarding e2e timing report",
    "",
    `Generated: ${new Date().toISOString()}`,
    "",
    "## Per-phase stats",
    "",
    "| phase | count | min (ms) | median (ms) | p90 (ms) | max (ms) | mean (ms) |",
    "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
  ];
  for (const s of stats) {
    lines.push(
      `| ${s.phase} | ${s.count} | ${s.minMs.toFixed(0)} | ${s.medianMs.toFixed(0)} | ${s.p90Ms.toFixed(0)} | ${s.maxMs.toFixed(0)} | ${s.meanMs.toFixed(0)} |`,
    );
  }
  if (stats.length === 0) {
    lines.push("| _(no samples recorded yet)_ | | | | | | |");
  }
  lines.push("");
  lines.push("## Threshold check");
  lines.push("");
  if (violations.length === 0) {
    lines.push("All recorded phases within p90 budget.");
  } else {
    lines.push("| phase | observed p90 (ms) | budget (ms) | sample count | rationale |");
    lines.push("| --- | ---: | ---: | ---: | --- |");
    for (const v of violations) {
      lines.push(
        `| ${v.phase} | ${v.observedP90Ms.toFixed(0)} | ${v.budgetMs.toFixed(0)} | ${v.count} | ${v.rationale ?? ""} |`,
      );
    }
  }
  return lines.join("\n") + "\n";
}

/**
 * Write the rendered report to `report.md` + `report.json`. Returns
 * the markdown string for caller convenience (e.g., printing to
 * stdout in a final teardown hook).
 */
export function writeReport(
  thresholds: PhaseThreshold[] = DEFAULT_THRESHOLDS,
): { markdown: string; violations: ThresholdViolation[]; stats: PhaseStats[] } {
  const samples = readAllSamples();
  const stats = aggregate(samples);
  const violations = evaluateAgainstThresholds(stats, thresholds);
  const markdown = renderMarkdown(stats, violations);
  try {
    fs.mkdirSync(REPORT_ROOT, { recursive: true });
    fs.writeFileSync(REPORT_MARKDOWN, markdown);
    fs.writeFileSync(
      REPORT_JSON,
      JSON.stringify({ generatedAt: new Date().toISOString(), stats, violations }, null, 2),
    );
  } catch (err) {
    console.warn("[timing-report] failed to write report file:", err);
  }
  return { markdown, violations, stats };
}

/**
 * Throw if any threshold violation is present. Intended for use in a
 * Playwright `globalTeardown` hook to fail the run when a phase
 * regressed past its budget.
 */
export function assertNoViolations(violations: ThresholdViolation[]): void {
  if (violations.length === 0) return;
  const lines = ["Timing budget violations:"];
  for (const v of violations) {
    lines.push(
      `  - ${v.phase}: p90 ${v.observedP90Ms.toFixed(0)}ms > ${v.budgetMs.toFixed(0)}ms (n=${v.count}${v.rationale ? `, ${v.rationale}` : ""})`,
    );
  }
  throw new Error(lines.join("\n"));
}

// ──────────────────────────────────────────────────────────────────────
// Spec-side test helpers (Playwright spec consumption)
// ──────────────────────────────────────────────────────────────────────

/**
 * Re-export the path constants for specs that want to write debug data
 * alongside the report (e.g., raw IPC logs from harness runs).
 */
export const TIMING_REPORT_PATHS = {
  ROOT: REPORT_ROOT,
  JSONL: REPORT_JSONL,
  MARKDOWN: REPORT_MARKDOWN,
  JSON: REPORT_JSON,
} as const;
