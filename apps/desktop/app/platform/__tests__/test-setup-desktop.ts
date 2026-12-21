// The desktop's half of the unit-test setup, after test-setup-ui.ts: Tauri's
// globals and plugins, which jsdom lacks, and the platform seam's event mock.

import { beforeEach, vi } from 'vitest';
import { host } from '@symbiosis-lab/moss-ui/ui/host';

// Stub window.__TAURI_INTERNALS__ so that any code path reaching @tauri-apps/api
// core (e.g. `invoke`, `transformCallback`) finds a callable no-op instead of
// crashing. Real test logic mocks the higher-level `bindings.commands` it cares
// about; this stub only catches the leftovers (e.g. SetupPanel.mount() bound by
// DeploymentSection.attachSetupPanel) that aren't worth mocking per-file.
if (typeof window !== 'undefined') {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  (window as any).__TAURI_INTERNALS__ = (window as any).__TAURI_INTERNALS__ ?? {
    invoke: vi.fn().mockResolvedValue(undefined),
    transformCallback: vi.fn(() => 0),
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
  };
}

// Mock @tauri-apps/plugin-log - these functions try to call Tauri's invoke API
// which doesn't exist in the test environment
vi.mock('@tauri-apps/plugin-log', () => ({
  trace: vi.fn(),
  debug: vi.fn(),
  info: vi.fn(),
  warn: vi.fn(),
  error: vi.fn(),
  attachConsole: vi.fn().mockResolvedValue(vi.fn()),
  attachLogger: vi.fn().mockResolvedValue(vi.fn()),
}));

// Mock @tauri-apps/plugin-fs - file system operations
vi.mock('@tauri-apps/plugin-fs', () => ({
  readTextFile: vi.fn(),
  writeTextFile: vi.fn(),
  exists: vi.fn(),
  mkdir: vi.fn(),
  readDir: vi.fn(),
  remove: vi.fn(),
  rename: vi.fn(),
  copyFile: vi.fn(),
  // stat: default mock returns { isDirectory: false, isFile: true }.
  // Tests that need directory detection override this per-test with vi.mocked(stat).mockResolvedValue({ isDirectory: true, ... }).
  stat: vi.fn().mockResolvedValue({ isDirectory: false, isFile: true, isSymlink: false, size: 0, mtime: null, atime: null, birthtime: null }),
  watch: vi.fn().mockResolvedValue(vi.fn()),
  watchImmediate: vi.fn().mockResolvedValue(vi.fn()),
}));

// Mock @tauri-apps/api/path - path utilities
vi.mock('@tauri-apps/api/path', () => ({
  appDataDir: vi.fn().mockResolvedValue('/mock/app/data'),
  join: vi.fn((...parts: string[]) => parts.join('/')),
  homeDir: vi.fn().mockResolvedValue('/mock/home'),
  resolve: vi.fn((...parts: string[]) => parts.join('/')),
}));

// Mock @tauri-apps/plugin-dialog - native folder/file picker (used by file-tree.ts
// promptMoveEntries). Returns null by default (user cancelled) so tests that
// exercise the "Move to…" flow must override this per-test.
//
// `confirm`/`message` are async here because they are async in the real
// plugin (it replaces the sync `window.*` globals with IPC calls), so a test
// written against jsdom's own synchronous `window.confirm` would pass while
// production cannot cancel at all. Nothing in the frontend calls the
// plugin's `confirm`/`message` commands directly any more — moss's own
// confirms and failure alerts go through moss-alert.ts's mossConfirm()/
// mossAlert() (BaseModal/OutcomeModal DOM, not this plugin) since
// platform/dialog.ts (askConfirm()/showMessage()) was deleted. These two
// mock entries stay for the plugin's own shape (`open` is still real, used
// by asset-dialog.ts) and as a safety net against a future direct import.
// `confirm` defaults to false for the same reason `open` defaults to null:
// a test that means to proceed past a destructive guard must say so.
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn().mockResolvedValue(null),
  confirm: vi.fn().mockResolvedValue(false),
  message: vi.fn().mockResolvedValue('Ok'),
}));

