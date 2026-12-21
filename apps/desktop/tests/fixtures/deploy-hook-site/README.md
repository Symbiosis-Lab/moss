# deploy-hook-site

The plugin deploy route, as a vault. `[hooks] deploy` names `test-deploy-plugin`, so `DeployRoute::resolve` answers `Plugin` and `moss deploy <folder>` takes the driver in `crates/moss-build/src/deploy/plugin_push.rs`.

## Layout

- `input/` — site root with a co-located `.moss/plugins/test-deploy-plugin/`. Nothing installs the plugin; it ships inside the vault, exactly as `hooks-site` does, which is why the tests pass `--allow-plugins`.
- No `expected/` — this fixture is not a snapshot vault. What it proves is written by the plugin at deploy time into `.moss/plugins/test-deploy-plugin/deploy-context.json`.

The plugin publishes nowhere: no network, no mock server. It records the `site_files` list it was handed, reads `index.html` back through `read_site_file` (which resolves under `.moss/build.nosync/current`, so the two halves disagree if the driver enumerated a different directory), and returns a `deployment` with a fixed `deployed_at` so the two parity legs record byte-identical state.

Referenced by:

- `crates/moss-desktop/tests/it/deploy_plugin_route_test.rs`
