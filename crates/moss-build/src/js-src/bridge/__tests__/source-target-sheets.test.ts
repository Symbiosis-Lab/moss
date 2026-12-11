/**
 * The theme is layered with `<style>@import url(..) layer(themes)</style>`, so its sheet is
 * the `styleSheet` of an import rule, never an entry of `document.styleSheets`.
 */
import { describe, it, expect, afterEach } from "vitest";
import { documentSheets, importsLoaded, styleImport } from "../source-target";
import { styleOrigin, themeRules } from "../source-target";

const THEME = "/_moss/theme/style.abc123.css";

/** A layered import whose sheet has "loaded" with `css` (jsdom fetches nothing, so the rules are filled in by hand). */
function layeredTheme(css: string, href = THEME): HTMLStyleElement {
  const style = document.createElement("style");
  style.textContent = `@import url("${href}") layer(themes);`;
  document.head.appendChild(style);
  const loaded = (style.sheet!.cssRules[0] as CSSImportRule).styleSheet!;
  for (const rule of css.split("}").filter((r) => r.trim())) loaded.insertRule(`${rule}}`);
  return style;
}

afterEach(() => {
  document.head.innerHTML = "";
  document.body.innerHTML = "";
});

describe("documentSheets", () => {
  it("lists an imported sheet with its absolute address, after the sheet that imports it", () => {
    layeredTheme("h1 { color: red }");
    const sheets = documentSheets(document);
    expect(sheets.map((s) => s.href && new URL(s.href).pathname)).toEqual([null, THEME]);
    expect(sheets[1].sheet.cssRules).toHaveLength(1);
  });

  it("skips an import that has not loaded", () => {
    const style = layeredTheme("h1 { color: red }");
    Object.defineProperty(style.sheet!.cssRules[0], "styleSheet", { value: null });
    expect(documentSheets(document)).toHaveLength(1);
    expect(importsLoaded(style)).toBe(false);
  });
});

describe("styleImport", () => {
  it("reads the url of a url() or string import, and nothing from a plain style", () => {
    const of = (text: string) => { const s = document.createElement("style"); s.textContent = text; return styleImport(s); };
    expect(of(`@import url("${THEME}?v=1") layer(themes);`)).toBe(`${THEME}?v=1`);
    expect(of(`@import "${THEME}";`)).toBe(THEME);
    expect(of("h1 { color: red }")).toBeNull();
  });
});

describe("the theme found through the document", () => {
  it("answers themeRules and styleOrigin from the imported sheet", () => {
    layeredTheme("h1 { color: var(--moss-color-text) }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    const el = document.getElementById("t");
    expect(themeRules(el).map((r) => r.selector)).toEqual(["h1"]);
    expect(styleOrigin(el)).toEqual({ selector: "h1", token: "--moss-color-text" });
  });

  it("ignores an imported sheet that is not the theme", () => {
    layeredTheme("h1 { color: red }", "/_moss/style.c1.css");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(themeRules(document.getElementById("t"))).toEqual([]);
  });
});
