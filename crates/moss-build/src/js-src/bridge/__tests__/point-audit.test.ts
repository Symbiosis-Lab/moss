/**
 * Audit reproductions for the Point feature: a footer that is chrome, and
 * outlines that go stale when the frame resizes.
 */
import { describe, it, expect, vi } from "vitest";
import { installPoint, ownerNode } from "../point";

describe("a footer drawn from footer.md", () => {
  it("(passes today: the bridge needs no change) is an owner when it names its file, and nothing when marked chrome", () => {
    document.body.innerHTML =
      '<footer id="named" data-source-file="footer.md"><p id="a">Write to us.</p></footer>' +
      '<footer id="chrome" data-source-none><p id="b">Write to us.</p></footer>';
    expect(ownerNode(document.getElementById("a"))?.id).toBe("named");
    // The preview marks every built footer like the second one: no owner, so no outline and no pick.
    expect(ownerNode(document.getElementById("b"))).toBeNull();
  });
});

describe("the frame resizing under a resting pointer", () => {
  it("reports the hovered owner's box again at its new place", async () => {
    const posted: { type: string; at?: { rect: { width: number } } }[] = [];
    vi.spyOn(window.parent, "postMessage").mockImplementation((m: unknown) => void posted.push(m as never));
    document.body.innerHTML = '<p id="p" data-source-line="2">Words</p>';
    installPoint(window);
    window.dispatchEvent(new MessageEvent("message", { data: { type: "moss-point-available", on: true }, source: window.parent }));
    const p = document.getElementById("p")!;
    let width = 600;
    p.getBoundingClientRect = () => ({ left: 0, top: 0, width, height: 20, right: width, bottom: 20, x: 0, y: 0, toJSON() {} });
    p.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, altKey: true }));
    const before = posted.filter((m) => m.type === "moss-point-hover").length;
    width = 300; // the editor pane opened and the page reflowed
    window.dispatchEvent(new Event("resize"));
    await new Promise((r) => setTimeout(r, 50));
    const after = posted.filter((m) => m.type === "moss-point-hover");
    expect(after.length).toBeGreaterThan(before);
    expect(after.at(-1)?.at?.rect.width).toBe(300);
  });
});
