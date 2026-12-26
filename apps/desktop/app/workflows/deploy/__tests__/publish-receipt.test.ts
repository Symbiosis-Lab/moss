/**
 * PublishReceipt tests — the modal/toast predicate, and that `showPublishReceipt`
 * actually dispatches to the surface `receiptSize` names.
 *
 * The receipt-size policy table is the source of truth for `receiptSize`; each row
 * below is one of its bullets, isolated from the others by starting from a
 * quiet baseline and flipping exactly one field.
 */

import { describe, it, expect, vi, afterEach } from "vitest";

import {
  receiptSize,
  channelOnlyReceipt,
  receiptPrimaryIsViewPage,
  showPublishReceipt,
  uploadedDetail,
  PublishReceiptModal,
  registerReceiptEmailHooks,
  applyPublishVerdictToReceipt,
  openRunSheet,
  forgetRun,
  noteCopies,
  noteEmail,
  updateRunReceipt,
  type PublishReceipt,
  type PublishReceiptPage,
} from "../publish-receipt";
import * as composerPanel from "../../../editor/email-composer-panel-view";
import * as receiptCopies from "../receipt-copies";
import * as deployAddresses from "../deploy-addresses";
import * as toastManager from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import * as log from "@symbiosis-lab/moss-ui/ui/log";
import onePublish from "./one-publish.json";

const twoAddressKinds: PublishReceipt["addresses"] = [
  { kind: "cid", label: "CID", value: "bafy..." },
  { kind: "gateway", label: "Gateway", url: "https://ipfs.io/x" },
];
const oneAddressKind: PublishReceipt["addresses"] = [
  { kind: "cid", label: "CID", value: "bafy..." },
];

