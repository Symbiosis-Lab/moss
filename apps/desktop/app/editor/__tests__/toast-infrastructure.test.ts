import { packageDir } from "../../../../../scripts/asset-aliases.mjs";
import { describe, it, expect, beforeAll } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


/**
 * Regression coverage for the toast-infrastructure fix: the
 * action-panel webview (editor.html/editor.css) silently dropped every
 * showToast()/showAck() call because it had no #moss-toast-container and no
 * toast CSS at all — the calls fired but rendered nothing (Tauri webviews
 * are isolated origins with no shared DOM). Existing jsdom tests couldn't
 * catch this class of bug because they mock toast-manager wholesale, so
 * these tests read the raw file source instead — the same pattern used by
 * ../../styles/__tests__/seam-dot-position.test.ts for CSS invariants that
 * a jsdom render can't observe (string/text lock, not a paint check).
 */

describe("editor.html contains the toast container", () => {
  it('has <div id="moss-toast-container">', () => {
    const html = readFileSync(resolve(__dirname, "../editor.html"), "utf8");
    expect(html).toContain('id="moss-toast-container"');
  });
});

/**
 * Toast CSS is single-sourced. Three webviews would otherwise keep
 * three hand-synced copies of the toast rules, guarded by a "KEEP IN SYNC"
 * comment and a selector-parity version of this test — an honor system that
 * let the copies drift and let the launcher ship a collapsed layout. All rules now live in ONE file, styles/shared/toast.css, and
 * every webview stylesheet @imports it. These tests lock that arrangement:
 * a toast rule reappearing in a per-webview stylesheet is a regression even
 * if it happens to match, because it will drift again.
 *
 * (The toast GEOMETRY itself — the collapse-proof grid — is locked by real
 * browser measurement in tests/render-gates/app/toast-layout.spec.ts,
 * `pnpm run test:toast-layout`; jsdom cannot see layout.)
 */
describe("toast CSS is single-sourced in styles/shared/toast.css", () => {
  let editorCss = "";
  let launcherCss = "";
  let styleCss = "";
  let toastCss = "";

  beforeAll(() => {
    editorCss = readFileSync(UI + "/editor/editor.css", "utf8");
    launcherCss = readFileSync(resolve(__dirname, "../../launcher/launcher.css"), "utf8");
    styleCss = readFileSync(UI + "/style.css", "utf8");
    toastCss = readFileSync(UI + "/styles/shared/toast.css", "utf8");
  });

  it("every webview stylesheet imports the shared toast.css", () => {
    expect(styleCss).toContain('@import "./styles/shared/toast.css";');
    expect(launcherCss).toContain('@import "@symbiosis-lab/moss-ui/ui/styles/shared/toast.css";');
    expect(editorCss).toContain('@import "../styles/shared/toast.css";');
  });

  it("no webview stylesheet declares toast rules of its own", () => {
    // A `.moss-toast…` SELECTOR (not a mention in a comment or a var usage)
    // outside toast.css means the duplication is creeping back.
    const declaresToastRule = /^[^\n/*]*\.moss-toast[^{}\n]*\{/m;
    for (const [name, css] of [
      ["editor.css", editorCss],
      ["launcher.css", launcherCss],
      ["style.css", styleCss],
    ] as const) {
      expect(declaresToastRule.test(css), `${name} re-declares a .moss-toast rule`).toBe(false);
    }
    // The toast keyframes also live only in toast.css.
    for (const css of [editorCss, launcherCss, styleCss]) {
      expect(css).not.toContain("@keyframes moss-toast-slide-in");
      expect(css).not.toContain("@keyframes moss-toast-fade-out");
    }
  });

  it("the shell keeps ONLY its container-position override", () => {
    // Multi-pane centering math is the one legitimate per-webview toast rule:
    // the shell centers the shelf over the preview area, not the window.
    const overrides = styleCss.match(/#moss-toast-container\s*\{[^}]*\}/g) ?? [];
    expect(overrides).toHaveLength(1);
    expect(overrides[0]).toMatch(/left:\s*calc\(var\(--action-panel-width\)/);
    expect(overrides[0]).toMatch(/transition:\s*left\s+0\.2s\s+ease/);
    // …and nothing but position concerns inside it.
    expect(overrides[0]).not.toMatch(/display|padding|background|grid/);
    // Single-pane webviews take the shared 50% centering verbatim.
    expect(launcherCss).not.toContain("#moss-toast-container");
    expect(editorCss).not.toContain("#moss-toast-container");
  });

  it("the shared file carries the full locked-grid rule set", () => {
    // Sanity that the move actually landed: the collapse-proof grid…
    expect(toastCss).toMatch(/\.moss-toast\s*\{[^}]*grid-template-columns:\s*auto minmax\(0, 1fr\) auto/s);
    // …with actions and progress on their own rows below the message…
    expect(toastCss).toMatch(/\.moss-toast-actions\s*\{[^}]*grid-row:\s*2/s);
    expect(toastCss).toMatch(/\.moss-toast-progress\s*\{[^}]*grid-row:\s*3/s);
    // …and the full selector complement (container, variants, icon, message,
    // actions, close, progress, keyframes).
    for (const needle of [
      "#moss-toast-container {",
      ".moss-toast.success {",
      ".moss-toast-icon {",
      ".moss-toast-message {",
      ".moss-toast-action {",
      ".moss-toast-close {",
      ".moss-progress-bar-track {",
      "@keyframes moss-toast-slide-in",
      "@keyframes moss-toast-fade-out",
    ]) {
      expect(toastCss).toContain(needle);
    }
  });
});
