/**
 * The platform seam for Tauri events.
 *
 * The event counterpart of `invoke.ts` — `bindings.ts` is generated to import
 * the event API from here (`import * as … from "./platform/listen"`), and
 * hand-written `listen`/`emit` call sites migrate onto it too. One choke point
 * for every event subscription and emission in the app frontend.
 *
 *   - **In the Tauri desktop shell:** a perfect passthrough to
 *     `@tauri-apps/api/event`. Zero behaviour change.
 *   - **In a plain browser (no Tauri):** one Server-Sent Events stream from the
 *     HTTP carrier, `GET /__moss/events`, demultiplexed by event name below.
 *
 * `emit`/`emitTo` are no-ops in a browser. What the UI's parts say to each
 * other belongs on the host record's bus (`host.ts`), which is one page's bus
 * in a browser and this module's Tauri events in the desktop, where the shell,
 * the preview and the editor are separate webviews.
 *
 * Types (`Event`, `EventCallback`, `UnlistenFn`, `EventName`, `Options`, …) are
 * re-exported unchanged so `TAURI_API_EVENT.EventCallback<T>` in generated
 * bindings — and `import { type UnlistenFn }` at call sites — resolve here.
 *
 * ## Why `fetch`, not `EventSource`
 *
 * The stream is token-gated (its events describe the vault), and `EventSource`
 * cannot set a request header. The usual workaround is the query string, which
 * would write the token into every access log — so this reads the response body
 * as a stream and parses SSE framing by hand. That is about thirty lines, and
 * it also buys a real `AbortController` for teardown.
 */

import {
  listen as tauriListen,
  once as tauriOnce,
  emit as tauriEmit,
  emitTo as tauriEmitTo,
  type Event as TauriEvent,
  type EventCallback,
  type EventName,
  type EventTarget,
  type Options,
  type UnlistenFn,
} from "@tauri-apps/api/event";
import { carrierToken } from "./invoke";

// Re-export the full type + value surface; the explicit function exports below
// shadow the star re-export for `listen`/`once`/`emit`/`emitTo` (a local named
// export wins over `export *` for the same name).
export * from "@tauri-apps/api/event";

import { inTauri } from "./in-tauri";

const NOOP_UNLISTEN: UnlistenFn = () => {};

export function listen<T>(
  event: EventName,
  handler: EventCallback<T>,
  options?: Options,
): Promise<UnlistenFn> {
  if (inTauri()) return tauriListen<T>(event, handler, options);
  return Promise.resolve(subscribe(event, handler as EventCallback<unknown>));
}

export function once<T>(
  event: EventName,
  handler: EventCallback<T>,
  options?: Options,
): Promise<UnlistenFn> {
  if (inTauri()) return tauriOnce<T>(event, handler, options);
  const unlisten = subscribe(event, ((e) => {
    unlisten();
    (handler as EventCallback<unknown>)(e);
  }) as EventCallback<unknown>);
  return Promise.resolve(unlisten);
}

export function emit<T>(event: string, payload?: T): Promise<void> {
  if (inTauri()) return tauriEmit<T>(event, payload);
  console.debug(`[platform/listen] emit '${event}': a browser tab has no second webview to reach`);
  return Promise.resolve();
}

export function emitTo<T>(
  target: EventTarget | string,
  event: string,
  payload?: T,
): Promise<void> {
  if (inTauri()) return tauriEmitTo<T>(target, event, payload);
  console.debug(`[platform/listen] emitTo '${event}': a browser tab has no second webview to reach`);
  return Promise.resolve();
}

// ── Browser SSE carrier ──────────────────────────────────────────────────────

/**
 * Handlers by event name. The stream carries every name on one connection —
 * the frame is `{name, payload}` — so this is the demultiplexer, and it is also
 * what decides whether a connection is wanted at all: empty means nobody is
 * listening, so the stream is closed.
 */
