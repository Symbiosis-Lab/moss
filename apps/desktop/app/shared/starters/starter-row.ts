/**
 * Structurally identical to the generated `StarterRow` (bindings.ts, from
 * Rust's `starters::StarterRow`), spelled out locally rather than imported:
 * `app/shared/` is the pure zone (no Tauri, no bindings.ts —
 * `interim-bindings-tauri-importers`/`target-shared-is-pure`,
 * `.dependency-cruiser.cjs`), and both the editor controller and the sheet
 * surface need this shape without crossing that boundary. TypeScript's
 * structural typing means a real `StarterRow[]` from `commands.starterList()`
 * satisfies this without a cast.
 */


export interface StarterRow {
  id: string;
  name: string;
  line: string;
  credit: string;
  available: boolean;
  poster_light: string | null;
  poster_dark: string | null;
  /** A full site made with this starter (`https://` only, Rust checks), linked from its card. */
  demo_url?: string | null;
}

/** The poster URL for the app's current theme, falling back to whichever
 *  variant exists if only one was generated. Shared because both the
 *  editor panel's cards and the preview strip's frames show the same
 *  poster for the same row. */
export function posterSrc(row: StarterRow, dark: boolean): string | null {
  return (dark ? row.poster_dark : row.poster_light) ?? row.poster_light ?? row.poster_dark ?? null;
}

/** The poster drawn for exactly this theme, or null. Unlike `posterSrc` it never falls back to the other
 *  theme's variant: a wash print must be what this theme looks like. */
export function posterForTheme(row: StarterRow, dark: boolean): string | null {
  return (dark ? row.poster_dark : row.poster_light) ?? null;
}
