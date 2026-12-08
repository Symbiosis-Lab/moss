import { onMossEvent } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";

/* These bound the ways a build can fail to be seen (see `watchBuild`).

   NO_BUILD_MS      — total silence: nothing was triggered, so there is nothing
                      to wait for.
   SETTLE_AFTER_BUILD_MS — the preview's pickup of a finished build.
   MAX_SEAL_WAIT_MS — a pipeline that keeps talking and never lands. Backstop. */
const NO_BUILD_MS = 8000;
const SETTLE_AFTER_BUILD_MS = 1000;
const MAX_SEAL_WAIT_MS = 180_000;
const SEAL_POLL_MS = 250;

/**
 * How the two honest build phases divide the arc. Measured on a reference
 * vault (`crates/moss-build/src/build/phase.rs`): markdown parse/resolve is
 * ~72% of render time, HTML emission ~28%. These are the only two phases that
 * publish a real denominator — everything else in the pipeline reports a step
 * name, not a count, and a percentage without a denominator is invented.
 */
const MARKDOWN_SHARE = 0.72;

export type BuildWatch = {
  sealed: () => Promise<void>;
  stop: () => void;
  /** 0..100 from the build phases, or null while nothing real is known. */
  pct: () => number | null;
};

/**
 * Watch the build the pending action is about to trigger.
 *
 * `BackgroundProgress` reports "N of M" for the two render phases that have
 * a real denominator, markdown parse and HTML emission, so the arc is a
 * measurement.
 *
 * `BuildComplete` fires when the coordinator seals, after every image and
 * video worker has finished, and it is the event the preview refreshes on:
 * the preview serves the staged output, not `current`. `SitePromoted` (the
 * swap of `current`) trails the seal by the 20 s materialize debounce and is
 * held while the window is hidden, so it is never waited on. The ring closes
 * `SETTLE_AFTER_BUILD_MS` after `BuildComplete`; a promotion that arrives
 * first closes it sooner.
 */
export function watchBuild(): BuildWatch {
  let seenComplete = false;
  let seenPromoted = false;
  let completedAt = 0;
  let resolveSeal: (() => void) | null = null;
  const armedAt = performance.now();
  let phase: number | null = null;

  // `listen()` is an IPC round trip, so an unlistener can arrive after
  // stop() has run its list, as a fast-failing command does. Anything landing
  // late is retired on arrival, or its handler would go on listening to
  // every later build.
  let stopped = false;
  const unlisteners: Array<() => void> = [];
  const retire = (u: () => void) => { if (stopped) u(); else unlisteners.push(u); };
  void onMossEvent("BackgroundProgress", (msg) => {
    const { task, current, total } = msg.payload;
    if (total <= 0) return;
    if (task === "markdown") phase = (current / total) * MARKDOWN_SHARE;
    else if (task === "html_pages") phase = MARKDOWN_SHARE + (current / total) * (1 - MARKDOWN_SHARE);
  }).then(retire);
  void onMossEvent("BuildComplete", (msg) => {
    // No build identity travels with this event, so a build that was ALREADY
    // running when we armed can close the arc for work that has not started.
    // `total_time_ms` is the one discriminator available: a build that took
    // longer than we have been watching cannot be ours.
    if (msg.payload.total_time_ms > performance.now() - armedAt) return;
    seenComplete = true;
    completedAt = performance.now();
    phase = 1;
  }).then(retire);
  void onMossEvent("SitePromoted", () => {
    // Ours only if our build has already finished: the promotion of a build
    // always follows its own BuildComplete, so a swap arriving before that
    // belongs to work already in flight when we armed.
    if (!seenComplete) return;
    seenPromoted = true;
    resolveSeal?.();
  }).then(retire);

  return {
    /*
     * Waits for the build to land on the page: a beat after `BuildComplete`,
     * or `SitePromoted` if that comes first.
     *
     * The bound is not one flat timeout, because none is right in both
     * directions: the seal waits for every encode, which can take minutes on
     * a site with many photos, and some actions trigger no rebuild at all.
     * So the events answer: silence means nothing was triggered; a finished
     * build is on the page a beat later; a talking pipeline gets waited on.
     */
    sealed: () => new Promise<void>((resolve) => {
      if (seenPromoted) return resolve();
      resolveSeal = resolve;
      const t0 = performance.now();
      const poll = window.setInterval(() => {
        const waited = performance.now() - t0;
        const quiet = phase === null && !seenComplete;
        const landed = seenComplete && performance.now() - completedAt >= SETTLE_AFTER_BUILD_MS;
        if (
          seenPromoted
          || (quiet && waited > NO_BUILD_MS)
          || landed
          || waited > MAX_SEAL_WAIT_MS
        ) {
          window.clearInterval(poll);
          resolve();
        }
      }, SEAL_POLL_MS);
    }),
    stop: () => {
      stopped = true;
      for (const u of unlisteners) u();
      unlisteners.length = 0;
      phase = null;
    },
    pct: () => (phase === null ? null : Math.round(phase * 100)),
  };
}
