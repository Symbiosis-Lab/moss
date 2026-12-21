/**
 * What the app says during an import, counted in every webview at once: the
 * progress panel's rows and notices, toasts, and the onboarding card's own
 * error line. A recorder in each webview logs every change as it happens, so
 * a row that lives for a fraction of a second is still counted; a step reads
 * what changed since the mark it took. No step definitions live here, so both
 * journey step files can import it.
 */
import { execFileSync } from 'child_process';
import * as path from 'path';
import { visibleWindows, xdotool } from '../helpers/x11.js';

export interface Signals {
  /** Lines of the open panel outside its notices, seen since the mark. */
  rows: string[];
  /** Those lines on screen now. */
  rowsNow: string[];
  /** Notices on screen now that were not there at the mark. */
  notices: string[];
  /** Toasts that appeared since the mark. */
  toasts: string[];
  /** The onboarding card's error line, each text it showed since the mark. */
  card: string[];
  /** The panel's status line (the build's own words), each text since the mark. */
  status: string[];
  /** Each import task wire this webview received since the mark: `<ms after mark> <state>`. */
  wires: string[];
  /** Whether each webview had a panel at the mark and now: absent, closed or open. */
  panel: string[];
}

interface State { t: number; rows: string[]; notices: string[]; toasts: string[]; card: string[]; status: string[]; panel: string }
interface Wire { t: number; state: string }

/** Runs inside a webview: start logging what it shows, once per document. */
function record(): boolean {
  const w = window as unknown as {
    __importSignals?: unknown[]; __importWires?: Wire[];
    __TAURI__?: { event?: { listen: (name: string, cb: (e: { payload: { kind: string; payload?: { kind?: string; state?: unknown } } }) => void) => unknown } };
  };
  if (w.__importSignals) return true;
  const log: unknown[] = [];
  w.__importSignals = log;
  const wires: Wire[] = [];
  w.__importWires = wires;
  // The task wires as the app sends them, so a row the panel never draws is told apart from a wire that never came.
  w.__TAURI__?.event?.listen('moss-event', (e) => {
    const event = e.payload;
    if (event.kind === 'PanelTaskUpdate' && event.payload?.kind === 'import') {
      wires.push({ t: Date.now(), state: JSON.stringify(event.payload.state).slice(0, 160) });
    }
  });
  const shown = (el: Element) => (el as HTMLElement).getClientRects().length > 0;
  const text = (el: Element) => (el.textContent ?? '').replace(/\s+/g, ' ').trim();
  const read = () => {
    const any = document.querySelector<HTMLElement>('.moss-progress-panel');
    const panel = document.querySelector<HTMLElement>('.moss-progress-panel:not(.closed)');
    const notices = Array.from(document.querySelectorAll('.moss-notice')).filter(shown).map(text);
    // What the panel says: its status line and task rows, from the DOM. innerText is
    // layout's view and reads '' while the webview is not drawn (Linux split view);
    // what is painted is the render gate's to judge. Notices are counted on their own.
    const lines = panel ? Array.from(panel.querySelectorAll('.moss-status-line, .moss-progress-task-list > *')).map(text).filter(Boolean) : [];
    return {
      rows: lines,
      notices,
      toasts: Array.from(document.querySelectorAll('.moss-toast:not(.fade-out)')).filter(shown)
        .map((el) => text(el.querySelector('.moss-toast-message') ?? el)),
      card: Array.from(document.querySelectorAll<HTMLElement>('[data-folder-mode-url-error]'))
        .filter((el) => !el.hidden && text(el)).map(text),
      status: Array.from(document.querySelectorAll('.moss-progress-panel .moss-status-line')).map(text).filter(Boolean),
      panel: !any ? 'absent' : panel ? 'open' : 'closed',
    };
  };
  let last = '';
  const snap = () => {
    const now = read();
    const key = JSON.stringify(now);
    if (key !== last) { last = key; log.push({ t: Date.now(), ...now }); }
  };
  snap();
  new MutationObserver(snap).observe(document.documentElement, {
    subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class', 'hidden', 'style'],
  });
  return true;
}

