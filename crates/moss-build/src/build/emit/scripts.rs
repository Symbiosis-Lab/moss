//! Site runtime scripts: hashing and emission for every `_moss/js/*.js`.
//!
//! One emit family, one owner. Before 2026-08-04 this lived as seven
//! near-identical pairs in `blocking.rs` — a `load_js_asset` + hash block near
//! line 1020 and an `if gate { BuildContext::…emit(…) }` block near line 2820,
//! 1,800 lines apart, with the `<script>` tag built in a third file. Adding an
//! eighth (`share-card`) that way is exactly the "more code in `blocking.rs`"
//! the `emit/` layout exists to prevent.
//!
//! ## What this module owns, and what it does not
//!
//! It owns **which scripts exist, what gates them, what bytes go to disk, and
//! — for the shell block — the order and `defer` of their `<script>` tags**.
//! Rendering one tag is still `assets/paths.rs`'s job
//! ([`PathResolver::runtime_js_tag`]); this module decides which tags the
//! block contains. Until 2026-08-28 the block was six template variables, so
//! each script cost a hash `let`, a tag `let`, a `ShellVars` field and a
//! `shell.rs` mapping — twice over, because `render/html.rs` paid for the
//! same set again on the isolated-page path.
//!
//! ## Eager and lazy
//!
//! [`Load::Shell`] and [`Load::Placed`] scripts get a `<script src>` in the
//! page — the difference is only who writes the tag. [`Load::Lazy`] ones are
//! emitted and then fetched on demand by an `import()` in the runtime:
//! `share-card`, whose 12.4 kb of canvas rendering ran on no page until a
//! reader selected text and tapped Share, and `hls.js`, which only a browser
//! with MSE and no native HLS ever needs. [`Load::ThemeApi`] ones are fetched
//! the same way, when a theme calls for them. Both are `format: "esm"` in
//! `scripts/build-backend-scripts.mjs`; the rest are `iife`.

use crate::build::assets::paths::{compute_binary_hash, PathResolver};
use crate::build::render::html::load_js_asset;
use crate::build::served_path::ServedPath;
use crate::build::types::{PageFeatures, SiteAssets};
use crate::infra::packs::{Pack, PackError};

/// How a script reaches the browser, and — for the eager ones — who places
/// its tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// In the shell's runtime `<script>` block, in table order, with this
    /// `defer`. [`ScriptAssets::shell_tags`] builds the whole block.
    Shell { defer: bool },
    /// Eager, but placed by a template of its own rather than by that block:
    /// `theme` rides `{js_path}` because its tag also carries the lazy chunks'
    /// URLs. A `Placed` script may still appear in the shell block's
    /// *company* on another template — `search` is emitted onto the media page
    /// next to `fullscreen`, which that page also places itself — which is why
    /// placement is not one exclusive location.
    Placed,
    /// Fetched by a runtime `import()`. The URL is published to the runtime on
    /// a `data-` attribute, since the source cannot know the content hash.
    Lazy,
    /// Fetched by an `import()` behind a `mossTheme` function the theme's own
    /// script calls; the URL is on the `mossTheme` tag.
    ThemeApi,
    /// Written into the page as an inline `<script>` at the end of `<header>`,
    /// with no file: it runs once the stylesheets in `<head>` have arrived and
    /// before anything below the masthead is parsed. The shell's `rel="expect"`
    /// link holds the first paint for it; a browser without that may paint first.
    /// [`ScriptAssets::inline_tags`] builds the block.
    Inline,
}

impl Load {
    /// Whether the script is an ES module an `import()` fetches, with no tag of its own.
    pub fn is_imported(self) -> bool {
        matches!(self, Load::Lazy | Load::ThemeApi)
    }
}

/// One runtime script and the fact that turns it on.
pub struct SiteScript {
    /// Basename. Becomes `_moss/js/<name>.<hash>.js`, and for a lazy script
    /// also its pointer's attribute, `data-<name>`, which its reader looks up.
    pub name: &'static str,
    pub source: Source,
    /// Reads the site-level fact that gates this script.
    pub gate: fn(&SiteAssets) -> bool,
    pub load: Load,
}

