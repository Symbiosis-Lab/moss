import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import type { DefaultTreeAdapterMap } from 'parse5';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the script moss runs in a network's editor to put an
 * article there (`../../crates/moss-desktop/src/plugins/runtime/browser/fill/fill_editor.js`).
 *
 * The script pastes as the author would: one HTML paste, then each picture
 * as a file over its own mark. A paste, a selection and an execCommand only
 * mean something in an engine, so the editor here is a plain contenteditable
 * whose paste handler does what an editor's does: insert the HTML, or the
 * file as an <img>, at the selection. No server and no network.
 *
 *   npx playwright test -c playwright/fill-editor.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
// The simulated editor parses clipboard data without a browser HTML sink.
const parser = buildSync({
  stdin: { contents: "export { parseFragment } from 'parse5';", resolveDir: HERE },
  bundle: true, write: false, format: 'iife', globalName: 'fixtureParser',
}).outputFiles[0].text;
const SCRIPT = readFileSync(resolve(HERE, '../../../../../crates/moss-desktop/src/plugins/runtime/browser/fill/fill_editor.js'), 'utf8');
const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
const MARK = '⟦moss-picture-';

// `draft`: an editor in the manner of ProseMirror that has loaded a saved draft.
// It keeps its own selection, at the draft's end once loaded, and takes the
// page's only from a selectionchange while it has focus. A hidden panel's engine
// sends no selectionchange; ignoring trusted ones stands in for that here.
// `files: 'preview'`: a pasted file shows as a local preview the editor never uploads, as LinkedIn's does.
// `replaces`: a pasted selection-wide HTML swaps the whole content, so the same HTML leaves it byte-identical.
// `late`: the draft arrives this many ms after the empty editor, as LinkedIn's does from its server.
// `deaf`: the editor never takes the page's selection, so a paste lands at its own caret.
// `blocks`: a pasted file becomes a block of its own before the paragraph it replaced the text of, which is left empty, as ProseMirror's does.
// `quirk`: what a real editor does to pasted text a moment after taking it.
type Quirk = 'title-redraw' | 'widget' | 'drop-char' | 'add-char' | 'join' | 'split' | 'smart-quote';
type Editor = { files: boolean | 'preview'; refuses?: boolean; draft?: string; replaces?: boolean; late?: number; deaf?: boolean; blocks?: boolean; quirk?: Quirk };

