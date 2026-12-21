// Writing a moss page in place: frontmatter completion and hover, inherited values, `:::` blocks, Use as Cover.
import { execFile } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import * as vscode from 'vscode';
import { answerCache } from './answer-cache.js';
import { hintLabel, type PageFacts } from './moss-root.js';
import {
  blockFolds, blockItems, channelIds, FENCE, frontmatterItems, frontmatterRange,
  hoverFor, listValues, parseDescribe, parseFrontmatter, setField, type Describe, type Item,
} from './authoring-core.js';

const MARKDOWN = { language: 'markdown' };
const KIND = { field: vscode.CompletionItemKind.Property, value: vscode.CompletionItemKind.Value, block: vscode.CompletionItemKind.Snippet };

const readLines = (file: string): string[] | undefined => { try { return fs.readFileSync(file, 'utf8').split(/\r?\n/); } catch { return undefined; } };

function frontmatterOf(file: string): ReturnType<typeof parseFrontmatter> | undefined {
  const lines = readLines(file);
  const range = lines && frontmatterRange(lines);
  return lines && range ? parseFrontmatter(lines.slice(1, range.close)) : undefined;
}

/** `siteOf` and `pageOf` are moss's answers for the site folder a file belongs to and the page it is; inherited settings are as stale as moss's last build. */
export function registerAuthoring(context: vscode.ExtensionContext, enginePath: () => string | undefined, siteOf: (uri: vscode.Uri) => Promise<string | undefined>, pageOf: (uri: vscode.Uri) => Promise<{ page: PageFacts } | undefined>): void {
  // One `describe` per engine binary; a failed run is asked again next time.
  const described = new Map<string, Promise<Describe>>();
  const describe = (): Promise<Describe> => {
    const engine = enginePath();
    if (!engine) return Promise.resolve(parseDescribe(undefined));
    let answer = described.get(engine);
    if (!answer) {
      answer = new Promise((resolve) => execFile(engine, ['describe', '--json'], { maxBuffer: 32 << 20 }, (error, stdout) => {
        if (error) described.delete(engine);
        resolve(parseDescribe(error ? undefined : stdout));
      }));
      described.set(engine, answer);
    }
    return answer;
  };

  const inFrontmatter = (doc: vscode.TextDocument, line: number): boolean => {
    const range = frontmatterRange(doc.getText().split(/\r?\n/));
    return !!range && line > range.open && line < range.close;
  };

  // Tags of a site's pages, read once per site and again after a markdown file in it is saved.
  const tagsOf = answerCache<string[]>();
  const existingTags = (site: string): Promise<string[]> => tagsOf.get(site, () => readTags(site));
  const readTags = async (site: string): Promise<string[]> => {
    const tags = new Set<string>();
    for (const uri of await vscode.workspace.findFiles(new vscode.RelativePattern(site, '**/*.md'), '**/node_modules/**', 500)) {
      const fm = frontmatterOf(uri.fsPath);
      if (fm) listValues(fm, 'tags').forEach((t) => tags.add(t));
    }
    return [...tags].sort();
  };

  const toItem = (item: Item, replace?: vscode.Range): vscode.CompletionItem => {
    const out = new vscode.CompletionItem(item.label, KIND[item.kind]);
    out.detail = item.detail;
    out.sortText = item.sort;
    if (item.documentation) out.documentation = new vscode.MarkdownString(item.documentation);
    if (item.insert) out.insertText = item.kind === 'block' ? new vscode.SnippetString(item.insert) : item.insert;
    if (replace) out.range = replace;
    if (item.kind === 'block') out.filterText = `:::${item.label}`;
    if (item.kind === 'field') out.command = { command: 'editor.action.triggerSuggest', title: '' };
    return out;
  };

  // Use as Cover is offered only for a markdown page inside a moss site.
  const markPage = async (): Promise<void> => {
    const doc = vscode.window.activeTextEditor?.document;
    void vscode.commands.executeCommand('setContext', 'moss.pageActive', doc?.languageId === 'markdown' && !!await siteOf(doc.uri));
  };
  void markPage();
  context.subscriptions.push(
    vscode.window.onDidChangeActiveTextEditor(() => void markPage()),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (doc.languageId !== 'markdown') return;
      tagsOf.forget(tagsOf.keys().filter((site) => doc.uri.fsPath.startsWith(site + path.sep)));
    }),
    vscode.languages.registerCompletionItemProvider(MARKDOWN, {
      async provideCompletionItems(doc, pos) {
        const site = await siteOf(doc.uri);
        if (!site) return undefined;
        const before = doc.lineAt(pos).text.slice(0, pos.character);
        const fence = FENCE.exec(before);
        if (fence && !fence[2]) return blockItems((await describe()).blocks).map((i) => toItem(i, new vscode.Range(pos.line, 0, pos.line, pos.character)));
        if (!inFrontmatter(doc, pos.line)) return undefined;
        const config = readLines(path.join(site, '.moss', 'config.toml'))?.join('\n') ?? '';
        const wantsTags = /^\s*tags:/.test(before);
        const items = frontmatterItems(before, (await describe()).fields, { channels: channelIds(config), tags: wantsTags ? await existingTags(site) : [] });
        return items.map((i) => toItem(i));
      },
    }, ':', ' '),

    vscode.languages.registerHoverProvider(MARKDOWN, {
      async provideHover(doc, pos) {
        if (!inFrontmatter(doc, pos.line) || !await siteOf(doc.uri)) return undefined;
        const range = doc.getWordRangeAtPosition(pos, /[A-Za-z_][\w-]*/);
        const text = range && /^\s*[A-Za-z_][\w-]*:/.test(doc.lineAt(pos.line).text) && range.start.character === doc.lineAt(pos.line).firstNonWhitespaceCharacterIndex
          ? hoverFor(doc.getText(range), (await describe()).fields) : undefined;
        return text ? new vscode.Hover(new vscode.MarkdownString(text), range) : undefined;
      },
    }),

    vscode.languages.registerInlayHintsProvider(MARKDOWN, {
      async provideInlayHints(doc) {
        const lines = doc.getText().split(/\r?\n/);
        const range = frontmatterRange(lines);
        const inherited = range && (await pageOf(doc.uri))?.page.inherited;
        if (!range || !inherited) return [];
        const own = parseFrontmatter(lines.slice(1, range.close)).keys;
        const end = new vscode.Position(range.close, lines[range.close].length);
        return inherited.filter((i) => !own.has(i.name)).map((i) => {
          const hint = new vscode.InlayHint(end, `  ${hintLabel(i)}`);
          hint.paddingLeft = true;
          return hint;
        });
      },
    }),

    vscode.languages.registerFoldingRangeProvider(MARKDOWN, {
      provideFoldingRanges: (doc) => blockFolds(doc.getText().split(/\r?\n/)).map((f) => new vscode.FoldingRange(f.start, f.end)),
    }),

    vscode.commands.registerCommand('moss.useAsCover', async (image?: vscode.Uri) => {
      const editor = vscode.window.activeTextEditor;
      if (!image || !editor || editor.document.languageId !== 'markdown') return;
      const rel = path.relative(path.dirname(editor.document.uri.fsPath), image.fsPath).split(path.sep).join('/');
      const edit = setField(editor.document.getText().split(/\r?\n/), 'cover', rel);
      if (!edit) return;
      const change = new vscode.WorkspaceEdit();
      change.replace(editor.document.uri, new vscode.Range(edit.startLine, 0, edit.endLine, 0), edit.text);
      await vscode.workspace.applyEdit(change);
    }),
  );
}
