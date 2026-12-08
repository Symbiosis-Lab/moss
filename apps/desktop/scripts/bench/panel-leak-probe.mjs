#!/usr/bin/env node
// Open and close the action panel N times in a release moss and report the
// WebContent processes the app is responsible for, before and after. A panel
// that leaks leaves one more process, and its page's memory, per close.
// `popup` also opens a sign-in pop-up from the panel each cycle, which the
// panel's close takes with it.
//
//   node scripts/bench/panel-leak-probe.mjs <moss binary> <identifier> [cycles=20] [panel|popup]
//
// macOS only. The binary must be built with `--features custom-protocol,mcp`
// and with <identifier> baked in (TAURI_CONFIG='{"identifier":"…"}'), so it
// cannot hand its launch to another running moss.
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const [bin, identifier, cyclesArg, mode = 'panel'] = process.argv.slice(2);
if (!bin || !identifier || process.platform !== 'darwin') {
  console.error('usage (macOS): panel-leak-probe.mjs <moss binary> <identifier> [cycles]');
  process.exit(2);
}
const cycles = Number(cyclesArg ?? 20);
const binary = fs.realpathSync(bin);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const sh = (cmd, args) => spawnSync(cmd, args, { encoding: 'utf8' }).stdout ?? '';

// LaunchServices stalls in dyld on a bundle whose executable symlinks onto
// another volume, so the bundle sits beside the binary with a hard link.
const app = path.join(path.dirname(binary), `panel-leak-probe-${identifier}.app`);
if (sh('pgrep', ['-f', `${app}/Contents/MacOS/moss`]).trim()) {
  console.error(`${app} is already running, left by an earlier run: quit it first`);
  process.exit(1);
}
fs.rmSync(app, { recursive: true, force: true });
fs.mkdirSync(path.join(app, 'Contents/MacOS'), { recursive: true });
fs.writeFileSync(path.join(app, 'Contents/Info.plist'), `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>moss</string>
<key>CFBundleIdentifier</key><string>${identifier}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
`);
fs.linkSync(binary, path.join(app, 'Contents/MacOS/moss'));

const vault = fs.mkdtempSync(path.join(os.tmpdir(), 'panel-leak-probe-'));
fs.writeFileSync(path.join(vault, 'index.md'), '---\ntitle: probe\n---\n\nprobe\n');
execFileSync('open', ['-n', '-a', app, '--env', 'MCP_BRIDGE_PORT=9481', '--args', vault]);

let pid, port;
for (let i = 0; i < 120 && !port; i++) {
  await sleep(500);
  pid ??= Number(sh('pgrep', ['-f', `${app}/Contents/MacOS/moss`]).split('\n')[0]) || undefined;
  if (pid) port = sh('lsof', ['-nP', '-a', '-p', String(pid), '-iTCP', '-sTCP:LISTEN']).match(/:(\d+) \(LISTEN\)/)?.[1];
}
if (!port) {
  console.error(`no MCP bridge after 60 s (pid ${pid ?? 'none'}): was the binary built with --features mcp?`);
  if (pid) process.kill(pid);
  process.exit(1);
}
await sleep(6000);

// WebKit's helpers are launchd children, so they are found by responsible pid.
const RESPONSIBLE = `import ctypes,sys
f=ctypes.CDLL(None).responsibility_get_pid_responsible_for_pid
f.restype=ctypes.c_int; f.argtypes=[ctypes.c_int]
print(" ".join(a for a in sys.argv[2:] if f(int(a))==int(sys.argv[1])))`;
function webContent() {
  const candidates = sh('pgrep', ['-f', 'com.apple.WebKit.WebContent']).split('\n').filter(Boolean);
  const pids = sh('python3', ['-I', '-c', RESPONSIBLE, String(pid), ...candidates]).split(' ').filter((p) => p.trim());
  const mb = pids.reduce((sum, p) => {
    const m = sh('footprint', ['-p', p.trim()]).match(/Footprint:\s*([\d.]+)\s*(KB|MB|GB)/);
    return sum + (m ? Number(m[1]) * { KB: 1 / 1024, MB: 1, GB: 1024 }[m[2]] : 0);
  }, 0);
  return `webcontent=${pids.length} webcontent_mb=${mb.toFixed(0)}`;
}

function invoke(script, windowLabel = 'preview') {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${port}`);
    const timer = setTimeout(() => reject(new Error('bridge timeout')), 30000);
    ws.onopen = () => ws.send(JSON.stringify({ id: 'p', command: 'execute_js', args: { script, windowLabel } }));
    ws.onmessage = () => { clearTimeout(timer); ws.close(); resolve(); };
    ws.onerror = (e) => { clearTimeout(timer); reject(e.error ?? new Error('bridge error')); };
  });
}
const open = (url) => invoke(`window.__TAURI__.core.invoke('open_action_panel', { url: ${JSON.stringify(url)}, title: null, belowTitlebar: true })`);
// A remote page cannot answer the bridge, which then holds the app's main
// thread for its 10 s script timeout, so each call allows 30 s.
const popup = (url) => invoke(`window.open(${JSON.stringify(url)}, '_blank', 'width=480,height=480')`, 'browser-panel').catch(() => {});
const close = () => invoke(`window.__TAURI__.core.invoke('close_action_panel')`);

try {
  console.log(`start ${webContent()}`);
  for (let c = 1; c <= cycles; c++) {
    await open(`https://example.com/?c=${c}`);
    await sleep(4000);
    if (mode === 'popup') {
      await popup(`https://example.org/?c=${c}`);
      await sleep(12000);
    }
    if (c === 1) console.log(`${mode} open ${webContent()}`);
    await close();
    await sleep(3000);
    if (c % 5 === 0) console.log(`after close ${c} ${webContent()}`);
  }
  await sleep(8000);
  console.log(`end ${webContent()}`);
} finally {
  process.kill(pid);
  fs.rmSync(app, { recursive: true, force: true });
  fs.rmSync(vault, { recursive: true, force: true });
}