function makeReceipt(overrides: Partial<PublishReceipt> = {}): PublishReceipt {
  return {
    target: "moss",
    url: "https://example.mosspub.com",
    host: "example.mosspub.com",
    first_publish: false,
    generation_id: "gen-1",
    uploaded: {
      files_uploaded: 3,
      files_removed: 0,
      pages_added: 0,
      pages_updated: 0,
      pages_moved: 0,
      pages_removed: 0,
    },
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

describe("receiptSize", () => {
  it("is a toast when nothing about a routine publish is worth reading", () => {
    expect(receiptSize(makeReceipt())).toBe("toast");
  });

  it("is always a modal on a first publish, regardless of the rest", () => {
    expect(receiptSize(makeReceipt({ first_publish: true }))).toBe("modal");
  });

  it("is a modal when a page was added, moved or removed", () => {
    const withPage = makeReceipt({
      pages: [{ kind: "added", title: "New post", path: "new-post/" }],
    });
    expect(receiptSize(withPage)).toBe("modal");
  });

  it("is a modal when the newsletter is armed", () => {
    const armed = makeReceipt({ newsletter: { armed: true, subscribers: 128 } });
    expect(receiptSize(armed)).toBe("modal");
  });

  it("is a toast when the newsletter exists but isn't armed", () => {
    const unarmed = makeReceipt({ newsletter: { armed: false, subscribers: 128 } });
    expect(receiptSize(unarmed)).toBe("toast");
  });

  it("is a modal when a custom domain is attached but not yet confirmed", () => {
    const pending = makeReceipt({ domain: { host: "example.com", confirmed: false } });
    expect(receiptSize(pending)).toBe("modal");
  });

  it("is a toast once the domain is confirmed", () => {
    const confirmed = makeReceipt({ domain: { host: "example.com", confirmed: true } });
    expect(receiptSize(confirmed)).toBe("toast");
  });

  it("is a modal whenever the Live check did not settle to live", () => {
    for (const live of ["checking", "unreachable_here", "offline", "incomplete", "unverifiable"] as const) {
      expect(receiptSize(makeReceipt({ live }))).toBe("modal");
    }
  });

  it("is a modal when the target returned more than one address kind beyond domain", () => {
    const twoKinds = makeReceipt({
      addresses: [
        { kind: "cid", label: "CID", value: "bafy..." },
        { kind: "gateway", label: "Gateway", url: "https://ipfs.io/x" },
      ],
    });
    expect(receiptSize(twoKinds)).toBe("modal");
  });

  it("stays a toast for a single non-domain address kind", () => {
    const oneKind = makeReceipt({
      addresses: [{ kind: "cid", label: "CID", value: "bafy..." }],
    });
    expect(receiptSize(oneKind)).toBe("toast");
  });
});

describe("uploadedDetail", () => {
  it("never reads a bare zero when nothing was uploaded or removed", () => {
    const detail = uploadedDetail({
      files_uploaded: 0,
      files_removed: 0,
      pages_added: 0,
      pages_updated: 0,
      pages_moved: 0,
      pages_removed: 0,
    });
    expect(detail).not.toContain("0 files uploaded");
    expect(detail).toBe("Nothing changed");
    // The zero branch's own `files_uploaded` is provably 0 (it's the
    // branch's guard condition), so no rendered count may appear here —
    // templating that value reproduces the bare-zero bug
    // with nicer copy.
    expect(detail).not.toMatch(/\b0\b/);
  });

  it("still reports a real removal even when nothing was uploaded", () => {
    const detail = uploadedDetail({
      files_uploaded: 0,
      files_removed: 3,
      pages_added: 0,
      pages_updated: 0,
      pages_moved: 0,
      pages_removed: 0,
    });
    expect(detail).toContain("3 removed");
  });

  it("reports a plain upload count when files were uploaded", () => {
    const detail = uploadedDetail({
      files_uploaded: 5,
      files_removed: 0,
      pages_added: 0,
      pages_updated: 0,
      pages_moved: 0,
      pages_removed: 0,
    });
    expect(detail).toBe("5 files uploaded");
  });

  it("says one file in the singular", () => {
    const one = { files_uploaded: 1, files_removed: 0, pages_added: 0, pages_updated: 1, pages_moved: 0, pages_removed: 0 };
    expect(uploadedDetail(one)).toBe("1 file uploaded");
  });
});

describe("showPublishReceipt", () => {
  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("opens the modal for a first publish", () => {
    showPublishReceipt(makeReceipt({ first_publish: true }));
    expect(document.querySelector(".moss-modal--receipt")).not.toBeNull();
  });

  it("shows a toast, not a modal, for a quiet routine publish", () => {
    const toastSpy = vi.spyOn(toastManager, "showToast").mockImplementation(() => {});
    showPublishReceipt(makeReceipt());
    expect(document.querySelector(".moss-modal--receipt")).toBeNull();
    expect(toastSpy).toHaveBeenCalledTimes(1);
  });

  it("the modal's address line opens the receipt's own url", () => {
    const openUrl = vi.fn();
    const receipt = makeReceipt({ first_publish: true, url: "https://a.mosspub.com", host: "a.mosspub.com" });
    new PublishReceiptModal(receipt, { openUrl }).open();
    document.querySelector<HTMLElement>(".receipt-host")?.click();
    expect(openUrl).toHaveBeenCalledWith("https://a.mosspub.com");
  });
});

// app-feedback.ts's PublishReceipt listener and first-publish-modal.ts
// both call `showPublishReceipt` with a receipt whose `newsletter` field Rust
// never populates (armed state is frontend-only). Neither can import the deploy
// handler (interim-no-circular), so the handler registers itself here instead;
// these tests exercise the registry the same way the handler's constructor does,
// without importing deploy-handler.ts.
describe("showPublishReceipt + registerReceiptEmailHooks", () => {
  afterEach(() => {
    document.querySelector<HTMLElement>(
      '[data-action="send-email"], [data-action="skip-email"], [data-action="done"], [data-action="later"]',
    )?.click();
    document.body.innerHTML = "";
    registerReceiptEmailHooks(null);
    vi.restoreAllMocks();
  });

  it("patches a registered hook's armed newsletter onto a routine receipt and renders the Newsletter row", () => {
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 5 }), copies: null }),
      awaitArmed: () => Promise.resolve(),
      onSendEmail: vi.fn(),
      onSkipEmail: vi.fn(),
    });
    // A routine receipt with no pages/domain/live issues would otherwise be a
    // quiet toast — the registered hook's armed state is what
    // forces it to the modal, proving the patch actually ran.
    showPublishReceipt(makeReceipt());
    expect(document.querySelector(".moss-modal--receipt")).not.toBeNull();
    const rows = Array.from(document.querySelectorAll(".receipt-row"));
    const newsletterRow = rows.find((row) => row.textContent?.includes("Newsletter"));
    expect(newsletterRow).toBeDefined();
    expect(newsletterRow?.textContent).toContain("Ready to send to 5 subscribers");
    expect(document.querySelector('[data-action="send-email"]')).not.toBeNull();
    expect(document.querySelector('[data-action="skip-email"]')).not.toBeNull();
  });

  it("a receipt whose run is still settling renders once it has, with that run's newsletter", async () => {
    let settle!: (run: unknown) => void;
    registerReceiptEmailHooks({
      runFor: () => new Promise((r) => { settle = r; }) as any,
      awaitArmed: () => Promise.resolve(),
      onSendEmail: vi.fn(),
      onSkipEmail: vi.fn(),
    });
    showPublishReceipt(makeReceipt());
    expect(document.querySelector(".moss-modal--receipt")).toBeNull();
    settle({ newsletter: { armed: true, subscribers: 5 }, copies: null });
    await vi.waitFor(() => { expect(document.querySelector(".moss-modal--receipt")).not.toBeNull(); });
    expect(document.body.textContent).toContain("Ready to send to 5 subscribers");
  });

  it("Send email closes the receipt and calls the registered onSendEmail exactly once", () => {
    const onSendEmail = vi.fn();
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 5 }), copies: null }),
      awaitArmed: () => Promise.resolve(),
      onSendEmail,
      onSkipEmail: vi.fn(),
    });
    showPublishReceipt(makeReceipt());
    document.querySelector<HTMLElement>('[data-action="send-email"]')?.click();
    expect(onSendEmail).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".moss-modal--receipt")).toBeNull();
  });

  it("a first-publish receipt (first-publish-modal.ts's own shape) gets the same registered hooks; Skip email calls onSkipEmail", () => {
    const onSkipEmail = vi.fn();
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 5 }), copies: null }),
      awaitArmed: () => Promise.resolve(),
      onSendEmail: vi.fn(),
      onSkipEmail,
    });
    // first-publish-modal.ts's buildFirstPublishReceipt always sets
    // `newsletter: null` — the registry, not the caller, is what arms it.
    showPublishReceipt(makeReceipt({ first_publish: true, newsletter: null }));
    expect(document.querySelector('[data-action="send-email"]')).not.toBeNull();
    document.querySelector<HTMLElement>('[data-action="skip-email"]')?.click();
    expect(onSkipEmail).toHaveBeenCalledTimes(1);
  });

  it("Skip email settles the Newsletter row in place and the sheet stays, focus on its new footer", () => {
    const onSkipEmail = vi.fn(() => noteEmail({ kind: "skipped" }));
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 5 }), copies: null }),
      awaitArmed: () => Promise.resolve(),
      onSendEmail: vi.fn(),
      onSkipEmail,
    });
    showPublishReceipt(makeReceipt());
    const skip = document.querySelector<HTMLButtonElement>('[data-action="skip-email"]')!;
    skip.focus();
    skip.click();
    expect(onSkipEmail).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".moss-modal--receipt")).not.toBeNull();
    const row = Array.from(document.querySelectorAll(".receipt-row")).find((r) => r.textContent?.includes("Newsletter"));
    expect(row?.textContent).toContain(t("publish_receipt.skipped_for_post"));
    expect(document.querySelector('[data-action="skip-email"]')).toBeNull();
    expect(document.activeElement).toBe(document.querySelector('[data-action="done"]'));
    // Dismissing it now is not a second skip.
    PublishReceiptModal.getOpen()?.close();
    expect(onSkipEmail).toHaveBeenCalledTimes(1);
  });

  it("an email whose composer was shut unsent reads Not sent, not skipped", () => {
    registerReceiptEmailHooks({ runFor: () => ({ newsletter: ({ armed: true, subscribers: 5 }), copies: null }), awaitArmed: () => Promise.resolve(), onSendEmail: vi.fn(), onSkipEmail: vi.fn() });
    showPublishReceipt(makeReceipt());
    noteEmail({ kind: "stopped" });
    const row = Array.from(document.querySelectorAll(".receipt-row")).find((r) => r.textContent?.includes("Newsletter"));
    expect(row?.textContent).toContain(t("publish_receipt.newsletter_not_sent"));
  });

  it("Skip email on a run that records no outcome closes the sheet, skipping once", () => {
    const onSkipEmail = vi.fn();
    registerReceiptEmailHooks({
      runFor: () => ({ newsletter: ({ armed: true, subscribers: 5 }), copies: null }),
      awaitArmed: () => Promise.resolve(),
      onSendEmail: vi.fn(),
      onSkipEmail,
    });
    showPublishReceipt(makeReceipt());
    document.querySelector<HTMLElement>('[data-action="skip-email"]')?.click();
    expect(onSkipEmail).toHaveBeenCalledTimes(1);
    expect(PublishReceiptModal.getOpen()).toBeNull();
  });

  it("with no hooks registered, a receipt's own (null) newsletter is untouched", () => {
    showPublishReceipt(makeReceipt({ first_publish: true }));
    expect(document.querySelector('[data-action="view"]')).not.toBeNull();
    expect(document.querySelector('[data-action="send-email"]')).toBeNull();
  });
});

