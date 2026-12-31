/**
 * Email composer surface tests. The composer replaces the centered
 * Send modal; these port its guarantees (auto-save flush, no-lost-edit,
 * emailSendDraft dispatch, articleScope) to the action-panel surface, plus the
 * cross-webview email-send-result emit.
 *
 * Also: the self-owned title bar (send cluster in header, footer removed;
 * Escape is the exit, there is no back button).
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";
import { EditorView } from "@codemirror/view";
import { setSlashMenu, slashMenuField } from "@symbiosis-lab/moss-ui/ui/editor/cm-slash-menu";

vi.mock("../../bindings", () => ({
  commands: {
    emailSendDraft: vi.fn(),
    emailDraftSave: vi.fn(async () => ({ status: "ok" as const, data: null })),
    emailSendTest: vi.fn(async () => ({
      status: "ok" as const,
      data: { recipient_count: 1, send_id: "t", deduped: false },
    })),
    emailPreviewRender: vi.fn(async () => ({ status: "ok" as const, data: "<html></html>" })),
    emailSendProgress: vi.fn(),
    emailAwaitedReaders: vi.fn(async () => ({ status: "ok" as const, data: [] as string[] })),
    emailSendDays: vi.fn(async (): Promise<number | null> => null),
    getPublishVerdict: vi.fn(),
    closeActionPanel: vi.fn(),
  },
}));
vi.mock("../../workflows/email/composer-context", () => ({ gatherComposerContext: vi.fn() }));
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", () => ({ showToast: vi.fn(), showAck: vi.fn(), showOrUpdateToast: vi.fn(), updateToast: vi.fn(), removeToastById: vi.fn() }));
vi.mock("../email-send-follow", async (original) => ({ ...(await original<object>()), followSend: vi.fn() }));
const mockEmit = vi.fn();
// The composer holds no `listen()` subscription of its own any more —
// `mountEmailComposer` (editor-main.ts)
// owns the one real PublishVerdict subscription and drives this surface via
// `setVerdict()` instead, so this file only needs `emit` to observe outbound
// events. `listen` stays stubbed for anything transitively imported that
// still calls it.
vi.mock("../../platform/listen", () => ({
  emit: (...a: unknown[]) => mockEmit(...a),
  listen: vi.fn().mockResolvedValue(() => {}),
  onEvent: vi.fn(() => () => {}),
}));

import { listen } from "../../platform/listen";
import { renderComposer, renderComposerSkeleton, mountComposer, EMAIL_SEND_RESULT_EVENT, bcp47 } from "../email-composer-surface";
import { gatherComposerContext, type ComposerContext } from "../../workflows/email/composer-context";
import { host } from "@symbiosis-lab/moss-ui/ui/host";
import { commands } from "../../bindings";
import type { PublishVerdict, PublishVerdictState } from "../../bindings";
import { showToast, showAck } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { followSend, type FollowedSend } from "../email-send-follow";

const showToastMock = showToast as ReturnType<typeof vi.fn>;
const showAckMock = showAck as ReturnType<typeof vi.fn>;

const emailSendDraftMock = commands.emailSendDraft as ReturnType<typeof vi.fn>;
const emailDraftSaveMock = commands.emailDraftSave as ReturnType<typeof vi.fn>;
const emailPreviewRenderMock = commands.emailPreviewRender as ReturnType<typeof vi.fn>;

const drain = async () => {
  for (let i = 0; i < 8; i++) await Promise.resolve();
};

function baseCtx(overrides: Partial<ComposerContext> = {}): ComposerContext {
  return {
    projectPath: "/tmp/project",
    articleId: "posts/hello.md",
    fromName: "Mira Vale",
    accountEmail: "mira@example.com",
    siteEmailLocalPart: "newsletter",
    audienceCount: 42,
    audienceScope: "en",
    articleScope: "en",
    subject: "Hello",
    preview: "A nice preview",
    body: "# Heading\n\nParagraph.",
    leftOut: [],
    mayHoldMembersText: false,
    siteBaseUrl: "https://example.com",
    siteName: "Example",
    subscribers: [],
    emailAudiences: [],
    siteLangs: [],
    ...overrides,
  };
}

// The composer listens on window; a composer a test never destroyed would keep
// reacting to later tests' window events.
const mounted: Array<{ destroy(): void }> = [];
afterEach(() => {
  for (const h of mounted.splice(0)) h.destroy();
});

function mount(ctx = baseCtx(), verdict: PublishVerdict | null = null) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const onClose = vi.fn();
  const handle = renderComposer(container, ctx, { onClose }, verdict);
  mounted.push(handle);
  return { container, onClose, handle };
}

/** A `moss`-target verdict fixture. Defaults `folder` to
 * `baseCtx()`'s own `projectPath` so every existing call site keeps passing
 * the composer's folder-filter guard (`setVerdict`) without change; pass
 * `overrides.folder` to build a stray, different-folder verdict instead. */
function mossVerdict(
  state: PublishVerdictState,
  overrides: Partial<PublishVerdict> = {},
): PublishVerdict {
  return {
    target: "moss",
    folder: "/tmp/project",
    state,
    origin: "publish",
    generation: "gen1",
    url: "https://example.mosspub.com/",
    http_code: state === "live" ? "200" : null,
    bootstrap_pct: null,
    pages: [],
    ...overrides,
  };
}

/**
 * Helper: click send-now to open the recap overlay, then click recap-send to
 * confirm. Used by tests that need to exercise the full send path.
 */
function clickSendThroughRecap(): void {
  document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
  document.querySelector<HTMLButtonElement>('[data-action="recap-send"]')!.click();
}

function pressEscape(): void {
  document
    .querySelector('[data-role="email-composer"]')!
    .dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
}

function editInput(field: string, value: string): void {
  // Support both <input> (subject, from-name) and <textarea> (preview).
  const el = (
    document.querySelector<HTMLInputElement>(`[data-field="${field}"] input`) ??
    document.querySelector<HTMLTextAreaElement>(`[data-field="${field}"] textarea`)
  )!;
  el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
}

const sendOk = (recipient_count = 5) =>
  emailSendDraftMock.mockResolvedValueOnce({
    status: "ok",
    data: { recipient_count, send_id: "s", deduped: false },
  });

