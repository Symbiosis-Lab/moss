/**
 * The frame's half of reach: which elements on this page a theme token styles.
 *
 * The probe sets the token to another value of its kind through the rule of
 * the caret's line, so the token's other definitions (a dark-scheme block, an
 * `@media` rule) keep theirs, falling back to the root only when that rule is
 * not found. It reads computed styles before and after and restores the rule
 * in one task, so no paint sees the probe.
 *
 * An element counts where the token is set on it: a property that a rule
 * matching it (or its `::before`, `::after`, `::marker`) sets from the token
 * changed. Inherited colour and `em` boxes are not set there, so they do not
 * count. Transitions are off while it reads, or `transition: color` would
 * report the old colour; animations are left running, since the timeline does
 * not move within a task and switching them off would restart them.
 *
 * While a widget moves the token, `set` shows each value through the same
 * rule, and keeps it until it is put back.
 */

import { boxOf, type Box } from "./point";
import { documentSheets, importsLoaded, styleImport } from "./source-target";

export interface ReachRequest {
  /** The stylesheet's path in the theme folder, as `style.css`. */
  sheet: string;
  token: string;
  /** How many earlier style rules in the sheet declare the token. */
  ordinal: number;
  /** The rule's selector as written. */
  selector: string;
}

export interface ReachAnswer {
  /** Null for a keyword value: it has no other value of its kind, so the elements using it cannot be told apart. */
  count: number | null;
  rects: Box[];
  /** `root` when the line's rule was not found and the token was set on the root instead. */
  via: "rule" | "root";
  ms: number;
}

export type Pseudo = "" | "::before" | "::after" | "::marker";

/** `text` split at `sep` outside brackets and quotes. */
export function splitTop(text: string, sep: string): string[] {
  const out: string[] = [];
  let depth = 0, quote = "", start = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quote) { if (c === "\\") i++; else if (c === quote) quote = ""; }
    else if (c === '"' || c === "'") quote = c;
    else if (c === "(" || c === "[") depth++;
    else if (c === ")" || c === "]") depth--;
    else if (c === sep && depth === 0) { out.push(text.slice(start, i)); start = i + 1; }
  }
  out.push(text.slice(start));
  return out.map((s) => s.trim()).filter(Boolean);
}

/** A declaration block's text as `[name, value]` pairs. */
export const declarations = (cssText: string): [string, string][] =>
  splitTop(cssText, ";").flatMap((d) => {
    const at = d.indexOf(":");
    return at > 0 ? [[d.slice(0, at).trim(), d.slice(at + 1).trim()] as [string, string]] : [];
  });

