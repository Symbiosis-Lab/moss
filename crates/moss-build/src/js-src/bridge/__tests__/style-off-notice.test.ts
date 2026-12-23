// @vitest-environment jsdom
import { describe, it, expect, vi } from "vitest";
import { installStyleOffNotice } from "../blueprint-fallback";

const page = (attr: string) =>
  `<main><div class="moss-cards-container"${attr}><div class="moss-cards"></div></div></main>`;

describe("style-off notice", () => {
  it("names the plugin in front of its stand-in and asks the shell with no payload", () => {
    document.body.innerHTML = page(' data-moss-style-off="boardview"');
    const parent = { postMessage: vi.fn() };
    const stop = installStyleOffNotice(document, { parent } as unknown as Window);
    const notice = document.querySelector(".moss-style-off-notice")!;
    expect(notice.nextElementSibling?.classList.contains("moss-cards-container")).toBe(true);
    expect(notice.textContent).toContain("boardview draws this list");
    notice.querySelector("button")!.click();
    expect(parent.postMessage).toHaveBeenCalledWith({ type: "moss-trust-request" }, "*");
    stop();
  });

  it("speaks the page's language", () => {
    document.documentElement.lang = "zh-Hant";
    document.body.innerHTML = page(' data-moss-style-off="projektschau"');
    const stop = installStyleOffNotice(document, { parent: { postMessage: vi.fn() } } as unknown as Window);
    const notice = document.querySelector(".moss-style-off-notice")!;
    expect(notice.textContent).toContain("projektschau 繪製這個列表");
    expect(notice.querySelector("button")!.textContent).toBe("信任…");
    stop();
    document.documentElement.lang = "";
  });

  it("draws nothing for an ordinary listing", () => {
    document.body.innerHTML = page("");
    const stop = installStyleOffNotice(document, { parent: { postMessage: vi.fn() } } as unknown as Window);
    expect(document.querySelector(".moss-style-off-notice")).toBeNull();
    stop();
  });

  it("follows a rebuild that renames or drops the refused plugin", async () => {
    document.body.innerHTML = page(' data-moss-style-off="boardview"');
    const stop = installStyleOffNotice(document, { parent: { postMessage: vi.fn() } } as unknown as Window);
    const listing = document.querySelector(".moss-cards-container")!;
    const settle = () => new Promise((r) => setTimeout(r, 0));
    listing.setAttribute("data-moss-style-off", "projektschau");
    await settle();
    const notices = document.querySelectorAll(".moss-style-off-notice");
    expect(notices).toHaveLength(1);
    expect(notices[0].getAttribute("data-plugin")).toBe("projektschau");
    listing.removeAttribute("data-moss-style-off");
    await settle();
    expect(document.querySelector(".moss-style-off-notice")).toBeNull();
    stop();
  });
});
