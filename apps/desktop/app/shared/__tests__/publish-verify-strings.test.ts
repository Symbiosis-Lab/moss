/**
 * Publish-verification strings — the
 * wording ladder every verification surface composes from. The dash
 * assertions here are load-bearing, not typography: the notice splitter
 * (`groupNotices`, progress-panel-stage.ts) folds everything after the first
 * " — " (EM dash) into the collapsible detail, so where each dash lands
 * decides what the user sees at rest.
 */
import { describe, test, expect } from "vitest";
import {
  ESCALATE_AFTER_SECS,
  formatElapsed,
  checkingReason,
  terminalTitle,
  terminalReason,
  diagnosisFor,
  liveTitle,
  receiptLiveTitle,
  receiptLiveDetail,
  type ReceiptLiveState,
} from "../publish-verify-strings";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

const EM = " — "; // " — " — the splitter delimiter
const EN = "–"; // "–"

describe("formatElapsed", () => {
  test("renders m:ss with zero-padded seconds", () => {
    expect(formatElapsed(0)).toBe("0:00");
    expect(formatElapsed(9)).toBe("0:09");
    expect(formatElapsed(42)).toBe("0:42");
    expect(formatElapsed(60)).toBe("1:00");
    expect(formatElapsed(130)).toBe("2:10");
    expect(formatElapsed(600)).toBe("10:00");
  });

  test("floors fractions and clamps negatives to 0:00", () => {
    expect(formatElapsed(41.9)).toBe("0:41");
    expect(formatElapsed(-3)).toBe("0:00");
  });
});

// The ticker join: NO-BREAK spaces weld " · m:ss" to the sentence so the
// wrapping notice head (.moss-notice-reason) can never strand the elapsed on
// a line of its own, detached from the sentence it measures.
const TICK = "\u00A0·\u00A0";

describe("checkingReason — the rung ladder by elapsed", () => {
  test("below the 90s rung: plain checking sentence + elapsed", () => {
    const reason = checkingReason(42, null);
    expect(reason).toBe(`${t("publish_verify.checking")}${TICK}0:42`);
  });

  test("at/after 90s with no bootstrap signal: still-checking sentence", () => {
    const reason = checkingReason(ESCALATE_AFTER_SECS, null);
    expect(reason).toContain(t("publish_verify.still_checking"));
    expect(reason).toContain(`${TICK}1:30`);
  });

  test("at/after 90s with Tor mid-bootstrap: names Tor with live pct", () => {
    const reason = checkingReason(130, 75);
    expect(reason).toContain("75");
    expect(reason).toContain(`${TICK}2:10`);
    expect(reason).not.toContain(t("publish_verify.still_checking"));
  });

  test("the ticker is WELDED, never breakable: no ordinary space around the elapsed", () => {
    // A plain " · " join would let the head's wrap (style.css
    // .moss-notice-reason) orphan the ticker onto its own line.
    for (const reason of [checkingReason(42, null), checkingReason(130, null)]) {
      expect(reason).toContain(TICK);
      expect(reason).not.toMatch(/ · \d/);
    }
  });

  test("bootstrap at 100 no longer blames Tor — falls back to still-checking", () => {
    const reason = checkingReason(130, 100);
    expect(reason).toContain(t("publish_verify.still_checking"));
  });

  test("NO em dash anywhere in a checking reason — the whole sentence plus elapsed must stay visible at rest (the splitter folds text after ' — ' into the collapsed detail)", () => {
    for (const reason of [
      checkingReason(10, null),
      checkingReason(95, null),
      checkingReason(130, 75),
    ]) {
      expect(reason).not.toContain(EM);
    }
  });

  test("the 90s escalation head uses an EN dash, so escalation reads as one sentence", () => {
    expect(t("publish_verify.still_checking")).toContain(EN);
    expect(t("publish_verify.still_checking")).not.toContain("—");
  });
});

