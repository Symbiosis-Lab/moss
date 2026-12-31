// Human-paced typing for the landing's editor frame: `window.__editor.type(text)`
// inserts characters with log-normal inter-key intervals, longer pauses at word,
// clause and line boundaries, and one corrected slip, the same for a given seed.
//
// Timing: Aalto 136M-keystrokes (mean IKI ~239ms, floor ~60ms, right-skewed);
// writing-process pauses ~330ms word / ~735ms phrase / ~2.7s planning. A poet on
// a landing page types faster than the mean, so the median is ~95ms.

import { acceptCompletion, completionStatus, currentCompletions } from "@codemirror/autocomplete";
import { EditorView } from "@codemirror/view";

function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export interface TypeOptions {
  seed?: number;
  /** Median inter-key interval in ms. */
  median?: number;
  /** How long the pauses at word, clause and line boundaries are, against a real writer's. */
  pauses?: number;
  /** Index into `text` at which one adjacent-key slip is typed and corrected; -1 for none. */
  slipAt?: number;
}

const NEIGHBOURS: Record<string, string> = {
  a: "s", s: "d", d: "f", f: "g", g: "h", h: "j", j: "k", k: "l", l: "k",
  q: "w", w: "e", e: "r", r: "t", t: "y", y: "u", u: "i", i: "o", o: "p", p: "o",
  z: "x", x: "c", c: "v", v: "b", b: "n", n: "m", m: "n",
};

/** Human-shaped interval after typing `ch`, given the character before it. */
function interval(rand: () => number, ch: string, prev: string, median: number, pauses = 1): number {
  // log-normal: exp(mu + sigma * z), z from Box–Muller
  const u1 = Math.max(rand(), 1e-9), u2 = rand();
  const z = Math.sqrt(-2 * Math.log(u1)) * Math.cos(2 * Math.PI * u2);
  let ms = median * Math.exp(0.35 * z);
  if (/[A-Z]/.test(ch) || /[^\w\s]/.test(ch)) ms *= 1.3;
  // Pauses come AFTER a boundary is typed: the next word is being retrieved.
  if (prev === " ") ms += pauses * (180 + 240 * rand());
  if (/[,;:]/.test(prev)) ms += pauses * (500 + 400 * rand());
  if (/[.?!]/.test(prev)) ms += pauses * (800 + 600 * rand());
  if (prev === "\n") ms += pauses * (ch === "\n" ? 300 : 900 + 900 * rand());
  return Math.max(Math.min(60, 2 * median), ms);
}

export interface Typist {
  setDoc(text: string): void;
  focus(): void;
  blur(): void;
  stop(): void;
  /** Type `text` at the end of the document. Resolves when done, or false if stopped. */
  type(text: string, opts?: TypeOptions): Promise<boolean>;
  /** Type `![[` and `query` at the caret, let the suggestions be seen, and take the picked one. */
  embed(query: string, opts?: TypeOptions): Promise<boolean>;
}

/** A key pressed at the caret, through the editor's own input handlers, which close the brackets. */
function press(view: EditorView, text: string): void {
  const { from, to } = view.state.selection.main;
  const insert = () => view.state.update({ changes: { from, to, insert: text }, selection: { anchor: from + text.length }, userEvent: "input.type", scrollIntoView: true });
  if (view.state.facet(EditorView.inputHandler).some((handle) => handle(view, from, to, text, insert))) return;
  view.dispatch(insert());
}

/** The editor takes `input.type` for a person typing, and puts its insert buttons away. */
export function insertAtEnd(view: EditorView, text: string): void {
  const end = view.state.doc.length;
  view.dispatch({ changes: { from: end, insert: text }, selection: { anchor: end + text.length }, userEvent: 'input.type', scrollIntoView: true });
}

function backspace(view: EditorView): void {
  const end = view.state.doc.length;
  if (end) view.dispatch({ changes: { from: end - 1, to: end }, selection: { anchor: end - 1 }, scrollIntoView: true });
}

/**
 * A typist over the mounted view, if there is one: a reader who opens another page or Versions
 * replaces it. That ends the typing, so it never goes on in a page the reader chose.
 */
export function createTypist(mounted: () => EditorView | null): Typist {
  let run = 0;
  const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

  return {
    setDoc(text: string): void {
      run++;
      const view = mounted();
      view?.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, selection: { anchor: text.length } });
    },
    focus(): void {
      mounted()?.focus();
    },
    /** The hands leave the keys: no caret, so a frame of the page is a still. */
    blur(): void {
      mounted()?.contentDOM.blur();
    },
    stop(): void {
      run++;
    },
    async type(text: string, opts: TypeOptions = {}): Promise<boolean> {
      const me = ++run;
      const view = mounted();
      if (!view) return false;
      const stopped = () => run !== me || mounted() !== view;
      const rand = mulberry32(opts.seed ?? 7);
      const median = opts.median ?? 95;
      const slipAt = opts.slipAt ?? -1;
      const { doc } = view.state;
      let prev = doc.length ? doc.sliceString(doc.length - 1) : "\n";
      for (let i = 0; i < text.length; i++) {
        const ch = text[i];
        if (i === slipAt && NEIGHBOURS[ch]) {
          insertAtEnd(view, NEIGHBOURS[ch]);
          await sleep(interval(rand, ch, prev, median, opts.pauses) + 220); // until the slip is noticed
          if (stopped()) return false;
          backspace(view);
          await sleep(140);
          if (stopped()) return false;
        }
        insertAtEnd(view, ch);
        await sleep(interval(rand, ch, prev, median, opts.pauses));
        if (stopped()) return false;
        prev = ch;
      }
      return true;
    },
    async embed(query: string, opts: TypeOptions = {}): Promise<boolean> {
      const me = ++run;
      const view = mounted();
      if (!view) return false;
      // A reader who puts the caret elsewhere has the page: nothing more is typed into it.
      let caret = view.state.selection.main.head;
      const stopped = () => run !== me || mounted() !== view || view.state.selection.main.head !== caret;
      const rand = mulberry32(opts.seed ?? 7);
      let prev = "\n";
      for (const ch of `![[${query}`) {
        press(view, ch);
        caret = view.state.selection.main.head;
        const list = ch === "[" && prev === "[" ? 1100 : 0; // the whole list is seen before the name narrows it
        await sleep(interval(rand, ch, prev, opts.median ?? 95, 0) + list); // syntax and a name, not prose: no pause after the `!`
        if (stopped()) return false;
        prev = ch;
      }
      for (let waited = 0; completionStatus(view.state) !== "active" || !currentCompletions(view.state).length; waited += 50) {
        if (waited > 2000) return false;
        await sleep(50);
        if (stopped()) return false;
      }
      await sleep(1300); // the picture beside the list is looked at
      if (stopped()) return false;
      return acceptCompletion(view);
    },
  };
}