async function editor(page: Page, { files, refuses = false, draft, replaces = false, late = 0, deaf = false, blocks = false, quirk }: Editor): Promise<void> {
  await page.setContent('<meta charset="utf-8"><textarea id="title"></textarea><div id="ed" contenteditable="true"></div>');
  await page.addScriptTag({ content: parser });
  await page.evaluate(
    ({ files, refuses, draft, replaces, late, deaf, blocks, quirk, script }) => {
      const ed = document.getElementById('ed')!;
      let own: Range | null = null;
      const load = (html: string) => {
        ed.innerHTML = html;
        own = document.createRange();
        own.selectNodeContents(ed);
        own.collapse(false);
      };
      if (draft !== undefined) {
        if (late) setTimeout(() => load(draft), late);
        else load(draft);
        document.addEventListener('selectionchange', (e) => {
          if (deaf || e.isTrusted || document.activeElement !== ed) return;
          own = getSelection()!.getRangeAt(0).cloneRange();
        });
      }
      // The editor's own caret, where it keeps one, moves past what went in.
      const put = (range: Range, node: Node) => {
        const last = node.nodeType === Node.DOCUMENT_FRAGMENT_NODE ? node.lastChild : node;
        range.insertNode(node);
        if (!own) return;
        own = document.createRange();
        if (last) own.setStartAfter(last);
        own.collapse(true);
      };
      // Rebuild only the article shapes exercised here. Parsed nodes stay inert.
      const articleFragment = (html: string) => {
        const { fixtureParser } = window as unknown as { fixtureParser: Pick<typeof import('parse5'), 'parseFragment'> };
        const body = fixtureParser.parseFragment(html);
        const tags = new Set(['p', 'h1', 'h2', 'h3', 'a', 'strong', 'ul', 'li', 'table', 'tbody', 'tr', 'th', 'td', 'pre', 'code', 'figure', 'img']);
        const copy = (node: DefaultTreeAdapterMap['childNode']): Node => {
          if ('value' in node) return document.createTextNode(node.value);
          if (!('tagName' in node) || !tags.has(node.tagName)) throw new Error('Unexpected article element');
          const el = document.createElement(node.tagName);
          for (const { name, value } of node.attrs) {
            if (name === 'dir' && value === 'rtl') el.dir = 'rtl';
            if (el instanceof HTMLAnchorElement && name === 'href' && (value === 'https://example.org/a' || value === 'https://example.org/zh')) el.href = value;
            if (el instanceof HTMLImageElement && name === 'alt') el.alt = value;
            if (el instanceof HTMLImageElement && name === 'src' && (value === 'https://site.example/a.png' || value === 'https://site.example/b.png')) el.src = value;
          }
          el.append(...node.childNodes.map(copy));
          return el;
        };
        const fragment = document.createDocumentFragment();
        fragment.append(...body.childNodes.map(copy));
        return fragment;
      };
      ed.addEventListener('paste', (e) => {
        e.preventDefault();
        if (refuses) return;
        if (replaces && !e.clipboardData!.files[0]) {
          ed.replaceChildren(articleFragment(e.clipboardData!.getData('text/html')));
          return;
        }
        const range = own ?? getSelection()!.getRangeAt(0);
        const file = e.clipboardData!.files[0];
        if (file) {
          if (!files) return;
          const img = document.createElement('img');
          img.alt = file.name;
          if (files === 'preview') img.src = 'data:image/png;base64,';
          range.deleteContents();
          const para = blocks ? (range.startContainer as Element).closest?.('p') ?? range.startContainer.parentElement!.closest('p') : null;
          if (para) {
            const figure = document.createElement('figure');
            figure.append(img);
            para.before(figure);
            return;
          }
          put(range, img);
          return;
        }
        range.deleteContents();
        put(range, articleFragment(e.clipboardData!.getData('text/html')));
        if (quirk) setTimeout(() => reshape(quirk), 100);
      });
      const reshape = (how: string) => {
        const plain = (p: Element) => !p.textContent!.includes('⟦') && p.children.length === 0 && p.textContent!.length > 4;
        const paras = Array.from(ed.querySelectorAll('p')).filter(plain);
        if (how === 'title-redraw') {
          const old = document.getElementById('title') as HTMLTextAreaElement;
          const next = old.cloneNode() as HTMLTextAreaElement;
          next.value = old.value;
          old.replaceWith(next);
        } else if (how === 'widget') {
          const p = paras[0];
          const widget = document.createElement('span');
          widget.contentEditable = 'false';
          widget.textContent = p.textContent!.slice(0, 5);
          p.firstChild!.nodeValue = p.firstChild!.nodeValue!.slice(5);
          p.prepend(widget);
        } else if (how === 'drop-char') {
          paras[0].firstChild!.nodeValue = paras[0].firstChild!.nodeValue!.slice(0, -1);
        } else if (how === 'add-char') {
          paras[0].firstChild!.nodeValue += '\u00b7';
        } else if (how === 'smart-quote') {
          // An editor's own typography: curly marks for straight ones, a hyphen that does not break, the same length.
          ed.querySelectorAll('p').forEach((p) => { p.textContent = p.textContent!.replace(/'/g, '\u2019').replace(/"([^"]*)"/g, '\u201c$1\u201d').replace(/ - /g, ' \u2011 '); });
        } else if (how === 'join') {
          const [a, b] = paras;
          a.append(' ', ...Array.from(b.childNodes));
          b.remove();
        } else if (how === 'split') {
          const p = paras[0];
          const rest = p.cloneNode() as Element;
          rest.textContent = p.textContent!.slice(5);
          p.textContent = p.textContent!.slice(0, 5);
          p.after(rest);
        }
      };
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
      (window as unknown as { fill: (job: string) => Promise<string> }).fill = new AsyncFunction('job', script);
    },
    { files, refuses, draft, replaces, late, deaf, blocks, quirk, script: SCRIPT },
  );
}

type Answer = { result: string; placed: number; missing: string[]; pastes: string[]; url: string; error?: string };
const fill = async (page: Page, job: object): Promise<Answer> =>
  JSON.parse(await page.evaluate((job) => (window as unknown as { fill: (job: string) => Promise<string> }).fill(job), JSON.stringify(job)));
const body = (page: Page) => page.locator('#ed').innerHTML();
const target = { body: '#ed', title: '#title' };
const picture = (name: string, base64 = PNG) => ({ picture: { url: `https://site.example/${name}`, name, type: 'image/png', base64 } });

const article = [
  { html: '<h2>Section</h2><p>See <a href="https://example.org/a">the page</a> and <strong>this</strong>.</p><ul><li>one</li><li>two</li></ul>' },
  { html: '<h3>Sub</h3><table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table><pre><code>fn main() {\n    go();\n}\n</code></pre>' },
];

test('the article goes in as it is, with its title, when the editor needs no reshaping', async ({ page }) => {
  await editor(page, { files: true });
  const answer = await fill(page, { editor: target, title: 'My title', parts: article });
  expect(answer).toMatchObject({ result: 'filled', missing: [] });
  expect(await page.inputValue('#title')).toBe('My title');
  const html = await body(page);
  expect(html).toMatch(/<h2>Section<\/h2>/);
  expect(html).toContain('href="https://example.org/a"');
  expect(html).toMatch(/<li>one<\/li><li>two<\/li>/);
  expect(html).toContain('<table>');
  expect(html.indexOf('Section')).toBeLessThan(html.indexOf('Sub'));
});

test('an editor with two heading levels, no tables and no code blocks gets each reshaped', async ({ page }) => {
  await editor(page, { files: true });
  await fill(page, { editor: target, parts: article, rules: { headings: 'two-levels', tables: 'rows', code: 'paragraphs' } });
  const html = await body(page);
  expect(html).toMatch(/<h1>Section<\/h1>/);
  expect(html).toMatch(/<h2>Sub<\/h2>/);
  expect(html).not.toMatch(/<h3|<table|<pre/);
  const paragraphs = await page.locator('#ed p').allTextContents();
  expect(paragraphs).toEqual(expect.arrayContaining(['A · B', '1 · 2', 'fn main() {', '}']));
  expect(paragraphs.some((p) => p.trim() === 'go();')).toBe(true);
});

test('Chinese and right-to-left text arrive whole', async ({ page }) => {
  await editor(page, { files: true });
  const answer = await fill(page, { editor: target, parts: [{ html: '<h2>第一章</h2><p>中文段落，<a href="https://example.org/zh">链接</a>。</p><p dir="rtl">مرحبا بالعالم</p>' }] });
  expect(answer.result).toBe('filled');
  const html = await body(page);
  for (const text of ['第一章', '中文段落，', '链接', 'مرحبا بالعالم', 'https://example.org/zh']) expect(html).toContain(text);
  expect(html).toContain('dir="rtl"');
});

test('each picture lands where it was, between the text around it, and no mark is left', async ({ page }) => {
  await editor(page, { files: true });
  const answer = await fill(page, { editor: target, parts: [article[0], picture('a.png'), article[1], picture('b.png')], picture_ms: 2000 });
  expect(answer).toMatchObject({ result: 'filled', placed: 2, missing: [], pastes: ['placed', 'placed'] });
  const html = await body(page);
  expect(html).not.toContain(MARK);
  expect(html.indexOf('two')).toBeLessThan(html.indexOf('alt="a.png"'));
  expect(html.indexOf('alt="a.png"')).toBeLessThan(html.indexOf('Sub'));
  expect(html.indexOf('Sub')).toBeLessThan(html.indexOf('alt="b.png"'));
});

test('a picture the editor makes a block of leaves no empty paragraph under it, and the paragraph after it stays', async ({ page }) => {
  await editor(page, { files: true, blocks: true });
  const answer = await fill(page, { editor: target, parts: [{ html: '<p>before</p>' }, picture('a.png'), { html: '<p>after</p>' }], picture_ms: 2000 });
  expect(answer).toMatchObject({ result: 'filled', placed: 1, missing: [] });
  const html = await body(page);
  expect(html).toContain('after');
  expect(html).not.toMatch(/<p>\s*(<br>)?\s*<\/p>/);
  expect(html.indexOf('before')).toBeLessThan(html.indexOf('alt="a.png"'));
  expect(html.indexOf('alt="a.png"')).toBeLessThan(html.indexOf('after'));
});

test('a contenteditable title is filled only when empty', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => {
    const title = document.createElement('div');
    title.id = 'title';
    title.contentEditable = 'true';
    title.addEventListener('paste', (e) => {
      e.preventDefault();
      const range = getSelection()!.getRangeAt(0);
      range.deleteContents();
      range.insertNode(document.createTextNode(e.clipboardData!.getData('text/plain')));
    });
    document.getElementById('title')!.replaceWith(title);
  });
  const job = { editor: target, title: 'My title', parts: article, timeout_ms: 1 };
  expect(await fill(page, job)).toMatchObject({ result: 'filled', missing: [] });
  expect(await page.locator('#title').textContent()).toBe('My title');
  await page.locator('#ed').fill('');
  expect(await fill(page, { ...job, title: 'Other title' })).toMatchObject({ result: 'refused', why: 'not-cleared' });
  expect(await page.locator('#title').textContent()).toBe('My title');
  expect(await page.locator('#ed').textContent()).toBe('');
});

const essay = '<p>This essay was originally a talk.</p>';
const note = '<p>Remember to check the dates</p>';
const send = { editor: target, title: 'My title', parts: [{ html: essay }] };

for (const [what, draft] of [
  ['another draft', '<h2>Old section</h2><p>Old text with <strong>bold</strong>.</p>'],
  ['a note before the article', note + essay],
  ['a note after the article', essay + note],
  ['only a picture', '<figure><img alt="old.png"></figure>'],
  ['only audio', '<audio controls=""></audio>'],
  ['a picture beside matching text', essay + '<img alt="old.png">'],
]) {
  test(`a draft holding ${what} keeps its body and empty title`, async ({ page }) => {
    await editor(page, { files: true, draft });
    const answer = await fill(page, { ...send, timeout_ms: 1 });
    expect(await body(page)).toBe(draft);
    expect(await page.inputValue('#title')).toBe('');
    expect(answer).toMatchObject({ result: 'refused', why: 'not-cleared', left: [] });
  });
}

test('a different picture with the same text and picture count is preserved', async ({ page }) => {
  const draft = essay + '<img alt="old.png">';
  await editor(page, { files: true, draft, replaces: true });
  const answer = await fill(page, { editor: target, parts: [{ html: essay + '<img alt="new.png">' }], timeout_ms: 1 });
  expect(await body(page)).toBe(draft);
  expect(answer).toMatchObject({ result: 'refused', why: 'not-cleared' });
});

test('an occupied editor is checked before a picture upload', async ({ page }) => {
  await editor(page, { files: true, draft: note });
  await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<input class="upload" type="file">'));
  const answer = await fill(page, { editor: { ...target, upload: '.upload' }, parts: [picture('a.png'), ...send.parts], timeout_ms: 1 });
  expect(await page.locator('.upload').evaluate((field: HTMLInputElement) => field.files!.length)).toBe(0);
  expect(await body(page)).toBe(note);
  expect(answer).toMatchObject({ result: 'refused', why: 'not-cleared' });
});

const coverStep = { step: 'first', editor: target, targets: ['#done', '#open'], ms: 1 };

test('cover preflight checks the editor again on a retry and keeps a cover that appears late', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<button id="open"></button>'));
  expect(await fill(page, coverStep)).toMatchObject({ first: 1, safe: true });
  await page.locator('#ed').evaluate((ed, note) => { ed.innerHTML = note; }, note);
  expect(await fill(page, coverStep)).toMatchObject({ safe: false });
  await page.locator('#ed').fill('');
  await page.evaluate(() => setTimeout(() => document.body.insertAdjacentHTML('beforeend', '<img id="done">'), 200));
  expect(await fill(page, coverStep)).toMatchObject({ first: 0 });
});

test('cover preflight refuses a missing editor or a title on its own', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<button id="open"></button>'));
  await page.locator('#title').fill('My draft');
  expect(await fill(page, coverStep)).toMatchObject({ safe: false });
  await page.locator('#title').fill('');
  await page.locator('#ed').evaluate((ed) => ed.remove());
  expect(await fill(page, coverStep)).toMatchObject({ safe: false });
});

test('a body fill into the title moss itself put there is accepted, a foreign title still refuses', async ({ page }) => {
  await editor(page, { files: true });
  const first = { editor: target, title: 'My title', parts: [], more: true };
  expect(await fill(page, first)).toMatchObject({ result: 'filled' });
  // The body fill has no title: it cannot tell the title is moss's own.
  expect(await fill(page, { editor: target, parts: article, timeout_ms: 1 })).toMatchObject({ result: 'refused', why: 'not-cleared' });
  expect(await fill(page, { editor: target, titled: 'Another title', parts: article, timeout_ms: 1 })).toMatchObject({ result: 'refused', why: 'not-cleared' });
  expect(await page.locator('#ed').textContent()).toBe('');
  expect(await fill(page, { editor: target, titled: 'My title', parts: article, timeout_ms: 1 })).toMatchObject({ result: 'filled', missing: [] });
  expect(await page.locator('#title').inputValue()).toBe('My title');
});

test('a body fill goes into a fresh draft whose body holds only the editor\'s own placeholder nodes and whose title the page restyled', async ({ page }) => {
  const hollow = '<p><img class="ProseMirror-separator" alt=""><br class="ProseMirror-trailingBreak"></p><div class="ProseMirror-gapcursor"></div>';
  await editor(page, { files: true, draft: hollow });
  await page.locator('#title').fill('  My\u00a0\u00a0 \u201ctitle\u201d  that the page\u2019s cut short');
  expect(await fill(page, { editor: target, titled: 'My "title" that the page\'s cut short and more', parts: article, timeout_ms: 1 })).toMatchObject({ result: 'filled', missing: [] });
  await editor(page, { files: true, draft: hollow });
  await page.locator('#title').fill('A title a person wrote');
  expect(await fill(page, { editor: target, titled: 'My title', parts: article, timeout_ms: 1 })).toMatchObject({ result: 'refused', why: 'not-cleared', held: 'title' });
  await editor(page, { files: true, draft: '<p>Typed by a person</p>' });
  expect(await fill(page, { editor: target, parts: article, timeout_ms: 1 })).toMatchObject({ result: 'refused', why: 'not-cleared', held: 'body-text' });
});