describe("terminalReason — em-dash split into head + collapsible detail", () => {
  test("exactly the title precedes the FIRST em dash (what shows at rest)", () => {
    const reason = terminalReason(null);
    const head = reason.split(EM)[0];
    expect(head).toBe(terminalTitle());
  });

  test("the detail after the split carries the body and the diagnosis", () => {
    const reason = terminalReason("down");
    const detail = reason.slice(reason.indexOf(EM) + EM.length);
    expect(detail).toContain(t("publish_verify.terminal_body"));
    expect(detail).toContain(t("publish_verify.diag_down"));
  });
});

describe("diagnosisFor — the per-code ladder", () => {
  test("null/undefined → no-verdict diagnosis", () => {
    expect(diagnosisFor(null)).toBe(t("publish_verify.diag_no_verdict"));
    expect(diagnosisFor(undefined)).toBe(t("publish_verify.diag_no_verdict"));
  });

  test("'down' → the supervisor's receiver-not-answering diagnosis", () => {
    expect(diagnosisFor("down")).toBe(t("publish_verify.diag_down"));
  });

  test("'takeover' → the failover-belt diagnosis", () => {
    expect(diagnosisFor("takeover")).toBe(t("publish_verify.diag_takeover"));
  });

  test("any transport code → the transport diagnosis", () => {
    expect(diagnosisFor("000:rc=7")).toBe(t("publish_verify.diag_transport"));
    expect(diagnosisFor("502")).toBe(t("publish_verify.diag_transport"));
  });
});

describe("shared sentences", () => {
  test("liveTitle aliases the ONE success sentence (same string as the modal's)", () => {
    expect(liveTitle()).toBe(t("onionpress.success.title"));
  });
});

// The receipt's Live row title/detail, one function each covering
// every `PublishReceipt.live` value.
describe("receiptLiveTitle — the receipt modal's title, keyed on live state", () => {
  test("one title per state, matching the key each state reads", () => {
    const cases: Array<[ReceiptLiveState, string]> = [
      ["unverifiable", t("publish_receipt.published_to", { host: "a.mosspub.com" })],
      ["checking", t("publish_verify.checking")],
      ["live", t("publish.success_title")],
      ["unreachable_here", t("publish_verify.title_unreachable_here")],
      ["outdated", t("publish_verify.title_outdated")],
      ["offline", t("publish_verify.title_offline")],
      ["incomplete", t("publish_verify.title_incomplete")],
    ];
    for (const [state, expected] of cases) {
      expect(receiptLiveTitle(state, "a.mosspub.com")).toBe(expected);
    }
  });

  test("the word 'live' appears only in the checking and live titles", () => {
    for (const state of ["unreachable_here", "outdated", "offline", "incomplete"] as const) {
      expect(receiptLiveTitle(state, "a.mosspub.com").toLowerCase()).not.toContain("live");
    }
  });

  test("live does NOT reuse OnionPress's onion-specific sentence", () => {
    // onionpress.success.title names Tor explicitly in Chinese
    // ("你的洋葱网站已上线") — reusing it here would claim a moss-hosted
    // site is an onion site.
    expect(receiptLiveTitle("live", "a.mosspub.com")).not.toBe(t("onionpress.success.title"));
  });
});

describe("receiptLiveDetail — the Live row's second line", () => {
  test("one detail per settled state, matching the key each state reads", () => {
    const cases: Array<[Exclude<ReceiptLiveState, "unverifiable">, string]> = [
      ["checking", t("publish_verify.detail_checking")],
      ["live", t("publish_verify.detail_live")],
      ["unreachable_here", t("publish_verify.detail_unreachable_here")],
      ["outdated", t("publish_verify.detail_outdated")],
      ["offline", t("publish_verify.detail_offline")],
      ["incomplete", t("publish_verify.detail_incomplete")],
    ];
    for (const [state, expected] of cases) {
      expect(receiptLiveDetail(state)).toBe(expected);
    }
  });
});
