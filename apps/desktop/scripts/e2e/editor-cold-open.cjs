#!/usr/bin/env node
/**
 * editor-cold-open.cjs — permanent e2e regression gate for the editor panel
 * lifecycle, with a persistent pre-warmed panel. With a pre-warmed panel, an open is an IN-DOCUMENT swap —
 * no page load, hence no skeleton. "Skeleton before content" is
 * wrong-by-design for warm opens and survives only where a real document
 * load still happens: the pre-warm / re-warm load (Gate D, SOFT — a fast dev
 * load can outrace the 30ms sampler).
 *
 * WHAT IT GATES (warm-vs-load split):
 *   GATE P: after folder-open the panel is PRE-WARMED — exists + hidden
 *           (e2e_panel state), document parsed with vis 'hidden', nav chrome
 *           mounted, no skeleton+content coexistence.
 *   GATE W1: warm open (open_editor alpha.md) → content within 500ms (spec
 *           targets ~150ms in dev; the spike measured ~6ms listener-fire→
 *           content — 500ms is the anti-flake budget), vis flips 'visible',
 *           DividerState.panel_visible true. HARD: zero white panes. NO
 *           skeleton-before-content requirement (in-document swap); instead
 *           skeleton must NEVER coexist with content.
 *   GATE W2: warm switch (beta.md) → content swaps within 500ms, no skeleton
 *           at-or-after the swap.
 *   GATE H: close_editor_panel = flush-then-collapse-then-HIDE — panel still exists,
 *           hidden, eval-reachable (vis 'hidden'); shell --action-panel-width
 *           is 0px; re-open (gamma.md) is warm again (≤500ms).
 *   GATE R: resize-while-hidden: a
 *           window resize with a hidden panel never insets the preview
 *           (--action-panel-width stays 0px, panel stays hidden).
 *   GATE F: flush-before-hide — dirty the open editor, close_editor_panel,
 *           the edit is ON DISK when the command resolves (the flush ran
 *           while visible, before hide).
 *   GATE D: close_action_panel destroys + RE-WARMS a fresh hidden panel (the
 *           surviving real-page-load site). HARD: zero white panes, zero
 *           console errors, no skeleton/content coexistence. Skeleton
 *           presence is reported but SOFT.
 *   GATE E: zero console errors across every sample, all phases.
 *
 * HOW IT RUNS (bridge-harness pattern, see phase2-shrink-home.cjs): this is
 * a MANUAL / AGENT-RUN gate — macOS only, needs a `--features mcp` build,
 * NOT wired into CI. By default it owns the full lifecycle: generates a tiny
 * site OUTSIDE any git repo (moss roots the preview at the enclosing git
 * repo), kills any stale session for this checkout and launches moss fresh
 * via scripts/moss-claude.sh FROM THIS repo checkout (first launch
 * cold-builds — can take 10+ min), drives one persistent WS connection to
 * the mcp bridge, and tears everything down (kills only the PIDs recorded in
 * its own /tmp/moss-claude-<hash>.json, removes the state file + generated
 * site) on success AND failure.
 *
 * Bridge quirk (locked plugin rev): scripts that start with `(` are passed
 * to WKWebView's evaluateJavaScript VERBATIM — multi-statement scripts must
 * be IIFEs returning a JSON string, or the silent eval fallback returns
 * data:null. All samplers here follow that contract. Tauri commands that
 * must be AWAITED use the global-stash pattern (invokeStash below).
 *
 * Usage:
 *   node scripts/e2e/editor-cold-open.cjs
 *   pnpm run test:e2e:cold-open
 *
 * Env (all optional):
 *   MOSS_E2E_FOLDER            site folder to use instead of the generated
 *                              one (not deleted; must contain the three
 *                              sources; Gate F WRITES into the first one)
 *   MOSS_E2E_SOURCE            first source file  (default alpha.md)
 *   MOSS_E2E_SOURCE_B          switch source file (default beta.md)
 *   MOSS_BRIDGE_PORT           attach to an already-running instance (skips
 *                              launch AND teardown — advanced/agent use)
 *   MOSS_E2E_KEEP=1            keep the session + site after the run
 *   MOSS_E2E_LAUNCH_TIMEOUT_MS launch budget (default 20 min: cold cargo build)
 *
 * Exit 0 = gates passed; 1 = a gate failed; 2 = transport/setup error.
 */
