import { expect, test, vi } from "vitest";
import { commands } from "../../bindings";
import { askWhoIsSignedIn } from "../copies";

vi.mock("../../bindings", () => ({ commands: { connectAccount: vi.fn() } }));

test("a sign-in that failed or was never answered is not one that ran", async () => {
  const connect = vi.mocked(commands.connectAccount);
  connect.mockResolvedValueOnce({ status: "ok", data: null });
  expect(await askWhoIsSignedIn("mastodon")).toBe(true);
  connect.mockResolvedValueOnce({ status: "error", error: "offline" } as never);
  expect(await askWhoIsSignedIn("mastodon")).toBe(false);
  connect.mockRejectedValueOnce(new Error("gone"));
  expect(await askWhoIsSignedIn("mastodon")).toBe(false);
});
