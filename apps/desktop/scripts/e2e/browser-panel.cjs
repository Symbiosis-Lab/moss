#!/usr/bin/env node
/**
 * browser-panel.cjs — permanent e2e gate for the browser panel's split from
 * the editor panel.
 *
 * WHAT IT GATES:
 *   GATE B1: external-URL smoke — open_action_panel(EXTERNAL_URL) opens the
 *            ephemeral 'browser-panel' webview (NOT the editor panel); the
 *            page loads; the shell shows the below-titlebar chrome; the
 *            pre-warmed editor panel stays warm + hidden.
 *   GATE B2: single-slot editor→browser — opening the browser panel
 *            flush-then-hides a VISIBLE dirty editor: the edit is on disk
 *            when open_action_panel resolves; the editor webview survives
 *            (exists + hidden, eval-reachable, vis 'hidden').
 *   GATE B3: single-slot browser→editor — open_editor destroys the
 *            browser-panel and warm-opens the SAME editor document (a
 *            sentinel global planted pre-hide survives — a re-warm/navigate
 *            would clear it) within the 500ms anti-flake budget (contract
 *            target ~30ms — measured value is logged); the below-titlebar
 *            shell chrome is gone.
 *   GATE B4: a full browser open/close cycle leaves the editor warm+hidden
 *            (0px inset, sentinel intact) and the next open is warm.
 *   GATE X:  zero console errors in the editor document, all phases.
 *
 * HOW IT RUNS: bridge-harness pattern, identical lifecycle to
 * editor-cold-open.cjs (manual/agent-run, macOS, --features mcp build, NOT
 * in CI; owns site generation in ../moss-verify-tmp, launch via
 * scripts/moss-claude.sh keyed to THIS checkout, teardown on success AND
 * failure). Bridge quirk: verbatim-IIFE scripts must return JSON strings;
 * awaited commands use the global-stash pattern (invokeStash).
 *
 * Usage:
 *   node scripts/e2e/browser-panel.cjs
 *   pnpm run test:e2e:browser-panel
 *
 * Env (all optional):
 *   MOSS_E2E_EXTERNAL_URL      external page (default https://example.com/ —
 *                              needs network; offline runs fail B1, that is
 *                              an environment failure, not a code one)
 *   MOSS_E2E_FOLDER / MOSS_E2E_SOURCE / MOSS_E2E_SOURCE_B
 *   MOSS_BRIDGE_PORT           attach to a live instance (skips launch+teardown)
 *   MOSS_E2E_KEEP=1            keep the session + site after the run
 *   MOSS_E2E_LAUNCH_TIMEOUT_MS launch budget (default 20 min)
 *
 * Exit 0 = gates passed; 1 = a gate failed; 2 = transport/setup error.
 */
const fs = require("fs");
const path = require("path");
const cp = require("child_process");
const { REPO, sleep, Bridge, asObj, invokeStash, waitFor, launchMoss, killSession } = require("./lib/bridge.cjs");

const ATTACH_PORT = process.env.MOSS_BRIDGE_PORT ? Number(process.env.MOSS_BRIDGE_PORT) : null;
const KEEP = process.env.MOSS_E2E_KEEP === "1";
const SOURCE_A = process.env.MOSS_E2E_SOURCE || "alpha.md";
const SOURCE_B = process.env.MOSS_E2E_SOURCE_B || "beta.md";
const SOURCE_C = "gamma.md";
const EXTERNAL_URL = process.env.MOSS_E2E_EXTERNAL_URL || "https://example.com/";
const BROWSER_LOAD_BUDGET_MS = 20000; // real network page load

// Gate values (locked — do not env-tune).
// Spec warm target is ~150ms in dev; the spike measured ~6ms. 500ms is the
// flake-proof budget (~20x headroom over the worst spike measurement).
const WARM_BUDGET_MS = 500;
const SAMPLE_EVERY_MS = 30;
const PHASE_CAP_MS = 8000; // hard cap per phase
const POST_CONTENT_MS = 600; // keep sampling after content for linger evidence
const PREWARM_BUDGET_MS = 20000; // first-build churn allowance (setup)

