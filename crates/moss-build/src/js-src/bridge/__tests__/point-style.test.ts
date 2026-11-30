/**
 * Hovering reports the style origin of the owner under the pointer, so the
 * shell can name it in the label's second part.
 */
import { expect, it, vi } from "vitest";

vi.mock("../source-target", async (original) => ({
  ...(await original<typeof import("../source-target")>()),
  styleOrigin: (el: Element) => (el.id === "h" ? { selector: "h1", token: "--moss-color-text" } : null),
}));

import { installPoint } from "../point";

it("posts the owner's style origin with the hover", () => {
  document.body.innerHTML = '<h1 id="h" data-source-line="2">Head</h1><p id="p" data-source-line="4">Text</p>';
  const posted: { type: string; at?: unknown }[] = [];
  vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
  installPoint(window);
  const hover = (id: string) => {
    document.getElementById(id)!.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, altKey: true }));
    return posted.filter((m) => m.type === "moss-point-hover").at(-1);
  };
  expect(hover("h")).toMatchObject({ at: { style: { selector: "h1", token: "--moss-color-text" } } });
  expect(hover("p")).toMatchObject({ at: { style: null } });
});