// The receipt's Live row and the modal's in-place update once
// the verification verdict arrives.
describe("PublishReceiptModal — the Live row", () => {
  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("renders no Live row when live is unverifiable", () => {
    new PublishReceiptModal(makeReceipt({ first_publish: true, live: "unverifiable" }), { openUrl: vi.fn() }).open();
    expect(document.querySelector('[data-row="live"]')).toBeNull();
  });

  const cases: Array<[PublishReceipt["live"], string]> = [
    ["checking", "pending"],
    ["live", "done"],
    ["unreachable_here", "attention"],
    ["incomplete", "attention"],
    ["offline", "unknown"],
  ];
  for (const [live, markState] of cases) {
    it(`live="${live}" renders the Live row with mark data-state="${markState}"`, () => {
      new PublishReceiptModal(makeReceipt({ first_publish: true, live }), { openUrl: vi.fn() }).open();
      const row = document.querySelector('[data-row="live"]');
      expect(row).not.toBeNull();
      expect(row!.querySelector("svg.mark")?.getAttribute("data-state")).toBe(markState);
    });
  }
});

describe("PublishReceiptModal.applyLive — in-place update", () => {
  afterEach(() => {
    vi.useRealTimers();
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("morphs the SAME mark node (never swapped) and fades the title through to its new text", () => {
    vi.useFakeTimers();
    const modal = new PublishReceiptModal(
      makeReceipt({ first_publish: true, live: "checking" }),
      { openUrl: vi.fn() },
    );
    modal.open();
    const markBefore = document.querySelector('[data-row="live"] svg.mark');
    expect(markBefore?.getAttribute("data-state")).toBe("pending");
    const titleEl = document.querySelector<HTMLElement>(".moss-modal-title");

    modal.applyLive("live");

    const markAfter = document.querySelector('[data-row="live"] svg.mark');
    expect(markAfter).toBe(markBefore); // identity, not a replacement
    expect(markAfter?.getAttribute("data-state")).toBe("done");
    expect(document.querySelector('[data-row="live"] .receipt-detail')?.textContent).toBe(
      t("publish_verify.detail_live"),
    );
    // Title update is deferred to the fade's trough — still mid-fade here.
    expect(titleEl?.classList.contains("fading")).toBe(true);
    expect(titleEl?.textContent).not.toBe(t("publish.success_title"));

    vi.advanceTimersByTime(100);

    expect(titleEl?.classList.contains("fading")).toBe(false);
    expect(titleEl?.textContent).toBe(t("publish.success_title"));
  });
});

describe("applyPublishVerdictToReceipt", () => {
  const verdict = (
    state: "unreachable_here" | "offline" | "incomplete" | "live" | "checking",
    pages: Array<{ kind: "added" | "moved" | "removed"; path: string; ok: boolean }> = [],
    origin: "publish" | "resume" = "publish",
  ) => ({
    state,
    generation: "gen-1",
    url: "https://a.mosspub.com/",
    http_code: null,
    bootstrap_pct: null,
    pages,
    origin,
  });

  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("patches an open receipt modal in place instead of showing a toast", () => {
    const ackSpy = vi.spyOn(toastManager, "showAck").mockImplementation(() => {});
    new PublishReceiptModal(makeReceipt({ first_publish: true, live: "checking" }), { openUrl: vi.fn() }).open();

    applyPublishVerdictToReceipt(verdict("unreachable_here"));

    expect(document.querySelector('[data-row="live"] svg.mark')?.getAttribute("data-state")).toBe("attention");
    expect(ackSpy).not.toHaveBeenCalled();
  });

  it("shows an attention toast naming the site for a settled non-live verdict with no open modal", () => {
    const ackSpy = vi.spyOn(toastManager, "showAck").mockImplementation(() => {});

    applyPublishVerdictToReceipt(verdict("offline"));

    expect(ackSpy).toHaveBeenCalledTimes(1);
    const [message, options] = ackSpy.mock.calls[0];
    expect(message).toBe(t("publish_verify.title_offline"));
    expect(options).toMatchObject({
      awaitAttention: true,
      inlineLink: { label: "a.mosspub.com", url: "https://a.mosspub.com/" },
    });
  });

  it("does nothing for live/checking with no open modal — the earlier publish toast already said it", () => {
    const ackSpy = vi.spyOn(toastManager, "showAck").mockImplementation(() => {});

    applyPublishVerdictToReceipt(verdict("live"));
    applyPublishVerdictToReceipt(verdict("checking"));

    expect(ackSpy).not.toHaveBeenCalled();
  });

  // A resume-origin verdict (moss re-checking an already-published folder on
  // open) is not news — before `origin` existed, opening a hosted, offline
  // folder toasted every time, even though nothing had changed since the
  // last session. Same settled state as the toasting test above; the only
  // difference is origin, and that alone must silence it.
  // Ablation: delete the `verdict.origin !== 'publish'` check and rerun —
  // this goes red (the resume verdict toasts again).
  it("a resume-origin settled verdict never toasts, even with no open modal", () => {
    const ackSpy = vi.spyOn(toastManager, "showAck").mockImplementation(() => {});

    applyPublishVerdictToReceipt(verdict("offline", [], "resume"));

    expect(ackSpy).not.toHaveBeenCalled();
  });
});

describe("the run sheet keeps the Live verdict", () => {
  const live = (generation: string) => ({ state: "live" as const, generation, url: "https://a.mosspub.com/", pages: [], origin: "publish" as const });
  const websiteDetail = () => document.querySelector('[data-row="live"] .receipt-detail')?.textContent;

  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    forgetRun();
    vi.restoreAllMocks();
  });

  it("a later step's repaint does not put the Website row back to Checking", () => {
    showPublishReceipt(makeReceipt({ first_publish: true, live: "checking", generation_id: "gen-repaint" }), undefined, null);
    applyPublishVerdictToReceipt(live("gen-repaint"));
    updateRunReceipt({});
    expect(websiteDetail()).toBe(t("publish_verify.detail_live"));
  });

  it("a site that answers only at a later check is live in the receipt opened after it", () => {
    showPublishReceipt(makeReceipt({ first_publish: true, live: "checking", generation_id: "gen-late" }), undefined, null);
    applyPublishVerdictToReceipt({ ...live("gen-late"), state: "unreachable_here" });
    applyPublishVerdictToReceipt({ ...live("gen-late"), origin: "resume" });
    updateRunReceipt({});
    expect(websiteDetail()).toBe(t("publish_verify.detail_live"));
  });

  it("the same answer at a later check leaves an open receipt still, and does not reopen a closed one", () => {
    showPublishReceipt(makeReceipt({ first_publish: true, live: "unreachable_here", generation_id: "gen-still" }), undefined, null);
    const title = document.querySelector(".moss-modal-title");
    const again = { ...live("gen-still"), state: "unreachable_here" as const, origin: "resume" as const };
    applyPublishVerdictToReceipt(again);
    expect(document.querySelector(".moss-modal-title")).toBe(title);
    expect(title?.classList.contains("fading")).toBe(false);
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    applyPublishVerdictToReceipt(again);
    expect(PublishReceiptModal.getOpen()).toBeNull();
  });

  it("a verdict that lands before its receipt opens is shown when it does", () => {
    applyPublishVerdictToReceipt(live("gen-early"));
    showPublishReceipt(makeReceipt({ first_publish: true, live: "checking", generation_id: "gen-early" }), undefined, null);
    expect(websiteDetail()).toBe(t("publish_verify.detail_live"));
  });

  it("a sheet reopened after a page did not hold still shows the cause", () => {
    showPublishReceipt(makeReceipt({ first_publish: true, live: "checking", generation_id: "gen-cause" }), undefined, null);
    applyPublishVerdictToReceipt({ ...live("gen-cause"), pages: [{ kind: "added", path: "a/", ok: false }] });
    const cause = websiteDetail();
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    expect(openRunSheet()).toBe(true);
    expect(document.querySelector('[data-row="live"] svg.mark')?.getAttribute("data-state")).toBe("attention");
    expect(websiteDetail()).toBe(cause);
    expect(cause).not.toBe(t("publish_verify.detail_live"));
  });

  // `one-publish.json` is what the app's own push sends, written by
  // `a_push_tells_the_window_one_generation` in app_seam_tests.rs.
  it("shows the site live from what one push sends, and after a channel row moves", () => {
    vi.useFakeTimers();
    const title = () => document.querySelector(".moss-modal-title")?.textContent;
    const receipt = onePublish.receipt as unknown as PublishReceipt;
    expect(receipt.generation_id).toBe(onePublish.answer.generation_id);

    showPublishReceipt(receipt, undefined, null);
    expect(websiteDetail()).toBe(t("publish_verify.detail_checking"));
    applyPublishVerdictToReceipt(onePublish.verdict as Parameters<typeof applyPublishVerdictToReceipt>[0]);
    vi.advanceTimersByTime(100);
    expect([websiteDetail(), title()]).toEqual([t("publish_verify.detail_live"), t("publish.success_title")]);

    noteCopies(receiptCopies.plannedCopies([["notes", "Notes"]], false));
    expect([websiteDetail(), title()]).toEqual([t("publish_verify.detail_live"), t("publish.success_title")]);
    vi.useRealTimers();
  });

  it.each(["before", "after"])("a verdict of another publish, %s the sheet opens, leaves it checking and is logged with both ids", (when) => {
    const logged = vi.spyOn(log, "info").mockResolvedValue();
    const other = `gen-other-${when}`;
    if (when === "before") applyPublishVerdictToReceipt(live(other));
    showPublishReceipt(makeReceipt({ first_publish: true, live: "checking", generation_id: "gen-this" }), undefined, null);
    if (when === "after") applyPublishVerdictToReceipt(live(other));
    expect(websiteDetail()).toBe(t("publish_verify.detail_checking"));
    expect(logged.mock.calls.map(([line]) => line).filter((line) => line.includes(other))).toEqual([
      `[RECEIPT] verdict live for ${other}, receipt gen-this: refused, it is another publish's`,
    ]);
  });
});