test('a fresh draft with an empty paragraph and a non-editable placeholder takes the text, cover and picture checks', async ({ page }) => {
  const draft = '<p></p><div class="placeholder" contenteditable="false"></div>';
  await editor(page, { files: true, draft });
  await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<button id="open"></button><input id="file" type="file"><input class="upload" type="file">'));
  await page.locator('#title').fill('My title');
  expect(await fill(page, { editor: target, parts: article, timeout_ms: 1 })).toMatchObject({ result: 'refused', held: 'title' });
  expect(await fill(page, { ...coverStep, titled: 'My title' })).toMatchObject({ safe: true });
  const file = { step: 'file', editor: target, target: '#file', picture: picture('a.png').picture };
  expect(await fill(page, { ...file, titled: 'My title' })).not.toMatchObject({ blocked: true });
  expect(await fill(page, { editor: target, titled: 'My title', parts: article, timeout_ms: 1 })).toMatchObject({ result: 'filled', missing: [] });
});

test('a draft this send made takes the text whatever its body holds, and a placeholder with text is no content before the title', async ({ page }) => {
  const placeholder = '<div contenteditable="false" data-placeholder="Write here, or paste your article">Write here, or paste your article</div><p><br></p>';
  // Before the title, a non-editable node never counts.
  await editor(page, { files: true, draft: placeholder });
  expect(await fill(page, { editor: target, title: 'My title', parts: article, timeout_ms: 1 })).toMatchObject({ result: 'filled' });
  // A reopened draft with real writing still refuses, and says what held it.
  await editor(page, { files: true, draft: '<p>Written by a person</p>' });
  expect(await fill(page, { editor: target, titled: 'My title', parts: article, timeout_ms: 1 })).toMatchObject({ result: 'refused', why: 'not-cleared', held: 'body-text', shape: 'p/19' });
  // The draft this send made is not judged by its body.
  await editor(page, { files: true, draft: '<p>Left by the page itself</p>' });
  await page.locator('#title').fill('My title');
  expect(await fill(page, { editor: target, titled: 'My title', fresh: true, parts: article, timeout_ms: 1 })).toMatchObject({ result: 'filled' });
});

test('a cover and a picture are placed on a draft that holds only the title moss put there', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<button id="open"></button><input id="file" type="file"><input class="upload" type="file">'));
  await page.locator('#title').fill('My title');
  expect(await fill(page, coverStep)).toMatchObject({ safe: false });
  expect(await fill(page, { ...coverStep, titled: 'My title' })).toMatchObject({ first: 1, safe: true });
  expect(await fill(page, { ...coverStep, titled: 'Another title' })).toMatchObject({ safe: false });
  const file = { step: 'file', editor: target, target: '#file', picture: picture('a.png').picture };
  expect(await fill(page, file)).toMatchObject({ blocked: true });
  expect(await fill(page, { ...file, titled: 'My title' })).not.toMatchObject({ blocked: true });
  const upload = { editor: { ...target, upload: '.upload' }, parts: [picture('a.png'), ...send.parts], timeout_ms: 1 };
  expect(await fill(page, upload)).toMatchObject({ result: 'refused', why: 'not-cleared' });
  expect(await fill(page, { ...upload, titled: 'My title' })).not.toMatchObject({ why: 'not-cleared' });
});

test('cover file handoff refuses a draft restored while the dialog opened', async ({ page }) => {
  await editor(page, { files: true, draft: note });
  await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<input id="file" type="file">'));
  const job = { step: 'file', editor: target, target: '#file', picture: picture('a.png').picture };
  expect(await fill(page, job)).toMatchObject({ blocked: true });
  expect(await page.locator('#file').evaluate((field: HTMLInputElement) => field.files!.length)).toBe(0);
});

test('cover file handoff keeps a cover restored while the dialog opened', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<img id="done"><input id="file" type="file">'));
  const job = { step: 'file', editor: target, done: '#done', target: '#file', picture: picture('a.png').picture };
  expect(await fill(page, job)).toMatchObject({ blocked: true });
  expect(await page.locator('#file').evaluate((field: HTMLInputElement) => field.files!.length)).toBe(0);
});

for (const media of ['a cover', 'an upload']) {
  test(`a draft restored before ${media} prevents the file handoff`, async ({ page }) => {
    await editor(page, { files: true, draft: note, late: 200 });
    await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<button id="open"></button><input id="file" type="file">'));
    if (media === 'a cover') expect(await fill(page, coverStep)).toMatchObject({ safe: false });
    else {
      const job = { editor: { ...target, upload: '#file' }, parts: [picture('a.png'), ...send.parts] };
      expect(await fill(page, job)).toMatchObject({ result: 'refused', why: 'not-cleared', placed: 0 });
    }
    expect(await page.locator('#file').evaluate((field: HTMLInputElement) => field.files!.length)).toBe(0);
    expect(await body(page)).toBe(note);
  });
}

test('a draft that loads after its editor appears is preserved', async ({ page }) => {
  await editor(page, { files: true, draft: note, late: 800 });
  const answer = await fill(page, send);
  expect(await body(page)).toBe(note);
  expect(await page.inputValue('#title')).toBe('');
  expect(answer).toMatchObject({ result: 'refused', why: 'not-cleared' });
});

test('a draft arriving during selection is preserved even if the editor replaces on paste', async ({ page }) => {
  await editor(page, { files: true, replaces: true });
  await page.locator('#ed').evaluate((ed, note) => ed.addEventListener('focus', () => { ed.innerHTML = note; }), note);
  expect(await fill(page, { ...send, timeout_ms: 1 })).toMatchObject({ result: 'refused', why: 'not-cleared' });
  expect(await body(page)).toBe(note);
  expect(await page.inputValue('#title')).toBe('');
});

for (const [what, before, after] of [
  ['a prefix', note, ''],
  ['a suffix', '', note],
  ['a second copy', '', essay],
  ['a picture', '', '<img alt="old.png">'],
]) {
  test(`late hydration adds ${what} without a delete or second paste`, async ({ page }) => {
    await editor(page, { files: true });
    await page.locator('#ed').evaluate((ed, [before, after]) => {
      ed.addEventListener('paste', () => {
        ed.dataset.pastes = String(Number(ed.dataset.pastes || 0) + 1);
        if (ed.dataset.pastes === '1') setTimeout(() => {
          ed.insertAdjacentHTML('afterbegin', before);
          ed.insertAdjacentHTML('beforeend', after);
        }, 200);
      });
    }, [before, after]);
    const answer = await fill(page, send);
    expect(await body(page)).toBe(before + essay + after);
    expect(await page.inputValue('#title')).toBe('');
    expect(await page.locator('#ed').getAttribute('data-pastes')).toBe('1');
    expect(answer).toMatchObject({ result: 'refused', why: 'differs', left: [] });
  });
}

test('a second send neither appends the same article nor overwrites an edit', async ({ page }) => {
  await editor(page, { files: true, draft: '', deaf: true });
  const job = { ...send, timeout_ms: 1 };
  expect(await fill(page, job)).toMatchObject({ result: 'filled' });
  expect(await fill(page, job)).toMatchObject({ result: 'filled' });
  expect(await body(page)).toBe(essay);
  await page.locator('#ed').evaluate((ed, note) => ed.insertAdjacentHTML('beforeend', note), note);
  expect(await fill(page, job)).toMatchObject({ result: 'refused', why: 'not-cleared' });
  expect(await body(page)).toBe(essay + note);
});

const opening = '<p>' + 'Water and light cross the valley. '.repeat(5).trim() + '</p>';

test('an article whose opening paragraph comes back after a middle section is filled, not refused as repeated', async ({ page }) => {
  await editor(page, { files: true });
  const html = opening + '<p>Middle section.</p>' + opening + '<p>The last paragraph.</p>';
  expect(await fill(page, { editor: target, parts: [{ html }] })).toMatchObject({ result: 'filled' });
  expect(await body(page)).toBe(html);
});

test('a paste the editor keeps only the first paragraph of is refused as differing, not reported filled', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => {
    const ed = document.getElementById('ed')!;
    new MutationObserver(() => ed.querySelectorAll('p + p').forEach((p) => p.remove())).observe(ed, { childList: true });
  });
  const html = opening + '<p>The last paragraph must be present.</p>';
  expect(await fill(page, { editor: target, parts: [{ html }] })).toMatchObject({ result: 'refused', why: 'cut' });
});

// Six paragraphs of 3970 characters without spaces, the first 656 of them in the opening one.
const paragraph = (n: number, size: number) => `<p>${`${n}st`.padEnd(6, 'a')} ${Array.from({ length: size }, (_, i) => String.fromCharCode(97 + ((i * 7 + n * (i % 11)) % 26))).join('').slice(0, size - 6).replace(/(.{7})/g, '$1 ').trim()}</p>`;
const SIX = [656, 700, 640, 660, 654, 660].map((size, i) => paragraph(i + 1, size));

