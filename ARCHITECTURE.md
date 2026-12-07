# Architecture

What each crate in this repository is for, what it may depend on, and where new code goes. Read it before creating or moving a file.

## What moss is designed for: a low floor and a high ceiling

The floor is how little a person must learn to make a simple site. It should be close to nothing moss-specific: a folder of markdown files is the site, the folders are its structure, and the syntax is the one other tools already read — CommonMark, YAML frontmatter, wikilinks, pandoc-style fenced divs and attributes. A site written for moss should read correctly in Obsidian, on GitHub or in a plain editor, and a folder written for those should build in moss.

The ceiling is what a site can ship. Anything a hand-built website can put on the web, a moss site can put there too. Where markdown cannot say something, there is an escape hatch — raw HTML in a page, a partial, the theme's own CSS and JavaScript, a plugin — and the hatch is still a better place to author than starting from scratch: the words stay in markdown a person can read and edit, and moss keeps doing everything else (images, navigation, feeds, publishing).

Both hold at once, and neither is bought with the other. A capability that makes a simple site learn new syntax raises the floor; a convenience that makes some web feature impossible lowers the ceiling. When a site built with moss has to ship less than its hand-built version, or reach it only through a workaround, that is a moss defect, and it is fixed in moss rather than in the site. The logic stays small enough to say: a rule fits in one sentence ("a `footer.md` at the top of the site is the footer"), and a feature composes concepts moss already has before it adds a new one.

Real sites are the test. Each site built with moss is checked against both goals: which simple parts needed anything moss-specific, and which parts of the design moss could not ship.

## What moss touches

```mermaid
---
title: moss and the systems around it
---
flowchart LR
    author(["an author"])
    folder[/"a site folder<br/>markdown, with .moss/ beside it"/]
    cli["moss-cli<br/>the command-line binary"]:::crate
    ports{{"HostPorts<br/>the seam a host drives the build through"}}:::symbol
    build["moss-build<br/>build, preview server, publish"]:::crate
    engine["crates/moss-build/src/engine<br/>the QuickJS plugin engine"]:::path
    registry["REGISTRY_ORIGIN<br/>the plugin registry"]:::symbol
    browser(["a browser<br/>the live preview"])
    hosting["the hosting service<br/>sites, domains, DNS, CDN, TLS"]
    elsewhere["another destination<br/>wherever a deploy plugin publishes"]
    visitors(["visitors"])

    author -->|edits| folder
    cli --> ports --> build
    build -->|"watches, builds"| folder
    build -->|"serves on loopback HTTP"| browser
    build -->|"publishes over HTTPS, signed"| hosting
    build -->|"runs plugins in"| engine
    registry -.->|"installs plugins into"| engine
    engine -->|"a deploy plugin publishes"| elsewhere
    hosting -->|serves| visitors
```

The author edits a folder; `moss-build` watches it, builds it and serves the result to a browser on loopback. A publish takes one of the routes `deploy::route::DeployRoute` names: moss builds and seals the site and uploads it to the hosting service over HTTPS, each request signed with the folder's identity keypair (`seta`); or it uploads a directory another tool built to the hosting service, without running its own build; or it hands the whole publish to a deploy plugin. Plugins run in the QuickJS engine and are installed from the one origin `REGISTRY_ORIGIN` names. Any program that links `moss-build` can host all of this through `HostPorts` and the ports beside it in `build/ports`; `moss-cli` is the one in this repository.

## Crates

