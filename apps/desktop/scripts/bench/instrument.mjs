/**
 * instrument.mjs — time an editing instrument from the person's gesture to the
 * confirmed paint, on the running app. Used by `rebuild-bench.mjs --instrument`.
 *
 * The rebuild cases start at a file write; an instrument's edit starts earlier,
 * in the editor webview, so this drives the real widget through the MCP
 * bridge (`execute_js`, the protocol in `scripts/bridge-drive.cjs`) and reads
 * each hop where it happens:
 *
 *   editor webview  pointerup, the CodeMirror transaction, each live send,
 *                   the save command's call
 *   file system     the write (`mtimeMs`)
 *   app log         the rebuild's duration (`watcher rebuild finished in N ms`)
 *   shell webview   FileChanged arrival, morph applied, the next frame,
 *                   each live restyle's arrival and the preview's ack
 *
 * Every timestamp is `Date.now()` on the one machine clock. The app log is not
 * used for times: it stamps whole seconds.
 *
 * A window WebKit counts as hidden (covered by other windows, or never shown)
 * throttles timers (100 ms to over a second) and runs no animation frames, so
 * a covered run reports no paint and a slowed autosave timer. For those two
 * numbers, bring both windows to the front before the samples start.
 */
import fs from 'node:fs';
import { focusPointLegs, liveLegs } from './lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** One `execute_js` round trip. The bridge does not await a returned promise, so scripts store results on `window` and a later call reads them. */
export async function bridgeEval(port, windowLabel, script) {
  const ws = new WebSocket(`ws://127.0.0.1:${port}`);
  const id = `bench-${process.pid}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { ws.close(); reject(new Error(`bridge timeout (${windowLabel})`)); }, 20000);
    ws.addEventListener('open', () => ws.send(JSON.stringify({ id, command: 'execute_js', args: { script, windowLabel } })));
    ws.addEventListener('message', (e) => {
      let msg;
      try { msg = JSON.parse(typeof e.data === 'string' ? e.data : e.data.toString()); } catch { return; }
      if (msg.id && msg.id !== id) return;
      clearTimeout(timer);
      ws.close();
      if (msg.success === false) reject(new Error(`bridge (${windowLabel}): ${msg.error}`));
      else resolve(typeof msg.data === 'string' ? msg.data : JSON.stringify(msg.data));
    });
    ws.addEventListener('error', (e) => { clearTimeout(timer); reject(new Error(`bridge ws: ${e.message ?? e}`)); });
  });
}

const json = async (p) => JSON.parse(await p);

/** The shell's recorder: moss events, live restyles and their acks, morphs and the frames after them. */
const SHELL_PROBE = `
if (!window.__veProbe) {
  const P = window.__veProbe = { ready: false, events: [], focus: [], acks: [], frames: [], morphs: [] };
  const frame = (rec) => requestAnimationFrame(() => { rec.raf1 = Date.now(); });
  Promise.all([
    window.__TAURI__.event.listen('moss-event', (e) => P.events.push({ kind: e.payload.kind, t: Date.now() })),
    window.__TAURI__.event.listen('instrument:hero-image-focus', (e) => P.focus.push({ pos: e.payload.position, t: Date.now() })),
  ]).then(() => { P.ready = true; });
  window.addEventListener('message', (e) => {
    const ty = e.data && e.data.type;
    if (ty === 'moss-morph-applied' || ty === 'moss-morph-failed') {
      const rec = { ty, t: Date.now(), raf1: null };
      P.morphs.push(rec);
      frame(rec);
    } else if (ty === 'moss-rpc-result') {
      P.acks.push({ t: Date.now() });
      requestAnimationFrame(() => P.frames.push(Date.now()));
    }
  });
}
return JSON.stringify({ visible: document.visibilityState });`;

/** The editor's driver: a drag on the focus-point widget made of real pointer events. */
const EDITOR_DRIVER = `
// Paced by a MessageChannel, not setTimeout: a covered window throttles timers to a second or more.
const later = (ms, fn) => {
  const due = performance.now() + ms;
  const ch = new MessageChannel();
  ch.port1.onmessage = () => (performance.now() >= due ? fn() : ch.port2.postMessage(0));
  ch.port2.postMessage(0);
};
window.__veDrag = (from, to, steps, stepMs, release) => {
  const R = window.__veDragResult = { sends: [], tUp: null, tTx: null, done: false, err: null };
  const pic = document.querySelector('.cm-focus-point-pic');
  if (!pic) { R.err = 'no focus-point widget'; R.done = true; return; }
  pic.setPointerCapture = () => {};
  const at = (x, y, r = pic.getBoundingClientRect()) => ({ clientX: r.left + r.width * x / 100, clientY: r.top + r.height * y / 100, button: 0, pointerId: 7, isPrimary: true, bubbles: true });
  pic.dispatchEvent(new PointerEvent('pointerdown', at(from.x, from.y)));
  let i = 1;
  const step = () => {
    const x = from.x + (to.x - from.x) * i / steps, y = from.y + (to.y - from.y) * i / steps;
    R.sends.push({ pos: Math.round(x) + '% ' + Math.round(y) + '%', t: Date.now() });
    pic.dispatchEvent(new PointerEvent('pointermove', at(x, y)));
    if (++i <= steps) { later(stepMs, step); return; }
    const end = release || to;
    R.tUp = Date.now();
    pic.dispatchEvent(new PointerEvent('pointerup', at(end.x, end.y)));
    R.tTx = Date.now();
    R.done = true;
  };
  later(stepMs, step);
};
// Tauri's invoke is a non-writable property; its IPC goes out as fetch('ipc://localhost/<command>'),
// so the save call and each live restyle the editor actually emits are read there.
if (!window.__veSaves) {
  window.__veSaves = [];
  window.__veEmits = [];
  const send = window.fetch;
  window.fetch = function (url, ...rest) {
    const u = String((url && url.url) || url);
    if (u.endsWith('/save_editor_content')) window.__veSaves.push(Date.now());
    else if (u.includes('emit')) {
      try {
        const b = JSON.parse(rest[0] && rest[0].body);
        if (b.event === 'instrument:hero-image-focus') window.__veEmits.push({ pos: b.payload.position, t: Date.now() });
      } catch {}
    }
    return send.call(this, url, ...rest);
  };
}
window.__veCaret = (prefix) => {
  const v = document.querySelector('.cm-content').cmTile.view;
  for (let i = 1; i <= v.state.doc.lines; i++) {
    const line = v.state.doc.line(i);
    if (line.text.startsWith(prefix)) { v.dispatch({ selection: { anchor: line.from + 3 } }); return i; }
  }
  return 0;
};
return JSON.stringify({ visible: document.visibilityState });`;

async function waitFor(fn, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const v = await fn();
    if (v) return v;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${label}`);
    await sleep(100);
  }
}

