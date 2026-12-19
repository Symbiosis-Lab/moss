import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

// Runs a webview script against stand-in elements. `fromHost` delivers a
// message the way VS Code does, with the webview's own origin; `fromSite`
// delivers one from the served page in the preview's child frame.
const webview = 'vscode-webview://preview';
function load(file: string) {
  const elements = new Map<string, Record<string, unknown>>();
  const element = (selector: string) => {
    if (!elements.has(selector)) {
      elements.set(selector, {
        hidden: true,
        setAttribute() {},
        addEventListener() {},
        replaceChildren(...children: unknown[]) { this.children = children; },
      });
    }
    return elements.get(selector)!;
  };
  let onMessage: ((event: { origin: string; data: unknown }) => void) | undefined;
  const window = {
    origin: webview,
    addEventListener(type: string, handler: typeof onMessage) {
      if (type === 'message') onMessage = handler;
    },
  };
  runInNewContext(readFileSync(new URL(`../media/${file}`, import.meta.url), 'utf8'), {
    window,
    document: { querySelector: element, createElement: () => ({}) },
    acquireVsCodeApi: () => ({ postMessage() {} }),
  });
  return {
    element,
    fromHost: (data: unknown) => onMessage?.({ origin: webview, data }),
    fromSite: (data: unknown) => onMessage?.({ origin: 'http://127.0.0.1:4173', data }),
  };
}

test('the site preview takes a URL only from the extension host', () => {
  const { element, fromHost, fromSite } = load('site-preview.js');
  fromSite({ type: 'site', url: 'javascript:alert(1)' });
  fromSite({ type: 'error', message: 'spoofed' });
  assert.equal(element('#site').src, undefined);
  assert.equal(element('#status').textContent, undefined);
  fromHost({ type: 'site', url: 'javascript:alert(1)' });
  assert.equal(element('#site').src, undefined);
  fromHost({ type: 'site', url: 'http://127.0.0.1:4173/' });
  assert.equal(element('#site').src, 'http://127.0.0.1:4173/');
});

test('the document preview takes HTML only from the extension host', () => {
  const { element, fromHost, fromSite } = load('document-preview.js');
  fromSite({ type: 'render', html: '<img src=x onerror=alert(1)>', css: '' });
  fromSite({ type: 'error', message: 'spoofed' });
  assert.equal(element('#content').innerHTML, undefined);
  assert.equal(element('#content').children, undefined);
  fromHost({ type: 'render', html: '<p>hello</p>', css: '' });
  assert.equal(element('#content').innerHTML, '<p>hello</p>');
});