| Crate | What it's for | What it must never depend on |
|---|---|---|
| `moss-core` | pure Rust: source-folder editing policy, markdown parsing, frontmatter typing, schema validation, wikilink/embed resolution, site-config interpretation (`[site] lang`, `[terms]`, the page-facing plugin manifest fields), the design-token and HTML-class contract, the interface strings chrome draws in each language, the page map from paths and frontmatter (folder homes, addresses, duplicate-address resolution, a file name's language, what a page takes from the folder homes above it: `cascade:` and `search_engines: false`), a page's description and excerpt from its markdown, and the whole-site page passes (series navigation) over the `SitePage` trait the build's document and a host's page both implement | filesystem I/O, network I/O, any async runtime |
| `moss-bindings` | the JSON boundary moss-core's page and source-edit APIs cross into WebAssembly and Swift | moss-build, any I/O |
| `moss-build` | everything that runs without a window: the build pipeline (scan → render → emit), the preview server, the publish path, the plugin engine, the HTTP client for the hosting service | any GUI toolkit, direct or transitive (no Tauri, no wry, no webview) |
| `moss-cli` | the `moss` binary | anything beyond `moss-build` — it links `moss-build` only, never `moss-core` directly |
| `moss-desktop` | the desktop app's native side: windows, menus, the updater, and the commands its webviews call | `moss-cli` |
| `moss-server` | serves a folder's preview and editor to a browser, without a window | any GUI toolkit, `moss-desktop` |

`moss-core` carries no rendering engine of its own: it is published to crates.io (`publish = true` in its `Cargo.toml`), so every dependency it adds is a commitment every consumer's `Cargo.lock` inherits, and an engine with embedded fonts or a rasterizer — math typesetting (RaTeX, pinned in `moss-build`'s `Cargo.toml`) and the place map (resvg/usvg plus an embedded tile pack) — stays out; both live in `moss-build` instead and reach page output through `moss-core`'s `RenderHooks` trait, whose `render_math` default just emits the plain escaped-source fallback rather than typesetting anything.

## Dependency direction

The engine depends on nothing that uses it: not the CLI, not the desktop app, not any other consumer.

<!-- architecture:crate-graph:start -->
<!-- Generated by `node scripts/gen-architecture-diagrams.mjs` from `cargo metadata`; do not hand-edit. -->

```mermaid
---
title: The crates. An arrow points at what a crate depends on.
---
flowchart LR
    moss_bindings["moss-bindings"]:::crate
    moss_build["moss-build"]:::crate
    moss_cli["moss-cli"]:::crate
    moss_core["moss-core"]:::crate
    moss_desktop["moss-desktop"]:::crate
    moss_server["moss-server"]:::crate
    moss_bindings --> moss_core
    moss_build --> moss_core
    moss_cli --> moss_build
    moss_desktop --> moss_build
    moss_desktop --> moss_core
    moss_server --> moss_build
```

<!-- architecture:crate-graph:end -->