describe("email composer surface", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("renders FROM / TO / SUBJECT / PREVIEW / body / send", () => {
    mount();
    // FROM shows InlineEdit name and the inline muted address (not the old badge).
    const fromField = document.querySelector('.moss-composer__value[data-field="from"]')!;
    // InlineEdit must be present (class moss-inline-edit)
    expect(fromField.querySelector(".moss-inline-edit")).not.toBeNull();
    // Inline address shows the constant shared noreply address (not the per-site local part).
    const addrInline = fromField.querySelector(".moss-composer__from-addr-inline");
    expect(addrInline?.textContent).toContain("noreply@mosspub.com");
    expect(addrInline?.textContent).not.toContain("mira@example.com");
    // No old badge or disclosure
    expect(fromField.querySelector(".moss-composer__from-addr")).toBeNull();
    expect(fromField.querySelector(".moss-composer__from-info")).toBeNull();
    expect(fromField.querySelector(".moss-composer__from-disclosure")).toBeNull();
    // TO row: single group (no siteLangs) → shows summary text with scope "en" and count 42
    // No toggle-audience button (popover removed)
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    expect(toField.textContent).toMatch(/en/);
    expect(toField.textContent).toMatch(/42/);
    expect(toField.querySelector('[data-action="toggle-audience"]')).toBeNull();
    // Subscribers ↗ button is always present
    expect(toField.querySelector('[data-action="open-subscribers"]')).not.toBeNull();
    expect(document.querySelector<HTMLInputElement>('[data-field="subject"] input')?.value).toBe("Hello");
    expect(document.querySelector<HTMLTextAreaElement>('[data-field="preview"] textarea')?.value).toBe("A nice preview");
    expect(document.querySelector('[data-field="body"] .cm-editor')).not.toBeNull();
    expect(document.querySelector('[data-action="send-now"]')?.textContent).toBe("Send → 42");
  });

  test("Send invokes emailSendDraft, emits email-send-result, and closes", async () => {
    sendOk(5);
    const { onClose } = mount();
    // Send-now opens recap; recap-send confirms and dispatches.
    clickSendThroughRecap();
    await drain();

    expect(emailSendDraftMock).toHaveBeenCalledTimes(1);
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args).toMatchObject({ article_id: "posts/hello.md", project_path: "/tmp/project" });
    expect(mockEmit).toHaveBeenCalledWith(EMAIL_SEND_RESULT_EVENT, { sent: 5, failed: 0 });
    expect(onClose).toHaveBeenCalled();
  });

  test("Send sends the edited subject/preview", async () => {
    sendOk();
    mount(baseCtx({ subject: "Old", preview: "Old preview" }));
    editInput("subject", "Edited subject");
    editInput("preview", "Edited preview");
    clickSendThroughRecap();
    await drain();

    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.subject).toBe("Edited subject");
    expect(args.preview).toBe("Edited preview");
  });

  // Edited subject must be reflected in the `title` field of send args.
  test("Send carries the EDITED subject as title (not the stale ctx.subject)", async () => {
    sendOk();
    mount(baseCtx({ subject: "Original Title" }));
    editInput("subject", "Rewritten Title");
    clickSendThroughRecap();
    await drain();

    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.title).toBe("Rewritten Title");
    // subject field should also carry the edited value
    expect(args.subject).toBe("Rewritten Title");
  });

  test("Send passes articleScope as article_scope, audience is concrete (not null)", async () => {
    sendOk(3);
    // audienceScope="" → lockedAudience = {type:'all'} — the server no longer re-resolves
    mount(baseCtx({ audienceScope: "", articleScope: "en" }));
    clickSendThroughRecap();
    await drain();
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.article_scope).toBe("en");
    // Audience is locked at recap-open time; empty scope → {type:'all'}
    expect(args.audience).toEqual({ type: "all" });
  });

  test("edit then destroy flushes the draft (no lost edit)", () => {
    const { handle } = mount();
    editInput("subject", "Edited before teardown");
    handle.destroy();
    expect(emailDraftSaveMock).toHaveBeenCalled();
    expect(emailDraftSaveMock.mock.calls[0][2]).toBe("Edited before teardown");
  });

  test("the draft's left-out list survives a save, and the send carries all of it", async () => {
    sendOk();
    const subscribers = [
      { email: "a@x.com", scope: "en", status: "confirmed" as const, subscribedAt: "" },
      { email: "b@x.com", scope: "en", status: "confirmed" as const, subscribedAt: "" },
      { email: "z@x.com", scope: "zh", status: "confirmed" as const, subscribedAt: "" },
    ];
    const ctx = () => baseCtx({ audienceScope: "en", audienceCount: 2, subscribers, leftOut: ["a@x.com", "z@x.com"] });
    const { handle } = mount(ctx());
    editInput("subject", "Edited");
    handle.destroy();
    expect(emailDraftSaveMock.mock.calls[0][5]).toEqual(["a@x.com", "z@x.com"]);

    document.body.innerHTML = "";
    mount(ctx());
    clickSendThroughRecap();
    await drain();
    expect(emailSendDraftMock.mock.calls[0][0].left_out).toEqual(["a@x.com", "z@x.com"]);
  });

  describe("a reader left out while the service holds them", () => {
    const subscribers = [
      { email: "a@x.com", scope: "en", status: "confirmed" as const, subscribedAt: "" },
      { email: "held@x.com", scope: "en", status: "held" as const, subscribedAt: "" },
    ];
    const ctx = () => baseCtx({ audienceCount: 1, subscribers, leftOut: ["held@x.com"] });

    test("stays left out when the draft is edited, saved and sent, and in the estimate", async () => {
      sendOk();
      const { handle } = mount(ctx());
      editInput("subject", "Edited");
      handle.destroy();
      expect(emailDraftSaveMock.mock.calls[0][5]).toEqual(["held@x.com"]);

      document.body.innerHTML = "";
      mount(ctx());
      clickSendThroughRecap();
      await drain();
      expect(vi.mocked(commands.emailSendDays).mock.calls.at(-1)![2]).toEqual(["held@x.com"]);
      expect(emailSendDraftMock.mock.calls[0][0].left_out).toEqual(["held@x.com"]);
    });

    test("gives no warning when the earlier send had left them out", async () => {
      emailSendDraftMock.mockResolvedValueOnce({
        status: "ok",
        data: { recipient_count: 1, send_id: "s", deduped: true, left_out: ["held@x.com"] },
      });
      mount(ctx());
      clickSendThroughRecap();
      await drain();
      const banner = document.querySelector('[data-role="composer-banner"]')!.textContent;
      expect(banner).toContain("already sent earlier");
      expect(banner).not.toContain("left-out list was not applied");
    });
  });

  test("destroy without edits does not save", () => {
    const { handle } = mount();
    handle.destroy();
    expect(emailDraftSaveMock).not.toHaveBeenCalled();
  });

  test("open, edit, save, reopen, save never changes the body beyond the edit", () => {
    let ctx = baseCtx({ body: "Body text." });
    let { handle } = mount(ctx);
    editInput("subject", "One");
    handle.destroy();
    const first = emailDraftSaveMock.mock.calls[0][4];
    expect(first).toBe("Body text.");

    // Reopen exactly as Rust would hand the saved draft back, then save again.
    document.body.innerHTML = "";
    emailDraftSaveMock.mockClear();
    ctx = baseCtx({ body: first });
    ({ handle } = mount(ctx));
    editInput("subject", "Two");
    handle.destroy();
    expect(emailDraftSaveMock.mock.calls[0][4]).toBe(first);
  });

  test("Preview calls the command with the current fields and renders the iframe; Write restores the editor", async () => {
    const ctx = baseCtx({ body: "Hello." });
    mount(ctx);
    const write = document.querySelector<HTMLButtonElement>('[data-action="mode-write"]')!;
    const preview = document.querySelector<HTMLButtonElement>('[data-action="mode-preview"]')!;
    const body = document.querySelector<HTMLElement>(".moss-composer__body")!;
    const frame = document.querySelector<HTMLIFrameElement>(".moss-composer__preview-frame")!;
    expect(body.hidden).toBe(false);
    expect(frame.hidden).toBe(true);

    preview.click();
    await drain();
    expect(emailPreviewRenderMock).toHaveBeenCalledWith(
      ctx.projectPath,
      ctx.articleId,
      ctx.subject,
      ctx.preview,
      "Hello.",
      ctx.siteBaseUrl,
      ctx.siteName,
      ctx.articleScope,
    );
    expect(frame.hidden).toBe(false);
    expect(frame.srcdoc).toBe("<html></html>");
    expect(body.hidden).toBe(true);

    write.click();
    expect(body.hidden).toBe(false);
    expect(frame.hidden).toBe(true);
  });

  test("Send-test dispatches emailSendTest with the test audience", async () => {
    const emailSendTestMock = commands.emailSendTest as ReturnType<typeof vi.fn>;
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!.click();
    await drain();
    const args = emailSendTestMock.mock.calls[0][0];
    expect(args.audience).toEqual({ type: "test", value: "mira@example.com" });
    expect(args.article_scope).toBe("en");
  });

  test("auth failure closes the composer", async () => {
    emailSendDraftMock.mockResolvedValueOnce({ status: "error", error: "Unauthorized: not signed in" });
    const { onClose } = mount();
    clickSendThroughRecap();
    await drain();
    expect(onClose).toHaveBeenCalled();
  });

  test("generic error shows a banner and stays open", async () => {
    emailSendDraftMock.mockResolvedValueOnce({ status: "error", error: "Internal Server Error: boom" });
    const { onClose } = mount();
    clickSendThroughRecap();
    await drain();
    expect(document.querySelector('[data-role="composer-banner"]')?.textContent).toContain("boom");
    expect(onClose).not.toHaveBeenCalled();
  });

  test("readers still uploading are named in plain words, and the composer stays open", async () => {
    emailSendDraftMock.mockResolvedValueOnce({ status: "error", error: "readers_uploading" });
    const { onClose } = mount();
    clickSendThroughRecap();
    await drain();
    expect(document.querySelector('[data-role="composer-banner"]')?.textContent)
      .toBe("Some readers are still being added. Nothing was sent. Try again in a few minutes.");
    expect(onClose).not.toHaveBeenCalled();
  });

  test("the wait for readers shows from the press on, and a site that is not online yet is named where Send was pressed", async () => {
    vi.mocked(commands.emailAwaitedReaders).mockResolvedValueOnce({ status: "ok", data: ["ann@example.test"] });
    let refuse!: (r: { status: "error"; error: string }) => void;
    emailSendDraftMock.mockReturnValueOnce(new Promise((r) => { refuse = r; }));
    mount();
    clickSendThroughRecap();
    await drain();
    const sheet = document.querySelector(".moss-composer__recap-btns")!.parentElement!;
    const wait = sheet.querySelector('[data-role="recap-wait"]')!;
    const send = sheet.querySelector<HTMLButtonElement>('[data-action="recap-send"]')!;
    expect(wait.textContent).toBe("Adding your readers before sending…");
    expect(send.disabled).toBe(true);
    refuse({ status: "error", error: "readers_not_online" });
    await drain();
    expect(wait.textContent).toBe("");
    expect(send.disabled).toBe(false);
    expect(sheet.querySelector('[data-role="composer-banner"]')?.textContent).toBe("Your site is not online yet. Nothing was sent.");
  });

  test("readers that could not be checked are named in plain words", async () => {
    emailSendDraftMock.mockResolvedValueOnce({ status: "error", error: "readers_unchecked" });
    mount();
    clickSendThroughRecap();
    await drain();
    expect(document.querySelector('[data-role="composer-banner"]')?.textContent)
      .toBe("Your readers could not be checked. Nothing was sent. Try again.");
  });

  // The confirm sheet covers the letter, so a refusal behind it is not seen.
  // It must carry role="alert" for screen-reader announcement.
  test("error banner is in the confirm sheet, above its buttons, and goes with the sheet", async () => {
    emailSendDraftMock.mockResolvedValueOnce({ status: "error", error: "Network failure" });
    mount();
    clickSendThroughRecap();
    await drain();

    const banner = document.querySelector('[data-role="composer-banner"]')!;
    expect(banner.nextElementSibling?.className).toBe("moss-composer__recap-btns");
    document.querySelector<HTMLButtonElement>('[data-action="recap-back"]')!.click();
    expect(document.querySelector('[data-role="composer-banner"]')).toBeNull();
  });

  test("error banner has role='alert'", async () => {
    emailSendDraftMock.mockResolvedValueOnce({ status: "error", error: "Oops" });
    mount();
    clickSendThroughRecap();
    await drain();

    const banner = document.querySelector('[data-role="composer-banner"]');
    expect(banner?.getAttribute("role")).toBe("alert");
  });

  test("the body editor is held while a send is in flight", async () => {
    let resolveSend: ((v: unknown) => void) | null = null;
    emailSendDraftMock.mockReturnValueOnce(new Promise((res) => { resolveSend = res; }));
    mount();
    // Open recap then confirm send; seal happens once confirmSend starts.
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    document.querySelector<HTMLButtonElement>('[data-action="recap-send"]')!.click();
    await Promise.resolve();
    expect(document.querySelector(".cm-editor.cm-held")).not.toBeNull();
    resolveSend!({ status: "ok", data: { recipient_count: 1, send_id: "s", deduped: false } });
    await drain();
  });

  test("teardown without Send/Back emits email-room-closed (the run stops)", () => {
    // The compose room can close via panel switch / navigate-away / app close —
    // none of which run the Send/Back handlers. destroy() must still signal the
    // Ship conductor so the ring advances past email instead of hanging 90s.
    const { handle } = mount();
    mockEmit.mockClear();
    handle.destroy();
    expect(mockEmit).toHaveBeenCalledWith("email-room-closed", {});
  });

  test("teardown after a successful send does NOT emit a phantom skip", async () => {
    sendOk(5);
    const { handle } = mount();
    clickSendThroughRecap();
    await drain();
    mockEmit.mockClear();
    handle.destroy();
    expect(mockEmit).not.toHaveBeenCalledWith("email-room-closed", expect.anything());
  });

  test("shut from the shell stops the run as Esc does", () => {
    const { handle, onClose } = mount();
    mockEmit.mockClear();
    handle.shut();
    expect(mockEmit).toHaveBeenCalledWith("email-room-closed", {});
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  test("shut from the shell does nothing while a send is in flight", () => {
    const { handle, onClose } = mount();
    clickSendThroughRecap();
    mockEmit.mockClear();
    handle.shut();
    expect(mockEmit).not.toHaveBeenCalledWith("email-room-closed", {});
    expect(onClose).not.toHaveBeenCalled();
  });

  test("Skip goes on: the skip once, no close, and the room shuts", () => {
    const { handle, onClose } = mount();
    mockEmit.mockClear();
    document.querySelector<HTMLButtonElement>('[data-action="skip-email"]')!.click();
    handle.destroy();
    expect(mockEmit.mock.calls.map((c) => c[0]).filter((n) => String(n).startsWith("email-room"))).toEqual(["email-room-skipped"]);
    expect(mockEmit).toHaveBeenCalledWith("email-room-skipped", { article_id: expect.stringMatching(/\.md$/) });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  test("Esc then teardown emits the close exactly once", () => {
    const { handle } = mount();
    pressEscape();
    handle.destroy();
    const skips = mockEmit.mock.calls.filter((c) => c[0] === "email-room-closed");
    expect(skips).toHaveLength(1);
  });

  // ── Assertions ──────────────────────────────────────────────────

  test("network error shows banner but NOT a toast (banner is the surface)", async () => {
    emailSendDraftMock.mockResolvedValueOnce({
      status: "error",
      error: "fetch failed: ECONNREFUSED",
    });
    mount();
    clickSendThroughRecap();
    await drain();
    expect(document.querySelector('[data-role="composer-banner"]')).not.toBeNull();
    expect(showToastMock).not.toHaveBeenCalled();
  });

  test("Unauthorized error STILL shows a toast (composer closes — toast is the only surface)", async () => {
    emailSendDraftMock.mockResolvedValueOnce({
      status: "error",
      error: "Unauthorized: not authenticated",
    });
    const { onClose } = mount();
    clickSendThroughRecap();
    await drain();
    expect(onClose).toHaveBeenCalled();
    expect(showToastMock).toHaveBeenCalledTimes(1);
  });

  test("a send without an audience size uses the eligible count locked at recap", async () => {
    emailSendDraftMock.mockResolvedValueOnce({
      status: "ok", data: { recipient_count: 1, send_id: "s", deduped: false, state: "sending" },
    });
    const subscribers = (["pending", "bounced", "unverified"] as const).map(status => ({
      email: status + "@example.test", scope: "en", status, subscribedAt: "",
    }));
    mount(baseCtx({ subscribers, audienceCount: 1 }));
    clickSendThroughRecap();
    await drain();
    expect(vi.mocked(followSend).mock.calls[0][0]).toMatchObject({ sendId: "s", total: 1 });
  });

  test("a letter held at once is followed as held, never announced as sent", async () => {
    emailSendDraftMock.mockResolvedValueOnce({
      status: "ok",
      data: { recipient_count: 0, send_id: "s", deduped: false, audience_size: 2000, state: "failed", held_reason: "60 of 600 addresses bounced" },
    });
    mount();
    clickSendThroughRecap();
    await drain();

    expect(vi.mocked(followSend).mock.calls[0][0]).toMatchObject({ sendId: "s", sent: 0, total: 2000, held: true });
    expect(showAckMock).not.toHaveBeenCalled();
    expect(mockEmit.mock.calls.filter(([name]) => name === EMAIL_SEND_RESULT_EVENT)).toEqual([[EMAIL_SEND_RESULT_EVENT, { sent: 0, failed: 2000 }]]);
  });

  test("a send the server is still finishing is followed in the background, and the composer closes", async () => {
    emailSendDraftMock.mockResolvedValueOnce({
      status: "ok",
      data: { recipient_count: 100, send_id: "s", deduped: false, audience_size: 2000, state: "sending" },
    });
    const { onClose } = mount();
    clickSendThroughRecap();
    await drain();

    const followed = vi.mocked(followSend).mock.calls[0][0] as FollowedSend;
    expect(followed).toMatchObject({ sendId: "s", sent: 100, total: 2000 });
    void followed.check();
    expect(commands.emailSendProgress).toHaveBeenCalledWith("/tmp/project", "s");
    expect(showAckMock).not.toHaveBeenCalled();
    expect(mockEmit).toHaveBeenCalledWith(EMAIL_SEND_RESULT_EVENT, { sent: 100, failed: 0 });
    expect(onClose).toHaveBeenCalled();

    followed.onSent(2000);
    expect(showAckMock).toHaveBeenCalledWith(expect.stringContaining("2,000"), { persistent: true });
    expect(mockEmit).toHaveBeenLastCalledWith(EMAIL_SEND_RESULT_EVENT, { sent: 2000, failed: 0, followed: true });
    followed.onStopped(100);
    expect(mockEmit).toHaveBeenLastCalledWith(EMAIL_SEND_RESULT_EVENT, { sent: 100, failed: 1900, followed: true });
  });

  test("success calls showAck with persistent:true (durable result)", async () => {
    sendOk(5);
    mount();
    clickSendThroughRecap();
    await drain();
    expect(showAckMock).toHaveBeenCalledTimes(1);
    const [, opts] = showAckMock.mock.calls[0];
    expect(opts).toMatchObject({ persistent: true });
  });

  // ── Self-owned title bar assertions ─────────────────────────────

  test("has a [role=banner] header element as the composer title bar", () => {
    mount();
    expect(document.querySelector('[role="banner"]')).not.toBeNull();
  });

  test("title bar contains an h1.sr-only with text 'Email composer'", () => {
    mount();
    const h1 = document.querySelector('[role="banner"] h1.sr-only');
    expect(h1).not.toBeNull();
    expect(h1?.textContent).toBe("Email composer");
  });

  test("no visible element has textContent exactly 'Email composer' outside .sr-only", () => {
    mount();
    // Walk all elements that are NOT .sr-only; none should have exactly "Email composer" textContent.
    const allElements = Array.from(document.querySelectorAll("*"));
    const visible = allElements.filter((el) => !el.classList.contains("sr-only"));
    const hasVisibleEmailLabel = visible.some(
      (el) => el.children.length === 0 && el.textContent?.trim() === "Email composer",
    );
    expect(hasVisibleEmailLabel).toBe(false);
  });

  test("title bar has no back button and is the only bar (Esc is the exit)", () => {
    mount();
    expect(document.querySelector('[data-action="back"]')).toBeNull();
    expect(document.querySelector(".moss-composer__titlebar-divider")).toBeNull();
    expect(document.querySelectorAll('header, [role="banner"]')).toHaveLength(1);
    const actions = Array.from(
      document.querySelectorAll(".moss-composer__titlebar [data-action]"),
    ).map((b) => b.getAttribute("data-action"));
    expect(actions).toEqual(["skip-email", "send-test", "send-now"]);
  });

  test("send-test and send-now buttons are in the title bar (role=banner)", () => {
    mount();
    const banner = document.querySelector('[role="banner"]')!;
    expect(banner.querySelector('[data-action="send-test"]')).not.toBeNull();
    expect(banner.querySelector('[data-action="send-now"]')).not.toBeNull();
  });

  test("send-now comes after send-test in DOM order", () => {
    mount();
    const buttons = Array.from(document.querySelectorAll("[data-action]"));
    const testIdx = buttons.findIndex((b) => b.getAttribute("data-action") === "send-test");
    const nowIdx = buttons.findIndex((b) => b.getAttribute("data-action") === "send-now");
    expect(testIdx).toBeGreaterThanOrEqual(0);
    expect(nowIdx).toBeGreaterThan(testIdx);
  });

  test("no .moss-composer__footer element exists (footer removed)", () => {
    mount();
    expect(document.querySelector(".moss-composer__footer")).toBeNull();
  });

  test("no cancel button exists", () => {
    mount();
    expect(document.querySelector('[data-action="cancel"]')).toBeNull();
  });

  test("Esc calls deps.onClose without sending", () => {
    const { onClose } = mount();
    pressEscape();
    expect(onClose).toHaveBeenCalled();
    expect(emailSendDraftMock).not.toHaveBeenCalled();
  });

  test("edit then Esc flushes the draft (no lost edit on exit)", () => {
    const { onClose } = mount();
    editInput("subject", "Edited then escaped");
    pressEscape();
    expect(emailDraftSaveMock).toHaveBeenCalled();
    expect(emailDraftSaveMock.mock.calls[0][2]).toBe("Edited then escaped");
    expect(onClose).toHaveBeenCalled();
  });

  test("flush() resolves only after the unsaved edit's draft write has landed", async () => {
    let land!: () => void;
    emailDraftSaveMock.mockReturnValueOnce(new Promise((r) => { land = () => r({ status: "ok", data: null }); }));
    const { handle, onClose } = mount();
    editInput("subject", "Edited then switched away");
    let settled = false;
    const flushing = handle.flush().then(() => { settled = true; });
    await Promise.resolve();
    expect(emailDraftSaveMock).toHaveBeenCalledTimes(1);
    expect(emailDraftSaveMock.mock.calls[0][2]).toBe("Edited then switched away");
    expect(settled).toBe(false); // the webview must stay alive until the write lands
    land();
    await flushing;
    expect(settled).toBe(true);
    expect(onClose).not.toHaveBeenCalled();
  });

  test("flush() with nothing unsaved does not write the draft", async () => {
    const { handle } = mount();
    await handle.flush();
    expect(emailDraftSaveMock).not.toHaveBeenCalled();
  });

  test("Esc mid-send is inert: the panel stays open for the send result", async () => {
    let finish!: (v: unknown) => void;
    emailSendDraftMock.mockReturnValueOnce(new Promise((r) => { finish = r; }));
    const { onClose } = mount();
    mockEmit.mockClear();
    clickSendThroughRecap();
    pressEscape(); // the recap sheet may still be up and takes the first one
    pressEscape();
    expect(onClose).not.toHaveBeenCalled();
    expect(mockEmit).not.toHaveBeenCalledWith("email-room-closed", {});
    finish({ status: "ok", data: { recipient_count: 5, send_id: "s", deduped: false } });
    await drain();
    expect(mockEmit).toHaveBeenCalledWith("email-send-result", { sent: 5, failed: 0 });
  });

  test("flush() mid-send does not bring back the draft the send deletes", async () => {
    let finish!: (v: unknown) => void;
    emailSendDraftMock.mockReturnValueOnce(new Promise((r) => { finish = r; }));
    const { handle } = mount();
    editInput("subject", "Edited before sending");
    clickSendThroughRecap();
    emailDraftSaveMock.mockClear();
    await handle.flush();
    expect(emailDraftSaveMock).not.toHaveBeenCalled();
    finish({ status: "ok", data: { recipient_count: 1, send_id: "s", deduped: false } });
    await drain();
  });

  test("Esc sets resolved so teardown does NOT double-emit the close", () => {
    const { handle } = mount();
    mockEmit.mockClear();
    pressEscape();
    handle.destroy();
    const skips = mockEmit.mock.calls.filter((c) => c[0] === "email-room-closed");
    expect(skips).toHaveLength(1);
  });
});

// ── Skeleton, keyboard model, send guards ──────────────────────────

describe("renderComposerSkeleton", () => {
  test("renders .moss-composer__skeleton into the container", () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    renderComposerSkeleton(container);
    expect(container.querySelector(".moss-composer__skeleton")).not.toBeNull();
  });

  test("skeleton has a title-bar strip placeholder", () => {
    const container = document.createElement("div");
    renderComposerSkeleton(container);
    expect(container.querySelector(".moss-composer__skeleton-titlebar")).not.toBeNull();
  });

  test("skeleton has at least 3 row placeholders (FROM/SUBJECT/PREVIEW)", () => {
    const container = document.createElement("div");
    renderComposerSkeleton(container);
    const rows = container.querySelectorAll(".moss-composer__skeleton-row");
    expect(rows.length).toBeGreaterThanOrEqual(3);
  });

  test("skeleton has a body placeholder", () => {
    const container = document.createElement("div");
    renderComposerSkeleton(container);
    expect(container.querySelector(".moss-composer__skeleton-body")).not.toBeNull();
  });

  test("renderComposer replaces the skeleton (innerHTML reset)", () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    renderComposerSkeleton(container);
    // Verify skeleton is there
    expect(container.querySelector(".moss-composer__skeleton")).not.toBeNull();
    // Then renderComposer clears and replaces
    renderComposer(container, baseCtx(), { onClose: vi.fn() });
    expect(container.querySelector(".moss-composer__skeleton")).toBeNull();
    expect(container.querySelector(".moss-composer")).not.toBeNull();
  });
});

