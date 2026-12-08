// Mock for ../platform/invoke used by the landing harvest (harvest-ui.mjs).
//
// chip-term-nav.ts is the only editor module that calls the low-level
// `invoke()` seam directly rather than through `commands` (../bindings), so
// it is the only thing this needs to answer. Its `refreshVaultTerms()` is
// called eagerly on every chip-bar mount, ahead of any click
// (chip-bar.ts's "a file-open ahead of any chip click, not fetched at click
// time"), so an unmocked `list_vault_terms` is a real network POST on every
// load of the harvested editor document — one the static landing page has
// no server to answer. An empty kinds table is the right answer for a
// document with no real build behind it: no field carries a term kind, so
// cmd+click and completion both take their no-kind path, same as a real
// vault whose site declares no `[terms.*]` table.
export async function invoke<T>(cmd: string, _args?: Record<string, unknown>): Promise<T> {
  if (cmd === "list_vault_terms") return { kinds: {} } as T;
  throw new Error(`moss command '${cmd}' is not mocked in the landing harness`);
}
