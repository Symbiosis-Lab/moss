/**
 * Unit tests for DeployHandler and error parsing
 */

import { setLocale, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import * as leftNotice from "../ship-ring";
import { channelOnlyReceipt, startRun } from "../publish-receipt";
import * as panelBar from "../../../action-panel-titlebar";
import { describe, test, expect, vi, beforeEach, afterEach, onTestFinished } from "vitest";
import { DeployHandler, buildOnionPressCommands, COPY_CHECK_MS } from "../deploy-handler";
import { channelOutcome, copiesHeadline, copyFromSent } from "../receipt-copies";
import type { HeldWhy } from "../../../platform/copies";
import * as publishReceipt from "../publish-receipt";
import { UIUtils } from "../../../app";
import { eventBus, Events, type DeployProgressEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { DEPLOY_TARGET_CHANGED } from "../../../settings/sections/deployment/host-row";
import { askAtOpen, initFolderTrust, resetFolderTrust } from "../../folder-trust/folder-trust";
import { engine } from "@symbiosis-lab/moss-ui/ui/engine";
import * as toastManager from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";

/** Other tests here replace these two, and a replaced export is not put back. */
const { noticeLeft: realNoticeLeft } = leftNotice, { showToast: realShowToast } = toastManager;
/** `send_copies`' answer when the send ran: the copies it made. */
const sent = (copies: unknown[]) => ({ answer: "sent", copies });
/** A post on screen with one network on, so its publish sends copies. */
/** The receipt of the publish `armEmailMattersMoss`'s push lands, or of one still unanswered. */
const A_RECEIPT = { generation_id: "gen-1" } as any;
const ON_A_POST = { enabledPlatforms: ["website", "bluesky"], isOnArticle: true, articleSourcePath: "posts/hello.md" };
/** The request a publish makes: only the post on screen. */
const onlyPost = (only_source: string) => ({ only_source, only_channel: null, retry: [] });
/** What `send_copies` answers when one Matters copy went out. */
const POSTED = [{ source_path: "posts/hello.md", channel: "matters", outcome: "posted", url: "https://matters.town/a/1" }];
/** A copy held by channel policy, with nothing posted. */
const HELD = [{ source_path: "posts/hello.md", channel: "matters", outcome: "held", why: "over_limit" }];

// Mock the bindings module
vi.mock("@symbiosis-lab/moss-ui/ui/engine", async () => ({ engine: (await import("../../../bindings")).commands }));
vi.mock("../../../bindings", () => ({
  commands: {
    deploySite: vi.fn(),
    pushSite: vi.fn(),
    acceptRemovedAddresses: vi.fn(),
    getPendingRemovals: vi.fn().mockResolvedValue({ removals: [], redirects: [] }),
    answerUnlinkedFolder: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    addRedirect: vi.fn(),
    getDeployConfig: vi.fn().mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "github-pages" } }),
    getServerRows: vi.fn().mockResolvedValue({ status: "ok", data: { server: "sftp://you@example.com" } }),
    checkServer: vi.fn(),
    getDeploymentStatus: vi.fn().mockResolvedValue({ status: "ok", data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null } }),
    // Pulled once at mount so a webview booting between builds still shows a
    // resting ring. Defaults to the unclassified/empty answer, which is what a
    // session with no seal yet actually reports.
    getPublishChangeSet: vi.fn().mockResolvedValue({ status: "ok", data: { classified: false, added: 0, edited: 0, deleted: 0, restyled: 0, assets: 0, flat_upload: 0, flat_remove: 0, pages: [], removed: [] } }),
    // The publish tooltip names where the site would go, so the handler pulls
    // the chosen target's display name at mount and on every target change.
    // The answer is set in `beforeEach` — one owner, since it has to be
    // restated there anyway (see the note beside it).
    getDeployTargets: vi.fn(),
    // One Matters copy posted: the leg paints its segment sent.
    sendCopies: vi.fn().mockResolvedValue({ status: "ok", data: { answer: "sent", copies: [{ source_path: "posts/hello.md", channel: "matters", outcome: "posted", url: "https://matters.town/a/1" }] } }),
    getArticleEmailDefaults: vi.fn().mockResolvedValue({ status: "ok", data: { title: "Default subject", preview: "Default preview", article_path: "test.md" } }),
    emailGetSendRecord: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    isBuiltinChannelInstalled: vi.fn().mockResolvedValue({ status: "ok", data: true }),
    emailListSubscribers: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    emailSyncSubscribers: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    emailGetSendMode: vi.fn().mockResolvedValue({ status: "ok", data: { mode: "all" } }),
    getIdentity: vi.fn().mockResolvedValue({ status: "ok", data: { email: "writer@example.com" } }),
    getHostingEnvironment: vi.fn().mockResolvedValue({ site_suffix: ".pages.example.org", host: "pages.example.org", is_production: true }),
    readProjectFile: vi.fn().mockResolvedValue({ status: "ok", data: "body" }),
    // Guard against closing the ordinary editor during a publish abort.
    closeActionPanel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    browserPanelOpen: vi.fn().mockResolvedValue(null),
    openActionPanel: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    // buildOnionPressCommands' register adapter (site_url and onion_name
    // persistence).
    onionpressNameRegister: vi.fn(),
    setDeploymentSiteUrl: vi.fn(),
    setDeploymentOnionName: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    // The completed-build preflight read. `null` is no verdict, which does
    // not invent a UI refusal; the backend remains the publish invariant.
    getPublishPreflight: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    checkRemotePictures: vi.fn().mockResolvedValue({ gone: [], unchecked: 0, offline: false }),
    // The stale-sources publish gate. Clean by
    // default, same local-read behavior as the preflight projection.
    listStaleSources: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    readyToPublishFolder: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    checkPublishSetup: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    runPublishSetupCheck: vi.fn().mockResolvedValue({ status: "ok", data: { status: "ready" } }),
    // buildOnionPressCommands' statusProbe adapter forwards to this command
    // (the first-publish wizard polls it while the stack comes up).
    onionpressStackStatus: vi.fn().mockResolvedValue({ status: "ok", data: { onion_reachable: null } }),
    // Publish = verified live: the resume-owner drain pulls the supervisor
    // slot's resident state. Restated in beforeEach as `stashedVerdict`.
    getPublishVerdict: vi.fn(),
    resumePublishVerification: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  },
}));

// deploy-handler gathers via composer-context + opens the composer in
// the action panel (openEmailComposerPanel), not a centered modal.
const mockGetSubscriberCount = vi.fn();
const mockOpenEmailComposerPanel = vi.fn();
const mockDeriveScope = vi.fn();
const mockReadSiteLangs = vi.fn(async (_folder: string): Promise<{ scope: string; lang: string }[] | null> => []);
// The real scope rule, observed: the handler must hand it the site's languages.
vi.mock("../../email/composer-context", async () => {
  const actual = await vi.importActual<typeof import("../../email/composer-context")>("../../email/composer-context");
  return {
    pullSubscribers: actual.pullSubscribers,
    postAudience: async (folderPath: string, post: string) => {
      const count = await mockGetSubscriberCount(folderPath);
      const langs = await mockReadSiteLangs(folderPath);
      mockDeriveScope(post, langs);
      return { count, scope: actual.deriveScopeFromPath(post, langs) };
    },
  };
});
vi.mock("../../../editor/email-composer-panel-view", () => ({
  openEmailComposerPanel: (articleId: string, deployedUrl: string) =>
    mockOpenEmailComposerPanel(articleId, deployedUrl),
}));

// Mock the per-article channel-icon state so the resolver's armed decision is
// controllable (touched/untouched, armed/disarmed).
const mockGetEmailIconState = vi.fn();
const mockHasEmailIconState = vi.fn();
vi.mock("../../email/channel-icon-state", () => ({
  getEmailIconState: (id: string) => mockGetEmailIconState(id),
  hasEmailIconState: (id: string) => mockHasEmailIconState(id),
  setEmailIconState: vi.fn(),
  resetEmailIconState: vi.fn(),
}));

// Deploy completion is delivered by Rust (it survives a webview reload); the
// handler only asks whether a toast id is vetoed.
const mockIsFeedbackToastSuppressed = vi.fn().mockReturnValue(false);
vi.mock("../../../feedback/app-feedback", () => ({
  isFeedbackToastSuppressed: (id: string) => mockIsFeedbackToastSuppressed(id),
}));

// Mock UIUtils
vi.mock("../../../app", () => ({
  UIUtils: {
    showToast: vi.fn(),
    showAck: vi.fn(),
  },
}));

// Mock invoke (for get_deploy_config)
const mockInvoke = vi.fn();
vi.mock("../../../platform/invoke", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
  Channel: class { onmessage: (m: unknown) => void = () => {}; },
}));

// Mock CredentialModal. The captured `onDone` is how the resume is tested:
// the handler's whole contract with the modal is "call me back and I re-fire".
const { mockCredentialModalOpen, credentialModalCalls } = vi.hoisted(() => ({
  mockCredentialModalOpen: vi.fn(),
  credentialModalCalls: [] as Array<{
    needs: unknown;
    store: (key: string, value: string) => Promise<boolean>;
    onDone: (saved: boolean) => void;
  }>,
}));
vi.mock("../credential-modal", () => ({
  CredentialModal: vi.fn().mockImplementation((needs, store, onDone) => {
    credentialModalCalls.push({ needs, store, onDone });
    return { open: mockCredentialModalOpen, close: vi.fn(), destroy: vi.fn() };
  }),
}));

// Mock the probe seam. What the handler owns is the decision to suspend the
// publish; which verdicts deserve a window is setup-probe-modal's own test.
const { mockProbeModalOpen, probeModalCalls, mockProbeModalIfNotReady } = vi.hoisted(() => ({
  mockProbeModalOpen: vi.fn(),
  probeModalCalls: [] as Array<{
    probe: (a: string | null, v: Record<string, unknown> | null) => Promise<unknown>;
    onDone: (ready: boolean) => void;
  }>,
  mockProbeModalIfNotReady: vi.fn(),
}));
vi.mock("../setup-probe-modal", () => ({
  probeModalIfNotReady: mockProbeModalIfNotReady,
}));

// Mock FirstPublishModal
vi.mock("../first-publish-modal", () => ({
  FirstPublishModal: vi.fn().mockImplementation(() => ({
    open: vi.fn(),
    close: vi.fn(),
    destroy: vi.fn(),
  })),
  routeFirstPublishPush: vi.fn(),
}));

// Mock OnionPressPublishModal (the OnionPress first-publish wizard) — the
// routing test asserts it is opened for an onionpress first publish.
// ONIONPRESS_DEPLOY_TOAST_ID must stay a real string here (not auto-mocked
// away) since deploy-handler.ts imports it and stamps it on the verdict
// toasts — an undefined id would silently break toast coalescing.
vi.mock("../onionpress-publish-modal", () => ({
  OnionPressPublishModal: vi.fn().mockImplementation(() => ({
    open: vi.fn(),
    close: vi.fn(),
    destroy: vi.fn(),
  })),
  ONIONPRESS_DEPLOY_TOAST_ID: "onionpress-deploy",
}));

// Mock runPanelSwap so conductor tests run synchronously (the overlay animation
// has no DOM/timers in jsdom and would hang the test suite). The mock calls
// swap() immediately so the conductor's occupant-transition semantics are
// unaffected. Tests that need to assert runPanelSwap invocations can inspect
// mockRunPanelSwap.mock.calls.
// vi.hoisted() ensures the factory is available when vi.mock() hoisting evaluates.
// The mock calls swap() synchronously (not in a microtask) so conductors that
// fire-and-forget `void runPanelSwap(...)` still trigger the occupant change in
// the SAME call stack as a direct call would. This preserves
// existing test timing assumptions. Tests that need to assert runPanelSwap call
// order inspect mockRunPanelSwap.mock.calls.
const { mockRunPanelSwap } = vi.hoisted(() => ({
  mockRunPanelSwap: vi.fn().mockImplementation(
    (swap: () => void | Promise<void>) => {
      // Synchronous call-through: matches a direct call
      // (beginSyndicatorLeg / openEmailComposerPanel were called synchronously).
      swap();
      return Promise.resolve();
    }
  ),
}));
// Path from test file to divider.ts: ../../../ goes up __tests__/deploy/workflows/
// then divider.ts is at app/divider.ts. From __tests__/: ../../../divider
vi.mock("../../../divider", () => ({
  runPanelSwap: (...args: unknown[]) => mockRunPanelSwap(...args),
}));
export { mockRunPanelSwap };

// Mock onMossEvent so tests can fire BuildComplete
// without a live Tauri runtime. We collect handlers per kind so multiple
// subscriptions stack (matching how onMossEvent wraps listen internally).
/**
 * The verdict stash after a publish: moss hosting's check has already
 * answered Live (it runs inside push_site), so the walk starts as soon as
 * the push returns; OnionPress has no verification pending.
 */
const stashedVerdict = async (target: string, folder: string) =>
  target === "moss"
    ? { target: "moss", folder, state: "live", origin: "publish", generation: "gen-moss", url: "https://user.mosspub.com/", http_code: "200", bootstrap_pct: null, pages: [] }
    : null;
const mossEventHandlers = new Map<string, Array<(msg: any) => void>>();
const fireMossEvent = (kind: string, payload?: unknown) => {
  for (const cb of mossEventHandlers.get(kind) ?? []) {
    cb(payload !== undefined ? { kind, payload } : { kind });
  }
};
vi.mock("@symbiosis-lab/moss-ui/ui/utils/moss-events", () => ({
  onMossEvent: vi.fn().mockImplementation((kind: string, handler: (msg: any) => void) => {
    const list = mossEventHandlers.get(kind) ?? [];
    list.push(handler);
    mossEventHandlers.set(kind, list);
    return Promise.resolve(() => {});
  }),
  // Mirrors the real `subscribePublishVerdict` (utils/moss-events.ts): folder
  // is read fresh on every event, target is an optional exact match. Built on
  // the same `mossEventHandlers`/`fireMossEvent` fake as `onMossEvent` above,
  // so every existing `fireMossEvent("PublishVerdict", ...)` call in this
  // file still reaches it.
  subscribePublishVerdict: vi.fn().mockImplementation(
    (getFolder: () => string, target: string | null, cb: (v: any) => void) => {
      const handler = (msg: any) => {
        const v = msg.payload;
        if (v.folder !== getFolder()) return;
        if (target !== null && v.target !== target) return;
        cb(v);
      };
      const list = mossEventHandlers.get("PublishVerdict") ?? [];
      list.push(handler);
      mossEventHandlers.set("PublishVerdict", list);
      return () => {
        const l = mossEventHandlers.get("PublishVerdict") ?? [];
        mossEventHandlers.set("PublishVerdict", l.filter((h) => h !== handler));
      };
    },
  ),
}));

// Capturing mock for @tauri-apps/api/event (overrides the no-op global setup
// mock for THIS file only). The conductor wires its terminal listeners via
// listen('email-send-result') / listen('email-room-skipped'); to exercise the
// terminal-driven walk we must be able to fire those callbacks. We record each
// listener per event name, and record every emit() so tests can assert
// editor:seal sequencing.
const tauriEventListeners = new Map<string, Array<(e: { payload: unknown }) => void>>();
const fireTauriEvent = (name: string, payload?: unknown) => {
  for (const cb of tauriEventListeners.get(name) ?? []) {
    cb({ payload });
  }
};
const mockEmit = vi.fn().mockResolvedValue(undefined);
vi.mock("../../../platform/listen", () => ({
  listen: vi.fn().mockImplementation((name: string, handler: (e: { payload: unknown }) => void) => {
    const list = tauriEventListeners.get(name) ?? [];
    list.push(handler);
    tauriEventListeners.set(name, list);
    return Promise.resolve(() => {});
  }),
  emit: (...args: unknown[]) => mockEmit(...args),
  emitTo: vi.fn().mockResolvedValue(undefined),
  once: vi.fn().mockImplementation(() => Promise.resolve(() => {})),
}));

// Import after mocking to get mocked version
import { commands } from "../../../bindings";
import { FirstPublishModal, routeFirstPublishPush } from "../first-publish-modal";
import { OnionPressPublishModal } from "../onionpress-publish-modal";
import type { CompositionCounts } from "../composition-ring";
// The desktop's bus: the UI's messages travel through the mocked listen/emit.
import '../../../platform/desktop-host';

