#!/usr/bin/env node
/**
 * divider-stability.cjs — permanent e2e regression gate for divider-drag
 * geometry stability.
 *
 * WHAT IT GATES: while the divider is driven through a 29-step ramp
 * (420 → 700 → 420 logical px, ~24ms apart — a synthetic drag), the shell
 * webview's right-edge chrome must stay ON-SCREEN at a constant ~6px gap.
 *
 *   GATE 1 (SCREEN-SPACE — see the off-screen caveat below): the control
 *           panel's on-screen right edge, in PHYSICAL px, must land within 6 ±
 *           2 logical px of the WINDOW physical right edge. Computed per sample
 *           by COMBINING three reads:
 *             (a) the pill's webview-internal `getBoundingClientRect().right`
 *                 (logical, CSS px) + `window.devicePixelRatio` (scale),
 *             (b) the preview webview's NATIVE origin x and width (PHYSICAL px)
 *                 from `e2e_panel action:'tiling'` (preview_tiling.rs
 *                 tiling_report → {planned, frames:[{label,x,y,w,h}]}).
 *           On-screen pill-right(phys) = preview_native_x + rect.right*scale.
 *           Window physical right edge = preview_native_w (the preview is
 *           set_bounds at origin x with FULL window width win_w, so it overhangs
 *           the window edge by x; thus window_phys_width = w − x and the window
 *           right edge in the preview's own physical space is exactly w). The
 *           on-screen gap(logical) = (w − (x + rect.right*scale)) / scale, which
 *           must be 6 ± 2. Max deviation is reported.
 *
 *           WHY NOT `window.innerWidth − rect.right`: that is BLIND to the
 *           native-origin off-screen push. Origin-driven tiling shifts
 *           the preview's native ORIGIN right by the panel width while keeping
 *           the webview at FULL win_w (preview_tiling.rs set_bounds), so
 *           `window.innerWidth` == win_w (the off-screen-overhanging width).
 *           For a pill pushed off-screen by the broken `right: calc(6px −
 *           inset)`, rect.right == win_w − 6,
 *           so `innerWidth − rect.right` == 6 — a FALSE constant 6px gap
 *           regardless of the pill being `inset−6`px past the window edge. The
 *           screen-space computation above sees the real off-screen push.
 *   GATE 2: final settled geometry — `get_divider_info` position within
 *           420 ± 2 px after the ramp.
 *
 * HOW IT RUNS (bridge-harness pattern, see phase2-shrink-home.cjs): this is
 * a MANUAL / AGENT-RUN gate — macOS only, needs a `--features mcp` build,
 * NOT wired into CI. By default it owns the full lifecycle: generates a tiny
 * site OUTSIDE any git repo (moss roots the preview at the enclosing git
 * repo), launches moss via scripts/moss-claude.sh FROM THIS repo checkout
 * (first launch cold-builds — can take 10+ min), drives one persistent WS
 * connection to the mcp bridge, and tears everything down (kills only the
 * PIDs recorded in its own /tmp/moss-claude-<hash>.json, removes the state
 * file + generated site) on success AND failure.
 *
 * Bridge quirk (locked plugin rev): scripts that start with `(` are passed
 * to WKWebView's evaluateJavaScript VERBATIM — multi-statement scripts must
 * be IIFEs returning a JSON string, or the silent eval fallback returns
 * data:null. All samplers here follow that contract.
 *
 * Usage:
 *   node scripts/e2e/divider-stability.cjs
 *   pnpm run test:e2e:divider
 *
 * Env (all optional):
 *   MOSS_E2E_FOLDER            site folder to use instead of the generated
 *                              one (not deleted afterwards)
 *   MOSS_E2E_SOURCE            source file to open in the editor (default alpha.md)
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
const SOURCE = process.env.MOSS_E2E_SOURCE || "alpha.md";

// Gate values (locked — do not env-tune).
const GAP_TARGET = 6;
const GAP_TOL = 2;
const RAMP_LOW = 420;
const RAMP_HIGH = 700;
const RAMP_STEP = 20;
const STEP_DELAY_MS = 24;
const FINAL_TOL = 2;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (m) => console.log(`[divider-stability] ${m}`);

// ── verify-site (outside any git repo: <main-repo-parent>/moss-verify-tmp) ──
function defaultSiteDir() {
  let gitCommon = "";
  try {
    gitCommon = cp
      .execSync("git rev-parse --path-format=absolute --git-common-dir", { cwd: REPO, encoding: "utf8" })
      .trim();
  } catch {}
  const mainRoot = gitCommon ? path.dirname(gitCommon) : REPO;
  return path.join(path.dirname(mainRoot), "moss-verify-tmp", "divider-stability-site");
}
const SITE_FILES = {
  "alpha.md": "# Alpha probe page\n\nAlpha body for the divider probe.\n",
  "beta.md": "# Beta probe page\n\nBeta body for the divider probe.\n",
  "gamma.md": "# Gamma probe page\n\nGamma body for the divider probe.\n",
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
/** invoke a Tauri command and read its result via the global-stash pattern. */
let stashSeq = 0;
async function invokeStash(bridge, label, cmd, args, { tries = 40, every = 150 } = {}) {
  const key = `__e2e_stash_${process.pid}_${++stashSeq}`;
  await bridge.execJs(
    `window.${key}=undefined;window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(args || {})})` +
      `.then(function(r){window.${key}=JSON.stringify({ok:r===undefined?null:r})})` +
      `.catch(function(e){window.${key}=JSON.stringify({err:String(e)})}); "fired"`,
    label
  );
  for (let i = 0; i < tries; i++) {
    let raw = "";
    try { raw = asObj(await bridge.execJs(`window.${key} || ""`, label)); } catch {}
    if (raw) {
      const o = typeof raw === "string" ? JSON.parse(raw) : raw;
      if ("ok" in o) return o.ok;
      throw new Error(`${cmd}: ${o.err}`);
    }
    await sleep(every);
  }
  throw new Error(`${cmd}: stash never resolved`);
}

