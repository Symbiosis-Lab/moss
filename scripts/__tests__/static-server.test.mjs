// The render gates' static server exits once the process that started it is gone, so it never holds
// a gate port for the next run.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import net from 'node:net';
import { fileURLToPath } from 'node:url';

const SERVER = fileURLToPath(new URL('../../tests/support/static-server.py', import.meta.url));

function freePort() {
  return new Promise((resolve) => {
    const s = net.createServer().listen(0, () => { const { port } = s.address(); s.close(() => resolve(port)); });
  });
}
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };
const ppid = (pid) => Number(execFileSync('ps', ['-o', 'ppid=', '-p', String(pid)], { encoding: 'utf8' }).trim());
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function gone(pid, ms = 5000) {
  for (let t = 0; t < ms && alive(pid); t += 100) await sleep(100);
  return !alive(pid);
}

test('it exits when its starter is killed', async () => {
  const port = await freePort();
  const starter = spawn('sh', ['-c', `python3 "${SERVER}" ${port} >/dev/null 2>&1 & echo $!; exec sleep 60`], { stdio: ['ignore', 'pipe', 'ignore'] });
  const pid = Number((await new Promise((r) => starter.stdout.once('data', r))).toString());
  await sleep(1000);
  starter.kill('SIGKILL');
  try { assert.ok(await gone(pid), 'the server outlived its starter'); } finally { if (alive(pid)) process.kill(pid); }
});

test('it exits when its starter was gone before it began watching', async (t) => {
  const port = await freePort();
  // The shell backgrounds the server and exits at once: the server starts life an orphan.
  const pid = Number(execFileSync('sh', ['-c', `python3 "${SERVER}" ${port} >/dev/null 2>&1 & echo $!`], { encoding: 'utf8' }).trim());
  await sleep(300);
  if (alive(pid) && ppid(pid) !== 1) {
    process.kill(pid);
    t.skip('orphans here go to a subreaper, not pid 1');
    return;
  }
  try { assert.ok(await gone(pid), 'an orphaned server kept its port'); } finally { if (alive(pid)) process.kill(pid); }
});
