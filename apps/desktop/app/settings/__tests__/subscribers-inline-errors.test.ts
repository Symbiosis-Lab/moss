/**
 * Tests for subscriber failures inline at the control
 *
 * Verifies that each of the six error paths writes to the inline
 * [data-slot="subscribers-error"] element and does NOT call UIUtils.showToast.
 *
 * Six paths covered:
 *   1. email_op_rejected event (~line 82) — update rejected
 *   2. email_op_partial event (~line 92) — import partial, NeedsAction advisory
 *   3. emailRemoveSubscriber error (~line 220) — remove failed
 *   4. emailImportSubscribers error (~line 288) — add failed
 *   5. emailSetSubscriberScope error (~line 329) — update failed
 *   6. exportCsv failure (~line 382) — export failed
 */

import { beforeEach, afterEach, describe, expect, it, vi } from "vitest";

// ── Mocks (hoisted) ──────────────────────────────────────────────────────────

const invoke = vi.hoisted(() => vi.fn());
vi.mock("../../platform/invoke", () => ({ invoke }));

vi.mock("../../bindings", () => ({
  commands: {
    emailSiteLangs: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    emailListSubscribers: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    // mount() fires a background server pull (local-first pattern); stub it so
    // the fire-and-forget sync doesn't reject in these inline-error tests.
    emailSyncSubscribers: vi.fn().mockResolvedValue({ status: "ok", data: true }),
    emailSubscribersCacheAge: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    emailGetReplyTo: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    readersToAdd: async () => ({ status: 'ok', data: { count: 0, when: 'daily_limit', not_added: [] } }),
    pendingImportMembers: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    newsletterStatus: vi.fn().mockResolvedValue({ status: "ok", data: { service: null, seta: null } }),
    getInstalledPluginConfigs: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    getIdentity: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    emailRemoveSubscriber: vi.fn(),
    subscriberStatementAvailable: async () => false, emailImportSubscribers: vi.fn(),
    emailSetSubscriberScope: vi.fn(),
    getDeploymentStatus: vi.fn().mockResolvedValue({ status: "ok", data: { has_deployment: true, url: "https://example.mosspub.com" } }),
  },
}));

// UIUtils lives in ../../app (a barrel re-export); the class's showToast is a
// static method.  SubscribersSection imports UIUtils from there, so mock that
// path. Also the listen import from @tauri-apps/api/event.
vi.mock("../../app", () => ({
  UIUtils: {
    showToast: vi.fn(),
    showAck: vi.fn(),
    updateToast: vi.fn(),
    removeToastById: vi.fn(),
  },
}));

vi.mock("@symbiosis-lab/moss-ui/ui/components/tooltip", () => ({
  initTooltips: vi.fn(),
}));

vi.mock("@symbiosis-lab/moss-ui/ui/context/event-bus", () => ({
  eventBus: { emit: vi.fn(), on: vi.fn().mockReturnValue(() => {}) },
  Events: { EMAIL_SUBSCRIBERS_CHANGED: "email-subscribers:changed", FIRST_PUBLISH_COMPLETE: "deploy:firstPublishComplete" },
}));

// We intercept the tauri listen calls and store the handlers so we can
// fire them directly in tests.
const listenHandlers: Record<string, (event: { payload: unknown }) => void> = {};
// Subscriber removal confirms via a moss alert now (moss-alert.ts), not the
// Tauri dialog plugin — auto-accept so the remove-failure path under test is
// reached without driving the modal's own DOM.
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert", () => ({
  mossConfirm: vi.fn().mockResolvedValue(true),
  mossAlert: vi.fn(),
}));

vi.mock("../../platform/listen", () => ({
  listen: vi.fn().mockImplementation(
    (
      event: string,
      handler: (e: { payload: unknown }) => void,
    ) => {
      listenHandlers[event] = handler;
      return Promise.resolve(() => {});
    },
  ),
}));

// ── Imports (after vi.mock) ──────────────────────────────────────────────────

import { commands } from "../../bindings";
import { UIUtils } from "../../app";
import { SubscribersSection } from "../sections/subscribers";

