import { assetAliases } from '../../../scripts/asset-aliases.mjs';

/** The aliases the app's own stylesheets `@import` by. A harness that serves one without them answers it with a 500. */
export const assetAliasList = Object.entries(assetAliases())
  .filter(([, dir]) => dir)
  .map(([find, replacement]) => ({ find, replacement: replacement as string }));
