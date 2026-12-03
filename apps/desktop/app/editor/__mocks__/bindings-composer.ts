// Mock bindings for the email composer visual harness.
// Reads commands from window.__composerHarnessCommands (set by composer-harness.html
// inline script BEFORE this module is imported).
// Re-exports the same types as the real bindings so TS imports resolve.

export const commands = (window as any).__composerHarnessCommands as any;
export const engine = commands;

// Re-export types (erased at runtime)
export type {
  ContentSchema,
  JsonValue,
  EmailAudience,
  Subscriber,
  SendArticleArgs,
  SendResult,
  Draft,
} from '../../bindings';
export type { ParsedFrontmatter } from '@symbiosis-lab/moss-ui';
export type { TreeNode } from '@symbiosis-lab/moss-ui';
