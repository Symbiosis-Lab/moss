/**
 * The webview's one copy of what each starter is doing. Rust holds the real
 * record (`StarterCache`); every change goes out as a whole row with a rising
 * `rev`, and this store mirrors the rows. Both the editor panel's cards and
 * the preview frame read it, so neither keeps its own idea of "ready".
 *
 * A row is applied only when its `rev` is newer than the one held: a webview
 * that seeds from `starter_states()` while live events are arriving keeps
 * whichever copy is newer, and needs no replay. A starter with no row is a
 * `poster` (placeholders never get one).
 *
 * The types mirror bindings.ts's `StarterStateRow`, spelled out here for the
 * same reason `starter-row.ts` spells out `StarterRow`: `shared/` is the pure
 * zone and may not import bindings. A real row satisfies them structurally.
 */

export type StarterFailure = "connection" | "disk" | "verify" | "other";

export type StarterState =
  | { kind: "poster" }
  | { kind: "downloading"; done: number; total: number }
  | { kind: "ready" }
  | { kind: "failed"; reason: StarterFailure; retry_after: number | null }
  | { kind: "unavailable"; needs: string };

/** Bytes of one download. */
export interface StarterProgress {
  done: number;
  total: number;
}

/** How far one download has got, read the same by the card's bar and the frame's hairline: a whole percentage, and
 *  whether every byte is in and the archive unpacks ("Preparing"). An unknown length reads as 0%. */
export function progressOf({ done, total }: StarterProgress): { percent: number; preparing: boolean } {
  return {
    percent: total > 0 ? Math.round((Math.min(done, total) / total) * 100) : 0,
    preparing: total > 0 && done >= total,
  };
}

export interface StarterStateRow {
  id: string;
  rev: number;
  state: StarterState;
  /** "Use this starter folder" is copying it into a folder: the source download's progress, `done == total` while it
   *  unpacks. Apart from `state`, which goes on saying what the preview is doing, so the frame never reads it. */
  applying?: StarterProgress | null;
}

const POSTER: StarterState = { kind: "poster" };

export interface StarterStore {
  /** Applies `row` if it is newer than the held one; returns whether it was. */
  apply(row: StarterStateRow): boolean;
  stateOf(id: string): StarterState;
  /** The copy into a folder in progress for `id`, if any. */
  applyingOf(id: string): StarterProgress | null;
  /** Called after every applied row, with that row. Returns the unsubscribe. */
  subscribe(listener: (row: StarterStateRow) => void): () => void;
}

export function createStarterStore(): StarterStore {
  const rows = new Map<string, StarterStateRow>();
  const listeners = new Set<(row: StarterStateRow) => void>();
  return {
    apply(row) {
      const held = rows.get(row.id);
      if (held && held.rev >= row.rev) return false;
      rows.set(row.id, row);
      for (const listener of [...listeners]) listener(row);
      return true;
    },
    stateOf: (id) => rows.get(id)?.state ?? POSTER,
    applyingOf: (id) => rows.get(id)?.applying ?? null,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: string };

export interface StarterStateSource {
  /** `commands.starterStates`. */
  starterStates(): Promise<Result<StarterStateRow[]>>;
  /** Subscribes to the broadcast `StarterState` events; resolves to the unsubscribe. */
  onState(handler: (row: StarterStateRow) => void): Promise<() => void>;
}

/** Listens first, then seeds, so a change between the two is never missed
 *  (the rev rule makes the overlap harmless). Resolves to the unsubscribe. */
export async function connectStarterStore(store: StarterStore, source: StarterStateSource): Promise<() => void> {
  const unlisten = await source.onState((row) => store.apply(row));
  const seeded = await source.starterStates();
  if (seeded.status === "ok") for (const row of seeded.data) store.apply(row);
  return unlisten;
}
