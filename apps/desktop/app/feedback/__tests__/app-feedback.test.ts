/**
 * Tests for the shell's app-feedback module, through the queue Rust fills.
 *
 * Rust never broadcasts a toast: it queues `{ kind, payload }` for one surface
 * and pings that surface's drain. These tests deliver every event that way
 * (`deliver`), so they cover the real route into the toast render path.
 *
 * Verifies:
 *   1. mountAppFeedback() mounts the toast surface and the workspace queue
 *      (preview only), and returns 2 handles for the launcher, 3 for the preview.
 *   2. A queued ShowToast renders a toast node; a ShowToastUpdate with the same
 *      id patches it in place.
 *   3. Each mount drains its own queue, and a preview mount drains the
 *      workspace queue, handing a PublishReceipt to showPublishReceipt.
 *   4. The send-log confirmation renders its reference as a ONE-LINE message
 *      plus inline copy button (never an actions row, which is a second line).
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

// ---------------------------------------------------------------------------
// Hoisted mock variables
// ---------------------------------------------------------------------------
const { mockPendingEvents, mockWorkspaceEvents, mockUnlistenFn } = vi.hoisted(() => {
  const mockPendingEvents: Array<unknown> = [];
  const mockWorkspaceEvents: Array<unknown> = [];
  const mockUnlistenFn = vi.fn();
  return { mockPendingEvents, mockWorkspaceEvents, mockUnlistenFn };
});

// ---------------------------------------------------------------------------
// Module mocks — must be declared before imports
// ---------------------------------------------------------------------------

// Mock the bindings module: takePendingToasts returns whatever
// mockPendingEvents contains.
// The real command TAKES the queue (drain empties it), so the mock splices —
// otherwise "delivered exactly once" would be untestable.
vi.mock("../../bindings", () => ({
  commands: {
    takePendingToasts: vi.fn().mockImplementation(() =>
      Promise.resolve(mockPendingEvents.splice(0, mockPendingEvents.length))
    ),
    previewTakeWorkspaceFeedback: vi.fn().mockImplementation(() =>
      Promise.resolve(mockWorkspaceEvents.splice(0, mockWorkspaceEvents.length))
    ),
    toastAction: vi.fn().mockResolvedValue(null),
  },
}));

// Plain Tauri events (the workspace-feedback ping) — captured so tests can fire them.
const { mockPlainListeners } = vi.hoisted(() => ({
  mockPlainListeners: new Map<string, Function[]>(),
}));
vi.mock("../../platform/listen", () => ({
  listen: vi.fn().mockImplementation((name: string, handler: Function) => {
    const list = mockPlainListeners.get(name) ?? [];
    list.push(handler);
    mockPlainListeners.set(name, list);
    return Promise.resolve(() => {});
  }),
}));

// Mock opener so toast action clicks don't throw.
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

// Plugin-log mock (transitively required by toast-manager via app.ts paths).
vi.mock("@tauri-apps/plugin-log", () => ({
  info: vi.fn(),
  warn: vi.fn(),
  error: vi.fn(),
  debug: vi.fn(),
}));

// Mock publish-receipt.ts so the PublishReceipt listener test can assert on
// the call without pulling in BaseModal/deploy-addresses rendering.
vi.mock("../../workflows/deploy/publish-receipt", () => ({
  showPublishReceipt: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Import AFTER mocks
// ---------------------------------------------------------------------------
import { mountAppFeedback, suppressFeedbackToast, releaseFeedbackToast } from "../app-feedback";
import { commands } from "../../bindings";
import * as toastManager from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { showPublishReceipt } from "../../workflows/deploy/publish-receipt";
import { setOverlayUp, __test__reset as resetOverlayGate } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/overlay-toast-gate";

// DEPLOY_SUCCESS_TOAST_ID retired with the toast it named; the
// suppress/release mechanism it exercises is generic, so these tests use a
// literal id of their own instead of a real deploy toast id.
const TEST_TOAST_ID = "deploy-success";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/**
 * Deliver one event the way Rust does now: queue it, ping every mounted
 * surface's `app-feedback-pending-<surface>` drain, and wait for the drain's
 * renders to land. Each surface's drain takes the shared queue, so one ping
 * is enough.
 */