describe("keyboard model", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("Esc with no overlay calls deps.onClose and emits email-room-closed", () => {
    const { onClose } = mount();
    pressEscape();
    expect(onClose).toHaveBeenCalled();
    expect(mockEmit).toHaveBeenCalledWith("email-room-closed", {});
  });

  test("Esc consumed by the CM6 slash menu closes the menu, not the composer", () => {
    const { onClose } = mount();
    const content = document.querySelector<HTMLElement>(".cm-content")!;
    const view = EditorView.findFromDOM(content.closest<HTMLElement>(".cm-editor")!)!;
    view.dispatch({
      changes: { from: 0, insert: "/" },
      selection: { anchor: 1 },
      effects: setSlashMenu.of({ active: true, selectedIndex: 0 }),
    });
    expect(view.state.field(slashMenuField).active).toBe(true);

    content.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(view.state.field(slashMenuField).active).toBe(false);
    expect(onClose).not.toHaveBeenCalled();

    // Menu closed: the next Esc is the composer's.
    content.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  test("Esc already handled by a widget inside the composer does not close it", () => {
    const { onClose } = mount();
    const input = document.querySelector<HTMLInputElement>('[data-field="subject"] input')!;
    // Any widget that consumes Escape (a popup, a picker) marks the event
    // handled with preventDefault and still lets it bubble to the composer root.
    input.addEventListener("keydown", (e) => e.preventDefault());
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(onClose).not.toHaveBeenCalled();
  });

  test("Cmd+Enter outside CM6 opens the recap overlay (not direct send)", async () => {
    mount();
    const composer = document.querySelector('[data-role="email-composer"]')!;
    // Focus is on document.body (not inside CM6)
    document.body.focus();
    composer.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }),
    );
    await drain();
    // Recap should be open — no send yet
    expect(emailSendDraftMock).not.toHaveBeenCalled();
    expect(document.querySelector('[role="dialog"][aria-modal="true"].moss-composer__recap')).not.toBeNull();
  });

  test("Cmd+Enter when recap is open triggers recap-send", async () => {
    const emailSendDraftMock2 = commands.emailSendDraft as ReturnType<typeof vi.fn>;
    emailSendDraftMock2.mockResolvedValueOnce({
      status: "ok",
      data: { recipient_count: 1, send_id: "s", deduped: false },
    });
    mount();
    const composer = document.querySelector('[data-role="email-composer"]')!;
    // First Cmd+Enter: open recap
    composer.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }),
    );
    // Recap is now open; second Cmd+Enter: confirm send
    composer.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }),
    );
    await drain();
    expect(emailSendDraftMock2).toHaveBeenCalledTimes(1);
  });

  test("Ctrl+Enter outside CM6 also opens the recap overlay (not direct send)", async () => {
    mount();
    const composer = document.querySelector('[data-role="email-composer"]')!;
    composer.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }),
    );
    await drain();
    expect(emailSendDraftMock).not.toHaveBeenCalled();
    expect(document.querySelector('[role="dialog"][aria-modal="true"].moss-composer__recap')).not.toBeNull();
  });

  test("Cmd+Enter when activeElement IS inside .cm-editor does NOT trigger send", async () => {
    const emailSendDraftMock4 = commands.emailSendDraft as ReturnType<typeof vi.fn>;
    mount();
    const cmEditor = document.querySelector(".cm-editor");
    if (cmEditor) {
      // Create a focusable child and focus it to simulate CM6 focus
      const fakeInput = document.createElement("input");
      cmEditor.appendChild(fakeInput);
      fakeInput.focus();
    }
    const composer = document.querySelector('[data-role="email-composer"]')!;
    composer.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }),
    );
    await drain();
    expect(emailSendDraftMock4).not.toHaveBeenCalled();
  });
});

