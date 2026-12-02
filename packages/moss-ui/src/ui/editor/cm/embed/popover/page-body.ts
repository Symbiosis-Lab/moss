// What the open page includes through one embed line, as the build renders it: the built page's HTML with everything but
// the embed's blocks (and what they sit in) taken out, in a frame that runs no script and opens no link.

import type { EditorView } from '@codemirror/view';
import { engine } from '../../../../engine';
import { host } from '../../../../host';
import type { FileEventsCoordinator } from '../../../editor-file-events';
import type { PopoverBody, PopoverTarget } from './popover-shell';

export interface PageBodyDeps {
  /** The open page as built, and the address the preview serves it at; null while there is none. A save still waiting is written first. */
  load(): Promise<{ url: string; html: string } | null>;
  /** Calls back after each rebuild, until the returned function runs. */
  onRebuilt(run: () => void): () => void;
}

/** The open page from the engine, at the address this host reaches the preview by. */
export function builtPageSource(opts: { file(): string; saveNow?: () => Promise<unknown>; fileEvents?: FileEventsCoordinator }): PageBodyDeps {
  return {
    async load() {
      await opts.saveNow?.();
      const result = await engine.builtPage(opts.file());
      if (result.status !== 'ok' || !result.data) return null;
      const { url, html } = result.data, preview = host.previewUrl?.();
      return { html, url: preview ? new URL(new URL(url).pathname, preview).href : url };
    },
    onRebuilt: (run) => opts.fileEvents?.onSitePromoted(run) ?? (() => {}),
  };
}

/** The page at `url` reduced to the blocks embedded by `line`, as a document that loads its styles from there; null when the line brings in none. */
export function embeddedDocument(html: string, url: string, line: number): string | null {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const kept = new Set<Node>();
  for (const el of doc.querySelectorAll(`[data-source-host="${line}"]`)) for (let n: Node | null = el; n; n = n.parentNode) kept.add(n);
  if (!kept.size) return null;
  const prune = (parent: Element): void => {
    if (parent.getAttribute('data-source-host') === String(line)) return;
    for (const child of [...parent.childNodes]) {
      if (!kept.has(child)) child.remove();
      else prune(child as Element);
    }
  };
  prune(doc.body);
  const base = doc.createElement('base');
  base.href = url;
  // Every link asks for a new window, which the frame's sandbox refuses. A click listener is no use: WebKit runs none in a frame without scripts.
  base.target = '_blank';
  for (const el of doc.querySelectorAll('[target]')) el.removeAttribute('target');
  doc.head.prepend(base);
  return `<!doctype html>${doc.documentElement.outerHTML}`;
}

export function pageBody(view: EditorView, target: PopoverTarget, deps: PageBodyDeps, fallback: () => PopoverBody): PopoverBody {
  const dom = document.createElement('div');
  let other: PopoverBody | null = null, frame: HTMLIFrameElement | null = null, shown: string | null = null, gone = false, asked = 0;

  const showFallback = (): void => {
    frame = shown = null;
    other = fallback();
    dom.replaceChildren(other.dom);
  };
  const showPage = (srcdoc: string): void => {
    if (srcdoc === shown) return;
    shown = srcdoc;
    other?.destroy?.();
    other = null;
    const next = document.createElement('iframe');
    next.className = 'moss-popover-page';
    // Same origin so its height can be read; never `allow-popups`, which would open its links, nor `allow-scripts`, which beside the origin would give the site's code the editor.
    next.setAttribute('sandbox', 'allow-same-origin');
    next.srcdoc = srcdoc;
    next.addEventListener('load', () => {
      const inner = next.contentDocument;
      if (inner) next.style.height = `${inner.documentElement.scrollHeight}px`;
    });
    if (frame) frame.replaceWith(next);
    else dom.replaceChildren(next);
    frame = next;
  };
  const load = async (): Promise<void> => {
    const ask = ++asked;
    const page = await deps.load().catch(() => null);
    if (gone || ask !== asked) return;
    const srcdoc = page && embeddedDocument(page.html, page.url, view.state.doc.lineAt(target.from()).number);
    if (srcdoc) showPage(srcdoc);
    else if (!other) showFallback();
  };
  const unlisten = deps.onRebuilt(() => void load());
  void load();
  return {
    dom,
    refresh: () => other?.refresh?.(),
    destroy: () => { gone = true; unlisten(); other?.destroy?.(); },
  };
}
