import { describe, expect, test } from "vitest";
import { unwrapDeploySiteResultForOnionPress } from "../deploy-site-result";

describe("unwrapDeploySiteResultForOnionPress", () => {
  test("a successful plugin deploy carries the deployed URL", () => {
    const outcome = unwrapDeploySiteResultForOnionPress({
      status: "ok",
      data: {
        result: {
          status: "completed",
          result: { success: true, message: "ok", deployment: { url: "https://onion.example" } },
        },
      },
    });
    expect(outcome).toEqual({ ok: true, url: "https://onion.example", message: "ok" });
  });

  test("a failed plugin deploy reports ok:false with no URL", () => {
    const outcome = unwrapDeploySiteResultForOnionPress({
      status: "ok",
      data: {
        result: { status: "completed", result: { success: false, message: "boom", deployment: null } },
      },
    });
    expect(outcome).toEqual({ ok: false, url: null, message: "boom" });
  });

  test("no_plugin surfaces the infrastructure message", () => {
    const outcome = unwrapDeploySiteResultForOnionPress({
      status: "ok",
      data: { result: { status: "no_plugin", message: "no deploy plugin configured" } },
    });
    expect(outcome).toEqual({ ok: false, url: null, message: "no deploy plugin configured" });
  });

  test("a transport-level error is surfaced as the message", () => {
    const outcome = unwrapDeploySiteResultForOnionPress({ status: "error", error: "ipc down" });
    expect(outcome).toEqual({ ok: false, url: null, message: "ipc down" });
  });
});
