import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const { runProjectOpenHooks, approvePlugin } = vi.hoisted(() => ({
  runProjectOpenHooks: vi.fn(),
  approvePlugin: vi.fn(),
}));

vi.mock("../bindings", () => ({
  commands: { runProjectOpenHooks, approvePlugin },
}));


const { askAtOpen, resetFolderTrust } = vi.hoisted(() => ({ askAtOpen: vi.fn(), resetFolderTrust: vi.fn() }));
vi.mock("../workflows/folder-trust/folder-trust", () => ({ askAtOpen, resetFolderTrust }));

vi.mock("../settings/sections/analytics", () => ({
  AnalyticsSection: vi.fn().mockImplementation(() => ({ id: "analytics" })),
}));

import { __test__runHooksOnce, __test__resetHooksCache, __test__currentHooksGeneration, applyHooksReport, registerAnalyticsOnFirstPublish } from "../app-hooks";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { setOverlayUp, __test__reset as resetOverlayGate } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/overlay-toast-gate";

describe("runHooksOnce", () => {
  beforeEach(() => {
    runProjectOpenHooks.mockReset();
    __test__resetHooksCache();
  });

  it("invokes runProjectOpenHooks exactly once when called concurrently", async () => {
    let resolve!: (v: unknown) => void;
    runProjectOpenHooks.mockImplementation(
      () => new Promise((r) => { resolve = r; }),
    );

    const p1 = __test__runHooksOnce();
    const p2 = __test__runHooksOnce();
    expect(runProjectOpenHooks).toHaveBeenCalledTimes(1);

    resolve({ status: "ok", data: stubReport() });
    const [r1, r2] = await Promise.all([p1, p2]);
    expect(r1).toBe(r2);
  });

  it("makes a fresh call after the cached promise settles", async () => {
    runProjectOpenHooks.mockResolvedValue({ status: "ok", data: stubReport() });
    await __test__runHooksOnce();
    await __test__runHooksOnce();
    expect(runProjectOpenHooks).toHaveBeenCalledTimes(2);
  });

  it("__test__resetHooksCache clears in-flight cache so the next caller starts fresh", async () => {
    let resolveFirst!: (v: unknown) => void;
    runProjectOpenHooks.mockImplementationOnce(
      () => new Promise((r) => { resolveFirst = r; }),
    );
    runProjectOpenHooks.mockResolvedValueOnce({ status: "ok", data: stubReport() });

    const p1 = __test__runHooksOnce();
    __test__resetHooksCache();
    const p2 = __test__runHooksOnce();
    expect(runProjectOpenHooks).toHaveBeenCalledTimes(2);

    resolveFirst({ status: "ok", data: stubReport() });
    await Promise.all([p1, p2]);
  });
});

function stubReport() {
  return {
    pull_site_data: { kind: "skipped", reason: "not moss-hosted" },
    migrate_legacy_config: { kind: "skipped", reason: "no migrations" },
    reconcile_identity: { kind: "skipped", reason: "no reconcile" },
    reconcile_identity_outcome: null,
    folder_trust: { answer: null, plugins: [] },
  };
}