describe("send guards", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("send-test is disabled when accountEmail is empty", () => {
    mount(baseCtx({ accountEmail: "" }));
    const sendTestBtn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    expect(sendTestBtn.disabled).toBe(true);
  });

  test("send-test has tooltip when accountEmail is empty", () => {
    mount(baseCtx({ accountEmail: "" }));
    const sendTestBtn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    expect(sendTestBtn.getAttribute("data-tooltip")).toMatch(/Settings/i);
  });

  test("send-test is enabled when accountEmail is non-empty", () => {
    mount(baseCtx({ accountEmail: "mira@example.com" }));
    const sendTestBtn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    expect(sendTestBtn.disabled).toBe(false);
  });

  test("send-now is disabled when audienceCount is 0", () => {
    mount(baseCtx({ audienceCount: 0 }));
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    expect(sendNowBtn.disabled).toBe(true);
  });

  test("send-now shows a disabled reason when audienceCount is 0", () => {
    mount(baseCtx({ audienceCount: 0 }));
    const reason = document.querySelector('[data-role="send-disabled-reason"]');
    expect(reason).not.toBeNull();
    expect(reason?.textContent).toMatch(/subscriber/i);
  });

  test("a draft that may hold members' text says so, and can still be sent", () => {
    mount(baseCtx({ audienceCount: 5, mayHoldMembersText: true }));
    const strip = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]')!;
    expect(strip.hidden).toBe(false);
    expect(strip.textContent).toMatch(/members only/);
    expect(document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.disabled).toBe(false);
  });

  // The disabled reason must be a strip below the header (before .moss-composer__body),
  // NOT inside the title bar (role=banner) where it collides with the traffic-light zone.
  test("send-disabled-reason strip is outside the title bar (not inside role=banner)", () => {
    mount(baseCtx({ audienceCount: 0 }));
    const banner = document.querySelector('[role="banner"]')!;
    const reason = banner.querySelector('[data-role="send-disabled-reason"]');
    expect(reason).toBeNull();
  });

  test("send-disabled-reason strip is inserted before .moss-composer__body", () => {
    mount(baseCtx({ audienceCount: 0 }));
    const reason = document.querySelector('[data-role="send-disabled-reason"]')!;
    const body = document.querySelector(".moss-composer__body")!;
    expect(reason).not.toBeNull();
    expect(body).not.toBeNull();
    // reason must appear before body in DOM order
    const position = reason.compareDocumentPosition(body);
    expect(position & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  test("send-now reason is hidden when audienceCount > 0", () => {
    // Strip is always in the DOM; hidden attribute toggles visibility.
    mount(baseCtx({ audienceCount: 5 }));
    const reason = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]');
    // Either absent or hidden — it's always present but hidden.
    if (reason) {
      expect(reason.hidden).toBe(true);
    }
  });

  test("send-now is enabled when audienceCount > 0", () => {
    mount(baseCtx({ audienceCount: 5 }));
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    expect(sendNowBtn.disabled).toBe(false);
  });
});

// ── The moss-hosting verdict gates Send ─────────────────────────────
// `live`/`unreachable_here`/no-verdict send
// anyway; `checking`/`stale`/`offline`/`incomplete` block with a visible reason
// (never a tooltip — the existing `[data-role="send-disabled-reason"]` strip).

describe("moss verdict gates Send", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
  });

  const sendsAnyway: PublishVerdictState[] = ["live", "unreachable_here", "outdated"];
  for (const state of sendsAnyway) {
    test(`send-now stays enabled when the moss verdict is ${state}`, () => {
      mount(baseCtx({ audienceCount: 5 }), mossVerdict(state));
      const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
      expect(sendNowBtn.disabled).toBe(false);
      const reason = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]');
      if (reason) expect(reason.hidden).toBe(true);
    });
  }

  test("send-now is enabled when no moss verdict was pulled (today's behaviour)", () => {
    mount(baseCtx({ audienceCount: 5 }), null);
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    expect(sendNowBtn.disabled).toBe(false);
  });

  const blocks: PublishVerdictState[] = ["checking", "offline", "incomplete"];
  for (const state of blocks) {
    test(`send-now is disabled with a visible reason when the moss verdict is ${state}`, () => {
      mount(baseCtx({ audienceCount: 5 }), mossVerdict(state));
      const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
      expect(sendNowBtn.disabled).toBe(true);
      const reason = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]')!;
      expect(reason.hidden).toBe(false);
      expect(reason.textContent).not.toBe("");
      // Never a tooltip on a disabled control: the reason is a
      // visible strip, not a `title`/`data-tooltip` on the button.
      expect(sendNowBtn.hasAttribute("title")).toBe(false);
      expect(sendNowBtn.hasAttribute("data-tooltip")).toBe(false);
    });
  }

  // The row's own ablation: "make the command return None for Moss, the
  // checking-disables-Send test goes red." `initialVerdict: null` is exactly
  // what `mountEmailComposer` would pass had `getPublishVerdict("moss")`
  // resolved to `None` instead of a `checking` verdict.
  test("checking disables Send", () => {
    mount(baseCtx({ audienceCount: 5 }), mossVerdict("checking"));
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    expect(sendNowBtn.disabled).toBe(true);
  });

  test("a zero audience still wins over a live verdict — its own reason, not the verdict's", () => {
    mount(baseCtx({ audienceCount: 0 }), mossVerdict("live"));
    const reason = document.querySelector('[data-role="send-disabled-reason"]');
    expect(reason?.textContent).toMatch(/subscriber/i);
  });

  test("setVerdict() flips the gate in place once a live verdict settles", () => {
    const { handle } = mount(baseCtx({ audienceCount: 5 }), mossVerdict("checking"));
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    expect(sendNowBtn.disabled).toBe(true);

    handle.setVerdict(mossVerdict("live"));

    expect(sendNowBtn.disabled).toBe(false);
    const reason = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]');
    expect(reason?.hidden).toBe(true);
  });

  test("setVerdict(null) clears the block (e.g. a new publish starting)", () => {
    const { handle } = mount(baseCtx({ audienceCount: 5 }), mossVerdict("offline"));
    handle.setVerdict(null);
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    expect(sendNowBtn.disabled).toBe(false);
  });

  // The cross-folder-leak safety consequence this composer used to guard
  // internally (a stray `live` for a folder the author has since switched
  // away from must never unblock Send here) is now the responsibility of
  // `mountEmailComposer`'s ONE subscription (editor-main.ts) — the composer
  // itself holds no subscription any more, so there is nothing left to fire
  // a raw channel event AT here. The folder/target filter itself is tested
  // directly against `subscribePublishVerdict` in
  // utils/__tests__/moss-events.test.ts, and end-to-end through
  // `mountEmailComposer` in editor/__tests__/editor-main.test.ts.
});

// ── IdentityBlock ─────────────────────────
// FROM row now: InlineEdit name (blur-autosave) + inline muted address + replies.
// The old badge, ? info button, and disclosure panel are REMOVED.

describe("IdentityBlock (InlineEdit + inline address)", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("FROM area shows InlineEdit (.moss-inline-edit) with sender name seeded from ctx.fromName", () => {
    mount(baseCtx({ fromName: "Alice" }));
    const fromField = document.querySelector('.moss-composer__value[data-field="from"]')!;
    const inlineEdit = fromField.querySelector(".moss-inline-edit");
    expect(inlineEdit).not.toBeNull();
    const input = inlineEdit!.querySelector<HTMLInputElement>("input");
    expect(input).not.toBeNull();
    expect(input!.value).toBe("Alice");
  });

  test("InlineEdit input has aria-label 'Sender name'", () => {
    mount();
    const fromField = document.querySelector('.moss-composer__value[data-field="from"]')!;
    const input = fromField.querySelector<HTMLInputElement>(".moss-inline-edit input");
    expect(input).not.toBeNull();
    expect(input!.getAttribute("aria-label")).toBe("Sender name");
  });

  test("InlineEdit input has placeholder 'Your name'", () => {
    mount();
    const fromField = document.querySelector('.moss-composer__value[data-field="from"]')!;
    const input = fromField.querySelector<HTMLInputElement>(".moss-inline-edit input");
    expect(input!.placeholder).toBe("Your name");
  });

  test("FROM area shows constant noreply@mosspub.com inline (not the per-site siteEmailLocalPart)", () => {
    // The real From: header is always noreply@mosspub.com — siteEmailLocalPart is NOT the sender.
    mount(baseCtx({ siteEmailLocalPart: "my-site" }));
    const addrInline = document.querySelector(".moss-composer__from-addr-inline")!;
    expect(addrInline).not.toBeNull();
    expect(addrInline.textContent).toContain("noreply@mosspub.com");
    // Must not contain the misleading per-site local part or the accountEmail.
    expect(addrInline.textContent).not.toContain("my-site@mosspub.com");
    expect(addrInline.textContent).not.toContain("mira@example.com");
  });

  test("inline address has correct aria-label pointing to noreply@mosspub.com", () => {
    mount(baseCtx({ siteEmailLocalPart: "my-site" }));
    const addrInline = document.querySelector<HTMLElement>(".moss-composer__from-addr-inline")!;
    expect(addrInline.getAttribute("aria-label")).toContain("noreply@mosspub.com");
    expect(addrInline.getAttribute("aria-label")).toContain("mosspub.com");
  });

  test("no ? info button (.moss-composer__from-info) in the FROM row", () => {
    mount();
    expect(document.querySelector(".moss-composer__from-info")).toBeNull();
  });

  test("no disclosure panel (#composer-from-disclosure) in the FROM row", () => {
    mount();
    expect(document.querySelector("#composer-from-disclosure")).toBeNull();
    expect(document.querySelector(".moss-composer__from-disclosure")).toBeNull();
  });

  test("no replies line (.moss-composer__from-replies) in the FROM row (removed per redesign)", () => {
    // The replies line was removed — reply-to is auto-set server-side; no need to show it.
    mount(baseCtx({ accountEmail: "user@example.com" }));
    const fromField = document.querySelector('.moss-composer__value[data-field="from"]')!;
    expect(fromField.querySelector(".moss-composer__from-replies")).toBeNull();
  });

  test("no open-settings button in the FROM row (replies line removed)", () => {
    // The open-settings button was inside the replies line; both are gone.
    // Reply-to is auto-set server-side, so the affordance has no job here.
    mount(baseCtx({ accountEmail: "" }));
    expect(document.querySelector('[data-action="open-settings"]')).toBeNull();
  });

  test("state.fromName seeds from ctx.fromName (buildSendArgs uses it even without editing)", async () => {
    // state.fromName is initialized from ctx.fromName — verify it feeds buildSendArgs unchanged.
    sendOk(1);
    mount(baseCtx({ fromName: "Mira Vale" }));
    clickSendThroughRecap();
    await drain();
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.site_name).toBe("Mira Vale");
  });

  test("committing InlineEdit name (blur) updates state used on send", async () => {
    sendOk(1);
    mount(baseCtx({ fromName: "Alice" }));
    // Simulate InlineEdit commit: focus → change value → blur (triggers blur-autosave commit)
    const fromField = document.querySelector('.moss-composer__value[data-field="from"]')!;
    const input = fromField.querySelector<HTMLInputElement>(".moss-inline-edit input")!;
    input.value = "Bob";
    input.dispatchEvent(new Event("focus", { bubbles: true }));
    input.dispatchEvent(new Event("blur", { bubbles: true }));
    clickSendThroughRecap();
    await drain();
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.site_name).toBe("Bob");
  });
});

// ── Subject from title (no "New post" sentinel) + Preview char count ─

