/**
 * Onboarding-harness mock for `../bindings`. Resolved by
 * `playwright/vite.onboarding-harness.config.ts` when editor modules import
 * `../bindings` from inside the harness Vite root.
 *
 * Unlike the folder-mode mock (which uses a single MOCK_TREE), this
 * mock delegates every command call to `window.__mockBindings.commands`
 * — a Proxy installed by the harness HTML so the harness can configure
 * per-test behavior (scrape success/failure, filesystem contents) at
 * runtime without rebuilding the bundle.
 *
 * The delegation keeps the harness logic in one place
 * (`onboarding-harness.html`) so specs can read/write the harness state
 * via `window.__onbHarness.*` without round-tripping through the mock.
 *
 * Type-erased exports mirror what `folder-mode-handlers.ts` consumes
 * from real bindings.ts (Result, JsonValue, etc.).
 */

// Use `any` for `commands` — the harness assigns the Proxy after this
// module evaluates, so a typed re-export would fight the runtime dance.
export const commands = new Proxy(
  {},
  {
    get(_target, key) {
      return async (...args: unknown[]) => {
        const w = window as unknown as {
          __mockBindings?: { commands: Record<string, (...a: unknown[]) => Promise<unknown>> };
        };
        const real = w.__mockBindings?.commands?.[key as string];
        if (real) return real(...args);
        return {
          status: "error",
          error: `[onboarding-bindings mock] missing impl: ${String(key)}`,
        };
      };
    },
  },
) as unknown as Record<string, (...a: unknown[]) => Promise<unknown>>;

// The engine client answers from the same harness proxy (engine.ts is
// redirected here too).
export const engine = commands;

// Typed events (`events.dividerPointer.listen(...)`): action-panel.ts imports
// them, so the harness bundle needs the export; none ever fires here.
export const events = new Proxy(
  {},
  {
    get: () => ({
      listen: async () => () => {},
      once: async () => () => {},
      emit: async () => {},
    }),
  },
) as unknown as Record<string, { listen: (h: (e: { payload: unknown }) => void) => Promise<() => void> }>;

// Re-export the types the consumers reference. These are erased at
// runtime, so they don't need real implementations — the type names
// just need to resolve.
export type {
  ContentSchema,
  JsonValue,
} from "../../bindings";
export type { ParsedFrontmatter } from "@symbiosis-lab/moss-ui";
export type { TreeNode } from "@symbiosis-lab/moss-ui";
