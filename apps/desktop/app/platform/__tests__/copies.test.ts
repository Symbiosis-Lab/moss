import { expect, test, vi } from "vitest";
import { commands, type SendRequest } from "../../bindings";
import { askWhoIsSignedIn, sendLeft } from "../copies";

vi.mock("../../bindings", () => ({ commands: { connectAccount: vi.fn(), sendCopies: vi.fn() } }));
vi.mock("../invoke", () => ({ Channel: class { onmessage = () => {}; } }));

const send = () => {
  const request = { only_source: "post.md", retry: [] } as unknown as SendRequest;
  return sendLeft(["linkedin", "mastodon"], new Set(), () => true)("/site", "https://example.com", true, request, () => {});
};

test("a sign-in that failed or was never answered is not one that ran", async () => {
  const connect = vi.mocked(commands.connectAccount);
  connect.mockResolvedValueOnce({ status: "ok", data: null });
  expect(await askWhoIsSignedIn("mastodon")).toBe(true);
  connect.mockResolvedValueOnce({ status: "error", error: "offline" } as never);
  expect(await askWhoIsSignedIn("mastodon")).toBe(false);
  connect.mockRejectedValueOnce(new Error("gone"));
  expect(await askWhoIsSignedIn("mastodon")).toBe(false);
});

test("a call that broke may have sent, so its channel is unconfirmed and the ones behind are not sent", async () => {
  vi.mocked(commands.sendCopies).mockReset().mockRejectedValueOnce(new Error("gone"));
  expect(await send()).toMatchObject([
    { channel: "linkedin", outcome: "unconfirmed" },
    { channel: "mastodon", outcome: "held", why: "stopped" },
  ]);
  expect(commands.sendCopies).toHaveBeenCalledTimes(1);
});

test("a post that is not on the site is so for every channel", async () => {
  vi.mocked(commands.sendCopies).mockReset().mockResolvedValueOnce({ status: "ok", data: { answer: "unsent", why: "not_published" } } as never);
  expect(await send()).toEqual({ unsent: "not_published" });
  expect(commands.sendCopies).toHaveBeenCalledTimes(1);
});
