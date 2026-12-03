/**
 * Unit tests for `channelBadge` — the single source of truth that maps a
 * channel-rail lamp state to a ChannelIcon badge.
 *
 * Every channel (website, syndication targets, AND email) routes through this
 * one function, so the same logical state always renders the same mark:
 *
 *   off       no badge
 *   pending   hollow green ring — something is waiting to publish
 *   current   solid green dot   — nothing is waiting
 *   attention solid amber dot   — the last attempt failed
 */

import { describe, test, expect, beforeEach, afterEach } from "vitest";
import { channelBadge, lampTooltip } from "../channel-badge";
import { setLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";

describe("channelBadge", () => {
  test("off → no badge", () => {
    expect(channelBadge("off")).toBeUndefined();
  });

  test("pending → an outline ring — same for every channel, incl. email", () => {
    expect(channelBadge("pending")).toEqual({ kind: "circle" });
  });

  test("current → a filled dot", () => {
    expect(channelBadge("current")).toEqual({ kind: "dot" });
  });

  test("attention → the same dot, repainted amber", () => {
    // A tone rather than a foreign glyph, so a channel that fails morphs its
    // disc in place instead of swapping in a badge from another family.
    expect(channelBadge("attention")).toEqual({ kind: "dot", tone: "attention" });
  });

  test("pending never resolves to a fill", () => {
    // The distinction the whole rail rests on: hollow means work is waiting.
    expect(channelBadge("pending")?.kind).toBe("circle");
    expect(channelBadge("pending")?.kind).not.toBe("dot");
  });

  test("current and attention differ ONLY by tone", () => {
    // Which is exactly why lampTooltip exists — see below.
    const current = channelBadge("current");
    const attention = channelBadge("attention");
    expect(attention?.kind).toBe(current?.kind);
    expect(attention).not.toEqual(current);
  });
});

describe("lampTooltip", () => {
  beforeEach(() => setLocale("en"));
  afterEach(() => setLocale("en"));

  test("every state is named in words, with what a click does", () => {
    expect(lampTooltip("Website", "off")).toBe(
      "Website · not included in the next publish · Click to include",
    );
    expect(lampTooltip("Website", "pending")).toBe(
      "Website · changes waiting to publish · Click to leave out",
    );
    expect(lampTooltip("Website", "current")).toBe(
      "Website · up to date · Click to leave out",
    );
    expect(lampTooltip("Website", "attention")).toBe(
      "Website · last publish failed · Publish again to retry",
    );
  });
});
