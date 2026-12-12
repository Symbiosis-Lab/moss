// Ends a render-gate run once its first failures share one cause, so a setup
// broken for every test frees the machine in minutes, not after a timeout per
// test. Only failures past their retries count, and different causes never stop
// a run, so a regression still reports every test it breaks.
import type { Reporter, TestCase, TestResult } from '@playwright/test/reporter';

const SAME_CAUSE = 3;

// Each error's first line, without colours or numbers (ports, timings), and where
// it was thrown: a matcher's first line is the same for every test it fails.
function cause(result: TestResult): string {
  return result.errors
    .map((error) => {
      const line = (error.message ?? error.value ?? '').replace(/\x1b\[[0-9;]*m/g, '').split('\n')[0].replace(/\d+/g, '#');
      return error.location ? `${line} at ${error.location.file}:${error.location.line}` : line;
    })
    .join(' | ');
}

export default class OneCauseStop implements Reporter {
  private causes: string[] = [];

  onTestEnd(test: TestCase, result: TestResult) {
    if (this.causes.length >= SAME_CAUSE) return;
    if (test.outcome() !== 'unexpected' || test.results.length <= test.retries) return;
    this.causes.push(cause(result));
    if (this.causes.length === SAME_CAUSE && new Set(this.causes).size === 1) {
      console.error(`STOPPED: the first ${SAME_CAUSE} failures share one cause, so the rest are not run: ${this.causes[0]}`);
      // Playwright's own interrupt: workers and web servers shut down, the run exits non-zero.
      process.kill(process.pid, 'SIGINT');
    }
  }

  printsToStdio() {
    return false;
  }
}