const handlers = new Map<string, Set<EventCallback<unknown>>>();

let connection: AbortController | null = null;
/** Monotonic, mirroring Tauri's per-delivery event id. Only its uniqueness matters. */
let nextEventId = 1;

function subscribe(event: EventName, handler: EventCallback<unknown>): UnlistenFn {
  let set = handlers.get(event);
  if (!set) {
    set = new Set();
    handlers.set(event, set);
  }
  set.add(handler);
  ensureConnected();

  let released = false;
  return () => {
    if (released) return;
    released = true;
    const live = handlers.get(event);
    if (!live) return;
    live.delete(handler);
    if (live.size === 0) handlers.delete(event);
    if (handlers.size === 0) {
      connection?.abort();
      connection = null;
    }
  };
}

function dispatch(name: string, payload: unknown): void {
  const set = handlers.get(name);
  if (!set) return;
  const delivery: TauriEvent<unknown> = { event: name as EventName, id: nextEventId++, payload };
  // Copied first: a handler is allowed to unlisten itself (that is what `once`
  // does), and mutating the set mid-iteration would skip its neighbour.
  for (const h of [...set]) {
    try {
      h(delivery);
    } catch (e) {
      console.error(`[platform/listen] handler for '${name}' threw`, e);
    }
  }
}

function ensureConnected(): void {
  if (connection) return;
  const controller = new AbortController();
  connection = controller;
  void runConnection(controller);
}

/**
 * Hold the stream open, reconnecting until every listener has gone away.
 *
 * A dropped connection is expected rather than exceptional — moss restarts its
 * preview server on some transitions — so this retries with a backoff instead
 * of surfacing an error. It gives up only when the controller was aborted,
 * which happens on the last unlisten.
 */
async function runConnection(controller: AbortController): Promise<void> {
  let backoffMs = 250;
  while (!controller.signal.aborted) {
    try {
      const token = await carrierToken();
      const headers: Record<string, string> = { Accept: "text/event-stream" };
      if (token) headers["X-Moss-Token"] = token;
      const res = await fetch("/__moss/events", {
        method: "GET",
        headers,
        credentials: "same-origin",
        signal: controller.signal,
      });
      if (!res.ok || !res.body) {
        throw new Error(`moss event stream refused (${res.status})`);
      }
      backoffMs = 250;
      await readFrames(res.body.getReader());
    } catch (e) {
      if (controller.signal.aborted) return;
      console.warn("[platform/listen] event stream dropped; retrying", e);
    }
    if (controller.signal.aborted) return;
    await new Promise((r) => setTimeout(r, backoffMs));
    backoffMs = Math.min(backoffMs * 2, 5_000);
  }
}

/**
 * Parse SSE framing off a byte stream: records separated by a blank line, and
 * within a record the `data:` lines concatenated with newlines (RFC-defined —
 * moss sends single-line JSON, but a payload with an embedded newline would
 * otherwise silently truncate). Everything else — `event:`, `id:`, `retry:`,
 * and the `:` keep-alive comments axum sends — is ignored on purpose.
 */
async function readFrames(reader: ReadableStreamDefaultReader<Uint8Array>): Promise<void> {
  const decoder = new TextDecoder();
  let buffer = "";
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    buffer += decoder.decode(value, { stream: true });
    let split: number;
    while ((split = buffer.indexOf("\n\n")) !== -1) {
      const record = buffer.slice(0, split);
      buffer = buffer.slice(split + 2);
      const data = record
        .split("\n")
        .filter((line) => line.startsWith("data:"))
        .map((line) => line.slice(5).replace(/^ /, ""))
        .join("\n");
      if (!data) continue;
      try {
        const frame = JSON.parse(data) as { name?: string; payload?: unknown };
        if (typeof frame.name === "string") dispatch(frame.name, frame.payload);
      } catch (e) {
        console.error("[platform/listen] unparseable event frame", e);
      }
    }
  }
}
