/**
 * Source-target resolution for the preview bridge: which annotations an
 * element maps to, nearest first, and the owning file each one carries.
 */
import { describe, it, expect, afterEach } from "vitest";
import { fileOf, linesOf, queryIn, resolveSourceTarget, resolveSourceTargets, styleOrigin, themeRules } from "../source-target";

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

describe("the file an element was written in", () => {
  /** A page with its own blocks, a note embedded at its line 4, and a listing of other pages. */
  const page = () => {
    document.body.innerHTML =
      '<h1 id="title" data-source-line="1">Title</h1>' +
      '<p id="own2" data-source-line="2">Own</p>' +
      '<div data-source-file="notes/part.md" data-source-host="4">' +
      '<p id="part1" data-source-line="1">From the note</p><p id="part3" data-source-line="3">More<img id="pimg"></p></div>' +
      '<p id="own6" data-source-line="6">After<img id="oimg"></p>' +
      '<p id="inline" data-source-file="notes/aside.md" data-source-line="2" data-source-host="8">An aside</p>' +
      '<section data-source-fm="children"><article id="card" data-source-file="posts/one.md">' +
      '<h2 id="cardTitle" data-source-fm="title">One</h2><p id="cardWords">Words</p></article></section>' +
      '<footer data-source-none><p id="chrome">Footer</p></footer>';
  };
  const ids = (found: { el: Element; line: number }[]) => found.map(({ el, line }) => `${el.id}@${line}`);

  it("is the nearest data-source-file's, else the page's", () => {
    page();
    expect(fileOf(document.getElementById("own2")!)).toBeNull();
    expect(fileOf(document.getElementById("part3")!)).toBe("notes/part.md");
    expect(fileOf(document.getElementById("inline")!)).toBe("notes/aside.md");
  });

  it("lists the page's lines with each embedded block at its embed's line, and an embedded file's own lines alone", () => {
    page();
    expect(ids(linesOf(document, null))).toEqual(["title@1", "own2@2", "part1@4", "part3@4", "own6@6", "inline@8"]);
    expect(ids(linesOf(document, "notes/part.md"))).toEqual(["part1@1", "part3@3"]);
    expect(ids(linesOf(document, "notes/aside.md"))).toEqual(["inline@2"]);
  });

  it("finds a selector's first match in the named file only", () => {
    page();
    expect(queryIn(document, "img", null)?.id).toBe("oimg");
    expect(queryIn(document, "img", "notes/part.md")?.id).toBe("pimg");
    expect(queryIn(document, '[data-source-line="1"]', null)?.id).toBe("title");
    expect(queryIn(document, '[data-source-line="1"]', "notes/part.md")?.id).toBe("part1");
  });

  it("a click names the embedded block's own file and line, and the page's line of its embed", () => {
    page();
    expect(resolveSourceTarget(document.getElementById("part3"))).toEqual({ kind: "body-line", line: 3, path: "notes/part.md", hostLine: 4 });
    expect(resolveSourceTarget(document.getElementById("inline"))).toEqual({ kind: "body-line", line: 2, path: "notes/aside.md", hostLine: 8 });
    expect(resolveSourceTarget(document.getElementById("own6"))).toEqual({ kind: "body-line", line: 6 });
  });

  it("a card inside a listing field is its own page's, not the listing's", () => {
    page();
    expect(resolveSourceTarget(document.getElementById("cardWords"))).toEqual({ kind: "page", path: "posts/one.md" });
    expect(resolveSourceTarget(document.getElementById("cardTitle"))).toEqual({ kind: "frontmatter", field: "title", path: "posts/one.md" });
    expect(resolveSourceTarget(document.getElementById("chrome"))).toEqual({ kind: "none" });
  });

  it("an embedded block with no line of its own names its file, not the page line around it", () => {
    document.body.innerHTML =
      '<div data-source-line="9"><figure data-source-file="maps/region.svg" data-source-host="9"><svg id="map"></svg></figure></div>';
    expect(resolveSourceTarget(document.getElementById("map"))).toEqual({ kind: "page", path: "maps/region.svg", hostLine: 9 });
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