const log = (m) => console.log(`[browser-panel] ${m}`);

// ── verify-site (outside any git repo: <main-repo-parent>/moss-verify-tmp) ──
function defaultSiteDir() {
  let gitCommon = "";
  try {
    gitCommon = cp
      .execSync("git rev-parse --path-format=absolute --git-common-dir", { cwd: REPO, encoding: "utf8" })
      .trim();
  } catch {}
  const mainRoot = gitCommon ? path.dirname(gitCommon) : REPO;
  return path.join(path.dirname(mainRoot), "moss-verify-tmp", "browser-panel-site");
}
const SITE_FILES = {
  "alpha.md": "# Alpha probe page\n\nAlpha body for the cold-open probe.\n",
  "beta.md": "# Beta probe page\n\nBeta body for the cold-open probe.\n",
  "gamma.md": "# Gamma probe page\n\nGamma body for the cold-open probe.\n",
};
let createdSite = false;
const FOLDER = process.env.MOSS_E2E_FOLDER || defaultSiteDir();
function createSite() {
  if (process.env.MOSS_E2E_FOLDER) return;
  fs.rmSync(FOLDER, { recursive: true, force: true });
  fs.mkdirSync(FOLDER, { recursive: true });
  for (const [name, body] of Object.entries(SITE_FILES)) fs.writeFileSync(path.join(FOLDER, name), body);
  createdSite = true;
}

function cleanup() {
  if (KEEP || ATTACH_PORT) return;
  killSession();
  if (createdSite) fs.rmSync(FOLDER, { recursive: true, force: true });
}

/** fire-and-forget a Tauri command from a webview (invoke promise unawaited). */
async function fire(bridge, label, cmd, args) {
  await bridge.execJs(
    `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args || {})}).catch(function(){}); "fired"`,
    label
  );
}

const panelState = async (bridge) =>
  asObj(await invokeStash(bridge, "preview", "e2e_panel", { action: "state" }, "__e2e_ps" + Date.now()));

/** shell's computed --action-panel-width (the preview-iframe inset var). */
async function shellInset(bridge) {
  const v = await bridge.execJs(
    `(function(){ return String(getComputedStyle(document.documentElement).getPropertyValue('--action-panel-width') || '').trim(); })()`,
    "preview"
  );
  return String(v).trim();
}

// ── sampler (verbatim-IIFE contract: return a JSON string) ──────────────────
// Injects the console.error/onerror hooks idempotently at the first reachable
// sample of each editor document (the hooks die with the document on reload).
// Also reports document.visibilityState (WebKit flips it to 'hidden'
// inside a hidden child webview — mirrors Webview::hide()) and the
// __moss_debug.getWarmState() pure reader.
const SAMPLER = `(function(){
  if (!window.__e2e_errs) {
    window.__e2e_errs = [];
    var orig = console.error;
    console.error = function(){
      try { window.__e2e_errs.push(Array.prototype.map.call(arguments, function(a){ try { return typeof a === 'string' ? a : JSON.stringify(a); } catch (e) { return String(a); } }).join(' ')); } catch (e) {}
      return orig.apply(console, arguments);
    };
    window.addEventListener('error', function(e){ window.__e2e_errs.push('window.onerror: ' + ((e && e.message) || String(e))); });
  }
  var skel = !!document.getElementById('moss-editor-skeleton');
  var nav = !!document.getElementById('moss-nav-skeleton');
  var slot = document.getElementById('moss-editor-cm');
  var cm = slot ? slot.querySelector('.cm-content') : null;
  var entry = null;
  try { entry = (window.__moss_debug && window.__moss_debug.getCurrentEntry) ? window.__moss_debug.getCurrentEntry() : null; } catch (e) {}
  var warm = null;
  try { warm = (window.__moss_debug && window.__moss_debug.getWarmState) ? window.__moss_debug.getWarmState() : null; } catch (e) {}
  return JSON.stringify({
    skel: skel ? 1 : 0,
    nav: nav ? 1 : 0,
    slot: slot ? slot.childElementCount : -1,
    cm: cm ? cm.childElementCount : -1,
    txt: cm ? String(cm.textContent || '').slice(0, 60) : '',
    path: entry ? entry.path : null,
    vis: document.visibilityState,
    warm: warm,
    errs: window.__e2e_errs.slice(0, 50)
  });
})()`;