/// Where a script's bytes come from.
pub enum Source {
    /// The esbuild output embedded at compile time, re-read from `dev_path`
    /// (under this crate) in a dev build for hot reload.
    Text { dev_path: &'static str, text: fn() -> &'static str },
    /// A data pack, read only by a build that writes the script; its hash is
    /// the pack's digest, so the other builds never open it.
    Pack(Pack),
}

impl SiteScript {
    /// The script's release bytes, embedded or unpacked from its pack.
    pub fn bytes(&self) -> Result<&'static [u8], PackError> {
        match self.source {
            Source::Text { text, .. } => Ok(text().as_bytes()),
            Source::Pack(pack) => crate::infra::packs::unpacked(pack),
        }
    }
}

/// Shell scripts that act only on blocks in a page's own body, linked only
/// from the pages that have one.
const ON_ITS_PAGE: &[(&str, fn(&PageFeatures) -> bool)] = &[("scroll-row", |p| p.scroll_rows)];

/// Every script moss emits into `_moss/js/`.
///
/// A registration table; sibling
/// of `emit::stylesheet::CSS_PARTIALS` and `emit::feature_styles::FEATURE_STYLES`.
/// Totality test: `scripts_tests::every_embedded_script_has_a_row`.
pub const SITE_SCRIPTS: &[SiteScript] = &[
    SiteScript {
        name: "theme",
        source: Source::Text { dev_path: "src/assets/js/theme.js", text: || include_str!("../../assets/js/theme.js") },
        gate: |_| true,
        load: Load::Placed,
    },
    // NOTE: no row for the blueprint placeholder. `asset-placeholder.js` never
    // reaches a published site at all — the preview server injects it into
    // <head> on the way out (`preview::iframe_bridge::inject_placeholder_into_head`),
    // so the placeholder is a local working state and a stranger never sees one.
    // It replaced `thumb-swap`, which did have a row here.
    // Whether the theme lays the masthead out itself, decided before the float
    // layout in site.css paints, where the browser honours the shell's
    // `rel="expect"` link. theme.js re-reads it on every layout.
    SiteScript {
        name: "nav-owned",
        source: Source::Text { dev_path: "src/assets/js/nav/nav-owned.js", text: || include_str!("../../assets/js/nav/nav-owned.js") },
        gate: |_| true,
        load: Load::Inline,
    },
    SiteScript {
        name: "preview",
        source: Source::Text { dev_path: "src/assets/js/preview.js", text: || include_str!("../../assets/js/preview.js") },
        gate: |a| a.link_preview,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "selection",
        source: Source::Text { dev_path: "src/assets/js/selection.js", text: || include_str!("../../assets/js/selection.js") },
        // Comment on selected text rides the same popover as Share and Copy.
        gate: |a| a.selection_tools || a.selection_comments,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "heading-anchor",
        source: Source::Text { dev_path: "src/assets/js/copy/heading-anchor.js", text: || include_str!("../../assets/js/copy/heading-anchor.js") },
        gate: |a| a.heading_anchors,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "math-copy",
        source: Source::Text { dev_path: "src/assets/js/copy/math-copy.js", text: || include_str!("../../assets/js/copy/math-copy.js") },
        gate: |a| a.math,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "code-copy",
        source: Source::Text { dev_path: "src/assets/js/copy/code-copy.js", text: || include_str!("../../assets/js/copy/code-copy.js") },
        gate: |a| a.code,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "scroll-row",
        source: Source::Text { dev_path: "src/assets/js/scroll-row.js", text: || include_str!("../../assets/js/scroll-row.js") },
        gate: |a| a.scroll_rows,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "marquee",
        source: Source::Text { dev_path: "src/assets/js/marquee.js", text: || include_str!("../../assets/js/marquee.js") },
        gate: |a| a.marquee,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "event-ends",
        source: Source::Text { dev_path: "src/assets/js/event-ends.js", text: || include_str!("../../assets/js/event-ends.js") },
        gate: |a| a.event_ends,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "places-explorer",
        source: Source::Text { dev_path: "src/assets/js/maps/places-explorer.js", text: || include_str!("../../assets/js/maps/places-explorer.js") },
        gate: |a| a.places_explorer,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "country-map",
        source: Source::Text { dev_path: "src/assets/js/maps/country-map.js", text: || include_str!("../../assets/js/maps/country-map.js") },
        gate: |a| a.country_map,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "search",
        source: Source::Text { dev_path: "src/assets/js/search.js", text: || include_str!("../../assets/js/search.js") },
        gate: |a| a.search,
        load: Load::Shell { defer: true },
    },
    SiteScript {
        name: "forms",
        source: Source::Text { dev_path: "src/assets/js/forms.js", text: || include_str!("../../assets/js/forms.js") },
        gate: |a| a.forms || a.subscribe,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "sidenotes",
        source: Source::Text { dev_path: "src/assets/js/sidenotes.js", text: || include_str!("../../assets/js/sidenotes.js") },
        gate: |a| a.has_footnotes,
        load: Load::Shell { defer: false },
    },
    // Site-wide: fullscreen acts on any page's media.
    SiteScript {
        name: "fullscreen",
        source: Source::Text { dev_path: "src/assets/js/fullscreen.js", text: || include_str!("../../assets/js/fullscreen.js") },
        gate: |a| a.media_pages || a.viewer,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        name: "share-card",
        source: Source::Text { dev_path: "src/assets/js/share-card/share-card.js", text: || include_str!("../../assets/js/share-card/share-card.js") },
        // Share is the chunk's only caller.
        gate: |a| a.selection_tools,
        load: Load::Lazy,
    },
    SiteScript {
        name: "header-morph",
        source: Source::Text { dev_path: "src/assets/js/nav/header-morph.js", text: || include_str!("../../assets/js/nav/header-morph.js") },
        // The row's turn back into the header; header-row.ts imports it once the row mounts.
        gate: |a| a.header_row,
        load: Load::Lazy,
    },
    SiteScript {
        name: "bot-check",
        source: Source::Text { dev_path: "src/assets/js/subscribe/bot-check.js", text: || include_str!("../../assets/js/subscribe/bot-check.js") },
        gate: |a| a.theme_script,
        load: Load::ThemeApi,
    },
    SiteScript {
        name: "hls-boot",
        source: Source::Text { dev_path: "src/assets/js/video/hls-boot.js", text: || include_str!("../../assets/js/video/hls-boot.js") },
        gate: |a| a.video_ladder,
        load: Load::Shell { defer: false },
    },
    SiteScript {
        // hls.js itself: 181 kb gzipped, which is why it is Lazy AND gated.
        // `hls-boot` fetches it only on a browser with MSE and no native HLS —
        // an iPhone, the connection this ladder was measured on, downloads
        // none of it.
        name: "hls",
        source: Source::Pack(Pack::Hls),
        gate: |a| a.video_ladder,
        load: Load::Lazy,
    },
];

