/**
 * The run sheet: what each place's send did becomes its row, the email's
 * answer settles the Newsletter row, and after a step that took the panel the
 * sheet comes back only when something is unresolved.
 */

import { describe, it, expect, vi, afterEach } from "vitest";

import { channelOutcome, copiesHeadline, copiesRowsOpen, copyFromSent, plannedCopies, postInFolder } from "../receipt-copies";
import { showPublishReceipt, PublishReceiptModal, registerReceiptEmailHooks, noteEmail, noteCopies, updateRunReceipt, returnRunSheet, type PublishReceipt } from "../publish-receipt";
import * as toastManager from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { openExternal } from "@symbiosis-lab/moss-ui/ui/utils/open-external";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import type { Sent } from "../../../bindings";
import { sendCopies, type CopiesAnswer } from "../../../platform/copies";
import { setLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";

vi.mock("@symbiosis-lab/moss-ui/ui/utils/open-external", () => ({ openExternal: vi.fn(() => Promise.resolve()) }));
vi.mock("../../../platform/copies", () => ({ sendCopies: vi.fn() }));

const POST = "td/tide-notes-4.md";

function sent(channel: string, s: Partial<Sent> & { outcome: Sent["outcome"] }, source_path = POST): Sent {
  return { source_path, channel, ...s } as Sent;
}

function receipt(overrides: Partial<PublishReceipt> = {}): PublishReceipt {
  return {
    target: "moss",
    url: "https://tides.mosspub.com",
    host: "tides.mosspub.com",
    first_publish: false,
    generation_id: "gen-1",
    uploaded: { files_uploaded: 3, files_removed: 0, pages_added: 1, pages_updated: 0, pages_moved: 0, pages_removed: 0 },
    pages: [],
    removed_public_addresses: [],
    hidden_rows: 0,
    live: "live",
    newsletter: null,
    domain: null,
    addresses: [],
    ...overrides,
  };
}

afterEach(() => {
  PublishReceiptModal.getOpen()?.close();
  registerReceiptEmailHooks(null);
  vi.restoreAllMocks();
});

describe("copyFromSent: one place's row from what its send did", () => {
  it("a posted copy is done with its link", () => {
    const c = copyFromSent("bluesky", "Bluesky", [sent("bluesky", { outcome: "sending" }), sent("bluesky", { outcome: "posted", url: "https://bsky.app/p/1" })]);
    expect(c).toMatchObject({ state: "posted", url: "https://bsky.app/p/1" });
  });

  it("navigation's absolute path names the engine's folder-relative one, on every system", () => {
    expect(postInFolder("/Users/a/site", "/Users/a/site/td/tide-notes-4.md")).toBe(POST);
    expect(postInFolder("/Users/a/site/", "/Users/a/site/td/tide-notes-4.md")).toBe(POST);
    expect(postInFolder("C:\\Users\\a\\site", "C:\\Users\\a\\site\\td/tide-notes-4.md")).toBe(POST);
    expect(postInFolder("/Users/a/site", POST)).toBe(POST);
  });

  it("an answer under another spelling of the path, or the one before a rename, is still this post's", () => {
    for (const path of ["td/cafe\u0301.md", "td/old-name.md"]) {
      const c = copyFromSent("bluesky", "Bluesky", [sent("bluesky", { outcome: "posted", url: "https://bsky.app/p/1" }, path)], "held");
      expect(c).toMatchObject({ state: "posted", url: "https://bsky.app/p/1" });
      expect(channelOutcome(c)).toBe("sent");
    }
  });

  it("each refusal cause picks the fix the row offers", () => {
    const cause = (c: string) => copyFromSent("x", "X", [sent("x", { outcome: "refused", cause: c, reason: "401" } as never)]);
    expect(cause("auth")).toMatchObject({ state: "failed", cause: "auth" });
    expect(cause("content")).toMatchObject({ state: "failed", cause: "content" });
    expect(cause("rate")).toMatchObject({ state: "failed", cause: "network" });
    expect(cause("network")).toMatchObject({ state: "failed", cause: "network" });
  });

  it("a held copy reads its kind in plain words with its channel, never the engine's detail", () => {
    const held = (why: string) => copyFromSent("bluesky", "Bluesky", [sent("bluesky", { outcome: "held", why, reason: "Hook failed: hook publish_copy error: TypeError: x; sent again next run with the same key" } as never)]);
    expect(held("failed")).toMatchObject({ state: "held", message: "Bluesky didn’t take this post · it’ll try again on your next publish" });
    expect(held("over_limit").message).toBe("Over this publish’s limit for Bluesky · sent at the next publish");
    expect(held("page_not_answering").message).toBe("Its page doesn’t answer yet · sent at the next publish");
    expect(held("other_account").message).toBe("Posted from another Bluesky account · sign in to that account");
  });

  it("an editor copy closed unpublished reads Not sent, not a refusal", () => {
    const c = copyFromSent("x", "X", [sent("x", { outcome: "held", why: "stopped", reason: "not posted: the page was closed before it was published" } as never)]);
    expect(c).toMatchObject({ state: "held", why: "stopped", message: "Not sent" });
  });

  it("a refusal with no cause, or a rate limit, reads in plain words, never the plugin's detail", () => {
    const refused = (cause: string) => copyFromSent("x", "X", [sent("x", { outcome: "refused", cause, reason: "Hook failed: hook update_copy error: TypeError: y" } as never)]).message;
    expect(refused("unknown")).toBe("X didn’t take this post · try again, or skip it");
    expect(refused("rate")).toBe("X says too many posts for now · try again later");
    expect(refused("content")).toBe("Hook failed: hook update_copy error: TypeError: y");
  });

  it("a network that could not be reached reads in plain words, not the transport's error", () => {
    const c = copyFromSent("bluesky", "Bluesky", [sent("bluesky", { outcome: "refused", cause: "network", reason: "could not reach bsky.social: request failed: connection refused" } as never)]);
    expect(c.message).toBe("Couldn’t reach Bluesky · try again when you’re online");
  });

  it("an unknown answer is uncertain, never failed", () => {
    expect(copyFromSent("mastodon", "Mastodon", [sent("mastodon", { outcome: "unconfirmed", reason: "stopped" })]).state).toBe("uncertain");
  });

  it("a draft left in the network's editor is draft-saved with its address; text to paste is a hand-off", () => {
    const draft = copyFromSent("matters", "Matters", [sent("matters", { outcome: "handed_off", text: "", open_url: "https://matters.icu/d/1" })]);
    expect(draft).toMatchObject({ state: "draft-saved", url: "https://matters.icu/d/1" });
    const paste = copyFromSent("substack", "Substack", [sent("substack", { outcome: "handed_off", text: "Autumn", open_url: null })]);
    expect(paste.state).toBe("handoff");
  });

  it("a draft the author scheduled there is done, and can still be opened or said to be out", () => {
    const row = copyFromSent("matters", "Matters", [sent("matters", { outcome: "handed_off", text: "", open_url: "https://matters.icu/d/1", scheduled: true })]);
    expect(row).toEqual({ channel: "matters", name: "Matters", state: "scheduled", url: "https://matters.icu/d/1" });
    expect(copiesRowsOpen({ kind: "new", copies: [row] })).toBe(false);
    expect(copiesHeadline({ kind: "new", copies: [row] })).toBe("Scheduled in Matters");
    expect(copiesHeadline({ kind: "new", copies: [{ channel: "bluesky", name: "Bluesky", state: "posted" }, row] })).toMatch(/ · Scheduled in Matters$/);
  });

  it("a send that failed outright leaves every row uncertain, so it is looked up before anything posts again", () => {
    expect(copyFromSent("bluesky", "Bluesky", null)).toMatchObject({ state: "uncertain" });
  });

  it("a network that cannot edit keeps the first version, with its link", () => {
    const url = "https://bsky.app/profile/a/post/1";
    expect(copyFromSent("bluesky", "Bluesky", [sent("bluesky", { outcome: "already_posted", url })])).toMatchObject({ state: "kept", url });
  });
});

describe("plannedCopies: the rows before anything is sent", () => {
  it("wait for the email when one is armed, else for the site", () => {
    expect(plannedCopies([["bluesky", "Bluesky"]], true).copies[0].state).toBe("after-email");
    expect(plannedCopies([["bluesky", "Bluesky"]], false).copies[0].state).toBe("waiting");
  });
});

describe("the run sheet follows the run", () => {
  function openSheetWithEmail(): void {
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 300 }), copies: plannedCopies([["bluesky", "Bluesky"]], true) }),
      onSendEmail: () => {},
      onSkipEmail: () => {},
      awaitArmed: () => Promise.resolve(),
    });
    showPublishReceipt(receipt());
  }

  it("the email's answer settles the Newsletter row in the open sheet", () => {
    openSheetWithEmail();
    noteEmail({ kind: "sent", recipients: 300 });
    const row = document.querySelector<HTMLElement>('[data-row="newsletter"]')!;
    expect(row.textContent).toContain("300");
    expect(row.querySelector("svg.mark")?.getAttribute("data-state")).toBe("done");
  });

  it("one subscriber is one subscriber, while the email waits and once it is sent", () => {
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 1 }), copies: null }),
      onSendEmail: () => {},
      onSkipEmail: () => {},
      awaitArmed: () => Promise.resolve(),
    });
    showPublishReceipt(receipt());
    const row = () => document.querySelector<HTMLElement>('[data-row="newsletter"] .receipt-detail')!.textContent;
    expect(row()).toBe("Ready to send to 1 subscriber");
    noteEmail({ kind: "sent", recipients: 1 });
    expect(row()).toBe("Sent to 1 subscriber");
  });

  it("a network's row ticks in the open sheet as its copy goes", () => {
    openSheetWithEmail();
    noteCopies(plannedCopies([["bluesky", "Bluesky"]], true, "sending"));
    expect(document.querySelector('[data-row="copy-bluesky"] svg.mark')?.getAttribute("data-state")).toBe("pending");
    noteCopies({ kind: "new", copies: [{ channel: "bluesky", name: "Bluesky", state: "posted", url: "https://bsky.app/p/1" }] });
    expect(document.querySelector('[data-row="copy-bluesky"] svg.mark')?.getAttribute("data-state")).toBe("done");
  });

  it("after the composer, a failed network brings the sheet back with its fix", () => {
    openSheetWithEmail();
    PublishReceiptModal.getOpen()!.close();
    noteEmail({ kind: "sent", recipients: 300 });
    noteCopies({ kind: "new", copies: [{ channel: "bluesky", name: "Bluesky", state: "failed", cause: "auth" }] });
    const toast = vi.spyOn(toastManager, "showToast");
    returnRunSheet(false);
    expect(PublishReceiptModal.getOpen()).not.toBeNull();
    expect(document.querySelector('[data-row="copy-bluesky"] [data-action="reconnect"]')).not.toBeNull();
    // The email is answered: the sheet does not ask again.
    expect(document.querySelector('[data-action="send-email"]')).toBeNull();
    expect(toast).not.toHaveBeenCalled();
  });

  it("when the last network's turn is over the sheet shows what was sent, though every copy went well or was left unconfirmed", () => {
    for (const state of ["posted", "not-confirmed"] as const) {
      openSheetWithEmail();
      PublishReceiptModal.getOpen()!.close();
      noteCopies({ kind: "new", copies: [{ channel: "xcom", name: "X", state }] });
      returnRunSheet(false, true);
      expect(PublishReceiptModal.getOpen(), state).not.toBeNull();
      PublishReceiptModal.getOpen()!.close();
    }
  });

  it("a send refused because the article is not on the site brings the sheet back with what to do", () => {
    openSheetWithEmail();
    PublishReceiptModal.getOpen()!.close();
    noteCopies({ kind: "new", copies: [copyFromSent("linkedin", "LinkedIn", { unsent: "not_published" })] });
    returnRunSheet(false, true);
    const row = document.querySelector<HTMLElement>('[data-row="copy-linkedin"]');
    expect(row?.textContent).toContain("Publish the site to send this");
    expect(row?.querySelector("svg.mark")?.getAttribute("data-state")).toBe("attention");
    expect(copiesHeadline({ kind: "new", copies: [copyFromSent("linkedin", "LinkedIn", { unsent: "not_published" })] })).toBe("0 of 1 sent · LinkedIn needs you");
  });

  it("a copy waiting on the author is neither counted unsent nor a reason to open the sheet", () => {
    openSheetWithEmail();
    PublishReceiptModal.getOpen()!.close();
    noteCopies({ kind: "new", copies: [{ channel: "linkedin", name: "LinkedIn", state: "draft-saved" }] });
    returnRunSheet(false);
    expect(PublishReceiptModal.getOpen()).toBeNull();
    expect(copiesHeadline({ kind: "new", copies: [{ channel: "linkedin", name: "LinkedIn", state: "draft-saved" }] })).not.toMatch(/of 1 sent|needs you/);
  });

  it("after the composer, a run where every step held ends with a toast that can open the sheet", () => {
    openSheetWithEmail();
    PublishReceiptModal.getOpen()!.close();
    noteEmail({ kind: "sent", recipients: 300 });
    noteCopies({ kind: "new", copies: [{ channel: "bluesky", name: "Bluesky", state: "posted", url: "https://bsky.app/p/1" }] });
    const toast = vi.spyOn(toastManager, "showToast").mockImplementation(() => ({}) as never);
    returnRunSheet(false);
    expect(toast).not.toHaveBeenCalled();
    returnRunSheet(true);
    expect(PublishReceiptModal.getOpen()).toBeNull();
    expect(toast).toHaveBeenCalledTimes(1);
    const [, opts] = toast.mock.calls[0] as [unknown, { actions?: Array<{ label: string; onClick(): void }> }];
    opts.actions![0].onClick();
    expect(PublishReceiptModal.getOpen()).not.toBeNull();
  });

  it("a channel-only run with a refused copy names the refusal, never every step done", () => {
    showPublishReceipt(receipt(), undefined, { newsletter: null, copies: null });
    const toast = vi.spyOn(toastManager, "showToast").mockImplementation(() => ({}) as never);
    noteCopies({ kind: "new", copies: [
      { channel: "bluesky", name: "Bluesky", state: "posted", url: "https://bsky.app/p/1" },
      { channel: "linkedin", name: "LinkedIn", state: "failed", cause: "network", message: "LinkedIn turned this post away" },
    ] });
    returnRunSheet(true);
    expect(PublishReceiptModal.getOpen()).toBeNull();
    expect(toast).toHaveBeenCalledTimes(1);
    const [said, opts] = toast.mock.calls[0] as unknown as [{ what: string }, { actions?: Array<{ label: string; onClick(): void }> }];
    expect(said.what).toBe("LinkedIn turned this post away");
    opts.actions![0].onClick();
    expect(PublishReceiptModal.getOpen()).not.toBeNull();
  });

  it("an open sheet is left as it is", () => {
    openSheetWithEmail();
    noteCopies({ kind: "new", copies: [{ channel: "bluesky", name: "Bluesky", state: "posted" }] });
    const toast = vi.spyOn(toastManager, "showToast");
    returnRunSheet(true);
    expect(toast).not.toHaveBeenCalled();
  });

  it("a failed email brings the sheet back too", () => {
    openSheetWithEmail();
    PublishReceiptModal.getOpen()!.close();
    noteEmail({ kind: "failed", message: "Sign in to send" });
    returnRunSheet(false);
    expect(document.querySelector('[data-row="newsletter"]')?.textContent).toContain("Sign in to send");
  });
});