const refsOf = (value: string): string[] => Array.from(value.matchAll(/var\(\s*(--[\w-]+)/g), (m) => m[1]);

/** `token` and every custom property whose value refers to one of them, however indirectly. */
export function reachedTokens(token: string, defs: [string, string][]): Set<string> {
  const reached = new Set([token]);
  for (let grew = true; grew;) {
    grew = false;
    for (const [name, value] of defs) {
      if (!reached.has(name) && refsOf(value).some((r) => reached.has(r))) { reached.add(name); grew = true; }
    }
  }
  return reached;
}

/** One part of a selector list without its trailing pseudo-element; null for a pseudo-element the probe cannot read. */
export function pseudoOf(part: string): { base: string; pseudo: Pseudo } | null {
  const m = /::?(before|after|marker)$/i.exec(part);
  if (m) return { base: part.slice(0, m.index) || "*", pseudo: `::${m[1].toLowerCase()}` as Pseudo };
  return part.includes("::") ? null : { base: part, pseudo: "" };
}

/** Another value of the same kind as `value`, so the declarations that use it stay valid; null for a lone keyword, which has none. */
export function probeValue(value: string, isColour: (v: string) => boolean): string | null {
  const v = value.trim();
  if (isColour(v)) return v.replace(/\s/g, "") === "rgb(1,2,3)" ? "rgb(4, 5, 6)" : "rgb(1, 2, 3)";
  // A bare zero is a length; where a number is wanted, a length is invalid and the initial value differs from zero.
  if (/^[-+]?0*\.?0+$/.test(v)) return "1px";
  if (/^-?[a-z_][\w-]*$/i.test(v)) return null;
  const n = /^(-?(?:\d+\.?\d*|\.\d+))([a-z%]*)$/i.exec(v);
  if (n) {
    const x = Number(n[1]);
    return `${Number.isInteger(x) && !n[2] ? x + 1 : +(x * 1.5 + 1).toFixed(3)}${n[2]}`;
  }
  // A value of several parts: a font list stays one, and anything else changes.
  return `"moss-probe", ${v}`;
}

/** Selectors compared as written and as the browser serialises them. */
const sameSelector = (a: string, b: string) => {
  const norm = (s: string) => s.replace(/["']/g, "").replace(/\s*([,>+~])\s*/g, "$1").replace(/\s+/g, " ").trim();
  return norm(a) === norm(b);
};

interface StyleRuleLike { selectorText: string; style: CSSStyleDeclaration; cssRules?: CSSRuleList }

/** Every style rule under `rules` in source order, with its selector made absolute where it is nested. */
export function walkRules(rules: ArrayLike<CSSRule>, visit: (rule: StyleRuleLike, selector: string) => void, parent: string | null = null): void {
  for (const rule of Array.from(rules)) {
    if ("selectorText" in rule && "style" in rule) {
      const style = rule as StyleRuleLike;
      const own = style.selectorText;
      const sel = parent === null ? own : own.includes("&") ? own.replace(/&/g, `:is(${parent})`) : `:is(${parent}) ${own}`;
      visit(style, sel);
      if (style.cssRules) walkRules(style.cssRules, visit, sel);
    } else if ("styleSheet" in rule) {
      const sheet = (rule as CSSImportRule).styleSheet;
      try { if (sheet) walkRules(sheet.cssRules, visit); } catch { /* another origin's */ }
    } else if ("cssRules" in rule) {
      walkRules((rule as CSSGroupingRule).cssRules, visit, parent);
    }
  }
}

/** The rule the caret's line is in: the `ordinal`th to declare the token, when its selector agrees, else the first with that selector. */
export function findRule(rules: ArrayLike<CSSRule>, req: Pick<ReachRequest, "token" | "ordinal" | "selector">): StyleRuleLike | null {
  const declaring: StyleRuleLike[] = [];
  walkRules(rules, (rule) => { if (Array.prototype.includes.call(rule.style, req.token)) declaring.push(rule); });
  const at = declaring[req.ordinal];
  if (at && sameSelector(at.selectorText, req.selector)) return at;
  return declaring.find((r) => sameSelector(r.selectorText, req.selector)) ?? null;
}

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Whether a stylesheet's address is the theme file `rel`, plain or with its content hash. */
export function isThemeSheet(href: string | null, rel: string): boolean {
  if (!href) return false;
  const dot = rel.lastIndexOf(".");
  const re = new RegExp(`^/_moss/theme/${escapeRe(rel.slice(0, dot))}(\\.[0-9a-f]+)?${escapeRe(rel.slice(dot))}$`);
  try { return re.test(new URL(href).pathname); } catch { return false; }
}

function absolute(href: string | null, base: string): string | null {
  try { return href && new URL(href, base).href; } catch { return null; }
}

/** The properties a rule sets from one of `tokens`, longhands for a shorthand. */
function usedProps(decls: [string, string][], tokens: Set<string>, longhands: (p: string) => string[]): string[] {
  return decls.filter(([n, v]) => !n.startsWith("--") && refsOf(v).some((r) => tokens.has(r))).flatMap(([n]) => longhands(n));
}

/** Which elements' readings differ: `before[i][j]` and `after[i][j]` are host i's j-th reading. */
export const changedHosts = (before: string[][], after: string[][]): number[] =>
  before.flatMap((row, i) => (row.some((v, j) => v !== after[i][j]) ? [i] : []));

const CALM = "*,::before,::after{transition:none!important}::marker{transition:none!important}";

export function installReach(win: Window) {
  const doc = win.document;
  let reached: Element[] = [];
  let frame = 0;
  const boxes = () => reached.map(boxOf);
  const post = () => win.parent.postMessage({ type: "moss-reach-boxes", rects: boxes() }, "*");
  const follow = () => {
    if (!reached.length || frame) return;
    frame = win.requestAnimationFrame(() => { frame = 0; post(); });
  };
  win.addEventListener("scroll", follow, { passive: true });
  win.addEventListener("resize", follow);
  // A new document is measured once its stylesheets have loaded.
  const ask = () => win.parent.postMessage({ type: "moss-reach-request" }, "*");
  if (doc.readyState === "complete") ask(); else win.addEventListener("load", ask, { once: true });
  // A rebuild swaps the stylesheet's owner in place, and the new sheet loads after the page is updated.
  doc.addEventListener("load", (e) => {
    const t = e.target;
    if (doc.readyState === "complete" && (t instanceof HTMLLinkElement || t instanceof HTMLStyleElement) && t.sheet) ask();
  }, true);
  const loading = (rel: string) =>
    Array.from(doc.querySelectorAll<HTMLLinkElement>('link[rel~="stylesheet"]')).some((l) => !l.disabled && isThemeSheet(l.href, rel) && l.sheet?.href !== l.href) ||
    Array.from(doc.querySelectorAll("style")).some((s) => isThemeSheet(absolute(styleImport(s), doc.baseURI), rel) && !importsLoaded(s));

  const expanded = new Map<string, string[]>();
  const scratch = doc.createElement("div").style;
  /** A property's longhands, as the browser expands it. */
  const longhands = (p: string): string[] => {
    let out = expanded.get(p);
    if (!out) {
      scratch.cssText = "";
      scratch.setProperty(p, "initial");
      out = scratch.length ? Array.from(scratch) : [p];
      expanded.set(p, out);
    }
    return out;
  };

  /** Each element a rule using the token matches, with the properties that rule sets from it, per pseudo-element. */
  function candidates(sheets: CSSRule[][], token: string): Map<Element, Map<Pseudo, Set<string>>> {
    const styled: { selector: string; decls: [string, string][] }[] = [];
    for (const rules of sheets) walkRules(rules, (r, selector) => styled.push({ selector, decls: declarations(r.style.cssText) }));
    const tokens = reachedTokens(token, styled.flatMap((s) => s.decls.filter(([n]) => n.startsWith("--"))));

    const owned = new Map<Element, Map<Pseudo, Set<string>>>();
    for (const { selector, decls } of styled) {
      const props = usedProps(decls, tokens, longhands);
      if (!props.length) continue;
      for (const part of splitTop(selector, ",")) {
        const at = pseudoOf(part);
        if (!at) continue;
        let els: NodeListOf<Element>;
        try { els = doc.querySelectorAll(at.base); } catch { continue; }
        for (const el of Array.from(els)) {
          const byPseudo = owned.get(el) ?? owned.set(el, new Map()).get(el)!;
          const set = byPseudo.get(at.pseudo) ?? byPseudo.set(at.pseudo, new Set()).get(at.pseudo)!;
          props.forEach((p) => set.add(p));
        }
      }
    }
    return owned;
  }

  /** Every readable sheet's rules, and the rule of the request's line among the theme sheet's. */
  function lineRule(req: ReachRequest): { sheets: CSSRule[][]; rule: StyleRuleLike | null } {
    const sheets: CSSRule[][] = [];
    const theme: CSSRule[] = [];
    for (const { href, sheet } of documentSheets(doc)) {
      try {
        const rules = Array.from(sheet.cssRules);
        sheets.push(rules);
        if (isThemeSheet(href, req.sheet)) theme.push(...rules);
      } catch { /* another origin's */ }
    }
    return { sheets, rule: findRule(theme, req) };
  }

  const html = doc.documentElement;
  /** The token's value as `rule` declares it, or the root's style where there is no rule. */
  const declared = (rule: StyleRuleLike | null, token: string) => (rule?.style ?? html.style).getPropertyValue(token).trim();

  /** Set `token` through `rule`, or on the root where there is none, keeping its priority; the returned function puts it back. */
  function setToken(rule: StyleRuleLike | null, token: string, value: string): () => void {
    const target = rule?.style ?? html.style;
    const old = target.getPropertyValue(token);
    const priority = target.getPropertyPriority(token);
    const hadStyle = html.hasAttribute("style");
    target.setProperty(token, value, priority);
    return () => {
      if (old) target.setProperty(token, old, priority); else target.removeProperty(token);
      if (!rule && !hadStyle) html.removeAttribute("style");
    };
  }

  /** Null where the line's rule is in a stylesheet still loading: its request comes. */
  function probe(req: ReachRequest): ReachAnswer | null {
    const t0 = win.performance.now();
    const { sheets, rule } = lineRule(req);
    if (!rule && loading(req.sheet)) return null;

    const owned = candidates(sheets, req.token);
    const hosts = Array.from(owned).filter(([el]) => el.getClientRects().length > 0);
    const readings = hosts.flatMap(([el, byPseudo]) => Array.from(byPseudo, ([pseudo, props]) => ({ el, pseudo, props: Array.from(props) })));
    const read = () => readings.map(({ el, pseudo, props }) => {
      const cs = win.getComputedStyle(el, pseudo || null);
      // A ::before or ::after with no content is not drawn.
      if ((pseudo === "::before" || pseudo === "::after") && cs.content === "none") return [];
      return props.map((p) => cs.getPropertyValue(p));
    });

    const own = declared(rule, req.token);
    const resolved = own.includes("var(") || !own ? win.getComputedStyle(html).getPropertyValue(req.token) : own;
    const value = probeValue(resolved, (v) => CSS.supports("color", v));
    if (value === null) {
      reached = [];
      return { count: null, rects: [], via: rule ? "rule" : "root", ms: win.performance.now() - t0 };
    }
    const calm = new CSSStyleSheet();
    calm.replaceSync(CALM);
    // A copy: the property is a live array where it is observable.
    const adopted = Array.from(doc.adoptedStyleSheets);
    doc.adoptedStyleSheets = [...adopted, calm];
    let before: string[][] = [];
    let after: string[][] = [];
    let restore = () => {};
    try {
      before = read();
      restore = setToken(rule, req.token, value);
      after = read();
    } finally {
      restore();
      // Restyle the whole page with the token back while transitions are still off, so none starts from the probe.
      html.getBoundingClientRect();
      doc.adoptedStyleSheets = adopted;
    }
    reached = Array.from(new Set(changedHosts(before, after).map((i) => readings[i].el)));
    return { count: reached.length, rects: boxes(), via: rule ? "rule" : "root", ms: win.performance.now() - t0 };
  }

  /** The token as a widget moves it: shown through the line's rule until put back. */
  let live: (() => void) | null = null;
  /** Show `value` for the line's token, or put the page's own back for null; answers the value the line's rule declares, `via: "root"` where that rule was not found, null where that rule is in a stylesheet still loading. */
  function set(req: ReachRequest, value: string | null): { own: string; via: ReachAnswer["via"] } | null {
    live?.();
    live = null;
    const { rule } = lineRule(req);
    if (!rule && loading(req.sheet)) return null;
    const own = declared(rule, req.token);
    if (value !== null) live = setToken(rule, req.token, value);
    // A length moves what it sizes: the outlines follow.
    follow();
    return { own, via: rule ? "rule" : "root" };
  }

  return {
    probe,
    set,
    clear: () => { reached = []; },
  };
}
