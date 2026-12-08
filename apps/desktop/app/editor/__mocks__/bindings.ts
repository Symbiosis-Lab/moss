// Mock for ../bindings used in test harness.
// Imported instead of the real bindings.ts when running under playwright/vite.test-harness.config.ts.
import { mockCommands } from "@symbiosis-lab/moss-ui/ui/editor/__tests__/mock-data";
export type { ParsedFrontmatter } from '@symbiosis-lab/moss-ui';
export type { TreeNode } from '@symbiosis-lab/moss-ui';

// A spec answers a command its own way by setting this before the page loads.
(globalThis as { __patchCommands?: (c: typeof mockCommands) => void }).__patchCommands?.(mockCommands);
export const commands = mockCommands as any;
// The engine client answers from the same mock (engine.ts is redirected here).
export const engine = commands;

// Re-export types (erased at runtime, resolved from real bindings)
export type { ContentSchema, JsonValue } from '../../bindings';
