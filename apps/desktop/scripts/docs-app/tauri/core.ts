// `@tauri-apps/api/core` for a shipped surface shown in a browser. A command is answered only by
// a handler the surface registers: everything else refuses, so nothing pretends to have worked.
type Handler = (args: Record<string, unknown>) => unknown;
const handlers = new Map<string, Handler>();

export class Refusal extends Error {}

export function answer(cmd: string, handler: Handler): void {
  handlers.set(cmd, handler);
}

export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const handler = handlers.get(cmd);
  if (!handler) throw new Refusal(cmd);
  return handler(args) as T;
}

export class Channel<T = unknown> {
  onmessage: (message: T) => void = () => {};
}
