/** A captured page carries its theme: the layered `@import` is inlined, in its layer, with the theme's own urls resolved against the theme. */
import { describe, it, expect, vi, afterEach } from "vitest";
import { inlineCss } from "../capture/page";

const files: Record<string, string> = {
  "http://site.test/_moss/theme/style.abc.css":
    '@charset "utf-8";\n@import url("fonts.css");\nbody { background: url(img/bg.png) }',
  "http://site.test/_moss/theme/fonts.css": "@font-face { font-family: F; src: url(f.woff2) }",
  "http://site.test/_moss/theme/img/bg.png": "png",
  "http://site.test/_moss/theme/f.woff2": "woff",
};

afterEach(() => vi.unstubAllGlobals());

describe("inlineCss", () => {
  it("inlines a layered import inside its layer, with no @import or @charset left in the block", async () => {
    vi.stubGlobal("fetch", async (url: string) => {
      const href = url.split("?")[0];
      if (!(href in files)) throw new Error(url);
      // jsdom's FileReader rejects the Node Blob a real Response.blob() gives under Node 23.
      const body = new Blob([files[href]]);
      return { text: async () => files[href], blob: async () => body };
    });
    const css = await inlineCss('@import url("/_moss/theme/style.abc.css?v=1") layer(themes);\nh1 { color: red }', "http://site.test/page");
    expect(css).toMatch(/^@layer themes \{ /);
    expect(css).not.toMatch(/@import|@charset/);
    expect(css).toContain("@font-face");
    expect(css).toContain("h1 { color: red }");
    expect(css).toContain("url(data:");
    expect(css).not.toMatch(/url\((img|f\.)/);
  });
});
