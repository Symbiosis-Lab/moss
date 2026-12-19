/**
 * Preview shell window drag — allowlist model (data-tauri-drag-region).
 *
 * A `-webkit-app-region: drag` shell titlebar with ~10
 * `no-drag` carve-outs AND a JS `startDragging` mousedown handler. That denylist
 * over a geometric, lazily-recomputed region leaked window-drag onto the nav
 * pill / advisory panel repeatedly. The allowlist inverts it: only the marked
 * titlebar surface drags (Tauri matches the exact mousedown target), so the pill
 * and panel — never marked — can never drag, by construction.
 */
import { packageDir } from "../../../../scripts/asset-aliases.mjs";
import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import path from "node:path";

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


const read = (rel: string) =>
  readFileSync(path.resolve(__dirname, rel), "utf8");

describe("preview shell window drag — allowlist model", () => {
  it("marks #moss-titlebar as the drag region in static HTML", () => {
    const html = read("../index.html");
    const openTag = html.match(/<div[^>]*id="moss-titlebar"[^>]*>/);
    expect(openTag).not.toBeNull();
    expect(openTag![0]).toContain("data-tauri-drag-region");
  });

  it("marks the bare structural titlebar children so their strip stays draggable", () => {
    // Exact-target matching means #moss-titlebar's own attribute only covers its
    // bare flex free-space. The reserved traffic-light strip, the plugin-title
    // section, and the plain plugin-title span are their OWN mousedown targets,
    // so each bare (non-interactive) surface must carry the attribute or that
    // strip would stop dragging the window (regression from the old whole-
    // titlebar model). Interactive children (edit button, env chip, nav pill)
    // are deliberately NOT marked.
    const html = read("../index.html");
    const tag = (re: RegExp) => {
      const m = html.match(re);
      expect(m, `tag not found: ${re}`).not.toBeNull();
      return m![0];
    };
    expect(tag(/<div[^>]*class="moss-titlebar-traffic-light-space"[^>]*>/)).toContain("data-tauri-drag-region");
    expect(tag(/<div[^>]*id="moss-titlebar-plugin-section"[^>]*>/)).toContain("data-tauri-drag-region");
    expect(tag(/<span[^>]*id="moss-plugin-title"[^>]*>/)).toContain("data-tauri-drag-region");
  });

  it("uses NO -webkit-app-region anywhere in the shell stylesheet", () => {
    // Allowlist: nothing is draggable by default, so there is neither a
    // geometric CSS drag region nor any no-drag carve-outs — the whole denylist
    // (and its now-obsolete comments) is gone.
    const css = readFileSync(UI + "/style.css", "utf8");
    expect(css).not.toContain("-webkit-app-region");
  });

  it("lets non-interactive plugin-bar children fall through to their drag region", () => {
    // Non-interactive login chrome children pass grabs to the marked parent.
    const css = readFileSync(UI + "/style.css", "utf8");
    const ruleBody = (selector: string): string => {
      const start = css.indexOf(selector);
      expect(start, `selector not found: ${selector}`).toBeGreaterThan(-1);
      return css.slice(start, css.indexOf("}", start));
    };
    expect(ruleBody(".moss-login-chrome__spacer {")).toContain("pointer-events: none");
  });
});
