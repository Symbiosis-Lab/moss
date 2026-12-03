#!/usr/bin/env node
/**
 * passkey-probe.cjs — what moss's sign-in surfaces tell a page about passkeys.
 *
 * A sign-in page (Google behind LinkedIn's or X's "Continue with Google")
 * offers a passkey whenever `PublicKeyCredential` exists, from another device
 * if not this one, so an unentitled WKWebView, which reports no platform
 * authenticator, is still offered one it cannot complete. A sign-in on that
 * path fails in the owner's hands while every local page set passes. This
 * opens a loopback probe page in the browser panel and in a pop-up it opens,
 * and fails when either is offered a passkey.
 *
 * Bridge harness like browser-panel.cjs: macOS, a `--features mcp` build
 * launched by scripts/moss-claude.sh for this checkout; manual or agent-run,
 * not CI. A surface that never reports fails the run.
 *
 *   node scripts/e2e/passkey-probe.cjs           # MOSS_BRIDGE_PORT=<port> attaches
 *
 * Writes the reports as JSON to MOSS_PROBE_OUT when set. Exit 0 when both surfaces
 * reported and neither is offered a passkey, 1 when one is, 2 when a surface
 * never reported or the harness failed.
 */
const fs = require("fs");
const http = require("http");
const os = require("os");
const path = require("path");
const { Bridge, invokeStash, waitFor, launchMoss, killSession } = require("./lib/bridge.cjs");

const ATTACH_PORT = process.env.MOSS_BRIDGE_PORT ? Number(process.env.MOSS_BRIDGE_PORT) : null;
const log = (m) => console.log(`[passkey-probe] ${m}`);

const PAGE = `<!doctype html><meta charset="utf-8"><title>passkey probe</title>
<button id="open">Open pop-up</button>
<script>
(async () => {
  const where = new URLSearchParams(location.search).get("where");
  const r = { where, ua: navigator.userAgent, publicKeyCredential: typeof window.PublicKeyCredential,
    credentialsGet: typeof (navigator.credentials && navigator.credentials.get) };
  const ask = async (fn) => { try { return fn ? await fn.call(PublicKeyCredential) : null; } catch (e) { return "error: " + e; } };
  r.platformAuthenticator = await ask(window.PublicKeyCredential && PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable);
  r.conditionalMediation = await ask(window.PublicKeyCredential && PublicKeyCredential.isConditionalMediationAvailable);
  await fetch("/report", { method: "POST", body: JSON.stringify(r) });
  document.getElementById("open").onclick = () => window.open("/probe?where=popup", "probe", "width=480,height=600");
})();
</script>`;

/** A page that can see the API is offered a passkey; the authenticator answer is only reported. */
const offered = (r) => r.publicKeyCredential !== "undefined";

function serve(reports) {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      if (req.method === "POST" && req.url === "/report") {
        let body = "";
        req.on("data", (d) => (body += d));
        req.on("end", () => { try { const r = JSON.parse(body); reports[r.where] = r; } catch {} res.end("ok"); });
        return;
      }
      res.setHeader("content-type", "text/html");
      res.end(PAGE);
    });
    server.listen(0, "127.0.0.1", () => resolve(server));
  });
}

/** 1 if a surface is offered a passkey, else 2 if one never reported, else 0. */
function verdict(reports) {
  let offeredOne = false, missing = false;
  const lines = [];
  for (const where of ["panel", "popup"]) {
    const r = reports[where];
    if (!r) { missing = true; lines.push(`${where}: not reached`); continue; }
    const bad = offered(r);
    offeredOne ||= bad;
    lines.push(`${where}: ${bad ? "FAIL offered a passkey" : "ok"} · PublicKeyCredential ${r.publicKeyCredential} · platform authenticator ${r.platformAuthenticator} · conditional ${r.conditionalMediation} · ${r.ua}`);
  }
  return { code: offeredOne ? 1 : missing ? 2 : 0, lines };
}

async function main() {
  const reports = {};
  const server = await serve(reports);
  const url = `http://127.0.0.1:${server.address().port}/probe?where=panel`;
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "passkey-probe-"));
  fs.writeFileSync(path.join(folder, "index.md"), "# Probe\n");
  let port = ATTACH_PORT;
  try {
    if (!port) {
      killSession();
      port = (await launchMoss(folder)).mcp_port;
    }
    const bridge = new Bridge(port);
    await bridge.connect();
    await waitFor(async () => (await bridge.execJs('"a"', "preview")) === "a", { tries: 60, every: 500, label: "shell webview" });
    await invokeStash(bridge, "preview", "open_action_panel", { url, title: null, belowTitlebar: true }, "__probe_open");
    await waitFor(async () => !!reports.panel, { tries: 60, every: 500, label: "the panel's report" });
    // A script click is not a person's gesture, so WebKit may refuse the pop-up; that is reported, not passed.
    await bridge.execJs(`(function(){ document.getElementById("open").click(); return "clicked"; })()`, "browser-panel");
    await waitFor(async () => !!reports.popup, { tries: 20, every: 500, label: "the pop-up's report" }).catch(() => {});
    bridge.close();
  } finally {
    server.close();
    if (!ATTACH_PORT) killSession();
    fs.rmSync(folder, { recursive: true, force: true });
  }
  if (process.env.MOSS_PROBE_OUT) fs.writeFileSync(process.env.MOSS_PROBE_OUT, JSON.stringify(reports, null, 1));
  const { code, lines } = verdict(reports);
  lines.forEach(log);
  return code;
}

if (require.main === module) {
  main().then((code) => process.exit(code)).catch((e) => {
    console.error(`[passkey-probe] harness failure: ${e.message}`);
    process.exit(2);
  });
}
module.exports = { verdict };
