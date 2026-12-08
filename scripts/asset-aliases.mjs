// Where the import aliases shared by the engine's assets and the desktop app
// point. Bundlers, test harnesses and the size ratchet all read them here.
import { createRequire } from 'node:module';
import path from 'node:path';

export const WORKSPACE_ROOT = path.resolve(import.meta.dirname, '..');

const ALIAS_DIRS = {
  '@moss-build-assets': 'crates/moss-build/src/assets',
  '@moss-syntax-src': 'packages/moss-syntax/src',
};

/** Each alias and the absolute directory it names. */
export function assetAliases(root = WORKSPACE_ROOT) {
  return Object.fromEntries(Object.entries(ALIAS_DIRS).map(([alias, dir]) => [alias, path.join(root, dir)]));
}

/** The directory of a workspace crate. */
export function crateDir(name) {
  return path.join(WORKSPACE_ROOT, 'crates', name);
}

/** The directory of a workspace package, by its npm name. */
export function packageDir(name) {
  return path.join(WORKSPACE_ROOT, 'packages', name.split('/').pop());
}

/** The modules that reach the app's IPC: every harness serves its mock in their place. */
export const IPC_MODULES = [
  path.join(WORKSPACE_ROOT, 'apps/desktop/app/bindings.ts'),
  path.join(packageDir('@symbiosis-lab/moss-ui'), 'src/ui/engine.ts'),
];

/** The file an `@import` in `fromFile` names, or undefined when a package specifier does not resolve. */
export function resolveCssImport(fromFile, spec, root = WORKSPACE_ROOT) {
  const aliases = assetAliases(root);
  const alias = Object.keys(aliases).find((a) => spec === a || spec.startsWith(`${a}/`));
  if (alias) return path.join(aliases[alias], spec.slice(alias.length + 1));
  if (spec.startsWith('@')) {
    try {
      return createRequire(fromFile).resolve(spec);
    } catch {
      return undefined;
    }
  }
  return path.resolve(path.dirname(fromFile), spec);
}
