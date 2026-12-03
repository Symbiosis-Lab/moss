import path from 'node:path';
import { execFile, spawn, type ChildProcess } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { promisify } from 'node:util';
import * as vscode from 'vscode';
import { parseRootJson, type PageFacts, type SiteAddress } from './moss-root.js';
import { NO_ENGINE_MESSAGE, siteServerSpawn } from './preview-plan.js';

const execFileAsync = promisify(execFile);

interface SiteSession {
  key: string;
  child: ChildProcess;
  ready: Promise<string>;
  resolveReady: (url: string) => void;
  rejectReady: (error: Error) => void;
  lineBuffers: Map<'stdout' | 'stderr', string>;
  settled: boolean;
  startupTimer: NodeJS.Timeout;
}

/** One site folder: its panel outlives a stopped preview and is reused by the next; the session exists only while the preview runs. */
interface SiteRecord { root: vscode.Uri; panel: vscode.WebviewPanel; session?: SiteSession }

export class SitePreviewController implements vscode.Disposable {
  private readonly sites = new Map<string, SiteRecord>();

  /** `onChange` runs whenever a preview starts or stops, so the status bar can follow. */
  constructor(private readonly context: vscode.ExtensionContext, private readonly enginePath: () => string | undefined, private readonly onChange: () => void = () => {}, private readonly spawnFn: typeof spawn = spawn) {}

  /** The site folders with a running preview. */
  running(): vscode.Uri[] { return [...this.sites.values()].filter((record) => record.session).map((record) => record.root); }

  /** Ends the preview and keeps its panel, which says so until the next preview reuses it. */
  stop(root: vscode.Uri): void {
    const record = this.sites.get(root.toString());
    if (!record) return;
    if (record.session) this.stopSession(record.session);
    const folder = path.basename(root.fsPath);
    record.panel.webview.html = siteHtml(record.panel.webview, this.context.extensionUri, folder, `Stopped previewing ${folder}.`);
  }

  async open(root: vscode.Uri): Promise<void> {
    const engine = this.enginePath();
    if (!engine) throw new Error(NO_ENGINE_MESSAGE);
    const key = root.toString();
    const existing = this.sites.get(key);
    if (existing) {
      existing.panel.reveal(vscode.ViewColumn.Beside);
      if (existing.session) return;
      existing.panel.webview.html = siteHtml(existing.panel.webview, this.context.extensionUri, path.basename(root.fsPath));
    }
    const record = existing ?? this.createRecord(root);
    let session: SiteSession | undefined;
    const current = (): boolean => record.session === session;
    try {
      session = this.getSession(record, engine);
      const url = await session.ready;
      if (!current()) return;
      const external = await vscode.env.asExternalUri(vscode.Uri.parse(url));
      if (!current()) return;
      await record.panel.webview.postMessage({ type: 'site', url: external.toString() });
    } catch (error) {
      if (this.sites.get(key) !== record) return;
      if (current()) await record.panel.webview.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error) });
      throw error;
    }
  }

  dispose(): void {
    for (const record of [...this.sites.values()]) {
      if (record.session) this.stopSession(record.session);
      record.panel.dispose();
    }
    this.sites.clear();
  }

  private createRecord(root: vscode.Uri): SiteRecord {
    const key = root.toString();
    const folder = path.basename(root.fsPath);
    const panel = vscode.window.createWebviewPanel('moss.sitePreview', `Preview ${folder}`, vscode.ViewColumn.Beside, {
      enableScripts: true,
      retainContextWhenHidden: true,
      localResourceRoots: [vscode.Uri.joinPath(this.context.extensionUri, 'media')],
    });
    panel.webview.html = siteHtml(panel.webview, this.context.extensionUri, folder);
    panel.iconPath = new vscode.ThemeIcon('globe');
    const record: SiteRecord = { root, panel };
    this.sites.set(key, record);
    panel.onDidDispose(() => {
      if (record.session) this.stopSession(record.session);
      this.sites.delete(key);
    });
    return record;
  }

  private getSession(record: SiteRecord, engine: string): SiteSession {
    if (record.session) return record.session;
    const root = record.root;
    const key = root.toString();
    let resolveReady!: (url: string) => void;
    let rejectReady!: (error: Error) => void;
    const ready = new Promise<string>((resolve, reject) => { resolveReady = resolve; rejectReady = reject; });
    const { args, options } = siteServerSpawn(root.fsPath, process.env, process.platform);
    const child = this.spawnFn(engine, args, options);
    const startupTimer = setTimeout(() => this.failSession(session, new Error('moss site preview did not start within 30 seconds.')), 30_000);
    const session: SiteSession = { key, child, ready, resolveReady, rejectReady, lineBuffers: new Map(), settled: false, startupTimer };
    record.session = session;
    this.onChange();
    child.stdout!.on('data', (chunk: Buffer) => this.onOutput(session, 'stdout', chunk));
    child.stderr!.on('data', (chunk: Buffer) => this.onOutput(session, 'stderr', chunk));
    child.once('error', (error) => this.failSession(session, new Error(`Could not start moss at ${engine}: ${error.message}`)));
    child.once('exit', (code, signal) => {
      if (!session.settled) this.failSession(session, new Error(`moss site preview exited before it was ready (${code ?? signal ?? 'unknown'}).`));
      else this.postError(session, 'The moss site preview process stopped.');
      this.detach(session);
    });
    return session;
  }

  private onOutput(session: SiteSession, stream: 'stdout' | 'stderr', chunk: Buffer): void {
    let buffer = (session.lineBuffers.get(stream) ?? '') + chunk.toString('utf8');
    if (buffer.length > 128 * 1024 && !buffer.includes('\n')) return this.failSession(session, new Error('moss printed an oversized preview startup line.'));
    let newline: number;
    while ((newline = buffer.indexOf('\n')) >= 0) {
      const line = buffer.slice(0, newline).replace(/\u001b\[[0-9;]*m/g, '').trim();
      buffer = buffer.slice(newline + 1);
      const match = line.match(/Preview server ready[^\r\n]*?(https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]):\d+(?:\/[^\s]*)?)/i);
      if (match && !session.settled) {
        session.settled = true;
        clearTimeout(session.startupTimer);
        session.resolveReady(match[1].replace(/[),.;]+$/, ''));
      }
    }
    session.lineBuffers.set(stream, buffer);
  }

  private failSession(session: SiteSession, error: Error): void {
    clearTimeout(session.startupTimer);
    if (!session.settled) { session.settled = true; session.rejectReady(error); }
    if (session.child.exitCode === null && !session.child.killed) session.child.kill('SIGTERM');
    this.postError(session, error.message);
    this.detach(session);
  }

  private stopSession(session: SiteSession): void {
    clearTimeout(session.startupTimer);
    this.detach(session);
    if (!session.settled) {
      session.settled = true;
      session.resolveReady('');
    }
    if (session.child.exitCode === null && !session.child.killed) session.child.kill('SIGTERM');
  }

  /** Shows the error in the site's panel, only while this session is still the site's current one. */
  private postError(session: SiteSession, message: string): void {
    const record = this.sites.get(session.key);
    if (record?.session === session) void record.panel.webview.postMessage({ type: 'error', message });
  }

  private detach(session: SiteSession): void {
    const record = this.sites.get(session.key);
    if (record?.session !== session) return;
    record.session = undefined;
    this.onChange();
  }
}

