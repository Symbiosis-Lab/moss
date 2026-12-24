# Moss architecture

A folder of Markdown files is a site. The desktop app, CLI and local server share one engine. Keep CommonMark, YAML frontmatter, wikilinks and Pandoc-style fenced divs and attributes readable in Obsidian, on GitHub and in a plain editor.

Authors can extend a site with HTML, CSS, JavaScript and plugins. If a site needs a workaround or ships less than its hand-built version, fix moss. Keep each rule to one sentence and combine existing concepts before adding one.

## Independent developers

Our design goal is that a developer can build a business on moss as independently as Symbiosis Lab can build seta. For changes to a public interface, show how a second implementation can do the same job using the published contract. Trace who controls the files, service account and credentials. Check that the client can keep editing and publishing after the original developer loses access. Document any step that still requires the default provider.

## What moss touches

An author edits a folder. A visitor sees the published site. Between them, the [build](#when-a-preview-is-safe-to-publish), [publish destination](#where-publish-sends-the-site) and [channel copies](#how-a-page-reaches-a-channel) each have their own decision.

```mermaid
flowchart TD
    folder["Site folder"] --> build["moss-build"]:::crate
    build --> preview["Local preview"]
    build --> check{"Site ready?"}
    check -->|Yes| host["Publish website"]
    check -->|No| wait["Wait for missing inputs or fixes"]
    host --> live["Live site"]
    live --> readers["Readers"]
    live --> copies["Optional channel copies"]
```

## When a preview is safe to publish

A page can be ready while another file is still downloading. Preview can show the last verified page. Publish checks the latest site build, including assets and removals.

<details>
<summary>How preview and upload use the same evidence</summary>

```mermaid
flowchart TD
    input["InputEvidence"]:::symbol --> page{"Page ready?"}
    input --> site{"Latest build complete?"}
    page -->|Yes| show["Show new page"]
    page -->|No| prior["Show verified page or wait"]
    site -->|No| block["Block upload"]
    site -->|Yes| verify["Check outputs, assets and removals"]
```

[Build inputs and preview readiness](docs/reference/build-inputs-and-preview-readiness.md)

</details>

## Where Publish sends the site

[DeployRoute](crates/moss-build/src/deploy/route.rs) uses the first matching destination. A selected deployment plugin takes precedence over an existing hosted site ID.

<details>
<summary>Four publishing routes in priority order</summary>

```mermaid
flowchart TD
    route["DeployRoute"]:::symbol --> pre{"Prebuilt directory?"}
    pre -->|Yes| Prebuilt["Upload as built"]
    pre -->|No| direct{"Direct target?"}
    direct -->|Yes| Direct["Write files to server"]
    direct -->|No| plugin{"Deploy plugin selected?"}
    plugin -->|Yes| Plugin["Plugin publishes"]
    plugin -->|No| Hosted["Build and upload to moss hosting"]
```

The [Seta client](crates/moss-build/src/seta) signs hosted requests with the folder's identity key.

</details>

## How a page reaches a channel

A website can be live while a channel waits for the author. Sending a copy alone uses the published page, even if the local draft has changed.

```mermaid
flowchart TD
    page["Page and folder choices"] --> plan["PostPlan"]:::symbol
    live["Published site"] --> plan
    plan --> record["CopyRecord"]:::symbol
    record --> due{"Due and allowed?"}
    due -->|No| keep["Keep previous outcome"]
    due -->|Yes| send["Channel plugin"]
    send -->|Confirmed| save["Record address"]
    send -->|Editor opened| author["Wait for author"]
    send -->|Uncertain| verify["Check before retrying"]
```

<details>
<summary>Why a lit button can stay out of a send</summary>

[`Asked::new`](crates/moss-build/src/syndication.rs) gives page choices precedence over inherited choices. The [desktop](apps/desktop/app/workflows/publication/publication-manager.ts) can keep an open draft lit without selecting it again. To see which targets an earlier press sent, inspect its request. The current button state cannot tell you.

```mermaid
flowchart TD
    choice["Saved choice and copy status"] --> ui["Desktop selection"]
    actions["Pending actions and account checks"] --> ui
    ui --> mark["Button appearance"]
    ui --> selected{"Selected to send?"}
    selected -->|Yes| request["Include in request"]
    selected -->|No| wait["Leave out"]
```

</details>

<details>
<summary>What happens when a page changes during a read</summary>

[ChannelChoices](apps/desktop/app/workflows/publication/channel-choices.ts) checks the folder, source and read sequence. Returning to the same file still invalidates the earlier read.

```mermaid
sequenceDiagram
    participant A as Author
    participant C as Channel choices
    participant F as Files
    A->>C: Open A
    C->>F: Read choices for A
    A->>C: Visit B, then return to A
    C->>F: Read A again
    F-->>C: First answer
    C->>C: Discard obsolete answer
    F-->>C: Current answer
    C-->>A: Show current choices
```

</details>

<details>
<summary>What Publish checks before sending</summary>

[Publish](apps/desktop/app/workflows/deploy/deploy-handler.ts) captures the page and destinations. [Preflight](apps/desktop/app/workflows/deploy/pre-publish-gates.ts) can remove a destination. Switching pages cannot add one to the captured selection. A whole-post request can include other due copies of that post.

```mermaid
sequenceDiagram
    participant A as Author
    participant D as Desktop
    participant E as Engine
    A->>D: Publish
    D->>D: Capture selection and check copies
    alt No targets or attempt replaced
        D-->>A: Stop
    else Gate needs an answer
        D-->>A: Show issue
        A->>D: Cancel or retry
    else Ready
        opt Website selected
            D->>E: Deploy verified build
            E-->>D: Site result
        end
        opt Site ready or copies use a previous URL
            D->>D: Offer newsletter if selected
            D->>E: Request copies
        end
    end
```

</details>

<details>
<summary>What to check before retrying</summary>

The [send loop](crates/moss-build/src/syndication/send.rs) opens editors one at a time. Other channels can run independently. Check the [receipt](apps/desktop/app/workflows/deploy/receipt-copies.ts) and provider before retrying. An editor can close before delivery is confirmed.

```mermaid
sequenceDiagram
    participant E as Engine
    participant L as Local records
    participant P as Provider
    participant R as Receipt
    E->>L: Save prerequisites when required
    alt Required save fails
        E-->>R: Held before send
    else Send allowed
        E->>P: Send copy
        P-->>E: Outcome
        E->>L: Save result
        alt Confirmed remotely but save failed
            E-->>R: Confirmation with local warning
        else Saved
            E-->>R: Recorded outcome
        end
    end
```

</details>

## Crates

| Crate | Owns | Boundary |
|---|---|---|
| `moss-core` | Markdown, page structure and editing rules | Pure Rust, no I/O or async runtime |
| `moss-bindings` | WebAssembly and Swift access to core | No build engine or I/O |
| `moss-build` | Build, preview, plugins and publishing | No GUI dependencies |
| `moss-cli` | Command line | Uses the engine through `moss-build` |
| `moss-desktop` | Windows, menus and native commands | Independent of the CLI |
| `moss-server` | Local browser editor and preview | Independent of desktop and GUI |

## Dependency direction

Keep `moss-core`, `moss-build` and `moss-cli` independent of the desktop app and `moss-server`. They must never depend on either host, reference its paths or assume it exists.

Hosts supply services through [HostPorts](crates/moss-build/src/build/ports/host.rs). For math and diagrams, [the build pipeline](crates/moss-build/src/build/markdown/pipeline.rs) implements [`RenderHooks`](crates/moss-core/src/ast/hooks.rs) from `moss-core`.

<details>
<summary>Crate dependencies</summary>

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

Run `node scripts/gen-architecture-diagrams.mjs --check` to verify the graph and diagram references.

</details>

## `moss-build/src` module map

<details>
<summary>Find the module that owns a change</summary>

- `advisory` — recovery messages for long-running jobs
- `build` — scanning, rendering and staged output
- `cli` — CLI commands and guidance
- `commands` — typed commands shared by hosts
- `config` — site configuration and migrations
- `deploy` — upload checks, progress and deployment records
- `editor` — source files, history and assets
- `engine` — QuickJS plugin execution
- `i18n` — language detection and translation
- `identity` — site keys and storage
- `infra` — atomic writes and shared file utilities
- `moss_paths` — build directory layout
- `nested_roots` — boundaries between sites and mounted folders
- `ops` — preview server and file watching
- `platform` — cloud files and OS integration
- `plugins` — installation, registry and lifecycle
- `seta` — hosting API and request signing
- `syndication` — channel choices, sends and records
- `system` — sessions, proxies and downloads
- `tasks` — task registry and progress
- `templates` — page template storage
- `types` — shared build types
- `vault` — path aliases and plugin filesystem access
- `vault_root` — site root identity

</details>

## Where new code goes

Extend the module that owns the behavior. Move code only when another change already needs to touch it. Derive public content through `SourcePolicy::public_source` and cover new outputs in `members_public_test` so private text stays private.

### Before adding an abstraction

Do at least two real callers need it today? What would it cost to remove? What test would show the design is wrong?

## Size rules

[Measure what a feature adds](docs/reference/operating/feature-cost.md) on one architecture at a time. Both Mac architectures read the same signed data packs from the application resources. Standalone binaries carry their own packs.

The [ratchet script header](scripts/ratchet.mjs) defines the exact rules. Set a ceiling above 800 production lines per file or 200 per function. Explain every increase. Record a disposition in `oversized{}` for files over 1,000 lines, functions over 500 lines and directories with 30 or more direct children. Any `waits_on` must name a repository-relative path.

<details>
<summary>Other checks</summary>

- Use `data_tables{}` to exempt vocabulary files from the file limit. The ratchet checks function and branch density.
- Justify new production dependencies and use shared UI tokens for corners and shadows.
- Avoid byte offsets that can split a UTF-8 character. Check existing slices with `node scripts/ratchet.mjs slices`.
- Check generated pages with `cargo test -p moss-build --test snapshot_tests`.

</details>

## Known debt

<details>
<summary>Oversized functions and files</summary>

Update the [baseline](scripts/ratchet-baseline.open.json) and run `node scripts/ratchet.mjs docs` to refresh this list.

<!-- ratchet:known-debt:start -->
Functions over 500 code lines:

| Function | Code lines | Disposition |
|---|---:|---|
| `crates/moss-build/src/build/render/blocking.rs::generate_blocking_content_for_build` | 1804 | One function runs the whole blocking build in sequence: source scan, page map, note IDs, content graph and folder languages, theme and assets, the authored page loop, generated term, place and index pages, feeds and sitemap, then the hand-off to the background context; the phases share mutable state (the pending manifest, warnings, source records) instead of passing results. Fix the state model first: give each phase an explicit result (source set, authored pages, generated pages, site files) that the next phase and the background context consume, then split along those results. |
| `crates/moss-desktop/src/infra/app_strings.rs::app_t` | 714 | One match from string key to the app's interface text in each language: a lookup table written as a function, moved unchanged with the desktop app. It retires when the strings move to the catalog files the web interface already reads. |
| `crates/moss-build/src/build/pipeline.rs::build_inner` | 688 | Numbered steps and the background dispatch in one body: the preview rest point, previous hashes, staging prepare and sweep, the blocking render, slot injection, hash comparison, then the hand-off to the background phase, each step reading what the last left in locals. Give each step an explicit result (staging plan, rendered stage, change set) so the background hand-off takes a change set instead of a dozen locals. |
| `crates/moss-build/src/build/markdown/pipeline.rs::process_markdown_file` | 649 | The body is already numbered phases (parse to the typed AST, wikilink embeds, URL resolution, hero extraction, cover image capture, an unresolved-URL safety net, render through the hooks) plus a raw-media warning pass, threading local variables between them. Introduce one typed-document record (AST, hero, cover image, diagnostics) that each phase takes and returns, then lift each phase into a function over it. |
| `packages/moss-ui/src/ui/editor/editor-main.ts::init` | 520 | The initializer wires the editor session, host events and controls in one lifetime. Give that lifetime explicit ownership and cleanup before extracting groups of subscriptions. |
| `crates/moss-build/src/build/render/html.rs::render_page` | 505 | One function decides the page's facts (template kind, locator placement, indexability, title, share card, date line), then composes the body for every page kind and fills the shell. Compute one page-facts record at the top, give each body kind (article, folder index, home) its own function returning its fragments (head extras, article, sidebar, post-article), and let the shell fill take only those fragments. |

Files over 1000 code lines:

| File | Code lines | Disposition |
|---|---:|---|
| `crates/moss-build/src/build/render/blocking.rs` | 2108 | The blocking build coordinates source readiness, parsing, typed document preparation, and distinct authored, term, and place bodies. Folder planning and common page chrome now have single owners; further reduction should give document preparation an explicit result consumed by those body renderers. |
| `packages/moss-ui/src/ui/editor/editor-main.ts` | 2000 | The editor entry coordinates document loading, focus, history and host events. Give the document session one explicit state record before separating its event wiring. |
| `packages/moss-ui/src/ui/editor/chip-bar.ts` | 1700 | The chip bar combines field rendering, parsing, dropdown state and keyboard handling. Separate the field state from its renderers before splitting the controller. |
| `crates/moss-build/src/build/media/image.rs` | 1598 | The image half of media conversion: WebP encode, EXIF, resize, CAS store, dispatched on threads under a megapixel budget. It shares output registration and the coherence summary with video through output_emit; its dispatch, concurrency and state model differ on purpose, so no further shared skeleton is planned. |
| `crates/moss-core/src/ast/parser.rs` | 1426 | The one function that walks every pulldown_cmark::Event variant into the typed AST, including heading-ID assignment; retires only if event handling splits by node kind, which would scatter a single parse pass across several files for no behavior change. |
| `crates/moss-core/src/ast/shortcode_extract.rs` | 1413 | Pre-parse :::shortcode extraction has to walk the source once, skip every kind of inert region, and track nested opener/closer state together, so the pass doesn't decompose along the shortcode-type boundary it would naturally be split on. |
| `apps/desktop/app/workflows/deploy/deploy-handler.ts` | 1400 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `crates/moss-build/src/build/media/video.rs` | 1389 | The video half of media conversion, grown by a long tail of individually necessary fixes (poster repair, HLS ladder capping and healing, CAS-oid threading): a 2-permit semaphore with superseding runs. It shares output registration and the coherence summary with image through output_emit; its dispatch, concurrency and state model differ on purpose, so no further shared skeleton is planned. |
| `crates/moss-build/src/build/pipeline.rs` | 1367 | The run()/build() entry point for every build path (CLI, GUI, preview, watch), covering the blocking and background phases end to end. Most of it is build_inner, whose decomposition is written in the lines_per_function disposition; the file shrinks as that function does. |
| `packages/moss-ui/src/ui/preview/progress/progress-panel.ts` | 1346 | The progress panel owns build and publish state, task subscriptions and rendering. Express its lifecycle as explicit state transitions before separating the renderers. |
| `crates/moss-build/src/build/markdown/pipeline.rs` | 1300 | The sole markdown-to-HTML entry point, process_markdown_file (one long function whose phases are already numbered), plus URL classification and prettification. It shrinks by giving each phase its own result instead of locals shared across the function; moving URL handling to another file would only relocate it. |
| `crates/moss-build/src/build/media/pipeline.rs` | 1200 | Asset staging and cleanup share this module. Source HTML staging returns typed output and source records before readiness; the deferred walk reuses its caches and entry writer, then prunes its live asset records. The remaining decomposition is between asset placement and permitted stale-file cleanup, which have separate callers and bookkeeping. |
| `packages/moss-ui/src/ui/preview/preview-manager.ts` | 1199 | The preview coordinates navigation, host events, frame state and recovery. Separate frame lifecycle state from navigation before decomposing its event handlers. |
| `crates/moss-build/src/build.rs` | 1195 | Crate root: dozens of submodule declarations plus the single run_pipeline entry point (zero-flicker staging, seal, ship, generation GC) that the rest of build/ hangs off of; deliberately free of any GUI-framework dependency via the HostPorts ports. run_pipeline_body (about 440 code lines) is most of it: one scan, the process hooks, the native process phase, then the build. The scan is a single value now, so the phases can move to their own file. |
| `apps/desktop/app/settings/sections/deployment.ts` | 1191 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `apps/desktop/app/app.ts` | 1181 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `apps/desktop/app/settings/sections/geo-paths.ts` | 1136 | Moved unchanged with the desktop app, where it already stood at this size; the move restructures no app code. Splitting it is app work that follows the move, starting from the long functions listed in lines_per_function. |
| `packages/moss-ui/src/ui/editor/tree/controller.ts` | 1079 | The tree controller coordinates selection, refresh, edit sessions and host actions. Reduce its shared mutable state before separating the remaining coordination methods. |
<!-- ratchet:known-debt:end -->

</details>
