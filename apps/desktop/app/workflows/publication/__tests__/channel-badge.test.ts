/**
 * Unit tests for `channelBadge` — the single source of truth that maps a
 * channel-rail lamp state to a ChannelIcon badge.
 *
 * Every channel (website, syndication targets, AND email) routes through this
 * one function, so the same logical state always renders the same mark:
 *
 *   off       no badge
 *   pending   solid green dot: the next publish sends there
 *   current   check: already out
 *   attention amber dot with "!": waits for the author
 *   waiting   amber ring: its copy waits to be deleted
 */

import { describe, test, expect, beforeEach, afterEach } from "vitest";
import { channelBadge, failedTooltip, lampTooltip } from "../channel-badge";
import { setLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";

describe("channelBadge", () => {
  test("each state has its own shape, so none rests on hue alone", () => {
    expect((["off", "pending", "current", "attention", "waiting"] as const).map((l) => channelBadge(l)?.kind)).toEqual([undefined, "dot", "check", "bang", "circle"]);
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
      "Website · goes out with the next publish · Click to leave out",
    );
    expect(lampTooltip("Website", "current")).toBe(
      "Website · up to date",
    );
    expect(lampTooltip("Website", "attention")).toBe(
      "Website · needs your answer",
    );
    expect(lampTooltip("Bluesky", "waiting")).toBe("Bluesky · waiting");
  });
});

describe("failedTooltip", () => {
  test("says the reason and never that an answer is needed", () => {
    expect(failedTooltip("Bluesky", "Bluesky didn’t take this post · try again, or skip it")).toBe("Bluesky didn’t take this post · try again, or skip it");
    expect(failedTooltip("Bluesky", "The post is too long")).toBe("Bluesky · The post is too long");
    expect(failedTooltip("Bluesky", "The post is too long")).not.toMatch(/answer/i);
  });
});