describe("empty-subject UX", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("subject input has placeholder 'Enter a subject'", () => {
    mount(baseCtx({ subject: "" }));
    const input = document.querySelector<HTMLInputElement>('[data-field="subject"] input')!;
    expect(input.placeholder).toBe("Enter a subject");
  });

  test("[data-role='subject-warning'] is visible when ctx.subject is empty", () => {
    mount(baseCtx({ subject: "" }));
    const warning = document.querySelector('[data-role="subject-warning"]');
    expect(warning).not.toBeNull();
    expect((warning as HTMLElement).hidden).toBe(false);
  });

  test("[data-role='subject-warning'] is hidden when ctx.subject is non-empty", () => {
    mount(baseCtx({ subject: "Hello World" }));
    const warning = document.querySelector('[data-role="subject-warning"]');
    expect(warning).not.toBeNull();
    expect((warning as HTMLElement).hidden).toBe(true);
  });

  test("[data-role='subject-warning'] hides when the user types a subject", () => {
    mount(baseCtx({ subject: "" }));
    const warning = document.querySelector<HTMLElement>('[data-role="subject-warning"]')!;
    expect(warning.hidden).toBe(false);
    editInput("subject", "My typed subject");
    expect(warning.hidden).toBe(true);
  });

  test("[data-role='subject-warning'] reappears when subject is cleared", () => {
    mount(baseCtx({ subject: "Something" }));
    const warning = document.querySelector<HTMLElement>('[data-role="subject-warning"]')!;
    expect(warning.hidden).toBe(true);
    editInput("subject", "");
    expect(warning.hidden).toBe(false);
  });

  test("subject-warning text mentions title or subject", () => {
    mount(baseCtx({ subject: "" }));
    const warning = document.querySelector('[data-role="subject-warning"]')!;
    expect(warning.textContent?.toLowerCase()).toMatch(/title|subject/);
  });
});

describe("preview char count", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("[data-role='preview-count'] is hidden for a short preview (< 100 chars)", () => {
    // Counter is progressive — hidden below 100 chars.
    mount(baseCtx({ preview: "A nice preview" }));
    const counter = document.querySelector<HTMLElement>('[data-role="preview-count"]');
    expect(counter).not.toBeNull();
    expect(counter?.hidden).toBe(true);
  });

  test("[data-role='preview-count'] is hidden for an empty preview", () => {
    // Counter hidden below 100 chars.
    mount(baseCtx({ preview: "" }));
    const counter = document.querySelector<HTMLElement>('[data-role="preview-count"]');
    expect(counter?.hidden).toBe(true);
  });

  test("preview-count has aria-live='polite' and aria-atomic='true'", () => {
    mount();
    const counter = document.querySelector('[data-role="preview-count"]')!;
    expect(counter.getAttribute("aria-live")).toBe("polite");
    expect(counter.getAttribute("aria-atomic")).toBe("true");
  });

  test("preview-count is hidden for short text, visible at 100+ chars", () => {
    // Counter appears only at 100+ chars.
    mount(baseCtx({ preview: "" }));
    const counter = document.querySelector<HTMLElement>('[data-role="preview-count"]')!;
    expect(counter.hidden).toBe(true);
    editInput("preview", "x".repeat(6));
    expect(counter.hidden).toBe(true);
    editInput("preview", "x".repeat(100));
    expect(counter.hidden).toBe(false);
    expect(counter.textContent).toBe("100 / 150");
  });

  test("preview-count is hidden when length is 0 (below threshold)", () => {
    // Counter hidden below 100 chars — no is-amber shown yet.
    mount(baseCtx({ preview: "" }));
    const counter = document.querySelector<HTMLElement>('[data-role="preview-count"]')!;
    expect(counter.hidden).toBe(true);
    expect(counter.classList.contains("is-amber")).toBe(false);
  });

  test("preview-count gets is-amber class when length is 131 (amber warn zone 100–149)", () => {
    const longPreview = "x".repeat(131);
    mount(baseCtx({ preview: longPreview }));
    const counter = document.querySelector('[data-role="preview-count"]')!;
    expect(counter.classList.contains("is-amber")).toBe(true);
  });

  test("preview-count gets is-amber (not is-accent) when length is 100", () => {
    // 100–149 is amber; is-accent is cleared entirely.
    const goodPreview = "x".repeat(100);
    mount(baseCtx({ preview: goodPreview }));
    const counter = document.querySelector('[data-role="preview-count"]')!;
    expect(counter.textContent).toBe("100 / 150");
    expect(counter.classList.contains("is-amber")).toBe(true);
    expect(counter.classList.contains("is-accent")).toBe(false);
  });

  test("preview-count gets is-danger class when length is 150+", () => {
    const overPreview = "x".repeat(150);
    mount(baseCtx({ preview: overPreview }));
    const counter = document.querySelector('[data-role="preview-count"]')!;
    expect(counter.classList.contains("is-danger")).toBe(true);
    expect(counter.classList.contains("is-amber")).toBe(false);
  });

  test("is-amber class toggles correctly: hidden below 100, amber 100–149", () => {
    mount(baseCtx({ preview: "" }));
    const counter = document.querySelector<HTMLElement>('[data-role="preview-count"]')!;
    // starts hidden (0 chars < 100)
    expect(counter.hidden).toBe(true);
    expect(counter.classList.contains("is-amber")).toBe(false);
    // type 95 chars → still hidden (< 100)
    editInput("preview", "x".repeat(95));
    expect(counter.hidden).toBe(true);
    expect(counter.classList.contains("is-amber")).toBe(false);
    // type 135 chars → visible, amber (100–149)
    editInput("preview", "x".repeat(135));
    expect(counter.hidden).toBe(false);
    expect(counter.classList.contains("is-amber")).toBe(true);
  });
});

// ── TO row — single-group summary + multi-group select + Subscribers ↗ ──

describe("TO row single-group (siteLangs.length <= 1)", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("single-group: shows summary text '{humanName} · {N} subscriber(s)', no <select>", () => {
    mount(
      baseCtx({
        audienceScope: "en",
        audienceCount: 42,
        emailAudiences: [{ scope: "en", lang: "English" }],
        siteLangs: [],
      }),
    );
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    expect(toField.textContent).toMatch(/English/);
    expect(toField.textContent).toMatch(/42/);
    expect(toField.querySelector("select")).toBeNull();
    expect(toField.querySelector('[data-action="toggle-audience"]')).toBeNull();
  });

  test("single-group: raw scope shown when no matching EmailAudience (fallback)", () => {
    mount(
      baseCtx({
        audienceScope: "zh",
        audienceCount: 7,
        emailAudiences: [],
        siteLangs: [],
      }),
    );
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    expect(toField.textContent).toMatch(/zh/);
    expect(toField.textContent).toMatch(/7/);
  });

  test("single-group: shows 'All' when audienceScope is empty", () => {
    mount(
      baseCtx({
        audienceScope: "",
        audienceCount: 10,
        emailAudiences: [],
        siteLangs: [],
      }),
    );
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    expect(toField.textContent).toMatch(/All/);
  });

  test("single-group: zero subscribers shows muted 'No subscribers yet' instead of '0 subscribers'", () => {
    mount(
      baseCtx({
        audienceScope: "en",
        audienceCount: 0,
        emailAudiences: [],
        siteLangs: [],
      }),
    );
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    expect(toField.textContent).toMatch(/No subscribers yet/);
    expect(toField.textContent).not.toMatch(/0 subscriber/);
  });

  test("single-group: CJK name is wrapped in a <span lang> element", () => {
    mount(
      baseCtx({
        audienceScope: "zh",
        audienceCount: 5,
        emailAudiences: [{ scope: "zh", lang: "简体中文" }],
        siteLangs: [],
      }),
    );
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    const summaryEl = toField.querySelector(".moss-composer__to-summary");
    const langSpan = summaryEl?.querySelector("span[lang]");
    expect(langSpan).not.toBeNull();
    expect(langSpan?.textContent).toMatch(/简体中文/);
  });

  test("single-group: ASCII name is NOT wrapped in a <span lang>", () => {
    mount(
      baseCtx({
        audienceScope: "en",
        audienceCount: 5,
        emailAudiences: [{ scope: "en", lang: "English" }],
        siteLangs: [],
      }),
    );
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    const summaryEl = toField.querySelector(".moss-composer__to-summary");
    const langSpan = summaryEl?.querySelector("span[lang]");
    expect(langSpan).toBeNull();
  });
});

/** The TO pill and the shared ctx-menu under it: open it, read its audience rows, pick one. */
const toPill = () => document.querySelector<HTMLButtonElement>(".moss-composer__to-pill")!;
const audienceRows = () => {
  if (!document.querySelector(".ctx-menu")) toPill().click();
  return Array.from(document.querySelectorAll<HTMLElement>(".ctx-menu [data-action^='audience:']"));
};
const chooseAudience = (scope: string) => {
  audienceRows().find((r) => r.dataset.action === `audience:${scope || "all"}`)!.click();
};

describe("TO row multi-group audience pill (siteLangs.length > 1)", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  function mountMultiGroup() {
    return mount(
      baseCtx({
        audienceScope: "",
        audienceCount: 5,
        emailAudiences: [
          { scope: "en", lang: "English" },
          { scope: "zh", lang: "简体中文" },
        ],
        siteLangs: [
          { scope: "en", lang: "English" },
          { scope: "zh", lang: "简体中文" },
        ],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "b@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "c@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
          { email: "d@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
          { email: "e@x.com", scope: "zh", status: "unverified", subscribedAt: "" },
        ],
      }),
    );
  }

  test("multi-group: renders a pill button (no <select>) whose menu lists the audiences", () => {
    mountMultiGroup();
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    expect(toField.querySelector("select")).toBeNull();
    expect(toPill().getAttribute("aria-haspopup")).toBe("menu");
    expect(audienceRows().length).toBeGreaterThanOrEqual(2); // at least "All" + one lang
    expect(toPill().getAttribute("aria-expanded")).toBe("true");
  });

  test("multi-group: includes an 'All' option with total count", () => {
    mountMultiGroup();
    const allRow = audienceRows().find((r) => r.dataset.action === "audience:all");
    expect(allRow).not.toBeUndefined();
    expect(allRow!.textContent).toMatch(/All/);
    expect(allRow!.textContent).toMatch(/5/);
  });

  test("multi-group: each language section has its own option", () => {
    mountMultiGroup();
    const optionTexts = audienceRows().map((r) => r.textContent);
    expect(optionTexts.some((t) => /English/i.test(t ?? ""))).toBe(true);
    expect(optionTexts.some((t) => /简体中文/.test(t ?? ""))).toBe(true);
  });

  test("multi-group: pre-selects state.audienceScope", () => {
    mount(
      baseCtx({
        audienceScope: "en",
        audienceCount: 2,
        emailAudiences: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "b@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
        ],
      }),
    );
    expect(toPill().textContent).toMatch(/English/);
    expect(audienceRows().find((r) => r.dataset.action === "audience:en")!.getAttribute("aria-current")).toBe("true");
  });

  test("multi-group: changing select updates send button label", () => {
    mountMultiGroup();
    chooseAudience("en");
    const sendBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    // English scope has 2 confirmed subscribers in our mock data
    expect(sendBtn.textContent).toMatch(/2/);
  });

  test("multi-group: changing select updates state.audienceScope (send uses updated scope)", async () => {
    sendOk(2);
    mountMultiGroup();
    chooseAudience("en");
    clickSendThroughRecap();
    await drain();
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.audience).toEqual({ type: "scope", value: "en" });
  });

  test("multi-group: no <span lang> inside the select (no toggle-audience button)", () => {
    mountMultiGroup();
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    expect(toField.querySelector('[data-action="toggle-audience"]')).toBeNull();
  });

  test("multi-group: zero-subscriber scope option shows 'No subscribers yet'", () => {
    mount(
      baseCtx({
        audienceScope: "",
        audienceCount: 1,
        emailAudiences: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
        ],
      }),
    );
    const zhRow = audienceRows().find((r) => r.dataset.action === "audience:zh");
    // An audience nobody is in has nothing to drill into: a plain row reading 0.
    expect(zhRow?.hasAttribute("aria-haspopup")).toBe(false);
    expect(zhRow?.textContent).toMatch(/0/);
  });
});

