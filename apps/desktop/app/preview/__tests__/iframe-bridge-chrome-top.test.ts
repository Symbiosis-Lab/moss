/**
 * Tests for the chrome-clearance class toggle in iframe-bridge.ts.
 *
 * The `moss-shell-frame` class on `<html>` triggers `body { padding-top:
 * 48px }` (in `site.css`) so preview content sits below the floating
 * titlebar pill. The class is applied via TWO cooperating mechanisms
 * (see `iframe_bridge.rs::build_style_tag` doc comment for the full
 * design):
 *
 *   1. Server-side injection (PRIMARY, no flash). Triggered by the
 *      `__moss_shell` query param the shell stamps on iframe URLs (see
 *      `node_modules/@symbiosis-lab/moss-ui/src/ui/preview/shell-marker.ts`). Tested in Rust tests
 *      under `crates/moss-build/src/ops/serve/iframe_bridge_tests.rs`.
 *   2. Runtime topology check (DEFENSE-IN-DEPTH). The bridge script
 *      reconciles the class with `window.name === "moss-preview"`:
 *        - shell-mounted but no class (marker lost): ADD the class.
 *        - nested iframe but class present (marker leaked): REMOVE the class.
 *      Tested below.
 *
 * These topology × initial-class-state combinations must stay distinct:
 *   - Shell, no class (marker-loss recovery): ADD.
 *   - Shell, class present (server already added): leave alone.
 *   - Nested iframe, no class (steady state): leave alone.
 *   - Nested iframe, class present (defensive removal): REMOVE.
 *   - Top frame: never add (real browser visit).
 *
 * We verify by:
 *   (a) running a local harness that mirrors the bridge's reconciliation
 *       logic against synthesized window relationships, and
 *   (b) asserting the shipped, minified bundle contains the discriminating
 *       expressions so the behavior can't regress silently.
 */
import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { crateDir } from "../../../../../scripts/asset-aliases.mjs";

const BUNDLE_PATH = join(crateDir("moss-build"), "src/ops/serve/js/iframe-bridge.js");

/**
 * Mirrors the reconciliation logic at the top of iframe-bridge.ts's IIFE.
 * Returns the final class-presence state.
 *
 *   - shell-mounted (window.name === "moss-preview"), no class → add.
 *   - shell-mounted, class already present → leave (no-op).
 *   - nested (window.name !== "moss-preview"), class present → remove.
 *   - nested, no class → leave (no-op).
 *   - top frame → leave (no-op; real browser visits never run the bridge,
 *     but the guard must hold under test too).
 */
function reconcileShellFrame(win: {
  self: object;
  top: object | null;
  name: string;
  doc: { root: { classes: Set<string> } };
}): boolean {
  const isShellMounted =
    win !== (win.top as unknown) && win.name === "moss-preview";
  const hasClass = win.doc.root.classes.has("moss-shell-frame");
  if (isShellMounted && !hasClass) {
    win.doc.root.classes.add("moss-shell-frame");
  } else if (!isShellMounted && hasClass) {
    win.doc.root.classes.delete("moss-shell-frame");
  }
  return win.doc.root.classes.has("moss-shell-frame");
}

function makeWin(opts: {
  isTop: boolean;
  isPreview: boolean;
  initialClass?: boolean;
}) {
  const root = { classes: new Set<string>() };
  if (opts.initialClass) root.classes.add("moss-shell-frame");
  const win: any = { doc: { root } };
  const top = opts.isTop ? win : { __label: "top" };
  win.self = win;
  win.top = top;
  win.name = opts.isPreview ? "moss-preview" : "";
  return win;
}

