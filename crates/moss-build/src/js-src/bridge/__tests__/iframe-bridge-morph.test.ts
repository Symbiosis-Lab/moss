/**
 * Tests for the iframe-bridge morph handler.
 *
 * The bridge (an IIFE injected into the preview iframe) handles `moss-morph` by
 * re-fetching its own URL and reconciling <head>/<body> in place with idiomorph.
 * The KEYSTONE: the injected bridge <script> must survive a morph WITHOUT being
 * re-inserted (which would re-execute it and duplicate every listener). It is
 * marked `id="moss-bridge" data-moss-permanent`, and a `beforeNodeMorphed` veto
 * skips anything under `[data-moss-permanent]`.
 *
 * Since the bridge is an IIFE (not importable without running its setup), we:
 *   (a) run a LOCAL HARNESS that mirrors the handler's exact morph calls against
 *       real idiomorph + jsdom, proving the permanent node keeps its identity
 *       across a morph that shifts its sibling position while content updates;
 *   (b) assert the shipped, bundled artifact still carries the keystone shape so
 *       it cannot regress silently.
 *
 * Note: jsdom does not execute <script> in innerHTML, so we prove the keystone
 * via NODE IDENTITY (a preserved node is reused, not re-inserted → in a real
 * browser, not re-executed). The actual no-re-exec is verified on WebKit by the
 * e2e keystone driver + `__bridgeInitCount`.
 */
import { describe, it, test, expect, beforeEach, vi, afterEach } from "vitest";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  scriptsDiffer,
  differingScriptKeys,
  describeScriptKey,
  describeScriptChange,
  captureServerBody,
  resetBodyAttributeMemory,
} from "../morph-guard";

import { mergePage, resetBase } from "../scripted/morph-merge";
import { forceRepaint } from "../morph-guard";

/** The merge the bridge makes of a fetched page, as the handler calls it. */
function applyMorph(html: string): { added: number; removed: number } {
  const { added, removed } = mergePage(new DOMParser().parseFromString(html, "text/html"));
  forceRepaint();
  return { added, removed };
}

// jsdom fetches no import, and models every import rule as loaded: a test marks the styles whose import has.
const importLoaded = vi.hoisted(() => new WeakSet<Element>());
vi.mock("../source-target", async (original) => ({
  ...(await original<typeof import("../source-target")>()),
  importsLoaded: (style: Element) => importLoaded.has(style),
}));

/** The shipped bridge bundle — the exact bytes Rust injects into every preview
 *  page as `<script id="moss-bridge" data-moss-permanent>`. Read from disk (not
 *  approximated) because the second-<body>-nesting regression was a property of the REAL bundle's text. */
const BUNDLE_PATH = resolve(
  __dirname,
  "../../../ops/serve/js/iframe-bridge.js",
);
const bundleExists = existsSync(BUNDLE_PATH);