// Mock @tauri-apps/api/event - listen/emit need __TAURI_INTERNALS__.transformCallback
// which jsdom doesn't provide. Surfaces in any test that mounts a panel which
// subscribes to a Tauri event (e.g. SetupPanel via DeploymentSection).
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn().mockImplementation(() => Promise.resolve(() => {})),
  emit: vi.fn().mockResolvedValue(undefined),
  emitTo: vi.fn().mockResolvedValue(undefined),
  once: vi.fn().mockImplementation(() => Promise.resolve(() => {})),
}));

// Mock the platform seam that migrated sources now import instead of the raw
// @tauri-apps modules above. Same reason: listen/emit reach __TAURI_INTERNALS__
// which jsdom lacks. These mirror the raw factories so a test that relied on the
// global event mock keeps working after its source moved to ../platform/listen.
vi.mock('../listen', () => ({
  listen: vi.fn().mockImplementation(() => Promise.resolve(() => {})),
  emit: vi.fn().mockResolvedValue(undefined),
  emitTo: vi.fn().mockResolvedValue(undefined),
  once: vi.fn().mockImplementation(() => Promise.resolve(() => {})),
}));

// Mock SetupPanel — DeploymentSection.attachSetupPanel mounts it during render,
// which subscribes to a Tauri event AND installs a 30s setInterval. Under
// vi.useFakeTimers() that interval becomes an infinite loop. The vast majority
// of DeploymentSection tests don't care about the setup panel itself, so stub
// the whole module with a no-op mount/unmount.
//
// vi.mock specifiers in a global setup file are resolved relative to the
// caller, so we mock by the resolved absolute path which matches every caller.
vi.mock(new URL('../../settings/sections/deployment/setup-panel.ts', import.meta.url).pathname, () => ({
  SetupPanel: class StubSetupPanel {
    mount = vi.fn().mockResolvedValue(undefined);
    unmount = vi.fn();
  },
}));

// The desktop's tests model the app, so platform/'s branches on
// `__TAURI__.core` see the Tauri side in both environments (node has no
// `window`, hence globalThis). The browser side is exercised by the carrier
// falsifier and per-test overrides.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
(globalThis as any).__TAURI__ = (globalThis as any).__TAURI__ ?? { core: {} };

// Engine events as the desktop host delivers them. A test that drives events
// mocks `platform/listen`, so this reaches that file's own mock: through an
// import at call time for code a test file runs as it loads, and from each
// test on, through the module resolved once, so a subscription is made in the
// same tick it is asked for. A test that stubs `host.engine.on` replaces this.
host.engine = {
  ...host.engine,
  on: async (name, handler) => (await import('../listen')).listen(name, (e: { payload: never }) => handler(e.payload)),
};
beforeEach(async () => {
  const events = await import('../listen');
  host.engine = { ...host.engine, on: (name, handler) => events.listen(name, (e: { payload: never }) => handler(e.payload)) };
});

// Reset the two modal dialogs to their defaults before every test. They are
// answers, not recordings: a test that means to get past a destructive guard
// has to say so, and one that forgot must not inherit the previous test's
// "yes". This replaces the per-test `mockRestore()` bookkeeping that the
// old `vi.spyOn(window, 'confirm')` migration would otherwise need.
beforeEach(async () => {
  const dialog = await import('@tauri-apps/plugin-dialog');
  vi.mocked(dialog.confirm).mockResolvedValue(false);
  vi.mocked(dialog.message).mockResolvedValue('Ok');
});


// jsdom has no layout engine. Geometry belongs to the browser gates; DOM
// consumers still need the observer's lifecycle API while mounted.
if (typeof globalThis.ResizeObserver === 'undefined') {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}