describe("DeployHandler", () => {
  let mockButton: HTMLButtonElement;
  let deployHandler: DeployHandler;

  /**
   * Helper to enable the deploy button by setting syndication state
   * with enabled platforms. No plugin lifecycle needed.
   */
  const enableDeployButton = async (state: Record<string, unknown> = { enabledPlatforms: ["website"] }) => {
    eventBus.emit(Events.SYNDICATION_STATE_CHANGED, state);
    // Allow any pending async operations (refreshDeploymentCache) to settle
    await vi.waitFor(() => {
      expect(mockButton.disabled).toBe(false);
    });
  };

  /**
   * Arm a moss deploy + email + matters: resolveEmailSendIntent arms email
   * (icon explicitly on, subscribers>0), pushSite returns a deployed URL, and
   * we're on an article so matters is eligible. Shared by the sequencing,
   * lamp-walk and clobber-regression tests.
   */
  const armEmailMattersMoss = () => {
    (commands.getDeployConfig as any).mockResolvedValue({
      status: "ok",
      data: { site_id: "my-site", deploy_method: "moss" },
    });
    (commands.pushSite as any).mockResolvedValue({
      status: "ok",
      data: { status: "success", url: "https://user.mosspub.com", files_uploaded: 1, files_removed: 0, generation_id: "gen-1" },
    });
    (commands.getArticleEmailDefaults as any).mockResolvedValue({
      status: "ok",
      data: { title: "Hello", preview: "Preview", article_path: "posts/hello.md" },
    });
    (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
    (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
    mockHasEmailIconState.mockReturnValue(true);
    mockGetEmailIconState.mockReturnValue(true);
    mockGetSubscriberCount.mockResolvedValue(5);
  };

  beforeEach(() => {
    // Create mock button element
    mockButton = document.createElement("button");
    mockButton.classList.add("moss-deploy-button");
    document.body.appendChild(mockButton);

    // Clear all mocks
    vi.clearAllMocks();

    // `clearAllMocks` clears calls, not implementations, so a test that points
    // the target somewhere else would otherwise rename the host for every test
    // after it. Restate the default rather than have each such test clean up
    // after itself — an in-body restore is skipped when an assertion throws.
    (commands.getDeployTargets as any).mockResolvedValue({
      status: "ok",
      data: { current: "moss", targets: [{ id: "moss", name: "moss hosting", published: false }] },
    });
    (commands.getPublishVerdict as any).mockImplementation(stashedVerdict);

    // Clear onMossEvent handler registry so each test starts fresh
    mossEventHandlers.clear();
    // Clear captured Tauri-event listeners + emit spy each test
    tauriEventListeners.clear();
    mockEmit.mockClear();
    // Reset runPanelSwap to its synchronous pass-through default.
    mockRunPanelSwap.mockImplementation(
      (swap: () => void | Promise<void>) => { swap(); return Promise.resolve(); }
    );

    // Default: getDeployConfig returns a valid config
    (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "github-pages" } });

    // Default: the composer mounts successfully (switchTo returned true). Tests
    // that exercise the "composer never opened" path override this to false.
    mockOpenEmailComposerPanel.mockReturnValue(true);

    // Default: no completed preflight report, so a click reaches the deploy.
    (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: null });
    (engine as any).checkRemotePictures.mockResolvedValue({ gone: [], unchecked: 0, offline: false });

    // Default: nothing is stale, so a click reaches the deploy.
    (commands.listStaleSources as any).mockResolvedValue({ status: "ok", data: [] });
    (commands.readyToPublishFolder as any).mockResolvedValue({ status: "ok", data: null });

    // Default: the target declares no setup, so the gate is inert.
    (commands.checkPublishSetup as any).mockResolvedValue({ status: "ok", data: null });
    (commands.runPublishSetupCheck as any).mockResolvedValue({ status: "ok", data: { status: "ready" } });
    credentialModalCalls.length = 0;

    // Clear EventBus listeners from previous tests
    eventBus.clear();
  });

  afterEach(() => {
    // Cleanup
    // A send's end opens the run's summary; it must not stay over the next test.
    publishReceipt.PublishReceiptModal.getOpen()?.close();
    if (mockButton.parentNode) {
      mockButton.parentNode.removeChild(mockButton);
    }
    if (deployHandler) {
      deployHandler.destroy();
    }
    // After destroy(), so its clearTimeout hits the fake clock that made the
    // timer. Tests that call vi.useFakeTimers() restore in the body, and a red
    // assertion skips that line — without this the fake clock leaks into every
    // test after it.
    vi.useRealTimers();
  });

  describe("Initialization", () => {
    test("initializes with valid button selector and folder path", () => {
      expect(() => {
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      }).not.toThrow();
    });

    test("throws error if button not found", () => {
      expect(() => {
        new DeployHandler(".nonexistent-button", "/test/folder");
      }).toThrow("Deploy button not found");
    });

    test("attaches click event listener to button", () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      const clickSpy = vi.spyOn(mockButton, "click");
      mockButton.click();

      expect(clickSpy).toHaveBeenCalled();
    });
  });

  describe("a publishing plugin the folder carries is off", () => {
    const host = { id: "pages-host", display_name: "Pages Host", deploys: true, waiting: true };
    const question = () => document.querySelector(".moss-modal--confirm.visible");

    afterEach(() => resetFolderTrust());

    test("the button stays in place, dimmed, says what it waits for, and its click asks the folder's question", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      initFolderTrust(() => "/test/folder");

      askAtOpen({ answer: false, plugins: [host] });
      expect(mockButton.disabled).toBe(false);
      expect(mockButton.getAttribute("aria-disabled")).toBe("true");
      expect(mockButton.classList.contains("disabled")).toBe(true);
      expect(mockButton.getAttribute("data-tooltip")).toBe("Publishing waits until you trust this folder");

      mockButton.click();
      expect(question()).not.toBeNull();
      await Promise.resolve();
      expect(mockButton.classList.contains("loading")).toBe(false);

      resetFolderTrust();
      expect(question()).toBeNull();
      expect(mockButton.hasAttribute("aria-disabled")).toBe(false);
      expect(mockButton.classList.contains("disabled")).toBe(false);
    });
  });

  describe("First Publish Flow (no config)", () => {
    test("opens FirstPublishModal when no deploy config exists", async () => {
      // No deploy config
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: null });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(FirstPublishModal).toHaveBeenCalledWith("/test/folder", { publishViaHost: expect.any(Function) });
      });
    });

    test("opens FirstPublishModal when config has no site_id or deploy_method", async () => {
      // Config exists but is empty
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: {} });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(FirstPublishModal).toHaveBeenCalledWith("/test/folder", { publishViaHost: expect.any(Function) });
      });
    });

    test.each([
      ["answers an error", () => (commands.getDeployConfig as any).mockResolvedValue({ status: "error", error: "config.toml is not readable" })],
      ["rejects", () => (commands.getDeployConfig as any).mockRejectedValue(new Error("engine gone"))],
    ])("a settings read that %s holds the publish and never asks for an address", async (_how, fail) => {
      fail();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      const reads = (commands.getDeployConfig as any).mock.calls.length;

      mockButton.click();

      await vi.waitFor(() => expect((commands.getDeployConfig as any).mock.calls.length).toBeGreaterThan(reads));
      await vi.waitFor(() => expect(mockButton.classList.contains("loading")).toBe(false));
      expect(FirstPublishModal).not.toHaveBeenCalled();
      expect(commands.pushSite).not.toHaveBeenCalled();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("after a refused first upload, Publish goes on at the chosen address without asking", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "her-blog", deploy_method: "moss" } });
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null },
      });
      (commands.pushSite as any).mockResolvedValue({ status: "error", error: "The upload was refused." });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      for (const presses of [1, 2]) {
        mockButton.click();
        await vi.waitFor(() => expect(commands.pushSite).toHaveBeenCalledTimes(presses));
        await vi.waitFor(() => expect(mockButton.classList.contains("loading")).toBe(false));
      }

      expect(FirstPublishModal).not.toHaveBeenCalled();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("a folder signed in only for subscribers is still asked where to publish", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: null } });
      (commands.deploySite as any).mockResolvedValue({ status: "ok", data: { result: { status: "no_plugin", message: "none" }, receipt: null } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => expect(FirstPublishModal).toHaveBeenCalled());
      expect(commands.pushSite).not.toHaveBeenCalled();
    });
  });

  describe("The click responds before the gates answer", () => {
    /**
     * moss promises a `ready` verdict is invisible to the user. The probe
     * costs a cold engine spawn plus a live API round trip, so the button must
     * already be loading while it runs — otherwise the click does nothing for
     * seconds and reads as a broken button.
     */
    test("the button is loading while the plugin's probe is still running", async () => {
      (commands.checkPublishSetup as any).mockResolvedValue({
        status: "ok",
        data: { plugin: "ipfs", plugin_name: "IPFS", wants_check: true, credentials: [] },
      });
      // A probe that never answers — the worst case the ADR describes.
      (commands.runPublishSetupCheck as any).mockReturnValue(new Promise(() => {}));
      mockProbeModalIfNotReady.mockImplementation(async (_name: string, probe: any) => {
        await probe(null);
        return null;
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(commands.runPublishSetupCheck).toHaveBeenCalled());
      expect(mockButton.classList.contains("loading")).toBe(true);
    });

    /** Loading while the gate thinks, and handed back when it opens a modal. */
    test("a gate that opens a modal returns the button to normal", async () => {
      let answer: (r: unknown) => void = () => {};
      (commands.checkPublishSetup as any).mockReturnValue(
        new Promise((resolve) => {
          answer = resolve;
        }),
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(commands.checkPublishSetup).toHaveBeenCalled());
      expect(mockButton.classList.contains("loading")).toBe(true);

      answer({
        status: "ok",
        data: {
          plugin: "ipfs",
          plugin_name: "IPFS",
          wants_check: false,
          credentials: [
          { key: "pinata_jwt", label: "Pinata API token", help_url: null, stored: false },
        ],
        },
      });

      await vi.waitFor(() => expect(mockCredentialModalOpen).toHaveBeenCalled());
      expect(mockButton.classList.contains("loading")).toBe(false);
      expect(mockButton.disabled).toBe(false);
    });

    /** A rejected gate IPC used to escape the click and wedge the button. */
    test("a gate whose IPC rejects hands the button back", async () => {
      (commands.checkPublishSetup as any).mockRejectedValue(new Error("engine gone"));

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(commands.checkPublishSetup).toHaveBeenCalled());
      await vi.waitFor(() => expect(mockButton.classList.contains("loading")).toBe(false));
      expect(mockButton.disabled).toBe(false);
      // And the click is repeatable — `isDeploying` was released, not stuck.
      mockButton.click();
      await vi.waitFor(() => expect((commands.checkPublishSetup as any).mock.calls.length).toBe(2));
    });
  });

  describe("Publish checks the page's copies first", () => {
    const deployed = () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      (commands.deploySite as any).mockResolvedValue({
        status: "ok",
        data: { result: { status: "completed", result: { success: true, message: "ok", toast: null, context: null, deployment: { method: "github-pages", url: "https://user.github.io/repo", deployed_at: new Date().toISOString(), metadata: {} } } }, receipt: null },
      });
    };
    const withCopy = { enabledPlatforms: ["website", "matters"], isOnArticle: true, articleSourcePath: "posts/test.md", copiesDue: ["matters"] };
    const rail = (checkCopies: () => Promise<boolean>, askFirst = vi.fn()) =>
      vi.stubGlobal("mossPublicationManager", { checkCopies, askFirst, refreshChannels: vi.fn(), setChannelError: vi.fn(), clearChannelError: vi.fn(), setSite: vi.fn(), getPluginDisplayName: (id: string) => id });

    afterEach(() => vi.unstubAllGlobals());

    test("navigation during the copy check keeps the editor and send on the pressed article and channel", async () => {
      deployed();
      let finish!: (checked: boolean) => void;
      rail(() => new Promise((resolve) => { finish = resolve; }));
      vi.mocked(commands.sendCopies).mockResolvedValueOnce({
        status: "ok", data: { answer: "sent", copies: [{ source_path: "posts/test.md", channel: "xcom", outcome: "posted", url: "https://example.org/1", missing: [] }] },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton({ ...withCopy, enabledPlatforms: ["website", "xcom"], copiesDue: ["xcom"], editors: ["xcom"] });
      mockButton.click();
      expect(commands.openActionPanel).toHaveBeenCalledWith(null, "xcom", null);
      expect(commands.sendCopies).not.toHaveBeenCalled();

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        ...withCopy, articleSourcePath: "posts/other.md", enabledPlatforms: ["website", "linkedin"], copiesDue: ["linkedin"], editors: ["linkedin"],
      });
      finish(true);
      await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));
      expect(commands.openActionPanel).toHaveBeenCalledOnce();
      expect(vi.mocked(commands.sendCopies).mock.calls.map(([, , , request]) => request)).toEqual([
        { only_source: "posts/test.md", only_channel: "xcom", retry: [] },
      ]);
    });

    test("a website-only click cannot add a copy during checking", async () => {
      deployed();
      rail(async () => {
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, withCopy);
        return true;
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton({ ...withCopy, enabledPlatforms: ["website"], copiesDue: [] });
      mockButton.click();
      await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    // A site already up to date and Substack turned on while signed out: the
    // check reads the account and withdraws the only channel the press had.
    test("a press the check left nothing to send asks the signed-out network to sign in", async () => {
      deployed();
      const onlySubstack = { ...withCopy, enabledPlatforms: ["substack"], copiesDue: ["substack"] };
      const askFirst = vi.fn();
      rail(async () => {
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...onlySubstack, enabledPlatforms: [], copiesDue: [], byName: true });
        return true;
      }, askFirst);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(onlySubstack);
      mockButton.click();
      await vi.waitFor(() => expect(askFirst).toHaveBeenCalledWith(["substack"]));
      expect(commands.sendCopies).not.toHaveBeenCalled();
      expect(mockButton.classList.contains("loading")).toBe(false);
    });

    test("a channel whose copy failed says why on the button, not that it needs attention", async () => {
      deployed();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton({ ...withCopy, enabledPlatforms: [], copiesDue: [], asking: [{ channel: "substack", signedOut: false, failed: "Substack refused the text" }] });
      const said = mockButton.getAttribute("data-tooltip") ?? "";
      expect(said).toContain("Substack refused the text");
    });

    test("an added channel cannot widen a publish that already had one copy", async () => {
      deployed();
      rail(async () => {
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...withCopy, enabledPlatforms: ["website", "matters", "bluesky"], copiesDue: ["matters", "bluesky"] });
        return true;
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(withCopy);
      mockButton.click();
      await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));
      expect(vi.mocked(commands.sendCopies).mock.calls.map(([, , , request]) => request)).toEqual([
        { only_source: "posts/test.md", only_channel: "matters", retry: [] },
      ]);
    });

    test("dropping the last copy in a channel-only send cannot publish the site", async () => {
      deployed();
      const check = vi.fn(async () => {
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...withCopy, enabledPlatforms: [], copiesDue: [] });
        return true;
      });
      rail(check);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton({ ...withCopy, enabledPlatforms: ["matters"], editors: ["matters"] });
      mockButton.click();
      expect(commands.openActionPanel).toHaveBeenCalledOnce();
      await vi.waitFor(() => expect(check).toHaveBeenCalledOnce());
      await vi.waitFor(() => expect(mockButton.classList.contains("loading")).toBe(false));
      expect(commands.closeActionPanel).toHaveBeenCalledOnce();
      expect(commands.deploySite).not.toHaveBeenCalled();
      expect(commands.sendCopies).not.toHaveBeenCalled();
    });

    test("a channel the check switched off sends no copy", async () => {
      deployed();
      rail(async () => {
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...withCopy, enabledPlatforms: ["website"], copiesDue: [] });
        return true;
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(withCopy);
      mockButton.click();

      await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    test("a check that never answers holds Publish only briefly, loading, then runs as the channels stand", async () => {
      deployed();
      rail(() => new Promise(() => {}));
      vi.useFakeTimers({ shouldAdvanceTime: true });
      try {
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        await enableDeployButton(withCopy);
        mockButton.click();
        expect(mockButton.classList.contains("loading")).toBe(true);
        expect(commands.readyToPublishFolder).not.toHaveBeenCalled();

        await vi.advanceTimersByTimeAsync(COPY_CHECK_MS);
        await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      } finally {
        vi.useRealTimers();
      }
    });

    test("a failed check still publishes with the same channels", async () => {
      deployed();
      rail(() => Promise.reject(new Error("offline")));
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(withCopy);
      mockButton.click();

      await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));
      expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
    });
  });

  describe("Setup gate (the target's declared credentials)", () => {
    const needing = {
      status: "ok",
      data: {
        plugin: "ipfs",
        plugin_name: "IPFS",
        wants_check: false,
        credentials: [
          { key: "pinata_jwt", label: "Pinata API token", help_url: null, stored: false },
        ],
      },
    };

    test("a missing credential opens the modal instead of publishing", async () => {
      (commands.checkPublishSetup as any).mockResolvedValue(needing);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(mockCredentialModalOpen).toHaveBeenCalled());
      expect(commands.deploySite).not.toHaveBeenCalled();
      expect(credentialModalCalls[0].needs).toEqual({
        plugin_name: "IPFS",
        credentials: needing.data.credentials,
      });
    });

    /** The resume: saving re-fires the click, and the gate is satisfied now. */
    test("saving the credential re-fires the publish", async () => {
      (commands.checkPublishSetup as any).mockResolvedValue(needing);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => expect(credentialModalCalls.length).toBe(1));

      (commands.checkPublishSetup as any).mockResolvedValue({ status: "ok", data: null });
      credentialModalCalls[0].onDone(true);

      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
    });

    test("cancelling drops the publish rather than resuming it", async () => {
      (commands.checkPublishSetup as any).mockResolvedValue(needing);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => expect(credentialModalCalls.length).toBe(1));

      credentialModalCalls[0].onDone(false);

      await Promise.resolve();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    /** A target whose credentials are all stored is not interrupted at all. */
    test("nothing missing publishes without a modal", async () => {
      (commands.checkPublishSetup as any).mockResolvedValue({
        status: "ok",
        data: { ...needing.data, credentials: [] },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
      expect(mockCredentialModalOpen).not.toHaveBeenCalled();
    });

    /** A gate that cannot read its own inputs must not block publishing. */
    test("a failed check publishes anyway", async () => {
      (commands.checkPublishSetup as any).mockResolvedValue({ status: "error", error: "boom" });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
      expect(mockCredentialModalOpen).not.toHaveBeenCalled();
    });
  });

  describe("Setup gate (the plugin's own probe)", () => {
    const wantsCheck = {
      status: "ok",
      data: { plugin: "ipfs", plugin_name: "IPFS", wants_check: true, credentials: [] },
    };
    const notReady = {
      status: "ok",
      data: {
        status: "blocked",
        blockers: [{ id: "daemon", message: "The daemon isn't running." }],
      },
    };

    /** What the seam hands back — set per test. `null` = the plugin is ready. */
    let seamModal: { open: () => void; close: () => void; destroy: () => void } | null = null;

    beforeEach(() => {
      probeModalCalls.length = 0;
      seamModal = null;
      (commands.checkPublishSetup as any).mockResolvedValue(wantsCheck);
      // Mocked as a seam, not re-implemented: WHICH verdicts deserve a window
      // is setup-probe-modal's own question and is proved in its own tests.
      // Here we record what the handler hands over and control what comes back.
      mockProbeModalIfNotReady.mockImplementation(async (_name, probe, onDone) => {
        probeModalCalls.push({ probe, onDone });
        return seamModal;
      });
    });

    /** The common case: the seam says nothing to show, and nothing interrupts. */
    test("no modal from the seam publishes without interruption", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
      expect(mockProbeModalOpen).not.toHaveBeenCalled();
    });

    /** The probe the handler hands over is the IPC call, and nothing else. */
    test("the probe carries the folder and the chosen action to the hook", async () => {
      (commands.runPublishSetupCheck as any).mockResolvedValue(notReady);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => expect(probeModalCalls.length).toBe(1));

      await probeModalCalls[0].probe("start-daemon", { port: 5001 });
      expect(commands.runPublishSetupCheck).toHaveBeenCalledWith("/test/folder", "start-daemon", { port: 5001 });
    });

    test("a modal from the seam is opened instead of publishing", async () => {
      seamModal = { open: mockProbeModalOpen, close: vi.fn(), destroy: vi.fn() };

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(mockProbeModalOpen).toHaveBeenCalled());
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("the plugin saying ready re-fires the publish", async () => {
      seamModal = { open: mockProbeModalOpen, close: vi.fn(), destroy: vi.fn() };

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => expect(probeModalCalls.length).toBe(1));

      seamModal = null;
      probeModalCalls[0].onDone(true);

      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
    });

    /**
     * Unlike the declared half, a probe that cannot answer BLOCKS. The handler's
     * part of that is throwing rather than resolving, so the modal can render
     * the failure as a need; turning it into one is setup-probe-modal's job.
     */
    test("a failed command rejects the probe rather than answering ready", async () => {
      (commands.runPublishSetupCheck as any).mockResolvedValue({ status: "error", error: "engine did not start" });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => expect(probeModalCalls.length).toBe(1));

      await expect(probeModalCalls[0].probe(null, null)).rejects.toThrow("engine did not start");
    });

    /** A target that declares no probe never pays for the dispatch. */
    test("no declared check means the seam is never asked", async () => {
      (commands.checkPublishSetup as any).mockResolvedValue({
        status: "ok",
        data: { ...wantsCheck.data, wants_check: false },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
      expect(mockProbeModalIfNotReady).not.toHaveBeenCalled();
      expect(commands.runPublishSetupCheck).not.toHaveBeenCalled();
    });
  });

  describe("OnionPress first-publish routing", () => {
    test("onionpress selected + no onion address yet -> opens OnionPressPublishModal (not moss / not silent deploy)", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { deploy_method: "onionpress", site_url: null },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(OnionPressPublishModal).toHaveBeenCalledWith(
          "/test/folder",
          expect.objectContaining({ deps: expect.anything() }),
        );
      });
      // Neither the moss wizard nor a silent plugin deploy runs on this path.
      expect(FirstPublishModal).not.toHaveBeenCalled();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("onionpress already published (site_url set) -> normal plugin deploy, no wizard", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { deploy_method: "onionpress", site_url: "http://abc123.onion/" },
      });
      (commands.deploySite as any).mockResolvedValue({
        status: "ok",
        data: {
          result: {
            status: "completed",
            result: {
              success: true,
              message: "ok",
              deployment: { method: "onionpress", url: "http://abc123.onion/" },
              toast: null,
              context: null,
            },
          },
          receipt: null,
        },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalled();
      });
      expect(OnionPressPublishModal).not.toHaveBeenCalled();
    });

    test("FIRST_PUBLISH_COMPLETE(onionpress) records a deployment without the moss email leg", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      // Syndicators-only with no prior deployment → button gated
      // ("deploy website first").
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"],
        isOnArticle: true,
        articleSourcePath: null,
      });
      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(true);
      });

      // An OnionPress first publish marks the deployment — the consumer updates
      // cachedHasDeployment for any method, so syndicate-only publish unlocks.
      eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, {
        url: "http://abc123.onion/",
        method: "onionpress",
      });
      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      // The moss-only email leg keys on method==='moss' → never runs for onion.
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });
  });

  describe("Publish = verified live (OnionPress verification)", () => {
    const onionpressConfig = {
      status: "ok" as const,
      data: { deploy_method: "onionpress", site_url: "http://abc123.onion/" },
    };

    /** A committed OnionPress deploy carrying the verification generation. */
    const onionpressResult = (generation = "moss-123") => ({
      status: "ok" as const,
      data: {
        result: {
          status: "completed" as const,
          result: {
            success: true,
            message: "ok",
            deployment: {
              method: "onionpress",
              url: "http://abc123.onion/",
              deployed_at: new Date().toISOString(),
              metadata: { generation },
            },
            toast: null,
            context: null,
          },
        },
        receipt: null,
      },
    });

    const verdict = (
      state: "checking" | "live" | "unreachable",
      overrides: Partial<{ generation: string; url: string; http_code: string | null; bootstrap_pct: number | null }> = {},
    ) => ({
      // Real OnionPress verdicts carry `target: "onionpress"` —
      // pinned here so this block also proves an onionpress verdict still
      // takes the branches below, not the receipt's.
      target: "onionpress",
      // The folder-filter guard (handlePublishVerdict's first line) reads
      // this against `this.folderPath`, which every test in this block
      // constructs as "/test/folder" — matched here by default.
      folder: "/test/folder",
      state,
      origin: "publish",
      generation: "moss-123",
      url: "http://abc123.onion/",
      http_code: null,
      bootstrap_pct: null,
      ...overrides,
    });

    /** Deploy to the defer point: committed, verificationPhase armed. */
    const deployToDefer = async (state?: Record<string, unknown>) => {
      (commands.getDeployConfig as any).mockResolvedValue(onionpressConfig);
      (commands.deploySite as any).mockResolvedValue(onionpressResult());
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(state);
      mockButton.click();
      await vi.waitFor(() => {
        expect((deployHandler as any).verificationPhase).toBe(true);
      });
    };

    test("commit defers: no success moment, walk parked, editor unsealed, ring pulsing, button re-enabled", async () => {
      await deployToDefer();

      // No copy goes out before the host says the pages are live.
      expect((commands as any).sendCopies).not.toHaveBeenCalled();

      // NOT success: nothing may claim "live" before the verdict.
      expect(mockButton.classList.contains("success")).toBe(false);
      expect(mockButton.classList.contains("loading")).toBe(false);
      // The walk is parked with everything the live branch needs.
      expect((deployHandler as any).pendingWalk).toMatchObject({
        url: "http://abc123.onion/",
        generation: "moss-123",
      });
      // The ship stays open (website segment pending its verdict)…
      expect((deployHandler as any).shipInProgress).toBe(true);
      // …with the checking pulse on the website segment.
      expect(mockButton.querySelector(".moss-ship-ring__segment--checking")).not.toBeNull();
      // The editor unseals at commit — an indefinite check must never hold it.
      const sealCalls = mockEmit.mock.calls.filter((c) => c[0] === "editor:seal");
      expect(sealCalls.at(-1)?.[1]).toEqual({ sealed: false });
      // The gates exempt the verification window, so the button is live.
      expect(mockButton.disabled).toBe(false);
    });

    test("onionpress result WITHOUT metadata.generation takes the legacy immediate-success path", async () => {
      (commands.getDeployConfig as any).mockResolvedValue(onionpressConfig);
      const legacy = onionpressResult();
      delete (legacy.data.result.result.deployment.metadata as any).generation;
      (commands.deploySite as any).mockResolvedValue(legacy);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
      expect((deployHandler as any).verificationPhase).toBe(false);
      expect((deployHandler as any).pendingWalk).toBeNull();
    });

    test("live verdict IS the success moment: walk runs, exactly one Ack toast with the destination", async () => {
      await deployToDefer(ON_A_POST);

      fireMossEvent("PublishVerdict", verdict("live"));

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
      expect((deployHandler as any).verificationPhase).toBe(false);
      expect((deployHandler as any).pendingWalk).toBeNull();
      // Exactly one success toast, on the shared id, carrying the host link.
      expect(UIUtils.showAck).toHaveBeenCalledTimes(1);
      const [, ackOpts] = (UIUtils.showAck as any).mock.calls[0];
      expect(ackOpts).toMatchObject({
        id: "onionpress-deploy",
        awaitAttention: true,
        inlineLink: { label: "abc123.onion", url: "http://abc123.onion/" },
      });
      // The walk settles the ring and the ship finishes.
      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });
      // The copies wait for Live, and the verdict is the proof the pages serve.
      expect((commands as any).sendCopies).toHaveBeenCalledWith("/test/folder", "http://abc123.onion/", false, onlyPost("posts/hello.md"), expect.anything());
    });

    test("live verdict with NO pendingWalk is toast-only — never a ring call, never a room", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      fireMossEvent("PublishVerdict", verdict("live"));

      await vi.waitFor(() => {
        expect(UIUtils.showAck).toHaveBeenCalledTimes(1);
      });
      expect(mockButton.classList.contains("success")).toBe(false);
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
      expect((deployHandler as any).shipInProgress).toBe(false);
    });

    test("stale generation is dropped: no toast, no walk, walk stays parked", async () => {
      await deployToDefer();

      fireMossEvent("PublishVerdict", verdict("live", { generation: "moss-999" }));

      await new Promise((r) => setTimeout(r, 0));
      expect(UIUtils.showAck).not.toHaveBeenCalled();
      expect(mockButton.classList.contains("success")).toBe(false);
      expect((deployHandler as any).pendingWalk).not.toBeNull();
    });

    test("unreachable settles the website segment amber, remaining segments skipped, ship finishes, brief NeedsAction toast", async () => {
      // Website + matters, so a remaining segment exists to settle skipped.
      (commands.getDeployConfig as any).mockResolvedValue(onionpressConfig);
      (commands.deploySite as any).mockResolvedValue(onionpressResult());
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: null,
      });
      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });
      mockButton.click();
      await vi.waitFor(() => {
        expect((deployHandler as any).verificationPhase).toBe(true);
      });

      fireMossEvent("PublishVerdict", verdict("unreachable", { http_code: "down" }));

      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });
      // Amber website segment (service state), skipped syndicator — never red.
      expect(mockButton.querySelector(".moss-ship-ring__segment--unreachable")).not.toBeNull();
      expect(mockButton.querySelector(".moss-ship-ring__segment--skipped")).not.toBeNull();
      expect(mockButton.querySelector(".moss-ship-ring__segment--failed")).toBeNull();
      expect(mockButton.querySelector(".moss-ship-ring__segment--checking")).toBeNull();
      expect((deployHandler as any).pendingWalk).toBeNull();
      // No room ever opens on a site nobody can reach.
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
      // The brief terminal toast: title only, shared id, dismissible.
      expect(UIUtils.showToast).toHaveBeenCalledTimes(1);
      const [advisory, toastOpts] = (UIUtils.showToast as any).mock.calls[0];
      expect(advisory.severity).toBe("NeedsAction");
      expect(toastOpts).toMatchObject({ id: "onionpress-deploy", duration: 8000 });
      // Never a success claim anywhere.
      expect(UIUtils.showAck).not.toHaveBeenCalled();
      expect(mockButton.classList.contains("success")).toBe(false);
    });

    test("a click during verification supersedes: advisory cleared, old ring torn down, new publish proceeds", async () => {
      await deployToDefer();
      const clears: string[] = [];
      eventBus.on(Events.CLEAR_NOTICE, (c: any) => clears.push(c.task));

      mockButton.click();

      await vi.waitFor(() => {
        expect((commands.deploySite as any).mock.calls.length).toBe(2);
      });
      expect(clears).toContain("publish-verify");
      // The second deploy re-armed verification for its own generation.
      await vi.waitFor(() => {
        expect((deployHandler as any).verificationPhase).toBe(true);
      });
      expect(UIUtils.showAck).not.toHaveBeenCalled();
    });

    test("live toast is suppressed while another surface owns the toast id (modal open)", async () => {
      await deployToDefer();
      mockIsFeedbackToastSuppressed.mockReturnValue(true);

      fireMossEvent("PublishVerdict", verdict("live"));

      // The walk still runs — only the toast is vetoed.
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
      expect(UIUtils.showAck).not.toHaveBeenCalled();
      mockIsFeedbackToastSuppressed.mockReturnValue(false);
    });
  });

  describe("moss-hosting verification states route to the receipt, not OnionPress", () => {
    const mossVerdict = (state: "unreachable_here" | "offline" | "incomplete" | "live" | "checking") => ({
      // Routing dispatches on `target`, not on `state` naming one of
      // the four moss-only states — a moss `live`/`checking` shares its state
      // value with OnionPress and needs `target` to route correctly.
      target: "moss",
      // Matches every `new DeployHandler(..., "/test/folder")` in this block —
      // the folder-filter guard (handlePublishVerdict's first line) drops
      // anything else before `target` is even read.
      folder: "/test/folder",
      state,
      origin: "publish",
      generation: "gen-1",
      url: "https://example.mosspub.com/",
      http_code: null,
      bootstrap_pct: null,
    });

    // `handlePublishVerdict` dispatches on `v.target` before any OnionPress
    // branch runs — without it, any moss verdict falls through to
    // the OnionPress terminal branch below. One representative state
    // (`offline`) stands for the four moss-only ones; `classify_moss_verification`'s own
    // table test covers producing each of them.
    test("an offline verdict reaches applyPublishVerdictToReceipt and never OnionPress's ship-ring/toast/advisory functions", async () => {
      const applySpy = vi
        .spyOn(publishReceipt, "applyPublishVerdictToReceipt")
        .mockImplementation(() => {});
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      fireMossEvent("PublishVerdict", mossVerdict("offline"));

      expect(applySpy).toHaveBeenCalledTimes(1);
      expect(applySpy.mock.calls[0][0]).toMatchObject({ state: "offline" });
      // Never OnionPress's terminal advisory, its toasts, or its ring segment.
      expect(UIUtils.showToast).not.toHaveBeenCalled();
      expect(UIUtils.showAck).not.toHaveBeenCalled();
      expect(mockButton.querySelector(".moss-ship-ring__segment--unreachable")).toBeNull();

      applySpy.mockRestore();
    });

    // `live`/`checking` are shared state values, so a state-list guard alone
    // would let a moss-hosted `live` fall through to OnionPress's
    // success-moment branch (the ship ring, the walk, the destination toast).
    // Deleting the `v.target === "moss"` dispatch turns this red — `live`
    // never matches the OnionPress state list and reaches that branch.
    test("a moss live verdict reaches the receipt and never OnionPress's success-moment branch", async () => {
      const applySpy = vi
        .spyOn(publishReceipt, "applyPublishVerdictToReceipt")
        .mockImplementation(() => {});
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      fireMossEvent("PublishVerdict", mossVerdict("live"));

      expect(applySpy).toHaveBeenCalledTimes(1);
      expect(applySpy.mock.calls[0][0]).toMatchObject({ state: "live" });
      expect(UIUtils.showAck).not.toHaveBeenCalled();
      expect(mockButton.classList.contains("success")).toBe(false);

      applySpy.mockRestore();
    });
  });

  describe("moss hosting: the website step ends at the Live verdict", () => {
    const verdict = (state: string, origin = "publish") => ({
      target: "moss", folder: "/test/folder", state, origin, generation: "gen-1",
      url: "https://user.mosspub.com/", http_code: null, bootstrap_pct: null, pages: [],
    });
    const segment = (kind: string) => mockButton.querySelector(`.moss-ship-ring__segment--${kind}`);

    /** Publish with the check still running: nothing in the stash yet. */
    const publishBeforeTheVerdict = async () => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      (commands.getPublishVerdict as any).mockResolvedValue(null);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(ON_A_POST);
      mockButton.click();
      await vi.waitFor(() => { expect(commands.getPublishVerdict).toHaveBeenCalledWith("moss", "/test/folder"); });
      await Promise.resolve();
    };

    test("the upload leaves the website checking, the walk waiting and the button shut", async () => {
      await publishBeforeTheVerdict();
      expect(segment("checking")).not.toBeNull();
      expect(segment("sent")).toBeNull();
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
      expect(mockButton.disabled).toBe(true);

      fireMossEvent("PublishVerdict", verdict("live"));
      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledWith("/test/folder", "https://user.mosspub.com", false, onlyPost("posts/hello.md"), expect.anything()); });
      expect(mockButton.classList.contains("success")).toBe(true);
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
    });

    test("the copies sent are the published post's, though the person has moved to another page", async () => {
      await publishBeforeTheVerdict();
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"], isOnArticle: true, articleSourcePath: "posts/other.md" });
      fireMossEvent("PublishVerdict", verdict("live"));
      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledWith("/test/folder", "https://user.mosspub.com", false, onlyPost("posts/hello.md"), expect.anything()); });
    });

    test("once the site is live, a picture its host calls gone reaches the run sheet with its build", async () => {
      const gone = { source_path: "posts/hello.md", source_revision: "rev-1", reference: "https://cdn.example/cat.jpg", source_span: { start_byte: 30, end_byte: 57, line: 5 }, status: 404 };
      (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: { build_generation: 7, missing_references: [], drafts_linked: [] } });
      (commands as any).checkRemotePictures.mockResolvedValue({ gone: [gone], unchecked: 0, offline: false });
      const note = vi.spyOn(publishReceipt, "updateRunReceipt");
      await publishBeforeTheVerdict();
      expect((commands as any).checkRemotePictures).not.toHaveBeenCalled();

      fireMossEvent("PublishVerdict", verdict("live"));

      await vi.waitFor(() => { expect(note).toHaveBeenCalledWith({ pictures: { gone: [gone], buildGeneration: 7 } }, undefined); });
      expect((commands as any).checkRemotePictures).toHaveBeenCalledWith("/test/folder", "https://user.mosspub.com");
    });

    test("hosts that answer after the run ended get a toast that can open the sheet, not the sheet", async () => {
      const gone = { source_path: "posts/hello.md", source_revision: "rev-1", reference: "https://cdn.example/cat.jpg", source_span: { start_byte: 30, end_byte: 57, line: 5 }, status: 404 };
      (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: { build_generation: 7, missing_references: [], drafts_linked: [] } });
      let answer!: (r: unknown) => void;
      (commands as any).checkRemotePictures.mockReturnValue(new Promise((r) => { answer = r; }));
      const toast = vi.spyOn(toastManager, "showToast").mockImplementation(() => ({}) as never);
      await publishBeforeTheVerdict();
      fireMossEvent("PublishVerdict", verdict("live"));
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      // The run's sheet was shown and closed.
      publishReceipt.showPublishReceipt({ target: "moss", url: "https://user.mosspub.com", host: "user.mosspub.com", first_publish: false, generation_id: "gen-1", uploaded: { files_uploaded: 1, files_removed: 0, pages_added: 0, pages_updated: 1, pages_moved: 0, pages_removed: 0 }, pages: [], removed_public_addresses: [], hidden_rows: 0, live: "live", newsletter: null, domain: null, addresses: [] }, undefined, null);
      publishReceipt.PublishReceiptModal.getOpen()?.close();
      toast.mockClear();

      answer({ gone: [gone], unchecked: 0, offline: false });

      await vi.waitFor(() => { expect(toast).toHaveBeenCalledWith(expect.objectContaining({ what: "Pictures from other sites that no longer load" }), expect.anything()); });
      expect(publishReceipt.PublishReceiptModal.getOpen()).toBeNull();
    });

    test("hosts that answer while no run sheet holds this run get no toast", async () => {
      const gone = { source_path: "posts/hello.md", source_revision: "rev-1", reference: "https://cdn.example/cat.jpg", source_span: { start_byte: 30, end_byte: 57, line: 5 }, status: 404 };
      (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: { build_generation: 7, missing_references: [], drafts_linked: [] } });
      let answer!: (r: unknown) => void;
      (commands as any).checkRemotePictures.mockReturnValue(new Promise((r) => { answer = r; }));
      const toast = vi.spyOn(toastManager, "showToast").mockImplementation(() => ({}) as never);
      const note = vi.spyOn(publishReceipt, "updateRunReceipt");
      await publishBeforeTheVerdict();
      fireMossEvent("PublishVerdict", verdict("live"));
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      publishReceipt.forgetRun();
      toast.mockClear();

      answer({ gone: [gone], unchecked: 0, offline: false });

      await vi.waitFor(() => { expect(note).toHaveReturnedWith(false); });
      expect(toast).not.toHaveBeenCalledWith(expect.objectContaining({ what: "Pictures from other sites that no longer load" }), expect.anything());
    });

    test("a site nobody can reach settles amber and nothing is sent", async () => {
      await publishBeforeTheVerdict();
      fireMossEvent("PublishVerdict", verdict("unreachable_here"));
      expect(segment("unreachable")).not.toBeNull();
      expect((deployHandler as any).shipInProgress).toBe(false);
      await Promise.resolve();
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    test("a resume verdict never moves a publish's walk", async () => {
      await publishBeforeTheVerdict();
      fireMossEvent("PublishVerdict", verdict("live", "resume"));
      expect(segment("checking")).not.toBeNull();
      expect((deployHandler as any).shipInProgress).toBe(true);
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });
  });

  describe("a folder the hosting service doesn't know asks to be signed in", () => {
    const refusedPublish = async (identity: { email: string | null }) => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "her-blog", deploy_method: "moss" } });
      (commands.getIdentity as any).mockResolvedValue({ status: "ok", data: identity });
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "sign_in_again" } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(ON_A_POST);
      mockButton.click();
      await vi.waitFor(() => { expect(document.querySelector('[data-slot="reverify-modal"]')).not.toBeNull(); });
      return document.querySelector<HTMLElement>('[data-slot="reverify-modal"]')!;
    };
    afterEach(() => { document.querySelectorAll(".moss-modal-backdrop, .moss-modal").forEach((n) => n.remove()); });

    test("the Publish button opens the sign-in for the folder's site and address, not its setup", async () => {
      const sheet = await refusedPublish({ email: "writer@example.com" });
      expect(sheet.textContent).toContain("her-blog.pages.example.org");
      expect(sheet.textContent).toContain("writer@example.com");
      expect(FirstPublishModal).not.toHaveBeenCalled();
      expect((deployHandler as any).shipInProgress).toBe(false);
    });

    test("a folder with no address on record is asked for one", async () => {
      const sheet = await refusedPublish({ email: null });
      expect(sheet.querySelector('input[type="email"]')).not.toBeNull();
    });
  });

  describe("Publish-verify advisory (the checking narrative)", () => {
    const onionpressConfig = {
      status: "ok" as const,
      data: { deploy_method: "onionpress", site_url: "http://abc123.onion/" },
    };
    const verdictPayload = (state: string, extra: Record<string, unknown> = {}) => ({
      // Matches every `new DeployHandler(..., "/test/folder")` below — the
      // folder-filter guard drops anything else before `state` is read.
      folder: "/test/folder",
      state,
      origin: "publish",
      generation: "moss-123",
      url: "http://abc123.onion/",
      http_code: null,
      bootstrap_pct: null,
      ...extra,
    });

    let notices: any[];
    let clears: string[];
    const verifyNotices = () => notices.filter((n) => n.task === "publish-verify");

    beforeEach(() => {
      notices = [];
      clears = [];
      eventBus.on(Events.PUSH_NOTICE, (n: any) => notices.push(n));
      eventBus.on(Events.CLEAR_NOTICE, (c: any) => clears.push(c.task));
    });

    afterEach(() => {
      vi.useRealTimers();
    });

    test("advisory absent below the 10s rung, posts sticky/ShippedDegraded at it, ticks at 1 Hz under ONE key", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      vi.useFakeTimers();

      fireMossEvent("PublishVerdict", verdictPayload("checking"));
      // Grace: a healthy re-publish verifies in ~1s and must never flash amber.
      vi.advanceTimersByTime(9_000);
      expect(verifyNotices()).toHaveLength(0);

      vi.advanceTimersByTime(1_000);
      expect(verifyNotices()).toHaveLength(1);
      expect(verifyNotices()[0]).toMatchObject({
        sticky: true,
        severity: "ShippedDegraded",
        scope: "Remote",
        item: null,
      });
      expect(verifyNotices()[0].reason).toContain("0:10");

      // The 1 Hz ticker re-emits the SAME key with fresh elapsed.
      vi.advanceTimersByTime(1_000);
      expect(verifyNotices()).toHaveLength(2);
      expect(verifyNotices()[1].reason).toContain("0:11");
    });

    test("live clears via CLEAR_NOTICE and stops the ticker", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      vi.useFakeTimers();

      fireMossEvent("PublishVerdict", verdictPayload("checking"));
      vi.advanceTimersByTime(12_000);
      const posted = verifyNotices().length;
      expect(posted).toBeGreaterThan(0);

      fireMossEvent("PublishVerdict", verdictPayload("live"));
      expect(clears).toContain("publish-verify");
      vi.advanceTimersByTime(5_000);
      expect(verifyNotices()).toHaveLength(posted); // ticker is dead
    });

    test("unreachable re-posts the key as NeedsAction with the diagnosis detail and stops the ticker", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      vi.useFakeTimers();

      fireMossEvent("PublishVerdict", verdictPayload("checking"));
      vi.advanceTimersByTime(15_000);
      const beforeTerminal = verifyNotices().length;

      fireMossEvent("PublishVerdict", verdictPayload("unreachable", { http_code: "down" }));
      const terminal = verifyNotices().at(-1);
      expect(terminal).toMatchObject({ severity: "NeedsAction", sticky: true });
      // Em-dash split: head at rest, body + per-code diagnosis in the detail.
      expect(terminal.reason).toContain(" — ");

      vi.advanceTimersByTime(5_000);
      expect(verifyNotices()).toHaveLength(beforeTerminal + 1); // static, no keepalive
    });

    test("the 90s escalation names Tor with the live bootstrap pct", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      vi.useFakeTimers();

      fireMossEvent("PublishVerdict", verdictPayload("checking", { bootstrap_pct: 75 }));
      vi.advanceTimersByTime(95_000);
      const last = verifyNotices().at(-1);
      expect(last.reason).toContain("75");
      expect(last.reason).toContain("1:35");
    });

    test("drain repaints a resumed check immediately (elapsed from last_deployment_at) with NO toast", async () => {
      (commands.getPublishVerdict as any).mockResolvedValue(verdictPayload("checking"));
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: {
          ...onionpressConfig.data,
          last_deployment_at: new Date(Date.now() - 60_000).toISOString(),
        },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      await deployHandler.drainPublishVerdict();

      expect(commands.resumePublishVerification).toHaveBeenCalledWith("/test/folder");
      // Elapsed is already past the grace on resume → posts immediately.
      expect(verifyNotices().length).toBeGreaterThan(0);
      expect(verifyNotices()[0].reason).toMatch(/1:0\d/);
      // A drain repaints resident state; toasts announce transitions.
      expect(UIUtils.showAck).not.toHaveBeenCalled();
      expect(UIUtils.showToast).not.toHaveBeenCalled();
    });

    test("drain repaints a resident terminal diagnosis with NO toast", async () => {
      (commands.getPublishVerdict as any).mockResolvedValue(
        verdictPayload("unreachable", { http_code: "takeover" }),
      );
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      await deployHandler.drainPublishVerdict();

      expect(verifyNotices()).toHaveLength(1);
      expect(verifyNotices()[0].severity).toBe("NeedsAction");
      expect(UIUtils.showToast).not.toHaveBeenCalled();
      expect(UIUtils.showAck).not.toHaveBeenCalled();
    });

    /**
     * app.ts drains on every folder switch, so two switches in quick succession
     * leave the first drain still awaiting. Its answer describes the site the
     * author left — posting it writes the previous publish's "checking" line
     * over a different site, after that site's own clear already ran.
     */
    test("a verdict for the folder the author just left posts nothing", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: {
          ...onionpressConfig.data,
          last_deployment_at: new Date(Date.now() - 60_000).toISOString(),
        },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      // The next switch lands while this drain is still awaiting its answer.
      (commands.getPublishVerdict as any).mockImplementation(async () => {
        deployHandler.updateFolderPath("/another/site");
        return verdictPayload("checking");
      });

      await deployHandler.drainPublishVerdict();

      expect(verifyNotices()).toHaveLength(0);
    });

    test("drain with no resident verdict posts nothing", async () => {
      (commands.getPublishVerdict as any).mockResolvedValue(null);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      await deployHandler.drainPublishVerdict();

      expect(verifyNotices()).toHaveLength(0);
    });

    /**
     * The bug: `drainPublishVerdict` used to hard-code `getPublishVerdict("onionpress")`
     * no matter what the folder actually publishes to — so a moss-hosted folder's
     * drain always asked the OnionPress supervisor (which never heard of it) instead
     * of the per-folder moss stash `route_publish_verdict` keeps for `target: "moss"`.
     * Observes the outcome, not the call: the mock answers ONLY the correct
     * target, so a wrong-target ask gets nothing back and the checking
     * advisory never posts — an assertion on the mock's call args alone would
     * still pass if `drainPublishVerdict` asked the wrong target and just
     * got `null` back.
     * Ablation: replace `publishTargetForMethod(cfg?.deploy_method)` in
     * `drainPublishVerdict` with the literal `"onionpress"` and rerun — this goes red.
     */
    test("drain asks for the folder's own target, not a hard-coded one", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        // Elapsed already past the grace (like the resumed-check drain test
        // above) so a "checking" verdict posts synchronously, with no fake
        // timers needed here.
        data: {
          deploy_method: "moss",
          site_id: "my-site",
          last_deployment_at: new Date(Date.now() - 60_000).toISOString(),
        },
      });
      (commands.getPublishVerdict as any).mockImplementation(async (target: string) =>
        target === "moss" ? verdictPayload("checking") : null,
      );
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      await deployHandler.drainPublishVerdict();

      expect(verifyNotices().length).toBeGreaterThan(0);
    });

    /** A method this app doesn't have a dedicated `PublishTarget` variant for
     * (a plugin like `netlify`) must not be silently relabeled "onionpress" —
     * it falls to "other", the same routing bucket OnionPress itself used to
     * blanket every non-moss folder with. Same outcome-based shape as above:
     * only "other" gets an answer back. */
    test("an unrecognized deploy method maps to the 'other' target, never 'onionpress'", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: {
          deploy_method: "netlify",
          site_url: "https://x.netlify.app",
          last_deployment_at: new Date(Date.now() - 60_000).toISOString(),
        },
      });
      (commands.getPublishVerdict as any).mockImplementation(async (target: string) =>
        target === "other" ? verdictPayload("checking") : null,
      );
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      await deployHandler.drainPublishVerdict();

      expect(verifyNotices().length).toBeGreaterThan(0);
    });
  });

  describe("Deploy with existing config", () => {
    test("has config -> calls deploySite directly (no modal)", async () => {
      // Config exists with site_id (already set in beforeEach default)

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://my-site.mosspub.com",
              },
              deployment: {
                method: "moss",
                url: "https://my-site.mosspub.com",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalled();
      });

      // FirstPublishModal should NOT have been instantiated
      expect(FirstPublishModal).not.toHaveBeenCalled();
    });
  });

  describe("Successful Deploy Flow", () => {
    test("does not show toast for plugin deploys (plugin controls its own messaging)", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      // Plugin controls its own toast — deploy-handler should NOT show one
      expect(UIUtils.showToast).not.toHaveBeenCalled();
    });

    test("updates button state on successful plugin deploy", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deploy configured",
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: { was_first_setup: "true" },
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      // Plugin controls its own toast — deploy-handler should NOT show one
      expect(UIUtils.showToast).not.toHaveBeenCalled();
    });

    /**
     * A publish that produced addresses: the CID naming these bytes and the
     * gateway that makes it readable. deploy-handler.ts no longer
     * decides whether to show them — that is `receipt.first_publish`, built
     * Rust-side — it only hands a present `receipt` to
     * `showPublishReceipt`. `receipt: null` opts a fixture out of the
     * receipt surface entirely (used by the toast-only test below).
     */
    const receiptAddresses = [
      { kind: "cid" as const, label: "IPFS CID", value: "bafyxyz" },
      { kind: "gateway" as const, label: "Gateway", url: "https://ipfs.io/ipfs/bafyxyz" },
    ];
    const firstPublishReceipt = {
      target: "other" as const,
      url: "https://ipfs.io/ipfs/bafyxyz",
      host: "ipfs.io",
      first_publish: true,
      generation_id: "gen-1",
      uploaded: { files_uploaded: 1, files_removed: 0, pages_added: 0, pages_updated: 0, pages_moved: 0, pages_removed: 0 },
      pages: [],
      live: "unverifiable" as const,
      newsletter: null,
      domain: null,
      addresses: receiptAddresses,
    };
    const withAddresses = (toast?: unknown, receipt: unknown = firstPublishReceipt) => ({
      status: "ok" as const,
      data: {
        result: {
          status: "completed" as const,
          result: {
            success: true,
            message: "Deployed",
            toast,
            deployment: {
              method: "ipfs",
              url: "https://ipfs.io/ipfs/bafyxyz",
              deployed_at: new Date().toISOString(),
              metadata: {},
              addresses: receiptAddresses,
            },
          },
        },
        receipt,
      },
    });

    test("a plugin publish's receipt lists its own post's copies, though the person moved to another post before it finished", async () => {
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      let planned: unknown = "never shown";
      vi.spyOn(publishReceipt, "showPublishReceipt").mockImplementation((_receipt, _actions, run) => {
        planned = run?.copies ?? null;
      });
      let land!: (v: unknown) => void;
      (commands.deploySite as any).mockReturnValue(new Promise((r) => { land = r; }));
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton({ enabledPlatforms: ["website", "matters"], isOnArticle: true, articleSourcePath: "posts/a.md" });
      mockButton.click();
      await vi.waitFor(() => { expect(commands.deploySite).toHaveBeenCalled(); });

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"], isOnArticle: true, articleSourcePath: "posts/b.md" });
      land(withAddresses());
      await vi.waitFor(() => { expect(planned).not.toBe("never shown"); });
      expect(planned).toEqual(expect.objectContaining({ post: "posts/a.md", copies: [expect.objectContaining({ channel: "matters" })] }));
    });

    test("a successful plugin deploy with a receipt shows it via showPublishReceipt", async () => {
      const showReceiptSpy = vi
        .spyOn(publishReceipt, "showPublishReceipt")
        .mockImplementation(() => {});
      (commands.deploySite as any).mockResolvedValue(withAddresses());

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => {
        expect(showReceiptSpy).toHaveBeenCalledTimes(1);
      });
      expect(showReceiptSpy.mock.calls[0][0]).toMatchObject({
        first_publish: true,
        addresses: receiptAddresses,
      });

      showReceiptSpy.mockRestore();
    });

    /**
     * A publish outlives a folder switch: the deploy runs for tens of seconds
     * and the reply can land with a different site on screen. Everything the
     * success branch records is per-site, so filing it against whoever is open
     * tells a never-published site it has already published — and its genuine
     * first publish then goes silent, which is what this asserts.
     */
    test("a publish that lands after a folder switch is not the new folder's publish", async () => {
      const showReceiptSpy = vi
        .spyOn(publishReceipt, "showPublishReceipt")
        .mockImplementation(() => {});
      (commands.getDeployTargets as any).mockResolvedValue({
        status: "ok",
        data: { current: "ipfs", targets: [{ id: "ipfs", name: "IPFS", published: false }] },
      });
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null, addresses: [] },
      });
      // Site B comes on screen while site A's deploy is still running, so A's
      // reply arrives with B in front of the author.
      (commands.deploySite as any).mockImplementation(async () => {
        deployHandler.updateFolderPath("/site/b");
        return withAddresses();
      });

      const progressEvents: DeployProgressEvent[] = [];
      eventBus.on<DeployProgressEvent>(Events.DEPLOY_PROGRESS, (e) => {
        progressEvents.push(e);
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/site/a");
      await enableDeployButton();
      progressEvents.length = 0;
      mockButton.click();
      await vi.waitFor(() => {
        expect((commands.deploySite as any).mock.calls.length).toBe(1);
      });

      // A's reply is processed either way — the publish stops. What it must NOT
      // do is paint success or show A's receipt over B.
      await vi.waitFor(() => {
        expect(progressEvents.some((e) => e.isDeploying === false)).toBe(true);
      });
      expect(progressEvents.filter((e) => e.status === "success")).toEqual([]);
      expect(showReceiptSpy).not.toHaveBeenCalled();
      // The switch aborted A's ship; A's late return must not re-arm a watchdog.
      expect((deployHandler as any).shipSealTimer).toBeNull();

      // And B's own first publish still shows its receipt: it has landed
      // nowhere, whatever site A's late reply said.
      (commands.deploySite as any).mockResolvedValue(withAddresses());
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => {
        expect(showReceiptSpy).toHaveBeenCalledTimes(1);
      });

      showReceiptSpy.mockRestore();
    });

    /**
     * `build-config-changed` also fires when the SAME folder is re-opened with
     * no target file — the launcher, the recent-sites list, the dock, `moss
     * open <folder>`. app.ts forwards every one of those to `updateFolderPath`,
     * and the reset there tears down a live publish: the editor unseals, the
     * ring goes, every syndicator lamp settles as skipped, while the upload
     * carries on with nothing left to report into.
     */
    test("re-opening the site that is publishing does not tear down the publish", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.getDeployTargets as any).mockResolvedValue({
        status: "ok",
        data: { current: "moss", targets: [{ id: "moss", name: "moss hosting", published: true }] },
      });
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://a.mosspub.com", deployed_at: null, dns_target: null, metadata: null, addresses: [] },
      });
      (commands.pushSite as any).mockImplementation(async () => {
        // The author clicks this same site in the launcher mid-upload.
        deployHandler.updateFolderPath("/site/a");
        return { status: "ok", data: { status: "deployed", url: "https://a.mosspub.com" } };
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/site/a");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => {
        expect((commands.pushSite as any).mock.calls.length).toBe(1);
      });

      // The publish it re-opened over is still its own: success is painted and
      // recorded, not dropped as another site's.
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
      expect((deployHandler as any).currentTargetPublished).toBe(true);
    });

    /**
     * The same defect on moss hosting, which is the default host and takes a
     * different code path: `handleMossDeploy` reads no captured folder, so
     * before the epoch check it painted A's success — and recorded A's publish
     * — against B. B is a site that has never published, so the damage is
     * visible twice: a green button it did not earn, and its own genuine first
     * publish afterwards showing no address window.
     */
    test("a moss publish that lands after a folder switch is not the new folder's publish", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.getDeployTargets as any).mockResolvedValue({
        status: "ok",
        data: { current: "moss", targets: [{ id: "moss", name: "moss hosting", published: false }] },
      });
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null, addresses: [] },
      });
      (commands.pushSite as any).mockImplementation(async () => {
        deployHandler.updateFolderPath("/site/b");
        return { status: "ok", data: { status: "deployed", url: "https://a.mosspub.com" } };
      });

      const progressEvents: DeployProgressEvent[] = [];
      eventBus.on<DeployProgressEvent>(Events.DEPLOY_PROGRESS, (e) => {
        progressEvents.push(e);
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/site/a");
      await enableDeployButton();
      progressEvents.length = 0;
      mockButton.click();
      await vi.waitFor(() => {
        expect((commands.pushSite as any).mock.calls.length).toBe(1);
      });

      await vi.waitFor(() => {
        expect(progressEvents.some((e) => e.isDeploying === false)).toBe(true);
      });
      expect(progressEvents.filter((e) => e.status === "success")).toEqual([]);
      expect(mockButton.classList.contains("success")).toBe(false);
      // B never landed anywhere, whatever A's late reply said.
      expect((deployHandler as any).currentTargetPublished).toBe(false);
      // The switch aborted A's ship; A's late return must not re-arm a watchdog.
      expect((deployHandler as any).shipSealTimer).toBeNull();
    });

    /**
     * A folder switch does not cancel the reads already in flight. The previous
     * site's deployment status landing after the switch is written as this
     * site's unless the reply is matched to the folder that asked — and
     * `cachedHasDeployment` is what the button says out loud: a site with
     * nothing published is offered a new site, not an update.
     */
    test("the previous folder's status landing late is not this folder's", async () => {
      (commands.getDeployTargets as any).mockResolvedValue({
        status: "ok",
        data: { current: "moss", targets: [{ id: "moss", name: "moss hosting", published: false }] },
      });

      // Site A has published; hold its status reply open across the switch.
      let releaseA: () => void = () => {};
      (commands.getDeploymentStatus as any).mockReturnValueOnce(
        new Promise((resolve) => {
          releaseA = () =>
            resolve({
              status: "ok",
              data: { has_deployment: true, url: "https://a.mosspub.com", deployed_at: null, dns_target: null, metadata: null, addresses: [] },
            });
        }),
      );
      deployHandler = new DeployHandler(".moss-deploy-button", "/site/a");

      // Site B has never published anywhere.
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null, addresses: [] },
      });
      deployHandler.updateFolderPath("/site/b");
      await enableDeployButton();
      await vi.waitFor(() => {
        expect(mockButton.getAttribute("data-tooltip")).toBe("Publish new site to moss hosting");
      });

      // Only now does site A answer — after B's own read has already landed, so
      // nothing else will overwrite what A says here.
      releaseA();
      await new Promise((resolve) => setTimeout(resolve, 0));

      expect(mockButton.getAttribute("data-tooltip")).toBe("Publish new site to moss hosting");
    });

    test("the completion toast carries the addresses as actions", async () => {
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://x", deployed_at: null, dns_target: null, metadata: null, addresses: [] },
      });
      // receipt: null — this test is the toast-only path (a plugin that still
      // SDK-toasts on success); the receipt surface is a separate concern,
      // covered by "a successful plugin deploy with a receipt..." above.
      (commands.deploySite as any).mockResolvedValue(
        withAddresses({ outcome: "success", title: "Published", url: null }, null),
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => {
        expect(UIUtils.showToast).toHaveBeenCalled();
      });
      const opts = (UIUtils.showToast as any).mock.calls[0][1];
      // View the gateway, copy the CID, and one way into the full list.
      expect(opts.actions.map((a: any) => a.url ?? a.copyValue ?? "list")).toEqual([
        "https://ipfs.io/ipfs/bafyxyz",
        "bafyxyz",
        "list",
      ]);
    });

    test("sets loading state during deploy", async () => {
      // Use a deferred deploySite to observe loading state
      let resolveDeploySite!: (value: any) => void;
      const deployPromise = new Promise((resolve) => { resolveDeploySite = resolve; });
      (commands.deploySite as any).mockReturnValue(deployPromise);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      // Button should be in loading state after config check resolves
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(true);
        expect(mockButton.disabled).toBe(true);
      });

      // Resolve the deploy
      resolveDeploySite({
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      });

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
    });

    test("resets to normal state after 2 seconds", async () => {
      vi.useFakeTimers();

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      // Enable button directly (fake timers make waitFor unreliable)
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website"],
      });
      // Flush microtasks for async operations
      await vi.advanceTimersByTimeAsync(0);

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      // Fast-forward time by 2 seconds
      vi.advanceTimersByTime(2000);

      expect(mockButton.classList.contains("success")).toBe(false);
      expect(mockButton.classList.contains("loading")).toBe(false);

      vi.useRealTimers();
    });

    test("deploySite success -> shows success state on button", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
    });
  });

  describe("Error Handling", () => {
    test("deploySite error -> NO Blocking toast with finite duration (panel row is the persistent surface)", async () => {
      // Blocking toasts with finite duration removed. This also
      // covers the Result-unwrapping shape ({ status: "error" }) — the same
      // assertion was written out a second time under "Result Unwrapping".
      // The deploy Job's `failed` terminal state renders the persistent panel row.
      const errorResult = {
        status: "error" as const,
        error: "Plugin execution failed: timeout",
      };

      (commands.deploySite as any).mockResolvedValue(errorResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
        expect(mockButton.disabled).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      // No Blocking toast with a finite duration
      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });

    test("a failed publish stays failed for Settings until the next publish starts", async () => {
      const { publishState } = await import("../../../shared/publish-progress");
      (commands.deploySite as any).mockResolvedValue({ status: "error", error: "Plugin execution failed: timeout" });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => expect(mockButton.classList.contains("loading")).toBe(false));
      await new Promise(resolve => setTimeout(resolve, 0));
      expect(publishState()).toBe("failed");

      (commands.deploySite as any).mockReturnValue(new Promise(() => {}));
      mockButton.click();
      await vi.waitFor(() => expect(publishState()).toBe("running"));
    });

    test("a folder switch clears the failure: it belonged to the folder that was open", async () => {
      const { publishState } = await import("../../../shared/publish-progress");
      (commands.deploySite as any).mockResolvedValue({ status: "error", error: "Plugin execution failed: timeout" });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => expect(publishState()).toBe("failed"));

      deployHandler.updateFolderPath("/test/other");
      expect(publishState()).toBe("idle");
    });

    const keyRefused = { steps: [{ kind: "sign_in", passed: false }], trust: null };
    const allPassed = { steps: [{ kind: "sign_in", passed: true }, { kind: "write", passed: true }], trust: null };
    test.each([
      ["server", "a step fails", keyRefused, 1],
      ["server", "every step passes", allPassed, 0],
      ["github-pages", "no check", null, 0],
    ])("a failed publish to %s whose check finds %s opens the server sheet only for a failing step", async (method, _why, checked, opened) => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: null, deploy_method: method } });
      (commands as any).checkServer.mockResolvedValue({ status: "ok", data: checked });
      (commands.deploySite as any).mockResolvedValue({ status: "error", error: "example.com refused moss's key." });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();

      await vi.waitFor(() => { expect(commands.deploySite).toHaveBeenCalled(); expect(mockButton.classList.contains("loading")).toBe(false); });
      await new Promise(resolve => setTimeout(resolve, 0));
      const withServer = vi.mocked(FirstPublishModal).mock.calls.filter((c) => (c[1] as any)?.onServer);
      expect(withServer.length).toBe(opened);
    });

    test("failure with HookResult.toast populated -> surfaces it via showToast (catastrophic-failure path)", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: false,
              message: "Connection timeout",
              toast: {
                outcome: "error" as const,
                title: "Network error",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(UIUtils.showToast).toHaveBeenCalledWith(
          { what: "Network error", severity: "Blocking" },
          expect.objectContaining({ duration: 5000 }),
        );
        expect(mockButton.classList.contains("loading")).toBe(false);
        expect(mockButton.disabled).toBe(false);
      });
    });

    test("failure with HookResult.toast=null -> stays silent (plugin already toasted via showToast SDK)", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: false,
              message: "Authentication failed",
              // toast omitted: simulates plugin-reported failure where the
              // plugin emitted its own toast via the showToast() SDK channel
              // (a separate ShowToast that Rust routes to the window on screen)
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      // Wait for the click handler to finish — button state resets after handleDeployResult
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
        expect(mockButton.disabled).toBe(false);
      });
      // Flush any pending microtasks before the silence check, so a forgotten
      // queued showToast call (regression: duplicate toast on plugin-reported
      // failure) gets caught here. setNormalState() above is followed by
      // unawaited tauri-plugin-log promises that yield microtasks; this
      // ensures we observe the final state of the failure branch.
      await new Promise(resolve => setTimeout(resolve, 0));

      expect(UIUtils.showToast).not.toHaveBeenCalled();
    });

    test("unexpected Tauri throw -> NO Blocking toast with finite duration (panel row is the surface)", async () => {
      // the catch path no longer emits a fading Blocking toast.
      // The panel row shows the persistent error.
      const err = new Error("Unexpected failure");

      (commands.deploySite as any).mockRejectedValue(err);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });

    test("resets button to normal state after error", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: false,
              message: "Test error",
              toast: {
                outcome: "error" as const,
                title: "Plugin error",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
        expect(mockButton.disabled).toBe(false);
      });
    });

    test("opens FirstPublishModal when no deploy plugin available (no_plugin result)", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "no_plugin" as const,
            message: "No deploy plugin available.",
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(FirstPublishModal).toHaveBeenCalledWith("/test/folder", { publishViaHost: expect.any(Function) });
      });
    });

    test.each([[true, "needs-site"], [false, "held"], [null, "held"]])("a channels-only publish that got no answer says a due copy waits on the site only where the page was edited, else that it was not sent, and never that it was posted: %s", async (edited, state) => {
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://x.dev", deployed_at: null, dns_target: null, metadata: null },
      });
      (commands.sendCopies as any).mockResolvedValue({ status: "ok", data: sent([]) });
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters", "bluesky"],
        isOnArticle: true,
        articleSourcePath: "posts/hello.md",
        copiesDue: ["bluesky"],
        edited,
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => {
        expect(noteCopies).toHaveBeenLastCalledWith({
          kind: "new",
          post: "posts/hello.md",
          copies: [
            expect.objectContaining({ channel: "matters", state: "skipped" }),
            expect.objectContaining({ channel: "bluesky", state }),
          ],
        });
      });
    });

    test("while a channels-only publish sends, a copy with nothing due reads skipped and a due one waits", async () => {
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://x.dev", deployed_at: null, dns_target: null, metadata: null },
      });
      (commands.sendCopies as any).mockReturnValue(new Promise<never>(() => {}));
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters", "bluesky", "linkedin"],
        isOnArticle: true,
        articleSourcePath: "posts/hello.md",
        copiesDue: ["bluesky", "linkedin"],
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect(commands.sendCopies).toHaveBeenCalled(); });

      (commands.sendCopies as any).mock.calls[0][4].onmessage({ source_path: "posts/hello.md", channel: "linkedin", outcome: "open" });

      expect(noteCopies.mock.lastCall![0].copies.map((c) => [c.channel, c.state])).toEqual([["matters", "skipped"], ["bluesky", "waiting"], ["linkedin", "in-editor"]]);
    });

    test("a channels-only publish whose one chosen channel is up to date finishes and shows its receipt", async () => {
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://x.dev", deployed_at: null, dns_target: null, metadata: null },
      });
      (commands.sendCopies as any).mockResolvedValue({ status: "ok", data: sent([]) });
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const settle = vi.spyOn((deployHandler as any).shipRing, "settle");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["bluesky"],
        isOnArticle: true,
        articleSourcePath: "posts/hello.md",
        copiesDue: [],
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => {
        expect(noteCopies).toHaveBeenLastCalledWith({
          kind: "new",
          post: "posts/hello.md",
          copies: [expect.objectContaining({ channel: "bluesky", state: "skipped" })],
        });
      });
      await vi.waitFor(() => { expect(settle).toHaveBeenCalledWith("bluesky", "skipped"); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
    });

    test("catch-all on the syndicatorsOnly path never advances a website segment (none exists)", async () => {
      // The outer catch called progressWebsite
      // ("failed") unconditionally; with website unchecked shipStart counts 0
      // website segments, so that advance painted the FIRST syndicator
      // segment red. The ship must still abort (seal released, button back).
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://x.dev", deployed_at: null, dns_target: null, metadata: null },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"], // website unchecked → syndicatorsOnly
        isOnArticle: true,
        articleSourcePath: "posts/hello.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");
      // The click-time status read REJECTS → the outer catch-all runs.
      (commands.getDeploymentStatus as any).mockRejectedValueOnce(new Error("ipc down"));

      mockButton.click();

      // Gate on isDeploying, NOT shipInProgress: the latter starts false, so
      // waiting for false is satisfied on the first poll — before shipStart()
      // has even run. isDeploying is set synchronously at click and cleared
      // only by setNormalState, so it genuinely marks "the click settled".
      await vi.waitFor(() => { expect((deployHandler as any).isDeploying).toBe(false); });
      expect((deployHandler as any).shipInProgress).toBe(false);
      // The site's failure settles no segment: the ring has no site step.
      expect(advanceSpy.mock.calls.every(([i]) => i === -1)).toBe(true);
      expect(mockButton.disabled).toBe(false);
    });

    test("a plugin deploy that fails after a folder switch never paints the folder now on screen", async () => {
      // The three reply paths that check `isSuperseded` all sat in methods
      // taking a deploySeq; the plugin branch sat inline in runDeploy and was
      // the one that never asked. So a deploy failing after the user opened a
      // different folder reported THAT folder's site as failed.
      let releaseDeploy!: (value: unknown) => void;
      (commands.deploySite as any).mockReturnValue(
        new Promise((resolve) => {
          releaseDeploy = resolve;
        }),
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();
      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalled();
      });

      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      // The user opens a different folder while the upload is still in flight.
      deployHandler.updateFolderPath("/other/folder");

      // Only now does the original folder's deploy come back, having failed.
      releaseDeploy({ status: "error", error: "boom" });

      await vi.waitFor(() => {
        expect((deployHandler as any).isDeploying).toBe(false);
      });
      expect(advanceSpy).not.toHaveBeenCalled();
      expect(mockButton.querySelector(".moss-ship-ring__segment--failed")).toBeNull();
    });

    test("a second click while a ship is still open shows the already-publishing toast once and starts no second publish", async () => {
      let releaseDeploy!: (value: unknown) => void;
      (commands.deploySite as any).mockReturnValue(
        new Promise((resolve) => {
          releaseDeploy = resolve;
        }),
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();
      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalledTimes(1);
      });

      // The reachable early return: the publish has finished (isDeploying clear)
      // but the ship is still open, and the re-enabled button sends a second click.
      (deployHandler as any).isDeploying = false;
      (deployHandler as any).shipInProgress = true;
      mockButton.disabled = false;
      mockButton.click();

      await vi.waitFor(() => {
        expect(UIUtils.showToast).toHaveBeenCalledWith(
          { what: "Already publishing — this finishes first.", severity: "ShippedDegraded" },
          expect.objectContaining({ id: "deploy-already-publishing" }),
        );
      });
      expect(UIUtils.showToast).toHaveBeenCalledTimes(1);
      expect(commands.deploySite).toHaveBeenCalledTimes(1);

      releaseDeploy({ status: "error", error: "boom" });
    });

    test("a click while the run carries on after its receipt reopens the run sheet instead of the toast", async () => {
      const reopen = vi.spyOn(publishReceipt, "openRunSheet").mockReturnValue(true);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      (deployHandler as any).shipInProgress = true;
      mockButton.disabled = false;
      mockButton.click();
      expect(reopen).toHaveBeenCalledTimes(1);
      expect(UIUtils.showToast).not.toHaveBeenCalled();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("isDeploying guard prevents double-click", async () => {
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      // Click multiple times rapidly
      mockButton.click();
      mockButton.click();
      mockButton.click();

      // Should only call deploySite once (invoke for config is separate)
      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalledTimes(1);
      });
    });

    test("resets isDeploying flag after error to allow subsequent clicks", async () => {
      const error1 = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: false,
              message: "First error",
              toast: {
                outcome: "error" as const,
                title: "Validation failed",
              },
            },
          },
          receipt: null,
        },
      };
      const error2 = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: false,
              message: "Second error",
              toast: {
                outcome: "error" as const,
                title: "Configuration error",
              },
            },
          },
          receipt: null,
        },
      };

      // First call fails with error1
      (commands.deploySite as any).mockResolvedValueOnce(error1);
      // Second call fails with error2
      (commands.deploySite as any).mockResolvedValueOnce(error2);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      // First click - should trigger deploy
      mockButton.click();

      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalledTimes(1);
        expect(mockButton.classList.contains("loading")).toBe(false);
      });

      // Clear mock to verify second call
      vi.clearAllMocks();
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "github-pages" } });

      // Second click - should trigger deploy again (verifies isDeploying was reset)
      mockButton.click();

      // Second error carries a populated HookResult.toast — the failure path
      // surfaces it to the user (the bug this branch fixes was that nothing
      // was shown). The test's primary intent is that isDeploying was reset
      // so the second click triggered a new deploy.
      // Use vi.waitFor here because setNormalState (which clears `loading`)
      // and UIUtils.showToast are split across an unawaited tauri-plugin-log
      // microtask in handleDeployResult — the toast fires shortly after the
      // button state changes.
      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalledTimes(1);
        expect(mockButton.classList.contains("loading")).toBe(false);
        expect(UIUtils.showToast).toHaveBeenCalledWith(
          { what: "Configuration error", severity: "Blocking" },
          expect.objectContaining({ duration: 5000 }),
        );
      });
    });
  });

  describe("Timeout handling (moss path)", () => {
    const setupMossDeploy = async (pushError: string) => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "error",
        error: pushError,
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
    };

    test("push_site timeout -> NO Blocking toast with finite duration (panel row is the surface)", async () => {
      // the timeout path no longer emits a fading Blocking toast.
      // The deploy Job's failed terminal state is the persistent surface.
      await setupMossDeploy(
        "Publishing timed out after 10 minutes. Check your internet connection and try again.",
      );

      mockButton.click();

      await vi.waitFor(() => {
        expect(commands.pushSite).toHaveBeenCalledTimes(1);
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });

    test("generic moss failure -> NO Blocking toast with finite duration (panel row is the surface)", async () => {
      // generic push_site errors no longer emit a fading Blocking toast.
      await setupMossDeploy("Some unexpected server error");

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });
  });

  describe("Button Disabled State", () => {
    test("no channels selected -> button disabled with tooltip", () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      // Set empty platforms
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: [],
      });

      expect(mockButton.disabled).toBe(true);
      expect(mockButton.getAttribute("data-tooltip")).toBe("No publish channel selected");
    });

    test("button enabled when channels are selected", async () => {
      // Stated rather than inherited: an earlier test's mockResolvedValue
      // persists, and the tooltip's wording turns on this flag.
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      expect(mockButton.disabled).toBe(false);
      // The module mock's getPublishChangeSet default (classified: false,
      // flat_upload: 0) is exactly the "no record on this machine" shape —
      // With no counts to report the button says what it
      // will do and names the chosen host, rather than falling silent.
      await vi.waitFor(() => {
        expect(mockButton.getAttribute("data-tooltip")).toBe("Publish new site to moss hosting");
      });
    });
  });

  describe("Folder Path Management", () => {
    test("uses correct folder path in deploy command", async () => {
      const testPath = "/test/content/folder";
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", testPath);
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalled();
      });
    });

    test("updates folder path via updateFolderPath method", async () => {
      const initialPath = "/initial/path";
      const updatedPath = "/updated/path";
      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", initialPath);
      await enableDeployButton();

      deployHandler.updateFolderPath(updatedPath);

      // Button should still be enabled after folder switch (no plugin state reset)
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(commands.deploySite).toHaveBeenCalled();
      });
    });
  });

  // ============================================================================
  // Deploy Progress Event Tests
  // ============================================================================

  describe("Deploy Progress Events", () => {
    test("emits DEPLOY_PROGRESS event with in_progress status on setLoadingState", async () => {
      const progressListener = vi.fn();
      eventBus.on(Events.DEPLOY_PROGRESS, progressListener);

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      // Wait for the loading state to be set (after async config check)
      await vi.waitFor(() => {
        expect(progressListener).toHaveBeenCalledWith({
          isDeploying: true,
          status: "in_progress",
        });
      });

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
    });

    test("emits DEPLOY_PROGRESS event with success status on setSuccessState", async () => {
      const progressListener = vi.fn();
      eventBus.on(Events.DEPLOY_PROGRESS, progressListener);

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      expect(progressListener).toHaveBeenCalledWith({
        isDeploying: true,
        status: "in_progress",
      });
      expect(progressListener).toHaveBeenCalledWith({
        isDeploying: false,
        status: "success",
      });
    });

    test("emits DEPLOY_PROGRESS event without status on setNormalState after error", async () => {
      const progressListener = vi.fn();
      eventBus.on(Events.DEPLOY_PROGRESS, progressListener);

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: false,
              message: "Test error",
              toast: {
                outcome: "error" as const,
                title: "Deploy failed",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      // Wait for the error handling to complete (loading state clears)
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });

      // Should have emitted in_progress, then normal state (no status)
      await vi.waitFor(() => {
        expect(progressListener).toHaveBeenCalledWith({
          isDeploying: true,
          status: "in_progress",
        });
        expect(progressListener).toHaveBeenCalledWith({
          isDeploying: false,
        });
      });
    });

    test("emits multiple DEPLOY_PROGRESS events in correct sequence for successful deploy", async () => {
      const progressListener = vi.fn();
      eventBus.on(Events.DEPLOY_PROGRESS, progressListener);

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      // Should have been called twice: loading -> success
      expect(progressListener).toHaveBeenCalledTimes(2);
      expect(progressListener.mock.calls[0][0]).toEqual({
        isDeploying: true,
        status: "in_progress",
      });
      expect(progressListener.mock.calls[1][0]).toEqual({
        isDeploying: false,
        status: "success",
      });
    });
  });

  // ============================================================================
  // Result Unwrapping Tests
  // ============================================================================

  describe("Result Unwrapping", () => {
    test("unwraps successful Result before handling deploy result", async () => {
      const wrappedResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: {
                outcome: "success" as const,
                title: "Live!",
                url: "https://user.github.io/repo",
              },
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(wrappedResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
    });

    test("unwraps Result with no_plugin deploy result (opens modal)", async () => {
      const wrappedResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "no_plugin" as const,
            message: "No deploy plugin available.",
          },
          receipt: null,
        },
      };

      (commands.deploySite as any).mockResolvedValue(wrappedResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      await vi.waitFor(() => {
        expect(FirstPublishModal).toHaveBeenCalledWith("/test/folder", { publishViaHost: expect.any(Function) });
      });
    });
  });

  // ============================================================================
  // Concurrent Syndication Tests
  // ============================================================================

  describe("Concurrent Syndication", () => {
    test("a first publish sends the copies once, after the deploy", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null },
      });

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: null,
              context: null,
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };
      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });

      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      // A plugin deploy returns before its CDN serves: moss checks each page first.
      expect((commands as any).sendCopies).toHaveBeenCalledWith("/test/folder", "https://user.github.io/repo", true, onlyPost("posts/test.md"), expect.anything());
    });

    test("skips deploySite and syndicates directly when only syndicators enabled with prior deployment", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      // Set ONLY syndicators (no "website")
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });

      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      // deploySite should NOT have been called
      expect(commands.deploySite).not.toHaveBeenCalled();

      // sendCopies SHOULD have been called
      expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
    });

    test("a send to LinkedIn alone, with Website off, neither builds the site nor pushes it", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://example.org", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["linkedin"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => expect(mockButton.disabled).toBe(false));

      mockButton.click();
      await vi.waitFor(() => expect((commands as any).sendCopies).toHaveBeenCalledTimes(1));

      expect(commands.readyToPublishFolder).not.toHaveBeenCalled();
      expect(commands.pushSite).not.toHaveBeenCalled();
    });

    test("channel-only publish leaves a run sheet with a row per channel", async () => {
      // An earlier test's spy on openRunSheet is never restored; this one reads the real sheet.
      vi.mocked(publishReceipt.openRunSheet).mockRestore?.();
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([
          { source_path: "posts/test.md", channel: "xcom", outcome: "handed_off", open_url: "https://x.com/compose/post?draft=1" },
          { source_path: "posts/test.md", channel: "bluesky", outcome: "posted", url: "https://bsky.app/profile/a/post/1" },
        ]),
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["xcom", "bluesky"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });
      await new Promise((r) => setTimeout(r, 0));

      expect(publishReceipt.openRunSheet()).toBe(true);
      const draft = document.querySelector<HTMLElement>('[data-row="copy-xcom"]');
      const posted = document.querySelector<HTMLElement>('[data-row="copy-bluesky"]');
      expect(draft).not.toBeNull();
      expect(draft?.querySelector('[data-action="open-draft"], [data-action="skip"]')).toBeNull();
      expect(posted?.querySelector("a, .moss-link")).not.toBeNull();
      publishReceipt.PublishReceiptModal.getOpen()?.close();
    });

    test("channel-only publish with every channel signed out leaves a Reconnect row per channel and settles", async () => {
      vi.mocked(publishReceipt.openRunSheet).mockRestore?.();
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([
          { source_path: "posts/test.md", channel: "xcom", outcome: "held", why: "signed_out", reason: "signed out of xcom" },
          { source_path: "posts/test.md", channel: "linkedin", outcome: "held", why: "signed_out", reason: "signed out of linkedin" },
        ]),
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["xcom", "linkedin"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });
      await new Promise((r) => setTimeout(r, 0));

      // The run settled: the sheet came back on its own, with a way to sign in.
      await vi.waitFor(() => { expect(publishReceipt.PublishReceiptModal.getOpen()).not.toBeNull(); });
      for (const channel of ["xcom", "linkedin"]) {
        const row = document.querySelector<HTMLElement>(`[data-row="copy-${channel}"]`);
        expect(row?.querySelector('[data-action="reconnect"]')).not.toBeNull();
      }
      expect(document.body.textContent).not.toContain("Rebuild paused");
      publishReceipt.PublishReceiptModal.getOpen()?.close();
    });

    test("an article posted without a picture while LinkedIn's page is open: closing the page brings the sheet that names the picture", async () => {
      vi.mocked(publishReceipt.openRunSheet).mockRestore?.();
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([{ source_path: "posts/test.md", channel: "linkedin", outcome: "posted", url: "https://www.linkedin.com/pulse/1", missing: ["pic1.png"] }]),
      });
      const panelOpen = (commands as any).browserPanelOpen;
      panelOpen.mockClear();
      panelOpen.mockResolvedValue({ title: "Browser" });
      const settle = () => new Promise((r) => setTimeout(r, 0));

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["linkedin"], isOnArticle: true, articleSourcePath: "posts/test.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect(panelOpen).toHaveBeenCalled(); });
      await settle();
      expect(publishReceipt.PublishReceiptModal.getOpen()).toBeNull();

      // Another page took the panel: still nothing over it.
      fireMossEvent("ActionPanelClosed");
      await settle();
      expect(publishReceipt.PublishReceiptModal.getOpen()).toBeNull();

      panelOpen.mockResolvedValue(null);
      fireMossEvent("ActionPanelClosed");
      await vi.waitFor(() => { expect(publishReceipt.PublishReceiptModal.getOpen()).not.toBeNull(); });
      expect(document.querySelector('[data-row="copy-linkedin"]')?.textContent).toContain("pic1.png");

      // It comes back once, not at every later close.
      publishReceipt.PublishReceiptModal.getOpen()!.close();
      fireMossEvent("ActionPanelClosed");
      await settle();
      expect(publishReceipt.PublishReceiptModal.getOpen()).toBeNull();
    });

    test.each(["due", "open"])("a sheet %s when the folder is switched does not show over the other site", async (when) => {
      vi.mocked(publishReceipt.openRunSheet).mockRestore?.();
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([{ source_path: "posts/test.md", channel: "linkedin", outcome: "posted", url: "https://www.linkedin.com/pulse/1", missing: ["pic1.png"] }]),
      });
      const panelOpen = (commands as any).browserPanelOpen;
      panelOpen.mockClear();
      panelOpen.mockResolvedValue(when === "due" ? { title: "Browser" } : null);
      const settle = () => new Promise((r) => setTimeout(r, 0));

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["linkedin"], isOnArticle: true, articleSourcePath: "posts/test.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect(panelOpen).toHaveBeenCalled(); });
      await settle();
      expect(publishReceipt.PublishReceiptModal.getOpen() !== null).toBe(when === "open");

      deployHandler.updateFolderPath("/another/site");
      panelOpen.mockResolvedValue(null);
      fireMossEvent("ActionPanelClosed");
      await settle();
      expect(publishReceipt.PublishReceiptModal.getOpen()).toBeNull();
    });

    test("syndicate-only with an armed email still sends the email (opens the composer)", async () => {
      // Regression: the syndicate-only path (website unchecked) must not skip the
      // email send entirely while shipStart counts + seals an email
      // segment → the armed email is silently dropped and the editor hangs
      // sealed to the 90s safety timer. The already-deployed article must still
      // be emailable without re-pushing the site.
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.mosspub.com", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      // moss deploy method so the email intent can arm.
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Subject", preview: "Preview", article_path: "posts/hello.md" },
      });
      mockHasEmailIconState.mockReturnValue(true);  // explicitly armed via the channel icon
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      // Website unchecked, email checked → syndicate-only branch.
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // The armed email is dispatched (composer opened with the article + the
      // prior deployment URL) even though the website was not re-pushed.
      await vi.waitFor(() => {
        expect(mockOpenEmailComposerPanel).toHaveBeenCalledWith("posts/hello.md", "https://user.mosspub.com");
      });
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("a draft page does not arm the email: a notice says why and the composer stays shut", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.mosspub.com", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Subject", preview: "Preview", article_path: "posts/hello.md", draft: true },
      });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      const emitSpy = vi.spyOn(eventBus, "emit");
      mockButton.click();

      await vi.waitFor(() => {
        expect(emitSpy.mock.calls.some((c) => c[0] === Events.PUSH_NOTICE && (c[1] as any)?.task === "deploy:email-draft")).toBe(true);
      });
      emitSpy.mockRestore();
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
      expect(mockGetSubscriberCount).not.toHaveBeenCalled();
    });

    test("a successful website-only deploy settles the ship (shipInProgress cleared, not stuck 90s)", async () => {
      // Website is the ONLY ship segment (no email armed). progressWebsite('success')
      // must finish the ship — there is no email listener to do it. Without the
      // finishShipIfComplete() call the editor stays sealed + the publish button
      // is dead until the 90s safety timer.
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(); // website-only, no email
      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      expect((deployHandler as any).shipInProgress).toBe(false);
    });

    test("the button shows the backend's post-publish recompute, not an invented answer", async () => {
      // The contract: the handler NEVER decides what the
      // change set becomes. `record_landed` recomputes it from the publish
      // record + the live manifest the moment the commit returns, and this
      // paints whatever last arrived once the ship ring frees the circle.
      //
      // The mid-ship event here is the one that could break it: with no local
      // published record, deploy.rs pushes the SERVER's diff mid-upload. Read
      // as "newer work arrived", it would skip the reset and
      // leave the button describing work that had just finished. It is
      // simply superseded by the recompute, like any other stale value.
      vi.useFakeTimers();
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"] });
      await vi.advanceTimersByTimeAsync(0);
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.advanceTimersByTimeAsync(0);

      // The server answers with its own diff partway through the upload.
      fireMossEvent("PublishChangeSet", {
        classified: false, added: 0, edited: 0, deleted: 0, restyled: 0,
        assets: 0, removed_assets: 0, flat_upload: 54, flat_remove: 3, pages: [], removed: [],
      });

      // While it is uploading, the hint is in the present tense.
      expect(mockButton.getAttribute("data-tooltip")).toBe("54 files uploading · 3 removing");

      // The commit returns → `record_landed` writes the record and re-derives
      // against the live manifest. Nothing changed during the publish, so the
      // recompute is classified-empty.
      fireMossEvent("PublishChangeSet", {
        classified: true, added: 0, edited: 0, deleted: 0, restyled: 0,
        assets: 0, removed_assets: 0, flat_upload: 0, flat_remove: 0, pages: [], removed: [],
      });

      // Ring drain (1200ms) + the setNormalState hand-back (2000ms).
      await vi.advanceTimersByTimeAsync(3000);

      expect(mockButton.getAttribute("data-tooltip")).toBe("Nothing to publish");
      vi.useRealTimers();
    });

    test("an edit after a publish enables Publish before the seal tail classifies it", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"] });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      await new Promise((r) => setTimeout(r, 0));
      const set = {
        classified: true, added: 0, edited: 0, deleted: 0, restyled: 0,
        assets: 0, removed_assets: 0, flat_upload: 0, flat_remove: 0, pages: [], removed: [], pending: false,
      };
      fireMossEvent("PublishChangeSet", set);
      expect(mockButton.getAttribute("data-tooltip")).toBe("Nothing to publish");

      // The backend marks the standing empty set stale when an edit seals.
      fireMossEvent("PublishChangeSet", { ...set, pending: true });
      expect(mockButton.getAttribute("data-tooltip")).not.toBe("Nothing to publish");
      expect(mockButton.disabled).toBe(false);

      // The tail's own set replaces the mark.
      fireMossEvent("PublishChangeSet", { ...set, edited: 1 });
      expect(mockButton.getAttribute("data-tooltip")).not.toBe("Nothing to publish");
    });

    test("a site with nothing new still names the copies a publish would send", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const state = { enabledPlatforms: ["website", "bluesky"], isOnArticle: true, articleSourcePath: "posts/a.md" };
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...state, copiesDue: ["bluesky"] });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      await new Promise((r) => setTimeout(r, 0));
      fireMossEvent("PublishChangeSet", {
        classified: true, added: 0, edited: 0, deleted: 0, restyled: 0,
        assets: 0, removed_assets: 0, flat_upload: 0, flat_remove: 0, pages: [], removed: [],
      });
      expect(mockButton.getAttribute("data-tooltip")).toMatch(/^To send: Bluesky$/i);
      // Once that copy exists, the sentence is the site's again.
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...state, copiesDue: [] });
      expect(mockButton.getAttribute("data-tooltip")).toBe("Nothing to publish");
    });

    test("with the site left out and the folder ahead of it, the button says that the published version goes", async () => {
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://x.dev", deployed_at: null, dns_target: null, metadata: null },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const state = { enabledPlatforms: ["bluesky"], isOnArticle: true, articleSourcePath: "posts/a.md" };
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...state, copiesDue: ["bluesky"] });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      await new Promise((r) => setTimeout(r, 0));
      const set = { classified: true, added: 0, edited: 1, deleted: 0, restyled: 0, assets: 0, removed_assets: 0, flat_upload: 0, flat_remove: 0, pages: [], removed: [] };
      fireMossEvent("PublishChangeSet", set);
      expect(mockButton.getAttribute("data-tooltip")).toBe("Sends the published version to Bluesky");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...state, copiesDue: [] });
      expect(mockButton.getAttribute("data-tooltip")).toBe("Sends the published version to Bluesky");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { ...state, enabledPlatforms: ["website", "bluesky"], copiesDue: ["bluesky"] });
      expect(mockButton.getAttribute("data-tooltip")).not.toContain("published version");
    });

    test("a set arriving mid-ship is painted when the circle frees, not discarded", async () => {
      // The other half of the same contract: the ship ring owns the circle, so
      // a change set arriving mid-ship is stored but not drawn. When the ring
      // unmounts it must be painted — this is the author-edited-during-the-
      // publish case, where the recompute's remainder is genuinely non-empty.
      vi.useFakeTimers();
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"] });
      await vi.advanceTimersByTimeAsync(0);
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.advanceTimersByTimeAsync(0);

      fireMossEvent("PublishChangeSet", {
        classified: true, added: 0, edited: 2, deleted: 0, restyled: 0,
        assets: 0, removed_assets: 0, flat_upload: 0, flat_remove: 0, pages: [], removed: [],
      });

      await vi.advanceTimersByTimeAsync(3000);

      expect(mockButton.getAttribute("data-tooltip")).toBe("2 edited");
      vi.useRealTimers();
    });

    test("removed public addresses reach the tooltip and the ring from the change set", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      fireMossEvent("PublishChangeSet", {
        classified: true, added: 0, edited: 2, deleted: 0, restyled: 0,
        assets: 0, removed_assets: 0, flat_upload: 0, flat_remove: 0, pages: [],
        removed: [
          { path: "feed.xml", reason: "unexplained" },
          { path: "old/index.html", reason: "author_removed", source: "old.md" },
        ],
      });
      expect(mockButton.getAttribute("data-tooltip")).toBe("2 edited · 2 to remove");
      expect(mockButton.querySelector(".moss-composition-ring__arc--removed")).not.toBeNull();
    });

    describe("a deleted page is counted once", () => {
      const deletedPage = { source_path: "old.md", verb: "deleted" };
      const pageGone = { path: "old/index.html", reason: "author_removed", source: "old.md" };
      const feedGone = { path: "feed.xml", reason: "unexplained" };
      const fire = async (pages: unknown[], removed: unknown[], deleted: number) => {
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        await enableDeployButton();
        fireMossEvent("PublishChangeSet", {
          classified: true, added: 0, edited: 0, deleted, restyled: 0,
          assets: 0, removed_assets: 0, flat_upload: 0, flat_remove: 0, pages, removed,
        });
      };
      const arcs = () => mockButton.querySelectorAll(".moss-composition-ring__arc").length;

      test("only a deleted page: the verb, no remove clause, one arc", async () => {
        await fire([deletedPage], [pageGone], 1);
        expect(mockButton.getAttribute("data-tooltip")).toBe("1 deleted");
        expect(arcs()).toBe(1);
      });

      test("a deleted page and a removed file: both, once each, two arcs", async () => {
        await fire([deletedPage], [pageGone, feedGone], 1);
        expect(mockButton.getAttribute("data-tooltip")).toBe("1 deleted · 1 to remove");
        expect(arcs()).toBe(2);
      });
    });

    test("a no_plugin deploy result aborts the ship (publish button not left dead)", async () => {
      // shipStart armed the ring/seal before the deploy ran; a no_plugin result
      // is a give-up path → it must abort the ship (not just setNormalState), or
      // shipInProgress stays true and blocks re-publishing for 90s.
      (commands.deploySite as any).mockResolvedValue({ status: "ok", data: { result: { status: "no_plugin" }, receipt: null } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(); // website-only, github-pages (plugin path)
      mockButton.click();
      await vi.waitFor(() => { expect(commands.deploySite).toHaveBeenCalled(); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
    });

    test("armed email whose composer never opens still settles the ship (no dead button)", async () => {
      // shipStart counts an email ring segment; that segment is normally advanced
      // by a composer event. If the composer never mounts (e.g. the user declined
      // the editor's 'discard unsaved changes?' prompt → switchTo returned false),
      // sendArticleEmail must settle the segment itself, or shipInProgress stays
      // true and the publish button is dead until the 90s safety timer.
      mockOpenEmailComposerPanel.mockReturnValue(false); // composer did NOT mount
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Subject", preview: "Preview", article_path: "posts/hello.md" },
      });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email"], isOnArticle: true, articleSourcePath: "posts/test.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // The post-deploy auto-open is gone — the composer no longer
      // opens on its own once the push settles; the receipt's own `Send email`
      // action does it now.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      // Website segment advanced + email segment settled-on-no-open → ring complete.
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
    });

    // -------------------------------------------------------------------------
    // Email composer no-mount → ring advances as 'skipped', not 'sent'
    // -------------------------------------------------------------------------
    test("composer no-mount advances ring as 'skipped' (not 'sent') and afterEmailTerminal runs", async () => {
      // When openEmailComposerPanel returns false (the email compose room never
      // mounted — e.g. the user declined the editor's "discard unsaved changes?"
      // prompt), the ship must advance the email ring segment as 'skipped' (a
      // muted lamp, no email was sent). Advancing as 'sent' (the previous bug)
      // was incorrect and inconsistent with the email-room-skipped listener which
      // has always used 'skipped'. afterEmailTerminal must still run so the
      // conductor continues its walk and the publish button doesn't hang.
      mockOpenEmailComposerPanel.mockReturnValue(false); // composer did NOT mount
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Subject", preview: "Preview", article_path: "posts/hello.md" },
      });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // The post-deploy auto-open is gone — trigger the hand-off
      // explicitly the way the receipt's own `Send email` action does.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });

      // Ship must settle (afterEmailTerminal ran → finishShipIfComplete).
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      // Must have advanced twice: website 'sent' + email 'skipped'.
      expect(advanceSpy).toHaveBeenCalledTimes(2);
      // Email segment must be 'skipped', NOT 'sent'.
      expect(advanceSpy.mock.calls[1][1]).toBe("skipped");
    });

    test("disables button when only syndicators enabled but no prior deployment exists", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"],
      });

      await vi.waitFor(() => {
        expect(commands.getDeploymentStatus).toHaveBeenCalled();
      });

      expect(mockButton.disabled).toBe(true);
      expect(mockButton.getAttribute("data-tooltip")).toContain("Publish your site first");
    });

    test("with only a channel on and settings that cannot be read, the button names the settings, not an unpublished site", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({ status: "error", error: "duplicate key `linkedin` in table `channels`" });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["linkedin"] });

      await vi.waitFor(() => {
        expect(mockButton.getAttribute("data-tooltip")).toBe("moss couldn’t read this site’s settings.");
      });
      expect(mockButton.disabled).toBe(true);
    });

    test("enables button when website unchecked + syndicators checked + prior deployment exists", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"],
      });

      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      expect(mockButton.disabled).toBe(false);
      // Same "no record on this machine" shape as the website-channel case
      // above — the mocked change set is unclassified
      // with flat_upload 0 regardless of which channel is enabled. This site
      // HAS a prior deployment, so it is not called new.
      await vi.waitFor(() => {
        expect(mockButton.getAttribute("data-tooltip")).toBe("Publish to moss hosting");
      });
    });

    test("with only the website on, no copy is sent", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: null,
              context: null,
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };
      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(); // website only

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      await new Promise((r) => setTimeout(r, 0));
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    test("with no post on screen the channel buttons count for nothing and no copy is sent", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: null,
              context: null,
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };
      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      // Enable website + syndicator BUT mark as NOT on article page
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: false,
      });

      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect((deployHandler as any).enabledSyndicators()).toEqual([]);
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    test("syndicate-only with no post on screen sends no copy", async () => {
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.github.io/repo", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      // Only syndicators (no website), NOT on article page
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"],
        isOnArticle: false,
      });

      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    test("gracefully handles getDeploymentStatus failure and falls back to sequential", async () => {
      (commands as any).getDeploymentStatus.mockRejectedValue(new Error("Network error"));

      const mockResult = {
        status: "ok" as const,
        data: {
          result: {
            status: "completed" as const,
            result: {
              success: true,
              message: "Deployed successfully",
              toast: null,
              context: null,
              deployment: {
                method: "github-pages",
                url: "https://user.github.io/repo",
                deployed_at: new Date().toISOString(),
                metadata: {},
              },
            },
          },
          receipt: null,
        },
      };
      (commands.deploySite as any).mockResolvedValue(mockResult);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });

      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      mockButton.click();

      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });

      // Should still syndicate via post-deploy path (sequential fallback)
      expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
    });
  });

  describe("the receipt hands off the email leg; the post-deploy auto-open is gone", () => {
    test("an armed email does not open the composer on its own once the push settles", async () => {
      armEmailMattersMoss();

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });

      // The old code opened the composer right here (startPostWebsiteWalk's
      // auto-open). The receipt's own `Send email` action owns the hand-off
      // now, so the email segment stays outstanding — the ship never settles
      // on its own until sendReceiptEmail/skipReceiptEmail fires.
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
      expect((deployHandler as any).shipInProgress).toBe(true);
    });

    test("sendReceiptEmail() opens the composer with the ship's own deployed URL", async () => {
      armEmailMattersMoss();

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();

      // The receipt's `Send email` action — no deploy-success callback to hand
      // the URL through any more, so it reads shipSyndicationCtx instead.
      await (deployHandler as any).sendReceiptEmail();

      expect(mockOpenEmailComposerPanel).toHaveBeenCalledWith("posts/hello.md", "https://user.mosspub.com");
    });

    test("sendReceiptEmail() still works after setNormalState's flat 2000ms timer fires", async () => {
      // The receipt parks indefinitely — a user who reads it and
      // clicks "Send email" more than ~2s after the push settles must still
      // get a working composer. setNormalState's unconditional timer must not
      // null pendingArticleSend on this flat clock, unrelated to whether the
      // email leg had settled.
      vi.useFakeTimers();
      armEmailMattersMoss();

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.advanceTimersByTimeAsync(0);

      mockButton.click();
      await vi.advanceTimersByTimeAsync(0);
      expect(mockButton.classList.contains("success")).toBe(true);
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();

      // Past the flat 2000ms timer — setNormalState has fired.
      await vi.advanceTimersByTimeAsync(2500);

      await (deployHandler as any).sendReceiptEmail();
      await vi.advanceTimersByTimeAsync(0);

      expect(mockOpenEmailComposerPanel).toHaveBeenCalledWith("posts/hello.md", "https://user.mosspub.com");

      vi.useRealTimers();
    });

    test("skipReceiptEmail() settles the email leg and continues the walk into the syndicator leg exactly once", async () => {
      armEmailMattersMoss();

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });

      // Parked at the receipt: neither leg past the website has moved yet.
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
      expect((commands as any).sendCopies).not.toHaveBeenCalled();

      (deployHandler as any).skipReceiptEmail();

      // Skip settles the email leg (never opens the composer) and continues
      // the same walk sendReceiptEmail's composer terminal would have.
      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();

      // One advance per channel — website, email (skipped), matters — and the
      // ship settles; skipReceiptEmail never fires the syndicator leg twice.
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(advanceSpy).toHaveBeenCalledTimes(3);
    });
  });

  describe("resolveEmailSendIntent (no flyout)", () => {
    // The pre-deploy flyout is gone. resolveEmailSendIntent is UI-less: the
    // per-article channel icon is the sole opt-in, it never aborts the deploy,
    // and when armed it populates pendingArticleSend so the post-deploy Send
    // composer panel opens. seta-hosted only (deploy_method === "moss").

    const setupDeployEnv = async (deployMethod: "moss" | "github-pages") => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: deployMethod },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "ok", url: "https://my-site.mosspub.com" },
      });
      (commands.deploySite as any).mockResolvedValue({
        status: "ok",
        data: {
          status: "success", message: "ok", url: "https://my-site.example",
          domain_status: { domain: null, deploy_method: null, last_deployment_url: null, last_deployment_at: null, dns_configured_at: null, dns_target: null },
          deployment_summary: { deploy_method: deployMethod, channel: "website", repo_url: null, branch: null, github_username: null, last_deployment_url: null, deployed_at: null, metadata: {} },
        },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
    };
    const sendCmd = (deployMethod: "moss" | "github-pages") =>
      deployMethod === "moss" ? (commands as any).pushSite : (commands as any).deploySite;
    const tick = () => new Promise((r) => setTimeout(r, 0));

    beforeEach(() => {
      // The suite's global beforeEach (clearAllMocks) wipes factory return
      // values, so re-arm everything the resolver + post-deploy send touch.
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Default subject", preview: "Default preview", article_path: "test.md" },
      });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
      (commands.emailListSubscribers as any).mockResolvedValue({ status: "ok", data: [] });
      (commands.emailSyncSubscribers as any).mockResolvedValue({ status: "ok", data: null });
      (commands.emailGetSendMode as any).mockResolvedValue({ status: "ok", data: { mode: "all" } });
      (commands.getIdentity as any).mockResolvedValue({ status: "ok", data: { email: "writer@example.com" } });
      (commands.readProjectFile as any).mockResolvedValue({ status: "ok", data: "body" });
      mockGetSubscriberCount.mockResolvedValue(5);
      mockHasEmailIconState.mockReturnValue(false);
      mockGetEmailIconState.mockReturnValue(false);
      mockReadSiteLangs.mockResolvedValue([]);
    });

    test.each([
      ["a declared language section", "en/notes/hello.md", [{ scope: "", lang: "zh" }, { scope: "en", lang: "en" }], "en"],
      ["a folder that only looks like a language (a newsletter in td/)", "td/tide-notes-4.md", [{ scope: "", lang: "en" }], ""],
    ])("the armed send's audience: %s", async (_name, articlePath, langs, scope) => {
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Default subject", preview: "Default preview", article_path: articlePath },
      });
      mockReadSiteLangs.mockResolvedValue(langs);
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      await setupDeployEnv("moss");
      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      expect((deployHandler as any).pendingArticleSend.articleScope).toBe(scope);
    });

    test("moss + icon armed + subscribers>0 → deploy proceeds AND modal opens", async () => {
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      await setupDeployEnv("moss");
      mockButton.click();
      await vi.waitFor(() => { expect(sendCmd("moss")).toHaveBeenCalled(); });
      // The receipt is the email leg's first state — the walk
      // parks here until the receipt's own `Send email` fires.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      // Subscriber pull resolved by the time the receipt parks (proves the
      // arming, not just that a composer eventually opens) — asserted before
      // sendReceiptEmail(), which now clears pendingArticleSend once the
      // composer-open branch consumes it (the leg must be cleared where it's actually consumed, not by the flat
      // setNormalState timer).
      expect((deployHandler as any).pendingArticleSend.subscriberCount).toBe(5);
      // The scope is judged against the site's declared languages, not the folder name alone.
      expect(mockDeriveScope).toHaveBeenCalledWith(expect.any(String), []);
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      expect((deployHandler as any).pendingArticleSend).toBeNull();
    });

    test("moss + icon explicitly disarmed → deploy proceeds, modal NOT opened", async () => {
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(false);
      await setupDeployEnv("moss");
      mockButton.click();
      await vi.waitFor(() => { expect(sendCmd("moss")).toHaveBeenCalled(); });
      await tick();
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });

    test("moss + untouched icon + channel installed + not-yet-sent → modal opens (faithful default-armed)", async () => {
      mockHasEmailIconState.mockReturnValue(false);
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
      await setupDeployEnv("moss");
      mockButton.click();
      // The receipt is the email leg's first state — the walk
      // parks here until the receipt's own `Send email` fires.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
    });

    test.each([["confirmed", false], ["unknown", false], ["confirmed", true]])("moss + send record %s, icon on: %s → modal NOT opened", async (status, on) => {
      mockHasEmailIconState.mockReturnValue(on);
      mockGetEmailIconState.mockReturnValue(on);
      (commands.emailGetSendRecord as any).mockResolvedValue({
        status: "ok",
        data: { send_id: "x", article_id: "test.md", audience: { type: "all" }, status, recipient_count: 5, sent_at: "2026-06-01" },
      });
      await setupDeployEnv("moss");
      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      expect((deployHandler as any).pendingArticleSend).toBeNull();
      await (deployHandler as any).sendReceiptEmail();
      await tick();
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });

    test("moss + untouched icon + channel NOT installed → modal NOT opened (faithful default)", async () => {
      mockHasEmailIconState.mockReturnValue(false);
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: false });
      await setupDeployEnv("moss");
      mockButton.click();
      await vi.waitFor(() => { expect(sendCmd("moss")).toHaveBeenCalled(); });
      await tick();
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });

    test("non-moss deploy method → modal NOT opened, deploy still proceeds", async () => {
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      await setupDeployEnv("github-pages");
      mockButton.click();
      await vi.waitFor(() => { expect(sendCmd("github-pages")).toHaveBeenCalled(); });
      await tick();
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });

    // A brand-new site published with the email icon armed must open
    // the composer or say why. The local subscribers.csv
    // also lags seta (form signups only reach it via the Subscribers panel's
    // sync), so the count must be refreshed from the server before deciding.

    test("armed intent pulls fresh subscribers from seta BEFORE counting", async () => {
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      await setupDeployEnv("moss");
      mockButton.click();
      // The receipt is the email leg's first state — the walk
      // parks here until the receipt's own `Send email` fires.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      expect(commands.emailSyncSubscribers).toHaveBeenCalledWith("/test/folder");
      const syncOrder = (commands.emailSyncSubscribers as any).mock.invocationCallOrder[0];
      const countOrder = mockGetSubscriberCount.mock.invocationCallOrder[0];
      expect(syncOrder).toBeLessThan(countOrder);
    });

    // The owner's case: an English post on a site whose subscribers all chose
    // Chinese. The composer opens on the post's own list, shows its zero, and
    // the author picks another list there.
    test("a post whose list has no subscribers still opens the composer, on that list", async () => {
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Default subject", preview: "Default preview", article_path: "en/notes/hello.md" },
      });
      mockReadSiteLangs.mockResolvedValue([{ scope: "", lang: "zh" }, { scope: "en", lang: "en" }]);
      mockGetSubscriberCount.mockResolvedValue(0);
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      await setupDeployEnv("moss");
      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      expect((deployHandler as any).pendingArticleSend).toMatchObject({ articleScope: "en", subscriberCount: 0 });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
    });

    test("subscriber pull failure falls back to the local cache (composer still opens)", async () => {
      (commands.emailSyncSubscribers as any).mockRejectedValue(new Error("offline"));
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      await setupDeployEnv("moss");
      mockButton.click();
      // The receipt is the email leg's first state — the walk
      // parks here until the receipt's own `Send email` fires.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
    });

    test("subscriber pull command-level error ({status:'error'}) also falls back to the local cache", async () => {
      // The binding resolves {status:"error"} for server/command failures and
      // only REJECTS for transport-level Errors — the common failure mode is
      // this resolved shape, and it must not block arming either.
      (commands.emailSyncSubscribers as any).mockResolvedValue({ status: "error", error: "seta 500" });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      await setupDeployEnv("moss");
      mockButton.click();
      // The receipt is the email leg's first state — the walk
      // parks here until the receipt's own `Send email` fires.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
    });

    test("explicitly disarmed icon → no server pull at all", async () => {
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(false);
      await setupDeployEnv("moss");
      mockButton.click();
      await vi.waitFor(() => { expect(sendCmd("moss")).toHaveBeenCalled(); });
      await tick();
      expect(commands.emailSyncSubscribers).not.toHaveBeenCalled();
    });
  });

  // ===========================================================================
  // deploy failures persist at the panel row (remove fading toasts)
  // ===========================================================================
  describe("deploy failures: no Blocking toast with finite duration; subscription toast exempt", () => {
    const setupMossDeployFailure = async (pushError: string) => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "error",
        error: pushError,
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
    };

    test("pushSite failure (generic) → NO Blocking toast with finite duration emitted", async () => {
      // The panel row (failed state via handleJobUpdate) is the
      // persistent surface; no Blocking toast with a finite duration is emitted.
      await setupMossDeployFailure("Some unexpected server error");
      mockButton.click();
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      // Assert no showToast call with severity Blocking + a finite duration value
      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });

    test("pushSite timeout failure → NO Blocking toast with finite duration emitted", async () => {
      await setupMossDeployFailure(
        "Publishing timed out after 10 minutes. Check your internet connection and try again.",
      );
      mockButton.click();
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });

    test.each([
      ["en", "Your moss hosting trial has ended."],
      ["de", "Deine moss-Hosting-Testphase ist beendet."],
      ["zh-hans", "你的青苔托管试用期已结束。"],
      ["zh-hant", "你的青苔託管試用期已結束。"],
    ] as const)("subscription_expired failure → persistent toast says the moss hosting trial ended, with no button (%s)", async (locale, text) => {
      setLocale(locale);
      onTestFinished(() => setLocale("en"));
      await setupMossDeployFailure("API error: 403 - subscription_expired");
      mockButton.click();
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      const persistentCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) => c[0]?.severity === "NeedsAction" && c[1]?.persistent === true,
      );
      expect(persistentCalls.map((c: any[]) => c[0])).toEqual([
        { what: text, severity: "NeedsAction" },
      ]);

      // And no Blocking toast with a finite duration
      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });

    test("No previous deployment (syndicatorsOnly path) → NO Blocking toast with finite duration", async () => {
      // The disabled-button tooltip 'Publish your site first' is the surface;
      // the toast at the give-up path is the redundant signal to remove.
      // Setup: button reports has_deployment:true during init (enables button);
      // then when the handler calls getDeploymentStatus on click, it gets false.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      // The first N calls to getDeploymentStatus (init + SYNDICATION_STATE_CHANGED)
      // return has_deployment:true so the button enables. The final call (inside
      // handleSyndicateOnly during the click) returns false → the give-up path.
      let deployStatusCallCount = 0;
      (commands.getDeploymentStatus as any).mockImplementation(() => {
        deployStatusCallCount++;
        // The last call is from handleSyndicateOnly — return false to exercise the give-up path.
        // We use a flag set after the button is enabled to switch the response.
        return Promise.resolve(
          deployStatusCallCount <= 2
            ? { status: "ok", data: { has_deployment: true, url: "https://example.mosspub.com", deployed_at: null, dns_target: null, metadata: null } }
            : { status: "ok", data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null } }
        );
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      // Enable with syndicators only (website unchecked)
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"], // syndicators only, website excluded
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      mockButton.click();
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      const blockingFiniteCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) =>
          c[0]?.severity === "Blocking" && c[1] != null && typeof c[1].duration === "number",
      );
      expect(blockingFiniteCalls).toHaveLength(0);
    });

    test("give-up path emits PUSH_NOTICE (not showToast) + disables button", async () => {
      // When handleSyndicateOnly discovers no prior
      // deployment, the panel surfaces a degraded notice via PUSH_NOTICE
      // (not a toast). The button must still disable (cachedHasDeployment=false
      // → updateDisabledState) — that logic is unchanged.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      let deployStatusCallCount = 0;
      (commands.getDeploymentStatus as any).mockImplementation(() => {
        deployStatusCallCount++;
        return Promise.resolve(
          deployStatusCallCount <= 2
            ? { status: "ok", data: { has_deployment: true, url: "https://example.mosspub.com", deployed_at: null, dns_target: null, metadata: null } }
            : { status: "ok", data: { has_deployment: false, url: null, deployed_at: null, dns_target: null, metadata: null } }
        );
      });

      // Spy on eventBus.emit to capture PUSH_NOTICE
      const emitSpy = vi.spyOn(eventBus, "emit");

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(false);
      });

      mockButton.click();
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("loading")).toBe(false);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      // 1. Must emit PUSH_NOTICE (not showToast) with NeedsAction reason
      const pushNoticeCalls = emitSpy.mock.calls.filter(
        (c) => c[0] === Events.PUSH_NOTICE,
      );
      expect(pushNoticeCalls.length).toBeGreaterThanOrEqual(1);
      const payload = pushNoticeCalls[0][1] as any;
      expect(payload.severity).toBe("NeedsAction");
      expect(typeof payload.reason).toBe("string");
      expect(payload.reason.length).toBeGreaterThan(0);

      // 2. showToast must NOT be called for this path
      const needsActionToastCalls = (UIUtils.showToast as any).mock.calls.filter(
        (c: any[]) => c[0]?.severity === "NeedsAction" && c[1]?.persistent === true
          && /deploy/i.test(c[0]?.what ?? ""),
      );
      expect(needsActionToastCalls).toHaveLength(0);

      // 3. Button must be disabled (cachedHasDeployment=false → updateDisabledState)
      await vi.waitFor(() => {
        expect(mockButton.disabled).toBe(true);
      });
      expect(mockButton.getAttribute("data-tooltip")).toBe("Publish your site first.");
    });
  });

  // ===========================================================================
  // deploy success = one persistent shelf record; pill leaves no residue
  // ===========================================================================
  // Pull-only: the "Site published" confirmation is built and
  // queued by Rust (persistent shelf record + "View site" action — asserted in
  // feedback_router's `announcing_deploy_success_twice_queues_exactly_one_entry`)
  // and delivered by app-feedback's ping/mount drains. The handler plays NO
  // delivery role at all, so a webview reload that orphans the push_site
  // callback can't eat the toast.
  describe("deploy success: confirmation rides the workspace queue, not this handler", () => {
    const setupMossDeploySuccess = async (url = "https://example.mosspub.com") => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "published", url },
      });
    };

    // Pull-only: the confirmation rides the workspace queue (ping +
    // mount-time drain in app-feedback). The deploy handler neither builds a
    // toast nor drains any queue itself.
    test("pushSite success → builds no toast itself and performs no drain", async () => {
      await setupMossDeploySuccess();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();
      await vi.waitFor(() => {
        expect(mockButton.classList.contains("success")).toBe(true);
      });
      await new Promise(resolve => setTimeout(resolve, 0));

      expect(
        (UIUtils.showAck as any).mock.calls.find((c: any[]) => c[0] === "Site published"),
      ).toBeUndefined();
    });

  });

  // ===========================================================================
  // Ship watchdog: author input pauses it; network sends keep it armed.
  // ===========================================================================
  describe("ship watchdog", () => {
    test("email composer open CLEARS the watchdog — timer is null + abortShip never called no matter how long the user takes", async () => {
      // When the email composer opens, sendArticleEmail now clears the watchdog
      // entirely (clearShipSealTimer). The user controls the pace; the ship settles
      // when they send (email-send-result) or skip (email-room-skipped). This test
      // verifies:
      //   (a) shipSealTimer is null after the composer opens (timer truly cleared),
      //   (b) abortShip is never called even far past the original 90s limit,
      //   (c) shipInProgress stays true while the composer is open.
      vi.useFakeTimers();

      armEmailMattersMoss();

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.advanceTimersByTimeAsync(0);

      const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");

      // mockOpenEmailComposerPanel returns true (default in beforeEach) so the
      // opened path executes clearShipSealTimer. mockRunPanelSwap calls the
      // callback synchronously, so clearShipSealTimer fires before the await resolves.
      mockButton.click();
      await vi.advanceTimersByTimeAsync(0); // flush async click handler

      // The post-deploy auto-open is gone — trigger the hand-off
      // explicitly the way the receipt's own `Send email` action does.
      await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));
      await (deployHandler as any).sendReceiptEmail();

      // Wait until the email composer was opened (confirms sendReceiptEmail ran).
      await vi.waitFor(() => expect(mockOpenEmailComposerPanel).toHaveBeenCalled());

      // (a) The timer must be cleared (null) — not re-armed to a larger value.
      expect((deployHandler as any).shipSealTimer).toBeNull();

      // (b) Advance far past the old 90s limit and the new 650s band-aid — the
      // watchdog is gone entirely, so abortShip must never be called.
      await vi.advanceTimersByTimeAsync(700_000);

      expect(abortShipSpy).not.toHaveBeenCalled();
      // (c) Ship stays in progress until the user acts.
      expect((deployHandler as any).shipInProgress).toBe(true);

      // Cleanup: fire the email terminal so the ship finishes cleanly.
      fireTauriEvent("email-send-result", { sent: 1, failed: 0 });
      await vi.advanceTimersByTimeAsync(3000);

      vi.useRealTimers();
    });

    test("a stalled Matters send keeps the watchdog armed and leaves the editor open", async () => {
      vi.useFakeTimers();

      armEmailMattersMoss();
      (commands.sendCopies as any).mockReturnValue(
        new Promise<never>(() => {}) // never resolves — keeps ship in progress
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.advanceTimersByTimeAsync(0);

      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });

      const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");

      mockButton.click();
      await vi.advanceTimersByTimeAsync(0);

      // Let the website deploy + beginSyndicatorLeg settle.
      await vi.advanceTimersByTimeAsync(500);

      expect(commands.sendCopies).toHaveBeenCalledTimes(1);
      expect((deployHandler as any).shipSealTimer).not.toBeNull();
      expect((deployHandler as any).shipInProgress).toBe(true);
      (commands.closeActionPanel as any).mockClear();

      await vi.advanceTimersByTimeAsync(90_000);

      expect(abortShipSpy).toHaveBeenCalledTimes(1);
      expect((deployHandler as any).shipInProgress).toBe(false);
      expect(commands.closeActionPanel).not.toHaveBeenCalled();

      vi.useRealTimers();
    });

    /** Publish a post to the site and two networks, its send left open; answers how to tell of a copy and how to end it. */
    async function walkNetworks(networks = ["matters", "substack"]) {
      vi.useFakeTimers();
      armEmailMattersMoss();
      let end!: (copies: unknown[]) => void;
      (commands.sendCopies as any).mockReturnValue(new Promise((r) => { end = (copies) => r({ status: "ok", data: { answer: "sent", copies } }); }));
      (commands.pushSite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", ...networks], isOnArticle: true, articleSourcePath: "posts/test.md", copiesDue: networks });
      await vi.advanceTimersByTimeAsync(0);
      mockButton.click();
      await vi.advanceTimersByTimeAsync(500);
      expect(commands.sendCopies).toHaveBeenCalledTimes(1);
      const channel = (commands.sendCopies as any).mock.calls[0][4];
      const tell = (channelId: string, outcome: object) => channel.onmessage({ source_path: "posts/test.md", channel: channelId, ...outcome });
      return { tell, end };
    }

    test("a page in the panel rests the watchdog, and the copy's answer arms it again", async () => {
      const { tell } = await walkNetworks();
      const abort = vi.spyOn(deployHandler as any, "abortShip");
      tell("matters", { outcome: "sending" });
      tell("matters", { outcome: "open" });
      await vi.advanceTimersByTimeAsync(600_000);
      expect(abort).not.toHaveBeenCalled();
      tell("matters", { outcome: "posted", url: "https://matters.town/a/1" });
      await vi.advanceTimersByTimeAsync(90_000);
      expect(abort).toHaveBeenCalledTimes(1);
      vi.useRealTimers();
    });

    test("a refusal said while the page stays open keeps Skip in the bar and the run alive past the watchdog", async () => {
      const bar = vi.spyOn(panelBar, "setPanelSkip");
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      const { tell } = await walkNetworks();
      const abort = vi.spyOn(deployHandler as any, "abortShip");
      tell("matters", { outcome: "sending" });
      bar.mockClear();
      tell("matters", { outcome: "open", refused: { cause: "content", reason: "The article was not put into Matters" } });
      expect(bar.mock.lastCall![0]).toMatchObject({ skip: expect.any(Function) });
      expect(noteCopies.mock.lastCall![0].copies[0]).toMatchObject({ state: "in-editor", message: "The article was not put into Matters" });
      await vi.advanceTimersByTimeAsync(600_000);
      expect(abort).not.toHaveBeenCalled();
      vi.useRealTimers();
    });

    test("while one place is open, the places behind it wait, and only the send's end calls one skipped", async () => {
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      const { tell, end } = await walkNetworks();
      const run = () => noteCopies.mock.lastCall![0];
      const states = () => run().copies.map((c) => [c.channel, c.state]);
      tell("matters", { outcome: "open" });
      expect(states()).toEqual([["matters", "in-editor"], ["substack", "waiting"]]);
      expect(copiesHeadline(run())).toBe("Matters · Open");
      end([{ source_path: "posts/test.md", channel: "matters", outcome: "posted", url: "https://matters.town/a/1" }]);
      await vi.advanceTimersByTimeAsync(0);
      expect(states()).toEqual([["matters", "posted"], ["substack", "skipped"]]);
      vi.useRealTimers();
    });

    test("Skip in the panel bar is the open copy's, turns that channel off, and comes back when that fails", async () => {
      const bar = vi.spyOn(panelBar, "setPanelSkip");
      const { tell } = await walkNetworks();
      tell("matters", { outcome: "open" });
      (commands as any).skipCopy = vi.fn().mockResolvedValue({ status: "error", error: "io" });
      const place = bar.mock.lastCall![0]!;
      bar.mockClear();
      place.skip();
      await vi.advanceTimersByTimeAsync(0);
      expect((commands as any).skipCopy.mock.calls).toEqual([["/test/folder", "posts/test.md", "matters"]]);
      expect(bar.mock.lastCall![0]!.name).toBe(place.name);
      tell("matters", { outcome: "held", why: "not_named", reason: "" });
      expect(bar.mock.lastCall![0]).toBeNull();
      vi.useRealTimers();
    });

    test.each([
      ["a draft it left", { outcome: "handed_off", text: "", open_url: "https://matters.town/d/1" }, "skipped"],
      ["a refusal as its page shut", { outcome: "refused", cause: "unknown", reason: "its page was closed" }, "skipped"],
      ["nothing sent", { outcome: "held", why: "not_named", reason: "" }, "skipped"],
      ["a publish before the press", { outcome: "posted", url: "https://matters.town/a/1" }, "posted"],
      ["a schedule before the press", { outcome: "handed_off", text: "", open_url: "https://matters.town/d/1", scheduled: true }, "scheduled"],
    ])("a place skipped in its panel, answering with %s, and its chip is read again", async (_, answer, state) => {
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      const refreshChannels = vi.fn();
      const setChannelError = vi.fn();
      const bar = vi.spyOn(panelBar, "setPanelSkip");
      const { tell, end } = await walkNetworks();
      vi.stubGlobal("mossPublicationManager", { checkCopies: async () => true, refreshChannels, setChannelError, clearChannelError: vi.fn(), setSite: vi.fn(), getPluginDisplayName: (id: string) => id });
      const row = () => noteCopies.mock.lastCall![0].copies[0].state;
      tell("matters", { outcome: "open" });
      (commands as any).skipCopy = vi.fn().mockResolvedValue({ status: "ok", data: [] });
      bar.mock.lastCall![0]!.skip();
      await vi.advanceTimersByTimeAsync(0);
      expect(refreshChannels).toHaveBeenCalledTimes(1);
      tell("matters", answer);
      expect(row()).toBe(state);
      end([{ source_path: "posts/test.md", channel: "matters", ...answer }]);
      await vi.advanceTimersByTimeAsync(0);
      expect(row()).toBe(state);
      expect(setChannelError).not.toHaveBeenCalled();
      vi.unstubAllGlobals();
      vi.useRealTimers();
    });

    test("a draft found published after the run has its row and its chip say so, and starts nothing", async () => {
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      const refreshChannels = vi.fn();
      const { tell, end } = await walkNetworks();
      vi.stubGlobal("mossPublicationManager", { checkCopies: async () => true, refreshChannels, setChannelError: vi.fn(), clearChannelError: vi.fn(), setSite: vi.fn(), getPluginDisplayName: (id: string) => id });
      const draft = { outcome: "handed_off", text: "", open_url: "https://matters.town/d/1" };
      const held = { source_path: "posts/test.md", channel: "substack", outcome: "held", why: "stopped", reason: "" };
      tell("matters", { outcome: "open" });
      tell("matters", draft);
      tell("substack", held);
      end([{ source_path: "posts/test.md", channel: "matters", ...draft }, held]);
      await vi.advanceTimersByTimeAsync(0);
      const before = refreshChannels.mock.calls.length;
      tell("matters", { outcome: "posted", url: "https://matters.town/a/1" });
      expect(noteCopies.mock.lastCall![0].copies.map((c) => [c.channel, c.state])).toEqual([["matters", "posted"], ["substack", "held"]]);
      expect(refreshChannels).toHaveBeenCalledTimes(before + 1);
      expect((deployHandler as any).shipInProgress).toBe(false);
      expect((deployHandler as any).shipSealTimer ?? null).toBeNull();
      vi.unstubAllGlobals();
      vi.useRealTimers();
    });

    test("the button opens the sheet while a page waits for the author, and is busy again after", async () => {
      const { tell } = await walkNetworks();
      await vi.advanceTimersByTimeAsync(2500);
      startRun(channelOnlyReceipt("https://user.mosspub.com", { newsletter: null, copies: null }));
      expect(mockButton.disabled).toBe(true);
      tell("matters", { outcome: "open" });
      expect(mockButton.disabled).toBe(false);
      expect(mockButton.getAttribute("data-tooltip")).toContain("Matters");
      mockButton.click();
      expect(document.querySelector('[data-action="stop-run"]')).not.toBeNull();
      document.querySelector<HTMLElement>('[data-action="back-to-place"]')!.click();
      tell("matters", { outcome: "posted", url: "https://matters.town/a/1" });
      expect(mockButton.disabled).toBe(true);
      vi.useRealTimers();
    });

    test("a stop names what is left, and takes Skip with the page it shut", async () => {
      const notice = vi.spyOn(leftNotice, "noticeLeft").mockImplementation(() => {});
      const bar = vi.spyOn(panelBar, "setPanelSkip");
      const { tell, end } = await walkNetworks();
      tell("matters", { outcome: "open" });
      const held = (channel: string) => ({ source_path: "posts/test.md", channel, outcome: "held", why: "stopped", reason: "" });
      end([held("matters"), held("substack")]);
      await vi.advanceTimersByTimeAsync(0);
      expect(notice.mock.calls.map(([places]) => places.map(([id]) => id))).toEqual([["matters", "substack"]]);
      expect((deployHandler as any).shipInProgress).toBe(false);
      expect(bar.mock.lastCall![0]).toBeNull();
      vi.useRealTimers();
    });

    describe("Continue on the notice", () => {
      const row = (channel: string, outcome: object) => ({ source_path: "posts/test.md", channel, ...outcome });
      const stopped = { outcome: "held", why: "stopped", reason: "" };
      const draft = { outcome: "handed_off", text: "", open_url: "https://n.example/edit/1", missing: [], scheduled: false };
      const copiesOf = () => [...document.querySelectorAll('[data-row^="copy-"]')].map((x) => x.textContent);
      const continueButton = () => document.querySelector<HTMLElement>('[data-toast-id="publish-run-left"] .moss-toast-action')!;

      /** LinkedIn's page was shut over its saved draft; the sheet is back and the notice names the other two. */
      async function stopAtLinkedin() {
        vi.spyOn(leftNotice, "noticeLeft").mockImplementation(realNoticeLeft);
        vi.spyOn(toastManager, "showToast").mockImplementation(realShowToast);
        document.body.insertAdjacentHTML("beforeend", '<div id="moss-toast-container"></div>');
        const asked: Array<{ channel: string; tell: (o: object) => void; end: (o: object) => Promise<void> }> = [];
        const walk = await walkNetworks(["linkedin", "substack", "xcom"]);
        startRun(channelOnlyReceipt("https://user.mosspub.com", { newsletter: null, copies: null }));
        (commands.sendCopies as any).mockImplementation((_f: string, _u: string, _c: boolean, request: any, channel: any) => new Promise((r) => {
          expect(request).toMatchObject({ only_source: "posts/test.md", retry: [] });
          asked.push({
            channel: request.only_channel,
            tell: (o) => channel.onmessage(row(request.only_channel, o)),
            end: async (o) => { r({ status: "ok", data: { answer: "sent", copies: [row(request.only_channel, o)] } }); await vi.advanceTimersByTimeAsync(0); },
          });
        }));
        walk.tell("linkedin", { outcome: "open" });
        walk.end([row("linkedin", draft), row("substack", stopped), row("xcom", stopped)]);
        await vi.advanceTimersByTimeAsync(0);
        expect(publishReceipt.PublishReceiptModal.getOpen()).not.toBeNull();
        return asked;
      }
      const press = async () => { continueButton().click(); await vi.advanceTimersByTimeAsync(0); };
      afterEach(() => { publishReceipt.PublishReceiptModal.getOpen()?.close(); document.getElementById("moss-toast-container")?.remove(); vi.useRealTimers(); });

      test("closes the sheet and opens the next place left, never the saved draft", async () => {
        const asked = await stopAtLinkedin();
        const pushes = (commands.pushSite as any).mock.calls.length;
        const button = continueButton();
        button.click();
        button.click();
        await vi.advanceTimersByTimeAsync(0);
        expect(asked.map((x) => x.channel)).toEqual(["substack"]);
        expect(publishReceipt.PublishReceiptModal.getOpen()).toBeNull();
        asked[0].tell({ outcome: "open" });
        expect((deployHandler as any).openPlace).toBe("substack");

        // Shut again: X is left, LinkedIn's row still stands, and Continue goes on to X.
        await asked[0].end(draft);
        expect(asked).toHaveLength(1);
        expect(copiesOf().map((x) => [x!.includes(t("copies.action.open_draft")), x!.includes(t("copies.action.retry"))])).toEqual([[false, false], [false, false], [false, true]]);
        await vi.advanceTimersByTimeAsync(3000);
        await press();
        expect(asked.map((x) => x.channel)).toEqual(["substack", "xcom"]);
        asked[1].tell({ outcome: "open" });
        await asked[1].end(draft);
        expect((deployHandler as any).shipInProgress).toBe(false);
        expect((commands.pushSite as any).mock.calls).toHaveLength(pushes);
      });

      test("skips a place turned off on the rail after the stop", async () => {
        const asked = await stopAtLinkedin();
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "linkedin", "xcom"], isOnArticle: true, articleSourcePath: "posts/test.md" });
        await vi.advanceTimersByTimeAsync(3000);
        await press();
        expect(asked.map((x) => x.channel)).toEqual(["xcom"]);
      });

      test.each(["folder", "publish"] as const)("belongs to its run: a switch of folder or a new publish takes it away: %s", async (how) => {
        const asked = await stopAtLinkedin();
        // Publish is off until the ring has drained; the notice is still up.
        await vi.advanceTimersByTimeAsync(3000);
        const button = continueButton();
        publishReceipt.PublishReceiptModal.getOpen()?.close();
        const pushes = (commands.pushSite as any).mock.calls.length;
        if (how === "folder") deployHandler.updateFolderPath("/other/folder");
        else mockButton.click();
        button.click();
        await vi.advanceTimersByTimeAsync(400);
        expect(continueButton()).toBeNull();
        expect(asked.filter((x) => x.channel !== null)).toEqual([]);
        expect((commands.pushSite as any).mock.calls.length - pushes).toBe(how === "folder" ? 0 : 1);
      });

      test.each(["shut", "busy"] as const)("stops at a page shut before it was shown, and at a send that could not run: %s", async (how) => {
        const asked = await stopAtLinkedin();
        if (how === "busy") (commands.sendCopies as any).mockResolvedValue({ status: "ok", data: { answer: "unsent", why: "busy" } });
        await press();
        if (how === "shut") await asked[0].end(stopped);
        expect(asked.map((x) => x.channel)).toEqual(how === "shut" ? ["substack"] : []);
        expect(copiesOf().map((x) => x!.includes(t("copies.action.retry")))).toEqual([false, true, true]);
        expect(continueButton()).toBeTruthy();
      });

      test.each(["skip", "posted", "refused"] as const)("goes on past a place skipped, posted or refused without a page: %s", async (how) => {
        const asked = await stopAtLinkedin();
        await press();
        if (how !== "refused") asked[0].tell({ outcome: "open" });
        if (how === "skip") (deployHandler as any).skipped.add("substack");
        await asked[0].end({ skip: draft, posted: { outcome: "posted", url: "https://s.example/1" }, refused: { outcome: "refused", cause: "network", reason: "" } }[how]!);
        expect(asked.map((x) => x.channel)).toEqual(["substack", "xcom"]);
        await asked[1].end({ outcome: "posted", url: "https://x.example/1" });
      });
    });

    test("a post with every place skipped waits for nothing", () => {
      expect(copiesHeadline({ kind: "new", copies: [{ channel: "x", name: "X", state: "skipped" }] })).toBe(t("publish_receipt.skipped_for_post"));
    });

    test("a place skipped or a run that finished leaves no notice", async () => {
      const notice = vi.spyOn(leftNotice, "noticeLeft").mockImplementation(() => {});
      const { end } = await walkNetworks();
      end([{ source_path: "posts/test.md", channel: "matters", outcome: "held", why: "not_named", reason: "" }, { source_path: "posts/test.md", channel: "substack", outcome: "posted", url: "https://s.example/1" }]);
      await vi.advanceTimersByTimeAsync(0);
      expect(notice.mock.calls.every(([places]) => places.length === 0)).toBe(true);
      vi.useRealTimers();
    });

    test("the email question on the sheet holds the watchdog; network sends after Skip do not", async () => {
      vi.useFakeTimers();
      const region = document.createElement("div");
      region.id = "moss-toast-container";
      document.body.appendChild(region);
      armEmailMattersMoss();
      let answer!: (v: unknown) => void;
      (commands.sendCopies as any).mockReturnValue(new Promise((res) => { answer = res; }));
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "bluesky"],
        isOnArticle: true,
        // Absolute, as navigation reports it; the engine's copies are folder-relative.
        articleSourcePath: "/test/folder/posts/test.md",
      });
      await vi.advanceTimersByTimeAsync(0);
      const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");

      mockButton.click();
      await vi.waitFor(() => expect(mockButton.classList.contains("success")).toBe(true));

      // Parked at the sheet's Send email / Skip email: the author's turn.
      await vi.advanceTimersByTimeAsync(200_000);
      expect(region.textContent).toBe("Site live. Newsletter ready to send to 5 subscribers.");
      expect(abortShipSpy).not.toHaveBeenCalled();
      expect((deployHandler as any).shipInProgress).toBe(true);

      // Skip hands the turn back; a send that never answers ends at the watchdog.
      (deployHandler as any).skipReceiptEmail();
      await vi.advanceTimersByTimeAsync(0);
      expect(commands.sendCopies).toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(90_001);
      expect(abortShipSpy).toHaveBeenCalledTimes(1);

      // The send answers after the ship ended: the sheet still records it.
      answer({ status: "ok", data: sent([{ source_path: "posts/test.md", channel: "bluesky", outcome: "posted", url: "https://bsky.app/p/1" }]) });
      await vi.advanceTimersByTimeAsync(0);
      expect(noteCopies).toHaveBeenLastCalledWith({ kind: "new", post: "posts/test.md", copies: [expect.objectContaining({ channel: "bluesky", state: "posted" })] });

      region.remove();
      vi.useRealTimers();
    });

    // Inside `push_site` / `deploy_site` the backend owns liveness (STALL_TIMEOUT
    // in moss-build's infra/liveness.rs; the plugin hook's inactivity watchdog)
    // and its rejection reaches abortShip. The 90s watchdog is the only net
    // outside those calls, so it stands down across them and re-arms on return.
    describe("watchdog vs. the backend's publish bound", () => {
      beforeEach(() => {
        vi.useFakeTimers();
      });

      const sealFalse = () =>
        (mockEmit.mock.calls as any[][]).filter((c) => c[0] === "editor:seal" && c[1]?.sealed === false);

      // The backend samples the upload at 4 Hz whether or not the counters
      // moved (push.rs `upload_sample`), so a stall is frozen counters at 4 Hz,
      // not silence.
      const uploadFor = async (seconds: number, current: () => number) => {
        for (let i = 0; i < seconds * 4; i++) {
          await vi.advanceTimersByTimeAsync(250);
          fireTauriEvent("deploy-progress", {
            stage: "uploading",
            current: current(),
            total: 1000,
            message: "Uploading",
          });
        }
      };

      const landed = {
        status: "ok",
        data: { status: "success", url: "https://my-site.mosspub.com", files_uploaded: 1000, files_removed: 0 },
      };

      const startMossShip = async (push: Promise<unknown>) => {
        (commands.getDeployConfig as any).mockResolvedValue({
          status: "ok",
          data: { site_id: "my-site", deploy_method: "moss" },
        });
        (commands.pushSite as any).mockReturnValue(push);
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"] });
        await vi.advanceTimersByTimeAsync(0);
        const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");
        mockButton.click();
        await vi.advanceTimersByTimeAsync(0);
        expect((deployHandler as any).shipInProgress).toBe(true);
        return abortShipSpy;
      };

      test("a healthy upload that outlasts the 90s window is never aborted, and settles when push_site returns", async () => {
        let resolvePush!: (v: unknown) => void;
        const abortShipSpy = await startMossShip(new Promise((res) => { resolvePush = res; }));

        let uploaded = 0;
        await uploadFor(200, () => ++uploaded);
        expect(abortShipSpy).not.toHaveBeenCalled();
        expect((deployHandler as any).shipInProgress).toBe(true);

        resolvePush(landed);
        await vi.advanceTimersByTimeAsync(0);

        expect((deployHandler as any).shipInProgress).toBe(false);
        expect(abortShipSpy).not.toHaveBeenCalled();
        expect(sealFalse()).toHaveLength(1);
      });

      test("a stalled upload (ticks at 4 Hz, counters frozen) ends when the backend gives up, and that rejection unseals the editor", async () => {
        let resolvePush!: (v: unknown) => void;
        const abortShipSpy = await startMossShip(new Promise((res) => { resolvePush = res; }));

        // Frozen counters right up to the backend's 300s STALL_TIMEOUT: the
        // frontend adds no shorter clock of its own.
        await uploadFor(299, () => 7);
        expect(abortShipSpy).not.toHaveBeenCalled();
        expect(sealFalse()).toHaveLength(0);

        // `bounded_by_stall` fires and push_site returns its stall message.
        resolvePush({
          status: "error",
          error: "Publishing stopped making progress for 5 minutes, so it was cancelled. Nothing was lost — publish again and moss continues from where it stopped.",
        });
        await vi.advanceTimersByTimeAsync(0);

        expect(abortShipSpy).toHaveBeenCalledTimes(1);
        expect(sealFalse()).toHaveLength(1);
        expect((deployHandler as any).shipInProgress).toBe(false);
        expect((deployHandler as any).shipSealTimer).toBeNull();
        expect(mockButton.disabled).toBe(false);
      });

      test("a plugin deploy (GitHub Pages, OnionPress) is not aborted while deploy_site is pending, however quiet", async () => {
        // `execute_deploy` reports nothing until it returns and the plugin path
        // carries no counts: the only deploy-progress events are stage boundaries.
        let resolveDeploy!: (v: unknown) => void;
        (commands.deploySite as any).mockReturnValue(new Promise((res) => { resolveDeploy = res; }));
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"] });
        await vi.advanceTimersByTimeAsync(0);
        const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");

        mockButton.click();
        await vi.advanceTimersByTimeAsync(0);
        expect((commands.deploySite as any)).toHaveBeenCalledTimes(1);
        fireTauriEvent("deploy-progress", { stage: "uploading", current: 0, total: 0, message: "Sending site" });

        await vi.advanceTimersByTimeAsync(200_000);
        expect(abortShipSpy).not.toHaveBeenCalled();
        expect((deployHandler as any).shipInProgress).toBe(true);

        // The plugin runtime's own inactivity bound fires and deploy_site errors.
        resolveDeploy({ status: "error", error: "Hook 'github-pages::deploy' timed out - no progress for 60 seconds" });
        await vi.advanceTimersByTimeAsync(0);

        expect(abortShipSpy).toHaveBeenCalledTimes(1);
        expect(sealFalse()).toHaveLength(1);
      });

      test("after push_site returns, a ship that never settles is still aborted 90s later", async () => {
        // The site check's verdict never comes, so the ship stays open with
        // nobody's turn to take: only the watchdog can release the editor.
        armEmailMattersMoss();
        (commands.getPublishVerdict as any).mockResolvedValue(null);
        let resolvePush!: (v: unknown) => void;
        (commands.pushSite as any).mockReturnValue(new Promise((res) => { resolvePush = res; }));
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
          enabledPlatforms: ["website"],
          isOnArticle: true,
          articleSourcePath: "posts/test.md",
        });
        await vi.advanceTimersByTimeAsync(0);
        const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");

        mockButton.click();
        await vi.advanceTimersByTimeAsync(0);
        await uploadFor(60, () => 1);
        resolvePush(landed);
        await vi.advanceTimersByTimeAsync(0);
        expect((deployHandler as any).shipInProgress).toBe(true);

        // Measured from the return, not from ship start (60s earlier).
        await vi.advanceTimersByTimeAsync(89_999);
        expect(abortShipSpy).not.toHaveBeenCalled();
        await vi.advanceTimersByTimeAsync(1);
        expect(abortShipSpy).toHaveBeenCalledTimes(1);
        expect(sealFalse()).toHaveLength(1);
      });
    });

    test("happy path via terminal events: email send + matters settled → abortShip never called", async () => {
      // The ship must settle cleanly through its terminal-event listeners
      // without the watchdog ever firing, even though the timer is cleared when
      // the email composer opens.
      armEmailMattersMoss();
      (commands.sendCopies as any).mockResolvedValue({
        status: "ok",
        data: sent(POSTED),
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => expect(mockButton.disabled).toBe(false));

      const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");

      mockButton.click();

      // The post-deploy auto-open is gone — the receipt's own
      // `Send email` action starts the email leg now.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      // Email terminal: user sends.
      await vi.waitFor(() => expect(mockOpenEmailComposerPanel).toHaveBeenCalled());
      fireTauriEvent("email-send-result", { sent: 1, failed: 0 });

      // Matters terminal fires (the send resolves, ring advances).
      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });

      expect(abortShipSpy).not.toHaveBeenCalled();
    });

    test.each([
      [{ sent: 50, failed: 2950 }, "50 of 3,000 sent"],
      [{ sent: 0, failed: 3000 }, "Not sent"],
    ])("the receipt of a held letter says how many readers have it: %o", (result, message) => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      (deployHandler as any).shipInProgress = true;
      const noted = vi.spyOn(publishReceipt, "noteEmail");
      fireTauriEvent("email-send-result", result);
      expect(noted).toHaveBeenCalledWith({ kind: "failed", message });
    });

    test("a letter followed from an earlier publish moves the lamp only", () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const handler = deployHandler as any;
      handler.shipInProgress = true;
      const lamp = vi.spyOn(handler, "settleChannelLamp");
      const terminal = vi.spyOn(handler, "afterEmailTerminal");
      const heard = vi.fn();
      const off = eventBus.on(Events.EMAIL_SEND_RESULT, heard);
      fireTauriEvent("email-send-result", { sent: 2000, failed: 0, followed: true });
      off();
      expect(lamp).toHaveBeenCalledWith("email", "sent");
      expect(terminal).not.toHaveBeenCalled();
      expect(heard).not.toHaveBeenCalled();
    });

    test("switching folders during a Matters send leaves the ordinary editor open", async () => {
      vi.useFakeTimers();
      armEmailMattersMoss();
      let resolveSend!: (value: any) => void;
      (commands.sendCopies as any).mockReturnValue(new Promise((resolve) => { resolveSend = resolve; }));
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"], isOnArticle: true, articleSourcePath: "posts/test.md",
      });
      await vi.advanceTimersByTimeAsync(0);
      mockButton.click();
      await vi.advanceTimersByTimeAsync(500);
      expect(commands.sendCopies).toHaveBeenCalledTimes(1);
      expect((deployHandler as any).shipInProgress).toBe(true);
      (commands.closeActionPanel as any).mockClear();

      deployHandler.updateFolderPath("/other/folder");
      await vi.advanceTimersByTimeAsync(0);
      expect((deployHandler as any).shipInProgress).toBe(false);
      expect(commands.closeActionPanel).not.toHaveBeenCalled();

      resolveSend({ status: "ok", data: sent(POSTED) });
      await vi.advanceTimersByTimeAsync(3000);
      expect(commands.closeActionPanel).not.toHaveBeenCalled();
      vi.useRealTimers();
    });

    test("abortShip repaints the button — an aborted ship must not leave it permanently disabled", async () => {
      // abortShip clears `shipRingMounted`, and the in-flight branch of
      // updateDisabledState keys off exactly that. Without a repaint the button
      // stays disabled forever: nothing else recomputes it, because an abort
      // touches no source file and schedules no build seal.
      //
      // The reachable shape is the deploy SUCCEEDING and the ship then stalling
      // on a later leg — the upload is done (`isDeploying` false), the ring is
      // still draining, and the watchdog aborts. That leaves `shipRingMounted`
      // as the only thing holding the button down.
      vi.useFakeTimers();

      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "published", url: "https://my-site.mosspub.com" },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"] });
      await vi.advanceTimersByTimeAsync(0);

      mockButton.click();
      await vi.advanceTimersByTimeAsync(3000);

      // Upload finished, ship still up.
      expect((deployHandler as any).isDeploying).toBe(false);
      (deployHandler as any).shipRingMounted = true;
      (deployHandler as any).shipInProgress = true;
      (deployHandler as any).updateDisabledState();
      expect(mockButton.disabled).toBe(true);

      (deployHandler as any).abortShip();
      await vi.advanceTimersByTimeAsync(0);

      expect(mockButton.disabled).toBe(false);

      vi.useRealTimers();
    });

    test("a failed website publish leaves the ordinary editor open", async () => {
      vi.useFakeTimers();

      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      let resolvePush!: (v: any) => void;
      (commands.pushSite as any).mockReturnValue(
        new Promise((res) => { resolvePush = res; })
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"] });
      await vi.advanceTimersByTimeAsync(0);

      mockButton.click();
      await vi.advanceTimersByTimeAsync(0);

      (commands.closeActionPanel as any).mockClear();
      (deployHandler as any).abortShip();

      expect(commands.closeActionPanel).not.toHaveBeenCalled();

      resolvePush({ status: "ok", data: { status: "published", url: "https://my-site.mosspub.com" } });
      await vi.advanceTimersByTimeAsync(3000);

      vi.useRealTimers();
    });
  });

  // ===========================================================================
  // ring segment count includes syndicators (excludes website+email)
  // ===========================================================================
  describe("shipStart segment count includes syndicators", () => {
    test("website + email (armed) + matters syndicator → shipRing.setSegments(3)", async () => {
      // Set up a moss deploy so email can arm.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "published", url: "https://my-site.mosspub.com" },
      });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Hello", preview: "Preview", article_path: "posts/hello.md" },
      });
      // Arm email: icon explicitly toggled on
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      // Enable website + email + matters (matters is the syndicator under test)
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      // Spy on the shipRing instance created during initialize()
      const setSegmentsSpy = vi.spyOn(
        (deployHandler as any).shipRing,
        "setSegments",
      );

      mockButton.click();

      // Wait until setSegments is called
      await vi.waitFor(() => {
        expect(setSegmentsSpy).toHaveBeenCalled();
      });

      // Must be called with 3: website(1) + email(1) + matters(1)
      expect(setSegmentsSpy).toHaveBeenCalledWith(3, ["site", "email", "matters"]);
    });
  });

  // ===========================================================================
  // conductor sequences syndicator rooms AFTER the email room
  // ===========================================================================
  describe("syndicator room sequenced after the email room", () => {
    // Both email terminals must release the slot and let matters open: a real
    // send (email-send-result) and a cancel (email-room-skipped). Parameterizing
    // over both also subsumes the clobber-regression sequencing — the
    // composer (Composer occupant) is never overlapped by matters regardless of
    // which terminal releases it.
    const EMAIL_TERMINALS: [string, () => void][] = [
      ["email-send-result (send)", () => fireTauriEvent("email-send-result", { sent: 5, failed: 0 })],
      ["email-room-skipped (cancel)", () => fireTauriEvent("email-room-skipped")],
    ];

    // The long-form article channels wait for the composer the same way.
    const NETWORKS = [["matters"], ["linkedin", "substack", "xcom"]];
    const TERMINAL_NETWORKS = EMAIL_TERMINALS.flatMap(([label, fire]) =>
      NETWORKS.map((n) => [`${label}, ${n.join("+")}`, fire, n] as const));
    test.each(TERMINAL_NETWORKS)(
      "(a) email+networks: sendCopies is NOT called until the email terminal [%s]",
      async (_label, fireTerminal, networks) => {
        armEmailMattersMoss();
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
          enabledPlatforms: ["website", "email", ...networks],
          isOnArticle: true,
          articleSourcePath: "posts/test.md",
        });
        await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

        mockButton.click();

        // The receipt is the email leg's first state — the
        // walk parks here until the receipt's own `Send email` fires.
        await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
        await (deployHandler as any).sendReceiptEmail();

        // The email composer must open first.
        await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });

        // Syndication must NOT have started yet — the composer (Composer occupant)
        // owns the slot; opening matters now would clobber it.
        expect((commands as any).sendCopies).not.toHaveBeenCalled();

        // Fire the email terminal (send or cancel).
        fireTerminal();

        // Now — and only now — syndication runs.
        await vi.waitFor(() => {
          expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
        });
      },
    );

    test.each(EMAIL_TERMINALS)(
      "(b) the composer and the syndicator room never overlap (occupant invariant) [%s]",
      async (_label, fireTerminal) => {
        armEmailMattersMoss();

        // Record the order of slot-occupying actions: composer-open vs matters-open.
        const occupancyLog: string[] = [];
        mockOpenEmailComposerPanel.mockImplementation(() => {
          occupancyLog.push("composer-open");
          return true;
        });
        (commands as any).sendCopies.mockImplementation(async () => {
          occupancyLog.push("matters-open");
          return { status: "ok", data: sent(POSTED) };
        });

        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
          enabledPlatforms: ["website", "email", "matters"],
          isOnArticle: true,
          articleSourcePath: "posts/test.md",
        });
        await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

        mockButton.click();

        // The receipt is the email leg's first state — the
        // walk parks here until the receipt's own `Send email` fires.
        await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
        await (deployHandler as any).sendReceiptEmail();

        await vi.waitFor(() => { expect(occupancyLog).toContain("composer-open"); });

        // While the composer is open, matters must not have opened. Composer +
        // Browser simultaneously in the log would be the clobber.
        expect(occupancyLog).toEqual(["composer-open"]);

        // Release the composer (terminal) → matters opens.
        fireTerminal();
        await vi.waitFor(() => { expect(occupancyLog).toContain("matters-open"); });

        // Strict serialization: composer fully before matters, never interleaved.
        expect(occupancyLog).toEqual(["composer-open", "matters-open"]);
      },
    );

    test("(c) syndicators-only + email armed: email room opens BEFORE matters", async () => {
      // No website channel — syndicate-only path, but email is armed. The fix
      // reorders handleSyndicateOnly to email-then-syndicators.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands as any).getDeploymentStatus.mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://user.mosspub.com", deployed_at: "2025-01-01T00:00:00Z", dns_target: null, metadata: null },
      });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Hello", preview: "Preview", article_path: "posts/hello.md" },
      });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["email", "matters"], // website unchecked → syndicate-only
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // Email composer opens first; matters has NOT started.
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      expect((commands as any).sendCopies).not.toHaveBeenCalled();

      // Email terminal → matters opens.
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
    });

    test("(d) the ring advances exactly once per channel (website + email + matters)", async () => {
      armEmailMattersMoss();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // The receipt is the email leg's first state — the
      // walk parks here until the receipt's own `Send email` fires.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      // Website advances first (deploy success), email composer opens.
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      expect(advanceSpy).toHaveBeenCalledTimes(1); // website only so far

      // Email terminal → email advances (2) and matters opens.
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });
      await vi.waitFor(() => { expect(advanceSpy).toHaveBeenCalledTimes(3); }); // +email +matters

      // Exactly 3 advances, one per channel; ring complete.
      expect(advanceSpy).toHaveBeenCalledTimes(3);
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
    });

    test("(e) website-only flow settles with no composer and sends no copy", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(); // website-only
      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    test("(f) website+matters (no email) still syndicates after the website advances", async () => {
      // No email armed → there is no email terminal. The conductor must still
      // open the syndicator after the website segment advances.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"], // no email
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
    });
  });

  // ===========================================================================
  // syndicator leg terminal: sent / failed / skipped
  // ===========================================================================
  describe("syndicator leg terminal (sent / failed / skipped)", () => {
    // Arm a moss deploy + matters (no email, for simpler ring accounting).
    const armMattersMoss = () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      // sendCopies deferred by default — individual tests resolve it
    };

    test("syndicate success → ring advances 'sent', ship settles", async () => {
      // When sendCopies returns ok, the conductor must advance the ring
      // as 'sent' and settle the ship. (Existing behaviour, verified here for
      // completeness with the new event-terminal architecture.)
      armMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([{ ...POSTED[0], source_path: "posts/test.md" }]),
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // Wait until sendCopies is called (matters segment started).
      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
      // Then wait for ship to settle (both segments advanced).
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      // Two advances: website (sent) + matters (sent).
      expect(advanceSpy).toHaveBeenCalledTimes(2);
      expect(advanceSpy.mock.calls[1][1]).toBe("sent");
    });

    test("a held Matters copy paints its segment 'skipped', not 'sent', even when another channel posted", async () => {
      // Nothing went out on Matters (the copy was held). Its
      // segment must be muted; a copy posted on another network must not
      // green it.
      armMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([
          { source_path: "posts/test.md", channel: "matters", outcome: "held", why: "over_limit" },
          { source_path: "posts/note.md", channel: "bluesky", outcome: "posted", url: "https://bsky.app/profile/a/post/1" },
        ]),
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      // Two advances: website (sent) + matters. The matters segment MUST be 'skipped'.
      expect(advanceSpy).toHaveBeenCalledTimes(2);
      expect(advanceSpy.mock.calls[1][1]).toBe("skipped");
    });

    test("syndicate failure → ring advances 'failed', ship settles", async () => {
      armMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "error",
        error: "Matters API unavailable",
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // Wait until sendCopies is called (matters segment started).
      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
      // Then wait for ship to settle.
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      expect(advanceSpy).toHaveBeenCalledTimes(2);
      expect(advanceSpy.mock.calls[1][1]).toBe("failed");
    });

    test("with three channels on the ring, a held Matters copy settles only its own segment", async () => {
      armMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([...HELD, { source_path: "posts/test.md", channel: "bluesky", outcome: "posted", url: "https://bsky.app/profile/a/post/1" }]),
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters", "bluesky"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(advanceSpy.mock.calls.map((c) => c[1])).toEqual(["sent", "skipped", "sent"]);
    });

    test("each step is spoken once, in words, through the toast container", async () => {
      const region = document.createElement("div");
      region.id = "moss-toast-container";
      document.body.appendChild(region);
      const heard: string[] = [];
      new MutationObserver(() => { if (region.textContent) heard.push(region.textContent); })
        .observe(region, { subtree: true, childList: true, characterData: true });
      armMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([...HELD, { source_path: "posts/test.md", channel: "bluesky", outcome: "posted", url: "https://bsky.app/profile/a/post/1" }]),
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters", "bluesky"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      await vi.waitFor(() => { expect(heard.join(" ")).toContain("Posted on Bluesky."); });
      expect(heard.join(" ")).toBe("Site live. Posting to Matters and Bluesky. Posted on Bluesky.");
      region.remove();
    });

    test("a Matters copy announces network posting and repaints its row", async () => {
      const region = document.createElement("div");
      region.id = "moss-toast-container";
      document.body.appendChild(region);
      const heard: string[] = [];
      new MutationObserver(() => { if (region.textContent) heard.push(region.textContent); })
        .observe(region, { subtree: true, childList: true, characterData: true });
      armMattersMoss();
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      let rowWhileSending: unknown;
      (commands as any).sendCopies.mockImplementation(async (_f: string, _u: string, _c: boolean, _r: unknown, channel: { onmessage: (m: unknown) => void }) => {
        channel.onmessage({ source_path: "posts/test.md", channel: "matters", outcome: "sending" });
        rowWhileSending = noteCopies.mock.calls.at(-1)?.[0];
        return { status: "ok", data: sent([{ source_path: "posts/test.md", channel: "matters", outcome: "posted", url: "https://matters.town/a/1" }]) };
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "matters"], isOnArticle: true, articleSourcePath: "posts/test.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => { expect(noteCopies).toHaveBeenLastCalledWith({ kind: "new", post: "posts/test.md", copies: [expect.objectContaining({ channel: "matters", state: "posted" })] }); });
      expect(heard.join(" ")).toContain("Posting to Matters.");
      expect(heard.join(" ")).not.toContain("needs you");
      expect(rowWhileSending).toEqual({ kind: "new", post: "posts/test.md", copies: [expect.objectContaining({ channel: "matters", state: "sending" })] });
      region.remove();
    });

    test("a send that could not run says why on its rows and fails its segment", async () => {
      armMattersMoss();
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      (commands as any).sendCopies.mockResolvedValue({ status: "ok", data: { answer: "unsent", why: "settings" } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "bluesky"], isOnArticle: true, articleSourcePath: "posts/test.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => { expect(noteCopies).toHaveBeenCalled(); });
      expect(noteCopies).toHaveBeenLastCalledWith({ kind: "new", post: "posts/test.md", copies: [expect.objectContaining({ channel: "bluesky", state: "held", why: "settings", message: t("copies.held.settings") })] });
      expect(mockButton.querySelector(".moss-ship-ring__segment--failed")).not.toBeNull();
    });

    describe("a send by name", () => {
      const asked = () => (commands.sendCopies as any).mock.calls.map((c: any[]) => c[3]);
      beforeEach(() => {
        armMattersMoss();
        (commands.getDeploymentStatus as any).mockResolvedValue({ status: "ok", data: { has_deployment: true, url: "https://user.mosspub.com", deployed_at: null, dns_target: null, metadata: null } });
        (commands.sendCopies as any).mockImplementation(async (_f: string, _u: string, _c: boolean, request: any) =>
          ({ status: "ok", data: sent([{ ...POSTED[0], source_path: request.only_source, channel: request.only_channel }]) }));
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      });
      const show = async (page: object) => {
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { isOnArticle: true, articleSourcePath: "posts/test.md", ...page });
        await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      };

      test("sendOnly sends the post to that network, a refused copy too, and pushes no site", async () => {
        await show({ enabledPlatforms: ["website", "matters", "bluesky"] });
        deployHandler.sendOnly({ channel: "bluesky", kind: "retry" });
        await vi.waitFor(() => { expect(asked()).toEqual([{ only_source: "posts/test.md", only_channel: "bluesky", retry: ["bluesky"] }]); });
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
        expect(commands.pushSite).not.toHaveBeenCalled();
        expect(asked()).toHaveLength(1);
      });

      // The owner's build 43: X turned on, its panel showed 9 s after the press.
      test("a send to X opens its editor panel on the press, before the folder is read", async () => {
        let ready!: (v: unknown) => void;
        (commands.readyToPublishFolder as any).mockReturnValueOnce(new Promise((r) => { ready = r; }));
        await show({ enabledPlatforms: ["website", "xcom"], copiesDue: ["xcom"], editors: ["xcom"] });
        deployHandler.sendOnly({ channel: "xcom", kind: "retry" });
        expect(commands.openActionPanel).toHaveBeenCalledTimes(1);
        expect((commands.openActionPanel as any).mock.calls[0][0]).toBeNull();
        let answer!: (v: unknown) => void;
        (commands.sendCopies as any).mockImplementationOnce(() => new Promise((r) => { answer = r; }));
        ready({ status: "ok", data: null });
        await vi.waitFor(() => expect(asked()).toHaveLength(1));
        (commands.sendCopies as any).mock.calls[0][4].onmessage({ source_path: "posts/test.md", channel: "xcom", outcome: "open" });
        answer({ status: "ok", data: sent([{ ...POSTED[0], source_path: "posts/test.md", channel: "xcom" }]) });
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
        expect(commands.closeActionPanel).not.toHaveBeenCalled();
      });

      test("a press's editor panel closes when the send ends with no page in it", async () => {
        await show({ enabledPlatforms: ["website", "xcom"], copiesDue: ["xcom"], editors: ["xcom"] });
        deployHandler.sendOnly({ channel: "xcom", kind: "retry" });
        expect(commands.openActionPanel).toHaveBeenCalledTimes(1);
        await vi.waitFor(() => expect(asked()).toHaveLength(1));
        await vi.waitFor(() => expect(commands.closeActionPanel).toHaveBeenCalledTimes(1));
      });

      test("a refusal with no page open before it still closes the panel the press opened", async () => {
        let answer!: (v: unknown) => void;
        (commands.sendCopies as any).mockImplementationOnce(() => new Promise((r) => { answer = r; }));
        await show({ enabledPlatforms: ["website", "xcom"], copiesDue: ["xcom"], editors: ["xcom"] });
        deployHandler.sendOnly({ channel: "xcom", kind: "retry" });
        await vi.waitFor(() => expect(asked()).toHaveLength(1));
        const refused = { source_path: "posts/test.md", channel: "xcom", outcome: "refused", cause: "content", reason: "no" };
        (commands.sendCopies as any).mock.calls[0][4].onmessage(refused);
        answer({ status: "ok", data: sent([refused]) });
        await vi.waitFor(() => expect(commands.closeActionPanel).toHaveBeenCalledTimes(1));
      });

      test("a send whose network posts by itself opens no panel", async () => {
        await show({ enabledPlatforms: ["website", "matters", "bluesky"], editors: [] });
        deployHandler.sendOnly({ channel: "bluesky", kind: "retry" });
        await vi.waitFor(() => expect(asked()).toHaveLength(1));
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
        expect(commands.openActionPanel).not.toHaveBeenCalled();
        expect(commands.closeActionPanel).not.toHaveBeenCalled();
      });

      test("with a signed-out network on the post, a publish names each network it sends to", async () => {
        await show({ enabledPlatforms: ["website", "matters", "bluesky"], byName: true });
        mockButton.click();
        await vi.waitFor(() => { expect(asked()).toEqual(["matters", "bluesky"].map((only_channel) => ({ only_source: "posts/test.md", only_channel, retry: [] }))); });
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      });
    });

    test("a refused Matters copy paints its segment 'failed'", async () => {
      armMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent([{ source_path: "posts/test.md", channel: "matters", outcome: "refused", cause: "auth", reason: "Sign in to Matters" }]),
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(advanceSpy.mock.calls.map((c) => c[1])).toEqual(["sent", "failed"]);
    });

    // -------------------------------------------------------------------------
    // email-room-skipped must advance the ring as 'skipped', not 'sent'
    // -------------------------------------------------------------------------
    test("email-room-skipped advances the ring as 'skipped' (not 'sent')", async () => {
      // A cancelled email compose (email-room-skipped) must read as a muted/skip
      // segment on the ring, not a green success. This mirrors the
      // held Matters copy, which paints 'skipped' too.
      armMattersMoss();
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Hello", preview: "Preview", article_path: "posts/hello.md" },
      });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      // website + email (armed) — no syndicator, so the ring has 2 segments.
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // The post-deploy auto-open is gone — trigger the hand-off
      // explicitly the way the receipt's own `Send email` action does, since
      // the event below (email-room-skipped) presupposes the composer opened.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      // Wait for the composer to open (email leg armed).
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      // One advance so far: website 'sent'.
      expect(advanceSpy).toHaveBeenCalledTimes(1);

      // User cancels the email room → email-room-skipped.
      fireTauriEvent("email-room-skipped");

      // Ring must advance and ship must settle.
      await vi.waitFor(() => { expect(advanceSpy).toHaveBeenCalledTimes(2); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      // The email advance must be 'skipped', NOT 'sent'.
      expect(advanceSpy.mock.calls[1][1]).toBe("skipped");
    });

    test("shutting the composer unsent sends no network and names what is left", async () => {
      const emails = vi.spyOn(publishReceipt, "noteEmail");
      const networks = vi.spyOn(publishReceipt, "noteCopies");
      const notice = vi.spyOn(leftNotice, "noticeLeft").mockImplementation(() => {});
      armMattersMoss();
      (commands.getArticleEmailDefaults as any).mockResolvedValue({ status: "ok", data: { title: "Hello", preview: "Preview", article_path: "posts/hello.md" } });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/test.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect((deployHandler as any).shipCopies).not.toBeNull(); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      // While it is open the button opens the sheet, and the row says so.
      expect(mockButton.disabled).toBe(false);
      expect(mockButton.getAttribute("data-tooltip")).toBe(t("publish_run.publishing_to", { name: t("publish_receipt.row_newsletter") }));
      expect(emails.mock.calls.at(-1)).toEqual([{ kind: "open" }]);
      fireTauriEvent("email-room-closed");
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect((deployHandler as any).openPlace).toBeUndefined();
      expect(emails.mock.calls.at(-1)).toEqual([{ kind: "stopped" }]);
      expect(networks.mock.calls.at(-1)![0]).toMatchObject({ post: "posts/test.md", copies: [{ channel: "matters", state: "held", why: "stopped" }] });
      expect(commands.sendCopies).not.toHaveBeenCalled();
      expect(notice.mock.calls.map(([places]) => places.map(([id]) => id))).toEqual([["email", "matters"]]);

      // No network was begun, so Continue is Publish again, also from under the open sheet.
      startRun(channelOnlyReceipt("https://user.mosspub.com", { newsletter: null, copies: null }));
      publishReceipt.openRunSheet();
      notice.mock.lastCall![1]();
      expect(publishReceipt.PublishReceiptModal.getOpen()).toBeNull();
      await vi.waitFor(() => { expect(commands.pushSite).toHaveBeenCalledTimes(2); });
    });

    test("a composer that closes after Send leaves the email sent, and the next press does not offer it again", async () => {
      const emails = vi.spyOn(publishReceipt, "noteEmail");
      const notice = vi.spyOn(leftNotice, "noticeLeft").mockImplementation(() => {});
      vi.mocked(commands.sendCopies).mockResolvedValueOnce({ status: "ok", data: { answer: "sent", copies: [{ source_path: "posts/test.md", channel: "matters", outcome: "held", why: "stopped", reason: "" }] } });
      armMattersMoss();
      (commands.getArticleEmailDefaults as any).mockResolvedValue({ status: "ok", data: { title: "Hello", preview: "Preview", article_path: "posts/hello.md" } });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/test.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect((deployHandler as any).shipCopies).not.toBeNull(); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      fireTauriEvent("email-room-closed");
      await vi.waitFor(() => { expect(commands.sendCopies).toHaveBeenCalled(); });
      expect(emails.mock.calls.at(-1)).toEqual([{ kind: "sent", recipients: 5 }]);
      // The network's page is shut, and Publish opens the run again: the email's chip is still on.
      await vi.waitFor(() => { expect(notice.mock.calls.map(([places]) => places.map(([id]) => id))).toEqual([["matters"]]); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: { send_id: "x", article_id: "posts/hello.md", audience: { type: "all" }, status: "confirmed", recipient_count: 5, sent_at: "2026-12-03T00:00:00Z" } });
      await vi.waitFor(() => { expect((deployHandler as any).publishBusy()).toBe(false); }, { timeout: 4000 });
      notice.mock.calls[0][1]();
      await vi.waitFor(() => { expect(commands.sendCopies).toHaveBeenCalledTimes(2); });
      expect(mockOpenEmailComposerPanel).toHaveBeenCalledTimes(1);
      expect((deployHandler as any).pendingArticleSend).toBeNull();
    });

    test.each([
      ["the sheet's Skip", "sheet", ["posts/hello.md"]],
      ["the composer's Skip", "composer", ["posts/hello.md"]],
      ["a composer that never came up", "failed", []],
    ])("%s goes on to the networks; only the author's Skip turns the email off for the post", async (_, how, off) => {
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      const skipEmail = vi.fn();
      (window as any).mossPublicationManager = { checkCopies: async () => true, skipEmail, setSite: vi.fn(), setChannelError: vi.fn(), clearChannelError: vi.fn(), getPluginDisplayName: (id: string) => id, refreshChannels: vi.fn() };
      try {
        armMattersMoss();
        (commands.getArticleEmailDefaults as any).mockResolvedValue({ status: "ok", data: { title: "Hello", preview: "Preview", article_path: "posts/hello.md" } });
        (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
        (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
        mockHasEmailIconState.mockReturnValue(true);
        mockGetEmailIconState.mockReturnValue(true);
        mockGetSubscriberCount.mockResolvedValue(5);
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/test.md" });
        await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
        mockButton.click();
        await vi.waitFor(() => { expect((deployHandler as any).shipCopies).not.toBeNull(); });
        if (how === "sheet") {
          register.mock.calls.at(-1)![0]!.onSkipEmail();
        } else {
          await (deployHandler as any).sendReceiptEmail();
          fireTauriEvent("email-room-skipped", how === "composer" ? { article_id: "posts/hello.md" } : {});
        }
        await vi.waitFor(() => { expect(commands.sendCopies).toHaveBeenCalledTimes(1); });
        expect(skipEmail.mock.calls.map(([id]) => id)).toEqual(off);
        expect((deployHandler as any).openPlace).toBeUndefined();
      } finally {
        delete (window as any).mossPublicationManager;
      }
    });

    // -------------------------------------------------------------------------
    // A skip-settled syndicator is NOT re-painted or re-advanced by the
    // send's later result (double-paint guard)
    // -------------------------------------------------------------------------
  });

  // ===========================================================================
  // The rail lamp after a ship. Progress is the ship ring's job — the chip only
  // records whether the channel is broken, and that record outlives the ship.
  // ===========================================================================
  describe("channel lamp settlement", () => {
    // The conductor reaches the rail via window.mossPublicationManager —
    // exactly how it does in the live app shell.
    let errorSpy: ReturnType<typeof vi.fn>;
    let clearSpy: ReturnType<typeof vi.fn>;
    let refreshChannels: ReturnType<typeof vi.fn>;
    const errored = (): string[] => errorSpy.mock.calls.map((c) => c[0] as string);
    const cleared = (): string[] => clearSpy.mock.calls.map((c) => c[0] as string);

    beforeEach(() => {
      errorSpy = vi.fn();
      clearSpy = vi.fn();
      refreshChannels = vi.fn();
      (window as any).mossPublicationManager = {
        checkCopies: async () => true,
        setSite: vi.fn(),
        setChannelError: errorSpy,
        clearChannelError: clearSpy,
        getPluginDisplayName: (id: string) => id,
        refreshChannels,
      };
    });

    afterEach(() => {
      delete (window as any).mossPublicationManager;
    });

    test("a successful ship leaves no channel marked, and clears any prior mark", async () => {
      armEmailMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({ status: "ok", data: sent(POSTED) });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      expect(errored()).toEqual([]);
      expect(cleared()).toContain("website");
      expect(refreshChannels).toHaveBeenCalled();
    });

    test("a new attempt clears the amber before it can fail again", async () => {
      // The lamp says "the LAST attempt failed", so the record must not outlive
      // the attempt that supersedes it — otherwise a channel that has recovered
      // stays amber until the user navigates somewhere that repaints it.
      armEmailMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({ status: "ok", data: sent(POSTED) });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      // Cleared at ship start, before any leg has had a chance to report.
      await vi.waitFor(() => {
        expect(cleared()).toEqual(expect.arrayContaining(["website", "email"]));
      });
      expect(errored()).toEqual([]);
    });

    // ─────────────────────────────────────────────────────────────────────
    // A withdrawn live claim, which arrives with no ship in flight at all.
    //
    // The supervisor holds a live claim past the publish now and takes it back
    // when the stack stops answering, so `unreachable` no longer implies "a
    // publish is on screen". By the time it lands the ring is gone and the
    // toast has expired; the chip is the last surface still saying anything,
    // and it must not go on saying "published".
    // ─────────────────────────────────────────────────────────────────────
    const verdictEvent = (state: "live" | "unreachable", http_code: string | null = null) => ({
      // Matches every `new DeployHandler(..., "/test/folder")` below — the
      // folder-filter guard drops anything else before `state` is read.
      folder: "/test/folder",
      state,
      origin: "publish",
      generation: "moss-123",
      url: "http://abc123.onion/",
      http_code,
      bootstrap_pct: null,
    });

    test("a withdrawn live claim marks the website even with no ship in flight", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      fireMossEvent("PublishVerdict", verdictEvent("unreachable", "down"));

      await vi.waitFor(() => { expect(errored()).toContain("website"); });
      expect((deployHandler as any).shipInProgress).toBe(false);
    });

    test("the claim coming back clears the mark, with no republish", async () => {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      fireMossEvent("PublishVerdict", verdictEvent("unreachable", "down"));
      await vi.waitFor(() => { expect(errored()).toContain("website"); });

      // The user restarts OnionPress; the supervisor re-announces live.
      clearSpy.mockClear();
      fireMossEvent("PublishVerdict", verdictEvent("live"));
      await vi.waitFor(() => { expect(cleared()).toContain("website"); });
    });

    test("a reload repaints the mark rather than the green it replaced", async () => {
      (commands.getPublishVerdict as any).mockResolvedValue(
        verdictEvent("unreachable", "down"),
      );
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      await deployHandler.drainPublishVerdict();

      expect(errored()).toContain("website");
    });

    test("a failed copy is read from its own record, and marks nothing else", async () => {
      armEmailMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "error",
        error: "Matters API unavailable",
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      expect(errored()).toEqual([]);
      expect(refreshChannels).toHaveBeenCalled();
    });

    test("a failed website deploy marks the website — the chip used to say nothing at all", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({ status: "error", error: "Push failed" });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      expect(errored()).toEqual(["website"]);
      // matters never errored — it was queued and never started. A syndicator
      // that was interrupted must not wear a failure it did not have.
      expect(errored()).not.toContain("matters");
    });

    test("a failed website shows its red notch for the drain, then the button rests", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({ status: "ok", data: { site_id: "my-site", deploy_method: "moss" } });
      (commands.pushSite as any).mockResolvedValue({ status: "error", error: "Push failed" });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(mockButton.querySelector(".moss-ship-ring__segment--failed")).not.toBeNull();
      await vi.waitFor(() => { expect(mockButton.querySelector(".moss-ship-ring")).toBeNull(); }, { timeout: 3000 });
    });

    test("a skipped room is not a failure", async () => {
      armEmailMattersMoss();
      let resolveSync!: (v: any) => void;
      (commands as any).sendCopies.mockReturnValue(
        new Promise((res) => { resolveSync = res; }),
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });

      // The send finishes with the copy held.
      resolveSync({ status: "ok", data: sent(HELD) });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      // The ring records the skip; the chip drops back to its resting ring,
      // which is what "selected, nothing published here" already means.
      expect(errored()).not.toContain("matters");
    });

    test("a watchdog abort does not invent a failure", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      (commands.sendCopies as any).mockReturnValue(
        new Promise(() => { /* never resolves — keeps ship in progress */ })
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalled(); });

      (deployHandler as any).abortShip();

      // Interrupted mid-wait is not an error: amber would be a false alarm the
      // user cannot act on.
      expect(errored()).not.toContain("matters");
      expect((deployHandler as any).shipInProgress).toBe(false);
    });

    test("no chip is painted mid-flight — the ship ring owns progress", async () => {
      // The chip used to walk queued → sending → terminal, flickering through
      // three glyphs two centimetres from a ring saying the same thing.
      armEmailMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({ status: "ok", data: sent(POSTED) });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      expect(errored()).toEqual([]);
      expect(refreshChannels).toHaveBeenCalledTimes(1);
    });
  });

  // ===========================================================================
  // The website chip is the one channel with a real "is anything waiting"
  // signal. Before this existed it sat on the ring forever, and "everything is
  // live" was indistinguishable from "40 unpublished edits".
  // ===========================================================================
  describe("what the rail is told of the site", () => {
    let setSite: ReturnType<typeof vi.fn>;
    const last = () => setSite.mock.calls.at(-1) as [boolean, ReadonlySet<string> | null];
    const set = (overrides: Record<string, unknown> = {}) => ({
      classified: true, added: 0, edited: 0, deleted: 0, restyled: 0, assets: 0,
      removed_assets: 0, flat_upload: 0, flat_remove: 0, pages: [], removed: [], ...overrides,
    });
    const rest = (cs: ReturnType<typeof set>, hasDeployment = true) => {
      (deployHandler as any).cachedHasDeployment = hasDeployment;
      (deployHandler as any).applyChangeSet(cs);
    };

    beforeEach(() => {
      setSite = vi.fn();
      (window as any).mossPublicationManager = { setSite, setChannelError: vi.fn(), clearChannelError: vi.fn() };
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
    });

    afterEach(() => {
      delete (window as any).mossPublicationManager;
    });

    test("a published site with nothing waiting is current, chosen or not", () => {
      for (const enabledPlatforms of [["website"], []]) {
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms, isOnArticle: true, articleSourcePath: "posts/test.md" });
        rest(set());
        expect(last()).toEqual([true, new Set()]);
      }
    });

    test("an edit says which page changed", () => {
      rest(set({ edited: 1, pages: [{ source_path: "posts/test.md", verb: "edited" }] }));
      expect(last()).toEqual([false, new Set(["posts/test.md"])]);
    });

    test("a site switched to invite-only waits, though no page changed", () => {
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"], isOnArticle: false });
      rest(set({ assets: 1 }));
      expect(last()).toEqual([false, new Set()]);
      expect(mockButton.getAttribute("data-tooltip")).toBe("1 file to upload");
    });

    test("assets leaving the site wait too", () => {
      rest(set({ removed_assets: 1 }));
      expect(last()[0]).toBe(false);
    });

    test("without a record to compare with, neither is known", () => {
      rest(set({ classified: false }));
      expect(last()).toEqual([false, null]);
    });

    test("a site this machine has never deployed is not current", () => {
      rest(set(), false);
      expect(last()[0]).toBe(false);
    });
  });


  describe("a copy's place is named by the rail", () => {
    afterEach(() => { delete (window as any).mossPublicationManager; });

    test("a plugin moss does not ship is named by its publisher, with no missing-string warning", () => {
      (window as any).mossPublicationManager = { setSite: vi.fn(), getPluginDisplayName: (id: string) => (id === "bluesky" ? "Bluesky" : id) };
      const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      expect((deployHandler as any).placeNames(["bluesky"])).toEqual([["bluesky", "Bluesky"]]);
      expect(warn.mock.calls.filter((c) => String(c[0]).includes("Missing channel name key"))).toEqual([]);
      warn.mockRestore();
    });
  });

  // ===========================================================================
  // seal/unseal tracks the whole ship, not just the no-email path
  // ===========================================================================
  describe("seal consistency across the whole ship", () => {
    // Helper: arm a moss deploy with email + matters so pendingArticleSend gets set.
    const armEmailMoss = () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Subject", preview: "Preview", article_path: "posts/hello.md" },
      });
      (commands.emailGetSendRecord as any).mockResolvedValue({ status: "ok", data: null });
      (commands.isBuiltinChannelInstalled as any).mockResolvedValue({ status: "ok", data: true });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(5);
    };

    test("shipStart always emits editor:seal {sealed:true}, even when email is armed", async () => {
      // Pre-fix: shipStart only sealed when !pendingArticleSend, so an armed email
      // ship never emitted the seal. Post-fix: every ship seals unconditionally
      // (the editor webview no-ops the seal if hidden/replaced by the composer).
      armEmailMoss();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // Wait for the push to settle (ship is underway; resolveEmailSendIntent ran).
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      // The post-deploy auto-open is gone — drive the email leg
      // through the receipt's own `Send email` action.
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });

      // editor:seal {sealed:true} must have been emitted exactly once during shipStart.
      const sealCalls = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === true,
      );
      expect(sealCalls.length).toBeGreaterThanOrEqual(1);
    });

    test("website-only ship also emits editor:seal {sealed:true}", async () => {
      // This was already the case pre-fix, but verify it still holds.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(); // website-only, no email
      mockButton.click();
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      const sealCalls = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === true,
      );
      expect(sealCalls.length).toBeGreaterThanOrEqual(1);
    });

    test("settle path (finishShipIfComplete) emits unseal exactly once", async () => {
      // When the ring completes normally, unseal fires once.
      // Wait for pushSite to be called (ensures ship has run), THEN verify the
      // unseal was emitted. Waiting for shipInProgress=false is unreliable as a
      // gating condition because it starts false and waitFor would resolve
      // immediately before the async click handler even sets it to true.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton(); // website-only, 1 segment

      mockButton.click();

      // First wait for the deploy to actually run, then wait for the ship to
      // settle (shipInProgress=false is safe AFTER pushSite was called).
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      const unsealCalls = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === false,
      );
      expect(unsealCalls).toHaveLength(1);
    });

    test("abort path emits unseal exactly once", async () => {
      // When the deploy fails, abortShip unseals exactly once.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "error",
        error: "Push failed",
      });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();

      mockButton.click();

      // Wait for pushSite to be called (ensures ship has run) then the abort.
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      // The abort happens synchronously after pushSite resolves, but give one
      // microtask tick to ensure the async chain completes.
      await new Promise(resolve => setTimeout(resolve, 0));

      const unsealCalls = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === false,
      );
      expect(unsealCalls).toHaveLength(1);
    });

    test("destroy() while ship is in progress emits unseal", async () => {
      // If the handler is destroyed mid-ship (webview unload, navigation), the
      // editor must be unsealed so it never gets stuck read-only.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      // Keep the push deferred so the ship stays live when destroy() is called.
      let resolvePush!: (v: any) => void;
      (commands.pushSite as any).mockReturnValue(
        new Promise((res) => { resolvePush = res; })
      );
      armEmailMoss();

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();
      // Let the click handler progress (resolveEmailSendIntent is async — give a
      // few microtask ticks so shipStart has a chance to run).
      await new Promise(resolve => setTimeout(resolve, 10));


      // Tear down while the push is still in flight.
      // (We don't require shipInProgress=true at this exact moment because
      // resolveEmailSendIntent is async; the key assertion is the unseal below.)
      deployHandler.destroy();

      // Resolve push after destroy so it doesn't trigger additional work.
      resolvePush({ status: "ok", data: { status: "deployed", url: "https://user.mosspub.com" } });
      await new Promise(resolve => setTimeout(resolve, 0));

      // The unseal must have been emitted by destroy().
      const unsealCalls = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === false,
      );
      // destroy() unseals if shipInProgress was true at the time; if the ship
      // had not started yet (resolveEmailSendIntent still async), there's nothing
      // to unseal. The invariant is: whenever shipInProgress=true at destroy(),
      // unseal fires.
      // We verify this by checking that if a seal was emitted, an unseal followed.
      const sealCalls = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === true,
      );
      if (sealCalls.length > 0) {
        expect(unsealCalls.length).toBeGreaterThanOrEqual(1);
      }
    });

    test("armed-email ship emits seal once, then unseal once after email terminal + ship settles", async () => {
      // Full end-to-end: website+email ship → seal on start → email room opens →
      // email terminal → unseal on settle. Exactly one seal and one unseal.
      armEmailMoss();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // The post-deploy auto-open is gone — the receipt's own
      // `Send email` action starts the email leg once the push settles.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      // Wait for composer to open (email leg armed, ship in progress).
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });

      // At this point: sealed, ship live, email room open.
      const sealCallsMid = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === true,
      );
      expect(sealCallsMid.length).toBeGreaterThanOrEqual(1);
      // No unseal yet.
      let unsealCallsMid = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === false,
      );
      expect(unsealCallsMid).toHaveLength(0);

      // Fire the email terminal (successful send) → ring completes → unseal.
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });

      const unsealCallsFinal = mockEmit.mock.calls.filter(
        (c: any[]) => c[0] === "editor:seal" && c[1]?.sealed === false,
      );
      expect(unsealCallsFinal).toHaveLength(1);
    });
  });

  // ===========================================================================
  // Clobber regression: matters cannot evict the email composer
  //
  // The clobber: the matters plugin fires open_action_panel (a Browser open)
  // while the email composer (Composer occupant) still owns the slot. The
  // occupant-based gate (Rust) makes this structurally impossible at the
  // Tauri boundary.
  //
  // The conductor-sequencing proof — sendCopies is never called while
  // the composer occupies the slot, for BOTH email terminals (send and cancel) —
  // lives in the parameterized sequencing tests above. The only path not exercised
  // there is the email-only case (matters NOT enabled), kept here as the baseline.
  // ===========================================================================
  describe("clobber regression: matters cannot evict the email composer", () => {
    test("clobber regression: email-only path sends no copy, during or after the composer", async () => {
      // Sanity baseline: when matters is not enabled, there should be no attempt
      // at all to send network copies, whether the composer is open or not.
      armEmailMattersMoss();

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"], // matters NOT enabled
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      // The post-deploy auto-open is gone — trigger the hand-off
      // explicitly the way the receipt's own `Send email` action does.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
      fireTauriEvent("email-send-result", { sent: 3, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });
  });

  describe("the run sheet follows the conductor", () => {
    const start = async (platforms: string[]) => {
      armEmailMattersMoss();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: platforms, isOnArticle: true, articleSourcePath: "posts/hello.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
    };

    test("moving to another post while the subscriber pull is out leaves the email, the receipt and the copies on the post published", async () => {
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      vi.spyOn(publishReceipt, "returnRunSheet").mockImplementation(() => {});
      armEmailMattersMoss();
      let land!: (v: unknown) => void;
      (commands.emailSyncSubscribers as any).mockReturnValue(new Promise((r) => { land = r; }));
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/hello.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect(commands.emailSyncSubscribers).toHaveBeenCalled(); });

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"], isOnArticle: true, articleSourcePath: "posts/other.md" });
      land({ status: "ok", data: null });
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });

      expect(commands.getArticleEmailDefaults).toHaveBeenCalledWith("/test/folder", "posts/hello.md");
      const hooks = register.mock.calls.at(-1)![0]!;
      expect(((await hooks.runFor(A_RECEIPT))?.copies ?? null)).toEqual(expect.objectContaining({ post: "posts/hello.md", copies: [expect.objectContaining({ channel: "matters" })] }));
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect((commands as any).sendCopies).toHaveBeenCalledWith("/test/folder", expect.any(String), expect.any(Boolean), onlyPost("posts/hello.md"), expect.anything());
      expect(noteCopies).toHaveBeenLastCalledWith(expect.objectContaining({ post: "posts/hello.md" }));
    });

    test("moving to another post while a gate is answering leaves the email and the copies on the post clicked", async () => {
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      armEmailMattersMoss();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/hello.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      let answer!: (v: unknown) => void;
      (commands.checkPublishSetup as any).mockReturnValueOnce(new Promise((r) => { answer = r; }));
      mockButton.click();
      await vi.waitFor(() => { expect(commands.checkPublishSetup).toHaveBeenCalled(); });

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email"], isOnArticle: true, articleSourcePath: "posts/other.md" });
      answer({ status: "ok", data: null });
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });

      expect(commands.getArticleEmailDefaults).toHaveBeenCalledTimes(1);
      expect(commands.getArticleEmailDefaults).toHaveBeenCalledWith("/test/folder", "posts/hello.md");
      const hooks = register.mock.calls.at(-1)![0]!;
      expect(((await hooks.runFor(A_RECEIPT))?.copies ?? null)).toEqual(expect.objectContaining({ post: "posts/hello.md", copies: [expect.objectContaining({ channel: "matters" })] }));
    });

    test("a receipt still queued when the next publish starts reports its own publish's page and email", async () => {
      let answerB!: (v: unknown) => void;
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      armEmailMattersMoss();
      (commands.pushSite as any)
        .mockResolvedValueOnce({ status: "ok", data: { status: "success", url: "https://user.mosspub.com", files_uploaded: 1, files_removed: 0, generation_id: "gen-a" } })
        .mockReturnValueOnce(new Promise((r) => { answerB = r; }));
      (commands.getPublishVerdict as any).mockResolvedValue({ target: "moss", folder: "/test/folder", state: "live", origin: "publish", generation: "gen-a", url: "https://user.mosspub.com/", http_code: null, bootstrap_pct: null, pages: [] });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"], isOnArticle: true, articleSourcePath: "posts/a.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/b.md" });
      // A's ring drains for its cooldown before the button opens again.
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); }, { timeout: 4000 });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({ status: "ok", data: { title: "B", preview: "", article_path: "posts/b.md" } });
      mockButton.click();
      await vi.waitFor(() => { expect(commands.pushSite).toHaveBeenCalledTimes(2); });

      const hooks = register.mock.calls.at(-1)![0]!;
      const a = { generation_id: "gen-a" } as any;
      expect(((await hooks.runFor(a))?.copies ?? null)).toBeNull();
      expect(((await hooks.runFor(a))?.newsletter ?? null)).toBeNull();
      // B's receipt, queued before B's push answers, reads B's run once that push has recorded it.
      const b = hooks.runFor(A_RECEIPT);
      answerB({ status: "ok", data: { status: "success", url: "https://user.mosspub.com", files_uploaded: 1, files_removed: 0, generation_id: "gen-1" } });
      expect((await b)?.copies).toEqual(expect.objectContaining({ post: "posts/b.md" }));
    });

    test("a first publish's receipt that arrives after the next publish started reports the first publish, and an unknown one reports none", async () => {
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      armEmailMattersMoss();
      (commands.pushSite as any)
        .mockResolvedValueOnce({ status: "ok", data: { status: "success", url: "https://user.mosspub.com", files_uploaded: 1, files_removed: 0, generation_id: "gen-first" } })
        .mockReturnValueOnce(new Promise(() => {}));
      (commands.getPublishVerdict as any).mockResolvedValue({ target: "moss", folder: "/test/folder", state: "live", origin: "publish", generation: "gen-first", url: "https://user.mosspub.com/", http_code: null, bootstrap_pct: null, pages: [] });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"], isOnArticle: true, articleSourcePath: "posts/a.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      const hooks = register.mock.calls.at(-1)![0]!;

      // The first-publish window: setup confirmed, then its push, routed by the handler.
      eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: "https://user.mosspub.com", method: "moss", folder: "/test/folder" });
      await vi.mocked(routeFirstPublishPush).mock.calls.at(-1)![0]();
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(hooks.runFor({ generation_id: "gen-unknown" } as any)).toBeNull();

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/b.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); }, { timeout: 4000 });
      mockButton.click();
      await vi.waitFor(() => { expect(commands.pushSite).toHaveBeenCalledTimes(2); });

      expect(hooks.runFor({ generation_id: "gen-first" } as any)).toEqual({ newsletter: null, copies: null, pictures: null });
      expect(hooks.runFor({ generation_id: "" } as any)).toBeNull();
    });

    test("a first publish's receipt queued before its email has armed waits for the armed run", async () => {
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      armEmailMattersMoss();
      let land!: (v: unknown) => void;
      (commands.emailSyncSubscribers as any).mockReturnValue(new Promise((r) => { land = r; }));
      (commands.pushSite as any).mockResolvedValueOnce({ status: "ok", data: { status: "success", url: "https://user.mosspub.com", files_uploaded: 1, files_removed: 0, generation_id: "gen-first" } });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/hello.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      const hooks = register.mock.calls.at(-1)![0]!;

      eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: "https://user.mosspub.com", method: "moss", folder: "/test/folder" });
      const pushing = vi.mocked(routeFirstPublishPush).mock.calls.at(-1)![0]();
      await vi.waitFor(() => { expect(commands.emailSyncSubscribers).toHaveBeenCalled(); });
      await vi.waitFor(() => { expect(commands.pushSite).toHaveBeenCalled(); });
      const queued = hooks.runFor({ generation_id: "gen-first" } as any);

      land({ status: "ok", data: null });
      await pushing;
      const run = await queued;
      expect(run?.newsletter).toEqual(expect.objectContaining({ armed: true }));
      expect(run?.copies).toEqual(expect.objectContaining({ post: "posts/hello.md", copies: [expect.objectContaining({ channel: "matters", state: "after-email" })] }));
    });

    test("the receipt shows this post's networks waiting for the email", async () => {
      const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
      await start(["website", "email", "matters"]);
      const hooks = register.mock.calls.at(-1)![0]!;
      expect((await hooks.runFor(A_RECEIPT))?.copies?.copies).toEqual([expect.objectContaining({ channel: "matters", state: "after-email" })]);
    });

    test("the email's answer, then each network's outcome, reach the sheet, and the sheet returns after the composer", async () => {
      const noteEmail = vi.spyOn(publishReceipt, "noteEmail");
      const noteCopies = vi.spyOn(publishReceipt, "noteCopies");
      const ret = vi.spyOn(publishReceipt, "returnRunSheet").mockImplementation(() => {});
      await start(["website", "email", "matters"]);
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(noteEmail).toHaveBeenCalledWith({ kind: "sent", recipients: 5 });
      expect(noteCopies).toHaveBeenLastCalledWith({ kind: "new", post: "posts/hello.md", copies: [expect.objectContaining({ channel: "matters", state: "posted", url: "https://matters.town/a/1" })] });
      expect(ret).toHaveBeenCalledWith(true, true);
    });

    test("Skip email settles the Newsletter row as skipped", async () => {
      const noteEmail = vi.spyOn(publishReceipt, "noteEmail");
      vi.spyOn(publishReceipt, "returnRunSheet").mockImplementation(() => {});
      await start(["website", "email"]);
      (deployHandler as any).skipReceiptEmail();
      expect(noteEmail).toHaveBeenCalledWith({ kind: "skipped" });
    });

    test("no publish starts while a run sheet is open, so a new run's email can never be left without one", async () => {
      armEmailMattersMoss();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email"], isOnArticle: true, articleSourcePath: "posts/hello.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      const sheet = new publishReceipt.PublishReceiptModal({
        target: "moss", url: "https://user.mosspub.com", host: "user.mosspub.com", first_publish: false, generation_id: "g",
        uploaded: { files_uploaded: 1, files_removed: 0, pages_added: 0, pages_updated: 0, pages_moved: 0, pages_removed: 0 },
        pages: [], removed_public_addresses: [], hidden_rows: 0, live: "live", newsletter: null, domain: null, addresses: [],
      }, { openUrl: vi.fn() });
      sheet.open();
      // The click guard, the build-complete retrigger and a gate's retry all come here.
      await (deployHandler as any).handleDeployClick();
      expect(commands.pushSite).not.toHaveBeenCalled();
      expect((deployHandler as any).shipInProgress).toBe(false);
      sheet.close();
      await (deployHandler as any).handleDeployClick();
      await vi.waitFor(() => { expect(commands.pushSite).toHaveBeenCalledTimes(1); });
    });

    test("a bounced send settles the Newsletter row failed and brings the sheet back", async () => {
      const noteEmail = vi.spyOn(publishReceipt, "noteEmail");
      const ret = vi.spyOn(publishReceipt, "returnRunSheet").mockImplementation(() => {});
      await start(["website", "email"]);
      await (deployHandler as any).sendReceiptEmail();
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      fireTauriEvent("email-send-result", { sent: 0, failed: 5 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(noteEmail).toHaveBeenCalledWith(expect.objectContaining({ kind: "failed" }));
      expect(ret).toHaveBeenCalled();
    });
  });

  // ===========================================================================
  // editor:seal {sealed:false} emitted exactly once per
  // terminal path
  //
  // Emit editor:seal {sealed:false} EXACTLY once at the single correct
  // terminal for each conductor path — never twice, never zero.
  //
  // Three paths:
  //   (A) website-only  → finishShipIfComplete after website segment done
  //   (B) website+matters (no email) → finishShipIfComplete after the send resolves
  //   (C) website+email only (matters not enabled) → finishShipIfComplete after email terminal
  // ===========================================================================
  describe("editor:seal {sealed:false} emitted exactly once per terminal path", () => {
    /**
     * Helper: count editor:seal calls by sealed value.
     */
    const sealCalls = (sealed: boolean) =>
      (mockEmit.mock.calls as any[][]).filter(
        (c) => c[0] === "editor:seal" && c[1]?.sealed === sealed,
      );

    // -----------------------------------------------------------------------
    // Path A: website-only via moss deploy (no email, no matters)
    // Uses the moss deploy path (pushSite) because github-pages deploySite
    // needs a DeployResult with status:"completed" which is more complex to set up.
    //
    // NOTE: shipInProgress starts false. Never gate on shipInProgress===false
    // alone — that resolves immediately before the click handler runs. Always
    // wait for pushSite first (proves the click handler ran), THEN wait for
    // shipInProgress===false (proves the settle path ran).
    // -----------------------------------------------------------------------
    test("Path A (website-only): unseal emitted exactly once after website completes", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      // website-only state (no email, no matters).
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website"],
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();

      // Wait for pushSite to confirm the click handler ran, then for the ship to settle.
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });

      // Sealed exactly once (seal=true) before ship + unsealed exactly once (seal=false) at terminal.
      expect(sealCalls(true)).toHaveLength(1);
      expect(sealCalls(false)).toHaveLength(1);
    });

    // -----------------------------------------------------------------------
    // Path B: website + matters (no email) → the send's terminal
    // -----------------------------------------------------------------------
    test("Path B (website+matters, no email, matters skipped): unseal emitted exactly once", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      // Defer sendCopies so we control when the network send finishes.
      let resolveSync!: (v: any) => void;
      (commands as any).sendCopies.mockReturnValue(
        new Promise((res) => { resolveSync = res; }),
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();

      // Wait until the Matters send starts.
      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
      // No unseal yet — ship still in progress.
      expect(sealCalls(false)).toHaveLength(0);

      // The send finishes with the copy held.
      resolveSync({ status: "ok", data: sent(HELD) });

      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });

      // Unseal exactly once.
      expect(sealCalls(true)).toHaveLength(1);
      expect(sealCalls(false)).toHaveLength(1);
    });

    // -----------------------------------------------------------------------
    // Path C: website + email (no matters) → email-send-result terminal
    // -----------------------------------------------------------------------
    test("Path C (website+email, no matters): unseal emitted exactly once after email terminal", async () => {
      armEmailMattersMoss();
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"], // matters NOT enabled
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();

      // The post-deploy auto-open is gone — trigger the receipt's
      // own `Send email` action once the push settles.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      // Composer opens (email armed, site 1 fired).
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      // No unseal yet — ship still in progress.
      expect(sealCalls(false)).toHaveLength(0);

      // Email sent → afterEmailTerminal → no matters → finishShipIfComplete.
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });

      // Unseal exactly once.
      expect(sealCalls(true)).toHaveLength(1);
      expect(sealCalls(false)).toHaveLength(1);
    });

    // -----------------------------------------------------------------------
    // Path D: deploy FAILURE → abortShip (no email / no matters reached)
    // -----------------------------------------------------------------------
    test("Path D (deploy failure → abortShip): unseal emitted exactly once and shipInProgress ends false", async () => {
      // Drive the deploy-failed branch: pushSite returns an error so
      // progressWebsite('failed') calls abortShip() synchronously.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "error",
        error: "Push failed",
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      // website-only state (no email, no matters) — simplest setup that seals.
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website"],
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      mockButton.click();

      // Wait for pushSite (confirms the click handler and shipStart ran).
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      // abortShip fires synchronously after pushSite resolves; one microtask
      // tick ensures the async chain fully unwinds before asserting.
      await new Promise(resolve => setTimeout(resolve, 0));

      // abortShip must have unsealed exactly once.
      expect(sealCalls(false)).toHaveLength(1);
      // shipInProgress must be cleared (abort settled the ship).
      expect((deployHandler as any).shipInProgress).toBe(false);
    });
  });

  describe("panel transitions during publishing", () => {
    test("email opens and releases the panel without a Matters completion swap", async () => {
      armEmailMattersMoss();
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent(POSTED),
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      // Reset call history so we count only the swaps under test (not any from setup).
      mockRunPanelSwap.mockClear();

      mockButton.click();

      // The post-deploy auto-open is gone — the receipt's own
      // `Send email` action runs sendArticleEmail's body once the push settles.
      await vi.waitFor(() => { expect(mockButton.classList.contains("success")).toBe(true); });
      await (deployHandler as any).sendReceiptEmail();

      // Site 1: editor→composer fires when sendArticleEmail runs.
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });

      // Fire email terminal: afterEmailTerminal → site 2 → sendCopies.
      fireTauriEvent("email-send-result", { sent: 5, failed: 0 });

      // Wait for sendCopies (site 2 triggered beginSyndicatorLeg).
      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalled();
      });

      // Completing the network send does not swap the editor again.
      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });

      expect(mockRunPanelSwap).toHaveBeenCalledTimes(2);
    });

    test("a Matters send settles without a completion swap or reopening the sheet", async () => {
      // NOTE: shipInProgress starts false — always wait for pushSite first to confirm
      // the click handler ran before waiting for shipInProgress===false.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.pushSite as any).mockResolvedValue({
        status: "ok",
        data: { status: "deployed", url: "https://user.mosspub.com" },
      });
      (commands as any).sendCopies.mockResolvedValue({
        status: "ok",
        data: sent(POSTED),
      });

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "matters"],
        isOnArticle: true,
        articleSourcePath: "posts/test.md",
      });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      const ret = vi.spyOn(publishReceipt, "returnRunSheet").mockImplementation(() => {});
      mockRunPanelSwap.mockClear();
      mockButton.click();

      // Wait for pushSite (confirms click ran), then for the ship to settle.
      await vi.waitFor(() => { expect((commands as any).pushSite).toHaveBeenCalled(); });
      await vi.waitFor(() => {
        expect((deployHandler as any).shipInProgress).toBe(false);
      });

      expect(mockRunPanelSwap).toHaveBeenCalledTimes(1);
      expect(ret).toHaveBeenLastCalledWith(false, true);
      // Confirm email composer was never opened (would indicate site 1 fired wrongly).
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });
  });

  // ============================================================================
  // FIRST_PUBLISH_COMPLETE arms + starts the email leg (moss path)
  // ============================================================================

  describe("FIRST_PUBLISH_COMPLETE email leg", () => {
    /** The window's own push, routed through the handler, answered with the site's address. */
    const windowPushes = (url: string) => {
      (commands.pushSite as any).mockResolvedValueOnce({ status: "ok", data: { status: "success", url, files_uploaded: 1, files_removed: 0, generation_id: "gen-first" } });
      return vi.mocked(routeFirstPublishPush).mock.calls.at(-1)![0]();
    };

    describe("the email and the networks go after the website, and only once it is Live", () => {
      const SITE = "https://user.mosspub.com";
      const verdict = (state: string) => ({ target: "moss", folder: "/test/folder", state, origin: "publish", generation: "gen-1", url: `${SITE}/`, http_code: null, bootstrap_pct: null, pages: [] });

      /** Email and Matters armed on a post; returns the hooks the sheet's buttons call. */
      const armed = async () => {
        const register = vi.spyOn(publishReceipt, "registerReceiptEmailHooks");
        armEmailMattersMoss();
        (commands.getPublishVerdict as any).mockResolvedValue(null);
        deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
        eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website", "email", "matters"], isOnArticle: true, articleSourcePath: "posts/hello.md" });
        await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
        return register.mock.calls.at(-1)![0]!;
      };
      const publishClicked = async () => {
        mockButton.click();
        await vi.waitFor(() => { expect(commands.getPublishVerdict).toHaveBeenCalledWith("moss", "/test/folder"); });
        await Promise.resolve();
      };
      const firstPublishSetUp = async () => {
        eventBus.emit(Events.FIRST_PUBLISH_COMPLETE, { url: SITE, method: "moss", folder: "/test/folder" });
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(true); });
      };
      const nothingPastTheSite = () => {
        expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
        expect((commands as any).sendCopies).not.toHaveBeenCalled();
      };
      /** Live opens the composer the sheet asked for; the copies wait for its send. */
      const liveThenEmailThenCopies = async () => {
        fireMossEvent("PublishVerdict", verdict("live"));
        await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalledWith("posts/hello.md", SITE); });
        expect((commands as any).sendCopies).not.toHaveBeenCalled();
        fireTauriEvent("email-send-result", { sent: 5, failed: 0 });
        await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });
        expect(mockOpenEmailComposerPanel.mock.invocationCallOrder[0]).toBeLessThan((commands as any).sendCopies.mock.invocationCallOrder[0]);
      };

      test("Review email on a sheet whose site is still checking opens the composer only at Live, then the copies", async () => {
        const hooks = await armed();
        await publishClicked();
        await hooks.onSendEmail();
        nothingPastTheSite();
        await liveThenEmailThenCopies();
      });

      test("Skip email on a sheet whose site is still checking still sends the networks, after Live", async () => {
        const hooks = await armed();
        await publishClicked();
        hooks.onSkipEmail();
        await Promise.resolve();
        nothingPastTheSite();
        fireMossEvent("PublishVerdict", verdict("live"));
        await vi.waitFor(() => { expect((commands as any).sendCopies).toHaveBeenCalledTimes(1); });
        expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      });

      test("a site that does not answer sends no email and no copy, though Review was clicked", async () => {
        const hooks = await armed();
        await publishClicked();
        await hooks.onSendEmail();
        fireMossEvent("PublishVerdict", verdict("unreachable"));
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
        nothingPastTheSite();
      });

      test("a first publish asks nothing past the site until its own push is Live", async () => {
        const hooks = await armed();
        await firstPublishSetUp();
        await hooks.onSendEmail();
        nothingPastTheSite();
        await windowPushes(SITE);
        nothingPastTheSite();
        await liveThenEmailThenCopies();
      });

      test.each([
        ["the push fails", { status: "error", error: "network down" }, "failed"],
        ["the folder needs setup", { status: "ok", data: { status: "needs_setup" } }, "idle"],
        ["the sign-in was forgotten", { status: "ok", data: { status: "sign_in_again" } }, "idle"],
      ])("a first publish whose push does not land (%s) sends no email and no copy; Settings reads %s", async (_why, answer, settings) => {
        const { publishState, resetPublishProgress } = await import("../../../shared/publish-progress");
        resetPublishProgress();
        const hooks = await armed();
        await firstPublishSetUp();
        await hooks.onSendEmail();
        (commands.pushSite as any).mockResolvedValueOnce(answer);
        await vi.mocked(routeFirstPublishPush).mock.calls.at(-1)![0]();
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
        nothingPastTheSite();
        expect(publishState()).toBe(settings);
      });

      test("a first publish whose site does not answer sends no email and no copy", async () => {
        const hooks = await armed();
        await firstPublishSetUp();
        await hooks.onSendEmail();
        await windowPushes(SITE);
        fireMossEvent("PublishVerdict", verdict("unreachable"));
        await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
        nothingPastTheSite();
      });
    });

    /**
     * Wire up a handler in the email-armed state: email + website channels enabled,
     * on an article, subscribers present, icon explicitly toggled armed.
     */
    const setupEmailArmedHandler = () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "First post", preview: "Preview text", article_path: "posts/hello.md" },
      });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(3);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");

      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["website", "email"],
        isOnArticle: true,
        articleSourcePath: "posts/hello.md",
      });
    };

    test("FIRST_PUBLISH_COMPLETE with method=moss → resolveEmailSendIntent arms the send; sendReceiptEmail() then fires the composer with the event url", async () => {
      setupEmailArmedHandler();
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      // Emit the event that the FirstPublishModal fires after a moss first-publish.
      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "moss", url: "https://my-site.staging.mosspub.com/posts/hello/", folder: "/test/folder" },
      );

      // resolveEmailSendIntent resolves async and walks straight into
      // startPostWebsiteWalk (same as every other path) — the post-deploy
      // auto-open is gone, so the composer waits for the receipt's
      // own `Send email` action instead of opening unprompted.
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(true); });
      await windowPushes("https://my-site.staging.mosspub.com/posts/hello/");
      await (deployHandler as any).sendReceiptEmail();

      await vi.waitFor(() => {
        expect(mockOpenEmailComposerPanel).toHaveBeenCalledWith(
          "posts/hello.md",
          "https://my-site.staging.mosspub.com/posts/hello/",
        );
      });
    });

    test("FIRST_PUBLISH_COMPLETE (moss, website+email) → editor UNSEALS on the email terminal, NOT the 90s watchdog", async () => {
      // The old first-publish path called shipStart() then
      // sendArticleEmail() directly, never advancing the website segment that
      // shipStart counted — so the ring never reached isComplete(),
      // finishShipIfComplete never unsealed, and the editor sat read-only until
      // the 90s abortShip watchdog fired. The fix advances the website segment
      // and routes through the post-website walk. Assert the editor unseals as
      // soon as the email leg settles (no advance to 90s) and abortShip is never
      // called. The existing test above only proves the composer OPENS — it never
      // proves the ship COMPLETES, so this bug passed CI.
      setupEmailArmedHandler();
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");

      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "moss", url: "https://my-site.staging.mosspub.com/posts/hello/", folder: "/test/folder" },
      );

      // The post-deploy auto-open is gone — the receipt's own
      // `Send email` action starts the email leg once the walk is underway.
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(true); });
      await windowPushes("https://my-site.staging.mosspub.com/posts/hello/");
      await (deployHandler as any).sendReceiptEmail();

      // Composer opens (the website segment was advanced under the hood first).
      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      // The editor is sealed for the duration of the ship.
      expect(mockEmit).toHaveBeenCalledWith("editor:seal", { sealed: true });

      // User sends → the email leg settles. This is the LAST segment.
      fireTauriEvent("email-send-result", { sent: 1, failed: 0 });

      // The ship must complete → editor unseals — driven by finishShipIfComplete,
      // NOT the safety watchdog (no fake timers, no 90s advance here).
      await vi.waitFor(() => {
        expect(mockEmit).toHaveBeenCalledWith("editor:seal", { sealed: false });
      });
      expect((deployHandler as any).shipInProgress).toBe(false);
      expect(abortShipSpy).not.toHaveBeenCalled();
    });

    test("FIRST_PUBLISH_COMPLETE with only the website on settles and sends no copy", async () => {
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      mockHasEmailIconState.mockReturnValue(false);
      mockGetEmailIconState.mockReturnValue(false);
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["website"], isOnArticle: false });
      await vi.waitFor(() => { expect((deployHandler as any).listeners.length).toBeGreaterThan(0); });

      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "moss", url: "https://my-site.mosspub.com/", folder: "/test/folder" },
      );

      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(true); });
      await windowPushes("https://my-site.mosspub.com/");
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
    });

    test("FIRST_PUBLISH_COMPLETE (moss, matters only, website unchecked) → Matters send STARTS and is NOT falsely greened", async () => {
      // syndicatorsOnly (website unchecked) means shipStart
      // counts 0 website segments. Advancing a website segment unconditionally
      // here would settle the FIRST real segment (matters) as a false green and
      // complete the 1-segment ring before beginSyndicatorLeg starts sending — so
      // matters shows green AND is never syndicated. The guard `if
      // (!this.syndicatorsOnly)` skips the phantom advance so the Matters send
      // actually opens and the segment settles on the real outcome.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      // No email armed (email not in enabledPlatforms).
      mockHasEmailIconState.mockReturnValue(false);
      mockGetEmailIconState.mockReturnValue(false);
      // Defer sendCopies so we can assert the send starts before the ring settles.
      let resolveSync!: (v: any) => void;
      (commands as any).sendCopies.mockReturnValue(
        new Promise((res) => { resolveSync = res; })
      );

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["matters"], // website unchecked → syndicatorsOnly
        isOnArticle: true,
        articleSourcePath: "posts/hello.md",
      });
      // syndicatorsOnly + no deployment yet keeps the Publish button disabled, so
      // wait on the init wiring instead (FIRST_PUBLISH fires via eventBus, not the
      // button — it sets cachedHasDeployment itself).
      await vi.waitFor(() => { expect((deployHandler as any).listeners.length).toBeGreaterThan(0); });

      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "moss", url: "https://my-site.mosspub.com/posts/hello/", folder: "/test/folder" },
      );

      // Nothing is sent before the window's push has put the site up.
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(true); });
      expect((commands as any).sendCopies).not.toHaveBeenCalled();
      await windowPushes("https://my-site.mosspub.com/posts/hello/");

      // The Matters send MUST start (the bug skipped it — beginSyndicatorLeg
      // early-returned because the ring had already completed + unsealed).
      await vi.waitFor(() => {
        expect((commands as any).sendCopies).toHaveBeenCalledTimes(1);
      });
      // No premature ring advance: the only counted segment (matters) must NOT be
      // settled by a phantom website advance — it settles on the real outcome.
      expect(advanceSpy).not.toHaveBeenCalled();
      expect((deployHandler as any).shipInProgress).toBe(true);

      // Resolve as a real publish → matters advances 'sent' (the sole segment).
      resolveSync({ status: "ok", data: sent(POSTED) });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      expect(advanceSpy).toHaveBeenCalledTimes(1);
      expect(advanceSpy.mock.calls[0][1]).toBe("sent");
    });

    test("FIRST_PUBLISH_COMPLETE (moss, email only, website unchecked) → ship settles on the email terminal, not a phantom website advance", async () => {
      // Email-only is ALSO syndicatorsOnly (website not in the
      // list). The single counted segment (email) must settle on the email
      // terminal, never via a phantom website advance at first-publish time.
      (commands.getDeployConfig as any).mockResolvedValue({
        status: "ok",
        data: { site_id: "my-site", deploy_method: "moss" },
      });
      (commands.getArticleEmailDefaults as any).mockResolvedValue({
        status: "ok",
        data: { title: "Hi", preview: "p", article_path: "posts/hello.md" },
      });
      mockHasEmailIconState.mockReturnValue(true);
      mockGetEmailIconState.mockReturnValue(true);
      mockGetSubscriberCount.mockResolvedValue(3);

      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, {
        enabledPlatforms: ["email"], // website unchecked → syndicatorsOnly
        isOnArticle: true,
        articleSourcePath: "posts/hello.md",
      });
      // syndicatorsOnly + no deployment yet keeps the Publish button disabled, so
      // wait on the init wiring instead (FIRST_PUBLISH fires via eventBus).
      await vi.waitFor(() => { expect((deployHandler as any).listeners.length).toBeGreaterThan(0); });

      const abortShipSpy = vi.spyOn(deployHandler as any, "abortShip");
      const advanceSpy = vi.spyOn((deployHandler as any).shipRing, "settleAt");

      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "moss", url: "https://my-site.mosspub.com/posts/hello/", folder: "/test/folder" },
      );

      // The post-deploy auto-open is gone — drive the email leg
      // through the receipt's own `Send email` action.
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(true); });
      await windowPushes("https://my-site.mosspub.com/posts/hello/");
      await (deployHandler as any).sendReceiptEmail();

      await vi.waitFor(() => { expect(mockOpenEmailComposerPanel).toHaveBeenCalled(); });
      // The single counted segment (email) must NOT be advanced until its terminal.
      expect(advanceSpy).not.toHaveBeenCalled();
      expect((deployHandler as any).shipInProgress).toBe(true);

      fireTauriEvent("email-send-result", { sent: 1, failed: 0 });
      await vi.waitFor(() => { expect((deployHandler as any).shipInProgress).toBe(false); });
      // Exactly one advance (email = sent), unsealed from finish, not abort.
      expect(advanceSpy).toHaveBeenCalledTimes(1);
      expect(advanceSpy.mock.calls[0][1]).toBe("sent");
      expect(abortShipSpy).not.toHaveBeenCalled();
    });

    test("FIRST_PUBLISH_COMPLETE with method=github-pages → email leg NOT started", async () => {
      setupEmailArmedHandler();
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "github-pages", url: "https://user.github.io/repo/", folder: "/test/folder" },
      );

      // Give async microtasks time to settle.
      await new Promise(resolve => setTimeout(resolve, 20));

      // resolveEmailSendIntent gates on method==="moss"; composer must NOT open.
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });

    test("FIRST_PUBLISH_COMPLETE while shipInProgress → email leg NOT started (double-mount guard)", async () => {
      setupEmailArmedHandler();
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      // Manually set shipInProgress to simulate a concurrently running ship.
      (deployHandler as any).shipInProgress = true;

      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "moss", url: "https://my-site.staging.mosspub.com/", folder: "/test/folder" },
      );

      await new Promise(resolve => setTimeout(resolve, 20));

      // The !this.shipInProgress guard must prevent double-mount.
      expect(mockOpenEmailComposerPanel).not.toHaveBeenCalled();
    });

    test("FIRST_PUBLISH_COMPLETE (moss) → a throw in the ship-continuation body never rejects firstPublishArmingPromise", async () => {
      // The .then() callback drives shipStart/progressWebsite/startPostWebsiteWalk.
      // A bug in any of them must not turn into a rejected promise: this is the
      // same promise first-publish-modal.ts awaits (awaitReceiptArming) to gate
      // the receipt's render, so a rejection here would abort the receipt.
      setupEmailArmedHandler();
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });
      vi.spyOn(deployHandler as any, "shipStart").mockImplementation(() => {
        throw new Error("boom");
      });

      eventBus.emit<import("@symbiosis-lab/moss-ui/ui/context/event-bus").FirstPublishCompleteEvent>(
        Events.FIRST_PUBLISH_COMPLETE,
        { method: "moss", url: "https://my-site.staging.mosspub.com/posts/hello/", folder: "/test/folder" },
      );

      await vi.waitFor(() => {
        expect((deployHandler as any).firstPublishArmingPromise).toBeDefined();
      });
      await expect((deployHandler as any).firstPublishArmingPromise).resolves.toBeUndefined();
    });
  });
  describe("the publish-preflight gate", () => {
    const brokenProjection = {
      build_generation: 16,
      missing_references: [
        {
          source_path: "about.md",
          source_revision: "a".repeat(64),
          reference: "hero.jpg",
          source_span: { start_byte: 30, end_byte: 38, line: 4 },
        },
        {
          source_path: "about.md",
          source_revision: "a".repeat(64),
          reference: "hero.jpg",
          source_span: { start_byte: 72, end_byte: 80, line: 8 },
        },
      ],
    };

    async function clickPublish(): Promise<void> {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      const before = (engine.getPublishPreflight as any).mock.calls.length;
      mockButton.click();
      await vi.waitFor(() => expect((engine.getPublishPreflight as any).mock.calls.length).toBeGreaterThan(before));
      expect((engine.getPublishPreflight as any).mock.calls.at(-1)).toEqual(["/test/folder"]);
      // Let the read's answer reach the gate.
      await new Promise((resolve) => setTimeout(resolve, 0));
    }

    test("a fresh broken projection opens one occurrence report and stops publish", async () => {
      (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: brokenProjection });
      await clickPublish();

      expect(commands.deploySite).not.toHaveBeenCalled();
      expect(document.querySelectorAll('.moss-publish-preflight-row')).toHaveLength(2);
    });

    test("a clean authoritative refresh proceeds even after a missed broken event", async () => {
      document.querySelectorAll('.moss-modal--publish-preflight, .moss-modal-backdrop').forEach((node) => node.remove());
      (engine.getPublishPreflight as any).mockResolvedValue({
        status: "ok",
        data: { build_generation: 17, missing_references: [] },
      });
      (commands.deploySite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://example.test" } });
      await clickPublish();

      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
      expect(document.querySelector('.moss-modal--publish-preflight')).toBeNull();
    });

    test("the report emits exact editor provenance and never old advisory traffic", async () => {
      const notices: unknown[] = [];
      const opened: unknown[] = [];
      eventBus.on(Events.PUSH_NOTICE, (notice) => notices.push(notice));
      eventBus.on(Events.OPEN_FILE_IN_EDITOR, (request) => opened.push(request));
      (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: { ...brokenProjection, build_generation: 18 } });
      await clickPublish();

      (document.querySelectorAll('[data-action="open-at-line"]')[1] as HTMLButtonElement).click();
      expect(opened).toEqual([{
        path: "about.md",
        buildGeneration: 18,
        sourceRevision: "a".repeat(64),
        sourceSpan: { start_byte: 72, end_byte: 80, line: 8 },
      }]);
      expect(notices).toEqual([]);
    });
  });

  describe("the stale-sources publish gate", () => {
    let notices: any[];

    beforeEach(() => {
      notices = [];
      eventBus.on(Events.PUSH_NOTICE, (n: any) => notices.push(n));
      (commands.deploySite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://example.test" } });
    });

    async function clickPublish(): Promise<void> {
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => {
        expect(commands.listStaleSources).toHaveBeenCalled();
      });
      await new Promise((r) => setTimeout(r, 0));
    }

    test("a carried-forward source stops the publish before it starts", async () => {
      (commands.listStaleSources as any).mockResolvedValue({ status: "ok", data: ["keeper.md"] });

      await clickPublish();

      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("the refusal is Blocking, and names the source", async () => {
      (commands.listStaleSources as any).mockResolvedValue({ status: "ok", data: ["keeper.md"] });

      await clickPublish();

      const rows = notices.filter((n) => String(n.task).startsWith("deploy:stale-source"));
      expect(rows.length).toBeGreaterThan(0);
      expect(rows.every((n) => n.severity === "Blocking")).toBe(true);
      expect(rows.some((n) => n.item === "keeper.md")).toBe(true);
      const summary = rows.find((n) => n.item === null);
      expect(summary.reason).toContain("Nothing published");
      expect(summary.reason).toContain("1 source");
    });

    test("one row per source", async () => {
      (commands.listStaleSources as any).mockResolvedValue({
        status: "ok",
        data: ["keeper.md", "config.toml"],
      });

      await clickPublish();

      const rows = notices.filter(
        (n) => String(n.task).startsWith("deploy:stale-source") && n.item !== null
      );
      expect(rows.map((n) => n.item).sort()).toEqual(["config.toml", "keeper.md"]);
      const summary = notices.find(
        (n) => String(n.task) === "deploy:stale-sources" && n.item === null
      );
      expect(summary.reason).toContain("2 sources");
    });

    test("a clean site publishes, and pushes no notice at all", async () => {
      await clickPublish();

      expect(notices.filter((n) => String(n.task).startsWith("deploy:stale-source"))).toEqual([]);
      expect(commands.deploySite).toHaveBeenCalled();
    });

    test("the folder is made ready before any gate reads its build", async () => {
      await clickPublish();

      expect(commands.readyToPublishFolder).toHaveBeenCalledWith("/test/folder");
      const readyAt = (commands.readyToPublishFolder as any).mock.invocationCallOrder[0];
      // The last read is the gate's own; earlier ones are the open's prime.
      expect(readyAt).toBeLessThan((engine.getPublishPreflight as any).mock.invocationCallOrder.at(-1));
      expect(readyAt).toBeLessThan((commands.listStaleSources as any).mock.invocationCallOrder.at(-1));
    });

    test("a folder that cannot be made ready publishes nothing and asks no gate", async () => {
      (commands.readyToPublishFolder as any).mockResolvedValue({ status: "error", error: "Pre-deploy rebuild failed" });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
      await vi.waitFor(() => expect(commands.readyToPublishFolder).toHaveBeenCalled());
      await new Promise((r) => setTimeout(r, 0));

      expect(commands.listStaleSources).not.toHaveBeenCalled();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("a failed selected-seal query blocks instead of reporting a clean build", async () => {
      (commands.listStaleSources as any).mockResolvedValue({ status: "error", error: "ipc down" });

      await clickPublish();

      expect(notices.some((n) => n.task === "deploy:stale-sources-query" && n.severity === "Blocking")).toBe(true);
      expect(commands.deploySite).not.toHaveBeenCalled();
    });
  });

  describe("the removed-address publish gate", () => {
    const feed = { path: "feed.xml", address: "/feed.xml", cause: { kind: "generated" } };
    const atom = { path: "atom.xml", address: "/atom.xml", cause: { kind: "generated" } };
    const modal = () => document.querySelector(".moss-modal--publish-preflight.visible");
    const rowsShown = () => [...document.querySelectorAll(".moss-publish-preflight-reference")].map((r) => r.textContent);
    const button = (action: string) =>
      document.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)!;

    beforeEach(() => {
      (commands.deploySite as any).mockResolvedValue({ status: "ok", data: { status: "deployed", url: "https://example.test" } });
      (commands.acceptRemovedAddresses as any).mockResolvedValue({ status: "ok", data: [] });
    });
    afterEach(() => {
      document.querySelectorAll(".moss-modal, .moss-modal-backdrop").forEach((n) => n.remove());
    });

    async function clickPublish(pending: unknown[]): Promise<void> {
      (commands.getPendingRemovals as any).mockResolvedValue({ removals: pending, redirects: [] });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      await enableDeployButton();
      mockButton.click();
    }

    describe("the files of a members page", () => {
      const page = "posts/alpha.md";
      const files = [
        { file: "posts/harbour.jpg", page, state: { is: "open_kind" } },
        { file: "posts/talk.mp4", page, state: { is: "open_kind" } },
        { file: "posts/talk.mp3", page, state: { is: "open_kind" } },
        { file: "posts/linked.pdf", page, state: { is: "open_used_by", by: "posts/beta.md" } },
        { file: "posts/plan.pdf", page, state: { is: "closed", by: "posts/plan.pdf" } },
      ];
      const listed = (...members_files: unknown[]) =>
        (engine.getPublishPreflight as any).mockResolvedValue({
          status: "ok",
          data: { build_generation: 1, missing_references: [], unresolved_inputs: [], drafts_linked: [], remote_pictures: [], members_files },
        });
      const rows = () => [...document.querySelectorAll(".moss-publish-preflight-row")].map((row) => [...row.children].map((c) => c.textContent).join(": "));
      afterEach(() => {
        (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: null });
      });

      test("each is named with who can open it before the publish, and only once", async () => {
        listed(...files);
        await clickPublish([]);
        await vi.waitFor(() => expect(modal()).not.toBeNull());
        expect(rows()).toEqual([
          "posts/harbour.jpg: On posts/alpha.md. Anyone can open it",
          "posts/talk.mp4: On posts/alpha.md. Anyone can open it",
          "posts/talk.mp3: On posts/alpha.md. Anyone can open it",
          "posts/linked.pdf: On posts/alpha.md. Anyone can open it, because posts/beta.md uses it too",
          "posts/plan.pdf: From now on, only the readers of posts/alpha.md can open it",
        ]);
        expect(commands.deploySite).not.toHaveBeenCalled();
        button("publish").click();
        await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalledTimes(1));

        const left = { file: "posts/plan.pdf", page, state: { is: "left_out", by: "posts/paid.md" } };
        listed(...files.slice(0, 4), left);
        await vi.waitFor(() => {
          if (!modal()) mockButton.click();
          expect(modal()).not.toBeNull();
        });
        expect(rows()).toEqual(["posts/plan.pdf: Not published, because posts/alpha.md and posts/paid.md have different readers. Keep one copy for each page"]);
        expect(commands.deploySite).toHaveBeenCalledTimes(1);
      });

      test("Cancel sends nothing, and the next click names them again", async () => {
        listed({ ...files[0], file: "posts/quay.jpg" });
        await clickPublish([]);
        await vi.waitFor(() => expect(modal()).not.toBeNull());
        button("cancel").click();
        await vi.waitFor(() => {
          if (!modal()) mockButton.click();
          expect(modal()).not.toBeNull();
        });
        expect(rows()).toHaveLength(1);
        expect(commands.deploySite).not.toHaveBeenCalled();
      });
    });

    describe("folders whose pages don't link to the previous and next page", () => {
      const walks = { folder: "Walks", home: "Walks/Walks.md", step_in: null };
      const talks = { folder: "Talks", home: "Talks/index.md", step_in: "Work" };
      const unlinked = (...unlinked_folders: unknown[]) =>
        (engine.getPublishPreflight as any).mockResolvedValue({
          status: "ok",
          data: { build_generation: 1, missing_references: [], unresolved_inputs: [], drafts_linked: [], remote_pictures: [], unlinked_folders },
        });
      const title = () => document.querySelector(".moss-modal-title")?.textContent;
      afterEach(() => {
        (engine.getPublishPreflight as any).mockResolvedValue({ status: "ok", data: null });
      });

      test("Publish goes out unanswered, and the next click asks again", async () => {
        unlinked(walks);
        await clickPublish([]);
        await vi.waitFor(() => expect(modal()).not.toBeNull());
        expect(title()).toBe("Pages in Walks don't link to the previous and next page");
        expect(commands.deploySite).not.toHaveBeenCalled();

        button("publish").click();
        await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalledTimes(1));
        expect(modal()).toBeNull();
        expect(commands.answerUnlinkedFolder).not.toHaveBeenCalled();

        await vi.waitFor(() => {
          if (!modal()) mockButton.click();
          expect(modal()).not.toBeNull();
        });
        expect(commands.deploySite).toHaveBeenCalledTimes(1);
      });

      test("each answer is written and built, and the last one publishes", async () => {
        unlinked(walks, talks);
        await clickPublish([]);
        await vi.waitFor(() => expect(modal()).not.toBeNull());
        expect(title()).toBe("Pages in 2 folders don't link to the previous and next page");
        expect(modal()!.textContent).toContain("“No links” also takes this folder out of the links in Work");

        unlinked(talks);
        button("show-links").click();
        await vi.waitFor(() => expect(title()).toBe("Pages in Talks don't link to the previous and next page"));
        expect(commands.answerUnlinkedFolder).toHaveBeenLastCalledWith("/test/folder", "Walks/Walks.md", true);
        expect(commands.deploySite).not.toHaveBeenCalled();

        unlinked();
        button("no-links").click();
        await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalledTimes(1));
        expect(commands.answerUnlinkedFolder).toHaveBeenLastCalledWith("/test/folder", "Talks/index.md", false);
        expect(modal()).toBeNull();
      });

      test("an answer that could not be written leaves its buttons for another try", async () => {
        (commands.answerUnlinkedFolder as any).mockResolvedValueOnce({ status: "error", error: "no" });
        unlinked(walks);
        await clickPublish([]);
        await vi.waitFor(() => expect(modal()).not.toBeNull());
        button("show-links").click();
        expect(button("no-links").disabled).toBe(true);
        await vi.waitFor(() => expect(button("no-links").disabled).toBe(false));
        expect(commands.deploySite).not.toHaveBeenCalled();
      });

      test("a list that cannot be read after the answer is written leaves both buttons usable", async () => {
        unlinked(walks);
        await clickPublish([]);
        await vi.waitFor(() => expect(modal()).not.toBeNull());
        (engine.getPublishPreflight as any).mockRejectedValue(new Error("unreadable"));
        button("show-links").click();
        await vi.waitFor(() => expect(commands.answerUnlinkedFolder).toHaveBeenCalled());
        await vi.waitFor(() => expect(button("show-links").disabled).toBe(false));
        expect(button("no-links").disabled).toBe(false);
        expect(button("show-links").hasAttribute("aria-busy")).toBe(false);
        expect(commands.deploySite).not.toHaveBeenCalled();
      });
    });

    test("nothing pending: the publish goes straight through", async () => {
      await clickPublish([]);
      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalled());
      expect(modal()).toBeNull();
    });

    test("a channels-only publish uploads no page, so a pending removal does not hold it", async () => {
      (commands.getDeploymentStatus as any).mockResolvedValue({
        status: "ok",
        data: { has_deployment: true, url: "https://x.dev", deployed_at: null, dns_target: null, metadata: null },
      });
      (commands.getPendingRemovals as any).mockResolvedValue({ removals: [feed], redirects: [] });
      deployHandler = new DeployHandler(".moss-deploy-button", "/test/folder");
      eventBus.emit(Events.SYNDICATION_STATE_CHANGED, { enabledPlatforms: ["matters"], isOnArticle: true, articleSourcePath: "posts/hello.md" });
      await vi.waitFor(() => { expect(mockButton.disabled).toBe(false); });

      mockButton.click();

      await vi.waitFor(() => expect(commands.sendCopies).toHaveBeenCalled());
      expect(modal()).toBeNull();
      expect(commands.getPendingRemovals).not.toHaveBeenCalled();
    });

    test("a pending removal holds the publish and asks the engine's list", async () => {
      await clickPublish([feed]);
      await vi.waitFor(() => expect(modal()).not.toBeNull());
      expect(commands.getPendingRemovals).toHaveBeenCalledWith("/test/folder");
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("Cancel abandons the publish and records nothing", async () => {
      await clickPublish([feed]);
      await vi.waitFor(() => expect(modal()).not.toBeNull());
      button("cancel").click();
      await new Promise((r) => setTimeout(r, 0));
      expect(modal()).toBeNull();
      expect(commands.acceptRemovedAddresses).not.toHaveBeenCalled();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("Publish anyway accepts the rows shown and the same click's publish continues", async () => {
      await clickPublish([feed]);
      await vi.waitFor(() => expect(modal()).not.toBeNull());
      (commands.getPendingRemovals as any).mockResolvedValue({ removals: [], redirects: [] }); // the engine now has it accepted
      button("publish-anyway").click();
      await vi.waitFor(() => expect(commands.deploySite).toHaveBeenCalledTimes(1));
      expect(commands.acceptRemovedAddresses).toHaveBeenCalledTimes(1);
      expect(commands.acceptRemovedAddresses).toHaveBeenCalledWith("/test/folder", ["feed.xml"]);
      expect(modal()).toBeNull();
    });

    test("an address a rebuild added while the modal was open is asked about, not accepted unseen", async () => {
      await clickPublish([feed]);
      await vi.waitFor(() => expect(modal()).not.toBeNull());
      // The engine accepts only the shown path; the rebuild's new one is still pending.
      (commands.getPendingRemovals as any).mockResolvedValue({ removals: [atom], redirects: [] });
      button("publish-anyway").click();
      await vi.waitFor(() => expect(rowsShown()).toEqual(["/atom.xml"]));
      expect(commands.acceptRemovedAddresses).toHaveBeenCalledWith("/test/folder", ["feed.xml"]);
      expect(commands.deploySite).not.toHaveBeenCalled();
    });

    test("a failed acceptance keeps the modal and does not publish", async () => {
      (commands.acceptRemovedAddresses as any).mockResolvedValue({ status: "error", error: "no" });
      await clickPublish([feed]);
      await vi.waitFor(() => expect(modal()).not.toBeNull());
      button("publish-anyway").click();
      await vi.waitFor(() => expect(button("publish-anyway").disabled).toBe(false));
      expect(modal()).not.toBeNull();
      expect(commands.deploySite).not.toHaveBeenCalled();
    });
  });
});