test('a fresh draft whose editor keeps 656 of 3970 characters is refused, not reported filled', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => {
    const ed = document.getElementById('ed')!;
    new MutationObserver(() => ed.querySelectorAll('p + p').forEach((p) => p.remove())).observe(ed, { childList: true });
  });
  expect(await fill(page, { editor: target, title: 'My title', fresh: true, parts: [{ html: SIX.join('') }] }))
    .toMatchObject({ result: 'refused', why: 'cut', cut: 3314, diff: { half: 'text', want: 3970, have: 656 } });
});

const CHINESE = '<p>山水之间有一条很长的路，我们走了整整一天。</p>';
const REPEATS = [SIX[0], SIX[1], SIX[2], SIX[0], SIX[4]];
for (const { what, at, parts } of [
  { what: 'its first paragraph', at: 0, parts: SIX },
  { what: 'a paragraph in the middle', at: 2, parts: SIX },
  { what: 'a Chinese sentence', at: 1, parts: [SIX[0], CHINESE, SIX[1]] },
  { what: 'an opening that comes again later', at: 0, parts: REPEATS },
  { what: 'the opening where it comes again', at: 3, parts: REPEATS },
]) {
  test(`a fresh draft that loses ${what} is refused, even when the editor adds as much elsewhere`, async ({ page }) => {
    await editor(page, { files: true });
    await page.evaluate((nth) => {
      const ed = document.getElementById('ed')!;
      const watch = new MutationObserver(() => {
        const lost = ed.children[nth];
        if (!lost) return;
        watch.disconnect();
        const added = document.createElement('p');
        added.textContent = 'z'.repeat(lost.textContent!.length);
        lost.remove();
        ed.append(added);
      });
      watch.observe(ed, { childList: true });
    }, at);
    expect(await fill(page, { editor: target, title: 'My title', fresh: true, parts: [{ html: parts.join('') }] })).toMatchObject({ result: 'refused', why: 'cut' });
  });
}

// Each cut is a paragraph, a place in it and how many characters go.
for (const { what, cuts, parts, lost } of [
  { what: 'drops four characters', cuts: [[1, 60, 4]], parts: SIX, lost: 4 },
  { what: 'makes two small changes close together', cuts: [[1, 66, 1], [1, 60, 1]], parts: SIX, lost: 2 },
  { what: 'drops one of the last characters', cuts: [[5, -3, 1]], parts: SIX, lost: 1 },
  { what: 'tidies an opening that comes again later', cuts: [[0, 60, 1]], parts: REPEATS, lost: 1 },
]) {
  test(`a fresh draft is filled when the editor ${what}`, async ({ page }) => {
    await editor(page, { files: true });
    await page.evaluate((all) => {
      const ed = document.getElementById('ed')!;
      const watch = new MutationObserver(() => {
        if (ed.children.length < 5) return;
        watch.disconnect();
        // Counted without spaces, as the check counts.
        for (const [nth, from, size] of all) {
          const bare = ed.children[nth].textContent!.replace(/\s/g, '');
          const at = from < 0 ? bare.length + from : from;
          ed.children[nth].textContent = bare.slice(0, at) + bare.slice(at + size);
        }
      });
      watch.observe(ed, { childList: true });
    }, cuts);
    expect(await fill(page, { editor: target, title: 'My title', fresh: true, parts: [{ html: parts.join('') }] })).toMatchObject({ result: 'filled', diff: { half: 'text', lost } });
  });
}

for (const { what, from, to } of [
  { what: 'makes the Chinese marks half-width', from: '，。！？：；（）', to: ',.!?:;()' },
  { what: 'turns …… into ...', from: '……', to: '...' },
  { what: 'draws five emoji in a row as pictures', from: '🎉🎉👩🏽‍🚀❤️🇫🇷', to: '' },
]) {
  test(`a whole fresh draft is filled when the editor ${what}`, async ({ page }) => {
    await editor(page, { files: true });
    await page.evaluate(({ from, to }) => {
      const ed = document.getElementById('ed')!;
      const watch = new MutationObserver(() => {
        const p = ed.querySelector('p');
        if (!p?.textContent!.includes(from)) return;
        watch.disconnect();
        p.textContent = to.length === from.length ? [...p.textContent!].map((c) => to[from.indexOf(c)] ?? c).join('') : p.textContent!.replace(from, to);
      });
      watch.observe(ed, { childList: true });
    }, { from, to });
    const html = `<p>山水之间${from}有一条很长的路</p>${SIX[1]}`;
    expect(await fill(page, { editor: target, title: 'My title', fresh: true, parts: [{ html }] })).toMatchObject({ result: 'filled', diff: { half: 'text' } });
  });
}

test('the characters missing are counted without the emoji an editor draws as pictures', async ({ page }) => {
  await editor(page, { files: true });
  await page.evaluate(() => {
    const ed = document.getElementById('ed')!;
    const watch = new MutationObserver(() => {
      if (ed.children.length < 2) return;
      watch.disconnect();
      ed.children[0].textContent = ed.children[0].textContent!.replace(/🎉/gu, '');
      ed.children[1].remove();
    });
    watch.observe(ed, { childList: true });
  });
  const parts = [{ html: `<p>山水之间${'🎉'.repeat(20)}有一条很长的路</p><p>走到尽头是一座很老的桥</p>` }];
  expect(await fill(page, { editor: target, title: 'My title', fresh: true, parts })).toMatchObject({ result: 'refused', why: 'cut', cut: 11 });
});

test('a second try that finds the first paste landed late and cut short says so', async ({ page }) => {
  await editor(page, { files: true, draft: SIX[0] });
  expect(await fill(page, { editor: target, parts: [{ html: SIX.join('') }] })).toMatchObject({ result: 'refused', why: 'cut', held: 'body-short', cut: 3314 });
  expect(await body(page)).toBe(SIX[0]);
});

test('a list whose emoji an editor draws as pictures is still a cut draft when it lands late and short', async ({ page }) => {
  const lines = ['山水之间有一条路很长', '桥的那一边是旧车站台', '候车的人都带着一把伞', '雨停以后灯一盏盏亮了'];
  await editor(page, { files: true, draft: lines.slice(0, 2).map((l) => `<p>${l}</p>`).join('') });
  expect(await fill(page, { editor: target, parts: [{ html: lines.map((l) => `<p>✅${l}</p>`).join('') }] })).toMatchObject({ result: 'refused', why: 'cut', cut: 20 });
});

test("a second try never calls a person's note that quotes the article a cut draft", async ({ page }) => {
  const quoted = '<p>山水之间有一条很长的路，走到尽头是一座桥。</p>';
  await editor(page, { files: true, draft: `<p>${'我自己写的一段话，和别的都没有关系。'.repeat(8)}</p>${quoted}` });
  expect(await fill(page, { editor: target, parts: [{ html: quoted + SIX.join('') }] })).toMatchObject({ result: 'refused', why: 'not-cleared', held: 'body-text' });
});

test("a second try that finds a person's own words never calls them a cut draft", async ({ page }) => {
  await editor(page, { files: true, draft: note });
  expect(await fill(page, { editor: target, parts: [{ html: SIX.join('') }] })).toMatchObject({ result: 'refused', why: 'not-cleared', held: 'body-text' });
});

test('an editor that sets straight quotes and hyphens in its own typography still holds the text it was given', async ({ page }) => {
  await editor(page, { files: true, quirk: 'smart-quote' });
  const html = '<p>It\'s a "quiet" valley - water and light cross it, and it\'s wide enough to hold a long first paragraph.</p><p>Then "a second" one.</p>';
  expect(await fill(page, { editor: target, parts: [{ html }] })).toMatchObject({ result: 'filled' });
});

test('a different letter is still a difference after the editor\'s typography', async ({ page }) => {
  await editor(page, { files: true, quirk: 'add-char' });
  const html = '<p>It\'s a "quiet" valley - water and light cross it, and it\'s wide enough to hold a long first paragraph.</p>';
  expect(await fill(page, { editor: target, parts: [{ html }] })).toMatchObject({ result: 'refused', why: 'differs' });
});

test('refusing a draft does not clean up a picture mark that was already there', async ({ page }) => {
  const draft = '<p>⟦moss-picture-1⟧</p>';
  await editor(page, { files: true, draft });
  const answer = await fill(page, { editor: target, parts: [picture('a.png')], timeout_ms: 1 });
  expect(await body(page)).toBe(draft);
  expect(answer).toMatchObject({ result: 'refused', why: 'not-cleared', left: [] });
});

test('a picture the editor does not take is named, and its mark removed', async ({ page }) => {
  await editor(page, { files: false });
  const answer = await fill(page, { editor: target, parts: [article[0], picture('a.png')], picture_ms: 500 });
  expect(answer).toMatchObject({ result: 'filled', placed: 0, missing: ['https://site.example/a.png'] });
  expect(await body(page)).not.toContain(MARK);
});

