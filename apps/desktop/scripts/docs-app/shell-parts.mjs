// The shipped main-shell markup and stylesheets, lifted out of the app's own files so that
// whatever shows the shell outside Tauri (a render gate, the docs window) shows what moss ships
// and cannot drift into a likeness of it.
import { JSDOM } from 'jsdom';
import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const DESKTOP = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const MOSS_UI = 'node_modules/@symbiosis-lab/moss-ui/src/ui';

export const indexHtml = readFileSync(resolve(DESKTOP, 'app/index.html'), 'utf8');

/** Keep the shipped markup byte-for-byte outside scripts, comments and, unless `launchScreen` is set, the launch UI.
 *  The source is the desktop template, never a site's HTML. */
export function docsMarkup(source, { launchScreen = false } = {}) {
  const dom = new JSDOM(source, { includeNodeLocations: true });
  const cuts = [];
  function visit(parent) {
    for (const node of parent.childNodes) {
      if (node.nodeType === dom.window.Node.COMMENT_NODE || node.localName === 'script' || (!launchScreen && node.id === 'moss-preview-overlay')) {
        cuts.push(dom.nodeLocation(node));
      } else {
        visit(node instanceof dom.window.HTMLTemplateElement ? node.content : node);
      }
    }
  }
  visit(dom.window.document);
  for (const { startOffset, endOffset } of cuts.sort((a, b) => b.startOffset - a.startOffset)) {
    source = source.slice(0, startOffset) + source.slice(endOffset);
  }
  return source;
}

/** One element whole, from its opening tag to the close tag that balances it: the titlebar nests
 *  several divs, so a bare indexOf of the close tag would cut it short. */
export function extractBalanced(html, openTagNeedle, tag = 'div') {
  const start = html.indexOf(openTagNeedle);
  if (start < 0) throw new Error(`extractBalanced: not found: ${openTagNeedle}`);
  const tagRe = new RegExp(`<${tag}\\b[^>]*>|</${tag}>`, 'g');
  tagRe.lastIndex = start;
  let depth = 0;
  let m;
  while ((m = tagRe.exec(html))) {
    depth += m[0].startsWith('</') ? -1 : 1;
    if (depth === 0) return html.slice(start, m.index + m[0].length);
  }
  throw new Error(`extractBalanced: unbalanced <${tag}> nesting`);
}

/** A flat `<button>` whose markup contains `needle`. */
export function buttonHtml(needle) {
  const start = indexHtml.lastIndexOf('<button', indexHtml.indexOf(needle));
  return indexHtml.slice(start, indexHtml.indexOf('</button>', start) + '</button>'.length);
}

export const titlebarHtml = extractBalanced(indexHtml, '<div class="moss-titlebar moss-glass-surface"');

/** The rail: the device toggle, the control panel and the publish button. */
export const railHtml = [
  buttonHtml('moss-device-toggle moss-glass-pill'),
  extractBalanced(indexHtml, '<div class="moss-control-panel moss-glass-surface"'),
  buttonHtml('class="moss-publish-button'),
].join('\n');

/** The divider and the two SVGs its overshoot bump draws in. */
export const dividerHtml = [
  extractBalanced(indexHtml, '<div class="moss-webview-divider"'),
  extractBalanced(indexHtml, '<svg class="moss-divider-bump-svg"', 'svg'),
  extractBalanced(indexHtml, '<svg class="moss-divider-consequence-svg"', 'svg'),
].join('\n');

/** Every file shellSheets() read, relative to the desktop app, for a freshness check. */
export const SHEET_SOURCES = [];
const read = (p, encoding) => {
  SHEET_SOURCES.push(p);
  return readFileSync(resolve(DESKTOP, p), encoding);
};

// The launcher's sheet names the site builder's assets by the alias the app's bundler gives them.
const BUILD_ASSETS = '../../crates/moss-build/src/assets/';
const inlineFonts = (css, from) =>
  css.replace(/url\(["']([^"')]+\.woff2)["']\)/g, (_m, rel) => {
    const bytes = read(rel.startsWith('@moss-build-assets/') ? rel.replace('@moss-build-assets/', BUILD_ASSETS) : join(dirname(from), rel));
    return `url("data:font/woff2;base64,${bytes.toString('base64')}")`;
  });

const readSheet = (p) =>
  inlineFonts(read(p, 'utf8'), p).replace(
    /@import\s+["']([^"']+)["'];/g,
    (_m, rel) => readSheet(join(dirname(p), rel)),
  );

/** An `@import` inside an inlined sheet resolves against nothing, so style.css's own imports
 *  (tokens and primitives, loaded first here, and partials the shell's chrome never reads) go. */
export const stripImports = (css) => css.replace(/@import\s+['"][^'"]*['"];/g, '');

export function shellSheets() {
  return [
    readSheet(`${MOSS_UI}/styles/shared/tokens.css`),
    readSheet(`${MOSS_UI}/styles/shared/primitives.css`),
    stripImports(read(`${MOSS_UI}/style.css`, 'utf8')),
  ];
}

/** Everything the shell's dialogs and the launcher's App Settings form read too: style.css with
 *  every partial it imports, then launcher.css, whose own imports are those same partials. */
export function allSheets() {
  return [readSheet(`${MOSS_UI}/style.css`), stripImports(inlineFonts(read('app/launcher/launcher.css', 'utf8'), 'app/launcher/launcher.css'))];
}
