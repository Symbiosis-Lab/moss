# Changelog

All notable changes to this package are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Version headings are written by changesets, which prepends each new one directly
under this preamble — so the preamble stays at the top and `[Unreleased]` sits
immediately below it. Before 2026-08-13 the `## 0.10.0` heading sat ABOVE the
preamble, which would have buried these unreleased notes under every future
release heading.

## [Unreleased]

### Added

- `CopyOutcome.no_session`, for `copy_account` only: nobody is signed in, and a stored credential, such as an access token, sends the copies without a session.
- `EditorFillAnswer.cut`: the editor left out part of the text, about this many characters. A copy refused for it answers `refused: { cause: "cut", cut }`, and moss says how much is missing. An older moss reads the cause as `unknown`.

## [0.24.1] - 2026-12-13

### Changed

- `update_copy` answering `absent: true` for a posted copy now forgets it, as `find_copy` does: its link leaves the page and its channel turns off for that page.

## [0.24.0] - 2026-12-08

### Added

- `EditorFill.editor.rehosts`: the network keeps pasted pictures at addresses of its own. Pictures pasted in the text are checked once the editor settles; with it set, one left at the site's address is named in `missing`.
- `CopyOutcome.draft`: `find_copy` says that the network, asked for the waiting draft by its id, called it a draft. From a channel that declares `finds_drafts`, it lets moss write into a draft in the network's editor. Without it, and without `signals` that can tell, `update_copy` is no longer called for such a draft.
- `EditorFill.editor.at`: what the editor's addresses begin with. On any other page a fill writes nothing and answers `no-editor`.
- `EditorFillAnswer.cover_kept`: the draft showed a cover before moss did anything, and it was left alone. `cover` says `placed` for it, as before.

### Changed

- `update_copy` answering `absent: true` for a draft no longer makes a new one by itself; the author's retry on that post does.

## [0.23.0] - 2026-11-27

### Added

- `CopyJob.site.icon`: the absolute URL of the site's own icon as a square PNG of at least 256 px; absent when the site has none.
- `CopyOutcome.verify` (`page_link`, `site_file`): what the site should carry so the network can tie a copy back to it. moss writes it on the next build.
- `update_copy` may answer `absent: true` (the draft or post is gone) and refuse with `refused.cause: "locked"` (the network will not take the edit, which leaves the copy as posted). A retry on a handed-off draft now calls `update_copy` on the draft named by `previous`, instead of making a second draft.

### Removed

- `HookResult.offer`. moss drops it at run time, so a plugin that still returns it keeps working; a typed `HookResult` literal that sets it fails its type check from this version.

## [0.22.0] - 2026-11-22

### Added

- `CopyJob.site` (`url`, `name`): the site the post lives on; `post.url` is built on `site.url`.
- `CopyJob.article.text`: the page as written, in plain text, with no title and no link back.
- `LoginResult`: what a channel's `login` answers, `completed` with the account's stable `id` (and a `name` to show), `cancelled` or `failed`. moss records a completed sign-in as the folder's account, so a plugin no longer writes `boundUserName` into its config. A `login` that returns nothing is read the old way. Needs moss 0.15.29.
- `LoginResult.account.host`: the account's own server, for a channel whose accounts live on many servers. moss records it with the account and takes a `syndicated:` address on it as the channel's copy. Needs moss 0.15.29.
- `SignInCancelled`: `BrowserSignIn.open` rejects with it when the person closes the sign-in or another one starts, so `login` can answer `cancelled` rather than fail.
- `EditorFill.editor.upload`: a file field for a network whose post starts from pictures. moss gives the pictures to it first, as many as it allows and of the kinds it accepts, naming the rest in `missing`, then fills the editor once it appears.
- `fillEditor`: puts a long article into the network's editor a plugin opened in the panel, as the author would paste it. The plugin gives data only (the editor's elements, the article in parts, and which of moss's fixed reshapings the editor needs: two heading levels, table rows as paragraphs, code lines as paragraphs). moss runs its own script on a page of the plugin's declared domains and answers whether the editor took it.
- `CopyJob.article.blocks`: the article split at its pictures in reading order, cleaned for an editor (head elements, a leading h1 repeating the title and footnote back-links removed; embeds as links; a heading over the notes). `html` is unchanged.