describe("pictures from other sites that no longer load", () => {
  const gone = (source_path: string, line: number, reference: string) => ({
    source_path, source_revision: `rev-${source_path}`, reference, source_span: { start_byte: line * 10, end_byte: line * 10 + 5, line }, status: 404,
  });
  const pictures = { gone: [gone("posts/cat.md", 5, "https://cdn.example/cat.jpg"), gone("posts/dog.md", 9, "https://cdn.example/dog.jpg")], buildGeneration: 7 };
  const rows = () => [...document.querySelectorAll<HTMLElement>('[data-row^="picture:"]')];

  it("a quiet publish's sheet comes back at the run's end with a row per picture", () => {
    vi.spyOn(toastManager, "showToast").mockImplementation(() => ({}) as never);
    showPublishReceipt(receipt(), undefined, { newsletter: null, copies: null });
    expect(PublishReceiptModal.getOpen()).toBeNull();

    updateRunReceipt({ pictures });
    returnRunSheet(false);

    expect(PublishReceiptModal.getOpen()).not.toBeNull();
    expect(document.querySelector('[data-row="pictures"]')?.textContent).toContain("Pictures from other sites that no longer load");
    expect(document.querySelector('[data-row="pictures"] svg.mark')?.getAttribute("data-state")).toBe("attention");
    expect(rows().map((r) => r.textContent)).toEqual([
      "https://cdn.example/cat.jpgposts/cat.mdLine 5Open at line 5",
      "https://cdn.example/dog.jpgposts/dog.mdLine 9Open at line 9",
    ]);
  });

  it("Open takes the editor to the picture's line in the build it came from, and makes way for it", () => {
    showPublishReceipt(receipt(), undefined, { newsletter: null, copies: null, pictures });
    const emit = vi.spyOn(eventBus, "emit");

    rows()[1].querySelector<HTMLButtonElement>('[data-action="open-at-line"]')!.click();

    expect(emit).toHaveBeenCalledWith(Events.OPEN_FILE_IN_EDITOR, {
      path: "posts/dog.md", buildGeneration: 7, sourceRevision: "rev-posts/dog.md", sourceSpan: { start_byte: 90, end_byte: 95, line: 9 },
    });
    expect(PublishReceiptModal.getOpen()).toBeNull();
  });

  it("another publish's pictures leave this sheet as it is", () => {
    showPublishReceipt(receipt({ first_publish: true }), undefined, { newsletter: null, copies: null });
    updateRunReceipt({ pictures }, "gen-2");
    expect(rows()).toHaveLength(0);
    updateRunReceipt({ pictures }, "gen-1");
    expect(rows()).toHaveLength(2);
  });

  it("a picture repainted from a newer build opens that build's revision", () => {
    showPublishReceipt(receipt(), undefined, { newsletter: null, copies: null, pictures });
    const newer = { gone: [{ ...pictures.gone[0], source_revision: "rev-2" }], buildGeneration: 8 };
    updateRunReceipt({ pictures: newer });
    const emit = vi.spyOn(eventBus, "emit");
    rows()[0].querySelector<HTMLButtonElement>('[data-action="open-at-line"]')!.click();
    expect(emit).toHaveBeenCalledWith(Events.OPEN_FILE_IN_EDITOR, expect.objectContaining({ buildGeneration: 8, sourceRevision: "rev-2" }));
  });

  it("an open sheet gains the section when the hosts answer", () => {
    showPublishReceipt(receipt({ first_publish: true }), undefined, { newsletter: null, copies: null });
    expect(rows()).toHaveLength(0);
    updateRunReceipt({ pictures });
    expect(rows()).toHaveLength(2);
  });
});

