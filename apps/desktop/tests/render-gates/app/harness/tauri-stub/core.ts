/**
 * Stub for `@tauri-apps/api/core`, the IPC boundary, for a shipped surface shown
 * in a browser page: a render gate's harness, or the docs' live window. A command
 * is answered only by a handler the page registers with `answer()`; any other
 * refuses, so nothing pretends to have worked, and each refusal reaches the
 * listeners `onRefusal()` registered before the caller sees it.
 */
type Handler = (args: Record<string, unknown>) => unknown;
const handlers = new Map<string, Handler>();
const refusalListeners = new Set<(cmd: string) => void>();

export class Refusal extends Error {}

export function answer(cmd: string, handler: Handler): void {
  handlers.set(cmd, handler);
}

export function onRefusal(listener: (cmd: string) => void): void {
  refusalListeners.add(listener);
}

export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const handler = handlers.get(cmd);
  if (!handler) {
    for (const listener of refusalListeners) listener(cmd);
    throw new Refusal(cmd);
  }
  return handler(args) as T;
}

export class Channel<T = unknown> {
  onmessage: (message: T) => void = () => {};
}