## [0.21.0] - 2026-11-19

### Added

- `IdentityProof` and `contributes.identity` in the plugin manifest: a channel plugin declares the proofs moss writes from one setting in its `[services.<plugin>]` table, a file under `.well-known/`, a `rel="me"` link or a `fediverse:creator` meta tag. On an `acct` setting, `{key.user}` and `{key.host}` read the two halves of an `@name@host` address.
- `startBrowserSignIn()`: a channel's `login` signs in through the person's own browser. It gives the loopback `redirectUri` to register, and `open(authorizeUrl)` opens the provider's page and resolves with the redirect's query. Only in the moss app.

## [0.20.0] - 2026-11-17

### Removed

- `SyndicateContext` and `ArticleInfo`, and the `syndicate(ctx)` hook they described. moss stopped calling it when channels moved to the copy exports (`publish_copy`, `update_copy`, `find_copy`, declared under `contributes.channel`), and no plugin in the registry used it. A plugin that still imports either type stops compiling; move it to the copy exports. The `syndicate` capability name stays, and means a channel.

## [0.19.0] - 2026-11-16

### Added

- `CopyOutcome.absent`: `find_copy` answers `{ absent: true }` when the network says there is no such copy. Any other answer without the copy means moss cannot tell, and only `absent` lets it post again. An earlier moss reads it as absent too, so a plugin can answer this way now.
- `copy_account(query: AccountQuery)`, an optional channel export answering `copy: { account }`: the account the channel is signed in to. moss keeps it on each copy and leaves a copy sent from another account alone.
- `CopyOutcome.name` and `CopyOutcome.signed_out`, for `copy_account`: the account as a person knows it, and a definite answer that the channel has no usable session or credential. A read that failed, or is not available where moss runs, is `success: false`, never `signed_out`.

### Removed

- The `delete_copy` channel export and `"delete"` from `CopyJob.op`. Deleting a post leaves its copies on their networks, so moss never calls `delete_copy`; a channel that exports it can drop the function.
- `"handoff"` from `CopyJob.form`. A channel that hands copies to the author declares `teaser` and answers with `handoff`.

## [0.18.0] - 2026-11-12

### Added

