/**
 * source-target.ts — maps a preview DOM element to the source it was built from.
 *
 * Annotations, checked per node:
 *   data-source-fm="field"   frontmatter field
 *   data-source-range="N-M"  shortcode line range
 *   data-source-line="N"     body markdown line where the block starts
 *   data-source-end="M"      beside it, the block's last line when it spans several
 *   data-source-file="path"  site-relative file that owns the element
 *   data-source-host="N"     on a block written in another file and embedded
 *                            here: the page's line of that embed
 *   data-source-none         template chrome, stops the walk; reported as
 *                            `{ kind: 'none' }` when nothing nearer was found
 *
 * resolveSourceTarget picks one target for click, double-click and drag.
 * resolveSourceTargets lists every target from the element outward, nearest
 * first, for the right-click menu, each naming the element that carries it
 * (`section.moss-hero`, `p`) so the menu can label the row. Both attach `path`
 * from the nearest data-source-file ancestor. They differ on purpose: the
 * single pick prefers a frontmatter field over a nearer line, and the list
 * stops at chrome.
 *
 * An element belongs to the file of its nearest data-source-file ancestor,
 * else to the previewed page; `fileOf`, `linesOf` and `queryIn` are the one
 * place that rule is read.
 */

type Placed = { path?: string; element?: string; hostLine?: number };

export type SourceTarget =
  | ({ kind: 'frontmatter'; field: string } & Placed)
  | ({ kind: 'body-range'; startLine: number; endLine: number } & Placed)
  | ({ kind: 'body-line'; line: number; endLine?: number } & Placed)
  | ({ kind: 'page'; path: string } & Placed)
  | { kind: 'none' };

/** A target that names a place in a file. */
type Located = Exclude<SourceTarget, { kind: 'none' }>;

export const ANNOTATED = '[data-source-fm],[data-source-range],[data-source-line],[data-source-file],[data-source-none]';

const LINED = '[data-source-line],[data-source-range]';

/** The site-relative file an element was written in; null for the previewed page's own. */
export function fileOf(el: Element): string | null {
  return el.closest('[data-source-file]')?.getAttribute('data-source-file') ?? null;
}

function pathOf(el: Element): { path?: string } {
  const path = fileOf(el);
  return path === null ? {} : { path };
}

/** The line an annotated element was rendered from (a range reports its first), or 0. */
export function getSourceLine(el: Element): number {
  const line = el.getAttribute('data-source-line') ?? el.getAttribute('data-source-range')?.split('-')[0];
  return parseInt(line ?? '', 10) || 0;
}

/** The page's line of the embed an element came in through, or 0 for the page's own. */
function hostLine(el: Element): number {
  return parseInt(el.closest('[data-source-host]')?.getAttribute('data-source-host') ?? '', 10) || 0;
}

/**
 * Every annotated block in `file`'s lines, in document order, with its line
 * there. `null` is the previewed page: its own blocks, and each block embedded
 * from another file at the line of its embed.
 */
export function linesOf(root: ParentNode, file: string | null): { el: Element; line: number }[] {
  const out: { el: Element; line: number }[] = [];
  for (const el of root.querySelectorAll(LINED)) {
    const line = fileOf(el) === file ? getSourceLine(el) : file === null ? hostLine(el) : 0;
    if (line > 0) out.push({ el, line });
  }
  return out;
}

/** The first element matching `selector` that was written in `file` (null: the page). */
export function queryIn(root: ParentNode, selector: string, file: string | null): Element | null {
  for (const el of root.querySelectorAll(selector)) if (fileOf(el) === file) return el;
  return null;
}

function bodyRange(node: Element): Located | null {
  const parts = node.getAttribute('data-source-range')!.split('-');
  const start = Number(parts[0]);
  const end = Number(parts[1]);
  if (isNaN(start) || isNaN(end)) return null;
  return { kind: 'body-range', startLine: start, endLine: end, ...pathOf(node) };
}

function bodyLine(node: Element): Located | null {
  const n = parseInt(node.getAttribute('data-source-line')!, 10);
  if (!(n > 0)) return null;
  const end = parseInt(node.getAttribute('data-source-end') ?? '', 10);
  return { kind: 'body-line', line: n, ...(end > n && { endLine: end }), ...pathOf(node) };
}

