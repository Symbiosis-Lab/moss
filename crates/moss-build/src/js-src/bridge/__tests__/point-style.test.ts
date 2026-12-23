/**
 * A pick reports the style origin of the picked owner once, with the pin, so
 * the shell can name it in the label's second part; hovering and scrolling do not look it up.
 */
import { expect, it, vi } from "vitest";

const styleOrigin = vi.fn((el: Element) => (el.id === "h" ? { selector: "h1", token: "--moss-color-text" } : null));
vi.mock("../source-target", async (original) => ({
  ...(await original<typeof import("../source-target")>()),
  styleOrigin: (el: Element) => styleOrigin(el),
}));

import { installPoint } from "../point";

it("looks up the picked owner's style origin once, however often the pin is posted", () => {
  document.body.innerHTML = '<h1 id="h" data-source-line="2">Head</h1><p id="p" data-source-line="4">Text</p>';
  const posted: { type: string; at?: unknown; pin?: unknown }[] = [];
  vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
  installPoint(window);
  window.dispatchEvent(new MessageEvent("message", { source: window.parent, data: { type: "moss-point-available", on: true } }));
  const on = (id: string, type: string) => document.getElementById(id)!.dispatchEvent(new MouseEvent(type, { bubbles: true, altKey: true }));
  const last = () => posted.filter((m) => m.type === "moss-point-hover").at(-1);

  on("h", "pointermove");
  on("p", "pointermove");
  expect(styleOrigin).not.toHaveBeenCalled();
  expect(last()?.at).not.toHaveProperty("style");

  on("h", "click");
  expect(last()).toMatchObject({ pin: { style: { selector: "h1", token: "--moss-color-text" } } });
  on("p", "pointermove");
  window.dispatchEvent(new Event("scroll"));
  on("h", "pointermove");
  expect(styleOrigin).toHaveBeenCalledTimes(1);
});
