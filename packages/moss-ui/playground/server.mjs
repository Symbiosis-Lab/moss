// Test host: sub-path, NO isolation headers, x.br for a browser that accepts br (Caddy `precompressed br`) else on-the-fly gzip, and the docs host's caching (max-age=300, weak ETag, 304 on revalidation: WebKit revalidates the worker script). usage: node server.mjs <port>
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'; import zlib from 'node:zlib';
const root = path.resolve(process.argv[3] || 'dist'), BASE = '/docs/playground/';
const T = { html: 'text/html', css: 'text/css', js: 'text/javascript', json: 'application/json', wasm: 'application/wasm', md: 'text/markdown' };
const stats = { wire: {}, sent: {} };
http.createServer((req, res) => {
  let u;
  try { u = decodeURIComponent(req.url.split('?')[0]); }
  catch { res.writeHead(400); return res.end(); }
  if (u === '/test-window') {
    res.writeHead(200, { 'Content-Type': 'text/html', 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' });
    return res.end('<!doctype html><body></body>');
  }
  if (u === '/__stats') { res.end(JSON.stringify(stats)); return; }
  if (!u.startsWith(BASE)) { res.writeHead(404); return res.end('outside base'); }
  let rel = u.slice(BASE.length) || 'index.html'; if (rel.endsWith('/')) rel += 'index.html';
  const file = path.join(root, rel);
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); return res.end('nope'); }
  const br = /\bbr\b/.test(req.headers['accept-encoding'] || '') && fs.existsSync(file + '.br');
  const st = fs.statSync(file), enc = br ? 'br' : 'gzip', etag = `W/"${st.size.toString(36)}-${st.mtimeMs.toString(36)}-${enc}"`;
  const h = { 'Content-Type': T[rel.split('.').pop()] || 'application/octet-stream', 'Cache-Control': 'public, max-age=300', ETag: etag, 'Last-Modified': st.mtime.toUTCString(), 'Content-Encoding': enc, Vary: 'Accept-Encoding' };
  if (req.headers['if-none-match'] === etag) { delete h['Content-Encoding']; res.writeHead(304, h); return res.end(); }
  stats.sent[rel] = (stats.sent[rel] || 0) + 1;
  if (br) { const size = fs.statSync(file + '.br').size; res.writeHead(200, { ...h, 'Content-Length': size }); stats.wire[rel] = size; return fs.createReadStream(file + '.br').pipe(res); }
  res.writeHead(200, h);
  let n = 0; const gz = zlib.createGzip({ level: 6 });
  gz.on('data', (c) => { n += c.length; }); gz.on('end', () => { stats.wire[rel] = n; });
  gz.pipe(res); fs.createReadStream(file).pipe(gz);
}).listen(+process.argv[2], '127.0.0.1');
