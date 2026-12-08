/**
 * Unwraps `commands.deploySite()`'s result into an `OnionDeployOutcome` —
 * shared by `deploy-handler.ts`'s `buildOnionPressCommands()` and
 * `deployment.ts`'s claim-only `buildOnionPressCommandsForClaim()`, which
 * otherwise carried byte-identical copies of this unwrap.
 *
 * `DeploySiteResultShape` is a hand-narrowed, structural echo of bindings.ts's
 * generated `Result<DeploySiteResult, string>` — not an import of it. This
 * file has no consumer that needs `UIUtils`/`app.ts`, so it deliberately
 * skips `../../bindings` too: `interim-bindings-tauri-importers`
 * (`.dependency-cruiser.cjs`) is shrink-only and governs type-only edges as
 * well as value ones (`tsPreCompilationDeps: true`), so even a `import type`
 * from bindings.ts here would be a NEW violation, not a baselined one. Both
 * call sites already import the real bindings types and pass their
 * `commands.deploySite()` result in directly; TS's structural typing checks
 * that assignment against the shape below without this file ever naming the
 * generated type.
 */
import type { OnionDeployOutcome } from "./onionpress-commands";

interface DeploySiteResultShape {
  status: "ok" | "error";
  error?: string;
  data?: {
    result:
      | { status: "completed"; result: { success: boolean; message?: string | null; deployment?: { url: string } | null } }
      | { status: "no_plugin"; message: string };
  };
}

export function unwrapDeploySiteResultForOnionPress(
  res: DeploySiteResultShape,
): OnionDeployOutcome {
  if (res.status === "error" || !res.data) {
    return { ok: false, url: null, message: res.error ?? null };
  }
  // `receipt` (the DeploySiteResult wrapper) is unused here —
  // OnionDeployOutcome carries no receipt field.
  const { result } = res.data;
  if (result.status === "completed") {
    const { success, message, deployment } = result.result;
    return { ok: success, url: deployment?.url ?? null, message: message ?? null };
  }
  // no_plugin — the onionpress target wasn't wired; surface the message.
  return { ok: false, url: null, message: result.message };
}