describe("iframe-bridge morph handler (local harness)", () => {
  beforeEach(() => {
    document.head.innerHTML = "";
    document.body.innerHTML = "";
    for (const a of Array.from(document.body.attributes)) document.body.removeAttribute(a.name);
    resetBodyAttributeMemory();
    resetBase();
  });

  test("syncs <body>'s own attributes, which an innerHTML morph never touches", () => {
    // shell.html emits these from per-page frontmatter; they are the editor's
    // Width and Typesetting chips. Before the sync they froze at page load, so a
    // chip changed the content and not the layout until a manual reload.
    document.body.setAttribute("data-content-width", "wide");
    document.body.setAttribute("data-typesetting", "vertical");
    captureServerBody(); // page load: this is what the server sent
    document.body.classList.add("immersive-fs-active"); // runtime-only, added after

    applyMorph(
      `<html><head></head><body data-content-width="narrow"><p>x</p></body></html>`,
    );

    expect(document.body.getAttribute("data-content-width")).toBe("narrow");
    // Turning a chip off drops the attribute entirely — a stale value must go.
    expect(document.body.hasAttribute("data-typesetting")).toBe(false);
    // ...but the runtime-only class survives the removal pass.
    expect(document.body.classList.contains("immersive-fs-active")).toBe(true);
  });

  test("a morph mid-lightbox does not unlock background scroll", () => {
    // js-src/site/fullscreen.ts sets this to lock scrolling while the overlay
    // is open. The server never emits an inline style on <body>, so a blind
    // "remove what the new document lacks" strips it and the page scrolls behind
    // a still-open lightbox. Found in review of the first cut of this sync.
    document.body.setAttribute("data-content-width", "wide");
    captureServerBody(); // page load: this is what the server sent
    document.body.style.overflow = "hidden";

    applyMorph(`<html><head></head><body data-content-width="wide"><p>x</p></body></html>`);

    expect(document.body.style.overflow).toBe("hidden");
  });

  test("a runtime class added after load is not clobbered, and a server class it replaces is", () => {
    document.body.setAttribute("class", "theme-a");
    captureServerBody(); // page load: theme-a is the SERVER's class
    document.body.classList.add("immersive-fs-active"); // runtime-only

    applyMorph(`<html><head></head><body class="theme-b"><p>x</p></body></html>`);

    // The server's own class is replaceable...
    expect(document.body.classList.contains("theme-a")).toBe(false);
    expect(document.body.classList.contains("theme-b")).toBe(true);
    // ...the runtime's is not, and nothing had to name it.
    expect(document.body.classList.contains("immersive-fs-active")).toBe(true);
  });

  test("preserves the permanent bridge node across a morph while content updates", () => {
    // Old document: a content paragraph, then the injected bridge script.
    document.body.innerHTML =
      `<p id="content">old</p>` +
      `<script type="text/javascript" id="moss-bridge" data-moss-permanent></script>`;
    const bridge = document.getElementById("moss-bridge")!;
    // Stamp a runtime-only property: it survives ONLY if the node itself is
    // reused (idiomorph did not replace it).
    (bridge as unknown as { __alive: boolean }).__alive = true;

    // Rebuilt page: a NEW content script is inserted BEFORE the paragraph,
    // shifting the bridge's sibling position — the exact shape that made the
    // un-hardened (no-id) bridge re-execute. Content text also changes.
    applyMorph(
      `<html><head></head><body>` +
        `<script id="site-analytics"></script>` +
        `<p id="content">new</p>` +
        `<script type="text/javascript" id="moss-bridge" data-moss-permanent></script>` +
        `</body></html>`,
    );

    // Keystone: the SAME bridge node persists (identity + stamped property).
    const after = document.getElementById("moss-bridge")!;
    expect(after).toBe(bridge);
    expect((after as unknown as { __alive?: boolean }).__alive).toBe(true);

    // The non-permanent content was reconciled, and the new content script landed.
    expect(document.getElementById("content")!.textContent).toBe("new");
    expect(document.getElementById("site-analytics")).not.toBeNull();
  });

  test("a JS-appended [data-moss-permanent] node survives a morph that would otherwise remove it", () => {
    // A site theme script appends an overlay to <body> at runtime (the canonical
    // case: the sunlight leaf video + wash). It is absent from the served bytes,
    // so a body innerHTML morph treats it as a surplus node and would REMOVE it —
    // idiomorph's removal is gated only by beforeNodeRemoved. The beforeNodeMorphed
    // veto does NOT cover removal, so the escape hatch needs beforeNodeRemoved too.
    document.body.innerHTML = `<p id="content">old</p>`;
    const overlay = document.createElement("div");
    overlay.id = "overlay";
    overlay.setAttribute("data-moss-permanent", "");
    document.body.appendChild(overlay);
    // Stamp a runtime-only property: it survives ONLY if the node itself is kept.
    (overlay as unknown as { __alive: boolean }).__alive = true;

    // Rebuilt page: content changes; the overlay is NOT in the served HTML.
    applyMorph(`<html><head></head><body><p id="content">new</p></body></html>`);

    // The overlay node survives (identity + stamped property); content reconciled.
    const after = document.getElementById("overlay");
    expect(after).toBe(overlay);
    expect((after as unknown as { __alive?: boolean }).__alive).toBe(true);
    expect(document.getElementById("content")!.textContent).toBe("new");
  });

  test("a permanent node WRAPPED in an unmarked surplus container survives (querySelector veto)", () => {
    // Marker on an INNER node: a theme appends <div id="fx"><video permanent>.
    // idiomorph fires beforeNodeRemoved only on the OUTERMOST surplus node (#fx,
    // which is unmarked), so the veto must also look downward or the wrapped
    // permanent node is dropped with its container.
    document.body.innerHTML = `<p id="content">old</p>`;
    const wrap = document.createElement("div");
    wrap.id = "fx";
    const inner = document.createElement("video");
    inner.setAttribute("data-moss-permanent", "");
    wrap.appendChild(inner);
    document.body.appendChild(wrap);

    applyMorph(`<html><head></head><body><p id="content">new</p></body></html>`);

    expect(document.getElementById("fx")).toBe(wrap);
    expect(document.querySelector("#fx video[data-moss-permanent]")).toBe(inner);
    expect(document.getElementById("content")!.textContent).toBe("new");
  });

  test("a plain (non-permanent) surplus node is STILL removed (veto polarity not inverted)", () => {
    // Guards against an always-true veto that would keep stale content forever
    // and silently pass every other test.
    document.body.innerHTML = `<p id="keep">a</p><aside id="stale">gone</aside>`;
    applyMorph(`<html><head></head><body><p id="keep">a</p></body></html>`);
    expect(document.getElementById("stale")).toBeNull();
    expect(document.getElementById("keep")).not.toBeNull();
  });

  test("a changed stylesheet keeps the old sheet applied until the new one has loaded", () => {
    // Rewriting the href in place drops the old sheet, and with it a token's scrubbed value, before the
    // new sheet applies: for a frame the page showed the core ink.
    document.head.innerHTML = `<link rel="stylesheet" href="/_moss/style.c1.css"><link rel="stylesheet" href="/_moss/theme/style.A.css">`;
    const core = document.head.querySelector('link[href="/_moss/style.c1.css"]');
    const old = document.head.querySelector('link[href="/_moss/theme/style.A.css"]');
    applyMorph(
      `<html><head><link rel="stylesheet" href="/_moss/style.c1.css"><link rel="stylesheet" href="/_moss/theme/style.B.css"></head><body></body></html>`,
    );
    const hrefs = () => Array.from(document.head.querySelectorAll("link"), (l) => l.getAttribute("href"));
    expect(hrefs()).toEqual(["/_moss/style.c1.css", "/_moss/theme/style.A.css", "/_moss/theme/style.B.css"]);
    expect(document.head.querySelector('link[href="/_moss/style.c1.css"]')).toBe(core);
    expect(document.head.querySelector('link[href="/_moss/theme/style.A.css"]')).toBe(old);
    document.head.querySelector('link[href="/_moss/theme/style.B.css"]')!.dispatchEvent(new Event("load"));
    expect(hrefs()).toEqual(["/_moss/style.c1.css", "/_moss/theme/style.B.css"]);
  });

  test("a rebuild that adds a sheet as well as renaming one holds the old sheet for its own successor", () => {
    document.head.innerHTML = `<link rel="stylesheet" href="/_moss/theme/style.A.css">`;
    applyMorph(
      `<html><head><link rel="stylesheet" href="/_moss/extra.X.css"><link rel="stylesheet" href="/_moss/theme/style.B.css"></head><body></body></html>`,
    );
    const hrefs = () => Array.from(document.head.querySelectorAll("link"), (l) => l.getAttribute("href"));
    expect(hrefs()).toEqual(["/_moss/extra.X.css", "/_moss/theme/style.A.css", "/_moss/theme/style.B.css"]);
    document.head.querySelector('link[href="/_moss/extra.X.css"]')!.dispatchEvent(new Event("load"));
    expect(hrefs()).toContain("/_moss/theme/style.A.css");
    document.head.querySelector('link[href="/_moss/theme/style.B.css"]')!.dispatchEvent(new Event("load"));
    expect(hrefs()).toEqual(["/_moss/extra.X.css", "/_moss/theme/style.B.css"]);
  });

  test("a rebuild that renames nothing keeps holding the old sheet while the new one loads", () => {
    document.head.innerHTML = `<link rel="stylesheet" href="/t.A.css">`;
    const old = document.head.querySelector('link[href="/t.A.css"]');
    const head = `<html><head><link rel="stylesheet" href="/t.B.css"></head><body></body></html>`;
    applyMorph(head);
    applyMorph(head);
    const hrefs = () => Array.from(document.head.querySelectorAll("link"), (l) => l.getAttribute("href"));
    expect(hrefs()).toEqual(["/t.A.css", "/t.B.css"]);
    expect(document.head.querySelector('link[href="/t.A.css"]')).toBe(old);
    document.head.querySelector('link[href="/t.B.css"]')!.dispatchEvent(new Event("load"));
    expect(hrefs()).toEqual(["/t.B.css"]);
  });

  test("a sheet that fails to load still lets the old one go, and a rebuild before the load replaces it", () => {
    document.head.innerHTML = `<link rel="stylesheet" href="/t.A.css">`;
    applyMorph(`<html><head><link rel="stylesheet" href="/t.B.css"></head><body></body></html>`);
    applyMorph(`<html><head><link rel="stylesheet" href="/t.C.css"></head><body></body></html>`);
    const hrefs = () => Array.from(document.head.querySelectorAll("link"), (l) => l.getAttribute("href"));
    expect(hrefs()).toEqual(["/t.B.css", "/t.C.css"]);
    document.head.querySelector('link[href="/t.C.css"]')!.dispatchEvent(new Event("error"));
    expect(hrefs()).toEqual(["/t.C.css"]);
  });

  describe("a theme layered with <style>@import", () => {
    const layered = (name: string) => `<style>@import url("/_moss/theme/${name}.css") layer(themes);</style>`;
    const imports = () => Array.from(document.head.querySelectorAll("style"), (s) => /theme\/([\w.]+)\.css/.exec(s.textContent!)![1]);
    test("keeps the old theme applied until the new one has loaded", () => {
      document.head.innerHTML = `<link rel="stylesheet" href="/_moss/style.c1.css">${layered("style.A")}`;
      const old = document.head.querySelector("style");
      applyMorph(`<html><head><link rel="stylesheet" href="/_moss/style.c1.css">${layered("style.B")}</head><body></body></html>`);
      expect(imports()).toEqual(["style.A", "style.B"]);
      expect(document.head.querySelector("style")).toBe(old);
      const incoming = document.head.querySelectorAll("style")[1];
      importLoaded.add(incoming);
      incoming.dispatchEvent(new Event("load"));
      expect(imports()).toEqual(["style.B"]);
    });

    test("lets the old theme go when the new one fails, and a rebuild before the load replaces it", () => {
      document.head.innerHTML = layered("style.A");
      applyMorph(`<html><head>${layered("style.B")}</head><body></body></html>`);
      applyMorph(`<html><head>${layered("style.C")}</head><body></body></html>`);
      expect(imports()).toEqual(["style.B", "style.C"]);
      document.head.querySelectorAll("style")[1].dispatchEvent(new Event("error"));
      expect(imports()).toEqual(["style.C"]);
    });

    test("leaves an inline style with no import alone", () => {
      document.head.innerHTML = `<style>h1{color:red}</style>${layered("style.A")}`;
      applyMorph(`<html><head><style>h1{color:red}</style>${layered("style.A")}</head><body></body></html>`);
      expect(document.head.querySelectorAll("style")).toHaveLength(2);
    });
  });

  test("recreated elements keep correct-case localNames in every namespace (createNode uses localName, not tagName)", () => {
    // A node with an id'd descendant forces idiomorph's createNode id-preserving
    // path, which recreates the node via `document.createElementNS(namespaceURI,
    // localName)`. localName (NOT tagName) is the only correct key:
    //   - HTML: localName is lowercase ("nav"); tagName is UPPERCASE ("NAV") and
    //     createElementNS does not case-normalize, so tagName yields an
    //     uppercase-localName HTML node that misses lowercase type-selector CSS
    //     (`nav {…}`, `article {…}`) → the reading-column layout collapses and
    //     content shifts flush-left.
    //   - SVG: localName preserves case ("svg"/"clipPath"); a plain createElement
    //     would make an HTMLUnknownElement and lowercase `viewBox`→`viewbox`,
    //     rendering the icon invisible.
    // Regression guard for the two-part idiomorph createNode patch.
    document.body.innerHTML =
      `<button id="tgl"><svg viewBox="0 0 32 32">` +
      `<clipPath id="cut"><path d="M0 0"/></clipPath></svg></button>`;

    // Rebuild wraps the id'd button in a FRESH <nav>: idiomorph must CREATE the
    // <nav> (its subtree carries tracked ids) via createNode → createElementNS.
    applyMorph(
      `<html><head></head><body>` +
        `<nav class="main-nav"><button id="tgl"><svg viewBox="0 0 32 32">` +
        `<clipPath id="cut"><path d="M0 0"/></clipPath></svg></button></nav>` +
        `</body></html>`,
    );

    const nav = document.body.querySelector("nav");
    expect(nav).not.toBeNull();
    // HTML: recreated in the HTML namespace with a LOWERCASE localName. With the
    // tagName bug this is "NAV" (uppercase) → the layout-collapse regression.
    expect(nav!.localName).toBe("nav");
    expect(nav!.namespaceURI).toBe("http://www.w3.org/1999/xhtml");
    // SVG: recreated in the SVG namespace with case-sensitive names + camelCase
    // attributes intact (guards the original createElement→createElementNS fix).
    const svg = nav!.querySelector("svg")!;
    expect(svg.namespaceURI).toBe("http://www.w3.org/2000/svg");
    expect(svg.getAttribute("viewBox")).toBe("0 0 32 32");
    expect(svg.getAttribute("viewbox")).toBeNull();
    expect(nav!.querySelector("clipPath")).not.toBeNull();
  });

  test("<details open> in the live DOM survives a morph whose served bytes have plain <details>", () => {
    // Regression: idiomorph 0.7.4 morphAttributes removes absent attributes
    // (treats the served snapshot as ground truth). Without the
    // `beforeAttributeUpdated` veto, a user-opened <details> (comments panel)
    // would slam shut on every watch-rebuild morph.
    document.body.innerHTML = `<details open><summary>Comments</summary><p>content</p></details>`;
    const details = document.querySelector("details")!;
    expect(details.hasAttribute("open")).toBe(true); // pre-morph sanity

    // Served bytes have plain <details> — no `open` attribute.
    applyMorph(
      `<html><head></head><body><details><summary>Comments</summary><p>content updated</p></details></body></html>`,
    );

    // The `open` attribute must survive — user state is preserved.
    const afterMorph = document.querySelector("details")!;
    expect(afterMorph.hasAttribute("open")).toBe(true);
    // Content was still reconciled.
    expect(afterMorph.querySelector("p")!.textContent).toBe("content updated");
  });

  // The second-<body>-nesting regression. Every other test in this file fixtures the bridge as an EMPTY
  // `<script id="moss-bridge">`, and that is precisely why the suite watched the
  // bug ship: idiomorph's document-sniff fires on the TEXT of the morph source,
  // and an empty script contributes no text. The real bundle does — it carries
  // idiomorph's own fallback parse path as a plain unescaped string literal
  // (`parseFromString("<body><template>" + … + "</template></body>", …)`), so
  // `doc.body.innerHTML` ALWAYS contained a literal `</body>`. The fixture below
  // therefore embeds the shipped bytes verbatim; anything smaller re-opens the
  // same blind spot.
  it.runIf(bundleExists)(
    "the real bridge bundle in <script id=moss-bridge> does not nest the page in a second <body>",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf8");
      // Guard the fixture's premise: if the bundle ever stops carrying a literal
      // `</body>`, this test would keep passing for the wrong reason.
      expect(bundle).toContain("</body>");

      // Rust injects the bridge before `</body>`, so it is in BOTH the live DOM
      // and the served bytes of every rebuild.
      const bridgeScript =
        `<script type="text/javascript" id="moss-bridge" data-moss-permanent>${bundle}</script>`;
      const served = (text: string) =>
        `<html><head></head><body><p id="content">${text}</p>${bridgeScript}</body></html>`;

      document.body.innerHTML = `<p id="content">v0</p>${bridgeScript}`;
      const bridge = document.getElementById("moss-bridge")!;
      // Keystone stamp: survives only if the node object itself is reused, i.e.
      // the bridge IIFE was never re-executed.
      (bridge as unknown as { __alive: boolean }).__alive = true;
      const tagsBefore = Array.from(document.body.children).map((el) => el.tagName);

      // Three consecutive rebuilds: the pre-fix nesting compounded one level per
      // morph, so a single-morph assertion under-tests it.
      for (const version of ["v1", "v2", "v3"]) {
        applyMorph(served(version));

        // The whole point: the page stays where CSS expects it. Pre-fix,
        // document.body.children became exactly ["HEAD", "BODY"] and every
        // `body[...]`/`body:not([...])` descendant rule became a lie — most
        // loudly the `.moss-subscribe-form` hide rule in email.css.
        expect(document.body.querySelector("body")).toBeNull();
        expect(document.body.querySelector("head")).toBeNull();
        expect(Array.from(document.body.children).map((el) => el.tagName)).toEqual(
          tagsBefore,
        );
        // …and the morph still did its job.
        expect(document.getElementById("content")!.textContent).toBe(version);
      }

      // G3 keystone holds across all three morphs.
      const after = document.getElementById("moss-bridge")!;
      expect(after).toBe(bridge);
      expect((after as unknown as { __alive?: boolean }).__alive).toBe(true);
    },
  );
});

