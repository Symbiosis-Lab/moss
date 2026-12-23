#!/usr/bin/env node
/**
 * window-coordination.cjs — permanent e2e gate for the window model (two
 * persistent windows, static roles). Drives the debug-only `e2e_window` command through
 * the mcp bridge. Cases W1–W7 encode the TWO-WINDOW TARGET behavior: they are
 * the merge gate (`MOSS_E2E_CASES=S` runs the single-window baseline only).
 *
 * Driving a HIDDEN launcher webview is safe: the launcher window hides via
 * window.hide() (orderOut), which does NOT suspend its WKWebView (the shutdown
 * flush relies on the same fact, probe-confirmed — shutdown.rs:151-153).
 *
 * Prereq: moss running via `scripts/moss-claude.sh <folder>` from this
 * worktree, folder OPEN (Interactive).
 * Usage: MOSS_BRIDGE_PORT=<port> MOSS_E2E_FOLDER=<dir> [MOSS_E2E_CASES=W1,W3]
 *        node scripts/e2e/window-coordination.cjs
 * Exit 0 = all selected cases passed; 1 = failure; 2 = transport error.
 */
const fs = require("fs");
const cp = require("child_process");
const WS = globalThis.WebSocket || require("ws");

const ST = (() => { try { const f = cp.execSync("ls -t /tmp/moss-claude-*.json 2>/dev/null").toString().trim().split("\n").filter(Boolean)[0]; return f ? JSON.parse(fs.readFileSync(f, "utf8")) : {}; } catch { return {}; } })();
const PORT = Number(process.env.MOSS_BRIDGE_PORT || ST.mcp_port);
const FOLDER = process.env.MOSS_E2E_FOLDER || ST.folder;
const CASES = (process.env.MOSS_E2E_CASES || "S,W1,W2,W3,W4,W5,W6,W7").split(",");
const LIVE_LABELS = ["preview", "launcher", "action-panel"];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function rpc(payload) {
  return new Promise((resolve, reject) => {
    const id = `e2e-${process.pid}-${Date.now()}-${Math.floor(Math.random() * 1e6)}`;
    const ws = new WS(`ws://127.0.0.1:${PORT}`);
    const timer = setTimeout(() => { try { ws.close(); } catch {} reject(new Error("timeout")); }, 15000);
    const onMsg = (raw) => {
      const text = typeof raw === "string" ? raw : raw && raw.data ? (typeof raw.data === "string" ? raw.data : raw.data.toString()) : raw.toString();
      let msg; try { msg = JSON.parse(text); } catch { return; }
      if (msg.id && msg.id !== id) return;
      clearTimeout(timer); try { ws.close(); } catch {} resolve(msg);
    };
    const send = () => ws.send(JSON.stringify({ ...payload, id }));
    if (ws.addEventListener) { ws.addEventListener("open", send); ws.addEventListener("message", (e) => onMsg(e.data)); ws.addEventListener("error", (e) => { clearTimeout(timer); reject(new Error("ws: " + (e.message || e))); }); }
    else { ws.on("open", send); ws.on("message", onMsg); ws.on("error", (e) => { clearTimeout(timer); reject(new Error("ws: " + e)); }); }
  });
}

