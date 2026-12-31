// Registered only for the article that hosts the threaded engine. Leave other pages and assets alone.
self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.mode !== 'navigate' || new URL(request.url).pathname !== new URL(self.registration.scope).pathname) return;
  event.respondWith((async () => {
    const response = await fetch(request);
    if (!response.ok || response.redirected) return response;
    const headers = new Headers(response.headers);
    headers.set('Cross-Origin-Opener-Policy', 'same-origin');
    headers.set('Cross-Origin-Embedder-Policy', 'require-corp');
    headers.delete('Content-Encoding');
    headers.delete('Content-Length');
    return new Response(response.body, { headers, status: response.status });
  })());
});
