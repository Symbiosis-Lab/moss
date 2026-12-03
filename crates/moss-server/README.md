# moss-server

`moss-server <folder>` runs the same headless build, watch and serve loop as `moss build --serve --watch`, plus one addition: it serves a browser build of the editor at `/__moss/editor/`. It links only `moss-build`, not Tauri, so it runs anywhere the engine does — including a Linux box with no window system and no webview.

## Loopback only

`moss-server <folder>` binds loopback only and refuses `--bind`, `--host` and `--announce-token`, so nothing on the network can reach it and no token is printed in a URL. The editor shell injects `window.__MOSS_HTTP_TOKEN__` into the page before any script runs, and every request on the HTTP command carrier sends it back as `X-Moss-Token`.

The editor is served on the same origin as the site, where the site's own scripts (embeds, theme scripts, raw HTML) run. Any of them can read the session token from `/__moss/editor/` and act as the editor. Run moss-server only on sites whose scripts you trust, until the editor moves to its own origin.

Local clients find the token file this way: after successfully publishing the per-session token, the server writes `HTTP carrier token file: <JSON-encoded absolute path>` followed by a newline to stderr, including in quiet mode. Clients listen before waiting for readiness, accept the complete line on stdout or stderr, JSON-decode the path, and read and trim that file; they do not derive the per-computer record key or fall back to `<folder>/.moss/build.nosync/http-token`. Only the path is announced, never token bytes. The announcement may arrive after the ready line.

## Flags

| Flag | Meaning |
|---|---|
| `--port <n>` | Start the port scan here instead of 8080 (or `$MOSS_PREVIEW_PORT_BASE`). |

`moss-server --help` prints the same thing.