describe("applyHooksReport", () => {
  let registered: Array<{ id: string; section: { id: string } }>;
  let unregistered: string[];
  let toasts: Array<{
    message: string;
    level: string;
    actions: Array<{ label: string; onClick?: () => void }>;
    persistent?: boolean;
    id?: string;
  }>;
  let acks: string[];
  let reconcileSet: Array<unknown>;

  const fakeModal = {
    registerSection: (section: { id: string }, asId?: string) => {
      registered.push({ id: asId ?? section.id, section });
    },
    unregisterSection: (id: string) => {
      unregistered.push(id);
    },
    hasSection: (id: string) => registered.some((r) => r.id === id),
  };
  const fakeStore = { set: (v: unknown) => { reconcileSet.push(v); } };
  const fakeToast = {
    showToast: (
      advisory: { what: string; severity: string; action?: { label: string; onClick?: () => void } },
      o?: { id?: string; persistent?: boolean; actions?: Array<{ label: string; onClick?: () => void }> },
    ) => {
      toasts.push({
        message: advisory.what,
        level: advisory.severity,
        actions: o?.actions ?? (advisory.action ? [advisory.action] : []),
        persistent: o?.persistent,
        id: o?.id,
      });
    },
    showAck: (what: string) => {
      acks.push(what);
    },
  };

  beforeEach(() => {
    registered = [];
    unregistered = [];
    toasts = [];
    acks = [];
    approvePlugin.mockReset();
    askAtOpen.mockReset();
    reconcileSet = [];
    resetOverlayGate();
  });

  afterEach(() => {
    resetOverlayGate();
  });

  it("registers AnalyticsSection when pull_site_data succeeded", () => {
    applyHooksReport(
      { status: "ok", data: { ...stubReport(), pull_site_data: { kind: "ok", summary: "synced" } } } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    expect(registered.map((r) => r.id)).toEqual(["analytics"]);
  });

  it("keeps a newly registered tab when the earlier open report skipped the pull", () => {
    const stop = registerAnalyticsOnFirstPublish(fakeModal, () => "/s");
    eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: "https://site.example", method: "moss", folder: "/s" });
    stop();
    applyHooksReport(
      { status: "ok", data: stubReport() } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    expect(unregistered).toEqual([]);
    expect(registered.map((r) => r.id)).toEqual(["analytics"]);
  });

  // A folder opened before its first publish gets "skipped"; the first
  // publish to moss must bring the tab without opening the folder again.
  it("registers AnalyticsSection when a first publish to moss lands, and not for another host", () => {
    applyHooksReport(
      { status: "ok", data: stubReport() } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    const stop = registerAnalyticsOnFirstPublish(fakeModal, () => "/s");
    eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: "https://x.example", method: "github", folder: "/s" });
    expect(registered).toEqual([]);
    eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: "https://tide.mosspub.page", method: "moss", folder: "/s" });
    stop();
    expect(registered.map((r) => r.id)).toEqual(["analytics"]);
  });

  it("ignores registration from a folder the author has left", () => {
    let folder = "/first";
    const stop = registerAnalyticsOnFirstPublish(fakeModal, () => folder);
    folder = "/next";
    eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: "https://first.example", method: "moss", folder: "/first" });
    stop();
    expect(registered).toEqual([]);
  });

  it("leaves a registered Analytics section in place when a first publish lands", () => {
    const mounted = { id: "analytics" };
    registered.push({ id: "analytics", section: mounted });
    const stop = registerAnalyticsOnFirstPublish(fakeModal, () => "/s");
    eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: "https://tide.mosspub.page", method: "moss", folder: "/s" });
    stop();
    expect(registered).toEqual([{ id: "analytics", section: mounted }]);
  });

  const asked = { answer: null, plugins: [{ id: "stranger", display_name: "Stranger", deploys: false, waiting: true }] };

  // The folder-trust question has no other home, so it is asked whatever the
  // trigger, gated only by overlay-toast-gate.ts: the site opens first.
  it("asks whether to trust the folder once the overlay drops", () => {
    setOverlayUp(true);
    applyHooksReport(
      { status: "ok", data: { ...stubReport(), folder_trust: asked } } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    expect(askAtOpen).not.toHaveBeenCalled();

    setOverlayUp(false);
    expect(askAtOpen).toHaveBeenCalledWith(asked);
    expect(toasts).toEqual([]);
  });

  it("a question still queued behind the overlay does not ask the next folder, and the next folder starts unanswered", () => {
    setOverlayUp(true);
    applyHooksReport(
      { status: "ok", data: { ...stubReport(), folder_trust: asked } } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    resetFolderTrust.mockReset();
    __test__resetHooksCache();
    setOverlayUp(false);
    expect(askAtOpen).not.toHaveBeenCalled();
    expect(resetFolderTrust).toHaveBeenCalled();
  });

  it("does NOT toast on revoked — the Deployment row is the surface", () => {
    applyHooksReport(
      {
        status: "ok",
        data: {
          ...stubReport(),
          reconcile_identity_outcome: { state: { kind: "revoked" } },
        },
      } as any,
      { trigger: "user_action", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    // Revoked is visible in the Deployment row —
    // no toast so the signal lives in exactly one home, regardless of trigger.
    expect(toasts).toHaveLength(0);
    expect(reconcileSet).toHaveLength(1);
    expect(reconcileSet[0]).toEqual({ state: { kind: "revoked" } });
  });

  it("toasts on network_error when the user acted (folder switch) — no inline surface available", () => {
    applyHooksReport(
      {
        status: "ok",
        data: {
          ...stubReport(),
          reconcile_identity_outcome: { state: { kind: "network_error" } },
        },
      } as any,
      { trigger: "user_action", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    expect(toasts).toHaveLength(1);
    expect(toasts[0].level).toBe("NeedsAction");
    expect(toasts[0].message).toBe(t("deployment.email.reconcile_toast"));
  });

  // A background-discovered network_error
  // (an ordinary boot, no user gesture) stays in its other home, the
  // Deployment row — deleting showReconcileToasts made this toast at boot
  // instead, which the old flag used to suppress. Same rule as Matters'
  // notifySessionExpired(trigger): background never toasts.
  it("does NOT toast on network_error at boot (background) — the Deployment row is its home", () => {
    applyHooksReport(
      {
        status: "ok",
        data: {
          ...stubReport(),
          reconcile_identity_outcome: { state: { kind: "network_error" } },
        },
      } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    // The store write is NOT gated — settings UI must see the outcome
    // immediately regardless of trigger or overlay.
    expect(reconcileSet).toHaveLength(1);
    expect(toasts).toEqual([]);
  });

  it("network_error toast queues while the overlay is up too — its sibling's gate, not a special case", () => {
    setOverlayUp(true);
    applyHooksReport(
      {
        status: "ok",
        data: {
          ...stubReport(),
          reconcile_identity_outcome: { state: { kind: "network_error" } },
        },
      } as any,
      { trigger: "user_action", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    expect(reconcileSet).toHaveLength(1);
    expect(toasts).toEqual([]);

    setOverlayUp(false);
    expect(toasts).toHaveLength(1);
  });

  // Regression: one session, boot then a folder
  // switch, each producing exactly the toasts its trigger allows — proves
  // trigger isn't a resurrected "was this boot" latch (it's passed fresh by
  // each caller) and that the two calls don't interfere with each other.
  it("boot + switch in one session → exactly the expected toasts", () => {
    const networkErrorReport = {
      status: "ok",
      data: {
        ...stubReport(),
        reconcile_identity_outcome: { state: { kind: "network_error" } },
      },
    } as any;

    // Boot: background discovery, no user gesture — no toast, row still updated.
    applyHooksReport(networkErrorReport, {
      trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any,
    });
    expect(toasts).toEqual([]);
    expect(reconcileSet).toHaveLength(1);

    // User switches folders: same outcome, but now user-present — toasts.
    applyHooksReport(networkErrorReport, {
      trigger: "user_action", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any,
    });
    expect(toasts).toHaveLength(1);
    expect(reconcileSet).toHaveLength(2);
  });

  it("noop when report.status is not ok", () => {
    applyHooksReport(
      { status: "error", error: "boom" } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    expect(registered).toEqual([]);
    expect(unregistered).toEqual([]);
    expect(toasts).toEqual([]);
  });

  it("registers AnalyticsSection when pull_site_data failed (not skipped)", () => {
    applyHooksReport(
      {
        status: "ok",
        data: {
          ...stubReport(),
          pull_site_data: { kind: "failed", error: "transient server error" },
        },
      } as any,
      { trigger: "background", modal: fakeModal as any, store: fakeStore as any, toast: fakeToast as any },
    );
    expect(registered.map((r) => r.id)).toEqual(["analytics"]);
  });
});

describe("generation counter", () => {
  beforeEach(() => {
    runProjectOpenHooks.mockReset();
    __test__resetHooksCache();
  });

  it("currentHooksGeneration increments on resetHooksCache", () => {
    const before = __test__currentHooksGeneration();
    __test__resetHooksCache();
    expect(__test__currentHooksGeneration()).toBe(before + 1);
  });

  it("supports stale-detection: snapshot generation, await, compare", async () => {
    let resolveFirst!: (v: unknown) => void;
    runProjectOpenHooks.mockImplementationOnce(
      () => new Promise((r) => { resolveFirst = r; }),
    );
    runProjectOpenHooks.mockResolvedValueOnce({ status: "ok", data: stubReport() });

    // Switch #1 starts a coordinator call and snapshots its generation
    const gen1 = __test__currentHooksGeneration();
    const p1 = __test__runHooksOnce();

    // Switch #2 resets the cache (incrementing the generation) and starts again
    __test__resetHooksCache();
    const gen2 = __test__currentHooksGeneration();
    expect(gen2).toBe(gen1 + 1);
    const p2 = __test__runHooksOnce();

    // Switch #1's coordinator finally resolves; switch #2 also resolves
    resolveFirst({ status: "ok", data: stubReport() });
    await Promise.all([p1, p2]);

    // After both resolve, the generation reflects switch #2 — switch #1's
    // handler can detect staleness by comparing its snapshot to current.
    expect(__test__currentHooksGeneration()).toBe(gen2);
    expect(__test__currentHooksGeneration()).not.toBe(gen1);
  });
});