describe("iframe-bridge moss-shell-frame reconciliation", () => {
  // ----- Shell-mounted (preview iframe, direct child of shell) -----

  it("ADDS the class on shell-mounted preview when server didn't add it (marker-loss recovery)", () => {
    // This is the case-2a path: user-page JS did `window.location = "/foo"`,
    // bypassing the bridge's link interceptor that propagates the marker.
    // The new request lacked `__moss_shell=1` so the server didn't inject
    // the class. The bridge recovers by adding the class at runtime.
    const win = makeWin({ isTop: false, isPreview: true, initialClass: false });
    expect(reconcileShellFrame(win)).toBe(true);
  });

  it("LEAVES the class alone on shell-mounted preview when server already added it", () => {
    // The expected steady-state path: shell stamped `__moss_shell=1`, server
    // injected the class, bridge runs and finds nothing to do.
    const win = makeWin({ isTop: false, isPreview: true, initialClass: true });
    expect(reconcileShellFrame(win)).toBe(true);
  });

  // ----- Nested iframe (e.g. a p5 sketch inside an embed card) -----

  it("does NOT add the class to nested cover/embed iframes (steady state)", () => {
    // The expected steady-state path: nested iframe URL never carried the
    // marker (bridge can't intercept browser-initiated <iframe src> loads),
    // so server never added the class, and topology check confirms no add.
    const win = makeWin({ isTop: false, isPreview: false, initialClass: false });
    expect(reconcileShellFrame(win)).toBe(false);
  });

  it("REMOVES the class from nested iframes if it leaked from server (defensive)", () => {
    // Defense-in-depth case 2b: if somehow the marker leaked into a nested
    // URL (shouldn't happen — propagation is link-only — but be defensive),
    // we'd see the server-injected class on a nested iframe document. The
    // topology check fails and the bridge removes the class so chrome
    // geometry doesn't leak in. This protects the invariant that motivated
    // the original topology check (a p5 sketch embedded in a page).
    const win = makeWin({ isTop: false, isPreview: false, initialClass: true });
    expect(reconcileShellFrame(win)).toBe(false);
  });

  // ----- Top frame (real browser visit) -----

  it("does NOT add the class at the top frame (real browser visit)", () => {
    // In a real browser the bridge usually doesn't run at all (no moss server
    // to inject it), but if a top-level page somehow loaded the bundle, the
    // reconciliation still leaves the class off.
    const win = makeWin({ isTop: true, isPreview: true, initialClass: false });
    expect(reconcileShellFrame(win)).toBe(false);
  });

  // ----- Bundle regression assertions -----

  it(
    "shipped bundle contains the topology check (catches operator flips)",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf-8");
      // Asserts the conjunction `window !== window.top && window.name === "moss-preview"`
      // survives minification with the correct operators. A flipped `===` to `!==`
      // or `&&` to `||` would let nested frames also get the class,
      // re-introducing the chrome-leak bug class.
      expect(bundle).toMatch(
        /window\s*!==\s*window\.top[^;{}]{0,80}window\.name\s*===\s*["']moss-preview["']/
      );
      // The class name must appear literally so a refactor that misspells it
      // fails this test rather than silently ungating CSS.
      expect(bundle).toMatch(/moss-shell-frame/);
      // Stale-bundle guard: the old --moss-chrome-top variable scheme must NOT
      // appear in the shipped bundle.
      expect(bundle).not.toMatch(/--moss-chrome-top/);
    }
  );

  it(
    "shipped bundle contains both add AND remove paths (catches accidental removal-path drop)",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf-8");
      // The defense-in-depth removal path is what protects nested iframes
      // from a leaked marker. Without it, a regression in shell-side
      // marker scoping could re-introduce the chrome-leak bug.
      expect(bundle).toMatch(/classList\.add\(["']moss-shell-frame["']\)/);
      expect(bundle).toMatch(/classList\.remove\(["']moss-shell-frame["']\)/);
    }
  );

  it(
    "shipped bundle propagates `__moss_shell` marker on internal navigation",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf-8");
      // The link-click interceptor must re-stamp the marker so subsequent
      // navigations also avoid the first-paint flash. If this assertion
      // fails, every link click in the preview would re-trigger the flash.
      expect(bundle).toMatch(/__moss_shell/);
    }
  );
});

// ============================================================
// site.css carries NO chrome clearance at all.
//
// The document must not pad itself for the floating titlebar: that makes the
// served document differ from a real web visit, and every new surface has to
// re-learn the chrome height.
//
// The shell now insets `#moss-preview-iframe` below the chrome, subtracting the
// titlebar height ONCE, geometrically. These tests assert the ABSENCE of the old
// rules: reintroducing either one would double the offset and reopen the family.
// ============================================================
describe("site.css carries no shell-only chrome clearance", () => {
  const siteCssPath = join(crateDir("moss-build"), "src/assets/css/site.css");

  it(
    "shipped bundle still handles moss-set-device-mode",
    () => {
      const bundle = readFileSync(BUNDLE_PATH, "utf-8");
      // The device-mode channel is now inert for clearance (no CSS consumes
      // `moss-mobile-frame`), but the protocol is retained so this change stays
      // revertable.
      expect(bundle).toMatch(/moss-set-device-mode/);
    }
  );

  it("defines no .moss-shell-frame body padding", () => {
    const css = readFileSync(siteCssPath, "utf-8");
    expect(css).not.toMatch(/\.moss-shell-frame[^{]*\bbody\s*\{[^}]*padding-top/);
  });

  it("defines no rules for the shell-only classes at all", () => {
    const css = readFileSync(siteCssPath, "utf-8");
    // Strip comments first — the explanatory comment naming these classes is
    // intentional and must not be mistaken for a rule.
    const withoutComments = css.replace(/\/\*[\s\S]*?\*\//g, "");
    expect(withoutComments).not.toMatch(/\.moss-shell-frame/);
    expect(withoutComments).not.toMatch(/\.moss-mobile-frame/);
  });
});