/** Open the editor on `rel`, put the caret on the hero and wait for the focus-point widget. */
async function openOnHero(port, rel) {
  await bridgeEval(port, 'preview', `window.__TAURI__.core.invoke('open_editor', { sourcePath: ${JSON.stringify(rel)}, isRoot: false, takeover: null }); return 'ok';`);
  await waitFor(async () => (await bridgeEval(port, 'action-panel', `return String(!!document.querySelector('.cm-content'))`)) === 'true', 20000, 'the editor');
  const editor = await json(bridgeEval(port, 'action-panel', EDITOR_DRIVER));
  const line = Number(await bridgeEval(port, 'action-panel', `return String(window.__veCaret(':::hero'))`));
  if (!line) throw new Error(`no :::hero line in ${rel}`);
  await waitFor(async () => (await bridgeEval(port, 'action-panel', `return String(!!document.querySelector('.cm-focus-point-pic'))`)) === 'true', 20000, 'the focus-point widget');
  return { line, editorVisible: editor.visible };
}

async function drag(port, from, to, { steps, stepMs, release }) {
  await bridgeEval(port, 'action-panel', `window.__veDrag(${JSON.stringify(from)}, ${JSON.stringify(to)}, ${steps}, ${stepMs}, ${JSON.stringify(release ?? null)}); return 'ok';`);
  const r = await waitFor(async () => {
    const res = await json(bridgeEval(port, 'action-panel', `return JSON.stringify(window.__veDragResult)`));
    return res.done ? res : null;
  }, 30000, 'the drag');
  if (r.err) throw new Error(r.err);
  return r;
}

const shellState = (port) => json(bridgeEval(port, 'preview', `return JSON.stringify(window.__veProbe)`));

/**
 * Run the focus-point instrument: one live drag (no write), then `repeat`
 * releases alternating between two corners, each written, rebuilt and morphed.
 * `rebuildMsSince(cursor)` returns the `watcher rebuild finished in N ms`
 * values logged after a cursor; `cursor()` takes one.
 */