- `PublicDataContribution`: what a plugin's `contributes.public_data` declares. `keys` lists dotted paths below the plugin's own `[services.<plugin>]` table (`*` stands for any one key), and moss publishes those values at `/_moss/extensions/<plugin>.json` as `{schema, data}` for the plugin's element to read in the browser; `fill` names keys the build fills with the address of one of moss's services when the table leaves them out.
- `BlockContribution` and `BlockAttribute`: what `contributes.blocks[short]` declares. A block is a custom element an author places with a `:::<short>` fence around ordinary markdown; `script` and `stylesheet` load only on pages that use it, and `attributes` lists what a fence may set (type, `required`, `options`, `pattern` and `pattern_message`). No plugin code runs at build.
- `CopyPicture`, and on `CopyJob`: `pictures` (the pictures a channel uploads with a plain-text copy, each with its `url` and `alt`), `included_pictures` and `omitted_pictures` (how many a copy carries and how many the channel's limit left out).

### Changed

- A plugin may omit its entry file when it declares nothing but `contributes.derivations`, `contributes.blocks` or `contributes.public_data`.
- A copy job's payload fields may be absent for a lookup whose copy no longer fits, as well as for a delete.

## [0.17.0] - 2026-11-08

### Added

- `HookResult.offer`: a `process` hook a build started returns `{ title }` ("3 new posts on Matters") for work it may not do itself; moss shows it with a Sync action that runs the hook as the person's act. Needs moss 0.15.20.
- `DeployContext.site_dir`: an absolute path to a read-only directory holding exactly `site_files`, made for one deploy hook call and removed when it returns; `DeployContext.index_file`: a path beside it for `GIT_INDEX_FILE`. Both need moss 0.15.20.

### Changed

- `executeBinary`: an absolute `binaryPath` is accepted only where moss itself would find that binary (a PATH directory, a standard install directory such as `/opt/homebrew/bin`, or the path `resolve_git_path` returned); any other path is refused with a message naming the binary. A bare name, looked up on the PATH, works as before.
- `executeBinary`: `env` accepts only `GIT_TERMINAL_PROMPT`, `COPYFILE_DISABLE` and `GIT_INDEX_FILE`; a call that sets any other variable is refused with a message naming it. `GIT_INDEX_FILE` must name a file inside the deploy scratch directory, such as `DeployContext.index_file`.
- `executeBinary`: an absolute `workingDir` is sent as is instead of being joined onto the project path. moss refuses a working directory outside the project, or inside its `.moss/` folder other than a deploy hook's `site_dir`.

### Migration

- A `process` hook started by a build (`context.trigger` is `"background"`) may write only its own storage (`writePluginFile`) and its own comment-data file under `.moss/data/social/`. `writeFile`, `writeFileBinary` and `downloadAsset` anywhere else in the folder, and `executeBinary`, are refused. A plugin that imports into the folder does it when the person starts it (`context.trigger` is `"onboarding_flow"` or `"settings_manual"`), and on a build returns `offer` instead. Needs moss 0.15.20.
- A deploy plugin that read the built site from `.moss/` (through `readFile`, a hard-coded path, or `executeBinary` with a working directory there) reads `context.site_dir` instead, and declares `min_moss_version` 0.15.20.

## [0.16.0] - 2026-11-07

### Added

- Types for the copy contract a syndication plugin implements: `CopyJob` (the `op` moss asks for, `publish`, `update`, `delete` or `find`, with the post, its planned `form` and `parts`, a `teaser` or `article`, the `previous` copy and the channel's `config`), `CopyOutcome` (the copy's `id`, `url` and `parts`, a `handoff` draft waiting on the network, or `refused` with a `cause` of `auth`, `content`, `rate`, `network` or `unknown`), `CopyPart` and `CopyRef`. `HookResult.copy` carries a copy hook's `CopyOutcome`.

## [0.15.0] - 2026-10-29

### Added

- `ProcessContext.site_config`: the site's `.moss/config.toml` as a plain read-only object, so a `process` hook can read tables a site declares (such as `[map.layers.<name>]`) that `.moss/` path rules keep out of `readFile`. It omits the `[plugins]` table and every key, at any depth, whose name contains `token`, `secret`, `password`, `passwd`, `api_key`, `apikey`, `credential` or `private_key`. It is `{}` for a site without a config file, and absent on moss versions before this one.
- `writeFileBinary(path, bytes)`: writes a `Uint8Array` into the project with `writeFile`'s sandbox (inside the project, never `.moss/`). Bytes cross to moss as base64.
- `downloadAsset(url, dir, { filename, headers })`: `filename` (one path segment) names the saved file instead of the URL's last segment, which made every `…/default.jpg` download overwrite the last; `headers` are sent with the request. Both are optional and omitting them behaves as before.
- Testing: the mock answers `http_get`; `download_asset` and the binary write record the file in the mock filesystem, where `MockFile.bytes` holds the exact bytes (`MockFilesystem.setFileBytes`).
- A derivation may now report a `date` for the page, which a page that lists `date` under `inferred` takes when it sets none of its own.
- A derivation plugin gets a persistent cache directory it can write to inside the sandbox, so it can keep what is expensive to compute (such as the text read from a scanned document) between runs instead of losing it with the per-run scratch directory.

### Changed

- Every plugin HTTP request (`fetchUrl`, `httpGet`, `httpPost`, `downloadAsset`) sends moss's `User-Agent` (`moss/<version> (+https://mosspub.com)`) instead of the HTTP library's default. A `User-Agent` header the plugin passes still wins.

## [0.14.0] - 2026-10-15

### Added

- `contributes.listing_styles` and the `listing(ctx)` export: a plugin can draw a folder's listing. An author picks the style with `children_style: <id>` on the folder's home page. `ListingContext` hands the plugin the folder's pages as `PageRecord`s (title, address, language, translations, frontmatter, rendered body, and each declared field's checked value in `fields`, with any error in `field_errors`) plus the site's field `declarations`; `ListingResult` returns the listing's HTML, stylesheets and scripts for the page head, files to publish beside it, and warnings. If the export fails or times out, moss draws its own listing and warns.
- `contributes.derivations`: a plugin can turn files of a given type into markdown fragments a page can embed, by running a pinned one-shot binary it declares (`DerivationContribution`, `ArtifactSource`). A plugin that declares nothing else can omit `entry`.
- `openBrowser()` can be called without a URL to open the panel in its loading state.
- `EscapeSpec` accepts `download-tool:<name>`, which shows a Download button for a tool moss can fetch (e.g. `git`, `ffmpeg`).
- `contributes.stack`, replacing `requires_stack`: a plugin can now carry the pin (version, download url, sha256) for the machine-wide companion process it needs, instead of moss compiling that pin into the app. A `download` source with no `sha256` is refused, not defaulted; a `path` source (a binary the user already installed, resolved on PATH) needs no hash since nothing is fetched. `requires_stack: true` still parses, folded into `needs: ["stack"]` on every capability's setup block, so an existing manifest keeps working. See `docs/plugin-manifest.md`.

