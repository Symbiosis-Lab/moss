/**
 * Contract tests for the REAL machine-scoped stack-download adapter.
 *
 * Surface promise: progress bars live in the
 * HAIRLINE (via PreviewManager's ambient facade); toasts only announce state
 * changes (ready ack / failure). Here the progress comes from the
 * `detached-tasks` feed (`ingestDetachedTasks`) and the terminal state from the
 * `install_channel_stack` invoke's resolve/reject (`startStackDownload`).
 */

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

// The adapter imports NO bindings and NO @tauri-apps — the install invoke is
// injected — so only the ordinary app modules it touches are mocked here.
const { mockShowAck, mockShowToast, mockRemoveToastById, mockInstall } = vi.hoisted(() => ({
  mockShowAck: vi.fn(),
  mockShowToast: vi.fn(),
  mockRemoveToastById: vi.fn(),
  mockInstall: vi.fn(),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", () => ({
  showAck: mockShowAck,
  showToast: mockShowToast,
  removeToastById: mockRemoveToastById,
}));

import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import type { ClearNoticeEvent, PushNoticeEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import {
  applyDownloading,
  applyFailed,
  applySucceeded,
  describeStackStep,
  ingestDetachedTasks,
  getStackDownload,
  stackDownloadLabel,
  stackFailureNotice,
  startStackDownload,
  setStackDownloadSurfaceVisible,
  _resetStackDownloadsForTest,
  _setInstallerForTest,
  _setStatusProbeForTest,
  type StackStepDetail,
} from "../sections/stack-download";

function stubPreviewManager() {
  let active = false;
  const pm = {
    beginAmbientDownload: vi.fn(() => {
      active = true;
      return true;
    }),
    isAmbientDownloadActive: vi.fn(() => active),
    setAmbientDownloadProgress: vi.fn(),
    endAmbientDownload: vi.fn(() => {
      active = false;
    }),
  };
  (window as any).mossPreviewManager = pm;
  return pm;
}

function stackTask(channelId: string, progress: number, detail?: StackStepDetail | null) {
  return {
    id: 1,
    kind: "stack_install",
    owner: "machine",
    channelId,
    label: "Installing",
    progress,
    detail,
  };
}

const detail = (step: string, extra: Partial<StackStepDetail> = {}): StackStepDetail => ({
  step,
  bytesDone: null,
  bytesTotal: null,
  pct: null,
  ...extra,
});

describe("stack-download adapter surfaces", () => {
  beforeEach(() => {
    _resetStackDownloadsForTest();
    mockShowAck.mockClear();
    mockShowToast.mockClear();
    mockRemoveToastById.mockClear();
    mockInstall.mockReset();
    _setInstallerForTest(mockInstall);
  });

  afterEach(() => {
    _resetStackDownloadsForTest();
    delete (window as any).mossPreviewManager;
  });

  // The tile's ring and the hairline advisory answer DIFFERENT
  // questions — what state is this tile in, versus what is moss doing right
  // now — so the catalog being open is no reason to stop answering the second.
  it.each([false, true])(
    "feed progress drives the hairline whether or not the catalog is open (visible=%s)",
    (visible) => {
      const pm = stubPreviewManager();
      setStackDownloadSurfaceVisible(visible);

      ingestDetachedTasks([stackTask("github", 0.05)]);

      expect(pm.beginAmbientDownload).toHaveBeenCalled();
      // Real byte fraction (5%) plus the hover-detail label for the hairline.
      expect(pm.setAmbientDownloadProgress).toHaveBeenCalledWith(
        0.05,
        expect.stringContaining("5%"),
      );
      expect(pm.endAmbientDownload).not.toHaveBeenCalled();
      // Only the TOAST is arbitrated: it would repeat a visible tile.
      expect(mockShowToast).not.toHaveBeenCalled();
      expect(mockShowAck).not.toHaveBeenCalled();
    },
  );

  it("opening the catalog mid-install continues the same pass, it does not end it", () => {
    const pm = stubPreviewManager();
    setStackDownloadSurfaceVisible(false);
    applyDownloading("github", 20);
    expect(pm.beginAmbientDownload).toHaveBeenCalled();

    setStackDownloadSurfaceVisible(true);
    applyDownloading("github", 40);

    // One arc across the boundary. Ending the pass here restarted the bar from
    // nothing the moment the user opened the surface they launched it from.
    expect(pm.endAmbientDownload).not.toHaveBeenCalled();
    expect(pm.setAmbientDownloadProgress).toHaveBeenCalledWith(0.4, expect.stringContaining("40%"));
  });

  it("completion ends the pass full and announces with a label-only ack", () => {
    const pm = stubPreviewManager();
    setStackDownloadSurfaceVisible(false);
    applyDownloading("github", 90);

    applySucceeded("github");

    expect(pm.endAmbientDownload).toHaveBeenCalledWith(true);
    expect(mockShowAck).toHaveBeenCalledWith("GitHub ready");
    expect(mockShowToast).not.toHaveBeenCalled();
    expect(getStackDownload("github")).toBeUndefined();
  });

  it("failure fades the pass and announces with a label-only blocking toast", () => {
    const pm = stubPreviewManager();
    setStackDownloadSurfaceVisible(false);
    applyDownloading("github", 40);

    applyFailed("github");

    expect(pm.endAmbientDownload).toHaveBeenCalledWith(false);
    expect(mockShowToast).toHaveBeenCalledTimes(1);
    const [advisory, options] = mockShowToast.mock.calls[0];
    expect(advisory.severity).toBe("Blocking");
    expect(options).not.toHaveProperty("progress");
    expect(getStackDownload("github")?.phase).toBe("failed");
  });

  /**
   * The unhappy path has to reach the same surface the happy one does. A
   * hairline that narrates four bands and goes silent on a refusal leaves the user
   * with nothing: with the catalog open there is no toast either.
   */
  it("a failure posts a sticky notice into the advisory, catalog open or closed", () => {
    const seen: PushNoticeEvent[] = [];
    const off = eventBus.on<PushNoticeEvent>(Events.PUSH_NOTICE, (e) => seen.push(e));
    stubPreviewManager();
    setStackDownloadSurfaceVisible(true);
    applyDownloading("github", 40);

    applyFailed("github", "boom");

    expect(seen).toHaveLength(1);
    expect(seen[0].sticky).toBe(true);
    expect(seen[0].severity).toBe("NeedsAction");
    // Machine-scoped: the stack is not part of the user's site.
    expect(seen[0].scope).toBe("Environment");
    // Silent toast — the tile the user is looking at already carries this.
    expect(mockShowToast).not.toHaveBeenCalled();
    off();
  });

  it("a success clears the notice a previous failure left behind", () => {
    const cleared: ClearNoticeEvent[] = [];
    const off = eventBus.on<ClearNoticeEvent>(Events.CLEAR_NOTICE, (e) => cleared.push(e));
    stubPreviewManager();
    setStackDownloadSurfaceVisible(false);

    applyFailed("github", "boom");
    applyDownloading("github", 10);
    applySucceeded("github");

    expect(cleared.map((c) => c.task)).toContain("stack-install:github");
    off();
  });

  /**
   * moss's Rust prefixes a STABLE reason code to errors it understands
   * (`stack_install::start_refusal`). The code is the contract, not the
   * launcher's wording — so a rephrased vendor sentence changes nothing the
   * user reads, and the vendor text is dropped rather than repeated under a
   * head that already says it in their language.
   */
  it("a recognized reason code becomes moss's own sentence, without the vendor's", () => {
    const { head, detail } = stackFailureNotice(
      "onionpress",
      "already-starting: start: refused — PID 4823 is already starting this stack",
    );

    expect(head).toContain("OnionPress");
    expect(head).toMatch(/already starting/i);
    expect(head).not.toContain("4823");
    expect(detail).toBeNull();
  });

  it("an unrecognized error keeps the machine's own words as the evidence", () => {
    const raw = "OnionPress start exited with exit status: 1 — no space left on device";
    const { head, detail } = stackFailureNotice("onionpress", raw);

    // Generic head, because moss did not understand it — but the text still
    // reaches the user instead of being replaced by check-your-connection copy.
    expect(head).not.toMatch(/already starting/i);
    expect(detail).toBe(raw);
    // A colon-bearing prefix that is NOT a known code stays part of the detail.
    expect(stackFailureNotice("onionpress", "weird-thing: happened").detail).toBe(
      "weird-thing: happened",
    );
  });

  it("when site work owns the hairline, the download shows no ambient encoding and retries", () => {
    const pm = stubPreviewManager();
    pm.beginAmbientDownload.mockReturnValue(false);
    pm.isAmbientDownloadActive.mockReturnValue(false);
    setStackDownloadSurfaceVisible(false);

    // Three feed ticks, each borrowing the hairline is refused.
    ingestDetachedTasks([stackTask("github", 0.01)]);
    ingestDetachedTasks([stackTask("github", 0.02)]);
    ingestDetachedTasks([stackTask("github", 0.03)]);

    expect(pm.setAmbientDownloadProgress).not.toHaveBeenCalled();
    expect(pm.beginAmbientDownload.mock.calls.length).toBeGreaterThan(1);
    expect(mockShowToast).not.toHaveBeenCalled();
  });

  it("a wire snapshot with NO progress yet keeps pct null — the ring's indeterminate phase", () => {
    const pm = stubPreviewManager();
    setStackDownloadSurfaceVisible(false);

    ingestDetachedTasks([
      { id: 1, kind: "stack_install", owner: "machine", channelId: "onionpress", label: "Installing", progress: null },
    ]);

    // Null is preserved (not fabricated into 0%) so the tile's ring can turn
    // without claiming a measurement. Two independent halves, both required:
    // the FRACTION stays null — setAmbientDownloadProgress documents null as
    // "live but no numeric claim yet", and a fabricated 0 would paint a fill
    // that reads as stuck — and the LABEL says the verb rather than printing
    // a 0% nobody reported.
    expect(getStackDownload("onionpress")?.pct).toBeNull();
    expect(pm.setAmbientDownloadProgress).toHaveBeenCalledWith(null, expect.stringContaining("Adding"));
    expect(pm.setAmbientDownloadProgress).not.toHaveBeenCalledWith(
      expect.anything(),
      expect.stringContaining("%"),
    );

    // First numeric tick hands off to a real percentage.
    ingestDetachedTasks([
      { id: 1, kind: "stack_install", owner: "machine", channelId: "onionpress", label: "Installing", progress: 0.42 },
    ]);
    expect(getStackDownload("onionpress")?.pct).toBe(42);
    expect(pm.setAmbientDownloadProgress).toHaveBeenLastCalledWith(0.42, expect.stringContaining("42%"));
  });

  it("ingest keys by channelId and ignores non-stack detached tasks", () => {
    setStackDownloadSurfaceVisible(true); // no ambient noise
    ingestDetachedTasks([
      { id: 1, kind: "deploy", owner: "project", channelId: null, label: "Deploying", progress: 0.5 },
      stackTask("onionpress", 0.42),
    ]);
    expect(getStackDownload("onionpress")?.pct).toBe(42);
    expect(getStackDownload("deploy")).toBeUndefined();
  });

  it("a progress-less sibling task cannot repaint an installing channel", () => {
    setStackDownloadSurfaceVisible(true);
    // Same channel twice in one snapshot: a live install plus a progress-less
    // ensure/recover task. Whichever order the registry lists them, the
    // numeric one wins.
    ingestDetachedTasks([
      { ...stackTask("onionpress", 0.62, detail("pulling")), id: 1 },
      { ...stackTask("onionpress", 0, null), id: 2, progress: null },
    ]);
    expect(getStackDownload("onionpress")?.pct).toBe(62);
    expect(getStackDownload("onionpress")?.detail?.step).toBe("pulling");

    ingestDetachedTasks([
      { ...stackTask("onionpress", 0, null), id: 2, progress: null },
      { ...stackTask("onionpress", 0.64, detail("pulling")), id: 1 },
    ]);
    expect(getStackDownload("onionpress")?.pct).toBe(64);
  });

  it("two numeric siblings merge by max", () => {
    setStackDownloadSurfaceVisible(true);
    ingestDetachedTasks([
      { ...stackTask("onionpress", 0.7), id: 1 },
      { ...stackTask("onionpress", 0.05), id: 2 },
    ]);
    expect(getStackDownload("onionpress")?.pct).toBe(70);
  });

  it("a task vanishing from the feed clears its channel — no stuck 'installing'", () => {
    const pm = stubPreviewManager();
    setStackDownloadSurfaceVisible(false);
    // A feed-driven task with no invoke of ours (ensure_onionpress_ready):
    // when its scope drops it just leaves the snapshot, and that absence is
    // the only terminal signal the frontend will ever get.
    ingestDetachedTasks([stackTask("onionpress", 0.4)]);
    expect(getStackDownload("onionpress")?.phase).toBe("downloading");

    ingestDetachedTasks([]);

    expect(getStackDownload("onionpress")).toBeUndefined();
    expect(pm.endAmbientDownload).toHaveBeenCalledWith(false);
    // Outcome unknown from the feed alone — announce nothing.
    expect(mockShowAck).not.toHaveBeenCalled();
    expect(mockShowToast).not.toHaveBeenCalled();
  });

  it("an optimistic paint the feed never listed survives a feedless snapshot", () => {
    setStackDownloadSurfaceVisible(true);
    // startStackDownload paints before the backend task registers; a snapshot
    // already in flight (triggered by an unrelated task) must not wipe it.
    applyDownloading("onionpress", null);
    ingestDetachedTasks([]);
    expect(getStackDownload("onionpress")?.phase).toBe("downloading");
  });

  it("startStackDownload: a resolving install clears the tile and acks", async () => {
    const pm = stubPreviewManager();
    setStackDownloadSurfaceVisible(false);
    mockInstall.mockResolvedValue({ status: "ok", data: null });

    await startStackDownload("onionpress");

    expect(mockInstall).toHaveBeenCalledWith("onionpress");
    expect(getStackDownload("onionpress")).toBeUndefined();
    expect(pm.endAmbientDownload).toHaveBeenCalledWith(true);
    expect(mockShowAck).toHaveBeenCalled();
  });

  it("startStackDownload: a rejecting install leaves a sticky failed tile", async () => {
    stubPreviewManager();
    setStackDownloadSurfaceVisible(true); // tile surface, no toast either way
    mockInstall.mockResolvedValue({ status: "error", error: "boom" });

    await startStackDownload("onionpress");

    expect(getStackDownload("onionpress")?.phase).toBe("failed");
  });

  it("a settled (succeeded) channel is not re-painted by a late feed snapshot", async () => {
    setStackDownloadSurfaceVisible(true);
    mockInstall.mockResolvedValue({ status: "ok", data: null });
    await startStackDownload("onionpress");
    expect(getStackDownload("onionpress")).toBeUndefined();

    // A late/level-triggered snapshot still lists the task — must NOT resurrect it.
    ingestDetachedTasks([stackTask("onionpress", 0.99)]);
    expect(getStackDownload("onionpress")).toBeUndefined();

    // Once it leaves the feed, the id is forgotten so a re-trigger starts clean.
    ingestDetachedTasks([]);
    ingestDetachedTasks([stackTask("onionpress", 0.1)]);
    expect(getStackDownload("onionpress")?.phase).toBe("downloading");
  });

  it("an install that completes while Tor is still bootstrapping softens the ack", async () => {
    // bring_up deliberately tolerates an unfinished Tor bootstrap (starting
    // must not block on a slow network) — the ack then must not claim the
    // .onion is ready when the receiver says it is not yet.
    stubPreviewManager();
    setStackDownloadSurfaceVisible(false);
    mockInstall.mockResolvedValue({ status: "ok", data: null });
    _setStatusProbeForTest(async () => ({
      status: "ok",
      data: { running: true, bootstrap_pct: 45, onion_reachable: false },
    }));

    await startStackDownload("onionpress");

    expect(mockShowAck).toHaveBeenCalledWith(expect.stringContaining("Tor is still connecting"));
  });

  it("an unknown Tor state never softens the ack — positive evidence only", async () => {
    stubPreviewManager();
    setStackDownloadSurfaceVisible(false);
    mockInstall.mockResolvedValue({ status: "ok", data: null });
    _setStatusProbeForTest(async () => {
      throw new Error("probe unavailable");
    });

    await startStackDownload("onionpress");

    expect(mockShowAck).toHaveBeenCalledWith("OnionPress ready");
  });

  it("a feed detail rides along into state and the hover label names the step", () => {
    const pm = stubPreviewManager();
    setStackDownloadSurfaceVisible(false);

    ingestDetachedTasks([
      stackTask("onionpress", 0.4, detail("pulling", { bytesDone: 43e6, bytesTotal: 210e6 })),
    ]);

    expect(getStackDownload("onionpress")?.detail?.step).toBe("pulling");
    const label = pm.setAmbientDownloadProgress.mock.calls.at(-1)![1] as string;
    expect(label).toContain("40%");
    expect(label).toContain("Pulling images (43 MB / 210 MB)");
  });
});

describe("describeStackStep / stackDownloadLabel", () => {
  it("renders each known step key; byte and percent variants fill in", () => {
    // The dead-zone keys emitted by stack_install.rs outside start_stack's
    // log-tail estimator (lock wait, download, stage, provisioning).
    expect(describeStackStep(detail("queued"))).toBe("Waiting for another OnionPress task to finish…");
    expect(describeStackStep(detail("connecting"))).toBe("Connecting to the download server…");
    expect(describeStackStep(detail("downloading"))).toBe("Downloading OnionPress…");
    expect(
      describeStackStep(detail("downloading", { bytesDone: 43e6, bytesTotal: 167e6 })),
    ).toBe("Downloading OnionPress (43 MB / 167 MB)…");
    expect(describeStackStep(detail("stopping"))).toBe("Stopping the running stack…");
    expect(describeStackStep(detail("mounting"))).toBe("Opening the disk image…");
    expect(describeStackStep(detail("copying"))).toBe("Copying the app into place…");
    expect(describeStackStep(detail("provisioning"))).toBe("Setting up WordPress…");
    // The estimator's own keys (start_progress.rs step_detail).
    expect(describeStackStep(detail("preparing"))).toBe("Starting the container runtime…");
    expect(describeStackStep(detail("pulling"))).toBe("Pulling images…");
    expect(
      describeStackStep(detail("pulling", { bytesDone: 43e6, bytesTotal: 210e6 })),
    ).toBe("Pulling images (43 MB / 210 MB)…");
    expect(
      describeStackStep(detail("pulling", { bytesDone: 0, bytesTotal: 2.4e9 })),
    ).toBe("Pulling images (1 kB / 2.4 GB)…");
    expect(describeStackStep(detail("containers"))).toBe("Starting containers…");
    expect(describeStackStep(detail("tor"))).toBe("Starting Tor…");
    expect(describeStackStep(detail("waiting"))).toBe("Waiting for Tor to connect…");
    expect(describeStackStep(detail("waiting", { pct: 45 }))).toBe(
      "Waiting for Tor to bootstrap — 45%",
    );
    expect(describeStackStep(detail("ready"))).toBe("Finishing up…");
  });

  it("degrades to null on no detail or a step key this build doesn't know", () => {
    expect(describeStackStep(null)).toBeNull();
    expect(describeStackStep(undefined)).toBeNull();
    expect(describeStackStep(detail("from-the-future"))).toBeNull();
  });

  it("labels fall back to the plain percent line without a describable step", () => {
    const plain = stackDownloadLabel("onionpress", { phase: "downloading", pct: 12 });
    expect(plain).toContain("12%");
    const stepped = stackDownloadLabel("onionpress", {
      phase: "downloading",
      pct: 12,
      detail: detail("tor"),
    });
    expect(stepped).toContain("12%");
    expect(stepped).toContain("Starting Tor…");
  });

  it("a null pct labels with the stage text alone — never a fabricated 0%", () => {
    const bare = stackDownloadLabel("onionpress", { phase: "downloading", pct: null });
    expect(bare).not.toContain("%");
    expect(bare).toContain("OnionPress");
    const stepped = stackDownloadLabel("onionpress", {
      phase: "downloading",
      pct: null,
      detail: detail("preparing"),
    });
    expect(stepped).not.toContain("%");
    expect(stepped).toContain("Starting the container runtime…");
  });
});
