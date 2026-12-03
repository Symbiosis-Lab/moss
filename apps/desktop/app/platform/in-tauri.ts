/**
 * The ONE carrier predicate: is this document running inside the Tauri
 * runtime, or served to a plain browser over the HTTP carrier?
 *
 * A leaf module (no imports) so anything may depend on it without dragging in
 * the invoke shim — tests that `vi.mock` platform/invoke stay unaffected.
 * Mirrors `isTauriAvailable()` in `@symbiosis-lab/moss-api`. Every platform
 * module imports this one; do not inline a copy.
 */
export function inTauri(): boolean {
  return !!(globalThis as { __TAURI__?: { core?: unknown } }).__TAURI__?.core;
}