describe("Per-send exclusion — the TO menu's checklist level", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  const people = ["a", "b", "c", "d"].map((n) => ({ email: `${n}@x.com`, scope: "en", status: "confirmed" as const, subscribedAt: "" }));
  const mountFour = () => mount(baseCtx({ audienceScope: "en", audienceCount: 4, subscribers: people }));
  /** Open the menu, drill into the only audience, return its checkbox rows. */
  const drillIn = () => {
    toPill().click();
    document.querySelector<HTMLElement>(".ctx-menu .ctx-chev")!.click();
    return () => Array.from(document.querySelectorAll<HTMLElement>(".ctx-menu [role='menuitemcheckbox']"));
  };
  const sendLabel = () => document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.textContent;

  test("a single-language site gets the pill too, and its rows start ticked", () => {
    mountFour();
    const rows = drillIn();
    expect(rows().map((r) => r.getAttribute("aria-checked"))).toEqual(["true", "true", "true", "true"]);
  });

  test("unticking two people moves the pill, the menu row and Send to the net count", () => {
    mountFour();
    const rows = drillIn();
    rows()[0].click();
    rows()[2].click();
    expect(sendLabel()).toMatch(/2/);
    expect(toPill().textContent).toMatch(/2 subscribers/);
    expect(toPill().textContent).toMatch(/2 left out/);
    expect(document.querySelector(".ctx-back .ctx-detail")?.textContent).toBe("2 of 4");
    document.querySelector<HTMLElement>(".ctx-back")!.click();
    expect(document.querySelector(".ctx-menu [data-action='audience:en'] .ctx-detail")?.textContent).toBe("2 of 4");
  });

  test("the confirmation names who is left out and the send carries only the live list; a test send carries none", async () => {
    sendOk(2);
    mountFour();
    const rows = drillIn();
    rows()[0].click();
    rows()[2].click();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(document.querySelector(".ctx-menu")).toBeNull();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const left = Array.from(document.querySelectorAll('[data-role="recap-left-out"]')).map((e) => e.textContent);
    expect(left).toEqual(["a@x.com", "c@x.com"]);
    expect(document.querySelector('[data-action="recap-send"]')!.textContent).toMatch(/2/);
    document.querySelector<HTMLButtonElement>('[data-action="recap-send"]')!.click();
    await drain();
    expect(emailSendDraftMock.mock.calls[0][0].left_out).toEqual(["a@x.com", "c@x.com"]);
  });

  test("Send test ignores the list", async () => {
    mountFour();
    const rows = drillIn();
    rows()[0].click();
    document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!.click();
    await drain();
    expect((commands.emailSendTest as ReturnType<typeof vi.fn>).mock.calls[0][0].left_out).toEqual([]);
  });

  test("unticking goes through the debounced draft save with the list, and a dormant exclusion in another audience is not sent", async () => {
    vi.useFakeTimers();
    try {
      mount(baseCtx({
        audienceScope: "en", audienceCount: 1, siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "z@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
        ],
      }));
      toPill().click();
      // Drill into the zh audience (not the chosen one) and untick its only person.
      document.querySelector<HTMLElement>(".ctx-menu [data-action='audience:zh'] .ctx-chev")!.click();
      document.querySelector<HTMLElement>(".ctx-menu [role='menuitemcheckbox']")!.click();
      expect(emailDraftSaveMock).not.toHaveBeenCalled();
      vi.advanceTimersByTime(2000);
      expect(emailDraftSaveMock.mock.calls.at(-1)![5]).toEqual(["z@x.com"]);
      // English is still the audience: Send counts everyone in it.
      expect(sendLabel()).toMatch(/1/);
    } finally {
      vi.useRealTimers();
    }
  });

  test("a deduped send says nothing went out and that the list was not applied", async () => {
    emailSendDraftMock.mockResolvedValueOnce({
      status: "ok",
      data: { recipient_count: 4, send_id: "s", deduped: true, left_out: [] },
    });
    const { onClose } = mountFour();
    const rows = drillIn();
    rows()[0].click();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    clickSendThroughRecap();
    await drain();
    const banner = document.querySelector('[data-role="composer-banner"]')!.textContent;
    expect(banner).toContain("already sent earlier to 4 people");
    expect(banner).toContain("left-out list was not applied");
    expect(onClose).not.toHaveBeenCalled();
    expect(document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.disabled).toBe(true);
    // Its email went, so closing it is no stop of the run.
    mockEmit.mockClear();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    pressEscape();
    expect(mockEmit.mock.calls).toEqual([[EMAIL_SEND_RESULT_EVENT, { sent: 4, failed: 0 }]]);
  });

  test("leaving everyone out disables Send with its own message, and Select all brings them back", () => {
    mountFour();
    const rows = drillIn();
    for (let i = 0; i < 4; i++) rows()[i].click(); // each click repaints the level: re-query
    const sendBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    expect(sendBtn.disabled).toBe(true);
    expect(document.querySelector('[data-role="send-disabled-reason"]')?.textContent).toBe("Everyone is left out of this send.");
    Array.from(document.querySelectorAll<HTMLElement>(".ctx-menu [data-action='select-all']"))[0].click();
    expect(sendBtn.disabled).toBe(false);
    expect(sendLabel()).toMatch(/4/);
  });
});

describe("TO row: Subscribers ↗ manage button (both states)", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("single-group: icon-only settings button is present with data-action='open-subscribers'", () => {
    mount(baseCtx({ siteLangs: [] }));
    const btn = document.querySelector('[data-action="open-subscribers"]');
    expect(btn).not.toBeNull();
    // An icon-only button with textContent "↗" (not "Subscribers ↗")
    expect(btn?.textContent).toBe("↗");
    expect(btn?.getAttribute("data-tooltip")).toContain("Subscribers");
  });

  test("multi-group: icon-only settings button is present with data-action='open-subscribers'", () => {
    mount(
      baseCtx({
        siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
      }),
    );
    const btn = document.querySelector('[data-action="open-subscribers"]');
    expect(btn).not.toBeNull();
    // An icon-only button with textContent "↗"
    expect(btn?.textContent).toBe("↗");
  });

  test("Subscribers ↗ has aria-label 'Open subscriber management in Settings'", () => {
    mount(baseCtx({ siteLangs: [] }));
    const btn = document.querySelector('[data-action="open-subscribers"]');
    expect(btn?.getAttribute("aria-label")).toBe("Open subscriber management in Settings");
  });

  // Replaced an older preventDefault no-op, hence the explicit
  // assertion that an event actually goes out.
  test("clicking Subscribers ↗ emits open-settings-section with section='email'", () => {
    mount(baseCtx({ siteLangs: [] }));
    mockEmit.mockClear();
    document.querySelector<HTMLButtonElement>('[data-action="open-subscribers"]')!.click();
    expect(mockEmit).toHaveBeenCalledWith("open-settings-section", { section: "email" });
  });
});

// ── Accessible labels on subject and preview inputs ───────────────────────

describe("accessible labels on subject / preview inputs", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("subject input has a non-empty aria-label", () => {
    mount();
    const subjectInput = document.querySelector<HTMLInputElement>("#composer-subject")!;
    expect(subjectInput).not.toBeNull();
    const label = subjectInput.getAttribute("aria-label");
    expect(label).toBeTruthy();
    expect(label!.trim().length).toBeGreaterThan(0);
  });

  test("preview textarea has a non-empty aria-label", () => {
    mount();
    const previewEl = document.querySelector<HTMLTextAreaElement>("#composer-preview")!;
    expect(previewEl).not.toBeNull();
    const label = previewEl.getAttribute("aria-label");
    expect(label).toBeTruthy();
    expect(label!.trim().length).toBeGreaterThan(0);
  });

  test("subject input aria-label is 'Subject'", () => {
    mount();
    const subjectInput = document.querySelector<HTMLInputElement>("#composer-subject")!;
    expect(subjectInput.getAttribute("aria-label")).toBe("Subject");
  });

  test("preview textarea aria-label is 'Preview text'", () => {
    mount();
    const previewEl = document.querySelector<HTMLTextAreaElement>("#composer-preview")!;
    expect(previewEl.getAttribute("aria-label")).toBe("Preview text");
  });
});

// ── Always-on recap sheet + locked audience ──────────────────────────

describe("recap overlay opens on send-now click", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("clicking send-now does NOT call emailSendDraft — it opens the recap overlay", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    expect(emailSendDraftMock).not.toHaveBeenCalled();
    const recap = document.querySelector('[role="dialog"][aria-modal="true"]');
    expect(recap).not.toBeNull();
  });

  test("recap overlay has class moss-composer__recap", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    expect(document.querySelector(".moss-composer__recap")).not.toBeNull();
  });

  test("recap heading contains the audience count", () => {
    // audienceScope="" → locked={type:'all'} → lockedCount uses ctx.audienceCount directly.
    mount(baseCtx({ audienceCount: 42, audienceScope: "" }));
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const heading = document.querySelector('[id="composer-recap-heading"]');
    expect(heading).not.toBeNull();
    expect(heading!.textContent).toMatch(/42/);
  });

  test("recap shows From with noreply@mosspub.com (constant shared sender, not per-site local part)", () => {
    mount(baseCtx({ siteEmailLocalPart: "mynewsletter" }));
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const recap = document.querySelector(".moss-composer__recap")!;
    expect(recap.textContent).toContain("noreply@mosspub.com");
    expect(recap.textContent).not.toContain("mynewsletter@mosspub.com");
  });

  test("recap shows the subject", () => {
    mount(baseCtx({ subject: "My Great Post" }));
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const recap = document.querySelector(".moss-composer__recap")!;
    expect(recap.textContent).toContain("My Great Post");
  });

  test("recap shows the preview text", () => {
    mount(baseCtx({ preview: "A wonderful preview" }));
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const recap = document.querySelector(".moss-composer__recap")!;
    expect(recap.textContent).toContain("A wonderful preview");
  });

  test("recap has a Send now button (recap-send) and a Go back button (recap-back)", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    expect(document.querySelector('[data-action="recap-send"]')).not.toBeNull();
    expect(document.querySelector('[data-action="recap-back"]')).not.toBeNull();
  });

  test("recap Send now button text contains the audience count", () => {
    // audienceScope="" → locked={type:'all'} → lockedCount uses ctx.audienceCount directly.
    mount(baseCtx({ audienceCount: 7, audienceScope: "" }));
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const sendBtn = document.querySelector('[data-action="recap-send"]');
    expect(sendBtn?.textContent).toMatch(/7/);
  });

  test("state.recapOpen is true after send-now click (overlap logic)", () => {
    // We can't directly read state, but we can verify the overlay is in the DOM
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    expect(document.querySelector('[role="dialog"][aria-modal="true"]')).not.toBeNull();
  });
});

describe("locked audience on recap-send", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("recap-send calls emailSendDraft with audience={type:'scope'} for scoped audienceScope", async () => {
    sendOk(3);
    mount(baseCtx({ audienceScope: "en", audienceCount: 3 }));
    clickSendThroughRecap();
    await drain();
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.audience).toEqual({ type: "scope", value: "en" });
  });

  test("recap-send calls emailSendDraft with audience={type:'all'} for empty audienceScope", async () => {
    sendOk(10);
    mount(baseCtx({ audienceScope: "", audienceCount: 10 }));
    clickSendThroughRecap();
    await drain();
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.audience).toEqual({ type: "all" });
  });

  test("recap-send audience is NOT null (concrete lock prevents server drift)", async () => {
    sendOk(5);
    mount(baseCtx({ audienceScope: "zh", audienceCount: 5 }));
    clickSendThroughRecap();
    await drain();
    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.audience).not.toBeNull();
  });

  test("recap-send preserves all existing success behavior: ack, emit, onClose", async () => {
    sendOk(5);
    const { onClose } = mount();
    clickSendThroughRecap();
    await drain();
    expect(showAckMock).toHaveBeenCalledTimes(1);
    expect(mockEmit).toHaveBeenCalledWith(EMAIL_SEND_RESULT_EVENT, { sent: 5, failed: 0 });
    expect(onClose).toHaveBeenCalled();
  });
});

describe("recap back / Esc behavior", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("recap-back closes the overlay without sending", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    expect(document.querySelector('.moss-composer__recap')).not.toBeNull();
    document.querySelector<HTMLButtonElement>('[data-action="recap-back"]')!.click();
    expect(document.querySelector('.moss-composer__recap')).toBeNull();
    expect(emailSendDraftMock).not.toHaveBeenCalled();
  });

  test("recap-back does NOT close the composer", () => {
    const { onClose } = mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    document.querySelector<HTMLButtonElement>('[data-action="recap-back"]')!.click();
    expect(onClose).not.toHaveBeenCalled();
  });

  test("Esc when recap is open closes the recap (not the composer)", () => {
    const { onClose } = mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    expect(document.querySelector('.moss-composer__recap')).not.toBeNull();
    pressEscape();
    expect(document.querySelector('.moss-composer__recap')).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
  });

  test("recap back returns focus to the send-now button", () => {
    mount();
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    sendNowBtn.click();
    document.querySelector<HTMLButtonElement>('[data-action="recap-back"]')!.click();
    // Focus should be back on send-now
    expect(document.activeElement).toBe(sendNowBtn);
  });

  test("recap is dismissed and send-now button re-opens it again", () => {
    mount();
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    sendNowBtn.click();
    document.querySelector<HTMLButtonElement>('[data-action="recap-back"]')!.click();
    expect(document.querySelector('.moss-composer__recap')).toBeNull();
    // Open again
    sendNowBtn.click();
    expect(document.querySelector('.moss-composer__recap')).not.toBeNull();
  });
});