/** A sample is a white pane when the editor document is parsed (the cm slot
 *  exists) but shows neither skeleton nor content. Unreachable / pre-parse
 *  samples are "loading", not white (the previous frame is still painted).
 *  A hidden warm panel showing the no-source pane-state has
 *  slot > 0 and cm === -1 — NOT white (the pane-state is real content). */
function isWhitePane(s) {
  if (s.unreachable || s.slot === -1) return false;
  const hasSkel = s.skel === 1;
  const hasContent = s.cm > 0;
  if (hasSkel || hasContent) return false;
  // Empty slot entirely, or a mounted-but-empty CM6 with no skeleton.
  return s.slot === 0 || s.cm === 0;
}

/** Poll the action-panel every ~SAMPLE_EVERY_MS until `until(sample)` matches,
 *  then keep sampling POST_CONTENT_MS longer (linger evidence). */
async function samplePhase(bridge, until, capMs = PHASE_CAP_MS) {
  const t0 = Date.now();
  const samples = [];
  let matchedAt = null;
  for (;;) {
    const iterStart = Date.now();
    let s;
    try {
      s = asObj(await bridge.execJs(SAMPLER, "action-panel", 5000));
    } catch (e) {
      s = { unreachable: 1, err: String(e.message || e).slice(0, 60) };
    }
    s.t = iterStart - t0;
    samples.push(s);
    if (matchedAt === null && !s.unreachable && until(s)) matchedAt = s.t;
    const now = Date.now() - t0;
    if (matchedAt !== null && now >= matchedAt + POST_CONTENT_MS) break;
    if (now >= capMs) break;
    await sleep(Math.max(0, SAMPLE_EVERY_MS - (Date.now() - iterStart)));
  }
  return { samples, matchedAt, t0 };
}

const results = [];
const gate = (name, pass, detail) => {
  results.push({ name, pass });
  console.log(`  ${pass ? "ok " : "FAIL"} ${name}${detail ? " — " + detail : ""}`);
};

const noCoexist = (samples) =>
  samples.filter((s) => !s.unreachable && s.skel === 1 && s.cm > 0);
const allErrs = (sampleArrays) => {
  const errs = new Set();
  for (const arr of sampleArrays) for (const s of arr) for (const e of s.errs || []) errs.add(e);
  return errs;
};

async function browserReachable(bridge) {
  try {
    const v = await bridge.execJs(
      `(function(){ return JSON.stringify({ ready: document.readyState, title: String(document.title || ''), host: String(location.host || '') }); })()`,
      "browser-panel",
      5000
    );
    return asObj(v);
  } catch { return null; }
}

async function shellTitlebar(bridge) {
  const v = await bridge.execJs(
    `(function(){ var t = document.getElementById('moss-plugin-title'); return JSON.stringify({ below: document.body.classList.contains('moss-action-panel-below-titlebar'), title: t ? String(t.textContent || '') : '' }); })()`,
    "preview"
  );
  return asObj(v);
}

const sentinelOnEditor = async (bridge) =>
  String(await bridge.execJs(`(function(){ return String(window.__e2e_warm_sentinel || ""); })()`, "action-panel"));

