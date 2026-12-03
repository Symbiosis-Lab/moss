/**
 * Source-target resolution for the preview bridge: which annotations an
 * element maps to, nearest first, and the owning file each one carries.
 */
import { describe, it, expect, afterEach } from "vitest";
import { resolveSourceTarget, resolveSourceTargets, styleOrigin, themeRules } from "../source-target";

describe("resolveSourceTarget", () => {
  it("picks the line clicked inside a grid column; the column only on its own empty area; a field before either", () => {
    document.body.innerHTML =
      '<div class="moss-grid" data-source-range="2-22"><div id="column" class="moss-grid-card" data-source-range="3-10">' +
      '<h1 data-source-line="3">Title</h1><p data-source-line="5"><b id="words">Words</b></p></div></div>' +
      '<header data-source-fm="title"><span id="field" data-source-line="1">T</span></header>';
    expect(resolveSourceTarget(document.getElementById("words"))).toEqual({ kind: "body-line", line: 5 });
    expect(resolveSourceTarget(document.getElementById("column"))).toEqual({ kind: "body-range", startLine: 3, endLine: 10 });
    expect(resolveSourceTarget(document.getElementById("field"))).toEqual({ kind: "frontmatter", field: "title" });
  });
});

describe("resolveSourceTargets", () => {
  it("stops at data-source-none, so an annotated ancestor above chrome is not reported", () => {
    document.body.innerHTML =
      '<header data-source-line="1"><nav data-source-none>' +
      '<a id="t" data-source-file="about.md" data-source-fm="nav">About</a>' +
      "</nav></header>";
    expect(resolveSourceTargets(document.getElementById("t"))).toEqual([
      { kind: "frontmatter", field: "nav", path: "about.md", element: "a" },
    ]);
  });

  it("lists a shortcode range and the body line inside it, nearest first", () => {
    document.body.innerHTML =
      '<section class="moss-hero x" data-source-range="2-7"><h1 data-source-line="4">' +
      '<span id="x">Hi</span></h1></section>';
    expect(resolveSourceTargets(document.getElementById("x"))).toEqual([
      { kind: "body-line", line: 4, element: "h1" },
      { kind: "body-range", startLine: 2, endLine: 7, element: "section.moss-hero" },
    ]);
  });

  it("lists the field, the owning page, then the outer body line", () => {
    document.body.innerHTML =
      '<div data-source-line="9"><article data-source-file="posts/a.md">' +
      '<h3 data-source-fm="title"><b id="t">T</b></h3></article></div>';
    expect(resolveSourceTargets(document.getElementById("t"))).toEqual([
      { kind: "frontmatter", field: "title", path: "posts/a.md", element: "h3" },
      { kind: "page", path: "posts/a.md", element: "article" },
      { kind: "body-line", line: 9, element: "div" },
    ]);
  });

  it("names a block's last line when it spans several, so the editor can light all of it", () => {
    document.body.innerHTML = '<p data-source-line="5" data-source-end="7"><b id="t">x</b></p><p id="one" data-source-line="9">y</p>';
    expect(resolveSourceTarget(document.getElementById("t"))).toEqual({ kind: "body-line", line: 5, endLine: 7 });
    expect(resolveSourceTarget(document.getElementById("one"))).toEqual({ kind: "body-line", line: 9 });
  });

  it("lists a line once when nested elements carry the same one", () => {
    document.body.innerHTML = '<li data-source-line="3"><p id="t" data-source-line="3">x</p></li>';
    expect(resolveSourceTargets(document.getElementById("t"))).toEqual([
      { kind: "body-line", line: 3, element: "p" },
    ]);
  });

  it("reports chrome as one none target when nothing nearer owns the element", () => {
    document.body.innerHTML = '<div data-source-line="1"><footer data-source-none><span id="t">x</span></footer></div>';
    expect(resolveSourceTargets(document.getElementById("t"))).toEqual([{ kind: "none" }]);
  });

  it("returns an empty list outside any annotation", () => {
    document.body.innerHTML = '<p id="t">plain</p>';
    expect(resolveSourceTargets(document.getElementById("t"))).toEqual([]);
    expect(resolveSourceTargets(null)).toEqual([]);
  });
});

