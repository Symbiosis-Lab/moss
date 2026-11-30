/**
 * Reach's pure parts: reading a stylesheet's rules and declarations, finding
 * the rule of the caret's line, the probe value, and which readings changed.
 * The probe itself runs in real browsers, in the browser-editor render gate.
 */
import { describe, it, expect } from "vitest";
import { changedHosts, declarations, findRule, isThemeSheet, probeValue, pseudoOf, reachedTokens, splitTop, walkRules } from "../reach";

/** A style rule as the CSSOM gives it: its declared names iterate, and its text serialises them. */
const rule = (selectorText: string, cssText: string, cssRules?: CSSRule[]) => {
  const names = declarations(cssText).map(([n]) => n);
  return { selectorText, style: Object.assign(names, { cssText }), cssRules } as unknown as CSSRule;
};
const group = (cssRules: CSSRule[]) => ({ cssRules } as unknown as CSSRule);

describe("reading a stylesheet", () => {
  it("splits lists and declarations only outside brackets and quotes", () => {
    expect(splitTop('a, :is(b, c), [x="1,2"]', ",")).toEqual(["a", ":is(b, c)", '[x="1,2"]']);
    expect(declarations('color: var(--a); background: url("a;b"); --b:  1px ')).toEqual([
      ["color", "var(--a)"], ["background", 'url("a;b")'], ["--b", "1px"],
    ]);
  });

  it("follows a token through the custom properties that refer to it", () => {
    const defs: [string, string][] = [["--link", "var(--accent)"], ["--hover", "color-mix(in srgb, var(--link) 80%, white)"], ["--other", "red"]];
    expect([...reachedTokens("--accent", defs)].sort()).toEqual(["--accent", "--hover", "--link"]);
  });

  it("takes the pseudo-element off a selector, and refuses one the probe cannot read", () => {
    expect(pseudoOf("a.more::before")).toEqual({ base: "a.more", pseudo: "::before" });
    expect(pseudoOf(".x:after")).toEqual({ base: ".x", pseudo: "::after" });
    expect(pseudoOf("::marker")).toEqual({ base: "*", pseudo: "::marker" });
    expect(pseudoOf("a:hover")).toEqual({ base: "a:hover", pseudo: "" });
    expect(pseudoOf("::selection")).toBeNull();
  });

  it("makes nested selectors absolute and walks into grouping rules", () => {
    const seen: string[] = [];
    walkRules([rule(".a", "color: red", [rule("& .b", "color: blue"), rule(".c", "color: green")]), group([rule("h2", "--x: 1")])], (_r, sel) => seen.push(sel));
    expect(seen).toEqual([".a", ":is(.a) .b", ":is(.a) .c", "h2"]);
  });

  it("knows the theme stylesheet by its address, hashed or plain", () => {
    expect(isThemeSheet("http://localhost:1/_moss/theme/style.5b3d18c73fd390bb.css", "style.css")).toBe(true);
    expect(isThemeSheet("http://localhost:1/_moss/theme/style.css", "style.css")).toBe(true);
    expect(isThemeSheet("http://localhost:1/_moss/style.5b3d18c73fd390bb.css", "style.css")).toBe(false);
    expect(isThemeSheet(null, "style.css")).toBe(false);
  });
});

describe("the rule of the caret's line", () => {
  const light = rule(":root", "--ink: #224; --gap: 1rem");
  const dark = rule(':root[data-theme="dark"]', "--ink: #ccd");
  const sheet = [light, group([dark]), rule("h2", "color: var(--ink)")];

  it("is the ordinal-th rule to declare the token, when its selector agrees", () => {
    expect(findRule(sheet, { token: "--ink", ordinal: 0, selector: ":root" })).toBe(light);
    expect(findRule(sheet, { token: "--ink", ordinal: 1, selector: ":root[data-theme='dark']" })).toBe(dark);
  });

  it("falls back to the selector when the count no longer agrees, and to nothing", () => {
    expect(findRule(sheet, { token: "--ink", ordinal: 5, selector: ':root[data-theme="dark"]' })).toBe(dark);
    expect(findRule(sheet, { token: "--ink", ordinal: 0, selector: ".gone" })).toBeNull();
    expect(findRule(sheet, { token: "--missing", ordinal: 0, selector: ":root" })).toBeNull();
  });
});

describe("the probe value", () => {
  const isColour = (v: string) => /^(#|rgb|hsl|oklch)|^(red|white|black)$/.test(v);
  it("is another value of the same kind", () => {
    expect(probeValue("#c33", isColour)).toBe("rgb(1, 2, 3)");
    expect(probeValue("rgb(1, 2, 3)", isColour)).toBe("rgb(4, 5, 6)");
    expect(probeValue("400", isColour)).toBe("401");
    expect(probeValue("1.5", isColour)).toBe("3.25");
    expect(probeValue("16px", isColour)).toBe("25px");
    expect(probeValue("0", isColour)).toBe("1px");
    expect(probeValue("0.0", isColour)).toBe("1px");
    expect(probeValue("none", isColour)).toBeNull();
    expect(probeValue("static", isColour)).toBeNull();
    expect(probeValue('"Inter"', isColour)).toBe('"moss-probe", "Inter"');
    expect(probeValue("Georgia, serif", isColour)).toBe('"moss-probe", Georgia, serif');
  });
});

describe("which readings changed", () => {
  it("names each host one of whose readings differs", () => {
    expect(changedHosts([["a", "b"], ["c"], []], [["a", "x"], ["c"], []])).toEqual([0]);
  });
});
