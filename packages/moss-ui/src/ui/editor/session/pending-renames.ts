// Moves moss started: running, then awaiting the watcher's echo. An open
// span of them is also what holds the editor's text (see `during`).
//
// WHY. The watcher fires for BOTH sides of a rename — and the editor's own
// write-then-rename produces a stale event for the old path on top of that.
// Acting on either would reload the buffer from a path that is mid-move, so
// the dispatcher swallows them and lets the rename's own follow-up
// `editor:file-selected` do the reload.
//
// A `source_renames` pair matching a registered move is its echo and retires
// it. The timeout is only a backstop for an echo the debouncer coalesced away;
// it starts once the move's command has returned.

import { normalizePath } from '../path-domain';

/** A move moss issued, in project-root-relative source-domain paths — the
 *  same domain as `FileChangeEvent.modified_paths` and `source_renames`.
 *  `moved_output_paths` is output-domain and never matches. A folder pair
 *  stands for everything under it. */
export interface MovePair {
  readonly from: string;
  readonly to: string;
}

/** `running`: its command is in flight. `awaitingEcho`: the command is done
 *  and the watcher has not yet said so. */
interface Move extends MovePair {
  state: 'running' | 'awaitingEcho';
  timer?: ReturnType<typeof setTimeout>;
}

/** Backstop (ms) for a rename whose watcher echo never arrives — coalesced
 *  away by the debouncer, or emitted in a shape that carries no pair. Long
 *  enough to cover the round trip (renameEntry IPC + the tree's listTree +
 *  watcher debounce), which on large projects exceeds 500 ms; short enough
 *  that a rename whose echo is genuinely lost stops suppressing real edits. */
export const RENAME_ECHO_BACKSTOP_MS = 1500;

/** `path` re-rooted from `pair.from` onto `pair.to`, or null when it is not at or under `from`. Compares NFC-normalized. */
function mapThrough(pair: MovePair, path: string): string | null {
  const from = normalizePath(pair.from);
  const p = normalizePath(path);
  if (p === from) return normalizePath(pair.to);
  return p.startsWith(`${from}/`) ? normalizePath(pair.to) + p.slice(from.length) : null;
}

export class PendingRenames {
  private moves: Move[] = [];
  private spans = 0;
  private readonly listeners = new Set<() => void>();

  constructor(private readonly backstopMs: number = RENAME_ECHO_BACKSTOP_MS) {}

  /**
   * Run `fn`, the command for `pairs`, as one open span. The moves are
   * `running` for all of `fn`; then they await their watcher echo, with the
   * backstop. A rejected `fn`, or a result `landed` refuses, removes them: no
   * echo follows a move that did not happen. Callers open the span before
   * their flush, so {@link isOpen} also covers the flush.
   */
  async during<T>(pairs: readonly MovePair[], fn: () => Promise<T>, landed: (result: T) => boolean = () => true): Promise<T> {
    const mine: Move[] = pairs.map(({ from, to }) => ({ from, to, state: 'running' }));
    this.moves.push(...mine);
    this.spans++;
    this.notify();
    let ok = false;
    try {
      const result = await fn();
      ok = landed(result);
      return result;
    } finally {
      for (const move of mine) {
        if (!this.moves.includes(move)) continue;
        if (!ok) { this.retire(move); continue; }
        move.state = 'awaitingEcho';
        move.timer = setTimeout(() => this.retire(move), this.backstopMs);
      }
      this.spans--;
      this.notify();
    }
  }

  /** Whether any span is open — the editor holds its text while one is. */
  get isOpen(): boolean {
    return this.spans > 0;
  }

  /** Call `fn` when a span opens or closes. */
  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  /** Where `to` is being moved from by a command still running, or null. A
   *  path under a moved folder maps through the folder's pair. */
  movingFrom(to: string): string | null {
    for (const move of this.moves) {
      if (move.state !== 'running') continue;
      const mapped = mapThrough({ from: move.to, to: move.from }, to);
      if (mapped !== null) return mapped;
    }
    return null;
  }

  /** Whether `path` is either side of a rename still in flight. Unlike
   *  `swallows`, retires nothing. */
  isInFlight(path: string): boolean {
    return this.moves.some((m) => mapThrough(m, path) !== null || mapThrough({ from: m.to, to: m.from }, path) !== null);
  }

  /**
   * Should this event be swallowed as the echo of one of our own renames?
   * A pair matching a move retires every move it matches. A one-sided touch is
   * swallowed but retires nothing: its pair may still be coming. Retiring on
   * the pair is safe against the editor's stale write-before-rename event
   * because that write precedes the rename, so it is never reported after it.
   */
  swallows(modified: readonly string[], renames: readonly (readonly [string, string])[]): boolean {
    const echoed = (m: Move) => renames.some(([from, to]) => mapThrough(m, from) === normalizePath(to));
    const matched = this.moves.filter(echoed);
    // A descendant's echo says nothing of its siblings': only the pair itself retires a move.
    for (const move of matched) {
      if (renames.some(([from, to]) => mapThrough(move, from) === normalizePath(move.to) && normalizePath(to) === normalizePath(move.to))) this.retire(move);
    }
    if (matched.length > 0) return true;
    const touches = (p: string) => this.isInFlight(p);
    if (modified.some(touches)) return true;
    return renames.some(([from, to]) => touches(from) || touches(to));
  }

  /** Drop everything — the project folder changed, so these paths belong to a
   *  vault that is no longer open. Left standing, a record would suppress a
   *  real event in the NEW project for a file that happens to share the same
   *  relative path (e.g. "index.md" in both). */
  clear(): void {
    for (const move of this.moves) clearTimeout(move.timer);
    this.moves = [];
  }

  private retire(move: Move): void {
    clearTimeout(move.timer);
    this.moves = this.moves.filter((m) => m !== move);
  }

  private notify(): void {
    for (const fn of this.listeners) fn();
  }
}