describe("the sheet while a place is open", () => {
  const copies = (state: "in-editor" | "posted") => ({ kind: "new" as const, copies: [{ channel: "substack", name: "Substack", state }] });
  const press = (action: string) => document.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)!.click();
  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="back-to-place"], [data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("Stop here closes it and stops the run", () => {
    const stop = vi.spyOn(receiptCopies, "stopRun").mockImplementation(() => {});
    showPublishReceipt(makeReceipt({ first_publish: true, copies: copies("in-editor") }), undefined, null);
    press("stop-run");
    expect(stop).toHaveBeenCalledTimes(1);
    expect(PublishReceiptModal.getOpen()).toBeNull();
  });

  it("the composer is a place too: Stop here shuts it, and the networks' stop is not called", () => {
    const stop = vi.spyOn(receiptCopies, "stopRun").mockImplementation(() => {});
    const shut = vi.spyOn(composerPanel, "shutEmailComposer").mockImplementation(() => {});
    registerReceiptEmailHooks({ runFor: () => ({ newsletter: { armed: true, subscribers: 5 }, copies: null }), awaitArmed: () => Promise.resolve(), onSendEmail: vi.fn(), onSkipEmail: vi.fn() });
    showPublishReceipt(makeReceipt());
    noteEmail({ kind: "open" });
    expect(document.querySelector('[data-action="back-to-place"]')!.textContent).toContain(t("publish_receipt.row_newsletter"));
    press("stop-run");
    expect(shut).toHaveBeenCalledTimes(1);
    expect(stop).not.toHaveBeenCalled();
  });

  it("Back to the place closes it and stops nothing", () => {
    const stop = vi.spyOn(receiptCopies, "stopRun").mockImplementation(() => {});
    showPublishReceipt(makeReceipt({ first_publish: true, copies: copies("in-editor") }), undefined, null);
    expect(document.querySelector('[data-action="back-to-place"]')!.textContent).toContain("Substack");
    press("back-to-place");
    expect(stop).not.toHaveBeenCalled();
    expect(PublishReceiptModal.getOpen()).toBeNull();
  });

  it("a place that answers takes Stop here with it", () => {
    showPublishReceipt(makeReceipt({ first_publish: true, copies: copies("in-editor") }), undefined, null);
    updateRunReceipt({ copies: copies("posted") });
    expect(document.querySelector('[data-action="stop-run"]')).toBeNull();
    expect(document.querySelector('[data-action="later"], [data-action="done"]')).not.toBeNull();
  });
});

