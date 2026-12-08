import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { StringDecoder } from 'node:string_decoder';
import { MAX_DOCUMENT_BYTES } from './edit-protocol.js';

export interface RenderedDocument { html: string; css: string }
interface RenderResponse { id: number; html?: string; css?: string; error?: string }

const MAX_LINE_BYTES = MAX_DOCUMENT_BYTES + 1024 * 1024;
const MAX_PENDING = 32;

export class RendererClient {
  private child?: ChildProcessWithoutNullStreams;
  private nextId = 1;
  private buffer = '';
  private readonly decoder = new StringDecoder('utf8');
  private readonly pending = new Map<number, { resolve: (value: RenderedDocument) => void; reject: (error: Error) => void; timer: NodeJS.Timeout }>();
  private disposed = false;
  private idleTimer?: NodeJS.Timeout;

  constructor(private readonly binaryPath: () => string | undefined) {}

  render(source: string): Promise<RenderedDocument> {
    if (this.disposed) return Promise.reject(new Error('moss renderer is closed'));
    if (Buffer.byteLength(source, 'utf8') > MAX_DOCUMENT_BYTES) return Promise.reject(new Error('This document is larger than the 8 MiB preview limit.'));
    if (this.pending.size >= MAX_PENDING) return Promise.reject(new Error('The moss renderer is busy with other previews.'));
    const id = this.nextId;
    const request = `${JSON.stringify({ id, source })}\n`;
    if (Buffer.byteLength(request, 'utf8') > MAX_DOCUMENT_BYTES) return Promise.reject(new Error('The encoded render request is larger than the 8 MiB preview limit.'));
    try { this.ensureProcess(); } catch (error) { return Promise.reject(error); }
    clearTimeout(this.idleTimer);
    this.nextId++;
    const timer = setTimeout(() => this.failOne(id, new Error('moss render timed out after 30 seconds')), 30_000);
    this.pending.set(id, { resolve: (value) => { clearTimeout(timer); this.pending.delete(id); this.onIdle(); }, reject: (error) => { clearTimeout(timer); this.pending.delete(id); this.onIdle(); } , timer });
    this.child!.stdin.write(request, 'utf8', (error) => {
      if (error) this.failOne(id, new Error(`Could not send a render request to moss: ${error.message}`));
    });
    return new Promise((resolve, reject) => {
      const entry = this.pending.get(id);
      if (!entry) return reject(new Error('moss renderer closed before the request was sent'));
      entry.resolve = (value) => { clearTimeout(timer); this.pending.delete(id); this.onIdle(); resolve(value); };
      entry.reject = (error) => { clearTimeout(timer); this.pending.delete(id); this.onIdle(); reject(error); };
    });
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    clearTimeout(this.idleTimer);
    this.failAll(new Error('moss renderer was disposed'));
    this.child?.kill('SIGTERM');
    this.child = undefined;
  }

  private ensureProcess(): void {
    if (this.child && this.child.exitCode === null && !this.child.killed) return;
    const binary = this.binaryPath();
    if (!binary) throw new Error('The bundled moss engine targets macOS arm64. Set “moss.enginePath” to a compatible executable for this host.');
    const child = spawn(binary, ['render', '--json'], { stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
    this.child = child;
    child.stdout.on('data', (chunk: Buffer) => this.onStdout(child, chunk));
    child.stderr.on('data', () => { /* Renderer diagnostics stay out of the preview channel. */ });
    child.once('error', (error) => this.stop(child, new Error(`Could not start moss renderer at ${binary}: ${error.message}`)));
    child.once('exit', (code, signal) => this.stop(child, new Error(`moss renderer exited (${code ?? signal ?? 'unknown'}).`)));
  }

  private onStdout(child: ChildProcessWithoutNullStreams, chunk: Buffer): void {
    if (this.child !== child) return;
    this.buffer += this.decoder.write(chunk);
    if (Buffer.byteLength(this.buffer, 'utf8') > MAX_LINE_BYTES && !this.buffer.includes('\n')) {
      this.stop(child, new Error('moss renderer returned a response larger than the preview limit'));
      return;
    }
    let newline: number;
    while ((newline = this.buffer.indexOf('\n')) >= 0) {
      const line = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (!line) continue;
      if (Buffer.byteLength(line, 'utf8') > MAX_LINE_BYTES) return this.stop(child, new Error('moss renderer returned an oversized response'));
      this.onResponse(child, line);
    }
  }

  private onResponse(child: ChildProcessWithoutNullStreams, line: string): void {
    if (this.child !== child) return;
    let response: RenderResponse;
    try { response = JSON.parse(line) as RenderResponse; } catch { return this.stop(child, new Error('moss renderer returned invalid JSON.')); }
    if (!Number.isSafeInteger(response.id)) return this.stop(child, new Error('moss renderer returned a response without a valid request id.'));
    const request = this.pending.get(response.id);
    if (!request) return;
    if (typeof response.error === 'string') request.reject(new Error(response.error));
    else if (typeof response.html === 'string' && typeof response.css === 'string') request.resolve({ html: response.html, css: response.css });
    else request.reject(new Error('moss renderer returned an incomplete response.'));
  }

  private failOne(id: number, error: Error): void { this.pending.get(id)?.reject(error); }
  private failAll(error: Error): void { for (const entry of [...this.pending.values()]) entry.reject(error); }
  private onIdle(): void {
    if (!this.pending.size && this.child) {
      clearTimeout(this.idleTimer);
      this.idleTimer = setTimeout(() => {
        if (this.pending.size || !this.child) return;
        const child = this.child;
        this.child = undefined;
        child.kill('SIGTERM');
      }, 60_000);
    }
  }
  private stop(child: ChildProcessWithoutNullStreams, error: Error): void {
    if (this.child !== child) return;
    this.child = undefined;
    this.buffer = '';
    clearTimeout(this.idleTimer);
    if (child && child.exitCode === null && !child.killed) child.kill('SIGTERM');
    this.failAll(error);
  }
}