describe("post-morph repaint and counts", () => {
  let frames: FrameRequestCallback[];
  beforeEach(() => {
    document.head.innerHTML = "";
    document.body.innerHTML = "";
    frames = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    document.documentElement.style.transform = "";
  });

  test("a morph schedules the WKWebView repaint toggle across two frames", () => {
    document.body.innerHTML = `<p id="a">old</p>`;
    applyMorph(`<html><head></head><body><h1 id="a">new</h1></body></html>`);

    expect(frames).toHaveLength(1);
    frames.shift()!(0);
    expect(document.documentElement.style.transform).toBe("translateZ(0)");
    frames.shift()!(0);
    expect(document.documentElement.style.transform).toBe("");
  });

  test("reports element nodes added and removed", () => {
    document.body.innerHTML = `<p id="gone">x</p><div id="keep"><span>k</span></div>`;
    const counts = applyMorph(
      `<html><head></head><body><div id="keep"><span>k</span></div><ul id="new"><li>1</li><li>2</li></ul></body></html>`,
    );
    expect(counts).toEqual({ added: 3, removed: 1 });
  });

  test("a no-op morph reports zero", () => {
    document.body.innerHTML = `<p id="a">x</p>`;
    expect(applyMorph(`<html><head></head><body><p id="a">x</p></body></html>`)).toEqual({ added: 0, removed: 0 });
  });
});