describe("receiptPrimaryIsViewPage", () => {
  const addedPage: PublishReceiptPage = { kind: "added", title: "New post", path: "new-post/" };

  it("is true for exactly one Added page with nothing overriding it", () => {
    expect(receiptPrimaryIsViewPage(makeReceipt({ pages: [addedPage] }))).toBe(true);
  });

  it("is false when the newsletter is armed — Newsletter always wins", () => {
    const r = makeReceipt({ pages: [addedPage], newsletter: { armed: true, subscribers: 10 } });
    expect(receiptPrimaryIsViewPage(r)).toBe(false);
  });

  it("is false when the Live check did not complete", () => {
    expect(receiptPrimaryIsViewPage(makeReceipt({ pages: [addedPage], live: "incomplete" }))).toBe(false);
  });

  it("is false with no Added page", () => {
    expect(receiptPrimaryIsViewPage(makeReceipt({ pages: [] }))).toBe(false);
  });

  it("is false with more than one Added page", () => {
    const two = [addedPage, { ...addedPage, path: "second/" }];
    expect(receiptPrimaryIsViewPage(makeReceipt({ pages: two }))).toBe(false);
  });
});

describe("PublishReceiptModal — the Website row carries the page verdicts", () => {
  type Verdict = { kind: "added" | "moved" | "removed"; path: string; ok: boolean };
  const open = (overrides: Partial<PublishReceipt> = {}) =>
    new PublishReceiptModal(makeReceipt({ first_publish: true, live: "checking", ...overrides }), { openUrl: vi.fn() }).open();
  const settle = (pages: Verdict[]) =>
    applyPublishVerdictToReceipt({ state: "live", url: "https://a.mosspub.com/", pages, origin: "publish", generation: "gen-1" });
  const websiteMark = () => document.querySelector('[data-row="live"] svg.mark')?.getAttribute("data-state");
  const websiteDetail = () => document.querySelector('[data-row="live"] .receipt-detail')?.textContent;
  const words = (s: string | null | undefined) => (s ?? "").trim().split(/\s+/).length;

  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("a publish that changed pages and removed a file draws no row per page or file", () => {
    open({
      pages: [
        { kind: "added", title: "A", path: "a" },
        { kind: "moved", title: "B", path: "b", old_path: "b-old" },
        { kind: "removed", title: "C", path: "c" },
      ],
      removed_public_addresses: ["/feed.xml"],
      hidden_rows: 2,
    });
    expect(document.querySelectorAll('[data-row^="page:"]')).toHaveLength(0);
    expect(document.querySelectorAll("ul.receipt > li.receipt-row")).toHaveLength(2);
  });

  it("verdicts that all hold leave the row as the Live check settled it", () => {
    open({ pages: [{ kind: "added", title: "A", path: "a" }] });
    settle([{ kind: "added", path: "a", ok: true }]);
    expect(websiteMark()).toBe("done");
    expect(websiteDetail()).toBe(t("publish_verify.detail_live"));
  });

  it("a removed page still served turns the row amber, with its cause in at most four words", () => {
    open({ pages: [{ kind: "removed", title: "Gone", path: "gone" }] });
    settle([{ kind: "removed", path: "gone", ok: false }]);
    expect(websiteMark()).toBe("attention");
    expect(websiteDetail()).toMatch(/page/i);
    expect(words(websiteDetail())).toBeLessThanOrEqual(4);
  });

  it("a removed file still served says address, never page", () => {
    open({ removed_public_addresses: ["/feed.xml", "/atom.xml"] });
    settle([{ kind: "removed", path: "/feed.xml", ok: true }, { kind: "removed", path: "/atom.xml", ok: false }]);
    expect(websiteMark()).toBe("attention");
    expect(websiteDetail()).toMatch(/address/i);
    expect(websiteDetail()).not.toMatch(/page/i);
    expect(words(websiteDetail())).toBeLessThanOrEqual(4);
  });

  it("a moved page not redirecting and an added page not reachable each name their cause", () => {
    open({ pages: [{ kind: "moved", title: "B", path: "b", old_path: "b-old" }] });
    settle([{ kind: "moved", path: "b", ok: false }]);
    const moved = websiteDetail();
    expect(websiteMark()).toBe("attention");
    expect(words(moved)).toBeLessThanOrEqual(4);
    document.querySelector<HTMLElement>('[data-action="later"]')?.click();

    open({ pages: [{ kind: "added", title: "A", path: "a" }] });
    settle([{ kind: "added", path: "a", ok: false }]);
    expect(websiteMark()).toBe("attention");
    expect(words(websiteDetail())).toBeLessThanOrEqual(4);
    expect(websiteDetail()).not.toBe(moved);
  });

  it("of several failures, a still-served removed address is the one named", () => {
    open({ pages: [{ kind: "added", title: "A", path: "a" }], removed_public_addresses: ["/feed.xml"] });
    settle([{ kind: "added", path: "a", ok: false }, { kind: "removed", path: "/feed.xml", ok: false }]);
    expect(websiteDetail()).toMatch(/address/i);
  });

  it("a verdict naming a page past the engine's row cap still counts", () => {
    open({ pages: [{ kind: "added", title: "A", path: "a" }], hidden_rows: 1 });
    settle([{ kind: "added", path: "a", ok: true }, { kind: "removed", path: "hidden", ok: false }]);
    expect(websiteMark()).toBe("attention");
  });

  it("a later Live update keeps the page cause showing", () => {
    open({ pages: [{ kind: "removed", title: "Gone", path: "gone" }] });
    settle([{ kind: "removed", path: "gone", ok: false }]);
    const cause = websiteDetail();
    PublishReceiptModal.getOpen()!.applyLive("live");
    expect(websiteMark()).toBe("attention");
    expect(websiteDetail()).toBe(cause);
  });

  it("a publish that only removes a file is worth a modal, not a toast", () => {
    expect(receiptSize(makeReceipt({ removed_public_addresses: ["/feed.xml"] }))).toBe("modal");
  });

  it("a single Added page makes the primary button View page, pointed at the page's own URL", () => {
    const openUrl = vi.fn();
    new PublishReceiptModal(
      makeReceipt({ first_publish: true, pages: [{ kind: "added", title: "New post", path: "new-post/" }] }),
      { openUrl },
    ).open();
    const primary = document.querySelector<HTMLButtonElement>('[data-action="view-page"]');
    expect(primary!.textContent).toBe(t("publish_receipt.action_view_page"));
    primary!.click();
    expect(openUrl).toHaveBeenCalledWith("https://example.mosspub.com/new-post/");
  });
});