/** `tag` or `tag.moss-class`, the element's own moss component if it has one. */
function describe(node: Element): string {
  const tag = node.tagName.toLowerCase();
  const own = Array.from(node.classList).find((c) => c.startsWith('moss-'));
  return own ? `${tag}.${own}` : tag;
}

export function sameTarget(a: Located, b: Located): boolean {
  const keys = Object.keys(b) as (keyof Located)[];
  return Object.keys(a).length === keys.length && keys.every((k) => a[k] === b[k]);
}

/** The one target a single annotated node carries, in priority order. */
export function targetOnNode(node: Element): Located | null {
  const fm = node.getAttribute('data-source-fm');
  if (fm !== null) return { kind: 'frontmatter', field: fm, ...pathOf(node) };
  if (node.hasAttribute('data-source-range')) return bodyRange(node);
  if (node.hasAttribute('data-source-line')) return bodyLine(node);
  const file = node.getAttribute('data-source-file');
  return file !== null ? { kind: 'page', path: file } : null;
}

/**
 * The one target a click, double click or selection names. A block embedded
 * from another file also carries `hostLine`, the page's line of its embed.
 */
export function resolveSourceTarget(el: Element | null): SourceTarget | null {
  if (!el) return null;
  const target = pick(el);
  if (!target || target.kind === 'none') return target;
  const host = hostLine(el);
  return host ? { ...target, hostLine: host } : target;
}

function pick(el: Element): SourceTarget | null {
  // Nothing outside the nearest owning file speaks for it: a card in a listing is its page's, not the listing field's.
  const owner = el.closest('[data-source-file]');
  const within = (found: Element | null) => (found && (!owner || owner.contains(found)) ? found : null);

  const fm = within(el.closest('[data-source-fm]'));
  if (fm) return { kind: 'frontmatter', field: fm.getAttribute('data-source-fm')!, ...pathOf(fm) };

  // Nearest wins: a line inside a grid column or a hero is that line, not its container.
  const body = within(el.closest(LINED));
  if (body) return body.hasAttribute('data-source-range') ? bodyRange(body) : bodyLine(body);

  if (el.closest('[data-source-none]')) return { kind: 'none' };

  return owner ? { kind: 'page', path: owner.getAttribute('data-source-file')! } : null;
}

export function resolveSourceTargets(el: Element | null): SourceTarget[] {
  const targets: SourceTarget[] = [];
  let prev: Located | null = null;
  let node = el?.closest(ANNOTATED) ?? null;
  while (node) {
    if (node.hasAttribute('data-source-none')) return targets.length ? targets : [{ kind: 'none' }];
    const t = targetOnNode(node);
    if (t && !(prev && sameTarget(prev, t))) targets.push({ ...t, element: describe(node) });
    prev = t;
    node = node.parentElement?.closest(ANNOTATED) ?? null;
  }
  return targets;
}

/**
 * The stylesheets a document applies, including the ones a `<style>@import url(..) layer(..)</style>`
 * pulls in: moss layers the theme that way, so the theme sheet is no entry of `document.styleSheets`
 * but the `styleSheet` of an import rule inside one.
 */

/** A sheet and the absolute address it was loaded from (null for an inline sheet). */
export interface LoadedSheet {
  href: string | null;
  sheet: CSSStyleSheet;
}

/** The sheet an import rule loaded, or null while it is still loading (or when another origin's rules are unreadable). */
const importedSheet = (rule: CSSRule): CSSStyleSheet | null => (rule as CSSImportRule).styleSheet ?? null;

/** Every sheet of `doc` in document order, each import directly after the sheet that imports it. */
export function documentSheets(doc: Document): LoadedSheet[] {
  const out: LoadedSheet[] = [];
  const visit = (sheet: CSSStyleSheet, href: string | null, base: string) => {
    out.push({ href: href ?? null, sheet });
    let rules: CSSRuleList;
    try { rules = sheet.cssRules; } catch { return; }
    for (const rule of Array.from(rules)) {
      const imported = importedSheet(rule);
      if (!imported) continue;
      let abs: string | null = imported.href;
      try { abs ??= new URL((rule as CSSImportRule).href, base).href; } catch { /* unresolvable */ }
      visit(imported, abs, abs ?? base);
    }
  };
  for (const sheet of Array.from(doc.styleSheets)) visit(sheet, sheet.href, sheet.href ?? doc.baseURI);
  return out;
}

