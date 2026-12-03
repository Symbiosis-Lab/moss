// Stands in for `vscode` under node (test/tsconfig.json maps the import here):
// only what SitePreviewController touches before its server is ready.

const uri = (fsPath: string) => ({ fsPath, toString: () => `file://${fsPath}` });
type StubUri = ReturnType<typeof uri>;

export const Uri = { file: uri, joinPath: (base: StubUri, ...parts: string[]) => uri([base.fsPath, ...parts].join('/')) };
export const ViewColumn = { Beside: -2 };
export class ThemeIcon { constructor(readonly id: string) {} }
export const window = {
  createWebviewPanel: () => ({
    webview: { html: '', cspSource: 'stub:', asWebviewUri: (target: StubUri) => target, postMessage: async () => true },
    onDidDispose: () => ({ dispose() {} }),
    reveal() {},
    dispose() {},
  }),
};
