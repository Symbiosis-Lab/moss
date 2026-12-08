/**
 * Unit tests for the matters harness helpers.
 *
 * Exercises config loading, profile selection, env-var setup, and the
 * timing recorder without spinning up a real moss instance — the
 * end-to-end Playwright spec (`tests/e2e/onboarding-matters.spec.ts`)
 * is the live-fire test, gated behind MOSS_E2E_LAUNCHER.
 *
 * Test-artifact policy: temp files land under
 * `<crate>/target/test-tmp/matters-harness/` (repo-local, gitignored
 * via the top-level `/target` ignore). No `/tmp` or `TempDir::new()`.
 */
import { describe, it, expect, beforeAll, afterAll } from "vitest";
import * as fs from "node:fs";
import * as path from "node:path";

import {
  MATTERS_HARNESS_POOL_ENV,
  MATTERS_HARNESS_SEED_ENV,
  MATTERS_TEST_PROFILE_ENV,
  MattersTimingRecorder,
  loadMattersProfileConfig,
  pickTestProfile,
  setupMattersHarnessEnv,
  type MattersProfileConfig,
} from "../helpers/matters-harness";

// Repo-local temp dir: `target/test-tmp/<scope>/`, never /tmp.
const TEST_TMP = path.resolve(
  __dirname,
  "..",
  "..",
  "..",
  "target",
  "test-tmp",
  "matters-harness",
);

beforeAll(() => {
  fs.mkdirSync(TEST_TMP, { recursive: true });
});

afterAll(() => {
  // Best-effort cleanup. Subsequent runs are tolerant of leftover files.
  try {
    fs.rmSync(TEST_TMP, { recursive: true, force: true });
  } catch {
    /* ignore */
  }
});

function writeConfig(name: string, body: object): string {
  const p = path.join(TEST_TMP, name);
  fs.writeFileSync(p, JSON.stringify(body, null, 2));
  return p;
}

describe("loadMattersProfileConfig", () => {
  it("loads the canonical default config from tests/e2e/config/", () => {
    const config = loadMattersProfileConfig();
    expect(config.canonical.userName).toBe("sample");
    expect(config.canonical.displayLabel).toBe("@sample");
    expect(config.thresholds.totalImportSecondsP90).toBeGreaterThan(0);
  });

  it("throws when canonical.userName is missing", () => {
    const p = writeConfig("no-canonical.json", {
      pool: [],
      thresholds: { totalImportSecondsP90: 90 },
    });
    expect(() => loadMattersProfileConfig(p)).toThrow(/canonical\.userName/);
  });

  it("throws when pool is not an array", () => {
    const p = writeConfig("no-pool.json", {
      canonical: { userName: "sample", displayLabel: "@sample", articleCountCached: null },
      thresholds: { totalImportSecondsP90: 90 },
    });
    expect(() => loadMattersProfileConfig(p)).toThrow(/"pool" array/);
  });

  it("throws when totalImportSecondsP90 threshold is missing", () => {
    const p = writeConfig("no-threshold.json", {
      canonical: { userName: "sample", displayLabel: "@sample", articleCountCached: null },
      pool: [],
    });
    expect(() => loadMattersProfileConfig(p)).toThrow(/totalImportSecondsP90/);
  });
});

