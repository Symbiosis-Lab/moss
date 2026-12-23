/**
 * Render-gate specs and the Playwright and Vite configs run in plain Node, not Vite:
 * Node's type stripping refuses `.ts` under node_modules, and @symbiosis-lab/moss-ui
 * ships its TypeScript source. A file that reaches such a module breaks at load, with
 * an error naming the package file rather than the file that reached it, and only at
 * a real pin: in link mode the package's real path lies outside node_modules.
 *
 * A cruise of its own because Node drops `import type`, so type-only edges must not
 * count here, while the main config records them (tsPreCompilationDeps) for its own rules.
 * Run by scripts/check-depcruise.mjs.
 */
const { options } = require("./.dependency-cruiser.cjs");

module.exports = {
  forbidden: [
    {
      name: "node-run-file-loads-no-package-ts",
      comment:
        "A file Node runs itself must not reach TypeScript under node_modules: Node cannot load it. " +
        "Load such modules through scripts/node-bundle.mjs.",
      severity: "error",
      from: { path: "^(?:tests/render-gates/.+\\.spec\\.ts|playwright/[^/]+\\.config\\.ts|vite\\.config\\.js)$" },
      to: { path: "node_modules/.+\\.ts$", pathNot: ["\\.d\\.ts$"], reachable: true },
    },
  ],
  options: {
    ...options,
    tsPreCompilationDeps: false,
    exclude: { path: ["^node_modules/\\.vite/", "^(?!node_modules/).*\\.d\\.ts$"] },
  },
};