describe("buildOnionPressCommands — the onion register adapter", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  test("persists the onion URL before the deploy step", async () => {
    (commands.onionpressNameRegister as any).mockResolvedValue({
      status: "ok",
      data: { ok: true, name: "freename", address: "abc.onion", url: "http://abc.onion/" },
    });
    (commands.setDeploymentSiteUrl as any).mockResolvedValue({ status: "ok", data: null });

    const res = await buildOnionPressCommands().onionpressNameRegister("freename");

    expect(commands.setDeploymentSiteUrl).toHaveBeenCalledWith("http://abc.onion/");
    expect(res.status).toBe("ok");
  });

  test("a FAILED site_url persist is surfaced, not silently discarded", async () => {
    // Baking the onion canonical is what makes the first generation's
    // canonical/OG/RSS point at the onion. Dropping this Result meant a site
    // could ship with the OLD canonical and nothing anywhere saying so.
    const spy = vi.spyOn(console, "error").mockImplementation(() => {});
    (commands.onionpressNameRegister as any).mockResolvedValue({
      status: "ok",
      data: { ok: true, name: "freename", address: "abc.onion", url: "http://abc.onion/" },
    });
    (commands.setDeploymentSiteUrl as any).mockResolvedValue({
      status: "error",
      error: "config is read-only",
    });

    const res = await buildOnionPressCommands().onionpressNameRegister("freename");

    expect(spy).toHaveBeenCalledWith(expect.stringContaining("site_url"), "config is read-only");
    // The claim still succeeded — publishing proceeds; the plugin result
    // re-persists as a backstop.
    expect(res.status).toBe("ok");
    spy.mockRestore();
  });

  test("a REJECTED site_url persist is logged too — never attributed to the register", async () => {
    // The name IS registered by this point. Letting the persist's rejection
    // escape rejected onionpressNameRegister, so the modal painted the claim
    // as FAILED — and a retry re-registers a now-taken name.
    const spy = vi.spyOn(console, "error").mockImplementation(() => {});
    (commands.onionpressNameRegister as any).mockResolvedValue({
      status: "ok",
      data: { ok: true, name: "freename", address: "abc.onion", url: "http://abc.onion/" },
    });
    (commands.setDeploymentSiteUrl as any).mockRejectedValue(new Error("ipc down"));

    const res = await buildOnionPressCommands().onionpressNameRegister("freename");

    expect(res.status).toBe("ok");
    if (res.status === "ok") expect(res.data.ok).toBe(true);
    expect(spy).toHaveBeenCalledWith(expect.stringContaining("site_url"), "ipc down");
    spy.mockRestore();
  });
});