/** The address a `<style>` imports, as written in its text; null for a style with no import. */
export function styleImport(style: Element): string | null {
  return /@import\s+(?:url\(\s*)?["']?([^"')\s;]+)/.exec(style.textContent ?? "")?.[1] ?? null;
}

/** Whether every sheet `style` imports has loaded. */
export function importsLoaded(style: HTMLStyleElement): boolean {
  if (!style.sheet) return false;
  return Array.from(style.sheet.cssRules).every((r) => !("href" in r) || importedSheet(r));
}

const THEME_SHEET_PATH = /^\/_moss\/theme\/style(\.[\w-]+)?\.css$/;
const MAX_THEME_SELECTORS = 3;

function themeSheet(): CSSStyleSheet | null {
  return documentSheets(document).find((s) => !!s.href && THEME_SHEET_PATH.test(new URL(s.href).pathname))?.sheet ?? null;
}

export type StyleProperty = 'colour' | 'background' | 'font';

/** A theme rule that styles an element: what its colour, background or font declaration is drawn with. */
export interface ThemeRule {
  selector: string;
  /** The first of colour, background and font the rule declares; null when it declares none. */
  property: StyleProperty | null;
  /** The custom property that declaration reads, `--moss-color-text`. */
  token: string | null;
}

const DECLARATIONS: [string, StyleProperty][] = [
  ['color', 'colour'], ['background-color', 'background'], ['background', 'background'], ['font-family', 'font'], ['font', 'font'],
];

function declaration(style: CSSStyleDeclaration): Pick<ThemeRule, 'property' | 'token'> {
  for (const [name, property] of DECLARATIONS) {
    const value = style.getPropertyValue(name);
    if (value) return { property, token: /var\(\s*(--[\w-]+)/.exec(value)?.[1] ?? null };
  }
  return { property: null, token: null };
}

/**
 * Style rules in sheet order, one per selector of a list, descending into
 * @layer / @media / @supports. A style rule is checked first: under CSS
 * nesting it has `cssRules` too, and its nested selectors are relative to it.
 */
function collectRules(rules: CSSRuleList, out: ThemeRule[]): ThemeRule[] {
  for (const rule of Array.from(rules)) {
    if ("selectorText" in rule) {
      const { selectorText, style } = rule as CSSStyleRule;
      const found = declaration(style);
      for (const selector of splitSelectorList(selectorText)) out.push({ selector, ...found });
    } else if ("cssRules" in rule) collectRules((rule as CSSGroupingRule).cssRules, out);
  }
  return out;
}

/** `h1, :is(h2, h3)` → `['h1', ':is(h2, h3)']`: split at commas outside parentheses. */
function splitSelectorList(list: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < list.length; i++) {
    if (list[i] === '(') depth++;
    else if (list[i] === ')') depth--;
    else if (list[i] === ',' && depth === 0) {
      out.push(list.slice(start, i).trim());
      start = i + 1;
    }
  }
  out.push(list.slice(start).trim());
  return out;
}

function matchesSafely(el: Element, selector: string): boolean {
  try {
    return el.matches(selector);
  } catch {
    return false;
  }
}

/**
 * The theme rules that style what was clicked: walking up from `el` (stopping
 * before body), the first element that any rule matches wins, and its matching
 * rules are returned in sheet order, at most three, one per selector (a later
 * rule only fills in what an earlier one with the same selector declares none
 * of). The nearest element is the one that was clicked, so an outer rule that
 * only matches an ancestor is left out.
 */
export function themeRules(el: Element | null, sheet = themeSheet()): ThemeRule[] {
  if (!el || !sheet) return [];
  let rules: ThemeRule[];
  try {
    rules = collectRules(sheet.cssRules, []);
  } catch {
    return [];
  }
  for (let node: Element | null = el; node && node.tagName !== "BODY"; node = node.parentElement) {
    const matched = new Map<string, ThemeRule>();
    for (const rule of rules) {
      if (matchesSafely(node, rule.selector) && !matched.get(rule.selector)?.property) matched.set(rule.selector, rule);
    }
    if (matched.size > 0) return Array.from(matched.values()).slice(0, MAX_THEME_SELECTORS);
  }
  return [];
}

/** Where an element's style comes from: the token its colour or font reads, else the rule. */
export interface StyleOrigin { selector: string; token?: string }

export function styleOrigin(el: Element | null, sheet?: CSSStyleSheet | null): StyleOrigin | null {
  const rules = themeRules(el, sheet);
  const drawn = rules.find((r) => r.token);
  if (drawn) return { selector: drawn.selector, token: drawn.token! };
  return rules[0] ? { selector: rules[0].selector } : null;
}

/** Selected words and where they sit in their block's text, both in UTF-16 units as CodeMirror counts. */
export interface PlacedWords {
  block: string; offset: number; text: string;
  /** The editor may look for the block elsewhere when its line is out of date. */
  findable: boolean;
}

const letters = (el: Element) => (el.textContent ?? "").replace(/[^\p{L}\p{N}]+/gu, "");

/** The editor finds a moved block by its words among the paragraphs that start a line, so only one of those, alone on the page with its words, is found for certain. */
export function isFindable(block: Element): boolean {
  if (!block.matches("p") || block.closest("li, blockquote")) return false;
  const own = letters(block);
  return Array.from(block.ownerDocument.querySelectorAll("p")).every((p) => p === block || letters(p) !== own);
}

/** The words `range` holds within `owner`: which occurrence, since a block may hold the same words twice. */
export function placeWords(owner: Element, range: Range): PlacedWords | null {
  if (!owner.contains(range.commonAncestorContainer)) return null;
  const block = owner.textContent ?? "";
  const raw = range.toString();
  const text = raw.trim();
  const prefix = range.cloneRange();
  prefix.selectNodeContents(owner);
  prefix.setEnd(range.startContainer, range.startOffset);
  const offset = prefix.toString().length + raw.indexOf(text);
  return text && block.startsWith(text, offset) ? { block, offset, text, findable: isFindable(owner) } : null;
}

/**
 * Selection sync, preview to editor: when the user finishes selecting text in
 * the page, post its source target with the text, so the editor can select the
 * same words.
 *
 * The selection is read synchronously in `selectionchange` and only the post
 * is debounced: WKWebView collapses a cross-origin iframe's selection when
 * focus shifts (on mouse-up), so a read inside the timer would see nothing.
 *
 * A right-click and a double-click carry the words in their own message, and
 * WebKit may report the selection before or after it. Posted here as well, the
 * words would move the caret the gesture's own message placed.
 */

/** Longer selections are a copy, not a place to find in the source. */
const MAX_TEXT = 500;

export function installSelectionSync(win: Window, delayMs = 50): {
  /** Hand the selected words to a double-click on `el`, which posts them itself. */
  takeWords(el: Element): PlacedWords | null;
} {
  let pending: ReturnType<typeof setTimeout> | null = null;
  let gestureOwns = false;
  let held: Range | null = null;
  const cancel = () => {
    if (pending) clearTimeout(pending);
    pending = null;
  };
  const own = () => { gestureOwns = true; cancel(); };
  const release = () => { gestureOwns = false; held = null; };

  win.document.addEventListener("contextmenu", own);
  win.document.addEventListener("mousedown", release, { capture: true });
  win.document.addEventListener("keydown", release, { capture: true });
  win.document.addEventListener("selectionchange", () => {
    if (gestureOwns) return;
    const sel = win.getSelection();
    const text = sel && !sel.isCollapsed && sel.rangeCount ? sel.toString().trim() : "";
    if (!text || text.length > MAX_TEXT) return cancel();
    held = sel!.getRangeAt(0).cloneRange();
    // The start element is stable during a drag; its source is resolved once, when the timer fires.
    const start = held.startContainer;
    const startEl = start instanceof Element ? start : start.parentElement;
    cancel();
    pending = setTimeout(() => {
      pending = null;
      const target = resolveSourceTarget(startEl);
      if (!target || target.kind === "none") return;
      win.parent.postMessage({ type: "moss-source-target", target: { ...target, text }, interaction: "select" }, "*");
    }, delayMs);
  });

  return {
    takeWords(el) {
      own();
      const sel = win.getSelection();
      const range = sel && !sel.isCollapsed && sel.rangeCount ? sel.getRangeAt(0) : held;
      const owner = el.closest(ANNOTATED);
      return owner && range ? placeWords(owner, range) : null;
    },
  };
}