### Changed

- A `DeployAddress` with both `url` and `value` now renders both — a link and a copy button — instead of moss silently dropping `value` in favor of the link. An IPNS name can be both a bare copyable string and an openable gateway door; give it both fields and both show.
- `AdvisoryProposal.item`'s doc now says what it has always meant: the site-relative path of the file the advisory is about (e.g. `posts/2026/hello.md`), omitted for a build-wide notice. moss also now enforces it — an `item` that is absolute or escapes the site root via `..` is dropped, so the advisory renders build-wide rather than pointing the reader's click at the wrong file.

## [0.13.1] - 2026-10-06

### Fixed

- Ship the built module and declaration files with the package. Clarify that advisory items are site-relative paths; the public API remains compatible with 0.13.0.

## [0.13.0] - 2026-08-30

### Added

- An optional `check_setup` hook, for readiness a manifest cannot declare — a daemon that must be running, a name that must be claimed. It answers `{ status: "ready" }` or `{ status: "blocked", blockers }`; each `SetupBlocker` has an `id` and `message` and may carry a `form` (fields in the same `SetupField` vocabulary as `setup.settings`, plus a `submit` label). When the user submits one, the hook runs again with the blocker's `id` as `ctx.action` and the values in `ctx.values`; return `field_errors` (`{key: message}`) to re-ask with messages under the fields. On any answering verdict that is not a `field_errors` re-ask, moss persists submitted values matching your declared settings — `secret` to the keystore, the rest into the plugin's config. moss draws every dialog; you never build UI. Declare `"check": true` in the contribution's `setup` block so moss knows to ask — a plugin that declares nothing pays nothing, and manifest `needs` (like `"stack"`) are checked host-side before your code ever spawns. New types: `SetupContext`, `SetupVerdict`, `SetupBlocker`, `SetupForm`, `SetupField`.
- The reserved `moss:` prefix for `SetupBlocker.id`, and the first id under it: return `{ id: "moss:credentials", message: "..." }` from `check_setup` and moss opens its own credential modal for the secrets your manifest declares, then probes again from the start. Use it when the thing in the way is a credential you already hold and the service rejected — an id of your own can only re-invoke the hook, which hands back the same blocker, since the bad token is stored and moss's publish gate asks only for what is missing. moss never dispatches an id under this prefix to your hook, and refuses one it does not implement, so an id moss defines later cannot silently take over one of yours.
- Every field your manifest declares under `setup.settings` now renders on your plugin's settings page — `string`, `number`, `boolean`, and `secret` types, with `options` for dropdowns, `when` for conditional fields, and `pattern` validated as the user types. The older `config_schema`/`config_labels`/`config_descriptions`/`config_options`/`config_placeholders` maps and `setup.credentials` still parse, as aliases folded into `settings`; `config_verify` is removed — no plugin ever used it.
- `moss.getSecret(key)`, `moss.rejectSecret(key)` and `moss.setSecret(key, value)` — credentials moss holds for your plugin. `getSecret` returns the stored token or `null`. `rejectSecret` says the token no longer works: moss forgets it, asks the user for a replacement in its own modal, and resolves with the new one, so your error path is catch → reject → retry rather than a failed publish and an explanation. All three are scoped to your plugin automatically: you pass no plugin id, and you cannot name another plugin's secret. You never draw a credential input — moss asks, driven by the `secret` fields in `setup.settings`, and the registry refuses a plugin that draws its own password field. What you may do is store what an authenticated flow already handed you, which is `setSecret`; it admits a declared `hidden` secret (one no person should ever type) and refuses a user-supplied or undeclared key, because those hold what the user typed into moss's modal and are moss's to write. If one of those needs replacing, `rejectSecret` is the way — moss forgets it and asks again. The test mock gains `secretStorage` (`seed`, `get`, `wasRejected`) so the 401-then-reject path is exercised for real.

