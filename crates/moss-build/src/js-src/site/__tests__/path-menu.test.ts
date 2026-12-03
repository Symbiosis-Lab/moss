import { beforeEach, describe, expect, test, vi } from "vitest";
import { initMastheadFold } from "../nav/trail/masthead-fold";

/**
 * Which rows a word's panel shows. How it opens, closes and moves focus is
 * asked of real engines in tests/render-gates/site/path-menu.spec.ts.
 */
describe("a word in the path opens its folder", () => {
  const rows = (): string[][] =>
    [...document.querySelectorAll(".moss-breadcrumb-menu > ul > li")].map((li) =>
      [...li.querySelectorAll("a")].map((a) => a.textContent ?? ""),
    );
  const word = () => document.querySelector<HTMLAnchorElement>("a.breadcrumb-segment")!;

  async function open(folders: Record<string, [string, string][]>): Promise<void> {
    vi.stubGlobal("fetch", vi.fn(async () => ({ ok: true, json: async () => folders })));
    word().dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
    await vi.waitFor(() => expect(word().getAttribute("aria-expanded")).toBe("true"));
  }

  beforeEach(() => {
    document.dispatchEvent(new CustomEvent("moss-morph-patched"));
    document.body.innerHTML = `<header><nav class="nav-content"><div class="nav-left">
      <a href="/" class="site-name" data-trail-crumb>Site</a>
      <a href="/docs/" class="breadcrumb-segment" data-trail-crumb><span class="breadcrumb-label">Docs</span></a>
    </div></nav></header>`;
    document.body.setAttribute("data-path-menu", "");
    initMastheadFold();
  });

  test("a folder among the rows shows its own rows under it, without its page again", async () => {
    await open({
      "/docs/": [["/docs/", "Get started"], ["/docs/write/", "Write"], ["/docs/faq/", "FAQ"]],
      "/docs/write/": [["/docs/write/", "Write"], ["/docs/write/links/", "Links"]],
    });
    expect(rows()).toEqual([["Get started"], ["Write", "Links"], ["FAQ"]]);
  });

  test("a page the folder's own listing shows is not listed again under its folder", async () => {
    await open({
      "/docs/": [["/docs/", "Docs"], ["/docs/write/", "Write"], ["/docs/write/links/", "Links"]],
      "/docs/write/": [["/docs/write/", "Write"], ["/docs/write/links/", "Links"], ["/docs/write/math/", "Math"]],
    });
    expect(rows()).toEqual([["Docs"], ["Write", "Math"], ["Links"]]);
  });

  test("a panel that would pass a hundred rows shows one level, whole", async () => {
    const many = (n: number): [string, string][] => Array.from({ length: n }, (_, i) => [`/docs/write/${i}/`, `${i}`]);
    const docs: [string, string][] = [["/docs/", "Docs"], ["/docs/write/", "Write"]];
    await open({ "/docs/": docs, "/docs/write/": [["/docs/write/", "Write"], ...many(99)] });
    expect(rows()).toEqual([["Docs"], ["Write"]]);
    document.dispatchEvent(new CustomEvent("moss-morph-patched"));
    await open({ "/docs/": docs, "/docs/write/": [["/docs/write/", "Write"], ...many(98)] });
    expect(rows().flat()).toHaveLength(100);
  });

  test("a file still on its way when the preview is rebuilt is read again", async () => {
    let settle = (_: unknown): void => {};
    const folders = (name: string) => ({ ok: true, json: async () => ({ "/docs/": [["/docs/", name]] }) });
    vi.stubGlobal("fetch", vi.fn(() => new Promise((resolve) => (settle = resolve))));
    word().dispatchEvent(new Event("pointerover", { bubbles: true }));
    document.dispatchEvent(new CustomEvent("moss-morph-patched"));
    settle(folders("Old"));
    await new Promise((resolve) => setTimeout(resolve));

    await open({ "/docs/": [["/docs/", "New"]] });
    expect(rows()).toEqual([["New"]]);
  });
});
