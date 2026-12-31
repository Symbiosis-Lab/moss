/**
 * Stub for `@tauri-apps/api/core`, the IPC boundary, for a shipped surface shown
 * in a browser page: a render gate's harness, or the docs' live window. A command
 * is answered only by a handler the page registers with `answer()`; any other
 * refuses, so nothing pretends to have worked, and each refusal reaches the
 * listeners `onRefusal()` registered before the caller sees it.
 */
import type { RefusalKind } from '../../../../../../../packages/moss-ui/src/demo/refuse';

type Handler = (args: Record<string, unknown>) => unknown;
const handlers = new Map<string, Handler>();
const refusalListeners = new Set<(refusal: Refusal) => void>();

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
  if (!handler) {
    const refusal = new Refusal(cmd, kinds.get(cmd) ?? 'in-app');
    for (const listener of refusalListeners) listener(refusal);
    throw refusal;
  }
  return handler(args) as T;
}

export class Channel<T = unknown> {
  onmessage: (message: T) => void = () => {};
}