### Changed

- **BREAKING: `ProjectInfo` now matches what moss actually sends.** `project_type` and `content_folders` are removed — moss stopped sending them months ago, so any plugin reading them was already getting `undefined`; derive structure from the file listings instead. `lang` is now required rather than optional, because moss always sends it.
- **BREAKING: the `generate` and `enhance` hooks are gone.** Neither was ever implemented by a published plugin, and moss no longer dispatches either one, so `GenerateContext`, `EnhanceContext`, `EnhanceContent`, `EnhanceResult`, `SourceFiles`, `FileInfo`, `PageNode` and the `"enhance"` member of `PluginHook` are removed. A plugin that declares `generate` or `enhance` in its manifest still installs; the hook simply never runs. Both designs are kept — if page fragments supplied by a plugin come back, they come back as a contribution whose shape is designed then, not as this entry point grandfathered in.
- `executeBinary`'s `onStderr` callback never fires. It has not fired since QuickJS became the default engine — the engine dropped the stream id and ran the blocking path — and the host code behind it is now gone rather than dormant. Read `result.stderr` after the call instead. The option is still accepted so existing plugins keep compiling.
- **The `MOSS_PLUGIN_ENGINE=webview` escape hatch is gone.** QuickJS is the only plugin engine, so the environment your plugin runs in no longer depends on what another plugin in the same project declares — previously one plugin declaring `enhance` moved every plugin in that project onto the webview engine. If your bundle only worked under the webview engine, it needs the QuickJS environment now; [`docs/runtime-environment.md`](docs/runtime-environment.md) lists the globals that differ.
- `setPluginCookie([])` is now rejected by the host instead of silently storing nothing. Call `clearPluginCookies()` to remove stored cookies — that has always been the verb that works, and the error message now says so. The test mock (`@symbiosis-lab/moss-api/testing`) matches: it refuses the empty write and implements `clear_plugin_cookies`, which it previously did not, so a plugin's clear path is exercised for real rather than passing against a mock that cleared when the host did not.

### Fixed

- Git installs now include the built JavaScript and declaration files in the repository, so a package-manager cache cannot leave `@symbiosis-lab/moss-api` without its exported types.
- `setSecret(key, "")` now erases the key instead of storing an empty string. Signing a user out is how plugins have always spelled this, but moss stored the empty value and every stored-ness check reads `is_some()`, so the account stayed listed as connected on the settings page and moss's publish gate believed it still held a credential nothing could authenticate with. Empty files written by earlier releases also read as absent now, so an account already signed out reports correctly without the user doing anything.

## [0.12.0] - 2026-08-20

### Added

- **`toast` on `HookResult`, and the `HookToast` type it carries.** A hook now *describes* the outcome it wants surfaced — `{ outcome: "success" | "info" | "error", title: string, url?: string | null }` — instead of raising a toast itself mid-run. moss maps that description onto its own severity, timing and suppression rules, which is what lets a surface that already reports the outcome (the first-publish wizard, showing the address it just published to) swallow the duplicate rather than stack a second notice on top of it. Optional and additive: a hook that returns no `toast` behaves exactly as before.