`node scripts/gen-architecture-diagrams.mjs` writes the graph above from `cargo metadata`, and `--check` fails when it is stale, when a diagram in this file does not parse in [pele](https://pele.run/) (the Mermaid renderer the diagrams are drawn for; GitHub draws the same source with Mermaid), or when a node marked `:::crate`, `:::path` or `:::symbol` names a crate, file or item that does not exist.

The desktop app (`crates/moss-desktop`, with its windows in `apps/desktop`) and `crates/moss-server` use the engine, never the other way around: nothing in `moss-core`, `moss-build` or `moss-cli` may depend on them, reference their paths or assume they exist. `apps/desktop/scripts/check-crate-dag.mjs` checks the crates' half of that.

## `moss-build/src` module map

One line each, matching `crates/moss-build/src/lib.rs` as it stands today:

- `advisory` — the recovery/advisory vocabulary shared by every long-running job producer (build, domain, deploy, plugins); pure values, no I/O.
- `config` — the `.moss/config.toml` reader, the pure migration transform, and the one write primitive shared by the CLI and the compiler.
- `moss_paths` — owns the on-disk build layout: the paths every build generation writes to.
- `nested_roots` — detects and classifies nested moss roots, so a build never treats a cloud mount, a home directory, or a folder that is itself a site as safe to descend into.
- `vault_root` — the compiler's root identity: which folder is the site being built.
- `build` — the compiler itself: scan → render → emit, the staging/generations build-directory model, file watching. How it records the inputs it read and decides when the preview may show a render: [build inputs and preview readiness](docs/reference/build-inputs-and-preview-readiness.md).
- `commands` — the engine's command table: every command a moss UI sends, one typed function each, and the `CommandHost` a transport supplies (the HTTP carrier's `Session`, or a host's in-process one).
- `editor` — the editor backend: path resolution, source I/O and history, source-asset bytes; delegates pure file policy to `moss-core::source_edit`.
- `engine` — the QuickJS plugin execution engine.
- `i18n` — language detection, UI string translation, and translation linking for multilingual sites.
- `ops` — long-running processes over a built site: the preview server (`ops/serve`) and the file-watch debouncer (`ops/watch`).
- `tasks` — the task/progress primitive: the registry, the plugin-task router, and the wire snapshot sent to any frontend.
- `types` — data types shared across the build tree.
- `cli` — CLI-facing pieces that ride the build itself: agent-guidance sync, the `describe`/`doctor`/`list` commands, the shared command table.
- `deploy` — the windowless half of publishing: the upload latch, the upload window, the mass-removal safety gate, progress reporting, the landed-publish record.
- `identity` — vault identity: the keypair vocabulary, the on-disk identity service, the file-based keystore.
- `infra` — shared infrastructure the build tree and the plugin runtime both reach: atomic file writers, the advisory display vocabulary, the app-data directory resolver, the surgical `config.toml` editor.
- `platform` — cloud-file materialization primitives (today: macOS file-provider I/O policy and file coordination), and the moss folder icon a full build gives a site's root folder.
- `seta` — the HTTP client for the hosting service: sites, domains, newsletter, DNS, CDN, TLS, request signing.
- `plugins` — the plugin vocabulary, the bundled-plugin installer and registry client, and the plugin manager runtime.
- `system` — small OS-facing utilities the build tree needs: per-folder session state, proxy resolution, a resumable verified download, "reveal in file manager".
- `vault` — the vault family's crossed members: path aliases and the plugin-facing filesystem sandbox.

## Size rules

A Rust or TypeScript source file (tests excluded) whose production code-line count exceeds 800 needs a baseline entry in `scripts/ratchet-baseline.open.json`: a ceiling that is a multiple of 100. Code lines exclude blank lines and comment-only lines, so a file is not penalised for documenting itself; a line with code and a trailing comment counts. The ceiling can only shrink, except through an explicit, reasoned `accept`. A file over 1000 code lines needs a further, written disposition: a one-line reason (and what would retire it) in the baseline's `prod_lines_per_file.oversized{}` map, the same shape a directory with 30 or more direct children already needs. A file over that line with no disposition is red; a disposition whose file has dropped back to 1000 lines or under is stale, and `tighten` removes it.

A file whose length measures a vocabulary rather than logic (a table of component classes, schema fields or UI strings) is listed with a reason in `prod_lines_per_file.data_tables{}` and is exempt from both limits. `check` re-verifies every listed file on each run: at most 5 function definitions and at most 2 branch points per 100 code lines, so logic cannot hide in a table; a file that breaks a bound turns red and says which.

A file ceiling alone invites moving code around a long function without improving it, so a second row measures functions: every production function over 200 code lines is keyed `<path>::<fn name>` and gets a ceiling banded to 50 that can only shrink, with the same `tighten` and `accept --path <path>::<fn name>` mechanics. A function over 500 code lines needs a written disposition in that row's `oversized{}` saying what decomposition it needs. A disposition that waits on something is written `{"reason": "...", "waits_on": "<repo-relative path>"}`: `check` is red once that path exists, and red for prose that says it waits without naming a path. `scripts/ratchet.mjs check` enforces all of this; see that script's own header for the exact rules and commands. The Known-debt list below is generated from the `oversized{}` maps by `node scripts/ratchet.mjs docs`, and `check` fails if it has drifted — edit the baseline to change it, not this file directly.

Each crate's production dependencies (`[dependencies]` and `[target.*.dependencies]`) are counted the same way: the count can only shrink, and a new dependency needs an `accept` whose reason says what needs it, since one direct entry can bring in hundreds of transitive crates.

Byte-index slices of a `&str` (`&s[..n]`) panic when `n` falls inside a multi-byte character, so moss-core denies `clippy::string_slice` in production code. moss-build and moss-cli do not, and a count per crate (`string_slices_per_crate`) lets existing slices be fixed one at a time while no new one lands: `node scripts/ratchet.mjs slices` measures it with a clippy build (so `check` only validates the row's shape), `--tighten` lowers it, and `--accept "<reason>"` raises it.

A corner or a shadow in the shared UI is a token, so the surfaces that share one stay alike when it changes. `raw_radius_shadow_ui` counts the `border-radius` and `box-shadow` declarations under `packages/moss-ui/src/ui` whose value reads no custom property (square corners and a circle's `50%` aside); the count can only shrink, and the pre-commit hook runs `check`, so a new literal is refused at the commit that adds it.

## Where new code goes

New code lands in the module that already owns the concern it touches. A relocation — moving existing code to a different module — is never scheduled for its own sake; it happens only alongside a change that already has a reason to touch that code.

Code that reads a page's source to derive anything a reader can see (HTML, a listing, search, a feed, Open Graph, `llms.txt`, the archived source, a transclusion) reads it through `MemberCascade::public_source`, never the raw file, so members-only text stays out of it. A new derived output is added to `members_public_test`, whose site tries every leak path and searches the whole output for a private sentinel.

## Before adding an abstraction

Three questions, answered before building: how many real callers exist today (two or more)? What does undoing it cost? What observable event would prove it wrong?

## Known debt

Every function over 500 code lines, then every file over 1000 (tests excluded, counted the same way `scripts/ratchet.mjs` counts them), with the reason recorded for it in `scripts/ratchet-baseline.open.json`'s `lines_per_function.oversized{}` and `prod_lines_per_file.oversized{}`. Generated by `node scripts/ratchet.mjs docs` — edit the baseline, then regenerate, rather than editing the table below by hand; `scripts/ratchet.mjs check` fails if the two disagree.

<!-- ratchet:known-debt:start -->
Functions over 500 code lines:

| Function | Code lines | Disposition |
|---|---:|---|
| `crates/moss-build/src/build/render/blocking.rs::generate_blocking_content_for_build` | 1774 | One function runs the whole blocking build in sequence: source scan, page map, note IDs, content graph and folder languages, theme and assets, the authored page loop, generated term, place and index pages, feeds and sitemap, then the hand-off to the background context; the phases share mutable state (the pending manifest, warnings, source records) instead of passing results. Fix the state model first: give each phase an explicit result (source set, authored pages, generated pages, site files) that the next phase and the background context consume, then split along those results. |
| `crates/moss-build/src/build/pipeline.rs::build_inner` | 676 | Numbered steps and the background dispatch in one body: the preview rest point, previous hashes, staging prepare and sweep, the blocking render, slot injection, hash comparison, then the hand-off to the background phase, each step reading what the last left in locals. Give each step an explicit result (staging plan, rendered stage, change set) so the background hand-off takes a change set instead of a dozen locals. |
| `crates/moss-desktop/src/infra/app_strings.rs::app_t` | 666 | One match from string key to the app's interface text in each language: a lookup table written as a function, moved unchanged with the desktop app. It retires when the strings move to the catalog files the web interface already reads. |
| `crates/moss-build/src/build/markdown/pipeline.rs::process_markdown_file` | 650 | The body is already numbered phases (parse to the typed AST, wikilink embeds, URL resolution, hero extraction, cover image capture, an unresolved-URL safety net, render through the hooks) plus a raw-media warning pass, threading local variables between them. Introduce one typed-document record (AST, hero, cover image, diagnostics) that each phase takes and returns, then lift each phase into a function over it. |
| `packages/moss-ui/src/ui/editor/editor-main.ts::init` | 523 | The initializer wires the editor session, host events and controls in one lifetime. Give that lifetime explicit ownership and cleanup before extracting groups of subscriptions. |
| `crates/moss-build/src/build/render/html.rs::render_page` | 505 | One function decides the page's facts (template kind, locator placement, indexability, title, share card, date line), then composes the body for every page kind and fills the shell. Compute one page-facts record at the top, give each body kind (article, folder index, home) its own function returning its fragments (head extras, article, sidebar, post-article), and let the shell fill take only those fragments. |

Files over 1000 code lines:

| File | Code lines | Disposition |
|---|---:|---|
| `crates/moss-build/src/build/render/blocking.rs` | 2078 | The blocking build coordinates source readiness, parsing, typed document preparation, and distinct authored, term, and place bodies. Folder planning and common page chrome now have single owners; further reduction should give document preparation an explicit result consumed by those body renderers. |
| `packages/moss-ui/src/ui/editor/editor-main.ts` | 1898 | The editor entry coordinates document loading, focus, history and host events. Give the document session one explicit state record before separating its event wiring. |
| `packages/moss-ui/src/ui/editor/chip-bar.ts` | 1693 | The chip bar combines field rendering, parsing, dropdown state and keyboard handling. Separate the field state from its renderers before splitting the controller. |
| `crates/moss-build/src/build/media/image.rs` | 1644 | The image half of media conversion: WebP encode, EXIF, resize, CAS store, dispatched on threads under a megapixel budget. It shares output registration and the coherence summary with video through output_emit; its dispatch, concurrency and state model differ on purpose, so no further shared skeleton is planned. |
| `crates/moss-core/src/ast/shortcode_extract.rs` | 1414 | Pre-parse :::shortcode extraction has to walk the source once, skip every kind of inert region, and track nested opener/closer state together, so the pass doesn't decompose along the shortcode-type boundary it would naturally be split on. |
| `crates/moss-build/src/build/media/video.rs` | 1400 | The video half of media conversion, grown by a long tail of individually necessary fixes (poster repair, HLS ladder capping and healing, CAS-oid threading): a 2-permit semaphore with superseding runs. It shares output registration and the coherence summary with image through output_emit; its dispatch, concurrency and state model differ on purpose, so no further shared skeleton is planned. |
| `crates/moss-core/src/ast/parser.rs` | 1383 | The one function that walks every pulldown_cmark::Event variant into the typed AST, including heading-ID assignment; retires only if event handling splits by node kind, which would scatter a single parse pass across several files for no behavior change. |
| `crates/moss-build/src/build/pipeline.rs` | 1354 | The run()/build() entry point for every build path (CLI, GUI, preview, watch), covering the blocking and background phases end to end. Most of it is build_inner, whose decomposition is written in the lines_per_function disposition; the file shrinks as that function does. |
| `apps/desktop/app/workflows/deploy/deploy-handler.ts` | 1350 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `packages/moss-ui/src/ui/preview/progress/progress-panel.ts` | 1345 | The progress panel owns build and publish state, task subscriptions and rendering. Express its lifecycle as explicit state transitions before separating the renderers. |
| `crates/moss-build/src/build/markdown/pipeline.rs` | 1299 | The sole markdown-to-HTML entry point, process_markdown_file (one long function whose phases are already numbered), plus URL classification and prettification. It shrinks by giving each phase its own result instead of locals shared across the function; moving URL handling to another file would only relocate it. |
| `apps/desktop/app/settings/sections/deployment.ts` | 1217 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `crates/moss-build/src/build/media/pipeline.rs` | 1196 | Asset staging and cleanup share this module. Source HTML staging returns typed output and source records before readiness; the deferred walk reuses its caches and entry writer, then prunes its live asset records. The remaining decomposition is between asset placement and permitted stale-file cleanup, which have separate callers and bookkeeping. |
| `crates/moss-build/src/build.rs` | 1192 | Crate root: dozens of submodule declarations plus the single run_pipeline entry point (zero-flicker staging, seal, ship, generation GC) that the rest of build/ hangs off of; deliberately free of any GUI-framework dependency via the HostPorts ports. run_pipeline_body (about 440 code lines) is most of it: one scan, the process hooks, the native process phase, then the build. The scan is a single value now, so the phases can move to their own file. |
| `packages/moss-ui/src/ui/preview/preview-manager.ts` | 1150 | The preview coordinates navigation, host events, frame state and recovery. Separate frame lifecycle state from navigation before decomposing its event handlers. |
| `apps/desktop/app/app.ts` | 1150 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `apps/desktop/app/settings/sections/geo-paths.ts` | 1136 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `packages/moss-ui/src/ui/editor/tree/controller.ts` | 1071 | The tree controller coordinates selection, refresh, edit sessions and host actions. Reduce its shared mutable state before separating the remaining coordination methods. |
| `crates/moss-desktop/src/system/stack_install.rs` | 1017 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
<!-- ratchet:known-debt:end -->

None of these are a waiver by design; each is unfinished decomposition, tracked (and only allowed to shrink) through the baseline referenced above.

Build output is checked byte-for-byte by a snapshot suite: `crates/moss-build/tests/snapshot_tests.rs`, with fixtures under `crates/moss-build/tests/fixtures/snapshot-sites/`. Run it with `cargo test -p moss-build --test snapshot_tests`; regenerate the fixtures with `SNAPSHOTS=overwrite cargo test -p moss-build --test snapshot_tests`.
