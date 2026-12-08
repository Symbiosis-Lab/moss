#!/usr/bin/env node
/**
 * bridge-drive.cjs — drive the moss MCP bridge (tauri-plugin-mcp-bridge) WS
 * headlessly, so an agent can execute JS / invoke commands / read state in the
 * running dev app without the MCP tools registered in-session.
 *
 * Protocol (from packages/tauri-plugin-mcp-bridge/src/websocket.rs):
 *   send: {"id","command","args"}
 *   execute_js  args: {script, windowLabel}     -> {id, success, data, error}
 *   invoke_tauri args: {command, args, windowLabel}
 *
 * Port: read from the newest /tmp/moss-claude-*.json (mcp_port), or $MOSS_BRIDGE_PORT.
 *
 * Usage:
 *   node scripts/bridge-drive.cjs execute_js '<js>' [windowLabel=action-panel]
 *   node scripts/bridge-drive.cjs invoke_tauri '<tauriCmd>' '<jsonArgs>' [windowLabel=preview]
 *   node scripts/bridge-drive.cjs raw '<json-command>'
 * Prints the bridge response JSON to stdout. Exit 0 on success, 1 on command
 * error, 2 on transport error/timeout.
 */
const fs = require('fs');
const cp = require('child_process');

function port() {
  if (process.env.MOSS_BRIDGE_PORT) return Number(process.env.MOSS_BRIDGE_PORT);
  const files = cp.execSync('ls -t /tmp/moss-claude-*.json 2>/dev/null')
    .toString().trim().split('\n').filter(Boolean);
  if (!files.length) throw new Error('no /tmp/moss-claude-*.json state file; is moss running via moss-claude.sh?');
  return JSON.parse(fs.readFileSync(files[0], 'utf8')).mcp_port;
}

const [, , command, a1, a2, a3] = process.argv;
let payload;
if (command === 'execute_js') {
  payload = { command, args: { script: a1, windowLabel: a2 || 'action-panel' } };
} else if (command === 'invoke_tauri') {
  payload = { command, args: { command: a1, args: a2 ? JSON.parse(a2) : {}, windowLabel: a3 || 'preview' } };
} else if (command === 'raw') {
  payload = JSON.parse(a1);
} else {
  console.error('usage: bridge-drive.cjs execute_js <js> [windowLabel] | invoke_tauri <cmd> <jsonArgs> [windowLabel] | raw <json>');
  process.exit(2);
}

const id = `drive-${process.pid}-${Date.now()}`;
payload.id = id;

const WS = globalThis.WebSocket || require('ws');
const ws = new WS(`ws://127.0.0.1:${port()}`);
const timer = setTimeout(() => { console.error('timeout waiting for bridge response'); process.exit(2); }, 20000);

ws.addEventListener
  ? ws.addEventListener('open', () => ws.send(JSON.stringify(payload)))
  : ws.on('open', () => ws.send(JSON.stringify(payload)));

function onMessage(raw) {
  const text = typeof raw === 'string' ? raw : (raw && raw.data ? (typeof raw.data === 'string' ? raw.data : raw.data.toString()) : raw.toString());
  let msg;
  try { msg = JSON.parse(text); } catch { return; }
  if (msg.id && msg.id !== id) return;
  clearTimeout(timer);
  process.stdout.write(JSON.stringify(msg, null, 2) + '\n');
  try { ws.close(); } catch {}
  process.exit(msg.success === false ? 1 : 0);
}
ws.addEventListener ? ws.addEventListener('message', (e) => onMessage(e.data)) : ws.on('message', onMessage);

function onErr(e) { console.error('ws error:', (e && (e.message || e.error || e)) || e); process.exit(2); }
ws.addEventListener ? ws.addEventListener('error', onErr) : ws.on('error', onErr);
