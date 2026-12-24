# hooks-site

Covers: docs/extend/hooks.md

Fixture for CLI plugin hook integration tests. Renamed from `plugin-test-site`.

## Layout

- `input/` — site root with a co-located `.moss/plugins/test-hook-plugin/`.
  The plugin creates marker files when hooks fire; tests assert on those markers
  plus `.moss/build/` state after build.

Referenced by:
- `crates/moss-desktop/tests/it/plugin_integration_tests.rs` (via `get_hooks_site_path()`).
- `tests/e2e/tests/cli-hooks.test.ts` (via `FIXTURE_PATH`).
