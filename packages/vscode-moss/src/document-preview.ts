import path from 'node:path';
import * as vscode from 'vscode';
import { previewShell } from './editor-html.js';
import { RendererClient } from './renderer-client.js';
import { safeLinkTarget, sanitizeRenderedHtml } from './preview-security.js';
import { documentResourceRoots } from './resource-roots.js';

interface PreviewPanel { panel: vscode.WebviewPanel; document: vscode.TextDocument; request: number; disposed: boolean }

export class DocumentPreviewController implements vscode.Disposable {
  private readonly panels = new Map<string, PreviewPanel>();
  private readonly disposables: vscode.Disposable[] = [];

  constructor(private readonly context: vscode.ExtensionContext, private readonly renderer: RendererClient) {
    this.disposables.push(vscode.workspace.onDidChangeTextDocument((event) => {
      const preview = this.panels.get(event.document.uri.toString());
      if (preview) void this.render(preview);
    }));
  }

  async open(document: vscode.TextDocument): Promise<void> {
    const key = document.uri.toString();
    let preview = this.panels.get(key);
    if (!preview || preview.disposed) {
      const workspaceFolder = document.uri.scheme === 'file' ? vscode.workspace.getWorkspaceFolder(document.uri) : undefined;
      const roots = documentResourceRoots(document.uri.fsPath, workspaceFolder?.uri.fsPath, vscode.Uri.joinPath(this.context.extensionUri, 'media').fsPath);
      const panel = vscode.window.createWebviewPanel('moss.documentPreview', `moss Preview: ${path.basename(document.uri.path) || 'Untitled'}`, vscode.ViewColumn.Beside, {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: roots.map((root) => vscode.Uri.file(root)),
      });
      const shell = previewShell(panel.webview, this.context.extensionUri, `moss Preview: ${path.basename(document.uri.path) || 'Untitled'}`);
      panel.webview.html = shell.html;
      preview = { panel, document, request: 0, disposed: false };
      this.panels.set(key, preview);
      const current = preview;
      panel.onDidDispose(() => {
        current.disposed = true;
        if (this.panels.get(key) === current) this.panels.delete(key);
      }, undefined, this.disposables);
      panel.webview.onDidReceiveMessage((message: { type?: string; href?: string }) => {
        if (message.type === 'openLink' && typeof message.href === 'string') void this.openLink(current, message.href);
      }, undefined, this.disposables);
    } else {
      preview.panel.reveal(vscode.ViewColumn.Beside);
    }
    preview.document = document;
    await this.render(preview);
  }

  dispose(): void {
    for (const preview of this.panels.values()) { preview.disposed = true; preview.panel.dispose(); }
    this.panels.clear();
    for (const disposable of this.disposables) disposable.dispose();
  }

  private async render(preview: PreviewPanel): Promise<void> {
    const request = ++preview.request;
    const source = preview.document.getText();
    try {
      const result = await this.renderer.render(source);
      if (preview.disposed || request !== preview.request) return;
      const html = sanitizeRenderedHtml(result.html, preview.document.uri, preview.panel.webview);
      await preview.panel.webview.postMessage({ type: 'render', html, css: result.css });
    } catch (error) {
      if (preview.disposed || request !== preview.request) return;
      await preview.panel.webview.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error) });
    }
  }

  private async openLink(preview: PreviewPanel, href: string): Promise<void> {
    const target = safeLinkTarget(href, preview.document.uri);
    if (target === 'external') {
      const parsed = vscode.Uri.parse(href, true);
      if (parsed.scheme === 'http' || parsed.scheme === 'https' || parsed.scheme === 'mailto') await vscode.env.openExternal(parsed);
    } else if (target) {
      if (target.scheme === 'file' && /\.(?:md|markdown)$/i.test(target.path)) {
        await vscode.commands.executeCommand('vscode.openWith', target, 'moss.documentEditor', { viewColumn: vscode.ViewColumn.Beside, preview: false });
      } else {
        await vscode.commands.executeCommand('vscode.open', target, { viewColumn: vscode.ViewColumn.Beside, preview: false });
      }
    }
  }
}
