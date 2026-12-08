/**
 * Playwright globalSetup for the onboarding handlers suite.
 *
 * Clears the timing-report JSONL log so a fresh run doesn't aggregate
 * stale samples from a previous invocation. Idempotent: missing file
 * is fine, removal failure is non-fatal.
 *
 * Wired by `playwright/onboarding-handlers.config.ts` as
 * `globalSetup: require.resolve("./tests/e2e/helpers/timing-report-global-setup.ts")`.
 */
import * as fs from "node:fs";

import { TIMING_REPORT_PATHS } from "./timing-report";

export default async function globalSetup(): Promise<void> {
  try {
    if (fs.existsSync(TIMING_REPORT_PATHS.JSONL)) {
      fs.rmSync(TIMING_REPORT_PATHS.JSONL);
    }
  } catch (err) {
    console.warn("[timing-report-global-setup] could not clear JSONL:", err);
  }
}
