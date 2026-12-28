import { makeWasi, createFsProxy, defaultFs } from './fs.js';
const fsProxy = createFsProxy(defaultFs);
onmessage = (e) => {
  const { role, mod, memory, counter, args, threads, tid, startArg } = e.data;
  const out = (fd, s) => postMessage({ out: [fd, s] });
  const wasi = makeWasi({ args, threads, fsProxy, onOut: out });
  const imports = wasi.getImportObject ? wasi.getImportObject() : { wasi_snapshot_preview1: wasi.wasiImport };
  imports.env = { memory };
  if (e.data.trace) {
    const wi = imports.wasi_snapshot_preview1; const dec = new TextDecoder();
    for (const k of Object.keys(wi)) { const f = wi[k]; if (typeof f !== 'function') continue;
      wi[k] = (...a) => { const r = f(...a); if (r !== 0 && k !== 'fd_close') { let p = ''; if (k.startsWith('path_')) { try { p = (() => { const [o, n] = ['path_filestat_get','path_open'].includes(k) ? [a[2], a[3]] : [a[1], a[2]]; return dec.decode(new Uint8Array(memory.buffer, o, n).slice()); })(); } catch {} } out(2, `TRACE ${k}(${a.slice(0, k === 'path_open' ? 9 : 3).join(',')}) ${p} -> ${r}\n`); } return r; }; } }
  imports.wasi = { 'thread-spawn': (arg) => {
    const t = Atomics.add(counter, 0, 1);
    const live = Atomics.add(counter, 1, 1) + 1;
    for (let p = Atomics.load(counter, 2); live > p && Atomics.compareExchange(counter, 2, p, live) !== p; p = Atomics.load(counter, 2));
    postMessage({ spawn: { tid: t, startArg: arg } });
    return t;
  } };
  const inst = new WebAssembly.Instance(mod, imports);
  if (role === 'main') {
    const t0 = performance.now();
    let code, trap;
    try { code = wasi.start(inst); } catch (err) { trap = String(err && err.stack || err); code = 134; }
    postMessage({ done: { code, ms: Math.round(performance.now() - t0), trap } });
  } else {
    wasi.initialize({ exports: { memory } });
    try { inst.exports.wasi_thread_start(tid, startArg); } catch (err) { postMessage({ err: `thread ${tid}: ${err && err.stack || err}` }); }
    Atomics.sub(counter, 1, 1);
  }
};
