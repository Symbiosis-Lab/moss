/**
 * Frontend dependency rules — THIS FILE IS THE FRONTEND ARCHITECTURE DOC for agents.
 * Import direction is enforced here rather than with ESLint.
 *
 * Two sections:
 *   INTERIM                          — armed over TODAY's paths. Known debt lives in
 *                                      scripts/depcruise-baseline.json (shrink-only,
 *                                      fail-on-stale — see scripts/check-depcruise.mjs).
 *                                      The frontend restructure is done when this section
 *                                      is empty.
 *   TARGET MATRIX (first-touch)      — from/to paths that don't exist yet (shell/, shared/,
 *                                      platform/, editor/{tree,cm,chips}/, bridge/protocol.ts).
 *                                      They match nothing until a dir is created; creating it
 *                                      activates its row. Both layouts coexist legally during
 *                                      the hybrid period.
 *
 * Gate: scripts/check-depcruise.mjs, run by the pre-commit hook.
 * Never `depcruise` bare — the
 * wrapper owns baseline semantics. Violations are never silenced in-code; fix, or (for moves
 * ONLY, never new code) shrink the baseline.
 */

module.exports = {
  forbidden: [
    /* ================= INTERIM ================= */
    {
      // (a) bindings.ts/@tauri-apps importer allowlist. The allowlist IS the baseline file —
      // generated from reality, shrink-only. platform/ (the target seam) is pre-exempted:
      // on first touch it becomes the ONLY legal importer and this row moves to the matrix.
      name: "interim-bindings-tauri-importers",
      comment:
        "Only baselined files may import bindings.ts or @tauri-apps/*. New code goes through " +
        "the platform seam (app/platform/ once it exists). Retires into " +
        "target-only-platform-imports-tauri once platform/ exists.",
      severity: "error",
      from: { path: "^(app|design-system|site)/", pathNot: ["^app/platform/"] },
      to: { path: ["^app/bindings\\.ts$", "node_modules/@tauri-apps/"] },
    },
    {
      // (b) bridge/ and site/ ship into served pages / the preview iframe — they must never
      // pull app-shell code (bundle bloat + reversed ownership).
      name: "interim-bridge-site-no-app",
      comment: "bridge and site import NOTHING from app.",
      severity: "error",
      from: { path: "^(bridge|site)/" },
      to: { path: "^app/" },
    },
    {
      // (c) editor webview must not reach into shell-side runtime (editor↛app
      // reach-in). Dirs the restructure resolves into shared/ (components, ui, utils, lib, i18n,
      // constants, types, context) are deliberately NOT banned yet.
      name: "interim-editor-no-shell-reach-in",
      comment: "app/editor must not import shell-side runtime modules.",
      severity: "error",
      from: { path: "^app/editor/" },
      to: {
        path: [
          "^app/(preview|launcher|panel-view|settings|workflows|feedback|identity)/",
          "^app/(app|main|app-hooks|divider|window-drag|recent-folders|login-failure-overlay|latest-wins-sender|sentry-init|plugin-runtime)\\.ts$",
        ],
      },
    },
    {
      // (d) no cycles anywhere in .
      name: "interim-no-circular",
      comment: "No circular dependencies.",
      severity: "error",
      from: { path: "^(app|design-system|site)/" },
      to: { circular: true },
    },
    {
      // (e) no orphans (files nothing imports and that import nothing — dead or unwired).
      name: "interim-no-orphans",
      comment: "Orphan modules are dead code or an unwired entry point. Delete or wire up.",
      severity: "error",
      from: { orphan: true, path: "^(app|design-system|site)/", pathNot: ["\\.d\\.ts$"] },
      to: {},
    },

    /* ============ TARGET MATRIX (activate on first touch) ============ */
    {
      // shared/ is PURE: no Tauri globals, no seam.
      name: "target-shared-is-pure",
      comment: "app/shared imports no @tauri-apps, bindings, or platform/.",
      severity: "error",
      from: { path: "^app/shared/" },
      to: {
        path: [
          "node_modules/@tauri-apps/",
          "^app/bindings\\.ts$",
          "^app/platform/",
        ],
      },
    },
    {
      // The VS Code webview bundles editor/cm/ too, so it reaches no desktop host code;
      // cm-editor.ts injects what the desktop provides.
      name: "target-editor-cm-is-host-free",
      severity: "error",
      from: { path: "^app/editor/cm/", pathNot: ["/__tests__/"] },
      to: {
        path: [
          "node_modules/@tauri-apps/",
          "^app/bindings\\.ts$",
          "^app/platform/",
        ],
      },
    },
    {
      // Editor and shell are separate webview bundles; they share code only via shared/ +
      // platform/. (Target counterpart of interim-editor-no-shell-reach-in.)
      name: "target-editor-no-shell",
      severity: "error",
      from: { path: "^app/editor/" },
      to: { path: "^app/shell/" },
    },
    {
      // settings/ is composition-only; it deep-imports a workflow ONLY via that workflow's
      // settings-section.ts: workflows own their settings renderers.
      name: "target-settings-via-settings-section",
      severity: "error",
      from: { path: "^app/shell/settings/" },
      to: { path: "^app/shell/workflows/", pathNot: ["settings-section\\.ts$"] },
    },
    {
      // App code imports bridge ONLY via protocol.ts (the message SSOT), and only its types.
      name: "target-app-bridge-only-protocol",
      severity: "error",
      from: { path: "^app/" },
      to: { path: "^bridge/", pathNot: ["^bridge/protocol\\.ts$"] },
    },
    {
      // The documented types-only exception: protocol.ts may be imported from app/ as types
      // ONLY (import type ...). A runtime import couples the shell bundle to bridge internals.
      name: "target-protocol-types-only",
      severity: "error",
      from: { path: "^app/" },
      to: { path: "^bridge/protocol\\.ts$", dependencyTypesNot: ["type-only"] },
    },
    {
      // protocol.ts is the message SSOT and imports NOTHING.
      name: "target-protocol-imports-nothing",
      severity: "error",
      from: { path: "^bridge/protocol\\.ts$" },
      to: { path: "." },
    },
    {
      // Entry/API-file-only deep-import bans for the editor subunits.
      // Convention: each subunit's public surface is its index.ts.
      name: "target-editor-tree-entry-only",
      severity: "error",
      from: { path: "^(app|design-system|site)/", pathNot: ["^app/editor/tree/"] },
      to: { path: "^app/editor/tree/", pathNot: ["^app/editor/tree/index\\.ts$"] },
    },
    {
      name: "target-editor-cm-entry-only",
      severity: "error",
      from: { path: "^(app|design-system|site)/", pathNot: ["^app/editor/cm/"] },
      to: { path: "^app/editor/cm/", pathNot: ["^app/editor/cm/index\\.ts$"] },
    },
    {
      name: "target-editor-chips-entry-only",
      severity: "error",
      from: { path: "^(app|design-system|site)/", pathNot: ["^app/editor/chips/"] },
      to: { path: "^app/editor/chips/", pathNot: ["^app/editor/chips/index\\.ts$"] },
    },
  ],
  options: {
    doNotFollow: { path: "node_modules" },
    // Tests/mocks are out of scope: rules govern shipped import structure.
    exclude: {
      path: [
        // vite's dev cache lives at node_modules/.vite — never source. (A bare
        // "node_modules" here would also delete resolved @tauri-apps endpoints from the
        // graph and silently disarm interim-bindings-tauri-importers; keep it anchored.)
        "^node_modules/\\.vite/",
        "__tests__",
        "__mocks__",
        "\\.(test|spec)\\.[cm]?[jt]s$",
        "test-setup[^/]*\\.ts$",
        // Our own ambient declarations are not source. Anchored away from
        // node_modules on purpose: every @tauri-apps/plugin-* package lists
        // "types" FIRST in its exports map (@tauri-apps/api lists "import"
        // first), so those resolve to dist-js/index.d.ts, and a bare
        // \.d\.ts$ deleted the endpoint — silently disarming
        // interim-bindings-tauri-importers for every plugin-* import.
        "^(?!node_modules/).*\\.d\\.ts$",
      ],
    },
    // Record pre-compilation (type-only) deps so `import type` edges are governed too;
    // target-protocol-types-only relies on the type-only dependencyType.
    tsPreCompilationDeps: true,
    // Keep symlinked-package paths as node_modules/<pkg>/… — pnpm realpaths are
    // version-keyed .pnpm/… strings that would churn the baseline on every bump.
    preserveSymlinks: true,
    tsConfig: { fileName: "tsconfig.json" },
    enhancedResolveOptions: {
      exportsFields: ["exports"],
      // No "types" here. Every @tauri-apps/plugin-* package lists "types" FIRST
      // in its exports map, and enhanced-resolve honours the map's own key
      // order — so including it resolved those packages to dist-js/index.d.ts
      // instead of index.js. @tauri-apps/api lists "import" first, which is
      // why it was the only one the graph ever saw.
      conditionNames: ["import", "require", "node", "default"],
      mainFields: ["module", "main", "types", "typings"],
    },
  },
};
