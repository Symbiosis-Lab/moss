import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { chromium } from 'playwright';
import * as esbuild from 'esbuild';

const rootArg = process.argv.indexOf('--extension-root');
const extensionRoot = path.resolve(rootArg >= 0 ? process.argv[rootArg + 1] : process.env.MOSS_EXTENSION_ROOT ?? '');
if (!process.env.MOSS_EXTENSION_ROOT && rootArg < 0) throw new Error('Pass --extension-root or set MOSS_EXTENSION_ROOT to the plugin source directory.');
const fixture = process.env.MOSS_ENGINE_PATH;
const vscodeCli = process.env.VSCODE_CLI ?? '/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code';
const tmp = await mkdtemp(path.join('/private/tmp', 'moss-vscode-acceptance-'));
const pkg = path.join(extensionRoot, 'package.json');
const output = path.join(tmp, 'extension');
const dist = path.join(output, 'dist');
const media = path.join(output, 'media');
const report = { extensionRoot, results: {}, artifacts: [] };
const run = async (name, fn) => {
  try { await fn(); report.results[name] = 'pass'; }
  catch (error) { report.results[name] = `fail: ${error.message}`; }
};

try {
  const manifest = JSON.parse(await readFile(pkg, 'utf8'));
  assert.equal(`${manifest.publisher}.${manifest.name}`, 'symbiosis-lab.vscode-moss');
  await Promise.all([mkdir(dist, { recursive: true }), mkdir(media, { recursive: true })]);
  await copyFile(pkg, path.join(output, 'package.json'));
  await copyFile(path.join(extensionRoot, 'LICENSE'), path.join(output, 'LICENSE')).catch(() => {});
  await copyFile(path.join(extensionRoot, 'README.md'), path.join(output, 'README.md')).catch(() => {});

  const buildFile = path.join(extensionRoot, 'scripts', 'build.mjs');
  const builder = await import(`${pathToFileURL(buildFile).href}?acceptance=${Date.now()}`);
  const webview = await builder.buildWebview(path.join(extensionRoot, 'src', 'webview.ts'), false);
  await writeFile(path.join(dist, 'webview.js'), webview.outputFiles[0].contents);
  await esbuild.build({
    entryPoints: [path.join(extensionRoot, 'src', 'extension.ts')], bundle: true,
    platform: 'node', format: 'cjs', target: 'node18', external: ['vscode'],
    packages: 'bundle', outfile: path.join(dist, 'extension.js'), logLevel: 'silent',
  });
  await esbuild.build({
    entryPoints: [path.join(extensionRoot, 'src/preview-security.ts')], bundle: true,
    platform: 'node', format: 'cjs', target: 'node18', external: ['vscode'],
    packages: 'bundle', outfile: path.join(dist, 'acceptance-preview-security.js'), logLevel: 'silent',
  });
  await esbuild.build({
    entryPoints: [path.join(extensionRoot, 'src/renderer-client.ts')], bundle: true,
    platform: 'node', format: 'cjs', target: 'node18',
    outfile: path.join(dist, 'acceptance-renderer.js'), logLevel: 'silent',
  });
  const aliases = Object.fromEntries(Object.entries((await import(pathToFileURL(path.join(path.dirname(buildFile), '../../../scripts/asset-aliases.mjs')).href)).assetAliases()).filter(([, value]) => value));
  await esbuild.build({
    entryPoints: [path.join(extensionRoot, 'src/webview.css')], bundle: true,
    outfile: path.join(media, 'editor.css'), alias: aliases,
    loader: { '.woff2': 'dataurl', '.woff': 'dataurl', '.png': 'dataurl', '.svg': 'dataurl' },
    minify: true, logLevel: 'silent',
  });
  report.results.build = 'pass';

  await run('renderer-cli', async () => {
    assert.ok(fixture, 'MOSS_ENGINE_PATH must point at the built moss-cli artifact');
    const child = spawn(fixture, ['render', '--json'], { stdio: ['pipe', 'pipe', 'pipe'] });
    let stdout = '';
    let stderr = '';
    child.stdout.setEncoding('utf8').on('data', (chunk) => { stdout += chunk; });
    child.stderr.setEncoding('utf8').on('data', (chunk) => { stderr += chunk; });
    child.stdin.end(`${JSON.stringify({ id: 431, source: '# Acceptance\n\n> [!NOTE]\n> actual renderer output\n' })}\n`);
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => { child.kill('SIGTERM'); reject(new Error('renderer timed out')); }, 20_000);
      child.once('error', (error) => { clearTimeout(timer); reject(error); });
      child.once('close', (code) => { clearTimeout(timer); code === 0 ? resolve() : reject(new Error(`renderer exited ${code}: ${stderr}`)); });
    });
    const response = JSON.parse(stdout.trim());
    assert.equal(response.id, 431);
    assert.match(response.html, /Acceptance/);
    assert.equal(typeof response.css, 'string');
  });

  await run('browser-webview', async () => {
    const html = webviewHtml(await readFile(path.join(dist, 'webview.js'), 'utf8'), await readFile(path.join(media, 'editor.css'), 'utf8'));
    await writeFile(path.join(tmp, 'webview.html'), html);
    const browser = await chromium.launch({ headless: true });
    try {
      const page = await browser.newPage({ viewport: { width: 1000, height: 720 } });
      const messages = [];
      await page.exposeFunction('hostMessage', (message) => messages.push(message));
      await page.addInitScript(() => {
        window.acquireVsCodeApi = () => ({ postMessage: (message) => window.hostMessage(message), setState() {}, getState() { return undefined; } });
      });
      await page.goto(`${pathToFileURL(path.join(tmp, 'webview.html')).href}?version=7`);
      await page.waitForSelector('.cm-editor');
      assert.ok(messages.some((message) => message.type === 'ready'));
      assert.ok(await page.locator('#editor[aria-label="Markdown source"]').count());
      assert.match(await page.locator('style').evaluateAll((styles) => styles.map((style) => style.textContent).join('\n')), /moss-vscode-toolbar/);
      const initial = await page.locator('.cm-editor').evaluate((editor) => editor.textContent ?? '');
      assert.match(initial, /# Heading/);
      assert.ok(await page.locator('.cm-line.cm-lp-h1').count(), 'actual moss source heading styling is mounted');
      assert.ok(await page.locator('.cm-callout-block').count(), 'actual moss callout widget is mounted');
      assert.ok(await page.locator('style[nonce="acceptance-nonce"]').count(), 'CodeMirror runtime styles carry the host CSP nonce');
      await page.screenshot({ path: path.join(tmp, 'webview.png'), fullPage: true });
      report.artifacts.push(path.join(tmp, 'webview.png'));

      await page.locator('.cm-line.cm-lp-h1').click();
      await page.keyboard.press('Home');
      await page.keyboard.press('ArrowRight');
      await page.keyboard.press('ArrowRight');
      await page.keyboard.press('ArrowRight');
      await page.keyboard.type('X');
      const edits = messages.filter((message) => message.type === 'edit');
      assert.equal(edits.length, 1, 'webview sends one in-flight edit');
      const caret = edits[0].changes[0].from;
      assert.equal(caret.line, 0);
      assert.ok(caret.character > 0 && caret.character < '# Heading'.length, 'test edit is in the middle of the heading');
      const acknowledgedText = `${'# Heading'.slice(0, caret.character)}X${'# Heading'.slice(caret.character)}\n\n> [!NOTE]\n> source callout\n`;
      const edit = edits[0];
      await page.evaluate(({ message, text }) => window.dispatchEvent(new MessageEvent('message', { data: { type: 'editAck', editId: message.editId, version: 8, text, dirty: true } })), { message: edit, text: acknowledgedText });
      await page.waitForTimeout(50);
      assert.ok((await page.locator('.cm-editor').evaluate((editor) => editor.textContent ?? '')).includes(acknowledgedText.split('\n')[0]));
      await page.keyboard.type('d');
      const editsAfterFirstAck = messages.filter((message) => message.type === 'edit');
      const second = editsAfterFirstAck.at(-1);
      assert.deepEqual(second.changes[0].from, { line: 0, character: caret.character + 1 }, 'caret stays at the acknowledged mid-document edit position');
      await page.keyboard.type('e');
      await page.keyboard.type('f');
      await page.waitForTimeout(20);
      assert.equal(messages.filter((message) => message.type === 'edit').length, 2, 'later keystrokes queue behind the one in-flight edit');
      const textAfterD = `${acknowledgedText.slice(0, caret.character + 1)}d${acknowledgedText.slice(caret.character + 1)}`;
      await page.evaluate(({ message, text }) => window.dispatchEvent(new MessageEvent('message', { data: { type: 'editAck', editId: message.editId, version: 9, text, dirty: true } })), { message: second, text: textAfterD });
      await page.waitForTimeout(20);
      const third = messages.filter((message) => message.type === 'edit').at(-1);
      assert.equal(messages.filter((message) => message.type === 'edit').length, 3, 'first queued edit is sent after its predecessor ACK');
      await page.evaluate(({ message, text }) => window.dispatchEvent(new MessageEvent('message', { data: { type: 'editAck', editId: message.editId, version: 10, text, dirty: true } })), { message: third, text: `${textAfterD.slice(0, caret.character + 2)}e${textAfterD.slice(caret.character + 2)}` });
      await page.waitForTimeout(20);
      const fourth = messages.filter((message) => message.type === 'edit').at(-1);
      assert.equal(messages.filter((message) => message.type === 'edit').length, 4, 'second queued edit follows the first queued ACK');
      await page.keyboard.type('q');
      await page.evaluate(({ message, text }) => window.dispatchEvent(new MessageEvent('message', { data: { type: 'editAck', editId: message.editId, version: 11, text, dirty: true } })), { message: fourth, text: `${textAfterD.slice(0, caret.character + 2)}ef${textAfterD.slice(caret.character + 2)}` });
      await page.waitForTimeout(20);

      const localEdit = messages.filter((message) => message.type === 'edit').at(-1);
      await page.evaluate(() => window.dispatchEvent(new MessageEvent('message', { data: { type: 'snapshot', version: 12, text: '# host\r\n', dirty: true } })));
      await page.waitForTimeout(20);
      const heldLocalText = await page.locator('.cm-editor').evaluate((editor) => editor.textContent ?? '');
      await page.keyboard.type('z');
      assert.equal(await page.locator('.cm-editor').evaluate((editor) => editor.textContent ?? ''), heldLocalText, 'conflict state freezes local typing until recovery');
      await page.getByRole('button', { name: 'Keep local edits' }).click();
      assert.ok(messages.some((message) => message.type === 'replace' && message.version === 12));
      assert.ok(localEdit);
    } finally { await browser.close(); }
  });

  await run('vscode-extension-host', async () => {
    const hostTests = path.join(dist, 'acceptance-host.js');
    await writeFile(hostTests, hostTestSource());
    const runner = path.join(dist, 'runner.cjs');
    await writeFile(runner, `exports.run = () => require('./acceptance-host.js').run();\n`);
    const app = path.resolve(tmp, 'fixture');
    await mkdir(app, { recursive: true });
    const sourcePath = path.join(app, 'sample.md');
    const source = '---\r\ntitle: Keep bytes\r\n---\r\n\r\n# Heading\r\n';
    await writeFile(sourcePath, source, 'utf8');
    await writeFile(path.join(app, 'image.png'), Buffer.from([137, 80, 78, 71]));
    const userData = path.join(tmp, 'user-data');
    const extensions = path.join(tmp, 'extensions');
    await mkdir(userData, { recursive: true });
    await mkdir(extensions, { recursive: true });
    const workspace = path.join(app, 'workspace.code-workspace');
    await writeFile(workspace, JSON.stringify({ folders: [{ path: '.' }], settings: { 'moss.enginePath': fixture ?? '' } }));
    const child = spawn(vscodeCli, [
      '--no-sandbox', '--new-window', '--disable-gpu', '--user-data-dir', userData,
      '--extensions-dir', extensions, '--extensionDevelopmentPath', output,
      '--extensionTestsPath', runner, workspace,
    ], { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, MOSS_ACCEPTANCE_FILE: sourcePath, MOSS_MISSING_ENGINE: path.join(tmp, 'missing-moss') } });
    let log = '';
    child.stdout.setEncoding('utf8').on('data', (chunk) => { log += chunk; });
    child.stderr.setEncoding('utf8').on('data', (chunk) => { log += chunk; });
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => { child.kill('SIGTERM'); reject(new Error(`VS Code host timed out: ${log.slice(-2000)}`)); }, 180_000);
      child.once('error', (error) => { clearTimeout(timer); reject(error); });
      child.once('close', (code) => { clearTimeout(timer); code === 0 ? resolve() : reject(new Error(`VS Code host exited ${code}: ${log.slice(-3000)}`)); });
    });
    const raw = await readFile(sourcePath, 'utf8');
    assert.equal(raw, source, 'extension-host test leaves original CRLF bytes intact until an edit is made');
  });

  report.resultsFile = path.join(tmp, 'results.json');
  await writeFile(report.resultsFile, JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  if (Object.values(report.results).some((value) => value.startsWith('fail:'))) process.exitCode = 1;
} finally {
  if (process.env.MOSS_KEEP_ACCEPTANCE_ARTIFACTS === '0') await rm(tmp, { recursive: true, force: true });
}