function themeSheet(css: string): CSSStyleSheet {
  const style = document.createElement("style");
  style.textContent = css;
  document.head.appendChild(style);
  return style.sheet as CSSStyleSheet;
}

const selectors = (el: Element | null, sheet: CSSStyleSheet) => themeRules(el, sheet).map((r) => r.selector);

describe("themeRules", () => {
  afterEach(() => {
    document.head.innerHTML = "";
    document.body.innerHTML = "";
  });

  it("returns the selectors of the nearest element a rule matches, in sheet order", () => {
    const sheet = themeSheet(
      ".moss-hero { color: green } .moss-hero h1 { color: red } " +
        "@layer themes { h1 { color: blue } }",
    );
    document.body.innerHTML =
      '<section class="moss-hero"><h1><span id="t">x</span></h1></section>';
    expect(selectors(document.getElementById("t"), sheet)).toEqual([
      ".moss-hero h1",
      "h1",
    ]);
  });

  it("names the matching selector of a list, not the whole list", () => {
    const sheet = themeSheet(".a, h1, :is(h2, h3) { color: red }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(selectors(document.getElementById("t"), sheet)).toEqual(["h1"]);
  });

  it("descends into @media blocks", () => {
    const sheet = themeSheet("@media (min-width: 1px) { h1 { color: red } }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(selectors(document.getElementById("t"), sheet)).toEqual(["h1"]);
  });

  it("returns nothing when no rule matches the element or its ancestors", () => {
    const sheet = themeSheet(".moss-hero h1 { color: red }");
    document.body.innerHTML = '<p id="t">x</p>';
    expect(selectors(document.getElementById("t"), sheet)).toEqual([]);
  });

  it("skips a selector the engine rejects instead of throwing", () => {
    const sheet = themeSheet("p:bogus-pseudo { color: red } h1 { color: blue }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(selectors(document.getElementById("t"), sheet)).toEqual(["h1"]);
  });

  it("reads a style rule that also has cssRules, as engines with CSS nesting give it", () => {
    const rule = { selectorText: "h1", cssRules: [], style: { getPropertyValue: () => "" } };
    const sheet = { cssRules: [{ cssRules: [rule] }] } as unknown as CSSStyleSheet;
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(selectors(document.getElementById("t"), sheet)).toEqual(["h1"]);
  });

  it("returns nothing when the page has no theme sheet", () => {
    themeSheet("h1 { color: red }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(themeRules(document.getElementById("t"))).toEqual([]);
  });

  it("reads what a rule's colour, background or font is drawn with", () => {
    const sheet = themeSheet(
      "h1 { color: var(--moss-color-text); } .hero { background: var(--moss-color-bg-soft) } " +
        "p { font-family: Georgia, serif } .plain { margin: 0 }",
    );
    document.body.innerHTML = '<h1 id="a" class="hero plain">x</h1><p id="b">y</p>';
    expect(themeRules(document.getElementById("a"), sheet)).toEqual([
      { selector: "h1", property: "colour", token: "--moss-color-text" },
      { selector: ".hero", property: "background", token: "--moss-color-bg-soft" },
      { selector: ".plain", property: null, token: null },
    ]);
    expect(themeRules(document.getElementById("b"), sheet)).toEqual([{ selector: "p", property: "font", token: null }]);
  });
});

describe("styleOrigin", () => {
  afterEach(() => {
    document.head.innerHTML = "";
    document.body.innerHTML = "";
  });

  it("names the token a matched declaration reads, with its rule", () => {
    const sheet = themeSheet("h1 { margin: 0 } h1 { color: var(--moss-color-text) }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(styleOrigin(document.getElementById("t"), sheet)).toEqual({ selector: "h1", token: "--moss-color-text" });
  });

  it("names the rule when no matched declaration reads a token", () => {
    const sheet = themeSheet("h1 { color: #333 }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(styleOrigin(document.getElementById("t"), sheet)).toEqual({ selector: "h1" });
  });

  it("is null for an element no rule styles", () => {
    const sheet = themeSheet("h2 { color: red }");
    document.body.innerHTML = '<h1 id="t">x</h1>';
    expect(styleOrigin(document.getElementById("t"), sheet)).toBeNull();
  });
});