describe("pickTestProfile", () => {
  const baseConfig: MattersProfileConfig = {
    canonical: {
      userName: "sample",
      displayLabel: "@sample",
      articleCountCached: null,
    },
    pool: [
      { userName: "sample", displayLabel: "@sample", articleCountCached: null },
      { userName: "other", displayLabel: "@other", articleCountCached: 200 },
      { userName: "third", displayLabel: "@third", articleCountCached: 50 },
    ],
    thresholds: { totalImportSecondsP90: 90 },
    last_refreshed_at: "2026-05-28T00:00:00Z",
  };

  it("default mode returns the canonical profile with seed=0", () => {
    const picked = pickTestProfile(baseConfig, {} as NodeJS.ProcessEnv);
    expect(picked.mode).toBe("canonical");
    expect(picked.profile.userName).toBe("sample");
    expect(picked.seed).toBe(0);
  });

  it("stress mode picks a pool member and surfaces the seed", () => {
    const picked = pickTestProfile(baseConfig, {
      [MATTERS_HARNESS_POOL_ENV]: "stress",
      [MATTERS_HARNESS_SEED_ENV]: "42",
    } as NodeJS.ProcessEnv);
    expect(picked.mode).toBe("stress");
    expect(picked.seed).toBe(42);
    expect(["sample", "other", "third"]).toContain(picked.profile.userName);
  });

  it("identical seeds pick the same pool member (reproducibility)", () => {
    const env = {
      [MATTERS_HARNESS_POOL_ENV]: "stress",
      [MATTERS_HARNESS_SEED_ENV]: "12345",
    } as NodeJS.ProcessEnv;
    const a = pickTestProfile(baseConfig, env);
    const b = pickTestProfile(baseConfig, env);
    expect(a.profile.userName).toBe(b.profile.userName);
  });

  it("falls back to canonical when pool is empty even in stress mode", () => {
    const emptyPool = { ...baseConfig, pool: [] };
    const picked = pickTestProfile(emptyPool, {
      [MATTERS_HARNESS_POOL_ENV]: "stress",
    } as NodeJS.ProcessEnv);
    expect(picked.mode).toBe("canonical");
    expect(picked.profile.userName).toBe("sample");
  });
});

describe("setupMattersHarnessEnv", () => {
  it("emits @<userName> for the env var the plugin reads", () => {
    const env = setupMattersHarnessEnv({
      profile: {
        userName: "sample",
        displayLabel: "@sample",
        articleCountCached: null,
      },
      seed: 0,
      mode: "canonical",
    });
    // Plugin's getMattersTestProfile strips a leading @, so passing
    // @<userName> exercises that path. This is intentional — production
    // users would set MOSS_MATTERS_TEST_PROFILE="@sample" in their shell.
    expect(env[MATTERS_TEST_PROFILE_ENV]).toBe("@sample");
  });
});

describe("MattersTimingRecorder", () => {
  it("captures samples in order and reports total time", () => {
    const recorder = new MattersTimingRecorder();
    expect(recorder.count()).toBe(0);
    expect(recorder.totalSeconds()).toBe(0);

    recorder.record({
      taskId: 1,
      scope: "action_panel",
      tone: "ambient",
      state: "running",
      title: "Importing",
      wallClockMs: Date.now(),
      startedAtMs: 0,
    });
    expect(recorder.count()).toBe(1);
    expect(recorder.totalSeconds()).toBeGreaterThanOrEqual(0);
  });

  it("report() renders a tab-separated table and returns it as a string", () => {
    const recorder = new MattersTimingRecorder();
    recorder.record({
      taskId: 1,
      scope: "action_panel",
      tone: "ambient",
      state: "running",
      title: "Step 1",
      fraction: 0.25,
      wallClockMs: Date.now(),
      startedAtMs: 0,
    });
    const text = recorder.report();
    expect(text).toContain("Matters harness timing");
    expect(text).toContain("Step 1");
    expect(text).toContain("ambient");
  });

  it("assertUnderThreshold passes when total is below limit", () => {
    const recorder = new MattersTimingRecorder();
    recorder.record({
      taskId: 1,
      scope: "action_panel",
      tone: "ambient",
      state: "succeeded",
      wallClockMs: Date.now(),
      startedAtMs: 0,
    });
    expect(() =>
      recorder.assertUnderThreshold({
        canonical: { userName: "sample", displayLabel: "@sample", articleCountCached: null },
        pool: [],
        thresholds: { totalImportSecondsP90: 90 },
        last_refreshed_at: "",
      }),
    ).not.toThrow();
  });

  it("assertUnderThreshold throws when total exceeds limit", () => {
    const recorder = new MattersTimingRecorder();
    // Synthesize a sample 1000s in the future so totalSeconds() blows past
    // a tight 0.01s threshold without sleeping.
    recorder.record({
      taskId: 1,
      scope: "action_panel",
      tone: "ambient",
      state: "succeeded",
      wallClockMs: Date.now() + 1_000_000,
      startedAtMs: 0,
    });
    expect(() =>
      recorder.assertUnderThreshold({
        canonical: { userName: "sample", displayLabel: "@sample", articleCountCached: null },
        pool: [],
        thresholds: { totalImportSecondsP90: 0.01 },
        last_refreshed_at: "",
      }),
    ).toThrow(/regression/);
  });
});