describe("script-change diagnostics", () => {
  const parse = (html: string) =>
    new DOMParser().parseFromString(html, "text/html");

  test("differingScriptKeys names the culprit, and agrees with scriptsDiffer", () => {
    // The verdict alone was undiagnosable in the log: a reload firing on every
    // rebuild of an unedited page read identically to a real theme edit.
    const live = parse(
      `<body><script src="/a.ABC.js"></script><script src="/b.js"></script></body>`,
    );
    const next = parse(
      `<body><script src="/a.DEF.js"></script><script src="/b.js"></script></body>`,
    );
    expect(differingScriptKeys(live, next)).toEqual(["src:/a.DEF.js"]);
    expect(scriptsDiffer(live, next)).toBe(true);
    // Emptiness IS the predicate — the two can never disagree about what tripped.
    expect(differingScriptKeys(live, live)).toEqual([]);
    expect(scriptsDiffer(live, live)).toBe(false);
    // What the bridge actually calls: descriptors, or null to proceed with the morph.
    expect(describeScriptChange(live, next)).toEqual(["src:/a.DEF.js"]);
    expect(describeScriptChange(live, live)).toBeNull();
  });

  test("describeScriptKey bounds an inline key to a loggable length", () => {
    // moss emits a ~5 KB subscribe bundle inline, so the raw key is the whole
    // body. The byte length is what separates two inline scripts sharing a head.
    const body = `window.x=1;${"/* pad */".repeat(200)}`;
    const short = describeScriptKey(`inline:${body}`);
    expect(short).toMatch(new RegExp(`^inline\\[${body.length}B\\]:window\\.x=1;`));
    expect(short.length).toBeLessThan(120);
    // Whitespace is collapsed so a multi-line body stays one log line.
    expect(describeScriptKey("inline:  a\n\n  b  ")).toBe("inline[10B]:a b");
    // An external key is already a path — passed through untouched.
    expect(describeScriptKey("src:/theme/s.ABC.js")).toBe("src:/theme/s.ABC.js");
  });
});

