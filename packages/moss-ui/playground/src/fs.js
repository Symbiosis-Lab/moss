// shared helpers: memfs volume loading on the page; fs proxy + WASI in workers
import { memfs, fs as defaultFs } from '@napi-rs/wasm-runtime/fs';
import { createOnMessage, createFsProxy } from './fs-proxy.gen.js';
import { WASI } from '@tybys/wasm-util';
export { createOnMessage, createFsProxy, WASI, memfs, defaultFs };
export const ENV = (threads) => ({ HOME: '/home', TMPDIR: '/tmp', MOSS_PACK_DIR: '/packs', NO_COLOR: '1', ...(threads ? { MOSS_THREADS: String(threads) } : {}) });
export function makeWasi({ args, threads, fsProxy, onOut }) {
  return new WASI({
    version: 'preview1', args: ['moss', ...args], env: ENV(threads),
    preopens: { '/site': '/site', '/home': '/home', '/tmp': '/tmp', '/packs': '/packs' },
    // the proxy answers every property with a function; wasm-util reads fs.constants.O_CREAT and would get undefined
    fs: new Proxy(fsProxy, { get: (t, p) => (p === 'constants' ? defaultFs.constants : t[p]) }), returnOnExit: true,
    print: (s) => onOut && onOut(1, s), printErr: (s) => onOut && onOut(2, s),
  });
}