describe("the run sheet in the reader's language", () => {
  afterEach(() => setLocale("en"));

  it("every row, summary, state and fix reads from the string table", () => {
    setLocale("zh-hans");
    showPublishReceipt(receipt({
      copies: {
        kind: "new",
        copies: [
          { channel: "bluesky", name: "Bluesky", state: "failed", cause: "auth" },
          { channel: "mastodon", name: "Mastodon", state: "uncertain" },
          { channel: "matters", name: "Matters", state: "posted" },
          { channel: "substack", name: "Substack", state: "posted" },
        ],
      },
    }));
    const label = (row: string) => document.querySelector(`[data-row="${row}"] .receipt-label`)?.textContent;
    expect(label("live")).toBe("网站");
    expect(label("copies")).toBe("副本");
    expect(document.querySelector(".receipt-copies-summary")?.textContent).toBe("已发送 2/4 · 2 个地方需要你处理");
    expect(document.querySelector('[data-row="copies"] button[aria-expanded]')?.textContent).toBe("收起");
    expect(document.querySelector('[data-row="copy-bluesky"] [data-action="reconnect"]')?.textContent).toBe("重新连接");
    expect(document.querySelector('[data-row="copy-mastodon"] .receipt-detail-line1')?.textContent).toBe("可能已经在 Mastodon 上 · 再发之前先去那里看看");
  });
});

