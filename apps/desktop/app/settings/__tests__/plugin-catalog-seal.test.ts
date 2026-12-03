/**
 * When the install ring is allowed to close.
 *
 * The ring's claim is "your change is on the page now". The preview reads the
 * staged output and refreshes on `BuildComplete`, so that event plus a short
 * settle is the page. `SitePromoted` — the swap of `.moss/build/current` — is
 * debounced 20 s after the seal (`seal_phase::IDLE`) and held while the window
 * is hidden, so waiting on it pinned the ring at its last build percentage for
 * the whole debounce. It still closes the ring if it arrives first.
 *
 * These tests drive `watchBuild()` directly. The global `listen` stub in
 * test-setup resolves to a no-op, so this file installs its own capturing mock
 * to be able to fire synthetic events into the subscribers.
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

type ListenCallback = (event: { payload: unknown }) => void;

const { mockListen, handlers } = vi.hoisted(() => {
  const handlers: ListenCallback[] = [];
  return {
    handlers,
    mockListen: vi.fn().mockImplementation((_channel: string, handler: ListenCallback) => {
      handlers.push(handler);
      return Promise.resolve(() => {
        const i = handlers.indexOf(handler);
        if (i >= 0) handlers.splice(i, 1);
      });
    }),
  };
});

vi.mock("../../platform/listen", () => ({
  listen: mockListen,
  emit: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../../bindings", () => ({
  commands: {
    getAvailableChannels: vi.fn().mockResolvedValue([]),
    getChannelIcon: vi.fn().mockResolvedValue("<svg/>"),
    installPlugin: vi.fn(),
    uninstallPlugin: vi.fn(),
    installBuiltinChannel: vi.fn(),
    uninstallBuiltinChannel: vi.fn(),
    installChannelStack: vi.fn(),
    onionpressStackStatus: vi.fn(),
  },
}));

import { watchBuild, type BuildWatch } from "../sections/plugin-catalog/build-watch";

/** Fire one typed bus message into every live subscriber. */
function fire(kind: string, payload: unknown): void {
  for (const h of [...handlers]) h({ payload: { kind, payload } });
}

/** Let the awaited `listen()` promises register their handlers. */
const settleSubscriptions = () => vi.advanceTimersByTimeAsync(0);

describe("install-ring seal", () => {
  let watching: BuildWatch;

  beforeEach(async () => {
    vi.useFakeTimers();
    handlers.length = 0;
    watching = watchBuild();
    await settleSubscriptions();
    // Put some distance between arming and the first synthetic event: a
    // BuildComplete whose `total_time_ms` exceeds the time we have been
    // watching is rejected as someone else's build, and on a frozen clock
    // every build looks older than us.
    await vi.advanceTimersByTimeAsync(1_000);
  });

  afterEach(() => {
    watching.stop();
    vi.useRealTimers();
  });

  it("closes shortly after the build finishes, without waiting for the debounced swap", async () => {
    let closed = false;
    void watching.sealed().then(() => { closed = true; });

    fire("BuildComplete", { videos_converted: 0, total_time_ms: "10", skipped_symlinks: 0 });
    await vi.advanceTimersByTimeAsync(0);
    expect(closed, "the preview needs a beat to pick the build up").toBe(false);
    // SitePromoted follows the seal by 20 s; the ring must not wait for it.
    await vi.advanceTimersByTimeAsync(2_000);
    expect(closed).toBe(true);
  });

  it("reads 100% once the build has finished, not the last phase it reported", async () => {
    watching.stop();
    watching = watchBuild();
    await settleSubscriptions();
    await vi.advanceTimersByTimeAsync(1_000);

    fire("BackgroundProgress", { task: "html_pages", current: 3, total: 11, message: "", completed: false, advisories: [] });
    expect(watching.pct()).toBeLessThan(100);
    fire("BuildComplete", { videos_converted: 0, total_time_ms: "10", skipped_symlinks: 0 });
    expect(watching.pct()).toBe(100);
  });

  it("closes at once on the generation swap when it arrives first", async () => {
    let closed = false;
    void watching.sealed().then(() => { closed = true; });

    fire("BuildComplete", { videos_converted: 0, total_time_ms: "10", skipped_symlinks: 0 });
    fire("SitePromoted", { generation_id: "gen-1" });
    await vi.advanceTimersByTimeAsync(0);
    expect(closed).toBe(true);
  });

  it("ignores a swap belonging to a build that was already running", async () => {
    let closed = false;
    void watching.sealed().then(() => { closed = true; });

    // No BuildComplete of ours yet: this promotion is someone else's.
    fire("SitePromoted", { generation_id: "gen-0" });
    await vi.advanceTimersByTimeAsync(1000);
    expect(closed).toBe(false);
  });

  it("closes on silence, because silence means nothing was triggered", async () => {
    let closed = false;
    void watching.sealed().then(() => { closed = true; });

    await vi.advanceTimersByTimeAsync(7_500);
    expect(closed).toBe(false);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(closed).toBe(true);
  });
});
