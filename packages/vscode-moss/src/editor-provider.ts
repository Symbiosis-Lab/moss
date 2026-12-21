import * as vscode from 'vscode';
import { MAX_DOCUMENT_BYTES, normalizeForDocument, parseEditMessage } from './edit-protocol.js';
import { editorHtml } from './editor-html.js';
import { documentResourceRoots } from './resource-roots.js';

export const EDITOR_VIEW_TYPE = 'moss.documentEditor';

interface PanelState {
  panel: vscode.WebviewPanel;
  document: vscode.TextDocument;
  chain: Promise<void>;
  inFlight?: string;
  expectedText?: string;
  disposed: boolean;
}
interface ExtensionMessage { type: string; [key: string]: unknown }

export class MarkdownEditorProvider implements vscode.CustomTextEditorProvider {
  private readonly panels = new Map<string, Set<PanelState>>();
  private activeUri?: vscode.Uri;
  private readonly disposables: vscode.Disposable[] = [];

  constructor(private readonly context: vscode.ExtensionContext, private readonly openPreview: (document: vscode.TextDocument) => void) {
    this.disposables.push(vscode.workspace.onDidChangeTextDocument((event) => this.documentChanged(event)));
    this.disposables.push(vscode.workspace.onDidSaveTextDocument((document) => {
      for (const state of this.panels.get(document.uri.toString()) ?? []) this.post(state, { type: 'dirty', dirty: false });
    }));
  }

  register(): vscode.Disposable {
    return vscode.window.registerCustomEditorProvider(EDITOR_VIEW_TYPE, this, {
      webviewOptions: { retainContextWhenHidden: true },
      supportsMultipleEditorsPerDocument: true,
    });
  }

  getActiveUri(): vscode.Uri | undefined { return this.activeUri; }

  resolveCustomTextEditor(document: vscode.TextDocument, panel: vscode.WebviewPanel): void {
    this.activeUri = document.uri;
    const workspaceFolder = document.uri.scheme === 'file' ? vscode.workspace.getWorkspaceFolder(document.uri) : undefined;
    const roots = documentResourceRoots(document.uri.fsPath, workspaceFolder?.uri.fsPath, vscode.Uri.joinPath(this.context.extensionUri, 'media').fsPath);
    panel.webview.options = {
      enableScripts: true,
      localResourceRoots: roots.map((root) => vscode.Uri.file(root)),
    };
    panel.webview.html = editorHtml(panel.webview, document.uri, document.version, document.getText(), this.context.extensionUri);
    const state: PanelState = { panel, document, chain: Promise.resolve(), disposed: false };
    const key = document.uri.toString();
    const states = this.panels.get(key) ?? new Set<PanelState>();
    states.add(state);
    this.panels.set(key, states);
    panel.onDidDispose(() => {
      state.disposed = true;
      states.delete(state);
      if (!states.size) this.panels.delete(key);
    }, undefined, this.disposables);
    panel.onDidChangeViewState((event) => { if (event.webviewPanel.active) this.activeUri = document.uri; }, undefined, this.disposables);
    panel.webview.onDidReceiveMessage((message: ExtensionMessage) => {
      state.chain = state.chain.then(() => this.handleMessage(state, message)).catch((error: unknown) => {
        this.post(state, { type: 'error', message: error instanceof Error ? error.message : String(error) });
      });
    }, undefined, this.disposables);
  }

  dispose(): void { for (const disposable of this.disposables) disposable.dispose(); this.panels.clear(); }

  private documentChanged(event: vscode.TextDocumentChangeEvent): void {
    const states = this.panels.get(event.document.uri.toString());
    if (!states) return;
    const text = event.document.getText();
    for (const state of states) {
      if (state.disposed || state.expectedText === text) {
        if (state.expectedText === text) state.expectedText = undefined;
        continue;
      }
      this.post(state, { type: 'snapshot', version: event.document.version, text, dirty: event.document.isDirty });
    }
  }