/// Every script's bytes and content hash for this build, in table order.
///
/// Hashes are computed for ALL scripts, gated or not: they feed
/// `FacadeCache::asset_versions`, whose job is to notice a filename moving.
/// A gate flipping on must not be the first build that learns the hash.
pub struct ScriptAssets {
    /// The bytes are `None` for a pack row until `emit` reads them.
    resolved: Vec<(&'static SiteScript, Option<Vec<u8>>, String)>,
}

impl ScriptAssets {
    /// Read (dev) or take (release) every script's bytes and hash them.
    pub fn resolve() -> Self {
        Self {
            resolved: SITE_SCRIPTS
                .iter()
                .map(|s| match s.source {
                    Source::Text { dev_path, text } => {
                        let bytes = load_js_asset(dev_path, text()).into_bytes();
                        let hash = compute_binary_hash(&bytes);
                        (s, Some(bytes), hash)
                    }
                    Source::Pack(pack) => (s, None, pack.sha256().chars().take(16).collect()),
                })
                .collect(),
        }
    }

    /// This build's content hash for a script.
    ///
    /// # Panics
    /// If `name` is not in [`SITE_SCRIPTS`] — a typo'd asset name would
    /// otherwise silently produce a tag pointing at nothing.
    pub fn hash(&self, name: &str) -> &str {
        self.resolved
            .iter()
            .find(|(s, _, _)| s.name == name)
            .map(|(_, _, h)| h.as_str())
            .unwrap_or_else(|| panic!("no script named '{name}' in SITE_SCRIPTS"))
    }