// The bug this stage fixes: a page served by the preview router from a
// ship-transformed generation (the zero-flicker window's frozen `current`)
// used to carry the pageview beacon and the analytics tag, because ship kept
// the script for deploy while only removing the comment marker that used to
// wrap it — leaving nothing for the serve-time strip to find. `next` then
// carried an executable script `live` never had, and the morph guard forced
// a full reload. The fix keys the strip on an element attribute ship leaves
// alone, so no response the preview serves carries the script either way.
//
// The fixtures below are generated by a Rust test
// (`ops::serve::iframe_bridge::tests::deploy_only_fixture_matches_the_real_emitter`)
// from the real emitter and the real ship transform — not hand-written here:
// a test that builds the very markup it then checks passes whether or not
// the real emitter is right, and proves nothing. Regenerate with
// `DEPLOY_ONLY_FIXTURES=overwrite cargo test -p moss-build --lib ops::serve::iframe_bridge::tests::deploy_only_fixture_matches_the_real_emitter`.
describe("deploy-only scripts never cause a live/next diff (real emitted markup)", () => {
  const FIXTURES_DIR = resolve(__dirname, "fixtures");
  const LIVE_PATH = resolve(FIXTURES_DIR, "deploy-only-live.html");
  const NEXT_PATH = resolve(FIXTURES_DIR, "deploy-only-next.html");
  const fixturesExist = existsSync(LIVE_PATH) && existsSync(NEXT_PATH);

  if (!fixturesExist) {
    // eslint-disable-next-line no-console
    console.warn(
      `[iframe-bridge-morph] Skipping deploy-only fixture test: ${LIVE_PATH} not found. Run ` +
        "\`cargo test -p moss-build --lib ops::serve::iframe_bridge::tests::deploy_only_fixture_matches_the_real_emitter\`.",
    );
  }

  it.runIf(fixturesExist)(
    "next and live do not differ in script keys — live: staging, next: a ship-transformed generation",
    () => {
      const parse = (html: string) => new DOMParser().parseFromString(html, "text/html");
      const live = parse(readFileSync(LIVE_PATH, "utf8"));
      const next = parse(readFileSync(NEXT_PATH, "utf8"));

      // Precondition: the fixtures actually carry the theme script (proving
      // the strip leaves ordinary site scripts alone) and neither carries
      // the beacon/analytics — otherwise this test would pass for the wrong
      // reason (an empty page trivially has no diff).
      expect(live.querySelector('script[src="/theme.abc123.js"]')).not.toBeNull();
      expect(live.body.innerHTML + live.head.innerHTML).not.toMatch(/goatcounter|beacon/);
      expect(next.body.innerHTML + next.head.innerHTML).not.toMatch(/goatcounter|beacon/);

      expect(differingScriptKeys(live, next)).toEqual([]);
      expect(scriptsDiffer(live, next)).toBe(false);
    },
  );
});

describe("scriptsDiffer (script-change → reload guard)", () => {
  const parse = (html: string) =>
    new DOMParser().parseFromString(html, "text/html");

  test("identical scripts → no change (a content-only edit stays a morph)", () => {
    const a = parse(`<body><p>x</p><script src="/theme/s.ABC.js"></script></body>`);
    const b = parse(`<body><p>y</p><script src="/theme/s.ABC.js"></script></body>`);
    expect(scriptsDiffer(a, b)).toBe(false);
  });

  test("a changed content-hash src → changed (force a reload)", () => {
    const a = parse(`<body><script src="/theme/s.ABC.js"></script></body>`);
    const b = parse(`<body><script src="/theme/s.DEF.js"></script></body>`);
    expect(scriptsDiffer(a, b)).toBe(true);
  });

  test("a genuinely new served script → changed", () => {
    const before = parse(`<body><script src="/a.js"></script></body>`);
    const after = parse(
      `<body><script src="/a.js"></script><script src="/b.js"></script></body>`,
    );
    expect(scriptsDiffer(before, after)).toBe(true);
  });

  test("a REMOVED served script → not flagged (its run code is harmless; clears on next reload)", () => {
    const before = parse(
      `<body><script src="/a.js"></script><script src="/b.js"></script></body>`,
    );
    const after = parse(`<body><script src="/a.js"></script></body>`);
    expect(scriptsDiffer(before, after)).toBe(false);
  });

  test("a changed inline (executable) script → changed", () => {
    const a = parse(`<body><script>window.x=1</script></body>`);
    const b = parse(`<body><script>window.x=2</script></body>`);
    expect(scriptsDiffer(a, b)).toBe(true);
  });

  test("a changed non-executable data block (JSON-LD) → NOT a reload", () => {
    // moss emits <script type="application/ld+json"> carrying title/description/
    // date; editing the title changes its text every build. It is DATA, not
    // code — a morph updates it in place. Reloading here would defeat the morph
    // on the most common edits.
    const a = parse(
      `<body><script type="application/ld+json">{"name":"Old"}</script></body>`,
    );
    const b = parse(
      `<body><script type="application/ld+json">{"name":"New"}</script></body>`,
    );
    expect(scriptsDiffer(a, b)).toBe(false);
  });

  test("a runtime-injected script (in live, never served) → NOT a reload storm", () => {
    // A theme may document.createElement('script') for analytics/embeds — in the
    // LIVE doc but never in served bytes. An ordered/length diff would reload on
    // every morph; the subset check ignores live-only scripts.
    const live = parse(
      `<body><script src="/theme.ABC.js"></script><script src="/analytics.js"></script></body>`,
    );
    const served = parse(`<body><script src="/theme.ABC.js"></script></body>`);
    expect(scriptsDiffer(live, served)).toBe(false);
    // …yet a real theme edit is still caught even with an injected script present.
    const servedEdited = parse(`<body><script src="/theme.DEF.js"></script></body>`);
    expect(scriptsDiffer(live, servedEdited)).toBe(true);
  });

  test("permanent (bridge) scripts are excluded — never a change", () => {
    // The bridge <script> is [data-moss-permanent]; even if its inline body
    // differed between the live doc and the served page, it must not force a
    // reload (it is moss-managed, not site content).
    const a = parse(
      `<body><script id="moss-bridge" data-moss-permanent>A</script></body>`,
    );
    const b = parse(
      `<body><script id="moss-bridge" data-moss-permanent>B-different</script></body>`,
    );
    expect(scriptsDiffer(a, b)).toBe(false);
  });
});