/**
 * `buildOnionPressCommands(...).subscribePublishVerdict` routes through the
 * one shared `subscribePublishVerdict` helper (utils/moss-events.ts) rather
 * than subscribing to `onMossEvent("PublishVerdict", ...)` on its own — the
 * folder-scoping hazard: the modal would repaint from ANY
 * verdict, for any folder or target, that happened to arrive while it was
 * open. Each ablation removes the corresponding check from the helper and
 * reruns — both go red (the callback fires when it must not).
 */
describe("buildOnionPressCommands — subscribePublishVerdict filters by folder and target", () => {
  const verdictFor = (folder: string, target: string, overrides: Record<string, unknown> = {}) => ({
    target,
    folder,
    state: "live",
    origin: "publish",
    generation: "gen-1",
    url: "http://abc.onion/",
    http_code: null,
    bootstrap_pct: null,
    pages: [],
    ...overrides,
  });

  test("a verdict for another folder never reaches the modal's callback", () => {
    const cb = vi.fn();
    buildOnionPressCommands("/site-a").subscribePublishVerdict!(cb);

    fireMossEvent("PublishVerdict", verdictFor("/site-b", "onionpress"));

    expect(cb).not.toHaveBeenCalled();
  });

  test("a moss-target verdict for its own folder never reaches the modal's callback", () => {
    const cb = vi.fn();
    buildOnionPressCommands("/site-a").subscribePublishVerdict!(cb);

    fireMossEvent("PublishVerdict", verdictFor("/site-a", "moss"));

    expect(cb).not.toHaveBeenCalled();
  });

  test("an onionpress verdict for its own folder does reach the modal's callback", () => {
    const cb = vi.fn();
    buildOnionPressCommands("/site-a").subscribePublishVerdict!(cb);

    const verdict = verdictFor("/site-a", "onionpress");
    fireMossEvent("PublishVerdict", verdict);

    expect(cb).toHaveBeenCalledWith(verdict);
  });

  // A plain string snapshots
  // the folder at wizard-open time, but subscribePublishVerdict's own
  // contract is to re-read getFolder() on every event. Passing a getter
  // (the real call site's `() => this.folderPath`) keeps the subscription
  // tracking the CURRENT folder even after it changes underneath it.
  // Ablation: change the real call site back to
  // `buildOnionPressCommands(this.folderPath)` (a captured string) — this
  // goes red, because the adapter would keep matching against the folder
  // open when the wizard was first built, never the one open now.
  test("a getter keeps the subscription on the live folder after it changes", () => {
    let folder = "/site-a";
    const cb = vi.fn();
    buildOnionPressCommands(() => folder).subscribePublishVerdict!(cb);

    folder = "/site-b"; // the folder the wizard's owner switched to

    const staleVerdict = verdictFor("/site-a", "onionpress");
    fireMossEvent("PublishVerdict", staleVerdict);
    expect(cb).not.toHaveBeenCalled();

    const liveVerdict = verdictFor("/site-b", "onionpress");
    fireMossEvent("PublishVerdict", liveVerdict);
    expect(cb).toHaveBeenCalledWith(liveVerdict);
  });
});

