/** Stub for `@tauri-apps/api/event` — the cross-webview bus has no other end
 *  in a browser page. `listen` must not be a bare no-op resolving `() => {}`
 *  that throws the handler away; it STORES the handler (keyed by event
 *  name) so a harness that needs to drive a real MossEvent — e.g. the main
 *  shell caption gate replaying SnapOverlayHover/SnapOverlayClick the way
 *  platform/windows.rs's overlay actually would — can call `__fireTauriEvent`
 *  below. Every other consumer of this stub still sees the same behaviour as
 *  before: nothing calls the stored handler unless something explicitly asks
 *  `__fireTauriEvent` to. */
const handlers = new Map<string, Set<(e: unknown) => void>>();

export async function listen(name: string, handler: (e: unknown) => void): Promise<() => void> {
  let set = handlers.get(name);
  if (!set) {
    set = new Set();
    handlers.set(name, set);
  }
  set.add(handler);
  return () => {
    set!.delete(handler);
  };
}
export async function emit(): Promise<void> {}
export async function once(): Promise<() => void> {
  return () => {};
}
export async function emitTo(): Promise<void> {}

/** Test-only: deliver a fake Tauri `Event<T>` to every handler subscribed for
 *  `name`. Shaped close enough to the real thing (`{event, id, payload}`) for
 *  consumers that only ever read `.payload` — every `onMossEvent` caller in
 *  the shipped app does. */
export function __fireTauriEvent(name: string, payload: unknown): void {
  for (const h of handlers.get(name) ?? []) h({ event: name, id: 0, payload });
}