describe("iframe-bridge morph handler (shipped bundle regression)", () => {
  if (!bundleExists) {
    // eslint-disable-next-line no-console
    console.warn(
      `[iframe-bridge-morph] Skipping bundle regression test: ${BUNDLE_PATH} not found. Run \`pnpm run frontend:build\` to generate it.`,
    );
  }

  it.runIf(bundleExists)("bundle carries the morph + keystone shape", () => {
    const src = readFileSync(BUNDLE_PATH, "utf8");
    // Morph message protocol.
    expect(src).toContain("moss-morph-applied");
    expect(src).toContain("moss-morph-failed");
    // Post-morph re-init hook: an in-document CustomEvent (distinct from the
    // cross-frame postMessage protocol above) so site scripts like theme.ts
    // can re-scan for interactive markup that idiomorph just created fresh
    // (e.g. the font panel appearing for the first time after `date:`
    // frontmatter is added mid-session — see theme-post-morph-reinit.test.ts).
    expect(src).toContain("moss-morph-patched");
    // Keystone markers: the permanent-node veto + the init-count probe.
    expect(src).toContain("data-moss-permanent");
    expect(src).toContain("__bridgeInitCount");
    // Fix #1: a changed site <script> forces a full reload rather than a silent
    // no-op morph (idiomorph reuses matched <script> nodes → no re-exec). The
    // bridge posts moss-morph-failed with this marker so the shell reloads.
    // (No bundle marker for Fix #2's beforeNodeRemoved veto: idiomorph ships its
    // own default `beforeNodeRemoved` key, so a substring check can't tell ours
    // apart — the local-harness "overlay survives" test guards that behavior.)
    expect(src).toContain("script-changed");
    // WebKit-safe shape: idiomorph is invoked with an explicit `morphStyle`
    // option (the head/body innerHTML morph), not a bare documentElement morph.
    // `morphStyle` is a specific idiomorph option key (survives minification),
    // so this is a sharper guard than a bare "innerHTML" substring would be.
    expect(src).toContain("morphStyle");
    // <details open> veto: the beforeAttributeUpdated callback must be present
    // to prevent user-opened state from being wiped on every morph.
    // "DETAILS" is a safe substring — esbuild minifies but doesn't rename
    // string literals; the tagName comparison always uses the uppercase form.
    expect(src).toContain("DETAILS");
    // idiomorph createNode patch: id-bearing nodes are recreated via
    // createElementNS keyed on `.localName` (correct case in every namespace),
    // NOT `.tagName` (uppercase for HTML → collapses type-selector layout).
    // Scope the negative check to the createElementNS call — idiomorph uses
    // `.tagName` legitimately elsewhere (id-set tag comparisons).
    expect(src).toMatch(/createElementNS\([^)]*\.localName\)/);
    expect(src).not.toMatch(/createElementNS\([^)]*\.tagName\)/);
  });

  it.runIf(bundleExists)("bundle carries the 404-marker + retry reporting", () => {
    const src = readFileSync(BUNDLE_PATH, "utf8");
    // The shell reads this server-stamped marker to detect the synthetic 404
    // and retry a rename that raced the generation swap (preview-actions.ts
    // `decideRenameRetry`). If this is missing, the bundle is stale — re-run
    // `node scripts/build-backend-scripts.mjs`.
    expect(src).toContain("moss-not-found");
    // notifyNavigation must report the notFound flag to the parent.
    expect(src).toContain("notFound");
  });
});

/**
 * A page in a frame with the shipped bridge ready to `start()`. The shell's
 * preview frame is named `moss-preview`; `underFrame` puts the shell itself in
 * a frame, as the browser editor does, so the page's parent is not the top window.
 */
async function framedPage(html: string, { name = "moss-preview", underFrame = false, dark = false } = {}) {
  const { JSDOM } = await import("jsdom");
  const dom = new JSDOM(html, { url: "http://localhost/page/", runScripts: "outside-only", pretendToBeVisual: true });
  const w = dom.window;
  const replies: any[] = [];
  const parent = { postMessage: (message: unknown) => replies.push(message) };
  dom.reconfigure({ windowTop: underFrame ? {} : parent });
  Object.defineProperty(w, "parent", { value: parent });
  w.name = name;
  w.matchMedia = () => ({ matches: dark, addEventListener() {}, removeEventListener() {} }) as any;
  (w as any).ResizeObserver = class { observe() {} disconnect() {} };
  (w as any).IntersectionObserver = class { observe() {} disconnect() {} };
  w.HTMLCanvasElement.prototype.getContext = () => null;
  w.document.elementFromPoint = () => null;
  return { w, replies, start: () => w.eval(readFileSync(BUNDLE_PATH, "utf8")) };
}

describe.runIf(bundleExists)("shipped bridge finds the shell by its preview frame's name", () => {
  const types = (replies: any[]) => replies.map((r) => r?.type);

  it.each([
    ["the desktop shell, the top window", false],
    ["the browser editor, whose shell is a frame", true],
  ])("in %s it asks for the theme, reports the page colour and marks the page", async (_, underFrame) => {
    const { w, replies, start } = await framedPage("<html><head></head><body><p>x</p></body></html>", { underFrame });
    try {
      start();
      expect(types(replies)).toEqual(expect.arrayContaining(["moss-theme-request", "moss-page-color"]));
      expect(w.document.documentElement.classList.contains("moss-shell-frame")).toBe(true);
    } finally { w.close(); }
  });

  it.each([
    ["a site's own iframe inside the preview", "embed", true],
    ["an unnamed frame directly under the top window", "", false],
  ])("%s talks to no shell and drops a leaked frame class", async (_, name, underFrame) => {
    const { w, replies, start } = await framedPage('<html class="moss-shell-frame"><head></head><body><p>x</p></body></html>', { name, underFrame });
    try {
      start();
      expect(types(replies)).not.toContain("moss-theme-request");
      expect(types(replies)).not.toContain("moss-page-color");
      expect(w.document.documentElement.classList.contains("moss-shell-frame")).toBe(false);
    } finally { w.close(); }
  });
});