const fs = require("fs");
const path = require("path");
const cp = require("child_process");
const crypto = require("crypto");
const WS = globalThis.WebSocket || require("ws");

const REPO = path.resolve(__dirname, "..", "..");
const HASH = crypto.createHash("sha1").update(REPO).digest("hex").slice(0, 12);
const STATE_FILE = `/tmp/moss-claude-${HASH}.json`;
const LAUNCH_TIMEOUT_MS = Number(process.env.MOSS_E2E_LAUNCH_TIMEOUT_MS || 20 * 60 * 1000);
const ATTACH_PORT = process.env.MOSS_BRIDGE_PORT ? Number(process.env.MOSS_BRIDGE_PORT) : null;
const KEEP = process.env.MOSS_E2E_KEEP === "1";
const SOURCE_A = process.env.MOSS_E2E_SOURCE || "alpha.md";
const SOURCE_B = process.env.MOSS_E2E_SOURCE_B || "beta.md";
const SOURCE_C = "gamma.md";

// Gate values (locked — do not env-tune).
// Spec warm target is ~150ms in dev; the spike measured ~6ms. 500ms is the
// flake-proof budget (~20x headroom over the worst spike measurement).
const WARM_BUDGET_MS = 500;
const SAMPLE_EVERY_MS = 30;
const PHASE_CAP_MS = 8000; // hard cap per phase
const POST_CONTENT_MS = 600; // keep sampling after content for linger evidence
const PREWARM_BUDGET_MS = 20000; // first-build churn allowance (Gate P)

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (m) => console.log(`[editor-cold-open] ${m}`);