test('the paste of each picture says how it ended, so a send log shows which the editor ignored', async ({ page }) => {
  await editor(page, { files: false });
  const answer = await fill(page, { editor: target, parts: [article[0], picture('a.png'), picture('b.png')], picture_ms: 500 });
  expect(answer.pastes).toEqual(['ignored', 'skipped']);
});

test('a fill that fails halfway leaves no mark in the draft and names the pictures not placed', async ({ page }) => {
  await editor(page, { files: true });
  const answer = await fill(page, { editor: target, parts: [article[0], picture('bad.png', '%%not base64%%'), article[1], picture('b.png')], picture_ms: 500 });
  expect(answer.result).toBe('refused');
  expect(answer.missing).toEqual(['https://site.example/bad.png', 'https://site.example/b.png']);
  const html = await body(page);
  expect(html).not.toContain(MARK);
  expect(html).toContain('Sub');
});

test('a picture moss could not read is named, and the text around it goes in', async ({ page }) => {
  await editor(page, { files: true });
  const answer = await fill(page, { editor: target, parts: [{ html: '<p>a</p>' }, picture('gone.png', ''), { html: '<p>b</p>' }] });
  expect(answer).toMatchObject({ result: 'filled', missing: ['https://site.example/gone.png'] });
  expect(await page.locator('#ed p').allTextContents()).toEqual(['a', 'b']);
});

test('an editor that ignores the paste is reported as refusing it', async ({ page }) => {
  await editor(page, { files: true, refuses: true });
  expect(await fill(page, { editor: target, parts: article })).toMatchObject({ result: 'refused', why: 'no-change' });
});

test('a draft already holding the article is answered as filled and left as it is', async ({ page }) => {
  const held = '<p>First.</p><p>Second.</p>';
  await editor(page, { files: true, draft: held, replaces: true });
  // The picture's file was not read, as in a second send of the same article.
  const answer = await fill(page, { editor: target, parts: [{ html: '<p>First.</p>' }, picture('a.png', ''), { html: '<p>Second.</p>' }] });
  expect(answer).toMatchObject({ result: 'filled', missing: ['https://site.example/a.png'] });
  expect(answer).not.toHaveProperty('why');
  expect(await body(page)).toBe(held);
});

test('a draft already holding the article, with the editor\'s own line breaks between paragraphs, is filled without a delete', async ({ page }) => {
  const held = '<p>First.</p>\n<p>Second.</p>';
  await editor(page, { files: true, draft: held, replaces: true });
  // It draws itself from its own model: a delete is put back, and a paste gets its spacing.
  await page.evaluate((held) => {
    const ed = document.getElementById('ed')!;
    ed.addEventListener('input', () => { if (ed.innerHTML !== held) ed.innerHTML = held; });
    ed.addEventListener('paste', () => { ed.innerHTML = ed.innerHTML.replace(/<\/p><p>/g, '</p>\n<p>'); });
  }, held);
  expect(await fill(page, { editor: target, parts: [{ html: '<p>First.</p><p>Second.</p>' }] })).toMatchObject({ result: 'filled' });
  expect(await body(page)).toBe(held);
});

test('an editor with an existing title keeps it and gets no paste', async ({ page }) => {
  await editor(page, { files: true });
  await page.locator('#title').fill('My other draft');
  expect(await fill(page, send)).toMatchObject({ result: 'refused', why: 'not-cleared' });
  expect(await page.inputValue('#title')).toBe('My other draft');
  expect(await body(page)).toBe('');
});

type Upload = { multiple?: boolean; opens?: boolean };

// A network whose note starts from pictures: only an upload field, until the
// field's change event has files; then the title and the editor appear.
async function uploadPage(page: Page, { multiple = true, opens = true }: Upload = {}): Promise<void> {
  await editor(page, { files: false });
  await page.evaluate(
    ({ multiple, opens }) => {
      document.getElementById('title')!.remove();
      const ed = document.getElementById('ed')!;
      ed.remove();
      const field = document.createElement('input');
      field.type = 'file';
      field.accept = '.jpg,.jpeg,.png,.webp';
      field.multiple = multiple;
      field.className = 'upload';
      const got = document.createElement('ul');
      got.id = 'got';
      field.addEventListener('change', () => {
        for (const f of Array.from(field.files!)) got.insertAdjacentHTML('beforeend', `<li>${f.name}</li>`);
        if (opens && field.files!.length) {
          const title = document.createElement('input');
          title.id = 'title';
          document.body.append(title, ed);
        }
      });
      document.body.append(field, got);
    },
    { multiple, opens },
  );
}
const upload = { upload: 'input.upload', body: '#ed', title: '#title' };
const got = (page: Page) => page.locator('#got li').allTextContents();

test('pictures go to the upload field first, then the title and the text into the editor it opens', async ({ page }) => {
  await uploadPage(page);
  const answer = await fill(page, { editor: upload, title: 'My note', parts: [article[0], picture('a.png'), { html: '<p>after</p>' }, picture('b.png')] });
  expect(answer).toMatchObject({ result: 'filled', placed: 2, missing: [] });
  expect(await got(page)).toEqual(['a.png', 'b.png']);
  expect(await page.inputValue('#title')).toBe('My note');
  const html = await body(page);
  expect(html).not.toContain(MARK);
  expect(html).not.toContain('<img');
  expect(html.indexOf('two')).toBeLessThan(html.indexOf('after'));
});

test('a single-picture field takes the first picture and names the rest', async ({ page }) => {
  await uploadPage(page, { multiple: false });
  const answer = await fill(page, { editor: upload, parts: [{ html: '<p>a</p>' }, picture('a.png'), picture('b.png')] });
  expect(answer).toMatchObject({ result: 'filled', placed: 1, missing: ['https://site.example/b.png'] });
  expect(await got(page)).toEqual(['a.png']);
});

test('a picture the field does not accept is named and the others go in', async ({ page }) => {
  await uploadPage(page);
  const gif = { picture: { url: 'https://site.example/c.gif', name: 'c.gif', type: 'image/gif', base64: PNG } };
  const answer = await fill(page, { editor: upload, parts: [{ html: '<p>a</p>' }, gif, picture('a.png')] });
  expect(answer).toMatchObject({ result: 'filled', placed: 1, missing: ['https://site.example/c.gif'] });
  expect(await got(page)).toEqual(['a.png']);
});

test('a field that accepts none of the pictures answers refused at once, naming them', async ({ page }) => {
  await uploadPage(page);
  const gif = { picture: { url: 'https://site.example/c.gif', name: 'c.gif', type: 'image/gif', base64: PNG } };
  const started = Date.now();
  const answer = await fill(page, { editor: upload, parts: [{ html: '<p>a</p>' }, gif], timeout_ms: 20000 });
  expect(Date.now() - started).toBeLessThan(5000);
  expect(answer).toMatchObject({ result: 'refused', placed: 0, missing: ['https://site.example/c.gif'] });
  expect(await got(page)).toEqual([]);
});

test('no upload field, as on another tab or a sign-in, answers no-editor after the wait', async ({ page }) => {
  await editor(page, { files: true });
  const answer = await fill(page, { editor: { ...upload, upload: 'input.no-such-field' }, parts: [picture('a.png')], timeout_ms: 1000 });
  expect(answer).toMatchObject({ result: 'no-editor', placed: 0 });
});

test('pictures handed over with no editor appearing after them answer refused', async ({ page }) => {
  await uploadPage(page, { opens: false });
  const answer = await fill(page, { editor: upload, parts: [{ html: '<p>a</p>' }, picture('a.png')], timeout_ms: 1000 });
  expect(answer.result).toBe('refused');
  expect(await got(page)).toEqual(['a.png']);
});

test('no editor on the page, as on a sign-in, answers no-editor after the wait', async ({ page }) => {
  await editor(page, { files: true });
  const started = Date.now();
  const answer = await fill(page, { editor: { body: '.no-such-editor' }, parts: article, timeout_ms: 1000 });
  expect(answer.result).toBe('no-editor');
  expect(Date.now() - started).toBeLessThan(4000);
});

test('an empty fill waits for the element and changes nothing', async ({ page }) => {
  await page.setContent('<meta charset="utf-8"><input id="other"><a id="link" href="#x">Post</a>');
  await page.evaluate((script) => {
    (window as unknown as { clicks: number }).clicks = 0;
    document.getElementById('link')!.addEventListener('click', () => (window as unknown as { clicks: number }).clicks++);
    document.getElementById('other')!.focus();
    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    (window as unknown as { fill: unknown }).fill = new AsyncFunction('job', script);
  }, SCRIPT);
  const before = await page.locator('#link').evaluate((el) => el.outerHTML);
  const answer = await fill(page, { editor: { body: '#link' }, parts: [], timeout_ms: 1 });
  expect(answer).toMatchObject({ result: 'filled', placed: 0, missing: [] });
  expect(await page.evaluate(() => document.activeElement?.id)).toBe('other');
  expect(await page.locator('#link').evaluate((el) => el.outerHTML)).toBe(before);
  expect(await page.evaluate(() => (window as unknown as { clicks: number }).clicks)).toBe(0);
});

