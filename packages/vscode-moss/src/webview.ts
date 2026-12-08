import { keymap } from '@codemirror/view';
import { Compartment, EditorState, Transaction } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { sourceMarkdownExtensions } from '@symbiosis-lab/moss-ui/ui/editor/cm/source-extensions';
import './webview.css';

declare function acquireVsCodeApi(): { postMessage(message: unknown): void; setState(state: unknown): void; getState(): unknown };

interface HostMessage {
  type: string;
  version?: number;
  text?: string;
  editId?: string;
  dirty?: boolean;
  message?: string;
}
interface Change { from: { line: number; character: number }; to: { line: number; character: number }; text: string }
interface QueuedEdit { editId: string; changes: Change[] }

const vscode = acquireVsCodeApi();
const root = document.querySelector<HTMLElement>('#app')!;
const status = document.querySelector<HTMLElement>('#status')!;
const conflict = document.querySelector<HTMLElement>('#conflict')!;
const queue: QueuedEdit[] = [];
const editable = new Compartment();
const readOnly = new Compartment();
let version = Number(new URLSearchParams(location.search).get('version') ?? 0);
let inFlight: string | undefined;
let conflictVersion: number | undefined;
let documentState: 'editing' | 'conflict' | 'reloading' | 'restoring' = 'editing';
let changingFromHost = false;
let serial = 0;

const initialBytes = Uint8Array.from(atob(document.querySelector<HTMLScriptElement>('#initial')!.textContent ?? ''), (char) => char.charCodeAt(0));
const initialText = new TextDecoder().decode(initialBytes);
const view = new EditorView({
  parent: document.querySelector<HTMLElement>('#editor')!,
  state: EditorState.create({
    doc: initialText.replace(/\r\n?/g, '\n'),
    extensions: [
      ...sourceMarkdownExtensions({ comments: true }),
      EditorView.lineWrapping,
      EditorView.cspNonce.of(document.querySelector<HTMLMetaElement>('meta[name="moss-csp-nonce"]')?.content ?? ''),
      editable.of(EditorView.editable.of(true)),
      readOnly.of(EditorState.readOnly.of(false)),
      EditorState.transactionFilter.of((transaction) =>
        documentState !== 'editing' && transaction.docChanged && !changingFromHost ? [] : transaction),
      keymap.of([
        { key: 'Mod-z', run: () => runHostCommand('undo') },
        { key: 'Mod-Shift-z', run: () => runHostCommand('redo') },
        { key: 'Mod-y', run: () => runHostCommand('redo') },
      ]),
      EditorView.updateListener.of((update) => {
        if (!update.docChanged || changingFromHost || documentState !== 'editing') return;
        const changes: Change[] = [];
        update.changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
          const from = update.startState.doc.lineAt(fromA);
          const to = update.startState.doc.lineAt(toA);
          changes.push({
            from: { line: from.number - 1, character: fromA - from.from },
            to: { line: to.number - 1, character: toA - to.from },
            text: inserted.toString(),
          });
        });
        if (!changes.length) return;
        queue.push({ editId: `edit-${++serial}`, changes });
        status.textContent = 'Saving…';
        pumpEdits();
      }),
    ],
  }),
});

function runHostCommand(command: 'undo' | 'redo'): boolean {
  vscode.postMessage({ type: 'command', command });
  return true;
}

function pumpEdits(): void {
  if (inFlight || documentState !== 'editing' || queue.length === 0) return;
  const edit = queue[0];
  inFlight = edit.editId;
  vscode.postMessage({ type: 'edit', version, editId: edit.editId, changes: edit.changes });
}

function setContent(text: string): void {
  const normalized = text.replace(/\r\n?/g, '\n');
  const current = view.state.doc.toString();
  if (current === normalized) return;
  let prefix = 0;
  const limit = Math.min(current.length, normalized.length);
  while (prefix < limit && current.charCodeAt(prefix) === normalized.charCodeAt(prefix)) prefix++;
  let suffix = 0;
  while (suffix < current.length - prefix && suffix < normalized.length - prefix
    && current.charCodeAt(current.length - suffix - 1) === normalized.charCodeAt(normalized.length - suffix - 1)) suffix++;
  changingFromHost = true;
  view.dispatch({
    changes: { from: prefix, to: current.length - suffix, insert: normalized.slice(prefix, normalized.length - suffix) },
    annotations: Transaction.addToHistory.of(false),
  });
  changingFromHost = false;
}