// Drive the shipped handler rather than mirroring its acknowledgement logic.
describe("shipped morph failure correlation", () => {
  it("a slow response cannot replace a newer edit", async () => {
    const { w, start, replies } = await framedPage("<html><body>before</body></html>");
    let finish!: () => void;
    const fetch = vi.fn().mockImplementationOnce(() => new Promise(resolve => {
      finish = () => resolve({ ok: true, text: async () => "<body>older</body>" });
    })).mockResolvedValue({ ok: true, text: async () => "<body>newer</body>" });
    w.fetch = fetch;
    const send = (gen: number) => w.dispatchEvent(new w.MessageEvent("message", { source: w.parent, data: { type: "moss-morph", gen } }));
    try {
      start();
      send(1);
      await vi.waitFor(() => expect(fetch).toHaveBeenCalledOnce());
      send(2);
      await vi.waitFor(() => expect(replies).toContainEqual(expect.objectContaining({ gen: 2, type: "moss-morph-applied" })));
      finish();
      await new Promise(resolve => setTimeout(resolve, 0));
      expect(w.document.body.textContent).toBe("newer");
    } finally { w.close(); }
  });

  it("ignores morph requests from another frame", async () => {
    const { w, start } = await framedPage("<html><body></body></html>");
    const fetch = vi.fn().mockResolvedValue({ ok: false, status: 404 });
    w.fetch = fetch;
    try {
      start();
      w.dispatchEvent(new w.MessageEvent("message", { source: w, data: { type: "moss-morph", gen: 9 } }));
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(fetch).not.toHaveBeenCalled();
    } finally { w.close(); }
  });

  it("the hidden copy starts no bridge", async () => {
    const { w, start } = await framedPage("<html><body></body></html>");
    const frame = w.document.createElement("iframe");
    frame.setAttribute("data-moss-scripted-load", "");
    Object.defineProperty(w, "frameElement", { value: frame });
    try {
      start();
      expect("__bridgeInitCount" in w).toBe(false);
    } finally { w.close(); }
  });

  it.each(["script-change", "fetch-error"])("echoes the request generation on %s", async (failure) => {
    const { w, replies, start } = await framedPage('<!doctype html><html><head><script src="/_moss/js/old.js"></script></head><body></body></html>');
    (w as any).fetch = async () => failure === "fetch-error"
      ? { ok: false, status: 404 }
      : { ok: true, text: async () => '<html><head><script src="/_moss/js/new.js"></script></head><body></body></html>' };
    try {
      start();
      w.dispatchEvent(new w.MessageEvent("message", { source: w.parent, data: { type: "moss-morph", gen: 42 } }));
      for (let i = 0; i < 12; i++) await Promise.resolve();
      expect(replies).toContainEqual(expect.objectContaining({ type: "moss-morph-failed", gen: 42 }));
    } finally { w.close(); }
  });
});

// What a theme's script drew (a map) must not vanish while the frame it hid comes back.
describe("shipped morph on a page that runs the site's own script", () => {
  const page = (script: string) => `<html><head></head><body><main><div class="frame" hidden></div></main>${script.startsWith("<") ? script : `<script src="${script}"></script>`}</body></html>`;
  const morph = async (src: string, body = "draw();") => {
    const { w, replies, start } = await framedPage(page(src));
    let fetches = 0;
    // The page is fetched for a morph; a script is read to see whether it does anything.
    (w as any).fetch = async (url: string) => (/\.js$/.test(url) ? { ok: true, text: async () => body } : (fetches++, { ok: true, text: async () => page(src) }));
    start();
    w.document.querySelector("main")!.append(Object.assign(w.document.createElement("figure"), { className: "drawn" }));
    w.dispatchEvent(new w.MessageEvent("message", { source: w.parent, data: { type: "moss-morph", gen: 9 } }));
    await vi.waitFor(() => expect(replies.some((r) => r?.gen === 9)).toBe(true));
    return { w, fetches, reply: replies.find((r) => r?.gen === 9) };
  };

  it("an old load timing out during a newer script probe cannot rule out the page", async () => {
    const { w, replies, start } = await framedPage(page("/theme.js"));
    Object.assign(w, { __mossWatch: { mutationObservers: 0 } });
    let probeHangs = false;
    (w as any).fetch = async () => (probeHangs ? new Promise(() => {}) : { ok: true, text: async () => "draw();" });
    const send = (gen: number) => w.dispatchEvent(new w.MessageEvent("message", { source: w.parent, data: { type: "moss-morph", gen } }));
    try {
      start();
      const copy = () => w.document.querySelector("iframe[data-moss-scripted-load]");
      // Only its answer to a morph says the page has settled, so ask until it begins the hidden load.
      let old = 0;
      await vi.waitFor(() => {
        if (!copy()) send(++old);
        expect(copy()).not.toBeNull();
      }, { timeout: 10_000 });
      probeHangs = true;
      send(old + 1);
      await vi.waitFor(() => expect(copy()).toBeNull(), { timeout: 10_000 });
      expect(w.sessionStorage.getItem("moss-morph-ruled:src:/theme.js")).toBeNull();
      expect(replies.some(r => r.gen === old)).toBe(false);
    } finally { w.close(); }
  }, 25_000);

  it("morphs a page whose theme script is only a comment", async () => {
    const { w, reply } = await morph("/_moss/theme/script.0a1b.js", "/* This site needs no script. */\n");
    try {
      expect(reply?.type).toBe("moss-morph-applied");
    } finally { w.close(); }
  });

  it.each(["/_moss/theme/script.0a1b.js", "/notes/essay.js"])("reloads rather than erase what %s drew", async (src) => {
    const { w, fetches, reply } = await morph(src);
    try {
      expect(fetches).toBe(0);
      expect(reply).toEqual(expect.objectContaining({ type: "moss-morph-declined", detail: `not-settled src:${src}` }));
      expect(w.document.querySelector("figure.drawn")).not.toBeNull();
      expect(w.document.querySelector(".frame")!.hasAttribute("hidden")).toBe(true);
    } finally { w.close(); }
  });

  it.each([
    ["moss's own script", "/_moss/js/theme.0a1b.js"],
    ["a cross-origin tag", "https://stats.example.com/tag.js"],
    ["an inline script", "<script>window.x = 1;</script>"],
  ])("still morphs a page whose only script is %s", async (_, script) => {
    const { w, reply } = await morph(script);
    try {
      expect(reply?.type).toBe("moss-morph-applied");
    } finally { w.close(); }
  });
});