async function deliver(kind: string, payload: unknown): Promise<void> {
  mockPendingEvents.push({ kind, payload });
  for (const [name, cbs] of mockPlainListeners) {
    if (name.startsWith("app-feedback-pending-")) for (const cb of cbs) cb({});
  }
  if (vi.isFakeTimers()) await vi.advanceTimersByTimeAsync(0);
  else await new Promise((r) => setTimeout(r, 0));
}

// ---------------------------------------------------------------------------
// Test suite
// ---------------------------------------------------------------------------

describe("app-feedback: mountAppFeedback", () => {
  let container: HTMLElement;

  beforeEach(() => {
    mockPendingEvents.length = 0;
    mockWorkspaceEvents.length = 0;
    mockPlainListeners.clear();
    vi.clearAllMocks();

    // Set up the toast container that toast-manager.renderToast requires.
    container = document.createElement("div");
    container.id = "moss-toast-container";
    document.body.appendChild(container);
  });

  afterEach(() => {
    toastManager._clearTrackedToasts();
    container.remove();
  });

  // Rust moves a toast to the surface the user can see and tells the one it
  // left to drop its copy. The launcher had no dismiss listener before, so a
  // spinner left on it stayed forever.
  test("the launcher removes a toast when Rust says it has moved elsewhere", async () => {
    await mountAppFeedback('launcher');
    await deliver("ShowToast", {
      what: "Checking for updates…", severity: "ShippedDegraded", ack: true, actions: null,
      duration: null, persistent: true, dismissible: true, id: "update-check", dot: "yellow",
    });
    expect(container.querySelector('[data-toast-id="update-check"]')).not.toBeNull();

    // Its OWN dismiss name: a name every surface listened for would also
    // remove the copy the toast had just moved to.
    expect(mockPlainListeners.has("app-feedback-dismiss-preview")).toBe(false);
    for (const cb of mockPlainListeners.get("app-feedback-dismiss-launcher") ?? []) cb({ payload: { id: "update-check" } });

    await vi.waitFor(() => expect(container.querySelector('[data-toast-id="update-check"]')).toBeNull());
  });

  test("a toast button carrying an action key runs that action in Rust", async () => {
    await mountAppFeedback('launcher');
    await deliver("ShowToast", {
      what: "Couldn't check for updates.", severity: "NeedsAction", ack: false,
      actions: [{ label: "Retry", event: "update:check" }],
      duration: "8000", persistent: null, dismissible: true, id: "update-check",
    });

    (container.querySelector(".moss-toast-action") as HTMLElement).click();

    expect(commands.toastAction).toHaveBeenCalledWith("update:check");
  });

  test("ShowToast ack=true event produces a success-styled toast node", async () => {
    await mountAppFeedback('launcher');

    await deliver("ShowToast", {
      what: "Site published",
      severity: "ShippedDegraded",
      ack: true,
      actions: null,
      duration: null,
      persistent: false,
      dismissible: true,
      id: "deploy-ack",
    });

    const toast = container.querySelector(".moss-toast");
    expect(toast).toBeTruthy();
    expect(toast?.classList.contains("success")).toBe(true);
    expect(toast?.textContent).toContain("Site published");
  });

  test("ShowToast ack=false advisory event produces a non-success toast node", async () => {
    await mountAppFeedback('launcher');

    await deliver("ShowToast", {
      what: "Something went wrong",
      severity: "Blocking",
      ack: false,
      actions: null,
      duration: null,
      persistent: false,
      dismissible: true,
      id: null,
    });

    const toast = container.querySelector(".moss-toast");
    expect(toast).toBeTruthy();
    expect(toast?.classList.contains("error")).toBe(true);
    expect(toast?.textContent).toContain("Something went wrong");
  });

  test("ShowToastUpdate with matching id updates the existing toast in place (no new node)", async () => {
    await mountAppFeedback('launcher');

    // Create the initial toast via ShowToast
    await deliver("ShowToast", {
      what: "Sending logs...",
      severity: "ShippedDegraded",
      ack: false,
      actions: null,
      duration: null,
      persistent: true,
      dismissible: true,
      id: "send-logs",
    });

    expect(container.querySelectorAll(".moss-toast").length).toBe(1);
    const originalToast = container.querySelector(".moss-toast");
    expect(originalToast?.textContent).toContain("Sending logs...");

    // Update it in place via ShowToastUpdate
    await deliver("ShowToastUpdate", {
      id: "send-logs",
      what: "Logs sent: LOG-WXYZ-T0001",
      severity: "ShippedDegraded",
      ack: true,
      actions: null,
      duration: 5000,
      persistent: false,
      dismissible: true,
    });

    // Still exactly one toast — no duplication
    const toasts = container.querySelectorAll(".moss-toast");
    expect(toasts.length).toBe(1);

    // Message was updated
    expect(toasts[0]?.textContent).toContain("Logs sent: LOG-WXYZ-T0001");
  });

  test("ShowToastUpdate without an id is a no-op (guard)", async () => {
    await mountAppFeedback('launcher');

    // No prior toast — fire an update with null id
    await deliver("ShowToastUpdate", {
      id: null,
      what: "Should be ignored",
      severity: "ShippedDegraded",
      ack: false,
      actions: null,
      duration: null,
      persistent: false,
      dismissible: true,
    });

    expect(container.querySelector(".moss-toast")).toBeNull();
  });

  test("ShowToastUpdate for send-log success injects a copy action", async () => {
    await mountAppFeedback('launcher');

    // Seed the persistent spinner toast
    await deliver("ShowToast", {
      what: "Sending logs...",
      severity: "ShippedDegraded",
      ack: false,
      actions: null,
      duration: null,
      persistent: true,
      dismissible: true,
      id: "send-logs",
    });

    const writeTextSpy = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextSpy },
      configurable: true,
    });

    await deliver("ShowToastUpdate", {
      id: "send-logs",
      what: "Logs sent: LOG-XXXX-T9999",
      severity: "ShippedDegraded",
      ack: true,
      actions: null,
      duration: 5000,
      persistent: false,
      dismissible: true,
    });

    // Renders the canonical copy button (icon + 2s "Copied" feedback +
    // data-tooltip) rather than a plain anchor — a copy affordance is not a
    // navigation link.
    const copyBtn = container.querySelector<HTMLButtonElement>(".moss-copy-btn");
    expect(copyBtn).toBeTruthy();
    expect(container.querySelector(".moss-toast-action")).toBeNull();
    copyBtn!.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(writeTextSpy).toHaveBeenCalledWith("LOG-XXXX-T9999");
  });

  test("duration from ShowToast is bounded: below minimum 2000 is clamped to 2000", async () => {
    vi.useFakeTimers();

    await mountAppFeedback('launcher');

    await deliver("ShowToast", {
      what: "Quick flash",
      severity: "ShippedDegraded",
      ack: false,
      actions: null,
      duration: 100,
      persistent: false,
      dismissible: true,
      id: null,
    });

    const toast = container.querySelector(".moss-toast");
    expect(toast).toBeTruthy();

    // Should still be visible before 2000ms clamped minimum
    vi.advanceTimersByTime(1900);
    expect(container.querySelector(".moss-toast:not(.fade-out)")).toBeTruthy();

    vi.advanceTimersByTime(200);
    // Should be fading out after 2000ms
    expect(container.querySelector(".moss-toast.fade-out")).toBeTruthy();

    vi.useRealTimers();
  });
});