### Changed

- **`showToast()` is no longer the documented way to report a hook's outcome.** The function is unchanged and still exported; what changed is the guidance on `HookResult` and `HookToast`, which now says that moss owns every status surface and that outcome UX travels back as data in the return value. The practical reason to migrate is that an imperative toast cannot be reconciled with the surfaces moss is already showing for the same operation — and that a hook has to succeed with no UI attached at all, since CLI and headless hosts run the same hooks.

## [0.11.0] - 2026-08-12

### Removed

- **Thirteen exports no plugin has ever called:** `isTauriAvailable`, `getMessageContext`, `reportComplete`, `createSymlink`, `readProjectFileBase64`, `listSourceFiles`, `listSocialFiles`, `listPluginFiles`, `waitForEvent`, `isEventApiAvailable`, `updateToast`, `clearPlatformCache`, and `resolveBinary` (with `BinaryResolutionError`) — verified against every plugin in both repositories. `resolveBinary` was worse than unused: it wrapped a command that is not a QuickJS host function, so any call to it failed on every version of moss.

  A **minor** bump, not a patch, on purpose. Plugins pin `^0.10.0`, which for a 0.x package admits every 0.10.x — a patch release would have installed these removals automatically and broken such a plugin with no signal. 0.11.0 falls outside that range, so an author upgrades deliberately.

  _Recorded on 2026-08-21._ This entry existed only as an unconsumed changeset file and so never reached the changelog; 0.11.0 was also never published to npm, which went 0.10.0 → 0.12.0. An author upgrading across that gap meets these removals here.

### Added

