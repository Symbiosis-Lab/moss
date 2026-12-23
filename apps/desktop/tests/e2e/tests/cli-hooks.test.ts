/**
 * CLI Plugin Hooks Tests
 *
 * These tests verify that:
 * 1. `moss build <folder> --no-plugins` builds without executing hooks
 * 2. `moss build <folder> --wait-plugins` runs process hooks to completion,
 *    says so, and only then exits
 *
 * No third test spawns bare `moss build <folder>`. This fixture's plugin
 * declares only `process`, so the build needs no `AppHandle` and never builds
 * a Tauri app — and with no `--serve`, `PluginMode::NonBlocking` awaits the
 * hook exactly as `Blocking` does (`detach_process` also requires a running
 * server), so the two spawns exercise one code path. It would assert a strict
 * subset of the test below and cost another ~26 s build to do it.
 *
 * Run with: npm run test:cli
 */

import { spawnSync } from 'child_process';
import * as fs from 'fs';
import * as path from 'path';
import { fileURLToPath } from 'url';
import { describe, test, expect, beforeEach, afterAll } from 'vitest';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
// moss-cli, not the Tauri-linked `moss`: this suite only ever spawns plain
// CLI invocations (see the class docstring above on why a Tauri app is
// never built here), and moss-cli is what CI actually builds and this
// platform actually ships. Override via MOSS_BIN for a local `moss` run.
const BINARY_PATH = process.env.MOSS_BIN ?? path.resolve(__dirname, '../../../../../target/release/moss-cli');

// The checked-in fixture is read-only source. Each test builds its own copy
// under target/test-tmp/ instead of building in place — same repo-local,
// gitignored policy as matters-harness.test.ts and registry.steps.ts. Building
// in place can leave `.moss/build.nosync/current` dangling when a run dies
// between the generation swap and the old-generation cleanup, which then made
// every OTHER harness that copies this fixture (copy_dir.rs::copy_dir_recursive,
// via snapshot_tests::snapshot_hooks_site and
// build_parity_test::parity_plugin_bearing) follow the broken symlink into an
// ENOENT panic.
const FIXTURE_SOURCE = path.resolve(__dirname, '../../fixtures/hooks-site/input');
const TEST_TMP = path.resolve(__dirname, '../../../../../target/test-tmp/cli-hooks');
const FIXTURE_PATH = path.join(TEST_TMP, 'input');

// The test-hook plugin writes its marker to its OWN private storage
// (.moss/plugins/<plugin_name>/hook-executed.marker) via write_plugin_file.
// The project-file door into .moss/ is sealed (plugins may not
// read/write .moss/), so plugin storage is the sandbox-allowed location.
const MARKER_PATH = path.join(
  FIXTURE_PATH,
  '.moss/plugins/test-hook-plugin/hook-executed.marker',
);

const hasBinary = fs.existsSync(BINARY_PATH);
const hasFixture = fs.existsSync(FIXTURE_SOURCE);

// No display predicate. Every test here builds a fixture whose only plugin
// declares `process`, and a headless build with such a plugin needs no `AppHandle` — so none of
// them constructs a Tauri app, and gating them on DISPLAY would skip the very
// claim that headless builds with plugins work. Output, marker and exit code
// are identical with DISPLAY and WAYLAND_DISPLAY both unset.
const requiresBinary = !hasBinary || !hasFixture;

// A fresh copy beats deleting a hand-maintained list of known build outputs:
// such a list is only as complete as the last bug it was patched for, and
// misses the dangling `current` symlink.
function resetFixtureCopy() {
  fs.rmSync(FIXTURE_PATH, { recursive: true, force: true });
  fs.mkdirSync(TEST_TMP, { recursive: true });
  fs.cpSync(FIXTURE_SOURCE, FIXTURE_PATH, { recursive: true });
}

// The build output lives outside the folder; `--json` names it on stdout.
function builtIndexExists(stdout: string): boolean {
  const output: string | undefined = JSON.parse(stdout).output;
  return !!output && fs.existsSync(path.join(output, 'index.html'));
}