// ── verify-site (outside any git repo: <main-repo-parent>/moss-verify-tmp) ──
function defaultSiteDir() {
  let gitCommon = "";
  try {
    gitCommon = cp
      .execSync("git rev-parse --path-format=absolute --git-common-dir", { cwd: REPO, encoding: "utf8" })
      .trim();
  } catch {}
  const mainRoot = gitCommon ? path.dirname(gitCommon) : REPO;
  return path.join(path.dirname(mainRoot), "moss-verify-tmp", "editor-cold-open-site");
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

// ── process management (kill ONLY pids recorded in our own state file) ──────
function pidAlive(pid) { try { process.kill(pid, 0); return true; } catch { return false; } }
function descendants(root) {
  const all = new Set([root]);
  let frontier = [root];
  for (let depth = 0; depth < 6 && frontier.length; depth++) {
    const next = [];
    for (const pid of frontier) {
      let out = "";
      try { out = cp.execSync(`pgrep -P ${pid} || true`, { encoding: "utf8" }); } catch {}
      for (const line of out.split("\n")) {
        const kid = Number(line.trim());
        if (kid && !all.has(kid)) { all.add(kid); next.push(kid); }
      }
    }
    frontier = next;
  }
  return [...all];
}
function killTree(root) {
  if (!root || !pidAlive(root)) return;
  for (const pid of descendants(root)) { try { process.kill(pid, "SIGTERM"); } catch {} }
}
function killSession() {
  if (!fs.existsSync(STATE_FILE)) return;
  try {
    const st = JSON.parse(fs.readFileSync(STATE_FILE, "utf8"));
    killTree(st.pid);
    killTree(st.vite_pid);
  } catch {}
  fs.rmSync(STATE_FILE, { force: true });
}
function cleanup() {
  if (KEEP || ATTACH_PORT) return;
  killSession();
  if (createdSite) fs.rmSync(FOLDER, { recursive: true, force: true });
}

// ── launch via moss-claude.sh (keyed to THIS checkout; reads its state file) ─
function launchMoss() {
  return new Promise((resolve, reject) => {
    const child = cp.spawn("bash", [path.join(REPO, "scripts", "moss-claude.sh"), FOLDER], {
      stdio: ["ignore", "pipe", "inherit"],
    });
    let out = "";
    const timer = setTimeout(() => {
      try { child.kill(); } catch {}
      reject(new Error(`moss-claude.sh timed out after ${LAUNCH_TIMEOUT_MS}ms (cold cargo build can take 10+ min — raise MOSS_E2E_LAUNCH_TIMEOUT_MS)`));
    }, LAUNCH_TIMEOUT_MS);
    child.stdout.on("data", (d) => { out += d; });
    child.on("error", (e) => { clearTimeout(timer); reject(e); });
    child.on("exit", (code) => {
      clearTimeout(timer);
      if (code !== 0) return reject(new Error(`moss-claude.sh exited ${code}`));
      const sf = out.trim().split("\n").filter(Boolean).pop();
      try { resolve(JSON.parse(fs.readFileSync(sf, "utf8"))); }
      catch (e) { reject(new Error(`could not read state file "${sf}": ${e.message}`)); }
    });
  });
}

// ── one persistent WS connection to the bridge ──────────────────────────────
class Bridge {
  constructor(port) { this.port = port; this.pending = new Map(); this.seq = 0; this.ws = null; }
  connect(timeoutMs = 10000) {
    return new Promise((resolve, reject) => {
      const ws = new WS(`ws://127.0.0.1:${this.port}`);
      const timer = setTimeout(() => reject(new Error("bridge connect timeout")), timeoutMs);
      const onOpen = () => { clearTimeout(timer); this.ws = ws; resolve(); };
      const onMsg = (raw) => this._onMessage(raw);
      const onErr = (e) => { clearTimeout(timer); reject(new Error(`ws error: ${(e && e.message) || e}`)); };
      const onClose = () => this._rejectAll(new Error("bridge connection closed"));
      if (ws.addEventListener) {
        ws.addEventListener("open", onOpen);
        ws.addEventListener("message", (e) => onMsg(e.data));
        ws.addEventListener("error", onErr);
        ws.addEventListener("close", onClose);
      } else {
        ws.on("open", onOpen); ws.on("message", onMsg); ws.on("error", onErr); ws.on("close", onClose);
      }
    });
  }
  _onMessage(raw) {
    const text = typeof raw === "string" ? raw : raw.toString();
    let msg; try { msg = JSON.parse(text); } catch { return; }
    if (!msg.id || !this.pending.has(msg.id)) return; // ignore broadcasts
    const { resolve, timer } = this.pending.get(msg.id);
    clearTimeout(timer); this.pending.delete(msg.id);
    resolve(msg);
  }
  _rejectAll(err) {
    for (const { reject, timer } of this.pending.values()) { clearTimeout(timer); reject(err); }
    this.pending.clear();
  }
  request(command, args, timeoutMs = 10000) {
    return new Promise((resolve, reject) => {
      const id = `e2e-${process.pid}-${++this.seq}`;
      const timer = setTimeout(() => { this.pending.delete(id); reject(new Error(`${command}: bridge timeout`)); }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      this.ws.send(JSON.stringify({ id, command, args }));
    });
  }
  async execJs(script, windowLabel, timeoutMs) {
    const msg = await this.request("execute_js", { script, windowLabel }, timeoutMs);
    if (msg.success === false) throw new Error(msg.error || "execute_js failed");
    return msg.data;
  }
  close() { try { this.ws && this.ws.close(); } catch {} }
}
const asObj = (d) => (typeof d === "string" ? JSON.parse(d) : d);

/** fire-and-forget a Tauri command from a webview (invoke promise unawaited). */
async function fire(bridge, label, cmd, args) {
  await bridge.execJs(
    `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args || {})}).catch(function(){}); "fired"`,
    label
  );
}

/** invoke a Tauri command and await its result via the global-stash pattern
 *  (execute_js is a verbatim IIFE — it cannot await; stash + poll instead). */
async function invokeStash(bridge, label, cmd, args, key) {
  await bridge.execJs(
    `(function(){ window.${key} = undefined;` +
      ` window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args || {})})` +
      `.then(function(r){ window.${key} = JSON.stringify({ ok: r === undefined ? null : r }); })` +
      `.catch(function(e){ window.${key} = JSON.stringify({ err: String(e) }); });` +
      ` return "kicked"; })()`,
    label
  );
  for (let i = 0; i < 50; i++) {
    // The verbatim-IIFE path returns JSON-shaped strings ALREADY PARSED (the
    // bare-expression path returns them as strings — phase2-shrink-home.cjs
    // relies on that); decode type-tolerantly, same as asObj for the SAMPLER.
    const v = await bridge.execJs(`(function(){ return window.${key} || ""; })()`, label);
    if (v) { const r = asObj(v); if (r.err) throw new Error(`${cmd}: ${r.err}`); return r.ok; }
    await sleep(100);
  }
  throw new Error(`${cmd}: stash timeout`);
}
const panelState = async (bridge) =>
  asObj(await invokeStash(bridge, "preview", "e2e_panel", { action: "state" }, "__e2e_ps" + Date.now()));

// Close resolves after flushing and starting the Rust morph; native hiding
// happens on its final tick. Keep the save-at-resolution assertion separate.
const waitForPanelHidden = (bridge) => waitFor(
  async () => (await panelState(bridge)).visible === false,
  { tries: Math.ceil(PHASE_CAP_MS / SAMPLE_EVERY_MS), every: SAMPLE_EVERY_MS, timeoutMs: PHASE_CAP_MS, label: "native panel hide after close" },
);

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

async function waitFor(fn, { tries, every, label, timeoutMs = Infinity }) {
  const deadline = Date.now() + timeoutMs;
  for (let i = 0; i < tries && Date.now() < deadline; i++) {
    try { if (await fn()) return; } catch {}
    await sleep(every);
  }
  throw new Error(`timed out waiting for ${label}`);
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

async function main() {
  createSite();
  let port = ATTACH_PORT;
  if (!port) {
    log(`fresh launch via moss-claude.sh (folder: ${FOLDER})`);
    killSession(); // fresh-launch semantics: no session reuse for this checkout
    const st = await launchMoss();
    port = st.mcp_port;
  }
  log(`bridge port ${port}`);
  const bridge = new Bridge(port);
  await bridge.connect();

  // Shell must be up (Interactive folder open).
  await waitFor(async () => (await bridge.execJs('"a"', "preview")) === "a", { tries: 60, every: 500, label: "shell webview" });

  const phases = []; // every samplePhase result, for the cross-phase gates

  // ── GATE P: pre-warm — panel exists + hidden right after folder open ──────
  await waitFor(async () => {
    const ps = await panelState(bridge);
    return ps.exists === true && ps.visible === false;
  }, { tries: Math.ceil(PREWARM_BUDGET_MS / 500), every: 500, label: "pre-warmed hidden panel (e2e_panel state)" });
  // Document warm: skeletons dismissed, no CM6 (no source), vis 'hidden'.
  let pSample = null;
  await waitFor(async () => {
    pSample = asObj(await bridge.execJs(SAMPLER, "action-panel", 5000));
    return pSample.slot !== -1 && pSample.nav === 0 && pSample.skel === 0;
  }, { tries: 20, every: 500, label: "warm panel document init (skeletons dismissed)" });
  gate("P. pre-warmed panel hidden + document warm",
    pSample.vis === "hidden" && pSample.slot !== -1 && (pSample.errs || []).length === 0 && !(pSample.skel === 1 && pSample.cm > 0),
    `vis=${pSample.vis}, slot=${pSample.slot}, cm=${pSample.cm}, errs=${(pSample.errs || []).length}`);

  // ── GATE W1: warm open — in-document swap, content within the warm budget ─
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_A, isRoot: false, dirPath: null, dirName: null });
  const w1 = await samplePhase(bridge, (s) => s.cm > 0 && String(s.txt).includes("Alpha probe page"));
  phases.push(w1);
  const w1ContentIdx = w1.samples.findIndex((s) => !s.unreachable && s.cm > 0);
  const w1VisAfter = w1ContentIdx >= 0 ? w1.samples.slice(w1ContentIdx).some((s) => s.vis === "visible") : false;
  const w1Whites = w1.samples.filter(isWhitePane);
  const psW1 = await panelState(bridge);
  log(`W1 (warm open ${SOURCE_A}): ${w1.samples.length} samples, content@${w1.matchedAt == null ? "never" : w1.matchedAt + "ms"}`);
  gate("W1. warm open ≤500ms, vis flips, panel_visible, zero white panes",
    w1.matchedAt !== null && w1.matchedAt <= WARM_BUDGET_MS && w1VisAfter && psW1.visible === true && w1Whites.length === 0,
    `content@${w1.matchedAt == null ? ">" + PHASE_CAP_MS : w1.matchedAt}ms (budget ${WARM_BUDGET_MS}ms), visAfter=${w1VisAfter}, panel_visible=${psW1.visible}, whites=${w1Whites.length}`);

  // ── GATE W2: warm switch — no page load, no skeleton linger ───────────────
  const isBeta = (s) => s.cm > 0 && (s.path === SOURCE_B || String(s.txt).includes("Beta probe page"));
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_B, isRoot: false, dirPath: null, dirName: null });
  const w2 = await samplePhase(bridge, isBeta);
  phases.push(w2);
  const w2Idx = w2.samples.findIndex((s) => !s.unreachable && isBeta(s));
  const w2Linger = w2Idx >= 0 ? w2.samples.slice(w2Idx).filter((s) => !s.unreachable && (s.skel === 1 || s.nav === 1)) : [];
  log(`W2 (warm switch ${SOURCE_B}): ${w2.samples.length} samples, swap@${w2.matchedAt == null ? "never" : w2.matchedAt + "ms"}`);
  gate("W2. warm switch ≤500ms, no skeleton at/after swap",
    w2.matchedAt !== null && w2.matchedAt <= WARM_BUDGET_MS && w2Linger.length === 0,
    `swap@${w2.matchedAt == null ? ">" + PHASE_CAP_MS : w2.matchedAt}ms, linger=${w2Linger.length}`);

  // ── GATE H: close = flush-then-hide; panel stays warm; shell un-insets ────
  await invokeStash(bridge, "preview", "close_editor_panel", {}, "__e2e_close1");
  await waitForPanelHidden(bridge);
  const psH = await panelState(bridge);
  const hSample = asObj(await bridge.execJs(SAMPLER, "action-panel", 5000)); // still eval-reachable
  const hInset = await shellInset(bridge);
  const hOk = psH.exists === true && psH.visible === false && hSample.vis === "hidden" && hInset === "0px";
  gate("H1. hide-close keeps the panel warm (exists+hidden, 0px inset)",
    hOk, `exists=${psH.exists}, visible=${psH.visible}, vis=${hSample.vis}, inset=${hInset || "(empty)"}`);
  const isGamma = (s) => s.cm > 0 && (s.path === SOURCE_C || String(s.txt).includes("Gamma probe page"));
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_C, isRoot: false, dirPath: null, dirName: null });
  const h2 = await samplePhase(bridge, isGamma);
  phases.push(h2);
  log(`H (re-open ${SOURCE_C} after hide): swap@${h2.matchedAt == null ? "never" : h2.matchedAt + "ms"}`);
  gate("H2. re-open after hide is warm (≤500ms)",
    h2.matchedAt !== null && h2.matchedAt <= WARM_BUDGET_MS,
    `content@${h2.matchedAt == null ? ">" + PHASE_CAP_MS : h2.matchedAt}ms`);

  // ── GATE R: resize-while-hidden never insets the preview (reproduced bug) ─
  await invokeStash(bridge, "preview", "close_editor_panel", {}, "__e2e_close2");
  await waitForPanelHidden(bridge);
  await invokeStash(bridge, "preview", "e2e_panel", { action: "resize_window:1400x880" }, "__e2e_rsz1");
  await sleep(750);
  const rInset = await shellInset(bridge);
  const psR = await panelState(bridge);
  gate("R. resize-while-hidden: 0px inset, panel stays hidden",
    rInset === "0px" && psR.visible === false,
    `inset=${rInset || "(empty)"}, visible=${psR.visible}`);
  await invokeStash(bridge, "preview", "e2e_panel", { action: "resize_window:1600x1000" }, "__e2e_rsz2");
  await sleep(250);

  // ── GATE B: open-then-fast-close — the 1500ms collapsed-open backstop must
  //    never re-inset a hidden panel. The close lands before the ~300ms open
  //    morph crosses MIN_PANEL_WIDTH, so close=hide strands the warm panel at
  //    collapsed bounds; the backstop fires at t=1500ms and must NO-OP on the
  //    now-hidden panel (its fire-time decision is gated on
  //    DividerState.panel_visible — collapsed_backstop_target, the second
  //    emit site of the resize-while-hidden bug class; the deterministic pin
  //    is the unit test next to plan_panel_resize). If a slow run hides the
  //    panel only after the morph crossed MIN, the backstop no-ops on width
  //    and the gate still holds — the assertions are valid either way. ──────
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_B, isRoot: false, dirPath: null, dirName: null });
  await invokeStash(bridge, "preview", "close_editor_panel", {}, "__e2e_closeB");
  await sleep(2200); // past the backstop's 1500ms deadline (measured from open)
  const bInset = await shellInset(bridge);
  const psB = await panelState(bridge);
  gate("B. open-then-fast-close: backstop never re-insets the hidden panel",
    bInset === "0px" && psB.visible === false,
    `inset=${bInset || "(empty)"}, visible=${psB.visible}`);

  // ── GATE F: flush-before-hide — the dirty edit is on disk at close-resolve ─
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE_A, isRoot: false, dirPath: null, dirName: null });
  const f1 = await samplePhase(bridge, (s) => s.cm > 0 && String(s.txt).includes("Alpha probe page"));
  phases.push(f1);
  if (f1.matchedAt === null) throw new Error("Gate F setup: alpha.md never re-opened");
  const dirtied = await bridge.execJs(
    `(function(){ var s = window.__moss_debug.getFrontmatterStore(); if (!s) return "no-store"; s.setField('title','phase2-flush-probe'); return "dirtied"; })()`,
    "action-panel"
  );
  if (dirtied !== "dirtied") throw new Error(`Gate F setup: could not dirty the editor (${dirtied})`);
  await invokeStash(bridge, "preview", "close_editor_panel", {}, "__e2e_close3");
  const onDisk = fs.readFileSync(path.join(FOLDER, SOURCE_A), "utf8").includes("phase2-flush-probe");
  await waitForPanelHidden(bridge);
  const psF = await panelState(bridge);
  gate("F. flush-before-hide: edit on disk when close resolves",
    onDisk && psF.visible === false, `onDisk=${onDisk}, visible=${psF.visible}`);

  // ── GATE D: destroy + re-warm (the surviving real-page-load skeleton site) ─
  await fire(bridge, "preview", "close_action_panel", {});
  // Fresh document detection: the re-warmed no-source panel has NO CM6
  // (cm === -1) with skeletons dismissed — the gate-F panel had cm > 0.
  const d1 = await samplePhase(bridge, (s) => s.cm === -1 && s.skel === 0 && s.nav === 0 && s.slot >= 0, 10000);
  phases.push(d1);
  const psD = await panelState(bridge);
  const dWhites = d1.samples.filter(isWhitePane);
  const dSkelIdx = d1.samples.findIndex((s) => !s.unreachable && s.skel === 1);
  const dSkelT = dSkelIdx >= 0 ? d1.samples[dSkelIdx].t + "ms" : "not-sampled";
  log(`D (destroy + re-warm): fresh-doc@${d1.matchedAt == null ? "never" : d1.matchedAt + "ms"}, skeleton@${dSkelT} (SOFT — a fast dev load can outrace the 30ms sampler)`);
  gate("D. destroy re-warms a fresh hidden panel (no whites, no coexist)",
    d1.matchedAt !== null && psD.exists === true && psD.visible === false && dWhites.length === 0 && noCoexist(d1.samples).length === 0,
    `fresh-doc@${d1.matchedAt == null ? "never" : d1.matchedAt + "ms"}, exists=${psD.exists}, visible=${psD.visible}, whites=${dWhites.length}, skeleton@${dSkelT}`);

  // ── cross-phase gates ─────────────────────────────────────────────────────
  const allSampleArrays = phases.map((p) => p.samples).concat([[pSample, hSample]]);
  const flat = allSampleArrays.flat();
  const coexist = noCoexist(flat);
  gate("X1. skeleton never coexists with content (all phases)", coexist.length === 0,
    coexist.length ? `coexist at ${coexist.map((s) => s.t + "ms").join(", ")}` : `${flat.length} samples`);
  const errs = allErrs(allSampleArrays);
  gate("X2. zero console errors (all phases)", errs.size === 0, errs.size ? [...errs].slice(0, 5).join(" | ") : "");

  bridge.close();
  const passed = results.filter((r) => r.pass).length;
  const verdict = passed === results.length ? "PASS" : "FAIL";
  console.log(
    `${verdict} editor-cold-open — ${passed}/${results.length} gates ` +
      `(warm-open@${w1.matchedAt == null ? "never" : w1.matchedAt + "ms"}, switch@${w2.matchedAt == null ? "never" : w2.matchedAt + "ms"}, ` +
      `re-open@${h2.matchedAt == null ? "never" : h2.matchedAt + "ms"}, rewarm-skeleton@${dSkelT}, consoleErrors=${errs.size})`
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