// An editor that takes no pasted file, as LinkedIn's: every file paste is ignored.
test('an editor that ignores a pasted picture costs about 3 s, not the picture wait, and the rest are named without a paste', async ({ page }) => {
  await editor(page, { files: false });
  await page.evaluate(() => {
    (window as unknown as { filePastes: number }).filePastes = 0;
    document.getElementById('ed')!.addEventListener('paste', (e) => { if (e.clipboardData!.files.length) (window as unknown as { filePastes: number }).filePastes++; });
  });
  const started = Date.now();
  const answer = await fill(page, { editor: target, parts: [article[0], picture('a.png'), picture('b.png'), picture('c.png')] });
  expect(Date.now() - started).toBeLessThan(7500);
  expect(answer).toMatchObject({ result: 'filled', placed: 0, missing: ['https://site.example/a.png', 'https://site.example/b.png', 'https://site.example/c.png'] });
  expect(await page.evaluate(() => (window as unknown as { filePastes: number }).filePastes)).toBe(1);
  expect(await body(page)).not.toContain(MARK);
});

test('an upload that shows its progress at once and lands after 4 s is waited for', async ({ page }) => {
  await editor(page, { files: false });
  await page.evaluate(() => {
    const ed = document.getElementById('ed')!;
    ed.addEventListener('paste', (e) => {
      const file = e.clipboardData!.files[0];
      if (!file) return;
      const range = getSelection()!.getRangeAt(0).cloneRange();
      const progress = document.createElement('progress');
      ed.appendChild(progress);
      setTimeout(() => { const img = document.createElement('img'); img.alt = file.name; range.deleteContents(); range.insertNode(img); progress.remove(); }, 4000);
    });
  });
  const answer = await fill(page, { editor: target, parts: [article[0], picture('slow.png')] });
  expect(answer).toMatchObject({ result: 'filled', placed: 1, missing: [] });
  expect(await body(page)).toContain('alt="slow.png"');
});

// An article editor given pictures in the pasted HTML: `then` is what it makes
// of each of them, after `ms`, as the one at the address its storage gives or none.
test.describe('pictures in the pasted HTML', () => {
  const SITE = 'https://site.example/';
  const html = `<p>One</p><figure><img src="${SITE}a.png"></figure><p>Two</p><figure><img src="${SITE}b.png"></figure>`;
  const given = async (page: Page, steps: [ms: number, srcs: (string | null)[]][], code = html, rehosts = true): Promise<Answer> => {
    await editor(page, { files: true });
    await page.evaluate((steps) => {
      const ed = document.getElementById('ed')!;
      ed.addEventListener('paste', () => {
        for (const [ms, srcs] of steps) {
          setTimeout(() => {
            const imgs = [...ed.querySelectorAll('img')];
            srcs.forEach((src, i) => (src === null ? imgs[i].remove() : imgs[i].setAttribute('src', src)));
          }, ms);
        }
      });
    }, steps);
    return fill(page, { editor: { ...target, rehosts }, parts: [{ html: code }] });
  };
  const HOSTED = ['https://media.network.example/1', 'https://media.network.example/2'];

  test('re-hosted at once, both are placed', async ({ page }) => {
    expect(await given(page, [[0, HOSTED]])).toMatchObject({ result: 'filled', placed: 2, missing: [] });
  });

  test('re-hosted after 8 s, both are placed', async ({ page }) => {
    expect(await given(page, [[8000, HOSTED]])).toMatchObject({ result: 'filled', placed: 2, missing: [] });
  });

  for (const [which, gone, srcs] of [['first', 'a.png', [null, HOSTED[1]]], ['second', 'b.png', [HOSTED[0], null]]] as const) {
    test(`the ${which} dropped 2 s after the paste is the one named`, async ({ page }) => {
      expect(await given(page, [[0, HOSTED], [2000, [...srcs]]])).toMatchObject({ result: 'filled', placed: 1, missing: [SITE + gone] });
    });
  }

  test('one left at the site\'s address is named, the re-hosted one is not', async ({ page }) => {
    expect(await given(page, [[500, [`${SITE}a.png`, HOSTED[1]]]])).toMatchObject({ result: 'filled', placed: 1, missing: [`${SITE}a.png`] });
  });

  test('one left at the site\'s address is placed where the network is not known to re-host', async ({ page }) => {
    const began = Date.now();
    expect(await given(page, [[500, [`${SITE}a.png`, null]]], html, false)).toMatchObject({ result: 'filled', placed: 1, missing: [`${SITE}b.png`] });
    // Only that the fill did not wait out its 15 s for a host.
    expect(Date.now() - began).toBeLessThan(12_000);
  });

  test('previews that never upload are named', async ({ page }) => {
    expect(await given(page, [[0, ['blob:https://network.example/1', 'blob:https://network.example/2']]])).toMatchObject({ placed: 0, missing: [`${SITE}a.png`, `${SITE}b.png`] });
  });

  test('an editor that takes none ends naming all', async ({ page }) => {
    const began = Date.now();
    expect(await given(page, [[0, [null, null]]])).toMatchObject({ result: 'filled', placed: 0, missing: [`${SITE}a.png`, `${SITE}b.png`] });
    // Only that the fill did not wait out its 15 s for a host.
    expect(Date.now() - began).toBeLessThan(12_000);
  });

  test('an editor the page draws anew after the paste is the one checked', async ({ page }) => {
    await editor(page, { files: true });
    await page.evaluate(() => {
      const ed = document.getElementById('ed')!;
      ed.addEventListener('paste', () => setTimeout(() => {
        const next = document.createElement('div');
        next.id = 'ed';
        next.contentEditable = 'true';
        next.innerHTML = '<p>One</p><p>Two</p>';
        ed.replaceWith(next);
      }, 1500));
    });
    expect(await fill(page, { editor: target, parts: [{ html }] })).toMatchObject({ placed: 0, missing: [`${SITE}a.png`, `${SITE}b.png`] });
  });

  test('text alone waits for no picture', async ({ page }) => {
    const began = Date.now();
    expect(await given(page, [], '<p>One</p>')).toMatchObject({ result: 'filled', placed: 0, missing: [] });
    expect(Date.now() - began).toBeLessThan(4500);
  });

  test('the caret and an autosave changing the body do not hold the check open', async ({ page }) => {
    await editor(page, { files: true });
    await page.evaluate((hosted) => {
      const ed = document.getElementById('ed')!;
      ed.addEventListener('paste', () => {
        setTimeout(() => ed.querySelectorAll('img').forEach((img, i) => img.setAttribute('src', hosted[i])), 0);
        setInterval(() => ed.setAttribute('data-saved', String(performance.now())), 200);
        setInterval(() => ed.firstElementChild!.classList.toggle('caret'), 200);
      });
    }, HOSTED);
    const began = Date.now();
    expect(await fill(page, { editor: target, parts: [{ html }] })).toMatchObject({ placed: 2, missing: [] });
    expect(Date.now() - began).toBeLessThan(7500);
  });
});

for (const [what, page_] of [
  ['a sign-in form', '<form><input name="user"><input type="password" name="pass"></form>'],
  ['a challenge', '<iframe src="https://challenges.cloudflare.com/turnstile/v0/x" title="challenge"></iframe>'],
]) {
  test(`${what} answers no-editor at once, not after the editor's wait`, async ({ page }) => {
    await page.setContent(`<meta charset="utf-8">${page_}`);
    await page.evaluate((script) => {
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
      (window as unknown as { fill: unknown }).fill = new AsyncFunction('job', script);
    }, SCRIPT);
    const started = Date.now();
    const answer = await fill(page, { editor: target, parts: article, timeout_ms: 20000 });
    expect(answer.result).toBe('no-editor');
    expect(Date.now() - started).toBeLessThan(1500);
  });
}