    /// One script's `<script>` tag, gate and `defer` read from its row.
    ///
    /// For a template that places a tag itself — the media-collection page
    /// carries `search` next to its own `fullscreen` — so that the gate and
    /// the `defer` are still the table's and cannot drift from the shell's
    /// copy of the same script.
    ///
    /// # Panics
    /// If `name` is not in [`SITE_SCRIPTS`], like [`ScriptAssets::hash`] — or
    /// if it is [`Load::Lazy`] or [`Load::ThemeApi`]. A lazy chunk is an ES module: loaded by a
    /// classic `<script src>` its `export` is a syntax error that kills the
    /// file, so the tag would ship a broken page rather than a missing one.
    pub fn tag(&self, name: &str, assets: &SiteAssets, resolver: &PathResolver) -> String {
        let row = self
            .resolved
            .iter()
            .find(|(s, _, _)| s.name == name)
            .unwrap_or_else(|| panic!("no script named '{name}' in SITE_SCRIPTS"));
        assert!(
            !row.0.load.is_imported(),
            "'{name}' is a lazy chunk — it reaches the browser through the runtime's \
             import(), never a <script src>"
        );
        assert!(row.0.load != Load::Inline, "'{name}' is inline and has no file for a <script src>");
        tag_for(row.0, &row.2, assets, resolver)
    }

    /// The shell's whole runtime `<script>` block, in [`SITE_SCRIPTS`] order.
    ///
    /// One string for one template variable. Order is the table's, so moving
    /// a row moves the tag; a script whose gate is off contributes nothing,
    /// because with the markup it acts on suppressed it would have nothing to
    /// attach to.
    ///
    /// A script in [`ON_ITS_PAGE`] is linked only from a page with its markup
    /// (`page` is `None` for a page with no document of its own). Adding the
    /// first such block to a page costs one preview reload.
    pub fn shell_tags(
        &self, assets: &SiteAssets, page: Option<&PageFeatures>, resolver: &PathResolver,
    ) -> String {
        self.resolved
            .iter()
            .filter(|(script, _, _)| matches!(script.load, Load::Shell { .. }))
            .filter(|(script, _, _)| ON_ITS_PAGE.iter()
                .find(|(name, _)| *name == script.name)
                .is_none_or(|(_, on)| page.is_some_and(on)))
            .map(|(script, _, hash)| tag_for(script, hash, assets, resolver))
            .collect()
    }

    /// The inline `<script>`s the shell places at the end of `<header>`, in
    /// table order.
    pub fn inline_tags(&self, assets: &SiteAssets) -> String {
        self.resolved
            .iter()
            .filter(|(script, _, _)| script.load == Load::Inline && (script.gate)(assets))
            .map(|(_, bytes, _)| format!("<script>{}</script>", String::from_utf8_lossy(bytes.as_deref().unwrap_or_default()).trim_end()))
            .collect()
    }

