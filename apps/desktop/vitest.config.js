import os from 'node:os'
import { defineConfig } from 'vitest/config'
import { CM_PEERS, resolveCmPeerAliases } from './scripts/esbuild-cm-peers.mjs'
import { searchForWorkspaceRoot } from 'vite'

/**
 * Test files that never touch the DOM.
 *
 * Every entry was verified two ways before landing here: it passes with
 * `--environment node` (so nothing in its import graph reaches for a browser
 * global), AND its source never names one (`document`, `window`,
 * `HTMLElement`, `querySelector`, …) — the second check is what stops a test
 * from joining this lane because it passed for the wrong reason.
 *
 * Why bother: standing up a jsdom instance per file is the single largest cost
 * in the suite (`environment` was 134s of the 302-file run). These files paid
 * that and used none of it. Running them in a plain `node` environment with
 * `isolate: false` — safe precisely because they hold no DOM state to leak —
 * takes them from 47.5s to 7.5s standalone.
 *
 * THE DEFAULT IS jsdom. A new test file lands in the `dom` project unless
 * someone adds it here deliberately. Do not append to this list from a hunch:
 * run the file under `--environment node` first. If it fails, it belongs in
 * `dom`, and that is fine — most files do.
 *
 * `isolate: false` applies to THIS LIST ONLY. It is not a suite-wide option:
 * 46 of the jsdom files leak global state between each other, and untangling
 * that is a project, not a config flag.
 */
const NODE_ENV_TESTS = [
  "app/__tests__/app-hooks-coordinator.test.ts",
  "app/__tests__/css-coverage.test.ts",
  "app/__tests__/sentry-init.test.ts",
  "app/settings/__tests__/attachment-placement.test.ts",
  "app/settings/sections/__tests__/analytics-events.test.ts",
  "app/settings/sections/__tests__/domain-flow-state.test.ts",
  "app/settings/sections/deployment/__tests__/caption.test.ts",
  "app/settings/sections/deployment/__tests__/combo-search-controller.test.ts",
  "app/settings/sections/deployment/__tests__/deployment-tab-dot.test.ts",
  "app/settings/sections/deployment/__tests__/setup-headline.test.ts",
  "app/settings/sections/deployment/__tests__/snapshot-derivations.test.ts",
  "app/workflows/deploy/__tests__/onionpress-name-validation.test.ts",
  "app/workflows/email/__tests__/audience-display.test.ts",
  "app/workflows/email/__tests__/channel-icon-toggle.test.ts",
  "app/workflows/email/__tests__/composer-context.test.ts",
  "app/workflows/email/__tests__/normalize-send-mode.test.ts",
  "app/workflows/email/__tests__/preview-count-band.test.ts",
  "scripts/__tests__/with-cargo.test.js",
  "scripts/__tests__/check-seta-routes.test.js",
  "scripts/__tests__/release-hold.test.js",
  "scripts/__tests__/pre-release-check.test.js",
  "scripts/bench/__tests__/lib.test.js",
  "scripts/__tests__/moss-claude-identity.test.js",
  "scripts/__tests__/release-profile.test.js",
  "scripts/__tests__/moss-ui-peers.test.js",
  "scripts/e2e/passkey-probe.test.cjs",
]

const SHARED_EXCLUDE = [
  'node_modules/**',
  // Playwright lives in ONE root. Vitest's default include
  // matches `**/*.spec.*`, so this single entry is what keeps `@playwright/test`
  // specs out of the jsdom runner — it replaced 11 per-path excludes. Put new
  // render gates under tests/render-gates/ and nothing here needs to change.
  'tests/render-gates/**',
  'tests/e2e/**',  // WebdriverIO/Cucumber suite + CLI tests (own vitest config)
  // target/ holds cloned trees whose tests are not this package's.
  'target/**',
  '.worktrees/**',  // Exclude worktree directories (they have their own node_modules)
  '.claude/worktrees/**',  // Exclude Claude Code worktree directories
  // node:test files, run by the package's own `npm test`; vitest finds no suite in them.
  '../../packages/vscode-moss/test/**',
  'plugins/**',  // Exclude plugins (has its own tests)
  '../../packages/vscode-moss/**',  // node:test suites, run by the package's own `test` script
  'tauri-plugin-mcp/**',  // Exclude symlinked tauri-plugin-mcp (has its own tests)
]