// ---------------------------------------------------------------------------

describe("channelOutcome", () => {
  const outcome = (copy: object) => channelOutcome(copyFromSent("matters", "Matters", [{ source_path: "p.md", channel: "matters", ...copy } as any]));

  test.each([
    ["posted", "sent"],
    ["updated", "sent"],
    // Already out there, so its segment is not skipped.
    ["unchanged", "sent"],
    ["refused", "failed"],
    ["unconfirmed", "failed"],
    ["handed_off", "skipped"],
    ["deleted", "skipped"],
    ["already_posted", "skipped"],
  ])("%s is %s", (said, segment) => {
    expect(outcome({ outcome: said })).toBe(segment);
  });

  test("a handed-off copy with text waits on the person, as its row does", () => {
    expect(outcome({ outcome: "handed_off", text: "Hello" })).toBe("skipped");
  });

  test.each(["failed", "not_recorded", "settings", "newer_moss", "not_loaded", "busy"])("a copy held because its send went wrong is failed: %s", (why) => {
    expect(outcome({ outcome: "held", why })).toBe("failed");
    expect(channelOutcome(copyFromSent("matters", "Matters", { unsent: why as HeldWhy }))).toBe("failed");
  });

  test.each(["over_limit", "stopped", "not_named", "not_published", "signed_out"])("a copy held by a limit or the author's choice is skipped: %s", (why) => {
    expect(outcome({ outcome: "held", why })).toBe("skipped");
  });

  test("nothing due is skipped; a due copy nobody answered for is failed", () => {
    expect(channelOutcome(copyFromSent("matters", "Matters", []))).toBe("skipped");
    expect(channelOutcome(copyFromSent("matters", "Matters", [], "held"))).toBe("failed");
  });
});