describe("a Copies row's fix", () => {
  function openSheet(copies: ReturnType<typeof plannedCopies>["copies"], opts: { emailAsks?: boolean } = {}): void {
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: (opts.emailAsks ? { armed: true, subscribers: 300 } : null), copies: ({ kind: "new", post: POST, copies }) }),
      onSendEmail: () => {},
      onSkipEmail: () => {},
      awaitArmed: () => Promise.resolve(),
      folderPath: () => "/site",
    });
    showPublishReceipt(receipt());
  }
  const click = (row: string, action: string) =>
    document.querySelector<HTMLButtonElement>(`[data-row="${row}"] [data-action="${action}"]`)!.click();
  const offered = (row: string) => [...document.querySelectorAll<HTMLElement>(`[data-row="${row}"] [data-action]`)].map((b) => b.dataset.action);
  const rowText = (row: string) => document.querySelector(`[data-row="${row}"]`)!.textContent;
  /** The re-send streams `told`, then answers `answer`. */
  const answers = (told: Sent[], answer: CopiesAnswer) =>
    vi.mocked(sendCopies).mockImplementation(async (_f, _u, _c, _r, onCopy) => {
      for (const t of told) onCopy(t);
      return answer;
    });

  it("Edit post opens this post in the editor and makes way for it", () => {
    openSheet([{ channel: "mastodon", name: "Mastodon", state: "failed", cause: "content" }]);
    const emit = vi.spyOn(eventBus, "emit");
    click("copy-mastodon", "edit-post");
    expect(emit).toHaveBeenCalledWith(Events.OPEN_FILE_IN_EDITOR, { path: POST });
    expect(PublishReceiptModal.getOpen()).toBeNull();
  });

  it("Reconnect opens the channel's own settings, where its sign-in is", () => {
    openSheet([{ channel: "bluesky", name: "Bluesky", state: "failed", cause: "auth" }]);
    const emit = vi.spyOn(eventBus, "emit");
    click("copy-bluesky", "reconnect");
    expect(emit).toHaveBeenCalledWith(Events.OPEN_SETTINGS_MODAL, { section: "bluesky" });
    expect(PublishReceiptModal.getOpen()).toBeNull();
  });

  it("while the email still asks, a fix leaves the sheet and its question up", () => {
    const skip = vi.fn();
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 300 }), copies: ({ kind: "new", post: POST, copies: [{ channel: "bluesky", name: "Bluesky", state: "failed", cause: "auth" }] }) }),
      onSendEmail: () => {},
      onSkipEmail: skip,
      awaitArmed: () => Promise.resolve(),
    });
    showPublishReceipt(receipt());
    click("copy-bluesky", "reconnect");
    expect(PublishReceiptModal.getOpen()).not.toBeNull();
    expect(skip).not.toHaveBeenCalled();
  });

  it("a saved draft that holds everything asks nothing", () => {
    openSheet([{ channel: "linkedin", name: "LinkedIn", state: "draft-saved", url: "https://www.linkedin.com/article/edit/1" }]);
    expect(offered("copy-linkedin")).toEqual([]);
  });

  it("Open draft opens a draft that is missing something", () => {
    openSheet([{ channel: "matters", name: "Matters", state: "draft-saved", url: "https://matters.town/me/drafts/1", missing: ["a.png"] }]);
    click("copy-matters", "open-draft");
    expect(openExternal).toHaveBeenCalledWith("https://matters.town/me/drafts/1");
  });

  it("a draft with no address offers no Open draft, and every row can be skipped or adopted", () => {
    openSheet([
      { channel: "matters", name: "Matters", state: "draft-saved", missing: ["a.png"] },
      { channel: "bluesky", name: "Bluesky", state: "failed", cause: "network" },
      { channel: "mastodon", name: "Mastodon", state: "uncertain" },
      { channel: "substack", name: "Substack", state: "handoff", text: "Hello" },
      { channel: "linkedin", name: "LinkedIn", state: "scheduled", url: "https://www.linkedin.com/article/edit/1" },
    ]);
    expect(offered("copy-linkedin")).toEqual(["open-draft", "adopt"]);
    expect(offered("copy-matters")).toEqual(["skip"]);
    expect(offered("copy-bluesky")).toEqual(["retry", "skip"]);
    expect(offered("copy-mastodon")).toEqual(["check", "post-anyway", "adopt"]);
    expect(offered("copy-substack")).toEqual(["copy-text", "adopt"]);
  });

  it("a hand-off with nothing to paste by hand offers no Copy text", () => {
    openSheet([{ channel: "substack", name: "Substack", state: "handoff", url: "https://newsletter.substack.com/publish/post", text: "" }]);
    expect(offered("copy-substack")).toEqual(["adopt"]);
  });

  it("Try again re-sends this post on that channel alone, and the row ticks to its answer", async () => {
    openSheet([{ channel: "bluesky", name: "Bluesky", state: "failed", cause: "network" }]);
    answers([sent("bluesky", { outcome: "sending" })], [sent("bluesky", { outcome: "posted", url: "https://bsky.app/p/1" })]);
    click("copy-bluesky", "retry");
    expect(sendCopies).toHaveBeenCalledWith("/site", "https://tides.mosspub.com", true, { only_source: POST, only_channel: "bluesky", retry: ["bluesky"] }, expect.any(Function));
    await vi.waitFor(() => { expect(rowText("copy-bluesky")).toContain("bsky.app"); });
  });

  it("each streamed copy repaints its row before the send answers", () => {
    openSheet([{ channel: "bluesky", name: "Bluesky", state: "failed", cause: "network" }]);
    vi.mocked(sendCopies).mockImplementation((_f, _u, _c, _r, onCopy) => {
      onCopy(sent("bluesky", { outcome: "sending" }));
      return new Promise(() => {});
    });
    click("copy-bluesky", "retry");
    expect(rowText("copy-bluesky")).toContain("Sending");
  });

  it("Check looks the copy up without forcing it; Post anyway forces it", async () => {
    openSheet([{ channel: "mastodon", name: "Mastodon", state: "uncertain" }]);
    answers([], []);
    click("copy-mastodon", "check");
    expect(vi.mocked(sendCopies).mock.calls.at(-1)?.[3]).toEqual({ only_source: POST, only_channel: "mastodon", retry: [] });
    expect(offered("copy-mastodon"), "nothing to press while it is sending").toEqual([]);
    await vi.waitFor(() => expect(offered("copy-mastodon")).toContain("post-anyway"));
    click("copy-mastodon", "post-anyway");
    expect(vi.mocked(sendCopies).mock.calls.at(-1)?.[3]).toEqual({ only_source: POST, only_channel: "mastodon", retry: ["mastodon"] });
  });

  it("a re-send that answers nothing for its channel leaves the row as it was", async () => {
    openSheet([{ channel: "bluesky", name: "Bluesky", state: "failed", cause: "network" }]);
    answers([], [sent("mastodon", { outcome: "posted", url: "https://mastodon.social/@a/1" })]);
    click("copy-bluesky", "retry");
    await vi.mocked(sendCopies).mock.results[0].value;
    await Promise.resolve();
    expect(offered("copy-bluesky")).toEqual(["retry", "skip"]);
    expect(rowText("copy-bluesky")).not.toContain("Skipped");
  });

  it("Copy text puts the hand-off's text on the clipboard", () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    openSheet([{ channel: "substack", name: "Substack", state: "handoff", text: "Hello, readers" }]);
    click("copy-substack", "copy-text");
    expect(writeText).toHaveBeenCalledWith("Hello, readers");
  });
});

