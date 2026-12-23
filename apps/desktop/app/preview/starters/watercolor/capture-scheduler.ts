/**
 * When to photograph the guest on screen. Triggers (a switch settling, the guest navigating, a scroll going
 * idle) call `schedule(ms)`; this turns however many of them arrive into at
 * most one capture in flight: a trigger restarts the debounce timer, a timer
 * that fires during a capture is remembered and runs one more capture right
 * after it (the pixels changed under the first), and a capture is only
 * started when `target()` says there is a settled, painted guest to take.
 *
 * `inFlight()` lets a leg start find out whether a capture is on its way, and
 * `waitFor` holds it for that capture — bounded, so a slow snapshot costs a
 * crossfade rather than a hung hover.
 */

export interface CaptureSchedulerDeps {
  /** The guest index to capture right now, or null when nothing is capturable (mid-switch, not painted yet). */
  target(): number | null;
  /** Takes and stores one capture of `index`; never rejects. `token` is what the cache's `begin(index)` returns when it starts. */
  capture(index: number): Promise<void>;
  /** The change count `capture(index)` starts under, read when the scheduler starts it. */
  token(index: number): number;
}

export interface CaptureScheduler {
  /** (Re)starts the debounce: a capture runs `ms` after the last call. */
  schedule(ms: number): void;
  /** The capture currently running, if any. */
  inFlight(): { index: number; token: number; done: Promise<void> } | null;
  /** Resolves when the capture in flight for `index` ends, or after `maxMs`, whichever is first. */
  waitFor(index: number, maxMs: number): Promise<void>;
  dispose(): void;
}

export function createCaptureScheduler(deps: CaptureSchedulerDeps): CaptureScheduler {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let running: { index: number; token: number; done: Promise<void> } | null = null;
  let again = false;
  let disposed = false;

  function fire(): void {
    timer = null;
    if (disposed) return;
    if (running) { again = true; return; }
    const index = deps.target();
    if (index === null) return;
    const token = deps.token(index);
    const done = deps.capture(index).then(() => {
      running = null;
      if (again) { again = false; fire(); }
    });
    running = { index, token, done };
  }

  return {
    schedule(ms) {
      if (disposed) return;
      if (timer !== null) clearTimeout(timer);
      timer = setTimeout(fire, ms);
    },
    inFlight: () => running,
    waitFor(index, maxMs) {
      if (running?.index !== index) return Promise.resolve();
      let timeout: ReturnType<typeof setTimeout> | undefined;
      const limit = new Promise<void>((resolve) => { timeout = setTimeout(resolve, maxMs); });
      return Promise.race([running.done, limit]).finally(() => clearTimeout(timeout));
    },
    dispose() {
      disposed = true;
      if (timer !== null) clearTimeout(timer);
      timer = null;
    },
  };
}