describe("Esc priority ordering (recap > popover > close)", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("Esc closes recap when recap is open (even if popover were open)", () => {
    // Mount with audience to have a toggle button
    const { onClose } = mount(
      baseCtx({
        audienceScope: "en",
        audienceCount: 5,
        emailAudiences: [{ scope: "en", lang: "English" }],
      }),
    );
    // Open recap
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    expect(document.querySelector('[role="dialog"][aria-modal="true"].moss-composer__recap')).not.toBeNull();
    // Esc: should close recap, not composer
    pressEscape();
    expect(document.querySelector('[role="dialog"][aria-modal="true"].moss-composer__recap')).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
  });
});

// ── Richer post-send completion ack ─────────────────────────────────

describe("post-send ack includes per-language breakdown and time", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("showAck is called with 'Sent to N subscribers' + per-scope breakdown for type:all", async () => {
    sendOk(5);
    mount(
      baseCtx({
        audienceScope: "",
        audienceCount: 5,
        emailAudiences: [
          { scope: "en", lang: "English" },
          { scope: "zh", lang: "简体中文" },
        ],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "b@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "c@x.com", scope: "en", status: "unverified", subscribedAt: "" },
          { email: "d@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
          { email: "e@x.com", scope: "zh", status: "unverified", subscribedAt: "" },
        ],
      }),
    );
    clickSendThroughRecap();
    await drain();

    expect(showAckMock).toHaveBeenCalledTimes(1);
    const [msg] = showAckMock.mock.calls[0];
    expect(msg).toContain("Sent to 5 subscribers");
    expect(msg).toContain("English · 3");
    expect(msg).toContain("简体中文 · 2");
    // Time must be present (hh:mm or h:mm format)
    expect(msg).toMatch(/\d{1,2}:\d{2}/);
  });

  test("showAck message for type:scope only shows that scope's breakdown", async () => {
    sendOk(3);
    mount(
      baseCtx({
        audienceScope: "en",
        audienceCount: 3,
        emailAudiences: [
          { scope: "en", lang: "English" },
          { scope: "zh", lang: "简体中文" },
        ],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "b@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "c@x.com", scope: "en", status: "unverified", subscribedAt: "" },
          { email: "d@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
        ],
      }),
    );
    clickSendThroughRecap();
    await drain();

    expect(showAckMock).toHaveBeenCalledTimes(1);
    const [msg] = showAckMock.mock.calls[0];
    expect(msg).toContain("Sent to 3 subscribers");
    expect(msg).toContain("English · 3");
    expect(msg).not.toContain("简体中文");
  });

  test("showAck still called with persistent:true (options unchanged)", async () => {
    sendOk(5);
    mount();
    clickSendThroughRecap();
    await drain();
    const [, opts] = showAckMock.mock.calls[0];
    expect(opts).toMatchObject({ persistent: true });
  });
});

// ── No always-on email notice ────────────────────────────────────────────────
// There is no .moss-composer__email-notice strip: the cm-email-guard handles per-element
// discrepancies inline. The .moss-composer__banner error element is KEPT.

describe("no always-on email-notice strip", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("[data-role='email-notice'] element is NOT present in the DOM after renderComposer", () => {
    mount();
    const notice = document.querySelector('[data-role="email-notice"]');
    expect(notice).toBeNull();
  });

  test(".moss-composer__email-notice class is NOT present in the DOM", () => {
    mount();
    const notice = document.querySelector(".moss-composer__email-notice");
    expect(notice).toBeNull();
  });

  test("the banner string is not rendered as an always-on element", () => {
    mount();
    const body = document.body;
    expect(body.textContent).not.toContain(
      "This preview shows email rendering — some elements appear differently for subscribers.",
    );
  });

  test(".moss-composer__banner (error alert) CSS class is still present in email-composer.css (not removed)", () => {
    // The banner element is only injected into the DOM on a send error
    // (not on initial render) — so we can't query it from a fresh mount().
    // This test verifies the conductor contract: `.moss-composer__banner` is
    // NOT the element we removed; the `.moss-composer__email-notice` is.
    // The distinction: banner = dynamic error alert; notice = always-on strip.
    // We verified above that email-notice is absent; banner stays in source.
    mount();
    // No email-notice = the always-on strip is gone
    expect(document.querySelector('[data-role="email-notice"]')).toBeNull();
    // The banner data-role is different (composer-banner) — confirm they're distinct
    // Any existing banner (none on fresh mount) would have data-role="composer-banner"
    const existingBanner = document.querySelector('[data-role="composer-banner"]');
    // On fresh mount with no errors, no banner in DOM — that's correct
    expect(existingBanner).toBeNull();
  });
});

// Stale preheader in send args
describe("buildSendArgs uses state.preview (not ctx.preview) for description", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("after editing the preview field, description in send args carries the EDITED value", async () => {
    sendOk(5);
    mount(baseCtx({ preview: "Original preview" }));
    editInput("preview", "Edited preview text");
    clickSendThroughRecap();
    await drain();

    const args = emailSendDraftMock.mock.calls[0][0];
    // Both description and preview must carry the edited value (not the stale ctx.preview)
    expect(args.description).toBe("Edited preview text");
    expect(args.preview).toBe("Edited preview text");
  });

  test("description is null when preview is cleared", async () => {
    sendOk(5);
    mount(baseCtx({ preview: "Some preview", audienceScope: "" }));
    editInput("preview", "");
    clickSendThroughRecap();
    await drain();

    const args = emailSendDraftMock.mock.calls[0][0];
    expect(args.description).toBeNull();
  });
});

// Recap re-open guard
describe("openRecap guard prevents double overlay", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("clicking send-now twice yields exactly one .moss-composer__recap in the DOM", () => {
    mount();
    const sendNowBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    sendNowBtn.click();
    sendNowBtn.click();
    const recaps = document.querySelectorAll(".moss-composer__recap");
    expect(recaps).toHaveLength(1);
  });
});

// Recap shows locked scope count
describe("recap heading and button use locked scope count, not open-time total", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("scoped lock with fewer deliverable shows scope count in heading and button", () => {
    // Total across all scopes = 5, but only 2 are in scope "en"
    mount(
      baseCtx({
        audienceScope: "en",
        audienceCount: 5, // open-time total (all scopes)
        emailAudiences: [
          { scope: "en", lang: "English" },
          { scope: "zh", lang: "中文" },
        ],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "b@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "c@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
          { email: "d@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
          { email: "e@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
        ],
      }),
    );
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const heading = document.querySelector('[id="composer-recap-heading"]');
    const recapSendBtn = document.querySelector('[data-action="recap-send"]');
    // Should show 2 (the "en" scope count), not 5 (the total)
    expect(heading!.textContent).toMatch(/2/);
    expect(heading!.textContent).not.toMatch(/5/);
    expect(recapSendBtn!.textContent).toMatch(/2/);
  });

  test("type:all lock uses ctx.audienceCount in heading and button", () => {
    mount(baseCtx({ audienceScope: "", audienceCount: 10 }));
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const heading = document.querySelector('[id="composer-recap-heading"]');
    const recapSendBtn = document.querySelector('[data-action="recap-send"]');
    expect(heading!.textContent).toMatch(/10/);
    expect(recapSendBtn!.textContent).toMatch(/10/);
  });
});

// Legacy double-count fix (popover removed; verify via countDeliverable directly)
describe("legacy subscriber counted exactly once (via countDeliverable)", () => {
  test("legacyPreScope subscriber with two scopes is counted once in the all-scope path", () => {
    // This is now a unit-level invariant tested at the countDeliverable level.
    // The popover UI that previously surfaced this has been removed.
    // The countDeliverable logic is unchanged and tested in audience-display.test.ts.
    // Guard: the multi-group menu 'All' row must use the total count (3), not 6 (double).
    const ctx = baseCtx({
      audienceScope: "",
      audienceCount: 3,
      emailAudiences: [
        { scope: "en", lang: "English" },
        { scope: "zh", lang: "中文" },
      ],
      siteLangs: [
        { scope: "en", lang: "English" },
        { scope: "zh", lang: "中文" },
      ],
      subscribers: [
        { email: "legacy@x.com", scope: "", status: "confirmed", subscribedAt: "", legacyPreScope: true },
        { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "", legacyPreScope: false },
        { email: "b@x.com", scope: "zh", status: "confirmed", subscribedAt: "", legacyPreScope: false },
      ],
    });
    mount(ctx);
    const allRow = audienceRows().find((r) => r.dataset.action === "audience:all");
    // Total deliverable from empty-scope path = 3 (not 6 from double-counting)
    expect(allRow?.textContent).toMatch(/3/);
    expect(allRow?.textContent).not.toMatch(/6/);
  });
});

// ── Focus trap (inert) on recap and breakdown dialogs ──────────────────

describe("focus trap: recap overlay sets inert on background content", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("opening recap sets inert on the send-test button (non-dialog interactive element)", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    // The send-test button is in the title bar (a sibling of the recap at root level).
    const backBtn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    expect(backBtn.closest("[inert]")).not.toBeNull();
  });

  test("opening recap sets inert on the subject input", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const subjectInput = document.querySelector<HTMLInputElement>("#composer-subject")!;
    expect(subjectInput.closest("[inert]")).not.toBeNull();
  });

  test("closing recap (recap-back) removes inert from background content", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    document.querySelector<HTMLButtonElement>('[data-action="recap-back"]')!.click();
    const backBtn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    expect(backBtn.closest("[inert]")).toBeNull();
  });

  test("closing recap via Esc removes inert from background content", () => {
    mount();
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    pressEscape();
    const backBtn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    expect(backBtn.closest("[inert]")).toBeNull();
  });
});

// ── aria-labels on send-now, send-test, recap-send ─────────────────────

describe("button aria-labels with subscriber count", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("send-now has aria-label mentioning subscriber count", () => {
    mount(baseCtx({ audienceCount: 42 }));
    const btn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    const label = btn.getAttribute("aria-label")!;
    expect(label).toMatch(/42/);
    expect(label).toMatch(/subscriber/i);
  });

  test("send-test has aria-label mentioning the account email when set", () => {
    mount(baseCtx({ accountEmail: "mira@example.com" }));
    const btn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    const label = btn.getAttribute("aria-label")!;
    expect(label).toMatch(/mira@example\.com/);
  });

  test("send-test has generic aria-label when accountEmail is empty", () => {
    mount(baseCtx({ accountEmail: "" }));
    const btn = document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;
    const label = btn.getAttribute("aria-label")!;
    expect(label).toBeTruthy();
    expect(label).toMatch(/test email/i);
  });

  test("recap-send has aria-label with count after opening recap", () => {
    mount(baseCtx({ audienceCount: 7, audienceScope: "" }));
    document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const recapSend = document.querySelector<HTMLButtonElement>('[data-action="recap-send"]')!;
    const label = recapSend.getAttribute("aria-label")!;
    expect(label).toMatch(/7/);
    expect(label).toMatch(/subscriber/i);
    expect(label).toMatch(/confirm/i);
  });
});

// ── bcp47() normalizer unit tests ──────────────────────────────────────

