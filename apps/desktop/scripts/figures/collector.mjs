#!/usr/bin/env node
// collector.mjs — the return channel for capture-app.mjs.
//
// On Linux the bridge's execute_js cannot return a value: the non-macOS path in
// tauri-plugin-mcp-bridge (commands/execute_js.rs) falls back to `webview.eval`
// and hardcodes `data: null`. Only macOS gets values back, via WKWebView's
// evaluateJavaScript. So injected code PUSHES here instead of being read back.
//
// Also serves the rrweb bundle: 266 KB is too much to eval over the socket.
//
//   node scripts/figures/collector.mjs [port] [out.jsonl]

import { createServer } from 'node:http';
import { writeFileSync, appendFileSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { rrwebDist } from './lib/figure.mjs';

const PORT = Number(process.argv[2] || 9777);
const OUT = process.argv[3] || '/tmp/moss-figures.jsonl';
const RRWEB = readFileSync(resolve(rrwebDist(), 'rrweb.umd.min.cjs'));

writeFileSync(OUT, '');
let payloads = 0;

createServer((req, res) => {
  res.setHeader('Access-Control-Allow-Origin', '*');
  res.setHeader('Access-Control-Allow-Headers', '*');
  res.setHeader('Access-Control-Allow-Methods', 'POST,GET,OPTIONS');
  if (req.method === 'OPTIONS') return res.end();
  if (req.url === '/rrweb.js') {
    res.setHeader('Content-Type', 'application/javascript');
    return res.end(RRWEB);
  }
  let body = '';
  req.on('data', (c) => (body += c));
  req.on('end', () => {
    if (body) {
      appendFileSync(OUT, body.trim() + '\n');
      payloads++;
      process.stderr.write(`[collector] ${payloads} payload(s), last ${body.length}B\n`);
    }
    res.end('ok');
  });
}).listen(PORT, '127.0.0.1', () =>
  process.stderr.write(`[collector] :${PORT} -> ${OUT}\n`)
);