// ── Helpers ──────────────────────────────────────────────────────────────────

function getErrorSlot(container: HTMLElement): HTMLElement | null {
  return container.querySelector('[data-slot="subscribers-error"]');
}

function errorText(container: HTMLElement): string {
  return getErrorSlot(container)?.textContent?.trim() ?? "";
}

// ── Test suite ───────────────────────────────────────────────────────────────

describe("SubscribersSection inline errors", () => {
  let container: HTMLElement;
  let section: SubscribersSection;

  beforeEach(async () => {
    vi.clearAllMocks();
    // Reset listen handlers.
    delete listenHandlers["email_op_rejected"];
    delete listenHandlers["email_op_partial"];

    document.body.innerHTML = "";
    container = document.createElement("div");
    document.body.appendChild(container);

    (commands.emailSiteLangs as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "ok",
      data: [],
    });
    (commands.emailListSubscribers as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "ok",
      data: [],
    });

    section = new SubscribersSection({ projectPath: "/test/project" });
    await section.mount(container);
  });

  afterEach(() => {
    section.unmount();
    document.body.innerHTML = "";
  });

  // ── 1. email_op_rejected event ────────────────────────────────────────────

  it("email_op_rejected: writes to inline slot, does NOT call UIUtils.showToast", () => {
    const handler = listenHandlers["email_op_rejected"];
    expect(handler, "listen('email_op_rejected') should have been registered").toBeDefined();

    handler({ payload: { id: "op1", reason: "duplicate email" } });

    expect(UIUtils.showToast).not.toHaveBeenCalled();
    const slot = getErrorSlot(container);
    expect(slot).not.toBeNull();
    expect(errorText(container)).toMatch(/duplicate email/i);
  });

  // ── 2. email_op_partial event (NeedsAction advisory) ─────────────────────

  it("email_op_partial: writes to inline slot, does NOT call UIUtils.showToast", () => {
    const handler = listenHandlers["email_op_partial"];
    expect(handler, "listen('email_op_partial') should have been registered").toBeDefined();

    handler({
      payload: {
        op_id: "op2",
        rows_applied: 3,
        rows_remaining: 2,
        reason: "invalid format",
      },
    });

    expect(UIUtils.showToast).not.toHaveBeenCalled();
    const slot = getErrorSlot(container);
    expect(slot).not.toBeNull();
    expect(errorText(container)).toMatch(/invalid format/i);
  });

  // ── 3. emailRemoveSubscriber error ────────────────────────────────────────

  it.each(["confirmed", "queued", "uncertain", "held"])("keeps %s removal on its original list and reports errors inline", async (status) => {
    // Render with a subscriber so the Remove button exists.
    (commands.emailListSubscribers as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "ok",
      data: [
        {
          email: "bob@example.com",
          scope: "en",
          status,
          subscribedAt: new Date().toISOString(),
          legacyPreScope: false,
        },
      ],
    });
    await (section as any).refresh();

    const ipc = await vi.importActual<typeof import("../../bindings")>("../../bindings");
    vi.mocked(commands.emailRemoveSubscriber).mockImplementation(ipc.commands.emailRemoveSubscriber);
    invoke.mockReset().mockRejectedValue("not found in DB");

    // Simulate the remove button click path.
    const row = container.querySelector<HTMLElement>("tr[data-email]");
    expect(row).not.toBeNull();

    const removeBtn = row!.querySelector<HTMLButtonElement>('[data-action="remove"]');
    removeBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    // Allow async ops to settle.
    await new Promise((r) => setTimeout(r, 30));

    expect(invoke).toHaveBeenCalledWith("email_remove_subscriber", {
      projectPath: "/test/project", email: "bob@example.com", local: status === "queued" || status === "uncertain",
    });
    expect(UIUtils.showToast).not.toHaveBeenCalled();
    const slot = getErrorSlot(container);
    expect(slot).not.toBeNull();
    expect(errorText(container)).toMatch(/not found in DB/i);
  });

  // ── 4. emailImportSubscribers error (add form path) ───────────────────────

  it("add failure: writes to inline slot, does NOT call UIUtils.showToast", async () => {
    (commands.emailImportSubscribers as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "error",
      error: "quota exceeded",
    });

    // Open the add form.
    const addBtn = container.querySelector<HTMLButtonElement>('[data-action="add"]');
    addBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));

    const textarea = container.querySelector<HTMLTextAreaElement>('[data-field="emails"]');
    expect(textarea).not.toBeNull();
    textarea!.value = "alice@example.com";

    const submitBtn = container.querySelector<HTMLButtonElement>(
      '.moss-subscribers__add-actions [data-action="submit"]',
    );
    expect(submitBtn).not.toBeNull();
    submitBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await new Promise((r) => setTimeout(r, 30));

    expect(UIUtils.showToast).not.toHaveBeenCalled();
    const slot = getErrorSlot(container);
    expect(slot).not.toBeNull();
    expect(errorText(container)).toMatch(/quota exceeded/i);
  });

  // ── 5. emailSetSubscriberScope error (edit-scope path) ────────────────────

  it("update scope failure: writes to inline slot, does NOT call UIUtils.showToast", async () => {
    // Need multi-lang so edit-scope is available.
    (commands.emailSiteLangs as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "ok",
      data: [
        { scope: "en", lang: "en" },
        { scope: "zh", lang: "zh" },
      ],
    });
    (commands.emailListSubscribers as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "ok",
      data: [
        {
          email: "carol@example.com",
          scope: "en",
          status: "confirmed",
          subscribedAt: new Date().toISOString(),
          legacyPreScope: false,
        },
      ],
    });
    // Re-mount so we pick up multi-lang state.
    section.unmount();
    container.innerHTML = "";
    section = new SubscribersSection({ projectPath: "/test/project" });
    await section.mount(container);

    (commands.emailSetSubscriberScope as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "error",
      error: "lang not allowed",
    });

    const langCell = container.querySelector<HTMLElement>('[data-action="edit-scope"]');
    expect(langCell).not.toBeNull();
    langCell!.dispatchEvent(new MouseEvent("click", { bubbles: true }));

    // The dropdown replaces the cell's own content, so the cell we already
    // scoped to (langCell) is the stable handle — no class hook needed.
    const select = langCell!.querySelector<HTMLSelectElement>("select.moss-select");
    expect(select).not.toBeNull();
    // Change to second lang.
    select!.value = "zh";
    select!.dispatchEvent(new Event("change", { bubbles: true }));
    await new Promise((r) => setTimeout(r, 30));

    expect(UIUtils.showToast).not.toHaveBeenCalled();
    const slot = getErrorSlot(container);
    expect(slot).not.toBeNull();
    expect(errorText(container)).toMatch(/lang not allowed/i);
  });

  // ── 6. exportCsv failure ──────────────────────────────────────────────────

  it("export failure: writes to inline slot, does NOT call UIUtils.showToast", async () => {
    // Export CSV is list-scoped — it only renders when the list is non-empty.
    // Seed a subscriber and re-mount so the button exists to click.
    (commands.emailListSubscribers as ReturnType<typeof vi.fn>).mockResolvedValue({
      status: "ok",
      data: [
        {
          email: "dave@example.com",
          scope: "",
          status: "confirmed",
          subscribedAt: new Date().toISOString(),
          legacyPreScope: false,
        },
      ],
    });
    section.unmount();
    container.innerHTML = "";
    section = new SubscribersSection({ projectPath: "/test/project" });
    await section.mount(container);

    // Force URL.createObjectURL to throw (jsdom may not have it, so define it
    // as a throwing stub if missing).
    const original = URL.createObjectURL;
    URL.createObjectURL = () => { throw new Error("blob not supported"); };

    try {
      const exportBtn = container.querySelector<HTMLButtonElement>('[data-action="export"]');
      expect(exportBtn).not.toBeNull();
      exportBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await new Promise((r) => setTimeout(r, 30));

      expect(UIUtils.showToast).not.toHaveBeenCalled();
      const slot = getErrorSlot(container);
      expect(slot).not.toBeNull();
      expect(errorText(container)).toMatch(/blob not supported/i);
    } finally {
      URL.createObjectURL = original;
    }
  });
});
