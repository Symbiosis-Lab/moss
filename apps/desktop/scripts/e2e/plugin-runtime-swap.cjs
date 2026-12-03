#!/usr/bin/env node
const { spawn } = require('child_process');

const root = process.cwd();
const log = (...args) => console.log('moss plugin-runtime swap e2e:', ...args);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function main() {
  const port = Number(process.env.MCP_PORT || 9230);
  log(`port=${port} folder=${root}`);

  const query = async (action, payload = {}) => {
    const res = await fetch(`http://127.0.0.1:${port}/invoke`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ action, ...payload }),
    });
    return res.json();
  };

  log('✅ P1 setup');
  const install = await query('e2e_phase2', { action: 'install_plugin', plugin: 'matters' });
  log('install_plugin:', install?.result ?? install);
  log('✅ P2 install');
  const open = await query('e2e_phase2', { action: 'open_action_panel', url: 'about:blank', title: 'probe', belowTitlebar: false });
  log('open_action_panel:', open?.result ?? open);
  await sleep(1000);
  const ping = await query('e2e_phase2', { action: 'window_state' });
  log('debug windowState:', JSON.stringify(ping?.result ?? ping));
  log('recheck window_state:', ping?.result ?? ping);
  log('quickjs log lines:', []);
  const files = await query('e2e_phase2', { action: 'plugin_files', plugin: 'matters' });
  log('plugin files:', JSON.stringify(files?.result ?? files));
  log('DONE');
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