const UI_SETUP = ['./node_modules/@symbiosis-lab/moss-ui/src/ui/test-setup-ui.ts']
const DESKTOP_SETUP = [...UI_SETUP, './app/platform/__tests__/test-setup-desktop.ts']
export default defineConfig({
  server: { fs: { allow: [searchForWorkspaceRoot(import.meta.dirname)] } },
  // Mirrors vite.config.js's resolve.dedupe: when moss-syntax is linked
  // to a local checkout, the package symlink resolves to a sibling-repo
  // checkout with no consuming node_modules above it, so these peers can
  // otherwise resolve to a second copy — breaking CM6 instanceof checks
  // ("multiple instances of @codemirror/state are loaded") the moment any
  // editor test constructs a real EditorState/EditorView.
  resolve: {
    dedupe: CM_PEERS,
    alias: resolveCmPeerAliases(),
  },
  test: {
    server: {
      deps: {
        // dedupe alone isn't enough: Vitest's default externalize-anything-
        // under-node_modules fast path skips Vite's resolver entirely for a
        // package it decides is "external" by path shape, and moss-syntax's
        // real path (once its node_modules symlink resolves) sits outside
        // node_modules altogether, in the linked workspace package. Externalized,
        // its own imports of "@codemirror/state" are resolved by plain Node
        // ESM starting from THAT package's node_modules — reintroducing the
        // duplicate instance dedupe exists to prevent. Forcing it inline
        // routes it through Vite's resolver instead, where dedupe applies.
        // moss-ui for the same reason, and because its modules hold state the
        // UI shares (the host record, the log): one module per file, not two.
        inline: [/@codemirror\//, /@lezer\//, /\/codemirror\//, /@symbiosis-lab\/moss-syntax/, /@symbiosis-lab\/moss-ui/],
      },
    },
    globals: true,
    // Uncapped, vitest forks one jsdom worker per core (~2GB each) — if the orchestrator dies without reaping, the
    // orphans swap-storm the machine. min() keeps CI
    // (4-core runners) at its current worker count.
    maxWorkers: Math.min(8, os.availableParallelism()),
    poolOptions: {
      forks: {
        // Kill a runaway/leaking worker fast instead of letting it grow to
        // the default ~4GB heap and drag the whole machine into swap.
        execArgv: ['--max-old-space-size=3072'],
      },
    },
    exclude: SHARED_EXCLUDE,
    projects: [
      {
        extends: true,
        test: {
          name: 'node',
          environment: 'node',
          include: NODE_ENV_TESTS,
          exclude: SHARED_EXCLUDE,
          setupFiles: DESKTOP_SETUP,
          isolate: false,
        },
      },
      {
        extends: true,
        test: {
          name: 'dom',
          environment: 'jsdom',
          // Everything else — this is the default lane for any new desktop test file.
          exclude: [...SHARED_EXCLUDE, ...NODE_ENV_TESTS],
          setupFiles: DESKTOP_SETUP,
        },
      },
    ],
    coverage: {
      provider: 'v8',
      reporter: ['text', 'json', 'html', 'lcov'],
      reportsDirectory: './coverage/frontend',
      exclude: [
        'node_modules/**',
        '../../crates/moss-desktop/target/**',
        // Build output and nested checkouts: a whole checkout
        // under target/ holds bundles that exhaust the heap.
        'target/**',
        '.worktrees/**',
        '.claude/**',
        'dist/**',
        'coverage/**',
        '**/*.test.ts',
        '**/__tests__/**',
        'vitest.config.js',
      ]
    }
  }
})
