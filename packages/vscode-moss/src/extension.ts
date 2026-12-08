import { execFile } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import * as vscode from 'vscode';
import { DocumentPreviewController } from './document-preview.js';
import { MarkdownEditorProvider, EDITOR_VIEW_TYPE } from './editor-provider.js';
import { RendererClient } from './renderer-client.js';
import { NO_ENGINE_MESSAGE, planPreview, statusItem } from './preview-plan.js';
import { publishButton, publishInAppUrl, publishScope, urlOpener } from './publish-handoff.js';
import { registerAuthoring } from './authoring.js';
import { registerSiteFacts } from './site-facts.js';
import { findMossSite, SitePreviewController } from './site-preview.js';

export function activate(context: vscode.ExtensionContext): void {
  const output = vscode.window.createOutputChannel('moss');
  const enginePath = (): string | undefined => resolveEnginePath(context);
  const renderer = new RendererClient(enginePath);
  const documentPreview = new DocumentPreviewController(context, renderer);
  const status = vscode.window.createStatusBarItem('moss.site', vscode.StatusBarAlignment.Left, 10);
  status.name = 'moss';
  const sitePreview = new SitePreviewController(context, enginePath, () => refreshStatus());
  let workspaceSite: vscode.Uri | undefined;
  /** The status item follows a running preview first, else the workspace's first site. */
  const refreshStatus = (): void => {
    const running = sitePreview.running()[0];
    const site = running ?? workspaceSite;
    void vscode.commands.executeCommand('setContext', 'moss.previewing', !!running);
    void vscode.commands.executeCommand('setContext', 'moss.inSite', !!site);
    const item = statusItem(site && path.basename(site.fsPath), !!running);
    if (!site || !item) { status.hide(); return; }
    status.text = item.text;
    status.tooltip = item.tooltip;
    status.command = { command: 'moss.previewActions', title: item.tooltip, arguments: [site] };
    status.show();
  };
  const siteOf = (uri: vscode.Uri) => findMossSite(uri, enginePath());
  const showLookupError = async (message: string): Promise<void> => {
    output.appendLine(message);
    const log = 'Show Log';
    if (await vscode.window.showErrorMessage(message, log) === log) output.show();
  };
  let lookup = 0;
  /** A later lookup wins, so two quick folder changes cannot leave the older answer. */
  const findWorkspaceSite = async (): Promise<void> => {
    const mine = ++lookup;
    let found: vscode.Uri | undefined;
    for (const folder of vscode.workspace.workspaceFolders ?? []) {
      const site = await siteOf(folder.uri);
      if (site && 'error' in site) output.appendLine(site.error);
      else if (site) { found = site.root; break; }
    }
    if (mine !== lookup) return;
    workspaceSite = found;
    refreshStatus();
  };
  const editorProvider = new MarkdownEditorProvider(context, (document) => {
    void documentPreview.open(document).catch((error: unknown) => showError(error));
  });

  const preview = async (target?: vscode.Uri): Promise<void> => {
    const uri = await targetUri('folder', target, editorProvider, workspaceSite);
    if (!uri) return;
    const site = await siteOf(uri);
    const isFolder = await vscode.workspace.fs.stat(uri).then((stat) => (stat.type & vscode.FileType.Directory) !== 0, () => false);
    const plan = planPreview({
      engine: !!enginePath(),
      site: site === null ? null : 'error' in site ? site : site.root.fsPath,
      workspaceFolder: vscode.workspace.getWorkspaceFolder(uri)?.uri.fsPath,
      folder: isFolder ? uri.fsPath : undefined,
      parent: path.dirname(uri.fsPath),
      markdown: /\.(md|markdown)$/i.test(uri.path),
    });
    if (plan.kind === 'no-engine') {
      const settings = 'Open Settings';
      if (await vscode.window.showErrorMessage(NO_ENGINE_MESSAGE, settings) === settings) {
        await vscode.commands.executeCommand('workbench.action.openSettings', 'moss.enginePath');
      }
    } else if (plan.kind === 'error') {
      await showLookupError(plan.message);
    } else if (plan.kind === 'site') {
      await sitePreview.open(vscode.Uri.file(plan.root));
    } else if (plan.kind === 'offer-site') {
      const folder = path.basename(plan.folder);
      const start = `Preview ${folder}`;
      const page = 'This Page Only';
      const choice = await vscode.window.showInformationMessage(`${folder} isn't a moss site yet. Previewing it adds a .moss folder.`, start, ...(plan.page ? [page] : []));
      if (choice === start) {
        await sitePreview.open(vscode.Uri.file(plan.folder));
        await findWorkspaceSite();
      } else if (choice === page) {
        await documentPreview.open(await vscode.workspace.openTextDocument(uri));
      }
    } else {
      await documentPreview.open(await vscode.workspace.openTextDocument(uri));
    }
  };

  const publish = async (target?: vscode.Uri): Promise<void> => {
    const uri = await targetUri('folder', target, editorProvider, workspaceSite);
    if (!uri) return;
    const site = await siteOf(uri);
    if (site && 'error' in site) { await showLookupError(site.error); return; }
    if (!site) {
      void vscode.window.showInformationMessage('Preview this folder first, to make it a moss site you can publish.');
      return;
    }
    const folder = path.basename(site.root.fsPath);
    const button = publishButton(folder, site.address);
    if (await vscode.window.showInformationMessage(publishScope(folder), button) !== button) return;
    const [command, args] = urlOpener(process.platform, publishInAppUrl(site.root.fsPath));
    execFile(command, args, (error) => {
      if (error) void vscode.window.showErrorMessage(`Get moss at mosspub.com to publish ${folder}.`);
    });
  };

  context.subscriptions.push(
    editorProvider.register(),
    editorProvider,
    documentPreview,
    sitePreview,
    output,
    status,
    { dispose: () => renderer.dispose() },
    vscode.workspace.onDidChangeWorkspaceFolders(() => void findWorkspaceSite()),
    vscode.commands.registerCommand('moss.openEditor', async (target?: vscode.Uri) => {
      const uri = await targetUri('markdown', target, editorProvider);
      if (!uri) return;
      await vscode.commands.executeCommand('vscode.openWith', uri, EDITOR_VIEW_TYPE, { viewColumn: vscode.ViewColumn.Active, preview: false });
    }),
    vscode.commands.registerCommand('moss.preview', (target?: vscode.Uri) => preview(target).catch(showError)),
    vscode.commands.registerCommand('moss.previewDocument', async (target?: vscode.Uri) => {
      const uri = await targetUri('markdown', target, editorProvider);
      if (uri) await documentPreview.open(await vscode.workspace.openTextDocument(uri));
    }),
    vscode.commands.registerCommand('moss.stopPreview', () => { for (const root of sitePreview.running()) sitePreview.stop(root); }),
    vscode.commands.registerCommand('moss.publishInApp', (target?: vscode.Uri) => publish(target).catch(showError)),
    vscode.commands.registerCommand('moss.previewActions', async (site?: vscode.Uri) => {
      site ??= sitePreview.running()[0] ?? workspaceSite;
      if (!site) return;
      const root = site;
      const folder = path.basename(root.fsPath);
      const previewing = sitePreview.running().some((running) => running.toString() === root.toString());
      const publishItem = { label: `$(cloud-upload) Publish ${folder}…`, run: () => publish(root) };
      const pick = await vscode.window.showQuickPick(previewing ? [
        { label: '$(open-preview) Show Preview', run: () => sitePreview.open(root) },
        { label: '$(debug-stop) Stop Preview', run: async () => sitePreview.stop(root) },
        publishItem,
      ] : [
        { label: `$(globe) Preview ${folder}`, run: () => sitePreview.open(root) },
        publishItem,
      ], { title: previewing ? `Previewing ${folder}` : folder });
      await pick?.run().catch(showError);
    }),
  );
  const facts = registerSiteFacts(context, siteOf);
  registerAuthoring(context, enginePath, facts.siteOf, facts.pageOf);
  void findWorkspaceSite();
}

