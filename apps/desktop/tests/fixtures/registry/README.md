# Registry e2e fixture

Two versions of one plugin, zipped the way the registry publishes artifacts: `manifest.json` and the entry file at the archive root. `tests/e2e/helpers/registry-fixture.ts` serves them from a throwaway HTTP server together with an `index.json` and `revoked.json` it writes on the fly, so the registry-client spec never touches the live registry.

The plugin's process hook writes `hook-executed.marker` into its own storage with its version in it, which is how the spec tells that the code it installed, and later the code it updated to, actually ran.

Regenerate with `make-archives.py` if the plugin changes; the timestamps inside the archives are pinned so the bytes, and the SHA-256 the fixture index pins, are stable.