    /// The lazy-chunk pointers carried by the theme `<script>` tag, one
    /// `data-<name>` per lazy script whose gate is on.
    ///
    /// A lazy chunk is content-hashed, so the source that `import()`s it
    /// cannot name it and reads the URL off this tag instead (`loadShareCard`
    /// in `selection-actions.ts`, `hls-boot.ts`). Attributes on an existing
    /// tag rather than extra `<script>`s: the values are build-global, so they
    /// do not trip the preview morph-guard's `scriptsDiffer` reload. The gate
    /// that decides the file decides the attribute, so none names a chunk
    /// this build did not emit.
    pub fn lazy_chunk_attrs(&self, assets: &SiteAssets) -> String {
        self.chunk_attrs(Load::Lazy, assets)
    }

    /// The same pointers for the [`Load::ThemeApi`] chunks, carried by the
    /// `mossTheme` tag.
    pub fn theme_api_attrs(&self, assets: &SiteAssets) -> String {
        self.chunk_attrs(Load::ThemeApi, assets)
    }

    fn chunk_attrs(&self, load: Load, assets: &SiteAssets) -> String {
        self.resolved
            .iter()
            .filter(|(script, _, _)| script.load == load && (script.gate)(assets))
            .map(|(script, _, hash)| {
                let url = ServedPath::for_runtime_js_hashed(script.name, hash)
                    .expect("SITE_SCRIPTS names are valid")
                    .to_relative_url();
                format!(" data-{}=\"{url}\"", script.name)
            })
            .collect()
    }

    /// Every hash in table order — the input to `FacadeCache::asset_versions`.
    pub fn all_hashes(&self) -> Vec<&str> {
        self.resolved.iter().map(|(_, _, h)| h.as_str()).collect()
    }

    /// Write every enabled script into the build output.
    ///
    /// The gate decides the file and the `<script>` tag from one fact, so a
    /// tag can never name a file this skipped.
    pub fn emit(
        &self,
        assets: &SiteAssets,
        output_dir: &std::path::Path,
        pending: &mut crate::build::manifest::PendingManifest,
    ) -> Result<(), String> {
        use crate::build::context::BuildContext;
        use crate::build::manifest::HashBucket;
        for (script, bytes, hash) in &self.resolved {
            if script.load == Load::Inline || !(script.gate)(assets) {
                continue;
            }
            let bytes = match bytes {
                Some(bytes) => bytes.as_slice(),
                None => match script.bytes() {
                    Ok(bytes) => bytes,
                    // Left out; the build seals the miss.
                    Err(e) if e.is_missing() => continue,
                    Err(e) => return Err(e.to_string()),
                },
            };
            BuildContext::for_render(output_dir, pending)
                .emit(
                    &ServedPath::for_runtime_js_hashed(script.name, hash)
                        .expect("SITE_SCRIPTS names are valid"),
                    bytes,
                    HashBucket::Files,
                )
                .map_err(|e| format!("Failed to emit _moss/js/{}.<hash>.js: {e}", script.name))?;
        }
        Ok(())
    }
}

/// The tag for one row: the row's gate decides whether there is one at all,
/// and only a shell row can carry `defer` (the placed ones ride templates that
/// spell their own attributes).
fn tag_for(
    script: &SiteScript,
    hash: &str,
    assets: &SiteAssets,
    resolver: &PathResolver,
) -> String {
    let tag = resolver.runtime_js_tag(
        script.name,
        hash,
        (script.gate)(assets),
        matches!(script.load, Load::Shell { defer: true }),
    );
    // A missing explorer bundle cannot run the embed's own failure handler.
    if script.name == "places-explorer" {
        tag.replacen("<script", r#"<script onerror="document.querySelectorAll('[data-moss-place-embed]').forEach(el=>el.dataset.mossPlaceEmbedState='fallback')""#, 1)
    } else {
        tag
    }
}

// There is deliberately no `hash_of(name) -> String` convenience here. One
// existed for two hours and had zero callers: anything that needs a hash needs
// a whole build's worth of them, and [`ScriptAssets::resolve`] is that. A
// single-shot helper is a second hashing path, which is the duplication this
// module exists to delete — `render/html.rs` used to hold exactly one, hashing
// the embedded bytes while the emitter hashed the bytes on disk.

#[cfg(test)]
#[path = "scripts_tests.rs"]
mod tests;