// ── samplers (verbatim-IIFE contract: return a JSON string) ─────────────────
// Webview-internal read: the pill's logical right edge + the page scale.
// NOTE the `iwGap` (= innerWidth − rect.right) is reported for diagnostics ONLY
// — it is structurally blind to the native-origin off-screen push (see the
// header). The AUTHORITATIVE on-screen gap is computed in the loop by combining
// this with the preview's native frame from `e2e_panel action:'tiling'`.
const GAP_SAMPLER = `(function(){
  var el = document.querySelector('.moss-control-panel');
  if (!el) return JSON.stringify({ err: 'no .moss-control-panel' });
  var r = el.getBoundingClientRect();
  return JSON.stringify({
    rectRight: Math.round(r.right * 100) / 100,
    scale: window.devicePixelRatio || 1,
    iwGap: Math.round((window.innerWidth - r.right) * 100) / 100,
  });
})()`;
// Parse the preview's NATIVE frame (physical px) out of the tiling_report.
function previewNativeFrame(tilingJson) {
  let report;
  try { report = typeof tilingJson === "string" ? JSON.parse(tilingJson) : tilingJson; }
  catch { return null; }
  const frames = (report && report.frames) || [];
  const preview = frames.find((f) => f.label === "preview");
  return preview ? { x: preview.x, w: preview.w } : null;
}
const SPLIT_SAMPLER = `(function(){
  var slot = document.getElementById('moss-editor-cm');
  var cm = slot ? slot.querySelector('.cm-content') : null;
  return JSON.stringify({ cm: cm ? cm.childElementCount : -1 });
})()`;

async function waitFor(fn, { tries, every, label }) {
  let last;
  for (let i = 0; i < tries; i++) {
    try { last = await fn(); if (last) return last; } catch (e) { last = null; }
    await sleep(every);
  }
  throw new Error(`timed out waiting for ${label}`);
}

