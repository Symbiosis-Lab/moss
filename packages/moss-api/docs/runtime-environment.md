# The plugin runtime environment

moss plugins do **not** run in a browser. Since moss 0.7.9 the default plugin
engine is QuickJS (quickjs-ng, embedded in the moss binary) — a pure ECMAScript
engine with no DOM and no web platform APIs beyond the small set moss installs.
Code that works in your bundler's dev server, in vitest, or in a webview can
still fail at runtime in moss. This page is the contract: what globals exist,
what they do, and what to reach for instead of the missing ones.

## What's global, what's not

Available:

| Global | Notes |
|---|---|
| `console.log/info/warn/debug/error` | Routed to moss's log file — see [log levels](#console-and-log-levels) below |
| `atob` / `btoa` | Standard base64 ↔ binary-string |
| `TextEncoder` / `TextDecoder` | `encode()` / `decode()` only — no streaming variants |
| `crypto.randomUUID()` | The **only** member of `crypto` |
| `setTimeout` / `setInterval` (+ clears) | Backed by host timers |
| `URL` | Constructable, standard behavior |
| `crypto.subtle` | Part of it — see [crypto.subtle](#cryptosubtle) below |
| `fetch` | Buffered, minimal — see [fetch limitations](#fetch-limitations) below |
| `globalThis` / `window` | Aliased to each other |

Not available — and no polyfill is planned:

- **Web Streams**: `ReadableStream`, `WritableStream`, `TransformStream`
- **WebCrypto** beyond the part below: `crypto.getRandomValues`, encryption, key derivation, `verify`
- `Blob`, `File`, `FormData`, `XMLHttpRequest`, `WebSocket`, `EventSource`
- `DOMParser`, `document`, any DOM API
- `localStorage` / `sessionStorage` / `indexedDB` (use [plugin storage](api/README.md))
- `process`, `process.env`, Node built-ins (see [environment variables](#environment-variables))

Practical consequence: many npm packages assume at least one of these. Libraries built for browsers or Node (streaming parsers, crypto libraries that reach for `getRandomValues` or encryption, multipart builders on `FormData`) will load-fail or throw at runtime. Before adding a dependency, search its code for the globals above; prefer pure-computation libraries, or do the work through an SDK function where moss's Rust side already provides it.

## crypto.subtle

`crypto.subtle` has what signing requests and OAuth sign-ins need, with the shapes and error names it has in browsers and Node, so the same code runs under a test runner:

- `digest` with SHA-1, SHA-256, SHA-384 or SHA-512.
- HMAC: `importKey("raw", …)` and `sign`.
- ECDSA on P-256 with SHA-256, as DPoP proofs use: `generateKey`, `exportKey("jwk", publicKey)`, `exportKey("pkcs8", privateKey)` of an extractable key, `importKey("pkcs8", …, ["sign"])`, and `sign`, which answers the 64-byte r ‖ s signature Web Crypto returns.

Another algorithm, curve or format throws `NotSupportedError`; a method not listed here (`verify`, `encrypt`, `deriveKey`) does not exist, so calling it fails with "not a function". Key bytes stay in moss: a key object holds no bytes, and a key imported as not extractable cannot be exported.

For a key that never leaves the computer at all, moss's keystore holds keys and signs on request: your plugin gets its own keys from it (`getKey`, `signWithKey` in `@symbiosis-lab/moss-api`) and never receives private bytes. The keys are scoped to your plugin automatically and need no manifest declaration. The plugin guide covers the keystore.

## fetch limitations

The built-in `fetch(url, init?)` is a minimal shim over moss's Rust HTTP
client, not a spec-complete implementation:

- **Response surface**: `ok`, `status`, `headers.get(name)`
  (case-insensitive), `text()`, `json()`. There is **no** `arrayBuffer()`, no
  `response.body` stream, no `clone()`.
- **Request body**: strings for `POST` and `PUT`; other methods ignore `body`.
  Binary bodies are not expressible.
- **Methods**: `GET`, `HEAD`, `POST`, `PUT`, `DELETE`.
- **Redirects**: omitted `redirect` or `redirect: "follow"` follows redirects.
  `redirect: "error"` rejects a redirect before contacting its target;
  `redirect: "manual"` returns the redirect response without following it.
  On a followed 301/302/303, methods other than GET/HEAD become GET and the
  body is discarded. A POST, PUT or DELETE receiving 307/308 is returned
  without following, rather than replaying the request.
- **`read: true`**: marks a `POST`, `PUT` or `DELETE` that only asks a question. After a network's page is closed, moss refuses the other writes of that copy and still sends a call marked `read`. Older moss ignores the word.
- **Headers on redirects**: same-origin redirects preserve caller headers.
  Across an origin change (scheme, host or effective port), only `Accept`,
  `Accept-Language`, `Content-Type` and `User-Agent` caller headers survive,
  matched case-insensitively. Other headers, including authorization, cookies
  and custom credentials, are removed and stay removed on later hops. URL
  credentials are used only on the initial origin; redirect locations cannot
  introduce credentials. The transport supplies its own framing headers.
- Follow permits four hops, matching the existing client limit: a fifth
  300–398 response errors even without `Location`; 399 is returned. Relative
  locations resolve against the current URL, only HTTP(S) targets are allowed,
  and a response without `Location` is returned. One timeout covers all hops.
- The body is fully buffered before the promise resolves; default timeout is
  30 s.

For binary transfers use the SDK instead:

- **Binary download** → `fetchUrl()` — returns the body as `Uint8Array`.
- **Binary upload** → `httpPostMultipart()` — file parts passed base64-encoded;
  moss assembles the `multipart/form-data` body on the Rust side.

There is currently no way to send a raw binary (non-multipart) request body.
If your integration needs one (e.g. an API that takes bytes via `PUT`), open
an issue — that's a host-side addition.

## Multipart uploads preserve paths

`httpPostMultipart()` passes each file part's `filename` through verbatim,
including `/` separators (only `"`, CR, and LF are stripped). This is a
supported contract: you can upload a whole directory tree in one request by
setting each part's `filename` to its relative path (e.g. `posts/hello.html`),
which is what directory-aware endpoints such as IPFS node APIs and pinning
services expect.

Two caveats:

- The entire request body is assembled **in memory** (and file parts transit
  the JS boundary base64-encoded). For large sites — especially media-heavy
  ones — budget for this: batch uploads, or check sizes first with
  `listSiteFilesWithSizes()`.
- Field/part **order is preserved**, which GraphQL-multipart-style endpoints
  require.

## console and log levels

Plugin `console` calls route into moss's log file (`moss.log`) at these levels:

| Call | Level | Visible |
|---|---|---|
| `console.error` | error | always |
| `console.warn` | warn | always |
| `console.info` | info | default production log level — use for milestones that should appear in support logs |
| `console.log` / `console.debug` | debug | only under `MOSS_LOG_LEVEL=debug` |

Pick the tier deliberately: `info` for the few events a support log should
show, `log`/`debug` for verbose detail.

## Environment variables

`getPluginEnvVar(name)` is **allowlisted on the moss side** — it is not a
general `process.env` bridge, so arbitrary variables return `undefined` even
when set in the host process. The allowlist exists so the command can't leak
host environment state; entries are added case by case via moss PR, and are
intended for test-harness wiring only (the current entries configure the
Matters e2e harness).

If your plugin needs a user-provided value — an API token, an endpoint URL —
the channel is **plugin config**, not environment variables: declare fields in
your manifest's `config_schema` (moss auto-renders them in Settings) and read
them from `context.config` in your hooks, or persist runtime state to
`config.json` with `writePluginFile()`.

## Config: three sources, one merge

`context.config` in hook contexts is the merge of the defaults you declare in
your manifest with two files in your plugin's folder
(`.moss/plugins/<name>/`), written by different actors:

- `config` in your manifest — the defaults you ship with the plugin.
- `config.toml` — the settings-UI fields declared in your manifest's
  `config_schema`, written when the user saves Settings.
- `config.json` — whatever your plugin writes itself via
  `writePluginFile("config.json", …)` (login binding, sync bookkeeping, …),
  written at any time.

On a key conflict the precedence is **`config.json` > `config.toml` >
manifest defaults** — the more specific, more recently written source wins. A
field the user never touched in Settings still reaches your hook with its
declared default, so a plugin driven from the CLI against a fresh project sees
the same config the app does. An explicitly persisted value always beats a
default, including a falsy one: a `false` the user saved is never resurrected
to a `true` default.

The overlay happens in memory as the hook runs and persists nothing by itself
— but that does not mean a default can never be on disk. The Settings form
shows the merged values, and saving any field there writes *every*
`config_schema` field back to `config.toml`, untouched defaults included; from
then on those are ordinary persisted values that no longer track your
manifest, so changing a default in a later version of your plugin won't reach
that project. Either way, don't reconstruct effective config by reading
`config.toml` or `config.json` yourself — read `context.config`.

Applying your own defaults in code is still worth doing; it keeps your plugin
correct on moss versions before 0.7.22:

```ts
const DEFAULTS = { gateway: "https://example.com", retries: 3 };
const config = { ...DEFAULTS, ...context.config };
```

## Testing caveat: mocks run in Node

The `@symbiosis-lab/moss-api/testing` mocks run your plugin under Node (e.g. vitest), where Web Streams, all of `crypto.subtle`, spec-complete `fetch`, and every Node built-in exist. **A green test suite does not prove QuickJS compatibility.** Before shipping, check your built bundle for references to the missing globals listed above — a plain grep for `ReadableStream`, `getRandomValues`, `FormData`, and `process.env` catches most incompatibilities, and each `crypto.subtle` call should be one [listed above](#cryptosubtle) — and exercise the plugin once in a real moss.

## There is no escape hatch

QuickJS is the only plugin engine. The `MOSS_PLUGIN_ENGINE=webview` variable and the webview engine behind it were removed with the `enhance` capability — every plugin runs in the QuickJS environment described here, in its own Context, and nothing another plugin in the same project declares can move you off it.