function showConflict(text: string, incomingVersion: number, reason: string): void {
  documentState = 'conflict';
  conflictVersion = incomingVersion;
  conflict.dataset.visible = 'true';
  conflict.querySelector<HTMLElement>('[data-conflict-copy]')!.textContent = reason;
  conflict.dataset.snapshot = text;
  view.dispatch({ effects: editable.reconfigure(EditorView.editable.of(false)) });
  view.dispatch({ effects: readOnly.reconfigure(EditorState.readOnly.of(true)) });
  status.textContent = 'Edits held';
}

window.addEventListener('message', (event: MessageEvent<HostMessage>) => {
  const message = event.data;
  if (message.type === 'editAck' && documentState === 'editing' && message.editId === inFlight && typeof message.version === 'number') {
    version = message.version;
    queue.shift();
    inFlight = undefined;
    if (queue.length === 0 && typeof message.text === 'string') setContent(message.text);
    status.textContent = message.dirty ? 'Unsaved changes' : 'Saved';
    pumpEdits();
  } else if (message.type === 'snapshot' && typeof message.version === 'number' && typeof message.text === 'string') {
    if (documentState === 'reloading') {
      documentState = 'editing';
      queue.length = 0;
      inFlight = undefined;
      conflictVersion = undefined;
      conflict.dataset.visible = 'false';
      version = message.version;
      setContent(message.text);
      view.dispatch({ effects: editable.reconfigure(EditorView.editable.of(true)) });
      view.dispatch({ effects: readOnly.reconfigure(EditorState.readOnly.of(false)) });
      status.textContent = message.dirty ? 'Unsaved changes' : 'Saved';
    } else if (documentState !== 'editing' || queue.length || inFlight) showConflict(message.text, message.version, 'The file changed elsewhere while your edits were pending.');
    else { version = message.version; setContent(message.text); status.textContent = message.dirty ? 'Unsaved changes' : 'Saved'; }
  } else if (message.type === 'editRejected' && typeof message.version === 'number' && typeof message.text === 'string') {
    showConflict(message.text, message.version, message.message ?? 'The file changed elsewhere. Your local edits are still here.');
  } else if (message.type === 'replaceAck' && typeof message.version === 'number' && typeof message.text === 'string') {
    queue.length = 0;
    inFlight = undefined;
    documentState = 'editing';
    conflictVersion = undefined;
    conflict.dataset.visible = 'false';
    version = message.version;
    setContent(message.text);
    view.dispatch({ effects: editable.reconfigure(EditorView.editable.of(true)) });
    view.dispatch({ effects: readOnly.reconfigure(EditorState.readOnly.of(false)) });
    status.textContent = message.dirty ? 'Unsaved changes' : 'Saved';
  } else if (message.type === 'dirty' && documentState === 'editing') {
    status.textContent = message.dirty ? 'Unsaved changes' : 'Saved';
  } else if (message.type === 'error') {
    status.textContent = message.message ?? 'Preview error';
  }
});

document.querySelector<HTMLButtonElement>('#preview')!.addEventListener('click', () => vscode.postMessage({ type: 'preview' }));
document.querySelector<HTMLButtonElement>('#keep-local')!.addEventListener('click', () => {
  documentState = 'restoring';
  const text = view.state.doc.toString();
  vscode.postMessage({ type: 'replace', version: conflictVersion, text });
  status.textContent = 'Restoring local edits…';
});
document.querySelector<HTMLButtonElement>('#reload')!.addEventListener('click', () => {
  documentState = 'reloading';
  vscode.postMessage({ type: 'reload' });
  status.textContent = 'Reloading…';
});

view.focus();
vscode.postMessage({ type: 'ready' });
