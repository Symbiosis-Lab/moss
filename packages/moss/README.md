# @symbiosis-lab/moss

moss on your PATH. This package installs the open [moss-cli](https://github.com/Symbiosis-Lab/moss/tree/develop/crates/moss-cli) binary and exposes it as the `moss` command.

## Install

```sh
npm install -g @symbiosis-lab/moss
moss --version
```

The binary comes from npm, as a package for your platform (`@symbiosis-lab/moss-darwin-arm64`, `-darwin-x64`, `-linux-x64`, `-linux-arm64` or `-win32-x64`) that npm installs with this one, from the registry or mirror you already use. Where there is no such package (an install with `--omit=optional`, say), the binary is downloaded from the moss release at install time (postinstall), or by the first `moss` invocation if that was skipped or failed.

Supported platforms: macOS (Intel and Apple Silicon), Linux (x86_64 and arm64) and Windows x86_64. The binary has no window system in its dependency graph, so it starts on a headless Linux server or inside a container with no desktop libraries to install first.

## Use

```sh
moss build ~/Sites/my-site
```

All arguments pass straight through to the moss binary; see `moss --help`.

`moss edit <folder>` opens the folder in [moss desktop](https://mosspub.com) when it is installed and you run it from a terminal; otherwise it serves the editor in your browser, and `moss edit <folder> --serve` asks for the browser editor outright. `moss preview` needs a window, which this binary doesn't have: it hands off to moss desktop if it's installed, or prints a one-line hint if it isn't. On macOS, `moss desktop install` fetches and installs it for you (see `moss desktop install --help`); it always asks before downloading and never runs unattended (no terminal attached, as in CI, is treated as declining). moss desktop isn't packaged for Linux or Windows yet, so `moss desktop install` there just prints where to get it.

## Checksums

The platform packages are built from the release's files after checking them against its `SHA256SUMS`, and npm verifies each package it installs. Direct downloads are verified against the `SHA256SUMS` file published with each release. Releases that predate checksum publishing install with a warning instead of verification.

## Versioning and overrides

The wrapper runs the moss version matching its own package version; they are released in lockstep. `MOSS_VERSION_OVERRIDE=v0.11.1` at install time downloads that release instead (ops/testing escape hatch).

## Controlling the download

| Variable | Effect |
|---|---|
| `MOSS_SKIP_BINARY_DOWNLOAD=1` | Never download at install time. Without the platform package, `moss` then fetches the binary on first run. |
| `MOSS_BINARY_PATH=/path/to/moss` | Run that binary instead of the installed one, and skip the download entirely. |
| `MOSS_FORCE_BINARY_DOWNLOAD=1` | Download even where the wrapper would otherwise skip; the downloaded binary is then the one that runs. |

Each also reads from `.npmrc` under its lowercased name (`moss_skip_binary_download=true`), because npm passes config keys to lifecycle scripts as `npm_config_*`.

**Inside the moss repo the download is skipped automatically.** A checkout is not an install: `packages/moss` sits in the workspace rather than under `node_modules`, so `pnpm install` at the repo root would otherwise pull a release binary that no moss developer wants — they build from source. Point `MOSS_BINARY_PATH` at `target/release/moss-cli` (`cargo build --release -p moss-cli`) to exercise the wrapper against your own build.

## License

The wrapper code in this package is MIT (see LICENSE). The moss binary it downloads is a separate work, distributed under its own terms via [moss](https://github.com/Symbiosis-Lab/moss).
