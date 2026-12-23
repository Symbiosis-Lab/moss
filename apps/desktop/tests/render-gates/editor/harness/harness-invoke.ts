/**
 * Stands in for `app/platform/invoke.ts` in the caret-motion bundle.
 * The real browser carrier routes a command by the engine's tier and refuses one
 * the engine does not serve before any request leaves the page, so a desktop-only
 * command such as `expand_derived` could never reach a gate's stub. Here every
 * command posts to `/__moss/invoke/<command>`, which mount-caret-motion.ts answers.
 */
export { Channel } from '@tauri-apps/api/core';

export async function carrierToken(): Promise<string | null> {
  return 'harness';
}

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const res = await fetch(`/__moss/invoke/${cmd}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(args ?? {}),
  });
  // A string, as the real carrier throws: the bindings turn it into `{ status: "error" }`.
  if (!res.ok) throw `harness: no answer for '${cmd}' (${res.status})`;
  const text = await res.text();
  return (text ? JSON.parse(text) : undefined) as T;
}