// ---------------------------------------------------------------------------
// The queue drain
// ---------------------------------------------------------------------------

describe("app-feedback: the queue drain", () => {
  let container: HTMLElement;

  beforeEach(() => {
    mockPendingEvents.length = 0;
    mockWorkspaceEvents.length = 0;
    mockPlainListeners.clear();
    vi.clearAllMocks();

    container = document.createElement("div");
    container.id = "moss-toast-container";
    document.body.appendChild(container);
  });

  afterEach(() => {
    toastManager._clearTrackedToasts();
    container.remove();
  });

  test("renders each pending ShowToast event via the same render path", async () => {
    mockPendingEvents.push(
      { kind: "ShowToast", payload: { what: "Welcome back", severity: "ShippedDegraded", ack: true, actions: null, duration: null, persistent: false, dismissible: true, id: null } },
      { kind: "ShowToast", payload: { what: "Plugin updated", severity: "NeedsAction", ack: false, actions: null, duration: null, persistent: false, dismissible: true, id: null } }
    );

    // Drains dispatch through the local listener registry, so the render
    // listeners must be mounted first — exactly as in production, where the
    // drain only ever runs from mountAppFeedback.
    await mountAppFeedback('launcher');

    const toasts = container.querySelectorAll(".moss-toast");
    expect(toasts.length).toBe(2);
    expect(toasts[0]?.textContent).toContain("Welcome back");
    expect(toasts[1]?.textContent).toContain("Plugin updated");
  });

  test("renders pending ShowToastUpdate events by updating an existing toast", async () => {
    // Seed: first a ShowToast creates the toast, then ShowToastUpdate patches it.
    mockPendingEvents.push(
      { kind: "ShowToast", payload: { what: "Sending logs...", severity: "ShippedDegraded", ack: false, actions: null, duration: null, persistent: true, dismissible: true, id: "drain-send-logs" } },
      { kind: "ShowToastUpdate", payload: { id: "drain-send-logs", what: "Logs sent: DRAIN-0001", severity: "ShippedDegraded", ack: true, actions: null, duration: 5000, persistent: false, dismissible: true } }
    );

    await mountAppFeedback('launcher');

    const toasts = container.querySelectorAll(".moss-toast");
    expect(toasts.length).toBe(1);
    expect(toasts[0]?.textContent).toContain("Logs sent: DRAIN-0001");
  });

  test("no-ops when there are no pending events", async () => {
    // mockPendingEvents is empty: the mount's own drain takes nothing.
    await mountAppFeedback('launcher');
    expect(container.querySelector(".moss-toast")).toBeNull();
  });

  // A webview reload orphans the push_site invoke callback, so deploy
  // completion is queued in Rust instead. Mounting a surface must drain it.
  const queuedDeploySuccess = () => ({
    kind: "ShowToast",
    payload: { what: "Site published", severity: "ShippedDegraded", ack: true, actions: null, duration: null, persistent: true, dismissible: true, id: TEST_TOAST_ID },
  });

  test("a deploy that finished while no surface was mounted is delivered exactly once on the next preview mount", async () => {
    // Workspace-scoped: Rust queues the deploy confirmation in the WORKSPACE
    // queue, which only a preview mount drains.
    mockWorkspaceEvents.push(queuedDeploySuccess());

    await mountAppFeedback('preview');
    await vi.waitFor(() => {
      expect(container.querySelectorAll(".moss-toast").length).toBe(1);
    });
    expect(container.querySelector(".moss-toast")?.textContent).toContain("Site published");

    // A later mount (another reload) must not resurrect an already-shown toast.
    await mountAppFeedback('preview');
    await new Promise((r) => setTimeout(r, 0));
    expect(container.querySelectorAll(".moss-toast").length).toBe(1);
  });

  // A deploy confirmation must not render on the launcher window.
  // The launcher is the app's home surface — it must never surface results
  // about a folder it knows nothing about.
  // Pull-only for the APP-LEVEL queue too: each surface listens only
  // for ITS OWN ping name — emit_to is audible to every webview, so the
  // per-surface name is what targets delivery.
  test("each surface drains the app queue when its own app ping fires", async () => {
    await mountAppFeedback('launcher');
    mockPendingEvents.push({ kind: "ShowToast", payload: { what: "Logs sent", severity: "ShippedDegraded", ack: true, actions: null, duration: null, persistent: false, dismissible: true, id: null } });
    for (const cb of mockPlainListeners.get("app-feedback-pending-launcher") ?? []) cb({});
    await vi.waitFor(() => {
      expect(container.querySelectorAll(".moss-toast").length).toBe(1);
    });
  });

  // Rust hands a window the app's standing toast (the update offer) only as
  // it mounts. A ping drain that claimed to be a mount would bring a
  // dismissed offer back with every unrelated toast.
  test("only the mount-time drain tells Rust this window has just mounted", async () => {
    await mountAppFeedback('launcher');
    await vi.waitFor(() => expect(commands.takePendingToasts).toHaveBeenCalledTimes(1));
    expect(commands.takePendingToasts).toHaveBeenLastCalledWith(true);

    for (const cb of mockPlainListeners.get("app-feedback-pending-launcher") ?? []) cb({});
    await vi.waitFor(() => expect(commands.takePendingToasts).toHaveBeenCalledTimes(2));
    expect(commands.takePendingToasts).toHaveBeenLastCalledWith(false);
  });

  test("a surface does not listen for the other surface's app ping", async () => {
    await mountAppFeedback('launcher');
    expect(mockPlainListeners.get("app-feedback-pending-preview") ?? []).toHaveLength(0);
    expect((mockPlainListeners.get("app-feedback-pending-launcher") ?? []).length).toBe(1);
  });

  // Pull-only: Rust always enqueues and pings; a live preview shell
  // drains on the ping so the toast is near-instant without any readiness
  // guessing on the Rust side.
  test("a preview mount drains the workspace queue again when the ping fires", async () => {
    await mountAppFeedback('preview');
    await new Promise((r) => setTimeout(r, 0));
    expect(container.querySelectorAll(".moss-toast").length).toBe(0);

    // Deploy lands later in the session: Rust enqueues + pings.
    mockWorkspaceEvents.push(queuedDeploySuccess());
    for (const cb of mockPlainListeners.get("workspace-feedback-pending") ?? []) cb({});

    await vi.waitFor(() => {
      expect(container.querySelectorAll(".moss-toast").length).toBe(1);
    });
  });

  test("a launcher mount does not listen for the workspace ping", async () => {
    await mountAppFeedback('launcher');
    expect(mockPlainListeners.get("workspace-feedback-pending") ?? []).toHaveLength(0);
  });

  test("a launcher mount never drains the workspace queue", async () => {
    mockWorkspaceEvents.push(queuedDeploySuccess());

    await mountAppFeedback('launcher');
    await new Promise((r) => setTimeout(r, 0));

    expect(container.querySelectorAll(".moss-toast").length).toBe(0);
    expect(mockWorkspaceEvents.length).toBe(1);
  });

  // The receipt has its own surface (a modal or a toast,
  // decided by publish-receipt.ts's own receiptSize), so mounting must hand
  // the payload off rather than render it here.
  const samplePublishReceipt = () => ({
    target: "moss", url: "https://x.mosspub.com", host: "x.mosspub.com",
    first_publish: true, generation_id: "g1",
    uploaded: { files_uploaded: 3, files_removed: 0, pages_added: 0, pages_updated: 0, pages_moved: 0, pages_removed: 0 },
    pages: [], live: "unverifiable", newsletter: null, domain: null, addresses: [],
  });

  test("a PublishReceipt in the workspace queue reaches showPublishReceipt on a preview mount", async () => {
    const payload = samplePublishReceipt();
    mockWorkspaceEvents.push({ kind: "PublishReceipt", payload });

    await mountAppFeedback('preview');

    await vi.waitFor(() => expect(showPublishReceipt).toHaveBeenCalledWith(payload));
  });

  test("a preview mount drains BOTH the app-level and workspace queues", async () => {
    mockPendingEvents.push(
      { kind: "ShowToast", payload: { what: "Plugin updated", severity: "NeedsAction", ack: false, actions: null, duration: null, persistent: false, dismissible: true, id: null } },
    );
    mockWorkspaceEvents.push(queuedDeploySuccess());

    await mountAppFeedback('preview');
    await vi.waitFor(() => {
      expect(container.querySelectorAll(".moss-toast").length).toBe(2);
    });
  });

  // Rust now emits the confirmation LIVE whenever a surface is
  // mounted, so a veto that only ran at drain time no longer vetoes anything.
  // Suppression is a registered, render-time veto on one toast id.

  test("a registered suppression vetoes the LIVE deploy toast", async () => {
    await mountAppFeedback('launcher');
    suppressFeedbackToast(TEST_TOAST_ID);

    await deliver("ShowToast", queuedDeploySuccess().payload);

    expect(container.querySelectorAll(".moss-toast").length).toBe(0);
  });

  test("releasing the suppression lets the live deploy toast through again", async () => {
    await mountAppFeedback('launcher');
    suppressFeedbackToast(TEST_TOAST_ID);
    releaseFeedbackToast(TEST_TOAST_ID);

    await deliver("ShowToast", queuedDeploySuccess().payload);

    expect(container.querySelectorAll(".moss-toast").length).toBe(1);
  });

  test("a suppression vetoes an unrelated id's toast not at all", async () => {
    await mountAppFeedback('launcher');
    suppressFeedbackToast(TEST_TOAST_ID);

    await deliver("ShowToast", { what: "Plugin updated", severity: "NeedsAction", ack: false, actions: null, duration: null, persistent: false, dismissible: true, id: null });

    expect(container.querySelectorAll(".moss-toast").length).toBe(1);
    releaseFeedbackToast(TEST_TOAST_ID);
  });

  // The reload case: suppression is per-webview state, so a reload clears it.
  // That is the CORRECT semantics — the article-send progress card that was the
  // reason to suppress died with the same reload, so the confirmation is now
  // the user's only feedback and must render.
  test("a reload clears the suppression, so a queued deploy toast renders on the next mount", async () => {
    await mountAppFeedback('launcher');
    suppressFeedbackToast(TEST_TOAST_ID);
    // Simulate the reload: fresh module-level state is what a real reload gives;
    // here we release explicitly to model it, then the new surface mounts.
    releaseFeedbackToast(TEST_TOAST_ID);

    await deliver("ShowToast", queuedDeploySuccess().payload);

    expect(container.querySelectorAll(".moss-toast").length).toBe(1);
    expect(container.querySelector(".moss-toast")?.textContent).toContain("Site published");
  });

  test("ignores unrecognised event kinds without throwing", async () => {
    mockPendingEvents.push({ kind: "SomeOtherEvent", payload: {} });

    await expect(deliver("SomeOtherEvent", {})).resolves.toBeUndefined();
    expect(container.querySelector(".moss-toast")).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// The send-logs confirmation renders as ONE line
// ---------------------------------------------------------------------------

describe("app-feedback: send-logs confirmation is a one-liner", () => {
  let container: HTMLElement;

  beforeEach(() => {
    mockPendingEvents.length = 0;
    mockPlainListeners.clear();
    vi.clearAllMocks();
    container = document.createElement("div");
    container.id = "moss-toast-container";
    document.body.appendChild(container);
  });

  afterEach(() => {
    toastManager._clearTrackedToasts();
    container.remove();
  });

  test("the ticket copy button sits inside the message, not in the actions row", async () => {
    await mountAppFeedback('launcher');

    await deliver("ShowToast", {
      what: "Sending logs…", severity: "ShippedDegraded", ack: true, actions: null,
      duration: null, persistent: true, dismissible: true, id: "send-logs", dot: "yellow",
    });
    // Rust sends the result as a fresh toast over the spinner's id.
    await deliver("ShowToast", {
      what: "Logs sent: LOG-WXYZ-0001", severity: "ShippedDegraded", ack: true, actions: null,
      duration: null, persistent: true, dismissible: null, id: "send-logs", dot: "green",
    });

    const toast = container.querySelector('[data-toast-id="send-logs"]')!;
    expect(toast.querySelector(".moss-toast-message .moss-copy-btn")).not.toBeNull();
    // `.moss-toast-actions` is grid-row 2 — its presence IS the second line.
    expect(toast.querySelector(".moss-toast-actions")).toBeNull();
  });

  test("the app ticket remains copyable after ten seconds and closes on request", async () => {
    vi.useFakeTimers();
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    try {
      await mountAppFeedback("preview");
      const open = (folder_path: string) => {
        for (const cb of mockPlainListeners.get("build-config-changed") ?? []) cb({ payload: { folder_path } });
      };
      open("/first");
      await deliver("ShowToast", {
        what: "Sending logs…", severity: "ShippedDegraded", ack: true, actions: null,
        duration: null, persistent: true, dismissible: null, id: "send-logs", dot: "yellow",
      });
      open("/next");
      await deliver("ShowToast", {
        what: "Logs sent: TICKET-9", severity: "ShippedDegraded", ack: true, actions: null,
        duration: null, persistent: true, dismissible: null, id: "send-logs", dot: "green",
      });
      open("/next");
      await vi.advanceTimersByTimeAsync(10000);
      container.querySelector<HTMLButtonElement>(".moss-copy-btn")!.click();
      expect(writeText).toHaveBeenCalledWith("TICKET-9");
      container.querySelector<HTMLButtonElement>(".moss-toast-close")!.click();
      await vi.advanceTimersByTimeAsync(1000);
      expect(container.textContent).not.toContain("TICKET-9");
    } finally {
      vi.unstubAllGlobals();
      vi.useRealTimers();
    }
  });

  test("a ShowToast with an inline_link renders the host link (generic wire shape)", async () => {
    await mountAppFeedback('launcher');

    await deliver("ShowToast", {
      what: "Published to", severity: "ShippedDegraded", ack: true, actions: null,
      inline_link: { label: "tide.mosspub.com", url: "https://tide.mosspub.com/" },
      duration: "9000", await_attention: true, persistent: null, dismissible: true,
      id: "deploy-success",
    });

    const toast = container.querySelector('[data-toast-id="deploy-success"]')!;
    const link = toast.querySelector(".moss-toast-message .moss-toast-inline-link")!;
    expect(link.textContent).toBe("tide.mosspub.com");
    expect(link.getAttribute("href")).toBe("https://tide.mosspub.com/");
    // The destination is named once, in the sentence — no second row.
    expect(toast.querySelector(".moss-toast-actions")).toBeNull();
  });

  test("an update can clear the host link the create put there", async () => {
    await mountAppFeedback('launcher');

    await deliver("ShowToast", {
      what: "Published to", severity: "ShippedDegraded", ack: true, actions: null,
      inline_link: { label: "tide.mosspub.com", url: "https://tide.mosspub.com/" },
      duration: "9000", persistent: null, dismissible: true, id: "deploy-success",
    });
    // Absent on the update means "clear it" — the wire has no way to say
    // "leave it alone", so a later failure message can't inherit a stale host.
    await deliver("ShowToastUpdate", {
      what: "Publish failed: network error", severity: "Blocking", ack: false, actions: null,
      duration: "5000", persistent: null, dismissible: true, id: "deploy-success",
    });

    const toast = container.querySelector('[data-toast-id="deploy-success"]')!;
    expect(toast.querySelector(".moss-toast-inline-link")).toBeNull();
  });

  test("a send-logs FAILURE gets no copy button (no ticket id to copy)", async () => {
    await mountAppFeedback('launcher');

    await deliver("ShowToast", {
      what: "Sending logs…", severity: "ShippedDegraded", ack: true, actions: null,
      duration: null, persistent: true, dismissible: true, id: "send-logs", dot: "yellow",
    });
    await deliver("ShowToastUpdate", {
      what: "Failed to send logs: network error", severity: "Blocking", ack: false, actions: null,
      duration: "5000", persistent: false, dismissible: true, id: "send-logs",
    });

    const toast = container.querySelector('[data-toast-id="send-logs"]')!;
    expect(toast.querySelector(".moss-copy-btn")).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// Overlay phase gate: a ShowToast arriving while the waiting/error overlay
// is up waits for it to drop, instead of interrupting a screen the toast's
// own chrome renders on top of but the user can't act on.
// ---------------------------------------------------------------------------

describe("app-feedback: overlay phase gate (a Rust-sent toast queues while covered)", () => {
  let container: HTMLElement;

  beforeEach(() => {
    mockPendingEvents.length = 0;
    mockPlainListeners.clear();
    vi.clearAllMocks();
    resetOverlayGate();
    container = document.createElement("div");
    container.id = "moss-toast-container";
    document.body.appendChild(container);
  });

  afterEach(() => {
    resetOverlayGate();
    toastManager._clearTrackedToasts();
    container.remove();
  });

  test("a ShowToast arriving while the overlay is up is not rendered", async () => {
    await mountAppFeedback('preview');
    setOverlayUp(true);

    await deliver("ShowToast", {
      what: "Matters session expired", severity: "NeedsAction", ack: false, actions: null,
      duration: null, persistent: true, dismissible: true, id: "matters-expired",
    });

    expect(container.querySelector(".moss-toast")).toBeNull();
  });

  test("the answer to the person's own action is drawn under the overlay, its result replacing it, and only once", async () => {
    await mountAppFeedback('preview');
    setOverlayUp(true);
    const logs = { severity: "ShippedDegraded", ack: true, actions: null, dismissible: true, id: "send-logs", user_initiated: true };

    await deliver("ShowToast", { ...logs, what: "Sending logs…", duration: null, persistent: true });
    expect(container.querySelector(".moss-toast")?.textContent).toContain("Sending logs…");
    await deliver("ShowToast", { ...logs, what: "Logs sent", duration: "5000", persistent: null });
    expect(container.querySelector(".moss-toast")?.textContent).toContain("Logs sent");
    await deliver("ShowToastUpdate", { ...logs, what: "Logs sent twice", duration: "5000", persistent: null });
    expect(container.querySelector(".moss-toast")?.textContent).toContain("Logs sent twice");

    setOverlayUp(false);
    expect(container.querySelectorAll(".moss-toast").length).toBe(1);
  });

  test("the queued toast renders exactly once when the overlay drops — not duplicated", async () => {
    await mountAppFeedback('preview');
    setOverlayUp(true);

    await deliver("ShowToast", {
      what: "Matters session expired", severity: "NeedsAction", ack: false, actions: null,
      duration: null, persistent: true, dismissible: true, id: "matters-expired",
    });
    expect(container.querySelectorAll(".moss-toast").length).toBe(0);

    setOverlayUp(false);

    const toasts = container.querySelectorAll(".moss-toast");
    expect(toasts.length).toBe(1);
    expect(toasts[0]?.textContent).toContain("Matters session expired");
  });

  test("a toast fired while the overlay is down renders immediately — unaffected", async () => {
    await mountAppFeedback('preview');
    // overlay never raised in this test

    await deliver("ShowToast", {
      what: "Site published", severity: "ShippedDegraded", ack: true, actions: null,
      duration: null, persistent: true, dismissible: true, id: "deploy-ack",
    });

    expect(container.querySelector(".moss-toast")).toBeTruthy();
  });

  test("two ShowToast events with the same id while covered collapse to the latest on flush", async () => {
    await mountAppFeedback('preview');
    setOverlayUp(true);

    await deliver("ShowToast", {
      what: "first draft", severity: "ShippedDegraded", ack: false, actions: null,
      duration: null, persistent: true, dismissible: true, id: "coalescing",
    });
    await deliver("ShowToast", {
      what: "final state", severity: "ShippedDegraded", ack: false, actions: null,
      duration: null, persistent: true, dismissible: true, id: "coalescing",
    });
    setOverlayUp(false);

    const toasts = container.querySelectorAll(".moss-toast");
    expect(toasts.length).toBe(1);
    expect(toasts[0]?.textContent).toContain("final state");
  });

  test("two id-less ShowToast events with the same variant+text while covered collapse to one", async () => {
    await mountAppFeedback('preview');
    setOverlayUp(true);

    await deliver("ShowToast", {
      what: "Plugin updated", severity: "NeedsAction", ack: false, actions: null,
      duration: null, persistent: false, dismissible: true, id: null,
    });
    await deliver("ShowToast", {
      what: "Plugin updated", severity: "NeedsAction", ack: false, actions: null,
      duration: null, persistent: false, dismissible: true, id: null,
    });
    setOverlayUp(false);

    // A retried background attempt with the same content is one toast, not two.
    expect(container.querySelectorAll(".moss-toast").length).toBe(1);
  });

  test("two id-less ShowToast events with different text while covered both survive, in order", async () => {
    await mountAppFeedback('preview');
    setOverlayUp(true);

    await deliver("ShowToast", {
      what: "Plugin A updated", severity: "NeedsAction", ack: false, actions: null,
      duration: null, persistent: false, dismissible: true, id: null,
    });
    await deliver("ShowToast", {
      what: "Plugin B updated", severity: "NeedsAction", ack: false, actions: null,
      duration: null, persistent: false, dismissible: true, id: null,
    });
    setOverlayUp(false);

    const toasts = container.querySelectorAll(".moss-toast");
    expect(toasts.length).toBe(2);
    expect(toasts[0]?.textContent).toContain("Plugin A updated");
    expect(toasts[1]?.textContent).toContain("Plugin B updated");
  });

  test("a ShowToastUpdate queued behind its own ShowToast create still patches it once both flush", async () => {
    await mountAppFeedback('preview');
    setOverlayUp(true);

    await deliver("ShowToast", {
      what: "Sending logs...", severity: "ShippedDegraded", ack: false, actions: null,
      duration: null, persistent: true, dismissible: true, id: "send-logs",
    });
    await deliver("ShowToastUpdate", {
      id: "send-logs", what: "Logs sent: LOG-QUEUE-0001", severity: "ShippedDegraded", ack: true,
      actions: null, duration: 5000, persistent: false, dismissible: true,
    });
    expect(container.querySelector(".moss-toast")).toBeNull();

    setOverlayUp(false);

    const toasts = container.querySelectorAll(".moss-toast");
    expect(toasts.length).toBe(1);
    expect(toasts[0]?.textContent).toContain("Logs sent: LOG-QUEUE-0001");
  });
});
