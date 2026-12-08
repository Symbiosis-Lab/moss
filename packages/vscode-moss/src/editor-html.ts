import { randomBytes } from 'node:crypto';
import * as vscode from 'vscode';

export function editorHtml(webview: vscode.Webview, documentUri: vscode.Uri, _version: number, text: string, extensionUri: vscode.Uri): string {
  const nonce = randomBytes(18).toString('base64url');
  const css = webview.asWebviewUri(vscode.Uri.joinPath(extensionUri, 'media', 'editor.css'));
  const script = webview.asWebviewUri(vscode.Uri.joinPath(extensionUri, 'dist', 'webview.js'));
  const initial = Buffer.from(text, 'utf8').toString('base64');
  const csp = `default-src 'none'; img-src ${webview.cspSource} data: https:; style-src ${webview.cspSource} 'nonce-${nonce}'; script-src 'nonce-${nonce}'; font-src ${webview.cspSource} data:;`;
  return `<!doctype html>
<html lang="en"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="${csp}"><meta name="moss-csp-nonce" content="${nonce}"><link rel="stylesheet" href="${css}">
<title>moss Markdown</title></head><body><main id="app" class="moss-editor">
<header class="moss-vscode-toolbar"><strong>Markdown source</strong><span id="status" role="status">Loading…</span><button id="preview" type="button">Preview document</button></header>
<section id="conflict" class="moss-vscode-conflict" data-visible="false" aria-live="polite"><span data-conflict-copy></span><button id="keep-local" type="button">Keep local edits</button><button id="reload" type="button">Reload from file</button></section>
<div id="editor" class="moss-editor-cm" aria-label="Markdown source"></div></main>
<script id="initial" type="application/octet-stream">${initial}</script><script nonce="${nonce}" src="${script}"></script></body></html>`;
}

export function previewShell(webview: vscode.Webview, extensionUri: vscode.Uri, title: string): { html: string; nonce: string } {
  const nonce = randomBytes(18).toString('base64url');
  const script = webview.asWebviewUri(vscode.Uri.joinPath(extensionUri, 'media', 'document-preview.js'));
  const css = webview.asWebviewUri(vscode.Uri.joinPath(extensionUri, 'media', 'preview.css'));
  const csp = `default-src 'none'; img-src ${webview.cspSource} https: data:; style-src ${webview.cspSource} 'nonce-${nonce}'; script-src 'nonce-${nonce}'; font-src ${webview.cspSource} data:;`;
  return {
    nonce,
    html: `<!doctype html><html lang="en"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="${csp}"><link rel="stylesheet" href="${css}"><title>${escapeHtml(title)}</title></head><body><header><strong>${escapeHtml(title)}</strong><span id="status" role="status">Rendering document…</span></header><main id="content"><p>Rendering document…</p></main><style id="rendered-css" nonce="${nonce}"></style><script nonce="${nonce}" src="${script}"></script></body></html>`,
  };
}

function escapeHtml(value: string): string { return value.replace(/[&<>"']/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character]!); }