// The host steps the app runs around the fill: find a control for its native
// click, give a file field the cover, and keep the person's input off a page
// that is out of sight.
// LinkedIn's selectors, and a published article whose comment field matches them.
test.describe('an editor known by its addresses', () => {
  const LINKEDIN = { body: '.ProseMirror[contenteditable="true"]', title: 'textarea', at: ['https://www.linkedin.com/article/'] };
  const job = (step: object) => ({ ...step, at: LINKEDIN.at });
  const text = job({ editor: LINKEDIN, title: 'My title', parts: [{ html: '<p>My article</p>' }], timeout_ms: 300 });
  const open = async (page: Page, url: string) => {
    await page.route('https://www.linkedin.com/**', (route) => route.fulfill({
      contentType: 'text/html',
      body: '<meta charset="utf-8"><textarea></textarea><button>Add a cover</button><input type="file">'
        + '<div class="ProseMirror" contenteditable="true" style="min-height:40px"></div>',
    }));
    await page.goto(url);
    await page.evaluate((script) => {
      const w = window as unknown as { fill: unknown; touched: string[] };
      w.fill = new (Object.getPrototypeOf(async function () {}).constructor)('job', script);
      w.touched = [];
      for (const type of ['click', 'input', 'change', 'paste', 'focusin']) document.addEventListener(type, (e) => w.touched.push(type), true);
      document.querySelector('.ProseMirror')!.addEventListener('paste', (e) => {
        e.preventDefault();
        const paragraph = document.createElement('p');
        paragraph.textContent = (e as ClipboardEvent).clipboardData!.getData('text/plain');
        (e.currentTarget as Element).replaceChildren(paragraph);
      });
    }, SCRIPT);
  };
  const wrote = (page: Page) => page.evaluate(() => ({
    title: document.querySelector('textarea')!.value,
    body: document.querySelector('.ProseMirror')!.textContent,
    touched: (window as unknown as { touched: string[] }).touched.length,
  }));

  test('a published article\'s comment field is not one: no text, no title, no cover, no click', async ({ page }) => {
    await open(page, 'https://www.linkedin.com/pulse/my-article/');
    expect(await fill(page, text)).toMatchObject({ result: 'no-editor', placed: 0 });
    const cover = ['text:Add a cover', 'input[type=file]'];
    expect(await fill(page, job({ step: 'first', targets: cover, ms: 0 }))).toEqual({ first: -1 });
    for (const step of ['click', 'locate']) {
      for (const target of [cover[0], LINKEDIN.body]) expect(await fill(page, job({ step, target, ms: 0 }))).toEqual({});
    }
    expect(await fill(page, job({ step: 'file', target: cover[1], ms: 0, picture: picture('c.png').picture }))).toEqual({});
    expect(await wrote(page)).toEqual({ title: '', body: '', touched: 0 });
  });

  test('the editor is filled at the new article\'s address and at the draft\'s it moves to', async ({ page }) => {
    await open(page, 'https://www.linkedin.com/article/new/');
    for (const move of [null, '/article/edit/7/']) {
      if (move) await page.evaluate((to) => {
        history.pushState({}, '', to);
        document.querySelector('textarea')!.value = document.querySelector('.ProseMirror')!.innerHTML = '';
      }, move);
      expect(await fill(page, text)).toMatchObject({ result: 'filled', missing: [] });
      expect(await wrote(page)).toMatchObject({ title: 'My title', body: 'My article' });
    }
  });

  // How a fresh Tiptap editor draws itself empty. Read as a draft, it would refuse every fill.
  test('an empty editor drawn with its placeholder paragraph is filled', async ({ page }) => {
    await open(page, 'https://www.linkedin.com/article/new/');
    await page.evaluate(() => {
      document.querySelector('.ProseMirror')!.innerHTML = '<p class="is-empty is-editor-empty" data-placeholder="Write here.">'
        + '<br class="ProseMirror-trailingBreak"></p>';
    });
    expect(await fill(page, job({ step: 'first', targets: ['text:Done', 'text:Add a cover'], ms: 0, editor: LINKEDIN }))).toEqual({ first: 1, safe: true });
    expect(await fill(page, text)).toMatchObject({ result: 'filled', missing: [] });
    expect(await wrote(page)).toMatchObject({ title: 'My title', body: 'My article' });
  });
});