export function deactivate(): void { /* Extension subscriptions own child-process disposal. */ }

/**
 * The URI a command acts on: the menu's target, else the active editor's
 * document, else (folder commands only) the workspace's site, else one
 * the writer picks: a folder, or a Markdown file for document commands.
 */
async function targetUri(kind: 'folder' | 'markdown', target: vscode.Uri | vscode.TextDocument | undefined, provider: MarkdownEditorProvider, site?: vscode.Uri): Promise<vscode.Uri | undefined> {
  if (isUri(target)) return target;
  if (target && 'uri' in target && isUri(target.uri)) return target.uri;
  const editor = vscode.window.activeTextEditor?.document.uri;
  if (editor && (kind === 'markdown' || editor.scheme === 'file')) return editor;
  const active = provider.getActiveUri();
  if (active) return active;
  if (kind === 'folder' && site) return site;
  const selection = await vscode.window.showOpenDialog(kind === 'folder'
    ? { canSelectMany: false, canSelectFolders: true, openLabel: 'Preview' }
    : { canSelectMany: false, canSelectFiles: true, canSelectFolders: false, filters: { Markdown: ['md', 'markdown'] }, openLabel: 'Open' });
  return selection?.[0];
}

function isUri(value: unknown): value is vscode.Uri {
  return !!value && typeof value === 'object'
    && 'scheme' in value && typeof value.scheme === 'string'
    && 'path' in value && typeof value.path === 'string'
    && 'toString' in value && typeof value.toString === 'function';
}

function resolveEnginePath(context: vscode.ExtensionContext): string | undefined {
  const configured = vscode.workspace.getConfiguration('moss').get<string>('enginePath', '').trim();
  if (vscode.env.remoteName && !configured) return undefined;
  const candidate = configured
    ? path.resolve(vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? process.cwd(), configured)
    : vscode.Uri.joinPath(context.extensionUri, 'bin', 'moss').fsPath;
  try {
    fs.accessSync(candidate, fs.constants.X_OK);
    return candidate;
  } catch { return undefined; }
}

function showError(error: unknown): void {
  void vscode.window.showErrorMessage(error instanceof Error ? error.message : String(error));
}