/** Start the recorder in every webview that has none (a reloaded one loses it). */
export async function ensureWatching(): Promise<void> {
  for (const handle of await browser.getWindowHandles()) {
    try {
      await browser.switchToWindow(handle);
      await browser.execute(record);
    } catch { /* a window closing under us */ }
  }
}

/** A mark to count from, with every webview recording. */
export async function watchSignals(): Promise<number> {
  const mark = Date.now();
  await ensureWatching();
  return mark;
}

/** What every webview showed since `mark`. */
export async function readSignals(mark: number): Promise<Signals> {
  const out: Signals = { rows: [], rowsNow: [], notices: [], toasts: [], card: [], status: [], wires: [], panel: [] };
  for (const handle of await browser.getWindowHandles()) {
    let log: State[] | null = null;
    let wires: Wire[] = [];
    try {
      await browser.switchToWindow(handle);
      log = await browser.execute(() => (window as unknown as { __importSignals?: State[] }).__importSignals ?? null);
      wires = await browser.execute(() => (window as unknown as { __importWires?: Wire[] }).__importWires ?? []);
    } catch { /* closing */ }
    out.wires.push(...wires.filter((w) => w.t >= mark).map((w) => `${w.t - mark} ${w.state}`));
    if (!log?.length) continue;
    const before = [...log].reverse().find((s) => s.t < mark) ?? { t: 0, rows: [], notices: [], toasts: [], card: [], status: [], panel: 'absent' };
    const after = log.filter((s) => s.t >= mark);
    const now = log[log.length - 1];
    // What appeared after the mark: absent from the state before, present in the next.
    // A text the last scenario left on screen still counts when it comes back.
    const seen = (pick: (s: State) => string[]) => {
      const appeared = new Set<string>();
      let previous: State = before;
      for (const state of after) {
        for (const item of pick(state)) if (!pick(previous).includes(item)) appeared.add(item);
        previous = state;
      }
      return [...appeared];
    };
    out.rows.push(...seen((s) => s.rows));
    out.toasts.push(...seen((s) => s.toasts));
    out.card.push(...seen((s) => s.card));
    out.status.push(...seen((s) => s.status));
    out.panel.push(`${before.panel}→${now.panel}`);
    out.rowsNow.push(...now.rows);
    const newNotices = seen((s) => s.notices);
    out.notices.push(...now.notices.filter((notice) => newNotices.includes(notice)));
  }
  return out;
}

export async function until<T>(what: string, probe: () => Promise<T | undefined | null | false>, timeoutMs = 60_000): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await probe().catch(() => undefined);
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`${what} within ${timeoutMs / 1000} s`);
}

/** Switch to the first window `matches` accepts, polling until `timeoutMs`. */
export async function switchTo(what: string, matches: () => Promise<boolean>, timeoutMs = 60_000): Promise<string> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    for (const handle of await browser.getWindowHandles()) {
      try {
        await browser.switchToWindow(handle);
        if (await matches()) return handle;
      } catch { /* a window closing under us */ }
    }
    await browser.pause(250);
  }
  throw new Error(`no window ${what} within ${timeoutMs / 1000} s`);
}

/**
 * Press the launcher door's button and answer the folder picker with `folder`.
 * The picker is GTK's own save dialog, drawn by the desktop portal in a process
 * of its own; with no window manager, it gets focus by hand.
 */
export async function bringInTo(folder: string): Promise<void> {
  const before = new Set(visibleWindows());
  await browser.execute(() => document.querySelector<HTMLButtonElement>('#launcher-import button[type=submit]')!.click());
  const named = (id: string) => { try { return xdotool('getwindowname', id).trim(); } catch { return ''; } };
  const dialog = await until('the folder picker to open', async () =>
    visibleWindows().filter((id) => !before.has(id)).find((id) => named(id)), 30_000);
  await browser.pause(1000);
  xdotool('windowfocus', dialog);
  await browser.pause(300);
  xdotool('key', '--clearmodifiers', 'ctrl+a');
  xdotool('type', '--delay', '25', folder);
  xdotool('key', 'Return');
}

/**
 * Whether each webview is drawn at all, and the panel in it: the page's
 * visibility, its size, frames over half a second, and the panel's and status
 * line's boxes and computed styles, with the first ancestor that hides them.
 * Tells a webview the app hid (or never placed) from a display that draws no frames.
 */