test.describe('host steps', () => {
  type Step = Record<string, unknown>;
  const step = (page: Page, job: Step) => fill(page, job) as unknown as Promise<Record<string, unknown>>;
  const controls = async (page: Page) => {
    await page.setContent('<meta charset="utf-8"><div style="height:1500px"></div>'
      + '<button id="up">Upload from computer</button> <a id="next" aria-label="Next" href="#">→</a>'
      + '<input id="file" type="file"> <div id="ed" contenteditable="true"></div>');
    await page.evaluate((script) => {
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
      const w = window as unknown as { fill: unknown; heard: string[] };
      w.fill = new AsyncFunction('job', script);
      w.heard = [];
      for (const type of ['click', 'keydown', 'change']) document.addEventListener(type, (e) => w.heard.push(`${type}:${(e.target as Element).id}`));
    }, SCRIPT);
  };
  const heard = (page: Page) => page.evaluate(() => (window as unknown as { heard: string[] }).heard.splice(0));

  test('a control is found by its words or its label, scrolled into view, at its centre', async ({ page }) => {
    await controls(page);
    const at = await step(page, { step: 'locate', target: 'text:Upload from computer', ms: 0 });
    const box = (await page.locator('#up').boundingBox())!;
    expect(Math.abs((at.x as number) - (box.x + box.width / 2))).toBeLessThan(1);
    expect(Math.abs((at.y as number) - (box.y + box.height / 2))).toBeLessThan(1);
    expect(await step(page, { step: 'locate', target: 'text:Next', ms: 0 })).toHaveProperty('x');
    expect(await step(page, { step: 'locate', target: 'text:Upload', ms: 300 })).toEqual({});
  });

  // LinkedIn's article editor, put together from what others measured on it: it
  // has a Next of its own, and the cover dialog's Next waits for the preview.
  for (const backdrop of [true, false]) {
    test(`a cover's Next is the dialog's, not the editor's, ${backdrop ? 'under a backdrop' : 'in a marked dialog without one'}`, async ({ page }) => {
      await controls(page);
      await page.evaluate((backdrop) => {
        document.body.innerHTML = '<header style="height:40px"><button id="editor-next" aria-label="Next">Next</button></header>'
          + '<div role="dialog" hidden><button>Upload from computer</button></div>'
          + '<button id="up">Upload from computer</button><div id="ed" contenteditable="true"></div>';
        const q = (sel: string) => document.querySelector<HTMLElement>(sel)!;
        q('#up').onclick = () => {
          q('#ed').insertAdjacentHTML('afterend', `<div id="over" style="position:fixed;inset:${backdrop ? '0' : '60px 0 0'}"><div ${backdrop ? '' : 'role="dialog"'}>`
            + '<input id="file" type="file"><button id="dialog-next" disabled><span>Next</span></button></div></div>');
          q('#file').onchange = () => setTimeout(() => q('#dialog-next').removeAttribute('disabled'), 600);
          q('#dialog-next').onclick = () => {
            q('#over').remove();
            q('#up').outerHTML = '<button aria-label="Remove the cover">x</button>';
          };
        };
      }, backdrop);
      const click = async (target: string) => {
        const at = await step(page, { step: 'locate', target, ms: 2000 });
        await page.mouse.click(at.x as number, at.y as number);
      };
      await click('text:Upload from computer');
      await step(page, { step: 'file', target: '#file', ms: 500, picture: picture('c.png').picture });
      await click('text:Next');
      expect((await heard(page)).filter((e) => e.startsWith('click'))).not.toContain('click:editor-next');
      expect(await step(page, { step: 'wait', target: '[aria-label="Remove the cover"]', ms: 500 })).toEqual({ found: true });
    });
  }

  test('of two controls, the one the page shows is told', async ({ page }) => {
    await controls(page);
    const which = (targets: string[]) => step(page, { step: 'first', targets, ms: 300 });
    expect(await which(['#cover', 'text:Upload from computer'])).toEqual({ first: 1 });
    expect(await which(['#file', 'text:Upload from computer'])).toEqual({ first: 0 });
    expect(await which(['#cover', '#none'])).toEqual({ first: -1 });
  });

  test('a file field takes the cover as if chosen', async ({ page }) => {
    await controls(page);
    const answer = await step(page, { step: 'file', target: '#file', ms: 0, picture: { url: 'https://site.example/c.png', name: 'c.png', type: 'image/png', base64: PNG } });
    expect(answer).toEqual({ placed: true });
    expect(await page.evaluate(() => (document.getElementById('file') as HTMLInputElement).files![0].name)).toBe('c.png');
    expect(await heard(page)).toContain('change:file');
  });

  test('a dialog the cover left open is seen over the editor', async ({ page }) => {
    await controls(page);
    const state = () => step(page, { step: 'state', target: '#ed' });
    const clear = await state();
    expect(clear.covered).toBe(false);
    await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<div id="over" style="position:fixed;inset:0"></div>'));
    expect(await state()).toEqual({ page: clear.page, covered: true });
    await page.evaluate(() => { document.getElementById('over')!.outerHTML = '<div aria-modal="true" style="position:fixed;top:0;width:9px;height:9px"></div>'; });
    expect((await state()).covered).toBe(true);
  });

  test('the hand-over says whether a dialog is open and whether a press reaches the editor', async ({ page }) => {
    await controls(page);
    await page.evaluate(() => { const ed = document.getElementById('ed')!; ed.textContent = 'Text.'; ed.scrollIntoView(); });
    const handed = () => step(page, { step: 'guard', on: false });
    expect(await handed()).toEqual({ on: false, dialog: false, editable: true });
    await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<div id="over" style="position:fixed;inset:0"></div>'));
    expect(await handed()).toEqual({ on: false, dialog: false, editable: false });
    await page.evaluate(() => { document.getElementById('over')!.setAttribute('aria-modal', 'true'); });
    expect(await handed()).toEqual({ on: false, dialog: true, editable: false });
    await page.evaluate(() => { document.getElementById('over')!.remove(); document.getElementById('ed')!.setAttribute('contenteditable', 'false'); });
    expect(await handed()).toEqual({ on: false, dialog: false, editable: false });
  });

  test('a file field the page opens itself asks for no file while guarded, and does after', async ({ page }) => {
    await controls(page);
    let asked = 0;
    page.on('filechooser', () => { asked += 1; });
    await page.evaluate(() => document.getElementById('up')!.addEventListener('click', () => document.getElementById('file')!.click()));
    const open = async () => {
      const at = await step(page, { step: 'locate', target: '#up', ms: 0 });
      await page.mouse.click(at.x as number, at.y as number);
      await page.waitForTimeout(200);
    };
    await step(page, { step: 'guard', on: true });
    await open();
    expect(asked).toBe(0);
    await step(page, { step: 'guard', on: false });
    await open();
    expect(asked).toBe(1);
  });

  test('while guarded, the person\'s clicks and keys never reach the page; the located click and the fill\'s own do', async ({ page }) => {
    await controls(page);
    await step(page, { step: 'guard', on: true });
    await page.locator('#ed').click({ force: true });
    await page.keyboard.type('x');
    await page.locator('#next').click({ force: true });
    expect(await heard(page)).toEqual([]);
    expect(await page.locator('#ed').textContent()).toBe('');
    const at = await step(page, { step: 'locate', target: 'text:Upload from computer', ms: 0 });
    await page.mouse.click(at.x as number, at.y as number);
    await step(page, { step: 'click', target: '#next', ms: 0 });
    expect(await heard(page)).toEqual(['click:up', 'click:next']);
    await step(page, { step: 'guard', on: false });
    await page.locator('#ed').click();
    expect(await heard(page)).toEqual(['click:ed']);
  });

  test('a guarded page says it is still being filled for as long as the guard holds, and a Tab and Return get nowhere', async ({ page }) => {
    await controls(page);
    await step(page, { step: 'guard', on: true, sign: 'Still filling in your article\u2026' });
    const sign = page.getByRole('status');
    await expect(sign).toHaveText('Still filling in your article\u2026');
    await page.keyboard.press('Tab');
    await page.keyboard.press('Enter');
    await page.locator('#next').click({ force: true });
    expect(await heard(page)).toEqual([]);
    await step(page, { step: 'guard', on: false });
    await expect(page.getByRole('status')).toHaveCount(0);
  });

  test('a sign-in is seen within the probe, and a page without one answers when it ends', async ({ page }) => {
    await controls(page);
    expect(await step(page, { step: 'sign-in', ms: 300 })).toEqual({ signIn: false });
    await page.evaluate(() => document.body.insertAdjacentHTML('beforeend', '<input type="password">'));
    expect(await step(page, { step: 'sign-in', ms: 300 })).toEqual({ signIn: true });
  });

  // LinkedIn's article editor: a pasted picture stays a preview it never uploads.
  // Its toolbar's picture button, which has no label, opens a dialog with a file
  // field, and the dialog's Next puts the uploaded picture at the caret.
  const PICTURE = { open: '#picture-button', field: '#picture-file', confirm: 'text:Next', done: 'figure img[data-media-urn]' };
  const pictureDialog = (page: Page) => page.evaluate(() => {
    const button = document.createElement('button');
    button.id = 'picture-button';
    button.style.cssText = 'width:24px;height:24px';
    button.addEventListener('mousedown', (e) => e.preventDefault());
    document.getElementById('ed')!.before(button);
    let urn = 0;
    button.onclick = () => {
      const range = getSelection()!.getRangeAt(0).cloneRange();
      const dialog = document.createElement('div');
      dialog.setAttribute('role', 'dialog');
      dialog.innerHTML = '<input id="picture-file" type="file"><button disabled>Next</button>';
      document.body.append(dialog);
      const [field, next] = [dialog.querySelector('input')!, dialog.querySelector('button')!];
      field.onchange = () => setTimeout(() => next.removeAttribute('disabled'), 300);
      next.onclick = () => {
        dialog.remove();
        const figure = document.createElement('figure');
        const img = document.createElement('img');
        img.alt = field.files![0].name;
        img.dataset.mediaUrn = `urn:li:digitalmediaAsset:${++urn}`;
        img.src = 'data:image/png;base64,';
        figure.append(img);
        range.insertNode(figure);
      };
    };
  });

  test('pictures an editor only previews when pasted go in through its picture control, each where it was', async ({ page }) => {
    await editor(page, { files: 'preview' });
    await pictureDialog(page);
    const pictures = [picture('a.png'), picture('b.png')];
    const parts = [article[0], pictures[0], article[1], pictures[1]];
    const answer = await fill(page, { editor: { ...target, picture: PICTURE }, parts, picture_ms: 2000 }) as Answer & { left: { picture: number; mark: string }[] };
    expect(answer).toMatchObject({ result: 'filled', placed: 0, missing: [] });
    expect(answer.left.map((l) => l.picture)).toEqual([1, 2]);
    // What the host does for each, in `pictures::drop_left`.
    const click = async (target: string) => {
      const at = await step(page, { step: 'locate', target, ms: 2000 });
      await page.mouse.click(at.x as number, at.y as number);
    };
    for (const [i, left] of answer.left.entries()) {
      await step(page, { step: 'spot', target: '#ed', mark: left.mark, caret: true });
      const { count } = await step(page, { step: 'count', target: PICTURE.done });
      expect(count).toBe(i);
      await click(PICTURE.open);
      expect(await step(page, { step: 'file', target: PICTURE.field, ms: 500, picture: pictures[i].picture })).toEqual({ placed: true });
      await click(PICTURE.confirm);
      expect(await step(page, { step: 'wait', target: PICTURE.done, than: count, ms: 2000 })).toEqual({ found: true });
    }
    await step(page, { step: 'unmark', target: '#ed', marks: answer.left.map((l) => l.mark) });
    const html = await body(page);
    expect(html).not.toContain(MARK);
    expect(html.split('Section').length - 1).toBe(1);
    expect(html.match(/<img[^>]*>/g)!.every((img) => img.includes('data-media-urn'))).toBe(true);
    expect(html.indexOf('two')).toBeLessThan(html.indexOf('alt="a.png"'));
    expect(html.indexOf('alt="a.png"')).toBeLessThan(html.indexOf('Sub'));
    expect(html.indexOf('Sub')).toBeLessThan(html.indexOf('alt="b.png"'));
  });

  test('a file field the page left behind from an earlier dialog is not the one a picture goes into', async ({ page }) => {
    await editor(page, { files: 'preview' });
    await pictureDialog(page);
    await page.evaluate(() => document.body.insertAdjacentHTML('afterbegin', '<input id="picture-file" type="file" style="display:none">'));
    await page.locator('#ed').click();
    await page.locator('#picture-button').click();
    expect(await step(page, { step: 'file', target: PICTURE.field, ms: 500, picture: picture('a.png').picture })).toEqual({ placed: true });
    expect(await page.evaluate(() => (document.querySelector('[role=dialog] input') as HTMLInputElement).files!.length)).toBe(1);
    const seen = await step(page, { step: 'probe', target: PICTURE.done, done: PICTURE.done, field: PICTURE.field, confirm: PICTURE.confirm });
    expect(seen).toMatchObject({ figures: 0, dialog: 1, inputs: 2, files: 1, field: 2, confirms: 1, own: 1 });
  });

  test('a picture control waits for one more placed picture than before, not for the first', async ({ page }) => {
    await controls(page);
    await page.evaluate(() => document.getElementById('ed')!.insertAdjacentHTML('beforeend', '<figure><img data-media-urn="u1"></figure>'));
    expect(await step(page, { step: 'wait', target: 'figure img[data-media-urn]', than: 1, ms: 300 })).toEqual({ found: false });
    expect(await step(page, { step: 'wait', target: 'figure img[data-media-urn]', than: 0, ms: 0 })).toEqual({ found: true });
  });

  // What a real editor does after a paste must not turn a fresh draft into a refusal: the marks stay
  // in the text exactly once each and the pictures go through the control.
  const QUIRKS: Quirk[] = ['title-redraw', 'widget', 'drop-char', 'add-char', 'join', 'split'];
  const ENTRIES = [article[0], picture('a.png'), { html: '<p>A second paragraph of the essay.</p><p>And a third one after it.</p>' }, picture('b.png')];
  for (const quirk of QUIRKS) {
    test(`a fresh draft is filled, and its pictures go in, when the editor does "${quirk}" to the pasted text`, async ({ page }) => {
      await editor(page, { files: 'preview', quirk });
      await pictureDialog(page);
      const answer = await fill(page, { editor: { ...target, picture: PICTURE }, title: 'My title', fresh: true, parts: ENTRIES, picture_ms: 2000 }) as Answer & { left: { picture: number; mark: string }[] };
      expect(answer).toMatchObject({ result: 'filled', missing: [] });
      expect(answer.left.map((l) => l.picture)).toEqual([1, 2]);
      const text = await page.locator('#ed').textContent();
      for (const l of answer.left) expect(text!.split(l.mark).length - 1).toBe(1);
      expect(await page.locator('#title').inputValue()).toBe('My title');
    });
  }

  test('a draft that may hold a person\'s words is still refused when the editor changed the pasted text, and no mark stays', async ({ page }) => {
    await editor(page, { files: 'preview', quirk: 'widget' });
    await pictureDialog(page);
    const answer = await fill(page, { editor: { ...target, picture: PICTURE }, title: 'My title', parts: ENTRIES, picture_ms: 2000 }) as Answer & { diff: { half: string; node: string } };
    expect(answer).toMatchObject({ result: 'refused', why: 'differs', diff: { half: 'text', node: 'p' }, missing: ['https://site.example/a.png', 'https://site.example/b.png'] });
    expect(await page.locator('#ed').textContent()).not.toContain(MARK);
  });
});
