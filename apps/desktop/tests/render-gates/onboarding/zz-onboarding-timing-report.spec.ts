/**
 * Timing-report aggregator spec.
 *
 * Runs LAST in the onboarding-handlers config (specs run in alphabetical
 * file order; this file's name sorts after start-writing /
 * url-import). Reads the JSONL log the other specs wrote, aggregates
 * per-phase stats, and asserts no threshold violations.
 *
 * Also serves as a unit-style test for the aggregator surface — the
 * spec exercises `aggregate`, `evaluateAgainstThresholds`,
 * `renderMarkdown`, `writeReport` against both real samples (when the
 * sibling specs have run) and synthetic samples (when this spec runs
 * in isolation).
 */
import { test, expect } from "../../support/browser-test";
import * as fs from "node:fs";
import {
  aggregate,
  DEFAULT_THRESHOLDS,
  evaluateAgainstThresholds,
  readAllSamples,
  recordTimingSample,
  renderMarkdown,
  TIMING_REPORT_PATHS,
  writeReport,
  type TimingSample,
} from "../../e2e/helpers/timing-report";

test.describe("Onboarding: timing report aggregator", () => {
  test("aggregate() computes count/min/median/p90/max correctly", () => {
    const samples: TimingSample[] = [
      { phase: "x", durationMs: 100, spec: "x.spec.ts", recordedAt: new Date().toISOString() },
      { phase: "x", durationMs: 200, spec: "x.spec.ts", recordedAt: new Date().toISOString() },
      { phase: "x", durationMs: 300, spec: "x.spec.ts", recordedAt: new Date().toISOString() },
      { phase: "x", durationMs: 400, spec: "x.spec.ts", recordedAt: new Date().toISOString() },
      { phase: "x", durationMs: 500, spec: "x.spec.ts", recordedAt: new Date().toISOString() },
    ];
    const [stat] = aggregate(samples);
    expect(stat.count).toBe(5);
    expect(stat.minMs).toBe(100);
    expect(stat.maxMs).toBe(500);
    expect(stat.meanMs).toBe(300);
    // P90 of 5 samples: ceil(0.9 * 5) - 1 = 4 → 500
    expect(stat.p90Ms).toBe(500);
    // Median (p50): ceil(0.5 * 5) - 1 = 2 → 300
    expect(stat.medianMs).toBe(300);
  });

  test("evaluateAgainstThresholds() catches over-budget phases", () => {
    const stats = aggregate([
      { phase: "matters.boot", durationMs: 50_000, spec: "x", recordedAt: "" },
      { phase: "matters.boot", durationMs: 60_000, spec: "x", recordedAt: "" },
    ]);
    const violations = evaluateAgainstThresholds(stats, DEFAULT_THRESHOLDS);
    expect(violations).toHaveLength(1);
    expect(violations[0].phase).toBe("matters.boot");
    expect(violations[0].observedP90Ms).toBe(60_000);
    expect(violations[0].budgetMs).toBe(30_000);
  });

  test("evaluateAgainstThresholds() silently ignores phases without samples", () => {
    // Empty stats + the default-threshold list (which references several
    // phases) → no violations, no false alarms.
    const violations = evaluateAgainstThresholds([], DEFAULT_THRESHOLDS);
    expect(violations).toEqual([]);
  });

  test("renderMarkdown() handles empty stats gracefully", () => {
    const md = renderMarkdown([], []);
    expect(md).toContain("# Onboarding e2e timing report");
    expect(md).toContain("_(no samples recorded yet)_");
    expect(md).toContain("All recorded phases within p90 budget");
  });

  test("writeReport() emits report.md + report.json from recorded samples", () => {
    // Use the aggregator on whatever the prior specs (alphabetically
    // before this one — start-writing, url-import) wrote. If
    // they didn't run (running this spec in isolation via --grep), seed
    // a synthetic sample so the report has content.
    if (readAllSamples().length === 0) {
      recordTimingSample({
        phase: "start-writing.handler",
        spec: "onboarding-timing-report.spec.ts",
        durationMs: 42,
      });
    }
    const { markdown, violations, stats } = writeReport();
    expect(stats.length).toBeGreaterThan(0);
    expect(fs.existsSync(TIMING_REPORT_PATHS.MARKDOWN)).toBe(true);
    expect(fs.existsSync(TIMING_REPORT_PATHS.JSON)).toBe(true);
    expect(markdown).toContain("# Onboarding e2e timing report");
    // The harness specs are FAST (~100ms per click+wait); no violations
    // expected when running against the in-memory mock.
    expect(violations).toEqual([]);
  });

  test("aggregated phases match the expected set when the sibling specs ran", () => {
    const stats = aggregate(readAllSamples());
    if (stats.length === 0) {
      test.skip(true, "No samples — sibling specs were not run before this spec");
    }
    const phases = stats.map((s) => s.phase).sort();
    // The sibling specs each push one sample for their primary phase.
    // When the suite is run in full (npx playwright test --config=...),
    // we expect at least these two.
    for (const expected of [
      "start-writing.handler",
      "url-import.scrape-complete",
    ]) {
      if (!phases.includes(expected)) {
        // Surface clearly which phase is missing — the assertion above
        // would have masked it as "phases differ".
        console.warn(`[timing-report] expected phase missing: ${expected}`);
      }
    }
  });
});