async function main() {
  createSite();
  let port = ATTACH_PORT;
  if (!port) {
    log(`launching moss via moss-claude.sh (folder: ${FOLDER})`);
    killSession(); // deterministic fresh session for this checkout's hash
    const st = await launchMoss();
    port = st.mcp_port;
  }
  log(`bridge port ${port}`);
  const bridge = new Bridge(port);
  await bridge.connect();

  // Shell must be up (Interactive folder open).
  await waitFor(async () => (await bridge.execJs('"a"', "preview")) === "a", { tries: 60, every: 500, label: "shell webview" });

  // Deterministic start: no action panel open.
  await fire(bridge, "preview", "close_action_panel", {});
  await sleep(800);

  // Open the editor split on a real source file.
  const tOpen = Date.now();
  await fire(bridge, "preview", "open_editor", { sourcePath: SOURCE, isRoot: false, dirPath: null, dirName: null });
  await waitFor(async () => {
    try { return asObj(await bridge.execJs(SPLIT_SAMPLER, "action-panel")).cm > 0; } catch { return false; }
  }, { tries: 100, every: 150, label: "editor split (.cm-content)" });
  log(`editor split ready in ${Date.now() - tOpen}ms`);
  await sleep(1500); // let the open morph (~300ms) fully settle

  // Ramp 420 → 700 → 420 (29 set_divider_position calls), sampling after each.
  const positions = [RAMP_LOW];
  for (let p = RAMP_LOW + RAMP_STEP; p <= RAMP_HIGH; p += RAMP_STEP) positions.push(p);
  for (let p = RAMP_HIGH - RAMP_STEP; p >= RAMP_LOW; p -= RAMP_STEP) positions.push(p);
  const samples = [];
  for (const pos of positions) {
    // A REAL drag funnels through divider.ts, which writes BOTH the native
    // origin (set_divider_position) AND the CSS inset (setPanelWidthVar ->
    // --preview-width-inset = position, when tiled). The raw e2e command only
    // moves the native origin, so we MUST mirror the inset write here or the
    // body band and the native origin desync — a desync that NEVER happens in a
    // real drag and would manufacture a false off-screen slide on correct code.
    // With both coupled, the broken `right: calc(6px - inset)` still reads
    // off-screen (gap = 6 - inset < 0) while the correct `right: 6px` holds 6px.
    await bridge.execJs(
      `document.body.style.setProperty('--preview-width-inset', ${pos} + 'px'); "set"`,
      "preview"
    );
    // commit:true — each ramp step is a deliberate placement (mirrors a drag
    // release), not a transient morph frame.
    await fire(bridge, "preview", "set_divider_position", { position: pos, commit: true });
    await sleep(STEP_DELAY_MS);
    let s = { pos };
    try {
      // (a) webview-internal logical read (pill right + scale).
      const internal = asObj(await bridge.execJs(GAP_SAMPLER, "preview"));
      if (internal.err) throw new Error(internal.err);
      // (b) preview NATIVE frame (physical px) — sees the off-screen origin push.
      const tiling = await invokeStash(bridge, "preview", "e2e_panel", { action: "tiling" });
      const frame = previewNativeFrame(tiling);
      if (!frame) throw new Error("no preview frame in tiling_report");
      // SCREEN-SPACE on-screen gap (logical px):
      //   pill-right(phys) = preview_native_x + rect.right*scale
      //   window right edge(phys, in the preview's own physical space) = preview_native_w
      //   gap(logical) = (w − (x + rect.right*scale)) / scale
      const scale = internal.scale || 1;
      const pillRightPhys = frame.x + internal.rectRight * scale;
      const gap = Math.round(((frame.w - pillRightPhys) / scale) * 100) / 100;
      s = { pos, gap, iwGap: internal.iwGap, nx: frame.x, nw: frame.w, scale };
    } catch (e) {
      s = { pos, err: e.message };
    }
    samples.push(s);
  }
  log(`samples: ${samples.map((s) => `${s.pos}:${s.err ? "ERR" : s.gap}`).join(" ")}`);
  // Diagnostic: the OLD blind metric, to make the contrast visible in logs.
  log(`iwGap (BLIND, diagnostic only): ${samples.map((s) => `${s.pos}:${s.err ? "ERR" : s.iwGap}`).join(" ")}`);

  // GATE 1: every sample's SCREEN-SPACE on-screen gap within GAP_TARGET ± GAP_TOL.
  // An off-screen pill produces a NEGATIVE / large gap here (it no longer reads a
  // false constant 6), so the broken `right: calc(6px − inset)` can no longer
  // green-light through this gate.
  const bad = samples.filter((s) => s.err != null || Math.abs(s.gap - GAP_TARGET) > GAP_TOL);
  const maxDev = Math.max(...samples.map((s) => (s.err != null ? Infinity : Math.abs(s.gap - GAP_TARGET))));

  // GATE 2: final settled geometry via get_divider_info.
  await sleep(400);
  const info = await invokeStash(bridge, "preview", "get_divider_info", {});
  const finalPos = Array.isArray(info) ? info[0] : NaN;
  const finalOk = Math.abs(finalPos - RAMP_LOW) <= FINAL_TOL;
  log(`final get_divider_info: position=${finalPos} window=${Array.isArray(info) ? info[1] : "?"}`);

  bridge.close();
  if (bad.length === 0 && finalOk) {
    console.log(
      `PASS divider-stability — ${samples.length}/${samples.length} samples within ${GAP_TARGET}±${GAP_TOL}px ` +
        `(max dev ${maxDev.toFixed(2)}px); final divider ${finalPos} (target ${RAMP_LOW}±${FINAL_TOL})`
    );
    return 0;
  }
  if (bad.length > 0) {
    console.log(`FAIL divider-stability — ${bad.length}/${samples.length} samples outside ${GAP_TARGET}±${GAP_TOL}px (max dev ${maxDev === Infinity ? "ERR" : maxDev.toFixed(2)}px): ${bad.map((s) => `${s.pos}:${s.err ? "ERR(" + s.err + ")" : s.gap}`).join(" ")}`);
  }
  if (!finalOk) {
    console.log(`FAIL divider-stability — final divider position ${finalPos}, expected ${RAMP_LOW}±${FINAL_TOL}`);
  }
  return 1;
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