describe("shipped morph color scheme policy", () => {
  it.each(["light", "dark"])("keeps fixed %s → auto → fixed across rebuilds", async (fixed) => {
    const opposite = fixed === "light" ? "dark" : "light";
    const page = (scheme: string | null) => `<html${scheme ? ` data-moss-color-scheme="${scheme}" data-theme="${scheme}" style="color-scheme: ${scheme}"` : ""}><head></head><body><p>content</p></body></html>`;
    const { w, replies, start } = await framedPage(page(fixed), { dark: opposite === "dark" });
    let next = page(fixed);
    (w as any).fetch = async () => ({ ok: true, text: async () => next });
    const send = (data: unknown) => w.dispatchEvent(new w.MessageEvent("message", { source: w.parent, data }));
    try {
      w.localStorage.setItem("moss-theme", opposite);
      start();
      send({ type: "moss-set-theme", theme: opposite });
      const root = w.document.documentElement;
      expect(root.getAttribute("data-theme")).toBe(fixed);
      for (const [gen, scheme] of [fixed, null, fixed].entries()) {
        next = page(scheme);
        send({ type: "moss-morph", gen });
        await vi.waitFor(() => expect(replies).toContainEqual(expect.objectContaining({ type: "moss-morph-applied", gen })));
        expect(root.getAttribute("data-moss-color-scheme")).toBe(scheme);
        expect(root.getAttribute("data-theme")).toBe(scheme ?? opposite);
        expect(root.style.colorScheme).toBe(scheme ?? "");
        send({ type: "moss-set-theme", theme: opposite });
        expect(root.getAttribute("data-theme")).toBe(scheme ?? opposite);
        expect(w.localStorage.getItem("moss-theme")).toBe(opposite);
      }
      expect(replies).not.toContainEqual(expect.objectContaining({ type: "moss-morph-failed" }));
    } finally { w.close(); }
  });
});

describe("shipped morph with focus inside the page", () => {
  const page = (main: string) => `<html><head></head><body><header><a href="#main-content">Skip</a></header><main id="main-content" tabindex="-1">${main}</main><footer>f</footer></body></html>`;
  const before = page(`<h2 id="intro" tabindex="-1">Intro</h2><p>one</p><p>two</p><input id="q">`);
  const after = page(`<h2 id="intro" tabindex="-1">Intro, edited</h2><p>one</p><p>two, edited</p><p>three</p><input id="q">`);

  async function morphWithFocus(focus: (d: Document) => void) {
    const { w, replies, start } = await framedPage(before);
    (w as any).fetch = async () => ({ ok: true, text: async () => after });
    const scrolled = vi.fn();
    w.scrollTo = scrolled;
    w.Element.prototype.scrollIntoView = scrolled;
    start();
    focus(w.document);
    w.dispatchEvent(new w.MessageEvent("message", { source: w.parent, data: { type: "moss-morph", gen: 1 } }));
    await vi.waitFor(() => expect(replies).toContainEqual(expect.objectContaining({ type: "moss-morph-applied", gen: 1 })));
    return { d: w.document, scrolled, close: () => w.close() };
  }

  it.runIf(bundleExists)("applies the edit while <main tabindex=-1> holds focus, and focus stays without a scroll", async () => {
    const { d, scrolled, close } = await morphWithFocus((d) => d.getElementById("main-content")!.focus());
    try {
      expect(Array.from(d.querySelectorAll("main p"), (p) => p.textContent)).toEqual(["one", "two, edited", "three"]);
      expect(d.activeElement?.id).toBe("main-content");
      expect(scrolled).not.toHaveBeenCalled();
    } finally { close(); }
  });

  it.runIf(bundleExists)("a focused anchor target takes its own new text", async () => {
    const { d, close } = await morphWithFocus((d) => d.getElementById("intro")!.focus());
    try {
      expect(d.getElementById("intro")!.textContent).toBe("Intro, edited");
      expect(d.activeElement?.id).toBe("intro");
    } finally { close(); }
  });

  it.runIf(bundleExists)("a focused input keeps its typed value, focus and caret while the text around it changes", async () => {
    const { d, close } = await morphWithFocus((d) => {
      const q = d.getElementById("q") as HTMLInputElement;
      q.focus();
      q.value = "typed";
      q.setSelectionRange(2, 2);
    });
    try {
      const q = d.getElementById("q") as HTMLInputElement;
      expect(d.querySelector("main p:nth-of-type(2)")!.textContent).toBe("two, edited");
      expect(d.activeElement).toBe(q);
      expect(q.value).toBe("typed");
      expect([q.selectionStart, q.selectionEnd]).toEqual([2, 2]);
    } finally { close(); }
  });
});

describe.runIf(bundleExists)("shipped bridge answers in the page's own lines and elements", () => {
  const PAGE_HTML =
    '<html><head></head><body><h1 data-source-line="1">Title</h1>' +
    '<div data-source-file="notes/part.md" data-source-host="4"><p data-source-line="3"><img id="theirs"></p></div>' +
    '<p data-source-line="6"><img id="ours"></p></body></html>';

  async function ask(method: string, ...args: unknown[]) {
    const { w, replies, start } = await framedPage(PAGE_HTML);
    start();
    w.dispatchEvent(new w.MessageEvent("message", { data: { type: "moss-rpc-call", id: 1, method, args } }));
    const reply = replies.find((r) => r?.type === "moss-rpc-result" && r.id === 1);
    return { w, reply };
  }

  it("a line of the page is not matched by an embedded block that has the same line in its own file", async () => {
    const { w, reply } = await ask("scrollToSourceLine", 3, false, false, false);
    try { expect(reply).toMatchObject({ result: 1, error: undefined }); } finally { w.close(); }
  });

  it("a selector with the page's file argument finds and restyles only the page's own element", async () => {
    const found = await ask("document.querySelector", "img", null);
    try { expect(found.reply.result.attributes.id).toBe("ours"); } finally { found.w.close(); }
    const styled = await ask("element.setStyle", "img", "object-position", "10% 20%", null);
    try {
      expect(styled.w.document.getElementById("ours")!.style.objectPosition).toBe("10% 20%");
      expect(styled.w.document.getElementById("theirs")!.style.objectPosition).toBe("");
    } finally { styled.w.close(); }
  });
});