describe("the open sheet is patched, not rebuilt", () => {
  it("a tick on one row leaves focus on another row's fix", () => {
    const failed = { channel: "bluesky", name: "Bluesky", state: "failed", cause: "auth" } as const;
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: null, copies: ({ kind: "new", post: POST, copies: [failed, { channel: "mastodon", name: "Mastodon", state: "sending" }] }) }),
      onSendEmail: () => {},
      onSkipEmail: () => {},
      awaitArmed: () => Promise.resolve(),
    });
    showPublishReceipt(receipt());
    const fix = document.querySelector<HTMLButtonElement>('[data-row="copy-bluesky"] [data-action="reconnect"]')!;
    const mark = document.querySelector('[data-row="copy-mastodon"] svg.mark')!;
    fix.focus();
    noteCopies({ kind: "new", post: POST, copies: [failed, { channel: "mastodon", name: "Mastodon", state: "posted", url: "https://mastodon.social/@a/1" }] });
    expect(document.activeElement).toBe(fix);
    expect(document.querySelector('[data-row="copy-mastodon"] svg.mark')).toBe(mark);
    expect(mark.getAttribute("data-state")).toBe("done");
    expect(document.querySelector('[data-row="copy-mastodon"]')!.textContent).toContain("mastodon.social");
  });

  it("a Copies list the author opened stays open as its places tick", () => {
    const four = (state: "waiting" | "sending") =>
      ["bluesky", "mastodon", "threads", "x"].map((channel) => ({ channel, name: channel, state }));
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: null, copies: ({ kind: "new", post: POST, copies: four("waiting") }) }),
      onSendEmail: () => {},
      onSkipEmail: () => {},
      awaitArmed: () => Promise.resolve(),
    });
    showPublishReceipt({ ...receipt(), first_publish: true });
    const toggle = document.querySelector<HTMLButtonElement>('[data-row="copies"] [aria-expanded]')!;
    toggle.click();
    expect(document.querySelector<HTMLElement>("ul.receipt-copies")!.hidden).toBe(false);
    noteCopies({ kind: "new", post: POST, copies: four("sending") });
    expect(document.querySelector<HTMLElement>("ul.receipt-copies")!.hidden).toBe(false);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
  });
});