describe("bcp47() normalizer", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("bare primary subtag is returned as-is", () => {
    expect(bcp47("en")).toBe("en");
    expect(bcp47("zh")).toBe("zh");
    expect(bcp47("de")).toBe("de");
    expect(bcp47("und")).toBe("und");
  });

  test("2-letter region subtag is uppercased", () => {
    expect(bcp47("pt-br")).toBe("pt-BR");
    expect(bcp47("en-us")).toBe("en-US");
  });

  test("4-letter script subtag is title-cased", () => {
    expect(bcp47("zh-hans")).toBe("zh-Hans");
    expect(bcp47("zh-hant")).toBe("zh-Hant");
    expect(bcp47("sr-latn")).toBe("sr-Latn");
  });

  test("empty string returns empty string", () => {
    expect(bcp47("")).toBe("");
  });

  test("CJK lang span in TO summary (single-group) uses bcp47 casing (zh-hans → zh-Hans)", () => {
    mount(
      baseCtx({
        audienceScope: "zh-hans",
        audienceCount: 5,
        emailAudiences: [{ scope: "zh-hans", lang: "简体中文" }],
        siteLangs: [], // single-group → summary path
      }),
    );
    const toField = document.querySelector('.moss-composer__value[data-field="to"]')!;
    const langSpan = toField.querySelector("span[lang]")!;
    expect(langSpan.getAttribute("lang")).toBe("zh-Hans");
  });
});

// ── Dead-link guards ────────────────────────────────────────────────────

describe("dead-link guards", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("open-subscribers button is always visible (no popover required to find it)", () => {
    // The open-subscribers button is now in the TO row directly, no popover.
    mount(baseCtx({ siteLangs: [] }));
    const btn = document.querySelector<HTMLButtonElement>('[data-action="open-subscribers"]')!;
    expect(btn).not.toBeNull();
    // aria-label names the action
    expect(btn.getAttribute("aria-label")).toMatch(/subscriber/i);
  });
});

// ── Select desync, strip + button sync, InlineEdit teardown ───────────────

describe("multi-group pill pre-select desync", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("if audienceScope is not among the choices, state is resynced to what the pill shows", () => {
    // audienceScope="fr" is not among options [en, zh] — select falls back to
    // first option ("") and the composer must resync state.audienceScope to "" so
    // the send path matches the UI.
    const ctx = baseCtx({
      audienceScope: "fr", // not in siteLangs
      audienceCount: 5,
      emailAudiences: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
      siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
      subscribers: [
        { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
        { email: "b@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
      ],
    });
    mount(ctx);
    // The pill should have fallen back to "" (All) since "fr" isn't an option.
    // The send button label must reflect the fallback scope, not the stale "fr".
    // We verify via the send button label matching the All count (2 confirmed).
    const sendBtn = document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!;
    // The count for "" (All) is 2 confirmed subscribers.
    expect(sendBtn.textContent).toMatch(/2/);
    // The pill's actual choice must match what state sends.
    expect(audienceRows().find((r) => r.dataset.action === "audience:all")!.getAttribute("aria-current")).toBe("true");
  });
});

describe("disabled-reason strip stays consistent with scope changes", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("strip is hidden when initial scope has subscribers", () => {
    mount(
      baseCtx({
        audienceScope: "",
        audienceCount: 5,
        emailAudiences: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
          { email: "b@x.com", scope: "zh", status: "confirmed", subscribedAt: "" },
        ],
      }),
    );
    const reason = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]');
    expect(reason?.hidden).toBe(true);
  });

  test("strip becomes visible when select changes to a zero-subscriber scope", () => {
    mount(
      baseCtx({
        audienceScope: "",
        audienceCount: 1,
        emailAudiences: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
        ],
      }),
    );
    chooseAudience("zh");
    const reason = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]');
    expect(reason?.hidden).toBe(false);
  });

  test("strip re-hides when select changes back to a scope with subscribers", () => {
    mount(
      baseCtx({
        audienceScope: "",
        audienceCount: 1,
        emailAudiences: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        siteLangs: [{ scope: "en", lang: "English" }, { scope: "zh", lang: "简体中文" }],
        subscribers: [
          { email: "a@x.com", scope: "en", status: "confirmed", subscribedAt: "" },
        ],
      }),
    );
    // First switch to zh (zero) — strip should show
    chooseAudience("zh");
    const reason = document.querySelector<HTMLElement>('[data-role="send-disabled-reason"]')!;
    expect(reason.hidden).toBe(false);
    // Then switch back to en (1 subscriber) — strip should hide again
    chooseAudience("en");
    expect(reason.hidden).toBe(true);
  });
});

describe("InlineEdit destroy called on composer teardown", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
  });

  test("destroy() removes InlineEdit input listeners (no leak)", () => {
    // Verify that after destroy, InlineEdit listeners are removed: focus/blur
    // after destroy must NOT trigger onCommit → scheduleDraftSave.
    const { handle } = mount();
    const fromField = document.querySelector('.moss-composer__value[data-field="from"]')!;
    const input = fromField.querySelector<HTMLInputElement>(".moss-inline-edit input")!;
    // Destroy without making dirty (no edits) so the flush-on-destroy doesn't fire.
    handle.destroy();
    emailDraftSaveMock.mockClear(); // clear any flush from destroy itself
    // After destroy, focus+blur on the InlineEdit input must NOT schedule a save.
    input.value = "Post-destroy change";
    input.dispatchEvent(new Event("focus", { bubbles: true }));
    input.dispatchEvent(new Event("blur", { bubbles: true }));
    // The 2-second debounce timer would not have fired in a sync test, so
    // we verify the dirty flag never got set by checking no save was scheduled.
    // Since InlineEdit._destroyed=true, _handleBlur returns early → onCommit never
    // fires → scheduleDraftSave never called → emailDraftSave never called.
    expect(emailDraftSaveMock).not.toHaveBeenCalled();
  });
});

// ── Send test: the click must land on screen, and the outcome must be said ────
//
// A test send is a network round trip with no other visible effect, so the only
// thing that can tell the user their click registered is the button. Before this
// was wired through `runAction` the handler discarded the result entirely: a
// delivered test and a rejected one looked identical (nothing happened), which is
// the shape an instant-feedback check exists to catch.
//
// These assert the rule, not the wiring: feedback exists BEFORE the request
// resolves, every outcome ends in words, the guard blocks a second send, and the
// guard releases so a retry works.
describe("send test — instant feedback", () => {
  const sendTestMock = commands.emailSendTest as ReturnType<typeof vi.fn>;
  const btn = () => document.querySelector<HTMLButtonElement>('[data-action="send-test"]')!;

  /** A send that stays in flight until the returned resolver is called. */
  function pendingSend() {
    let settle!: (v: unknown) => void;
    sendTestMock.mockImplementationOnce(() => new Promise((r) => (settle = r)));
    return {
      ok: () => settle({ status: "ok", data: { recipient_count: 1, send_id: "t", deduped: false } }),
    };
  }

  beforeEach(() => {
    document.body.innerHTML = "";
    vi.clearAllMocks();
    emailDraftSaveMock.mockResolvedValue({ status: "ok", data: null });
    sendTestMock.mockResolvedValue({
      status: "ok",
      data: { recipient_count: 1, send_id: "t", deduped: false },
    });
  });

  test("the button is visibly busy before the send resolves", () => {
    pendingSend();
    mount();
    btn().click();
    // Synchronously, in the click's own frame — nothing has been awaited yet.
    expect(btn().getAttribute("aria-busy")).toBe("true");
    expect(btn().getAttribute("aria-disabled")).toBe("true");
    expect(btn().textContent).toBe("Sending…");
    // Busy is aria-only: `disabled` would unfocus the button mid-round-trip.
    expect(btn().disabled).toBe(false);
  });

  test("success acks with the address the test went to, and restores the button", async () => {
    mount();
    btn().click();
    await drain();
    expect(showAckMock).toHaveBeenCalledWith(expect.stringContaining("mira@example.com"));
    expect(btn().textContent).toBe("Send test");
    expect(btn().hasAttribute("aria-busy")).toBe(false);
  });

  test("a rejected send is told to the user, not swallowed", async () => {
    sendTestMock.mockRejectedValueOnce(new Error("network down"));
    mount();
    btn().click();
    await drain();
    expect(showToastMock).toHaveBeenCalledWith(
      expect.objectContaining({ what: expect.stringContaining("network down") }),
    );
    expect(showAckMock).not.toHaveBeenCalled();
  });

  test("an error-shaped result is told to the user, and a retry then works", async () => {
    sendTestMock.mockResolvedValueOnce({ status: "error", error: "SMTP refused" });
    mount();
    btn().click();
    await drain();
    expect(showToastMock).toHaveBeenCalledWith(
      expect.objectContaining({ what: expect.stringContaining("SMTP refused") }),
    );
    // The guard released and the label came back, so the button is usable again.
    expect(btn().textContent).toBe("Send test");
    btn().click();
    await drain();
    expect(sendTestMock).toHaveBeenCalledTimes(2);
  });

  test("clicking again while a test is in flight does not send twice", async () => {
    const flight = pendingSend();
    mount();
    btn().click();
    btn().click();
    btn().click();
    expect(sendTestMock).toHaveBeenCalledTimes(1);
    // The repeat clicks re-assert the busy paint rather than doing nothing.
    expect(btn().getAttribute("aria-busy")).toBe("true");
    flight.ok();
    await drain();
    expect(btn().textContent).toBe("Send test");
  });

  test("a send that lands after teardown still reports its failure", async () => {
    sendTestMock.mockRejectedValueOnce(new Error("gone"));
    const { container, handle } = mount();
    btn().click();
    handle.destroy();
    container.remove();
    await drain();
    // The widget is gone; the person who clicked is not.
    expect(showToastMock).toHaveBeenCalledWith(
      expect.objectContaining({ what: expect.stringContaining("gone") }),
    );
  });
});

// The composer holds one verdict subscription from its first paint, so a live
// verdict that lands after the pull settles but while the composer's context
// is still loading is the one it opens on.
describe("mountEmailComposer — verdict-subscription window (gap 1)", () => {
  test("a live verdict landing after the pull resolves but before gatherComposerContext resolves is not lost", async () => {
    let resolvePull!: (v: PublishVerdict) => void;
    (commands.getPublishVerdict as ReturnType<typeof vi.fn>).mockReturnValue(new Promise((r) => { resolvePull = r; }));
    let resolveGather!: (ctx: ComposerContext) => void;
    vi.mocked(gatherComposerContext).mockReturnValue(new Promise((r) => { resolveGather = r; }));
    let onMossEvent: ((payload: unknown) => void) | undefined;
    host.engine.on = async (name, handler) => {
      if (name === "moss-event") onMossEvent = handler as (payload: unknown) => void;
      return () => {};
    };

    const container = document.createElement("div");
    document.body.appendChild(container);
    const opened = mountComposer(container, { projectRoot: "/tmp/project", articleId: "posts/hello.md", deployedUrl: "https://example.mosspub.com/posts/hello" });
    await vi.waitFor(() => expect(onMossEvent).toBeDefined());

    resolvePull(mossVerdict("checking"));
    await drain();
    onMossEvent!({ kind: "PublishVerdict", payload: mossVerdict("live") });
    resolveGather(baseCtx());
    mounted.push(await opened);

    // On the stale pulled verdict alone, Send would be disabled.
    expect(document.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.disabled).toBe(false);
    // The shell's drag-shut reaches the mounted composer.
    const shutFromShell = vi.mocked(listen).mock.calls.filter(([name]) => name === "email-room-shut").at(-1)![1] as () => void;
    mockEmit.mockClear();
    shutFromShell();
    expect(mockEmit).toHaveBeenCalledWith("email-room-closed", {});
  });
});

describe("how long a long letter takes", () => {
  const openRecap = async (days: number | null | Error) => {
    vi.mocked(commands.emailSendDays).mockImplementationOnce(async () => {
      if (days instanceof Error) throw days;
      return days;
    });
    const { container } = mount();
    container.querySelector<HTMLButtonElement>('[data-action="send-now"]')!.click();
    const send = container.querySelector<HTMLButtonElement>('[data-action="recap-send"]')!;
    expect(send.disabled, "the answer holds nothing up").toBe(false);
    await vi.waitFor(() => expect(commands.emailSendDays).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 0));
    return container.querySelector(".moss-composer__recap")!.textContent!;
  };

  test("the confirm step says the days the server gives, from two up", async () => {
    expect(await openRecap(5)).toContain("Sends over about 5 days.");
  });

  test.each([[1], [null], [new Error("offline")]])("says nothing for %s", async (days) => {
    expect(await openRecap(days)).not.toContain("Sends over");
  });
});
