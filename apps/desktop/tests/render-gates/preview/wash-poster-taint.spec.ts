import { test, expect } from '../../support/browser-test';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';

// A 1x1 PNG, served from a second origin (another port) as the `moss-starter://` posters are.
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');

const listen = (handler: Parameters<typeof createServer>[1]) =>
  new Promise<Server>((res) => { const s = createServer(handler); s.listen(0, '127.0.0.1', () => res(s)); });

let images: Server;
let pages: Server;
test.beforeAll(async () => {
  images = await listen((req, res) => {
    // /cors answers like the poster scheme does (`Access-Control-Allow-Origin: *`); /plain does not
    res.writeHead(200, { 'Content-Type': 'image/png', ...(req.url === '/cors.png' ? { 'Access-Control-Allow-Origin': '*' } : {}) });
    res.end(PNG);
  });
  pages = await listen((_req, res) => { res.writeHead(200, { 'Content-Type': 'text/html' }); res.end('<!doctype html><body></body>'); });
});
test.afterAll(() => { images.close(); pages.close(); });

/** Draws the image into a canvas (as PrintCache does) and uploads that canvas the way the engine's `upload` does. */
async function upload(page: import('@playwright/test').Page, path: string, crossOrigin: boolean): Promise<string> {
  await page.goto(`http://127.0.0.1:${(pages.address() as AddressInfo).port}/`);
  return page.evaluate(async ({ url, crossOrigin }) => {
    const img = new Image();
    if (crossOrigin) img.crossOrigin = 'anonymous';
    img.src = url;
    await img.decode();
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 4;
    canvas.getContext('2d')!.drawImage(img, 0, 0, 4, 4);
    const gl = document.createElement('canvas').getContext('webgl2')!;
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    try { gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvas); return 'ok'; }
    catch (e) { return (e as Error).name; }
  }, { url: `http://127.0.0.1:${(images.address() as AddressInfo).port}${path}`, crossOrigin });
}

test('a cross-origin image without crossorigin taints the canvas: texImage2D throws SecurityError', async ({ page }) => {
  expect(await upload(page, '/cors.png', false)).toBe('SecurityError');
});

test('with crossorigin and an Allow-Origin response the same upload succeeds', async ({ page }) => {
  expect(await upload(page, '/cors.png', true)).toBe('ok');
});