describe("PublishReceiptModal — multi-kind addresses", () => {
  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("a first publish with more than one address kind renders the addresses inline", () => {
    new PublishReceiptModal(
      makeReceipt({ first_publish: true, addresses: twoAddressKinds }),
      { openUrl: vi.fn() },
    ).open();

    const grid = document.querySelector(".moss-info-grid");
    expect(grid).not.toBeNull();
    const fields = grid!.querySelectorAll('[data-field="deploy-address"]');
    expect(fields).toHaveLength(2);
    expect(document.querySelector('[data-action="all-addresses"]')).toBeNull();
  });

  it("a later publish with more than one address kind gets an All addresses link instead, opening the addresses window", () => {
    const showSpy = vi.spyOn(deployAddresses, "showPublishedAddresses").mockImplementation(() => {});
    new PublishReceiptModal(
      makeReceipt({ first_publish: false, addresses: twoAddressKinds }),
      { openUrl: vi.fn() },
    ).open();

    expect(document.querySelector(".moss-info-grid")).toBeNull();
    const link = document.querySelector<HTMLButtonElement>('[data-action="all-addresses"]');
    expect(link).not.toBeNull();
    expect(link!.textContent).toBe(t("publish.addresses.all"));
    link!.click();
    expect(showSpy).toHaveBeenCalledWith("example.mosspub.com", twoAddressKinds);
  });

  it("a first publish with only a single non-domain address kind renders neither", () => {
    new PublishReceiptModal(
      makeReceipt({ first_publish: true, addresses: oneAddressKind }),
      { openUrl: vi.fn() },
    ).open();

    expect(document.querySelector(".moss-info-grid")).toBeNull();
    expect(document.querySelector('[data-action="all-addresses"]')).toBeNull();
  });
});