  private async handleMessage(state: PanelState, message: ExtensionMessage): Promise<void> {
    if (state.disposed) return;
    if (message.type === 'ready') {
      this.sendSnapshot(state);
    } else if (message.type === 'edit') {
      const edit = parseEditMessage(message);
      if (!edit) return this.reject(state, 'The editor sent an invalid change.');
      if (edit.version !== state.document.version) return this.reject(state, 'The document changed before this edit was applied.');
      const changes: vscode.TextEdit[] = [];
      const normalized = state.document.getText().replace(/\r\n?/g, '\n');
      let expected = normalized;
      const replacements: Array<{ from: number; to: number; text: string }> = [];
      for (const change of edit.changes) {
        if (change.from.line >= state.document.lineCount || change.to.line >= state.document.lineCount) return this.reject(state, 'An edit referred to a line outside this document.');
        const fromLine = state.document.lineAt(change.from.line);
        const toLine = state.document.lineAt(change.to.line);
        if (change.from.character > fromLine.text.length || change.to.character > toLine.text.length) return this.reject(state, 'An edit referred to a character outside this line.');
        const start = new vscode.Position(change.from.line, change.from.character);
        const end = new vscode.Position(change.to.line, change.to.character);
        if (start.isAfter(end)) return this.reject(state, 'An edit range was reversed.');
        changes.push(vscode.TextEdit.replace(new vscode.Range(start, end), normalizeForDocument(change.text, state.document.eol === vscode.EndOfLine.CRLF ? '\r\n' : '\n')));
        const crlfAdjustment = state.document.eol === vscode.EndOfLine.CRLF ? 1 : 0;
        const startOffset = state.document.offsetAt(start) - change.from.line * crlfAdjustment;
        const endOffset = state.document.offsetAt(end) - change.to.line * crlfAdjustment;
        replacements.push({ from: startOffset, to: endOffset, text: change.text });
      }
      for (const replacement of replacements.sort((a, b) => b.from - a.from)) {
        expected = expected.slice(0, replacement.from) + replacement.text + expected.slice(replacement.to);
      }
      if (Buffer.byteLength(expected, 'utf8') > MAX_DOCUMENT_BYTES) return this.reject(state, 'The document is larger than the 8 MiB editing limit.');
      const editBuilder = new vscode.WorkspaceEdit();
      editBuilder.set(state.document.uri, changes.sort((a, b) => b.range.start.compareTo(a.range.start)));
      state.inFlight = edit.editId;
      state.expectedText = expected.replace(/\n/g, state.document.eol === vscode.EndOfLine.CRLF ? '\r\n' : '\n');
      const applied = await vscode.workspace.applyEdit(editBuilder);
      state.inFlight = undefined;
      if (!applied) { state.expectedText = undefined; return this.reject(state, 'VS Code could not apply the edit. Your local text is still available.'); }
      this.post(state, { type: 'editAck', editId: edit.editId, version: state.document.version, text: state.document.getText(), dirty: state.document.isDirty });
      this.activeUri = state.document.uri;
    } else if (message.type === 'replace') {
      await this.replaceDocument(state, message);
    } else if (message.type === 'reload') {
      this.sendSnapshot(state);
    } else if (message.type === 'command' && (message.command === 'undo' || message.command === 'redo')) {
      await vscode.commands.executeCommand(message.command);
    } else if (message.type === 'preview') {
      this.openPreview(state.document);
    }
  }

  private async replaceDocument(state: PanelState, message: ExtensionMessage): Promise<void> {
    if (message.version !== state.document.version || typeof message.text !== 'string') return this.reject(state, 'The document changed before your local text could be restored.');
    if (Buffer.byteLength(message.text, 'utf8') > MAX_DOCUMENT_BYTES) return this.reject(state, 'The document is larger than the 8 MiB editing limit.');
    const lastLine = state.document.lineAt(state.document.lineCount - 1);
    const range = new vscode.Range(new vscode.Position(0, 0), lastLine.range.end);
    const text = normalizeForDocument(message.text, state.document.eol === vscode.EndOfLine.CRLF ? '\r\n' : '\n');
    state.expectedText = text;
    const edit = new vscode.WorkspaceEdit();
    edit.set(state.document.uri, [vscode.TextEdit.replace(range, text)]);
    const applied = await vscode.workspace.applyEdit(edit);
    if (!applied) { state.expectedText = undefined; return this.reject(state, 'VS Code could not restore your local text.'); }
    this.post(state, { type: 'replaceAck', version: state.document.version, text: state.document.getText(), dirty: state.document.isDirty });
  }

  private reject(state: PanelState, message: string): void {
    this.post(state, { type: 'editRejected', message, version: state.document.version, text: state.document.getText(), dirty: state.document.isDirty });
  }
  private sendSnapshot(state: PanelState): void {
    this.post(state, { type: 'snapshot', version: state.document.version, text: state.document.getText(), dirty: state.document.isDirty });
  }
  private post(state: PanelState, message: unknown): void { if (!state.disposed) void state.panel.webview.postMessage(message); }
}