/** A moss site folder, the address it is live at (see `publishButton`), and for a page the last build made, its facts. */
export interface MossSite {
  root: vscode.Uri;
  address: SiteAddress;
  page?: PageFacts;
}

/** moss's answer for a document: its site, `null` when it is in none, or why moss could not say. */
export type SiteLookup = MossSite | null | { error: string };

export async function findMossSite(uri: vscode.Uri, engine: string | undefined): Promise<SiteLookup> {
  if (uri.scheme !== 'file' || !engine) return null;
  try {
    const { stdout } = await execFileAsync(engine, ['root', uri.fsPath, '--json'], { timeout: 5_000, maxBuffer: 64 * 1024, windowsHide: true });
    const result = parseRootJson(stdout);
    if (result.root === null) return null;
    if (result.root === undefined || !path.isAbsolute(result.root)) return { error: 'moss root returned an invalid response.' };
    const root = path.resolve(result.root);
    const relative = path.relative(root, uri.fsPath);
    if (relative === '..' || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative)) return { error: 'moss root returned a folder outside this document.' };
    return { root: vscode.Uri.file(root), address: result.address, page: result.page };
  } catch (error) {
    return { error: `moss root failed: ${error instanceof Error ? error.message : String(error)}` };
  }
}

function siteHtml(webview: vscode.Webview, extensionUri: vscode.Uri, folder: string, state?: string): string {
  const nonce = randomBytes(18).toString('base64url');
  const css = webview.asWebviewUri(vscode.Uri.joinPath(extensionUri, 'media', 'site-preview.css'));
  const script = webview.asWebviewUri(vscode.Uri.joinPath(extensionUri, 'media', 'site-preview.js'));
  const csp = `default-src 'none'; style-src ${webview.cspSource}; script-src 'nonce-${nonce}'; frame-src http: https:;`;
  return `<!doctype html><html lang="en"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="${csp}"><link rel="stylesheet" href="${css}"></head><body><p id="status" role="status">${state ? escapeHtml(state) : `Building ${escapeHtml(folder)}…`}</p><iframe id="site" title="Rendered moss site" sandbox="allow-scripts allow-same-origin allow-forms allow-popups" referrerpolicy="no-referrer"></iframe><script nonce="${nonce}" src="${script}"></script></body></html>`;
}

function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (char) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char]!);
}