async function execJsIn(script, windowLabel) {
  const msg = await rpc({ command: "execute_js", args: { script, windowLabel } });
  if (msg.success === false) throw new Error(msg.error || "execute_js failed");
  return msg.data;
}
async function liveLabel() {
  for (const l of LIVE_LABELS) { try { if ((await execJsIn('"a"', l)) === "a") return l; } catch {} }
  throw new Error("no live webview");
}
async function fire(command, args = {}) {
  const label = await liveLabel();
  await execJsIn(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)},${JSON.stringify(args)}).catch(function(){});"fired"`, label);
}
let seq = 0;
async function query(command, args = {}) {
  const label = await liveLabel();
  const key = `__e2e_${++seq}`;
  await execJsIn(`window.${key}=undefined;window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)},${JSON.stringify(args)}).then(function(r){window.${key}=JSON.stringify({ok:r===undefined?null:r})}).catch(function(e){window.${key}=JSON.stringify({err:(e&&e.toString())||"err"})});"f"`, label);
  for (let i = 0; i < 40; i++) {
    let raw = ""; try { raw = await execJsIn(`window.${key}||""`, label); } catch {}
    if (raw) { const o = JSON.parse(raw); if ("ok" in o) return o.ok; throw new Error(`${command}: ${o.err}`); }
    await sleep(150);
  }
  throw new Error(`${command}: stash never resolved`);
}
const act = (action, arg) => query("e2e_window", { action, arg: arg ?? null });
const actFire = (action, arg) => fire("e2e_window", { action, arg: arg ?? null });
const snap = async () => JSON.parse(await act("snapshot"));

async function pollSnap(pred, { tries = 50, every = 250, label = "" } = {}) {
  let last;
  for (let i = 0; i < tries; i++) {
    try { last = await snap(); if (pred(last)) return last; } catch (e) { last = `err:${e.message}`; }
    await sleep(every);
  }
  throw new Error(`pollSnap(${label}) failed; last ${JSON.stringify(last)}`);
}
async function ensureInteractive(tag) {
  let s = await snap();
  if (s.main_state !== "Interactive") {
    if (!FOLDER) throw new Error("not Interactive and no folder to reopen");
    await fire("launcher_open_recent_folder", { folderPath: FOLDER });
    s = await pollSnap((x) => x.main_state === "Interactive", { label: `${tag}.reopen` });
  }
  return s;
}
async function appSettingsOpenInLauncher() {
  const v = await execJsIn("(window.__moss_debug&&window.__moss_debug.appSettingsOpen&&window.__moss_debug.appSettingsOpen())?1:0", "launcher");
  return Number(v) === 1;
}

const results = [];
const ok = (n, d = "") => { results.push({ n, pass: true }); console.log(`  ✅ ${n}${d ? " — " + d : ""}`); };
const bad = (n, d) => { results.push({ n, pass: false }); console.log(`  ❌ ${n} — ${d}`); };
const want = (cond, n, detail) => (cond ? ok(n) : bad(n, detail));

async function main() {
  console.log(`moss window-coordination e2e: port=${PORT} folder=${FOLDER || "?"} cases=${CASES.join(",")}`);
  if (!PORT) { bad("setup", "no mcp_port"); return finish(); }

  if (CASES.includes("S")) {
    try {
      const s = await snap();
      want(["Interactive", "Launcher", "Dormant", "Absent"].includes(s.main_state), "S. snapshot smoke", JSON.stringify(s));
    } catch (e) { bad("S. snapshot smoke", e.message); }
  }

  // W1 — settings over a live folder is NON-destructive (the headline).
  if (CASES.includes("W1")) {
    try {
      await ensureInteractive("W1");
      await actFire("open_app_settings");
      const s = await pollSnap((x) => x.launcher_visible === true, { label: "W1.launcher" });
      want(s.main_state === "Interactive" && s.preview_alive && s.server_count >= 1,
        "W1. settings-over-preview: workspace survives", JSON.stringify(s));
      want(await appSettingsOpenInLauncher(), "W1. App Settings view open in launcher", "appSettingsOpen=false");
    } catch (e) { bad("W1. settings-over-preview", e.message); }
  }

  // W2 — pick-swap: open folder from the visible launcher → main fronts, launcher hides.
  if (CASES.includes("W2")) {
    try {
      await act("show_launcher");
      await fire("launcher_open_recent_folder", { folderPath: FOLDER });
      const s = await pollSnap((x) => x.main_state === "Interactive" && x.launcher_visible === false, { label: "W2" });
      want(s.main_visible === true, "W2. pick-swap: preview fronts, launcher hides", JSON.stringify(s));
    } catch (e) { bad("W2. pick-swap", e.message); }
  }

  // W3 — close-launcher-only → hidden, process alive, Accessory.
  if (CASES.includes("W3")) {
    try {
      await ensureInteractive("W3");
      await actFire("close_main");
      await pollSnap((x) => x.main_visible === false && !x.preview_alive, { label: "W3.close_main" });
      await act("show_launcher");
      await pollSnap((x) => x.launcher_visible === true, { label: "W3.show" });
      const s = JSON.parse(await act("close_launcher"));
      want(s.launcher_visible === false && s.policy === "Accessory",
        "W3. close-launcher-only → tray-only, process alive", JSON.stringify(s));
      await act("show_launcher"); // process alive + reshow works
      // Poll the settled pair (same reconcile-at-tail reasoning as W4).
      const s2 = await pollSnap(
        (x) => x.launcher_visible === true && x.policy === "Regular",
        { label: "W3.reshow" }
      );
      want(true, "W3. reshow after close → Regular", JSON.stringify(s2));
    } catch (e) { bad("W3. close-launcher-only", e.message); }
  }

  // W4 — close-main with launcher hidden → Dormant + Accessory; Show Window recovers.
  if (CASES.includes("W4")) {
    try {
      await ensureInteractive("W4");
      const s0 = await snap();
      if (s0.launcher_visible) { await act("close_launcher"); }
      await actFire("close_main");
      // Policy is reconciled at the END of the teardown/open tails — a snapshot
      // can land between the state flip and the reconcile, so poll for the
      // SETTLED combination (state + visibility + policy), not a single sample.
      const s = await pollSnap(
        (x) => x.main_state === "Dormant" && x.main_visible === false && x.policy === "Accessory",
        { label: "W4.close" }
      );
      want(s.launcher_visible === false, "W4. close-main → Dormant + Accessory", JSON.stringify(s));
      await actFire("show_window");
      const s2 = await pollSnap(
        (x) => x.main_state === "Interactive" && x.main_visible === true && x.policy === "Regular",
        { label: "W4.showwin", tries: 80 }
      );
      want(true, "W4. tray Show Window → Interactive + Regular", JSON.stringify(s2));
    } catch (e) { bad("W4. close-main / show-window", e.message); }
  }

  // W5 — settings from Dormant: launcher shows with settings; main stays down.
  if (CASES.includes("W5")) {
    try {
      await ensureInteractive("W5");
      await actFire("close_main");
      await pollSnap((x) => x.main_state === "Dormant", { label: "W5.close" });
      await actFire("open_app_settings");
      const s = await pollSnap((x) => x.launcher_visible === true, { label: "W5.settings" });
      want(s.main_visible === false && s.main_state === "Dormant", "W5. settings from Dormant: launcher only", JSON.stringify(s));
      want(await appSettingsOpenInLauncher(), "W5. App Settings open (emit path)", "appSettingsOpen=false");
    } catch (e) { bad("W5. settings from Dormant", e.message); }
  }

  // W6 — re-publish: pick while a folder is open → workspace swaps, launcher hides.
  if (CASES.includes("W6")) {
    try {
      await ensureInteractive("W6");
      await act("show_launcher");
      await fire("launcher_open_recent_folder", { folderPath: FOLDER });
      const s = await pollSnap((x) => x.main_state === "Interactive" && x.launcher_visible === false, { label: "W6" });
      want(s.preview_alive && s.server_count >= 1, "W6. re-publish from launcher over open folder", JSON.stringify(s));
    } catch (e) { bad("W6. re-publish", e.message); }
  }

  // W7 — settings ∥ open race: no panic, coherent end state (the destructive
  // path no longer exists, so this is a smoke, not a gen-guard proof).
  if (CASES.includes("W7")) {
    try {
      await ensureInteractive("W7");
      await Promise.all([
        actFire("open_app_settings"),
        fire("launcher_open_recent_folder", { folderPath: FOLDER }),
      ]);
      const s = await pollSnap((x) => x.main_state === "Interactive" && x.preview_alive, { label: "W7", tries: 80 });
      want(true, "W7. settings∥open race: Interactive + preview alive", JSON.stringify(s));
    } catch (e) { bad("W7. race", e.message); }
  }

  // V3B — manual on-device aid (NOT in the default case list): fullscreen the
  // preview, then open Settings; the human/agent reads the screencapture to
  // decide the fullscreen flow (launcher over fullscreen Space vs exit-first fallback).
  if (CASES.includes("V3B")) {
    try {
      await ensureInteractive("V3B");
      await act("set_fullscreen", "true");
      await sleep(1500);
      await actFire("open_app_settings");
      await sleep(1500);
      cp.execSync("screencapture -x /tmp/v3b.png");
      ok("V3B. captured /tmp/v3b.png — read it: launcher visible+usable with the fullscreen preview?");
      await act("set_fullscreen", "false");
    } catch (e) { bad("V3B. fullscreen capture", e.message); }
  }

  finish();
}
function finish() {
  const p = results.filter((r) => r.pass).length;
  console.log(`\n${p}/${results.length} cases passed`);
  process.exit(results.length && results.every((r) => r.pass) ? 0 : 1);
}
main().catch((e) => { console.error("transport/setup error:", e.message); process.exit(2); });
