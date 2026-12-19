// What moss knows about a page that the editor cannot see, as `moss root` answers it: a line above
// the page (its address, its state, its channels) and a mark in the Explorer for drafts and pages
// changed since the last publish.
import * as vscode from 'vscode';
import { answerCache } from './answer-cache.js';
import { decorationFor, pageLine } from './moss-root.js';
import type { SiteLookup } from './site-preview.js';

/** Returns the site folder a file belongs to, from the same answers, for the other providers. */
export function registerSiteFacts(context: vscode.ExtensionContext, lookup: (uri: vscode.Uri) => Promise<SiteLookup>): { siteOf: (uri: vscode.Uri) => Promise<string | undefined>; pageOf: typeof pageOf } {
  // One answer per file, asked again after a save; on window focus (a publish happens in the app) only the open documents' answers are, so Explorer marks of closed files stay as they were.
  const answers = answerCache<SiteLookup>();
  const answer = (uri: vscode.Uri): Promise<SiteLookup> => answers.get(uri.toString(), () => lookup(uri));
  const siteOf = async (uri: vscode.Uri) => {
    const site = uri.scheme === 'file' ? await answer(uri) : null;
    return site && !('error' in site) ? site : undefined;
  };
  const pageOf = async (uri: vscode.Uri) => {
    const site = /\.(md|markdown)$/i.test(uri.fsPath) ? await siteOf(uri) : undefined;
    return site?.page ? { address: site.address, page: site.page } : undefined;
  };

  const lensesChanged = new vscode.EventEmitter<void>();
  const marksChanged = new vscode.EventEmitter<vscode.Uri[]>();
  const forget = (uris: vscode.Uri[]): void => {
    answers.forget(uris.map((uri) => uri.toString()));
    lensesChanged.fire();
    marksChanged.fire(uris);
  };

  context.subscriptions.push(
    lensesChanged,
    marksChanged,
    vscode.workspace.onDidSaveTextDocument((doc) => forget([doc.uri])),
    vscode.window.onDidChangeWindowState((state) => { if (state.focused) forget(vscode.workspace.textDocuments.map((doc) => doc.uri)); }),

    vscode.languages.registerCodeLensProvider({ language: 'markdown' }, {
      onDidChangeCodeLenses: lensesChanged.event,
      async provideCodeLenses(doc) {
        const facts = await pageOf(doc.uri);
        if (!facts) return [];
        const top = new vscode.Range(0, 0, 0, 0);
        return pageLine(facts.address, facts.page).map((part) => new vscode.CodeLens(top, {
          title: part.title,
          ...(part.preview ? { command: 'moss.preview', arguments: [doc.uri] }
            : part.open ? { command: 'vscode.open', arguments: [vscode.Uri.parse(part.open)] }
              : part.copy ? { command: 'moss.copyAddress', arguments: [part.copy] }
                : { command: '' }),
        }));
      },
    }),
    vscode.commands.registerCommand('moss.copyAddress', async (address: string) => {
      await vscode.env.clipboard.writeText(address);
      void vscode.window.setStatusBarMessage(`Copied ${address}`, 3000);
    }),

    vscode.window.registerFileDecorationProvider({
      onDidChangeFileDecorations: marksChanged.event,
      async provideFileDecoration(uri) {
        const d = decorationFor((await pageOf(uri))?.page);
        if (!d) return undefined;
        return new vscode.FileDecoration(d.badge, d.tooltip, new vscode.ThemeColor(d.muted ? 'disabledForeground' : 'gitDecoration.modifiedResourceForeground'));
      },
    }),
  );
  return { siteOf: async (uri) => (await siteOf(uri))?.root.fsPath, pageOf };
}
