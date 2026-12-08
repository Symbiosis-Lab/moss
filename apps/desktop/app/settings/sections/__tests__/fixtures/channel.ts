import type { AvailablePlugin } from '../../../../bindings';

/**
 * One catalog row, built rather than cast.
 *
 * The three suites that render a row each grew their own literal ending in
 * `as AvailablePlugin`, and the cast is what let a change to the row's shape
 * reach review with `bindings.ts` un-regenerated: three fixtures asserted a
 * shape the seam no longer had, and none of them failed. Returning a genuine
 * `AvailablePlugin` puts that drift back where it belongs — a compile error,
 * in one file.
 */
export function channel(overrides: Partial<AvailablePlugin> = {}): AvailablePlugin {
  return {
    id: 'matters',
    version: '1.0.0',
    description: '',
    icon_url: null,
    capabilities: ['syndicate'],
    contributions: ['channel'],
    installed: true,
    source: 'plugin',
    requires_stack: false,
    preview: false,
    refusal: null,
    ...overrides,
  };
}