export async function runFocusPoint({ port, vaultFile, rel, repeat, cursor, rebuildMsSince }) {
  const shell = await json(bridgeEval(port, 'preview', SHELL_PROBE));
  await waitFor(async () => (await shellState(port)).ready, 10000, "the shell probe's listeners");
  const { line, editorVisible } = await openOnHero(port, rel);
  console.log(`  editor on ${rel}:${line}; shell ${shell.visible}, editor ${editorVisible}`);

  // Live: 60 moves at 16 ms around the centre, released where it started, so nothing is written.
  // A drag that reaches the shell not at all is redone once (a listener or the frame request not settled yet).
  let live, sends, arrivals, acks, frames;
  for (let attempt = 0; attempt < 2; attempt++) {
    const before = await shellState(port);
    const emitted = Number(await bridgeEval(port, 'action-panel', 'return String(window.__veEmits.length)'));
    live = await drag(port, { x: 50, y: 50 }, { x: 80, y: 30 }, { steps: 60, stepMs: 16, release: { x: 50, y: 50 } });
    await sleep(500);
    const after = await shellState(port);
    arrivals = after.focus.slice(before.focus.length);
    acks = after.acks.slice(before.acks.length);
    frames = after.frames.slice(before.frames.length);
    sends = JSON.parse(await bridgeEval(port, 'action-panel', 'return JSON.stringify(window.__veEmits)')).slice(emitted).filter((e) => e.pos !== null);
    if (arrivals.length) break;
  }
  const liveRows = liveLegs(sends, arrivals, acks, frames);
  const moveGaps = live.sends.slice(1).map((s, i) => s.t - live.sends[i].t);

  const corners = [{ x: 8, y: 12 }, { x: 88, y: 84 }];
  const samples = [];
  for (let i = 0; i < repeat; i++) {
    const to = corners[i % 2];
    const from = corners[(i + 1) % 2];
    const s0 = await shellState(port);
    const c = cursor();
    const mtimeBefore = fs.statSync(vaultFile).mtimeMs;
    const d = await drag(port, from, to, { steps: 6, stepMs: 16 });
    await waitFor(async () => {
      const s = await shellState(port);
      const m = s.morphs.slice(s0.morphs.length).find((x) => x.t > d.tUp && x.ty === 'moss-morph-applied');
      return m && (m.raf1 || !shell.visible || shell.visible === 'hidden' ? { s, m } : null);
    }, 20000, 'the morph after release');
    await sleep(shell.visible === 'visible' ? 100 : 0);
    const s = await shellState(port);
    const m = s.morphs.slice(s0.morphs.length).find((x) => x.t > d.tUp && x.ty === 'moss-morph-applied');
    const fileChanged = s.events.slice(s0.events.length).find((e) => e.kind === 'FileChanged' && e.t > d.tUp);
    const cleared = s.focus.slice(s0.focus.length).find((f) => f.pos === null && f.t >= d.tUp);
    const mtimeMs = Math.round(fs.statSync(vaultFile).mtimeMs);
    const saves = JSON.parse(await bridgeEval(port, 'action-panel', 'return JSON.stringify(window.__veSaves)'));
    const tSave = saves.find((t) => t >= d.tUp);
    if (tSave == null) throw new Error(`sample ${i + 1}: no save_editor_content call after the release`);
    if (mtimeMs === mtimeBefore) throw new Error('the release wrote nothing');
    await sleep(300);
    const rebuilds = rebuildMsSince(c);
    if (!fileChanged || !rebuilds.length) throw new Error(`sample ${i + 1}: no FileChanged or rebuild line`);
    const raw = { tUp: d.tUp, tTx: d.tTx, tSave, mtimeMs, rebuildMs: rebuilds[0], tFileChanged: fileChanged.t, tMorph: m.t, raf1: m.raf1, tCleared: cleared?.t ?? null, rebuilds: rebuilds.length, morphs: s.morphs.length - s0.morphs.length };
    samples.push({ to, raw, legs: focusPointLegs(raw) });
    const l = samples.at(-1).legs;
    console.log(`  [${i + 1}/${repeat}] total ${l.total} ms = tx ${l.transaction} + debounce ${l.debounce} + write ${l.write} + watcher ${l.watcher} + rebuild ${l.rebuild} + morph ${l.morph}${l.paint == null ? '' : ` + paint ${l.paint}`}; old crop shown for ${l.snapBack} ms`);
    // Let the deferred phase and the seal pass before the next release.
    await sleep(2500);
  }
  return { shellVisibility: shell.visible, editorVisibility: editorVisible, live: { rows: liveRows, moveGaps, moves: live.sends.length, sends, arrivals, acks: acks.length, frames: frames.length }, samples };
}