function webviewHtml(script, css) {
  const source = '# Heading\r\n\r\n> [!NOTE]\r\n> source callout\r\n';
  return `<!doctype html><html><head><meta charset="utf-8"><meta name="moss-csp-nonce" content="acceptance-nonce"><style>${css}</style></head><body><main id="app"><header><span id="status"></span><button id="preview">Preview</button></header><section id="conflict" data-visible="false"><span data-conflict-copy></span><button id="keep-local">Keep local edits</button><button id="reload">Reload from file</button></section><div id="editor" aria-label="Markdown source"></div></main><script id="initial">${Buffer.from(source).toString('base64')}</script><script>${script}</script></body></html>`;
}

function hostTestSource() {
  return `const vscode = require('vscode');\nconst fs = require('node:fs/promises');\nconst path = require('node:path');\nconst { execFileSync } = require('node:child_process');\nconst { RendererClient } = require('./acceptance-renderer.js');\nconst { sanitizeRenderedHtml, safeLinkTarget } = require('./acceptance-preview-security.js');\nexports.run = async () => {\n  const uri = vscode.Uri.file(process.env.MOSS_ACCEPTANCE_FILE);\n  const original = await fs.readFile(uri.fsPath, 'utf8');\n  const document = await vscode.workspace.openTextDocument(uri);\n  if (!document.getText().includes('title: Keep bytes')) throw new Error('YAML frontmatter was not loaded');\n  let binary = process.env.MOSS_MISSING_ENGINE;\n  const renderer = new RendererClient(() => binary);\n  await require('node:assert/strict').rejects(renderer.render('# first failure'));\n  binary = process.env.MOSS_ENGINE_PATH;\n  const rendered = await renderer.render('# recovered renderer');\n  if (!rendered.html.includes('recovered renderer')) throw new Error('renderer did not recover after an unavailable child');\n  renderer.dispose();\n  await require('node:assert/strict').rejects(renderer.render('closed'), /closed/);\n  await vscode.window.showTextDocument(document);\n  await vscode.commands.executeCommand('moss.openEditor', uri);\n  await new Promise((resolve) => setTimeout(resolve, 1500));\n  const tab = vscode.window.tabGroups.activeTab;\n  if (!tab || !/sample\\.md/.test(tab.label)) throw new Error('moss.openEditor did not open the Markdown custom editor');\n  const webview = { asWebviewUri: (asset) => vscode.Uri.parse('vscode-webview-resource:' + asset.fsPath) };\n  const html = sanitizeRenderedHtml('<h1>Math</h1><p><img src="image.png"></p><svg viewBox="0 0 2 2"><path d="M0 0L2 2"></path></svg><script>bad()</script>', uri, webview);\n  if (!html.includes('vscode-webview-resource:') || !html.includes('viewBox="0 0 2 2"') || html.includes('<script')) throw new Error('preview sanitizer lost local media/math SVG or kept executable markup');\n  const link = safeLinkTarget('related.md#target', uri);\n  if (!link || link === 'external' || !link.fsPath.endsWith('related.md') || link.fragment !== 'target') throw new Error('safe Markdown relative link did not resolve');\n  await vscode.commands.executeCommand('moss.previewDocument', uri);\n  await new Promise((resolve) => setTimeout(resolve, 1000));\n  try { await fs.access(path.join(path.dirname(uri.fsPath), '.moss')); throw new Error('document preview created a site .moss directory'); } catch (error) { if (error.code !== 'ENOENT') throw error; }\n  const siteRoot = path.join(path.dirname(uri.fsPath), 'site');\n  await fs.mkdir(path.join(siteRoot, '.moss'), { recursive: true });\n  await fs.writeFile(path.join(siteRoot, '.moss/config.toml'), 'version = 6\\n');\n  const sitePage = path.join(siteRoot, 'index.md');\n  await fs.writeFile(sitePage, '# Site preview\\n\\nReal site fixture.\\n');\n  const ownedRoot = JSON.parse(execFileSync(process.env.MOSS_ENGINE_PATH, ['root', sitePage, '--json'], { encoding: 'utf8' }));\n  const unownedRoot = JSON.parse(execFileSync(process.env.MOSS_ENGINE_PATH, ['root', uri.fsPath, '--json'], { encoding: 'utf8' }));\n  if (ownedRoot.root !== siteRoot || unownedRoot.root !== null) throw new Error('engine root discovery did not separate owned site from standalone document');\n  const createPanel = vscode.window.createWebviewPanel;\n  let sitePanel;\n  let siteUrl;\n  let sitePanels = 0;\n  vscode.window.createWebviewPanel = (...args) => {\n    const panel = createPanel(...args);\n    if (args[0] === 'moss.sitePreview') {\n      sitePanels += 1;\n      sitePanel = panel;\n      const post = panel.webview.postMessage.bind(panel.webview);\n      panel.webview.postMessage = async (message) => { if (message.type === 'site') siteUrl = message.url; return post(message); };\n    }\n    return panel;\n  };\n  try {\n    await vscode.commands.executeCommand('moss.preview', vscode.Uri.file(sitePage));\n    if (!sitePanel || !sitePanel.webview.html.includes('<iframe id="site"')) throw new Error('owned site did not open the iframe preview');\n    if (!siteUrl) throw new Error('site preview server did not report its ready URL');\n    const response = await fetch(siteUrl, { signal: AbortSignal.timeout(10_000) });\n    if (!response.ok || !(await response.text()).includes('Site preview')) throw new Error('served site iframe URL did not return the built page');\n    await vscode.commands.executeCommand('moss.preview', vscode.Uri.file(sitePage));\n    if (sitePanels !== 1) throw new Error('a second Preview Folder opened another panel for the same site');\n    let disposed = false;\n    sitePanel.onDidDispose(() => { disposed = true; });\n    await vscode.commands.executeCommand('moss.stopPreview');\n    if (disposed || !sitePanel.webview.html.includes('Stopped previewing')) throw new Error('Stop Preview did not keep the panel and say it stopped');\n    siteUrl = undefined;\n    await vscode.commands.executeCommand('moss.preview', vscode.Uri.file(sitePage));\n    if (sitePanels !== 1 || !siteUrl) throw new Error('the preview after a stop did not reuse its panel');\n    sitePanel.dispose();\n  } finally { vscode.window.createWebviewPanel = createPanel; }\n  let earlyPanel;\n  let earlySiteMessage = false;\n  vscode.window.createWebviewPanel = (...args) => {\n    const panel = createPanel(...args);\n    if (args[0] === 'moss.sitePreview') {\n      earlyPanel = panel;\n      const post = panel.webview.postMessage.bind(panel.webview);\n      panel.webview.postMessage = async (message) => { if (message.type === 'site') earlySiteMessage = true; return post(message); };\n      setTimeout(() => panel.dispose(), 0);\n    }\n    return panel;\n  };\n  try {\n    let finished = false;\n    const closing = vscode.commands.executeCommand('moss.preview', vscode.Uri.file(sitePage)).then(() => { finished = true; }, () => { finished = true; });\n    await Promise.race([closing, new Promise((resolve) => setTimeout(resolve, 5000))]);\n    if (!finished || !earlyPanel) throw new Error('close-before-ready did not release the site preview command');\n    if (earlySiteMessage) throw new Error('closed site panel received a late ready URL');\n  } finally { vscode.window.createWebviewPanel = createPanel; }\n  const edit = new vscode.WorkspaceEdit();\n  edit.insert(uri, new vscode.Position(5, 0), 'Edited ');\n  if (!await vscode.workspace.applyEdit(edit)) throw new Error('native workspace edit failed');\n  if (!document.getText().includes('Edited # Heading')) throw new Error('real TextDocument did not reflect external workspace edit');\n  await vscode.commands.executeCommand('undo');\n  if (document.getText() !== original.replace(/\\r\\n/g, '\\n')) throw new Error('native undo did not restore the document');\n  await vscode.commands.executeCommand('redo');\n  if (!document.getText().includes('Edited # Heading')) throw new Error('native redo did not restore the edit');\n  await vscode.commands.executeCommand('workbench.action.files.save');\n  await vscode.commands.executeCommand('workbench.action.files.revert');\n  const reopened = await vscode.workspace.openTextDocument(uri);\n  if (!reopened.getText().includes('Edited # Heading')) throw new Error('save/revert/reopen lost the native edit');\n};\n`;
}
