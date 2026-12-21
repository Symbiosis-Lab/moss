// The bridge-harness client the scripts/e2e/*.cjs gates share: launch moss through
// scripts/moss-claude.sh (keyed to the checkout), talk to its MCP bridge, and
// stop only the processes its own state file records.
const fs = require("fs");
const path = require("path");
const cp = require("child_process");
const crypto = require("crypto");
const WS = globalThis.WebSocket || require("ws");

const REPO = path.resolve(__dirname, "..", "..", "..");
const STATE_FILE = `/tmp/moss-claude-${crypto.createHash("sha1").update(REPO).digest("hex").slice(0, 12)}.json`;
const LAUNCH_TIMEOUT_MS = Number(process.env.MOSS_E2E_LAUNCH_TIMEOUT_MS || 20 * 60 * 1000);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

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

function launchMoss(folder) {
  return new Promise((resolve, reject) => {
    const child = cp.spawn("bash", [path.join(REPO, "scripts", "moss-claude.sh"), folder], {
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
async function waitFor(fn, { tries, every, label }) {
  for (let i = 0; i < tries; i++) {
    try { if (await fn()) return; } catch {}
    await sleep(every);
  }
  throw new Error(`timed out waiting for ${label}`);
}


module.exports = { REPO, STATE_FILE, sleep, Bridge, asObj, invokeStash, waitFor, launchMoss, killSession };
