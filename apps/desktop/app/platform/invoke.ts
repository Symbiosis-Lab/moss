/**
 * The one indirection every command call goes through; `bindings.ts` is
 * generated to import `invoke`/`Channel` from here. In the desktop shell it is
 * a passthrough to `@tauri-apps/api/core`. In a plain browser it posts to the
 * preview server's HTTP carrier, on the route for the command's tier in the
 * engine's own contract (`@symbiosis-lab/moss-ui`).
 */

import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { engineTier, type EngineTier } from "@symbiosis-lab/moss-ui";

// `Channel` is re-exported straight from Tauri so `new Channel<T>()` in
// generated bindings is byte-for-byte the desktop behaviour. Streaming over the
// browser carrier (SSE) is a deferred transport slice; in a plain browser a
// Channel-bearing command is simply not yet supported (see listen.ts).
export { Channel } from "@tauri-apps/api/core";

import { inTauri } from "./in-tauri";

/**
 * The single command indirection. In Tauri this is `@tauri-apps/api/core`'s
 * `invoke`, unchanged. In a browser it routes to the HTTP carrier.
 */
export function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri()) {
    return tauriInvoke<T>(cmd, args);
  }
  return httpInvoke<T>(cmd, args);
}

// ── Browser HTTP carrier path ─────────────────────────────────────────────────

/**
 * The per-session carrier token, read from the one place a browser tab can
 * get it: an injected global `window.__MOSS_HTTP_TOKEN__` (what the loopback
 * editor shell plants, or a Playwright harness standing in for it). A browser
 * tab cannot read the local token file (in this computer's folder record) —
 * `fetch('file://…')` is blocked, and that is deliberate (see
 * `carrier_token.rs`) — and there is no same-origin endpoint that serves it
 * either, since that would hand the token to any same-origin script and
 * defeat the file gate.
 */
// Exported for `listen.ts`, whose SSE subscription is gated on the same token:
// one source, so the two carriers cannot disagree about where it comes from.
export async function carrierToken(): Promise<string | null> {
  return (globalThis as { __MOSS_HTTP_TOKEN__?: string }).__MOSS_HTTP_TOKEN__ ?? null;
}

/**
 * A command the browser cannot reach. Thrown as a string, not an Error: the
 * generated bindings re-throw an Error but turn anything else into
 * `{ status: "error" }`, the branch call sites handle. Logged as an error,
 * since no request shows it: a browser boot that calls one fails the carrier gates.
 */
function unavailable(cmd: string, why: string): never {
  const msg = `moss command '${cmd}' is not available over the preview carrier (${why})`;
  console.error(msg);
  throw msg;
}

const ROUTE: Record<EngineTier, string> = {
  public_read: "/__moss/invoke/",
  session_read: "/__moss/read/",
  write: "/__moss/mutate/",
};

async function httpInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const tier = engineTier(cmd);
  if (!tier) unavailable(cmd, "the engine does not serve it");
  const path = ROUTE[tier] + cmd;
  const tokenGated = tier !== "public_read";
  const headers: Record<string, string> = { "Content-Type": "application/json" };
  if (tokenGated) {
    const token = await carrierToken();
    if (!token) {
      throw new Error(`moss: no session token injected; cannot call ${cmd} in this browser context.`);
    }
    headers["X-Moss-Token"] = token;
  }

  const res = await fetch(path, {
    method: "POST",
    headers,
    body: JSON.stringify(args ?? {}),
  });

  if (res.ok) {
    // 200 → JSON result. A command returning `()` yields an empty body.
    const text = await res.text();
    return (text ? JSON.parse(text) : undefined) as T;
  }

  if (res.status === 401 && tokenGated) {
    // The injected token is stale: the server restarted and minted another.
    throw new Error(`moss: cannot authenticate ${cmd}; the session token was refused (reload the page).`);
  }

  // Translate the carrier's status back into `invoke`'s throw contract: the
  // command's own `Err(String)` (500) surfaces as that string, matching what
  // the Tauri IPC reject would throw; other statuses surface as an Error.
  let detail = "";
  try {
    const body = await res.json();
    detail = typeof body?.error === "string" ? body.error : JSON.stringify(body);
  } catch {
    detail = await res.text().catch(() => "");
  }
  if (res.status === 500 && detail) {
    // Mirror Tauri: the command's Err string is thrown directly.
    throw detail;
  }
  // The bundled contract names a command this server does not: they are
  // different versions.
  if (res.status === 404) unavailable(cmd, "404");
  throw new Error(`moss command '${cmd}' failed (${res.status}): ${detail}`);
}
