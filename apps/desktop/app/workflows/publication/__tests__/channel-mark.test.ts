import { describe, expect, test } from "vitest";
import type { ChannelChoice } from "../../../bindings";
import { channelDecision, channelQuestion, copyOf, type ChannelAsk, type Intent } from "../channel-mark";

/** The mark of a channel nobody is pressing. */
const channelMark = (c: ChannelChoice, edited: boolean | null, signedOut?: boolean) =>
  channelDecision({ choice: c, edited, account: signedOut === undefined ? undefined : signedOut ? "out" : "in", intent: { kind: "idle" }, editor: false }).mark;

const OUT = { at: "out", url: "https://x.example/1", since: "2026-12-03T10:00:00Z", scheduled: false } as const;
const REMOVING = { at: "removing", url: "https://x.example/1" } as const;
const FAILED = { at: "needs", failed: true, url: null, reason: "timeout", cause: "network" } as const;
const choice = (over: Partial<ChannelChoice>): ChannelChoice => ({ channel: "threads", on: true, origin: "post", rest: { at: "goes", second: false }, edit_goes: true, opens_editor: false, ...over });

describe("channelMark", () => {
  test.each([
    ["a copy that is due", choice({}), null, undefined, "pending", undefined],
    ["the same, off", choice({ on: false }), null, undefined, "off", undefined],
    ["the same, signed out", choice({}), null, true, "attention", "signed-out"],
    ["a copy the publish looks for first", choice({ rest: { at: "looks" } }), null, undefined, "pending", undefined],
    ["the same, turned off", choice({ on: false, rest: { at: "looks" } }), null, undefined, "off", undefined],
    ["a channel that can't take the page, though its copy is out", choice({ on: false, origin: "unavailable", rest: OUT }), false, undefined, "off", undefined],
    ["posted, the page unedited", choice({ rest: OUT }), false, undefined, "current", "out"],
    ["posted and off", choice({ on: false, rest: OUT }), false, undefined, "current", "out"],
    ["posted and signed out, with nothing to send", choice({ rest: OUT }), false, true, "current", "out"],
    ["posted where the network takes no edit", choice({ rest: OUT, edit_goes: false }), true, undefined, "current", "out"],
    ["posted, the page edited", choice({ rest: OUT }), true, undefined, "pending", undefined],
    ["posted, the edit unknown: never a false check", choice({ rest: OUT }), null, undefined, "pending", undefined],
    ["posted, edited and signed out", choice({ rest: OUT }), true, true, "attention", "signed-out"],
    ["posted, edited and off: a click turns it on", choice({ on: false, rest: OUT }), true, undefined, "current", undefined],
    ["a failed copy", choice({ rest: FAILED }), false, undefined, "attention", "failed"],
    ["a failed copy, off", choice({ on: false, rest: FAILED }), false, undefined, "off", undefined],
    ["a failed copy after an edit, which sends it", choice({ rest: FAILED }), true, undefined, "pending", undefined],
    ["a failed copy, the edit unknown", choice({ rest: FAILED }), null, undefined, "attention", "failed"],
    ["refused for the sign-in, the account not asked yet", choice({ rest: { ...FAILED, cause: "auth" } }), false, undefined, "attention", "signed-out"],
    ["refused for the sign-in, signed in since", choice({ rest: { ...FAILED, cause: "auth" } }), false, false, "attention", "failed"],
    ["a copy waiting to be deleted", choice({ on: false, rest: REMOVING }), false, undefined, "waiting", undefined],
    ["the same, turned on: a fresh copy follows the deletion", choice({ rest: REMOVING }), false, undefined, "pending", undefined],
  ] as const)("%s", (_, c, edited, signedOut, lamp, about) => {
    const mark = channelMark(c, edited, signedOut);
    expect([mark.lamp, mark.ask?.about]).toEqual([lamp, about]);
  });

  test("a second post waiting to go can be taken back", () => {
    expect(channelMark(choice({ rest: { at: "goes", second: true } }), false).second).toBe(true);
  });
});

describe("copyOf", () => {
  test.each([
    ["a copy moss posted", choice({ rest: OUT }), { url: OUT.url, removing: false }],
    ["a copy waiting to be deleted", choice({ on: false, rest: REMOVING }), { url: REMOVING.url, removing: true }],
    ["an address the page gives but moss never posted", choice({ rest: { ...OUT, since: null } }), null],
    ["a scheduled copy", choice({ rest: { ...OUT, scheduled: true } }), null],
    ["a copy still due", choice({}), null],
  ] as const)("%s", (_, c, copy) => {
    expect(copyOf(c)).toEqual(copy);
  });
});