export async function look(label: string): Promise<void> {
  console.log(`── look: ${label} ${new Date().toISOString()}`);
  for (const handle of await browser.getWindowHandles()) {
    try {
      await browser.switchToWindow(handle);
      const seen = await browser.executeAsync((done: (v: unknown) => void) => {
        const box = (el: Element | null) => {
          if (!el) return null;
          const r = el.getBoundingClientRect();
          const cs = getComputedStyle(el);
          return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height),
            display: cs.display, visibility: cs.visibility, opacity: cs.opacity, cls: (el as HTMLElement).className };
        };
        const hider = (el: Element | null) => {
          for (let at = el; at; at = at.parentElement) {
            const cs = getComputedStyle(at);
            const r = at.getBoundingClientRect();
            if (cs.display === 'none' || cs.visibility !== 'visible' || cs.opacity === '0' || r.width === 0 || r.height === 0) {
              return `${at.tagName.toLowerCase()}#${at.id}.${String((at as HTMLElement).className).slice(0, 80)} display=${cs.display} visibility=${cs.visibility} opacity=${cs.opacity} ${Math.round(r.width)}x${Math.round(r.height)}`;
            }
          }
          return null;
        };
        const panel = document.querySelector('.moss-progress-panel');
        const line = document.querySelector('.moss-progress-panel .moss-status-line');
        const root = getComputedStyle(document.documentElement);
        let frames = 0;
        const tick = () => { frames += 1; requestAnimationFrame(tick); };
        requestAnimationFrame(tick);
        setTimeout(() => done({
          title: document.title, url: location.href.slice(0, 60),
          visibility: document.visibilityState, focus: document.hasFocus(),
          size: `${innerWidth}x${innerHeight}`, frames,
          body: document.body?.className ?? '',
          inset: root.getPropertyValue('--preview-width-inset').trim(),
          actionPanel: root.getPropertyValue('--action-panel-width').trim(),
          titlebar: box(document.querySelector('.moss-titlebar')),
          cluster: box(document.querySelector('.moss-pill-cluster')),
          panel: box(panel), line: box(line), lineText: line?.textContent?.trim() ?? null,
          lineInner: (line as HTMLElement | null)?.innerText ?? null,
          hider: hider(line ?? panel),
        }), 500);
      });
      console.log(JSON.stringify(seen));
    } catch (error) { console.log(`window ${handle}: ${error}`); }
  }
  shot(`look-${label.replace(/\W+/g, '-').slice(0, 60)}`);
}

/** Every window's panel, tree and signal log, for reading a failed scenario. */
export async function dump(label: string): Promise<void> {
  console.log(`── dump: ${label}`);
  await look(`dump ${label}`);
  for (const handle of await browser.getWindowHandles()) {
    try {
      await browser.switchToWindow(handle);
      const seen = await browser.execute(() => ({
        title: document.title,
        url: location.href,
        panel: (document.querySelector('.moss-progress-panel')?.outerHTML ?? '').slice(0, 4000),
        paths: Array.from(document.querySelectorAll<HTMLElement>('#nav-surface [data-path]')).map((el) => el.dataset.path).slice(0, 40),
        cards: Array.from(document.querySelectorAll<HTMLElement>('[data-folder-mode-card]')).map((el) => el.dataset.folderModeCard),
        log: ((window as unknown as { __importSignals?: unknown[] }).__importSignals ?? []).slice(-30),
        wires: ((window as unknown as { __importWires?: unknown[] }).__importWires ?? []).slice(-20),
      }));
      console.log(JSON.stringify(seen));
    } catch (error) { console.log(`window ${handle}: ${error}`); }
  }
  shot(`dump-${label.replace(/\W+/g, '-').slice(0, 60)}`);
}

/** The whole screen, for the proof; skipped where ImageMagick is missing. */
export function shot(name: string): void {
  const dir = process.env.IMPORT_E2E_SHOTS;
  if (!dir) return;
  try { execFileSync('import', ['-window', 'root', path.join(dir, `${name}.png`)], { timeout: 10_000 }); } catch { /* no ImageMagick */ }
}