async function main() {
  createSite();
  let port = ATTACH_PORT;
  if (!port) {
    log(`fresh launch via moss-claude.sh (folder: ${FOLDER})`);
    killSession();
    const st = await launchMoss(FOLDER);
    port = st.mcp_port;
  }
  log(`bridge port ${port}`);
  const bridge = new Bridge(port);
  await bridge.connect();
  await waitFor(async () => (await bridge.execJs('"a"', "preview")) === "a", { tries: 60, every: 500, label: "shell webview" });

  const phases = [];

  // Setup: the pre-warmed editor panel must be up (exists + hidden).
  await waitFor(async () => {
    const ps = await panelState(bridge);
    return ps.exists === true && ps.visible === false;
  }, { tries: Math.ceil(PREWARM_BUDGET_MS / 500), every: 500, label: "pre-warmed hidden editor panel" });

  // ── GATE B1: external-URL smoke (Matters-draft stand-in) ─────────────────
  await invokeStash(bridge, "preview", "open_action_panel",
    { url: EXTERNAL_URL, title: null, belowTitlebar: true }, "__e2e_ob1");
  await waitFor(async () => (await panelState(bridge)).browserExists === true,
    { tries: 40, every: 250, label: "browser-panel webview" });
  let page = null;
  await waitFor(async () => {
    page = await browserReachable(bridge);
    return !!(page && page.ready === "complete" && page.title.length > 0);
  }, { tries: Math.ceil(BROWSER_LOAD_BUDGET_MS / 500), every: 500, label: "browser-panel page load (network)" });
  const tb1 = await shellTitlebar(bridge);
  const ps1 = await panelState(bridge);
  const s1 = asObj(await bridge.execJs(SAMPLER, "action-panel", 5000));
  gate("B1. external URL → browser-panel; editor stays warm+hidden; shell chrome up",
    ps1.browserExists === true && ps1.exists === true && ps1.visible === false &&
      s1.vis === "hidden" && tb1.below === true && tb1.title.length > 0,
    `browser=${ps1.browserExists} url=${ps1.browserUrl}, page="${page && page.title}", shellTitle="${tb1.title}", below=${tb1.below}, editor vis=${s1.vis}`);

  // ── GATE B2: single-slot editor→browser (flush-then-hide, NOT destroy) ───
  await invokeStash(bridge, "preview", "close_action_panel", {}, "__e2e_cb1");
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_A, isRoot: false, dirPath: null, dirName: null });
  const w1 = await samplePhase(bridge, (s) => s.cm > 0 && String(s.txt).includes("Alpha probe page"));
  phases.push(w1);
  if (w1.matchedAt === null) throw new Error("B2 setup: alpha.md never opened");
  // Sentinel marks THIS document; any navigate/reload (a re-warm) clears it.
  await bridge.execJs(`(function(){ window.__e2e_warm_sentinel = "phase3"; return "set"; })()`, "action-panel");
  const dirtied = await bridge.execJs(
    `(function(){ var s = window.__moss_debug.getFrontmatterStore(); if (!s) return "no-store"; s.setField('title','phase3-slot-probe'); return "dirtied"; })()`,
    "action-panel");
  if (dirtied !== "dirtied") throw new Error(`B2 setup: could not dirty the editor (${dirtied})`);
  await invokeStash(bridge, "preview", "open_action_panel",
    { url: EXTERNAL_URL, title: null, belowTitlebar: true }, "__e2e_ob2");
  const onDisk = fs.readFileSync(path.join(FOLDER, SOURCE_A), "utf8").includes("phase3-slot-probe");
  const ps2 = await panelState(bridge);
  const s2 = asObj(await bridge.execJs(SAMPLER, "action-panel", 5000));
  gate("B2. browser open flush-then-hides the editor (edit on disk; panel warm+hidden)",
    onDisk && ps2.browserExists === true && ps2.exists === true && ps2.visible === false && s2.vis === "hidden",
    `onDisk=${onDisk}, browser=${ps2.browserExists}, editor exists=${ps2.exists} visible=${ps2.visible} vis=${s2.vis}`);

  // ── GATE B3: single-slot browser→editor (destroy browser; SAME warm doc) ─
  const isBeta = (s) => s.cm > 0 && (s.path === SOURCE_B || String(s.txt).includes("Beta probe page"));
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_B, isRoot: false, dirPath: null, dirName: null });
  const w3 = await samplePhase(bridge, isBeta);
  phases.push(w3);
  const ps3 = await panelState(bridge);
  const sent3 = await sentinelOnEditor(bridge);
  const tb3 = await shellTitlebar(bridge);
  log(`B3: editor open over browser @${w3.matchedAt == null ? "never" : w3.matchedAt + "ms"} (contract target ~30ms; flake budget ${WARM_BUDGET_MS}ms)`);
  gate("B3. editor open destroys browser-panel; warm doc preserved; chrome swapped",
    w3.matchedAt !== null && w3.matchedAt <= WARM_BUDGET_MS && ps3.browserExists === false &&
      ps3.visible === true && sent3 === "phase3" && tb3.below === false,
    `open@${w3.matchedAt == null ? ">" + PHASE_CAP_MS : w3.matchedAt}ms, browser=${ps3.browserExists}, sentinel="${sent3}", below=${tb3.below}`);

  // ── GATE B4: browser open/close cycle — editor stays warm, no re-warm ────
  await invokeStash(bridge, "preview", "close_editor_panel", {}, "__e2e_ce1");
  await invokeStash(bridge, "preview", "open_action_panel",
    { url: EXTERNAL_URL, title: null, belowTitlebar: true }, "__e2e_ob3");
  await waitFor(async () => (await panelState(bridge)).browserExists === true,
    { tries: 40, every: 250, label: "browser-panel re-open" });
  await invokeStash(bridge, "preview", "close_action_panel", {}, "__e2e_cb2");
  const ps4 = await panelState(bridge);
  const inset4 = await shellInset(bridge);
  const sent4 = await sentinelOnEditor(bridge);
  gate("B4a. close_action_panel destroys browser only — editor warm+hidden, 0px inset",
    ps4.browserExists === false && ps4.exists === true && ps4.visible === false &&
      inset4 === "0px" && sent4 === "phase3",
    `browser=${ps4.browserExists}, editor exists=${ps4.exists} visible=${ps4.visible}, inset=${inset4 || "(empty)"}, sentinel="${sent4}"`);
  const isGamma = (s) => s.cm > 0 && (s.path === SOURCE_C || String(s.txt).includes("Gamma probe page"));
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_C, isRoot: false, dirPath: null, dirName: null });
  const w4 = await samplePhase(bridge, isGamma);
  phases.push(w4);
  log(`B4: warm re-open after browser cycle @${w4.matchedAt == null ? "never" : w4.matchedAt + "ms"} (contract target ~30ms)`);
  gate("B4b. editor re-open after browser cycle stays warm (≤500ms, no re-warm)",
    w4.matchedAt !== null && w4.matchedAt <= WARM_BUDGET_MS,
    `re-open@${w4.matchedAt == null ? ">" + PHASE_CAP_MS : w4.matchedAt}ms`);

  // ── cross-phase: zero console errors in the EDITOR document ──────────────
  // (third-party external pages are not held to our console hygiene)
  const errs = allErrs(phases.map((p) => p.samples));
  gate("X. zero console errors in the editor document (all phases)", errs.size === 0,
    errs.size ? [...errs].slice(0, 5).join(" | ") : "");

  bridge.close();
  const passed = results.filter((r) => r.pass).length;
  const verdict = passed === results.length ? "PASS" : "FAIL";
  console.log(
    `${verdict} browser-panel — ${passed}/${results.length} gates ` +
      `(editor-over-browser@${w3.matchedAt == null ? "never" : w3.matchedAt + "ms"}, ` +
      `post-cycle re-open@${w4.matchedAt == null ? "never" : w4.matchedAt + "ms"}, consoleErrors=${errs.size})`
  );
  return verdict === "PASS" ? 0 : 1;
}

let finished = false;
function finalize(code) {
  if (finished) return;
  finished = true;
  cleanup();
  process.exit(code);
}
process.on("SIGINT", () => finalize(130));
process.on("SIGTERM", () => finalize(143));
main().then(finalize).catch((e) => {
  console.error(`transport/setup error: ${e.message}`);
  finalize(2);
});