describe('CLI Plugin Hooks', () => {
  beforeEach(() => {
    if (hasFixture) resetFixtureCopy();
  });

  // No live app holds this copy open (unlike registry.steps.ts's SITE), so
  // cleaning up after the whole file is safe.
  afterAll(() => {
    fs.rmSync(TEST_TMP, { recursive: true, force: true });
  });

  test.skipIf(requiresBinary)('--no-plugins builds without executing hooks', () => {
    const result = spawnSync(BINARY_PATH, ['build', FIXTURE_PATH, '--no-plugins', '--json'], {
      encoding: 'utf8',
      timeout: 60000,
    });

    expect(result.status).toBe(0);

    expect(builtIndexExists(result.stdout)).toBe(true);

    // Marker should NOT exist (hooks not executed)
    expect(fs.existsSync(MARKER_PATH)).toBe(false);
  });

  test.skipIf(requiresBinary)('--help shows --wait-plugins option', () => {
    const result = spawnSync(BINARY_PATH, ['--help'], {
      encoding: 'utf8',
      timeout: 10000,
    });

    expect(result.status).toBe(0);
    expect(result.stdout).toContain('--wait-plugins');
    expect(result.stdout).toContain('plugin hooks');
  });

  // Everything `--wait-plugins` promises, asserted against ONE build.
  //
  // This was three tests spawning the identical command — "waits for hooks",
  // "shows waiting messages", and this race-condition regression test — at ~26 s
  // each. Splitting them bought nothing: `moss build --wait-plugins` is one
  // process producing one set of evidence, and the first two graded it more
  // leniently than this one did (their marker check was `if (markerExists)`,
  // i.e. it passed when the hook never ran). Folding them in keeps every
  // assertion and drops ~52 s of duplicate builds.
  //
  // The marker file is the definitive check: writing it requires the plugin
  // runtime to have become ready BEFORE the process hook fired. If it is
  // missing, the initialization race the runtime-ready gate closed has
  // regressed.
  test.skipIf(requiresBinary)('--wait-plugins runs process hooks to completion', () => {
    // --allow-plugins because the fixture's plugin is sideloaded: a headless build
    // refuses a plugin nobody allowed,
    // and the refusal is silent about hooks — the marker below would simply
    // never appear. The flag IS the consent for what the folder carries, which
    // is what a fixture build means.
    const result = spawnSync(BINARY_PATH, ['build', FIXTURE_PATH, '--wait-plugins', '--allow-plugins', '--json'], {
      encoding: 'utf8',
      timeout: 180000, // 3 minutes for Tauri + plugin initialization + hook execution
      env: { ...process.env },
    });

    const output = (result.stdout || '') + (result.stderr || '');

    const siteGenerated = builtIndexExists(result.stdout);
    expect(siteGenerated).toBe(true);

    // Both edges of the wait. The marker below proves the hook RAN; only these
    // prove the build WAITED for it instead of firing and exiting.
    //
    // Asserted against the progress sink's stderr, never a log line. A headless
    // `moss build` registers no logger at all — `tauri_plugin_log` is built
    // inside the `tauri::Builder` chain `startup::headless` skips — which is
    // why an assertion matching an internal `[diag]
    // preview-wait: … hooks completed` line is unsatisfiable for
    // a plugin-bearing headless build.
    expect(output).toMatch(/Waiting for plugin process hooks to complete/i);
    expect(output).toMatch(/Plugin process hooks completed in \d+ ms/i);

    // Known issue: Tauri/webkit2gtk sometimes crashes with SIGSEGV during cleanup
    // or times out with SIGTERM on slower CI machines. Not a functional failure —
    // but the marker assertions below still run.
    if ((result.signal === 'SIGSEGV' || result.signal === 'SIGTERM') && siteGenerated) {
      console.warn(`KNOWN ISSUE: process terminated with ${result.signal} but site was generated`);
    }

    // If this error appears, the hook fired before the plugin was initialized.
    expect(output, 'race condition: plugin hook ran before the plugin was initialized')
      .not.toContain('Plugin instance not found');

    expect(
      fs.existsSync(MARKER_PATH),
      'process hook marker not created — the hook did not execute, or the plugin ' +
        'runtime never became ready. Check the output for "Plugin instance not found".',
    ).toBe(true);

    const markerContent = fs.readFileSync(MARKER_PATH, 'utf8');
    expect(markerContent).toContain('process hook executed');
    expect(markerContent).toContain('project_path');
  });
});
