/**
 * Stub for `@tauri-apps/api/core`, the IPC boundary, for a shipped surface shown
 * in a browser page: a render gate's harness, or the docs' live window. A command
 * is answered only by a handler the page registers with `answer()`; any other
 * refuses, so nothing pretends to have worked, and each refusal reaches the
 * listeners `onRefusal()` registered before the caller sees it.
 */
type Handler = (args: Record<string, unknown>) => unknown;
const handlers = new Map<string, Handler>();
const refusalListeners = new Set<(refusal: Refusal) => void>();

/** What a refused command would have done in the app, so the page can say what it needs. */
export const REFUSAL_KINDS = ['in-app', 'publish', 'send', 'sign-in', 'dialog', 'open-external'] as const;
export type RefusalKind = (typeof REFUSAL_KINDS)[number];
const kinds = new Map<string, RefusalKind>();

export class Refusal extends Error {
  constructor(readonly cmd: string, readonly kind: RefusalKind) {
    super(cmd);
  }
}

export function answer(cmd: string, handler: Handler): void {
  handlers.set(cmd, handler);
}

/** Names what `cmd` would do; a command never named refuses as `in-app`. */
export function refuse(cmd: string, kind: RefusalKind): void {
  kinds.set(cmd, kind);
}

export function onRefusal(listener: (refusal: Refusal) => void): void {
  refusalListeners.add(listener);
}

export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const handler = handlers.get(cmd);
  if (!handler) return refuseNow(cmd, kinds.get(cmd) ?? 'in-app');
  return handler(args) as T;
}

/** Refuse from inside a handler that answers only some calls: the listeners hear it, then the caller. */
export function refuseNow(cmd: string, kind: RefusalKind): never {
  const refusal = new Refusal(cmd, kind);
  for (const listener of refusalListeners) listener(refusal);
  throw refusal;
}

export class Channel<T = unknown> {
  onmessage: (message: T) => void = () => {};
}