describe("channelQuestion", () => {
  const out: ChannelAsk = { about: "out", url: OUT.url, since: OUT.since, scheduled: false };
  const ask = (a: ChannelAsk) => {
    const { title, body, choices } = channelQuestion(a, "Threads");
    return [title, body, ...choices.map(([label]) => label)];
  };

  test.each([
    [out, ["Already on Threads", "Posted Dec 3", "Cancel", "Post again", "Open post"]],
    [{ ...out, scheduled: true }, ["Scheduled in Threads", undefined, "Cancel", "Post again", "Open post"]],
    // moss has no record of its own to start over.
    [{ ...out, since: null }, ["Already on Threads", undefined, "Cancel", "Open post"]],
    [{ about: "signed-out", failed: false }, ["Signed out of Threads", undefined, "Leave out", "Sign in"]],
    [{ about: "failed", cause: "content", reason: "Text is too long" }, ["Not posted to Threads", "Text is too long", "Leave out", "Try again"]],
    [{ about: "failed", cause: "network", reason: "ECONNRESET" }, ["Not posted to Threads", "Couldn’t reach Threads · try again when you’re online", "Leave out", "Try again"]],
    [{ about: "mail", since: OUT.since }, ["Already sent", "Sent Dec 3", "Close"]],
    [{ about: "site", url: OUT.url, since: OUT.since }, ["Already published", "Published Dec 3", "Cancel", "Publish again", "Open site"]],
  ] as Array<[ChannelAsk, Array<string | undefined>]>)("%j", (a, said) => {
    expect(ask(a)).toEqual(said);
  });
});

describe("channelDecision", () => {
  const t = { visit: 1, channel: "threads", n: 1 };
  const UNREAD = { at: "needs", failed: false, url: null, reason: null, cause: null } as const;
  const decide = (c: ChannelChoice, more: { intent?: Intent; editor?: boolean; account?: "in" | "out" } = {}) =>
    channelDecision({ choice: c, edited: null, intent: { kind: "idle" }, editor: false, ...more });

  test.each([
    ["due and on: pressed, lit, a click turns it off, a publish sends it", choice({}), {}, true, "pending", "off", "due"],
    ["due and off: a click turns it on", choice({ on: false }), {}, false, "off", "turn-on", undefined],
    ["due, off, opening an editor: a click checks the account first", choice({ on: false, opens_editor: true }), { editor: true }, false, "off", "enable", undefined],
    ["an unread copy rests off; a press sends it again", choice({ rest: UNREAD }), {}, false, "off", "enable", undefined],
    ["a failed copy asks", choice({ rest: FAILED }), {}, true, "attention", "ask", undefined],
    ["signed out and on: a click turns it off, never asks", choice({}), { account: "out" }, true, "attention", "off", undefined],
    ["a second post waiting: a click takes it back", choice({ rest: { at: "goes", second: true } }), {}, true, "pending", "take-back", "due"],
    ["the account being checked: pressed, unlit, sends nothing", choice({ on: false }), { intent: { kind: "checking", t } }, true, "off", "off", undefined],
    ["an unread copy being set to go: pressed and lit, sends nothing yet", choice({ on: false, rest: UNREAD }), { intent: { kind: "saving", t, on: true } }, true, "pending", "off", undefined],
    ["turned off while that write is in flight: shows off, a click turns it back on", choice({ rest: UNREAD }), { intent: { kind: "saving", t, on: false } }, false, "off", "enable", undefined],
  ] as const)("%s", (_, c, more, pressed, lamp, click, target) => {
    const d = decide(c, more as never);
    expect(d.pressed).toBe(pressed);
    expect(d.mark.lamp).toBe(lamp);
    expect(typeof d.click === "object" ? "ask" : d.click).toBe(click);
    expect(d.target?.kind).toBe(target);
  });

  test("a channel that can't take the page sends nothing, whatever is pressed", () => {
    const d = decide(choice({ origin: "unavailable" }), { intent: { kind: "idle" } });
    expect(d.mark.lamp).toBe("off");
    expect(d.target).toBeUndefined();
  });

  // An older moss's unscheduled draft loads as due, so Publish must send each network.
  test.each(["linkedin", "substack", "x"])("%s: an article with a copy due and an editor to open has a publish target", (channel) => {
    const d = decide(choice({ channel, opens_editor: true }), { editor: true, intent: { kind: "idle" } });
    expect(d.pressed).toBe(true);
    expect(d.target?.kind).toBe("due");
  });
});