- Topic guide [`docs/plugin-manifest.md`](docs/plugin-manifest.md) — every manifest field, grouped by what it is for: who your plugin is, what the user gains by installing it, and what the user is trusting it with. Covers the `contributes` keys, config vs. plugin-private state, why a new plugin should ship `"preview": true`, and the two rules that are easy to learn the hard way — a deploy hook must work with no UI, and a raw `invoke()` for a command that isn't a host function fails on every version of moss. The manifest reference in the monorepo's CONTRIBUTING.md was a year stale (it described a webview runtime, example plugins that no longer exist, and omitted nine shipped fields); this file replaces it, and ships in the published package so external authors can actually read it.
- `getKey(name, algorithm)`, `listKeys()`, and `signWithKey(name, payload)` — a keystore for plugin-owned keys. moss holds the key bytes and signs on request; your plugin never receives them. Keys are scoped to your plugin automatically (no id to pass, no other plugin's key reachable) and need no manifest declaration — creating and using your own key spends nothing of anyone else's. `ed25519` (IPNS's key type) and `secp256k1-schnorr`. New `KeyAlgorithm` and `KeyInfo` types. Replaces the never-shipped `identitySign` API.
- `exposeAdvisoryPath()` utility — plugins can read the advisory output path for the current build. (Listed under 0.8.0 below, but never actually included in a published bundle until now.)
- `createMockDialogTracker`, `MockDialogTracker`, and `MockDialogResult` are now exported from `@symbiosis-lab/moss-api/testing`. They were always reachable via `MockTauriContext.dialogTracker` but could not be imported directly, unlike every other mock tracker.
- Topic guide [`docs/runtime-environment.md`](docs/runtime-environment.md) — the QuickJS plugin-runtime contract: available globals (and the missing ones: Web Streams, `crypto.subtle`, DOM), `fetch` shim limits, path-preserving multipart uploads, console→log-level mapping, the env-var allowlist, config merge precedence (`config.json` > `config.toml` > manifest defaults), the plugin keystore for signing instead of WebCrypto, and why green Node-mock tests don't prove QuickJS compatibility.
- Generated API reference at [`docs/api/`](docs/api/README.md) — every exported function, type, and interface, built from source doc comments with TypeDoc. Regenerate with `pnpm run docs`; CI flags a reference that has drifted from the source.

## [0.10.0] - 2026-06-24

_This entry was reconciled retroactively on 2026-08-12 against the published
npm tarball: 0.10.0 shipped without a changelog cut, so the items below sat
under Unreleased for seven weeks after users could already install them._

### Added

- First publish via the open-source release pipeline. moss-api source consolidated into the moss monorepo; CI build pipeline replaces the standalone repo's build setup.
- `httpPostMultipart(url, { textFields, files }, options)` — POST a `multipart/form-data` body (ordered text fields + base64 file parts). Enables binary uploads that the JSON-only `httpPost` cannot express, e.g. uploading image/audio bytes (read via `readSiteFile`) to a syndication target's GraphQL `singleFileUpload`. moss builds the multipart body, generates the boundary, and sets the Content-Type. New `MultipartTextField` / `MultipartFilePart` / `MultipartPostOptions` types.
- First npm appearance of the [0.8.0] items below: `SocialComment`, `contributes.jobs`, and `startTask()` (`exposeAdvisoryPath()` did not make the bundle; it ships in 0.11.0).

### Removed (BREAKING)

- Thirteen exports no plugin has ever called, removed while removing them is still cheap: `isTauriAvailable`, `getMessageContext`, `reportComplete`, `createSymlink`, `readProjectFileBase64`, `listSourceFiles`, `listSocialFiles`, `listPluginFiles`, `waitForEvent`, `isEventApiAvailable`, `updateToast`, `clearPlatformCache`, and `resolveBinary` / `BinaryResolutionError` with their types. Verified against every plugin in both repositories (the monorepo and moss-registry). Each one was a promise the SDK would have had to keep indefinitely for no one; `resolveBinary` was worse than unused — it wrapped `resolve_binary_command`, which is not a QuickJS host function, so any call to it failed on every version of moss. If you need one of these back, open an issue: a request from a real plugin is exactly the evidence that should bring an API into the SDK.
- `utils/window.ts`, a module that exported nothing.

`showBrowserForm` is also uncalled, and stays only because it is already marked `@deprecated` with a migration path (`openBrowserWithHtml()` + explicit `closeBrowser()`); deleting it is the second half of a deprecation, scheduled separately. It is not a form API — it takes raw HTML, exactly like `openBrowserWithHtml`, and adds only lifecycle: hidden submit/cancel listeners, auto-close, and a five-minute timeout. It never solved the reason plugins hand-write panel stylesheets, so its removal costs nothing there.

### Changed (BREAKING)

- `PageNode.unlisted` renamed to `PageNode.draft`. The `unlisted` frontmatter field was removed from moss; page visibility is now expressed via `draft` (a draft renders and is published at its direct URL but is hidden from listings, feeds, sitemap, and navigation).

_Pending publish — cumulative since `0.7.12` (last released on main); full detail under [0.8.0]._

- `SocialComment` social-layer comment type, `contributes.jobs` plugin job descriptor, `startTask()` API, and `exposeAdvisoryPath()` utility.

## 0.10.0

### Minor Changes

- Thanks [@guoliu](https://github.com/guoliu)! - First publish via the open-source release pipeline. moss-api source consolidated into the moss monorepo; CI build pipeline replaces the standalone repo's build setup.

## [0.8.0] - 2026-06-11

_Never published to npm — the `0.8.0` version number was already used by an
unrelated release in January 2026, so this cut skipped npm; its contents first
reached users in 0.10.0 (except `exposeAdvisoryPath`, which ships in 0.11.0)._

### Added

- `SocialComment` type for social-layer comment data (comments written to the platform, not local).
- `contributes.jobs` descriptor: plugins declare job verbs and amount types, normalized at load time.
- `startTask()` API alongside existing `reportProgress` — `TaskHandle` methods no-op when Tauri is unavailable (safe in test/SSR contexts).
- `exposeAdvisoryPath()` utility — plugins can read advisory output path for the current build.

## [0.8.0-rc.1] - 2026-05-29

### Changed

- Source consolidated into the moss monorepo. Build pipeline replaces the standalone repo's build setup. Continues lineage from `@symbiosis-lab/moss-api@0.7.12`.
- `TaskHandle.noOp()` guard added so API methods are safe to call outside Tauri context.
