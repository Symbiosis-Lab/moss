// Gives the playground cross-origin isolation (the host sends no headers) and serves ./site/ from the Cache API, where the page stores each build.
const SCOPE = new URL('./', self.location).pathname;
const SITE = SCOPE + 'site/';
const DEMO = SCOPE + 'demo/';
const FOLDER = SCOPE + 'folder/';
self.addEventListener('message', e => {
  if (e.data?.previewId && e.source?.url.startsWith(self.registration.scope)) e.ports[0]?.postMessage(e.source.id);
});

async function previewFile(id, urls) {
  const owner = await self.clients.get(id);
  if (!owner || !owner.url.startsWith(self.registration.scope)) return null;
  return new Promise(resolve => {
    const channel = new MessageChannel();
    const finish = data => { clearTimeout(timeout); channel.port1.close(); resolve(data); };
    const timeout = setTimeout(() => finish(null), 10000);
    channel.port1.onmessage = ({ data }) => finish(data);
    owner.postMessage({ previewFiles: urls }, [channel.port2]);
  });
}
const TYPES = { html: 'text/html; charset=utf-8', css: 'text/css; charset=utf-8', js: 'text/javascript; charset=utf-8', json: 'application/json', xml: 'application/xml', svg: 'image/svg+xml', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', ico: 'image/x-icon', txt: 'text/plain; charset=utf-8', woff2: 'font/woff2', woff: 'font/woff' };
const isolate = (h) => { h.set('Cross-Origin-Opener-Policy', 'same-origin'); h.set('Cross-Origin-Embedder-Policy', 'require-corp'); h.set('Cross-Origin-Resource-Policy', 'same-origin'); return h; };

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));

// moss writes root-absolute URLs (/_moss/style.css, /about/) and has no base-path setting, so they are pointed into ./site/ on the way out.
const rebase = (text, ext, root) => ext === 'html'
  ? text.replace(/(\b(?:href|src|content|action|poster)=["'])\/(?!\/)/g, '$1' + root)
  : ext === 'css' ? text.replace(/(url\(["']?)\/(?!\/)/g, '$1' + root) : null;

// The page moss's own preview server answers with for an address the build has no page at.
const MISSING = '<!DOCTYPE html>\n<html><head><meta charset="UTF-8"><meta name="moss-not-found" content="1"><title>Not Found</title>\n<style>body{font-family:system-ui,sans-serif;display:flex;align-items:center;justify-content:center;min-height:80vh;color:#888}.msg{text-align:center}h1{font-size:4rem;margin:0;font-weight:200}p{margin:.5rem 0 0}</style>\n</head><body><div class="msg"><h1>404</h1><p>{}</p></div></body></html>';
async function fromBuild(pathname, root) {
  const base = decodeURIComponent(pathname);
  const tries = base.endsWith('/') ? [base + 'index.html'] : [base, base + '/index.html', base + '.html'];
  const urls = tries.map(path => new URL(path, self.location.origin).href);
  let hit, file;
  if (root === SITE) {
    const cache = await caches.open('moss-site');
    for (file of urls) {
      hit = await cache.match(file);
      if (hit) break;
    }
  } else {
    const id = base.slice(root.length).split('/')[0];
    root += encodeURIComponent(id) + '/';
    const result = await previewFile(id, urls);
    if (result) {
      file = result[0];
      hit = new Response(result[1]);
    }
  }
  if (hit) {
    const ext = file.split('.').pop().toLowerCase();
    const body = rebase(ext === 'html' || ext === 'css' ? await hit.text() : '', ext, root) ?? hit.body;
    return new Response(body, { headers: isolate(new Headers({ 'Content-Type': TYPES[ext] || 'application/octet-stream', 'Cache-Control': 'no-store' })) });
  }
  return new Response(MISSING.replace('{}', base.slice(root.length - 1).replace(/[&<>]/g, (c) => `&#${c.charCodeAt(0)};`)), { status: 404, headers: isolate(new Headers({ 'Content-Type': TYPES.html })) });
}

// A file named by its digest (the engine, a pack) never changes, so it is kept in the Cache API: the HTTP cache may skip a file this large.
const IMMUTABLE = /^(packs\/|moss-cli-[0-9a-f]{12}\.wasm$)/;
async function immutable(request) {
  const cache = await caches.open('moss-immutable');
  const hit = await cache.match(request.url);
  if (hit) return hit;
  const r = await withIsolation(request);
  if (r.ok) {
    // drop the copies a redeploy replaced: same name, another digest
    const stem = request.url.replace(/-[0-9a-f]{12}\.\w+$/, '-');
    for (const k of await cache.keys()) if (k.url !== request.url && k.url.startsWith(stem)) await cache.delete(k);
    await cache.put(request.url, r.clone());
  }
  return r;
}

async function withIsolation(request) {
  let r = await fetch(request);
  // WebKit sends a worker script's own revalidation through here and gets a bodiless 304 back; the worker needs the script itself.
  if (r.status === 304) r = await fetch(request.url, { cache: 'no-cache', credentials: request.credentials });
  if (r.status === 0 || r.type === 'opaque' || r.type === 'opaqueredirect') return r;
  const h = isolate(new Headers(r.headers));
  h.delete('Content-Encoding'); h.delete('Content-Length');
  return new Response([101, 103, 204, 205, 304].includes(r.status) ? null : r.body, { status: r.status, statusText: r.statusText, headers: h });
}

self.addEventListener('fetch', (e) => {
  const req = e.request;
  if (req.cache === 'only-if-cached' && req.mode !== 'same-origin') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin || !url.pathname.startsWith(SCOPE)) return;
  const root = [SITE, DEMO, FOLDER].find(path => url.pathname.startsWith(path));
  e.respondWith(root ? fromBuild(url.pathname, root) : IMMUTABLE.test(url.pathname.slice(SCOPE.length)) ? immutable(req) : withIsolation(req));
});