describe("channelOnlyReceipt", () => {
  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
  });

  it("takes its host from the site address and draws no Uploaded row", () => {
    const receipt = channelOnlyReceipt("https://user.github.io:8443/repo?x=1", { newsletter: null, copies: null });
    expect(receipt.host).toBe("user.github.io:8443");
    expect(receipt.uploaded).toBeNull();
    new PublishReceiptModal(receipt, { openUrl: vi.fn() }).open();
    expect(document.querySelector('[data-row="uploaded"]')).toBeNull();
  });

  it("a site push draws its Uploaded row", () => {
    new PublishReceiptModal(makeReceipt({ first_publish: true }), { openUrl: vi.fn() }).open();
    expect(document.querySelector('[data-row="uploaded"]')).not.toBeNull();
  });
});

describe("headline of a run without the website", () => {
  const copies = { kind: "new" as const, copies: [
    { channel: "x", name: "X", state: "posted" as const },
    { channel: "mastodon", name: "Mastodon", state: "posted" as const },
    { channel: "linkedin", name: "LinkedIn", state: "posted" as const },
  ] };
  afterEach(() => {
    document.querySelector<HTMLElement>('[data-action="done"], [data-action="later"]')?.click();
    document.body.innerHTML = "";
  });

  it("names the channels and offers no View site", () => {
    new PublishReceiptModal(channelOnlyReceipt("https://example.mosspub.com", { newsletter: null, copies }), { openUrl: vi.fn() }).open();
    expect(document.querySelector(".moss-modal-title")?.textContent).toBe("Sent to 3 places");
    expect(document.querySelector('[data-action="view"]')).toBeNull();
    expect(document.querySelector(".receipt-address")).toBeNull();
  });

  it("follows a copy that goes out after the sheet opened", async () => {
    const run = (state: "uncertain" | "posted") => channelOnlyReceipt("https://example.mosspub.com", { newsletter: null, copies: { kind: "new", copies: [{ channel: "mastodon", name: "Mastodon", state }] } });
    const sheet = new PublishReceiptModal(run("uncertain"), { openUrl: vi.fn() });
    sheet.open();
    const title = document.querySelector(".moss-modal-title")!;
    expect(title.textContent).toBe("0 of 1 sent · Mastodon needs you");
    sheet.applyRun(run("posted"));
    await vi.waitFor(() => expect(title.textContent).toBe(receiptCopies.copiesHeadline(run("posted").copies!)));
    expect(title.textContent).not.toContain("needs you");
  });

  it("a site push keeps Published to <host> and View site", () => {
    new PublishReceiptModal(makeReceipt({ host: "example.mosspub.com", live: "unverifiable", copies }), { openUrl: vi.fn() }).open();
    expect(document.querySelector(".moss-modal-title")?.textContent).toBe("Published to example.mosspub.com");
    expect(document.querySelector('[data-action="view"]')).not.toBeNull();
  });
});
