//! A served path is the canonical identity of any asset moss produces.
//!
//! For every ServedPath p:
//!   disk_path = output_root.join(p.as_str())
//!   relative  = "/" + p.as_str()
//!   absolute  = site_url.to_absolute(relative)
//!
//! There is no other way to write a file inside the build output, and no
//! other way to emit a URL into HTML, RSS, sitemap, manifest, or JSON-LD.
//! Reviewers: any format!() or string concat producing a "/..." path in
//! the build pipeline outside this module is a blocker.
//!
//! Construction is fallible via `from_source` (returns
//! `Result<Self, ServedPathError>`); the type rejects `.moss/`,
//! `_moss/` (in user input), `..`, leading `/`, and empty inputs at
//! parse time. Generated artifacts use named constructors
//! (`for_og_card`, `for_sitemap`, `for_theme_asset`, etc.) whose served
//! paths are decided in one place. `for_jupyterlite_asset(&Path)` is
//! the one named bypass for byte-for-byte third-party assets.
//!
//! # History (case-sensitivity origin)
//!
//! `ServedPath` is the only type accepted by the build pipeline's emit and
//! register APIs. Constructing one runs `slugify_path_segments` on the input,
//! making it impossible to write or register an un-normalized path.
//!
//! Why this exists: a source `Resources/tide-tables.ipynb` used to produce
//! a notebook viewer at `Resources/tide-tables.html` (capital R preserved).
//! On case-insensitive APFS this worked; on Dropbox CloudStorage (case-sensitive
//! FUSE) and Linux servers, the on-disk file landed at lowercase while the
//! manifest registered the capital path, causing deploy ENOENT on canonicalize.

use crate::build::scan::slug::slugify_dir_path;
use std::fmt;

/// Directory every auto-generated OG card is written under.
pub const OG_CARD_PREFIX: &str = "_moss/og/";

/// Whether a served path is a sharing card. A page names its card by an
/// address hashed from the card's inputs, so no page reads whether the card
/// exists yet: a card landing at a seal changes no page.
pub fn is_sharing_card(path: &str) -> bool {
    path.starts_with(OG_CARD_PREFIX)
}

pub use moss_core::page::site_page::NOT_FOUND_PAGE;

/// Where a static host looks for the page to show for an unknown address: a copy
/// of the not-found page at the site root.
pub const NOT_FOUND_FILE: &str = "404.html";

/// Whether `rel`, a path relative to the site root, is one of the two addresses
/// the not-found page is served at.
pub fn is_not_found_address(rel: &str) -> bool {
    rel == NOT_FOUND_PAGE || rel == NOT_FOUND_FILE
}

/// Is this output path an address a visitor can have stored — anything outside
/// the content-addressed, rotating `_moss/` namespace, and not one of moss's own
/// `.moss-*` sidecar files, which nothing links to?
pub fn is_public_address(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    !path.starts_with("_moss/") && !path.starts_with(GATED_PREFIX) && !name.starts_with(".moss-")
}

/// The URL an output path is served at. Only an `index.html` is served at its
/// directory (`a/index.html` is `/a/`); every other output, a hand-made
/// `x.html` included, is served at its full path, which is also the form the
/// `[redirects]` table matches.
pub fn served_address(output: &str) -> String {
    match output.strip_suffix("index.html") {
        Some(dir) if dir.is_empty() || dir.ends_with('/') => format!("/{dir}"),
        _ => format!("/{output}"),
    }
}

/// A page's address as the files the page scripts fetch key it: the form
/// `linkPath` in `mount.ts` reads off a link.
pub fn script_address(url_path: &str) -> String {
    format!("/{}", moss_core::resolve::output_url::to_pretty_url(url_path.trim_start_matches('/')))
}

/// Reserved prefix for the email-fallback math PNGs. Append-only by design:
/// an entry here is never dropped for being unreadable, because
/// the published site still serves it and un-promising it would delete it
/// from a live site.
pub const MATH_PNG_PREFIX: &str = "_moss/math/";

/// Reserved prefix for the email and feed pictures of diagrams. Append-only,
/// for the same reason as [`MATH_PNG_PREFIX`].
pub const DIAGRAM_PNG_PREFIX: &str = "_moss/diagrams/";

/// Whether a served path belongs to a hosted-picture family whose URLs are
/// baked into sent email and cached forever by mail proxies: such a file is
/// never pruned as stale, and an absent copy is fetched rather than dropped.
pub fn is_append_only(rel: &str) -> bool {
    rel.starts_with(MATH_PNG_PREFIX) || rel.starts_with(DIAGRAM_PNG_PREFIX)
}

/// Directory every downloaded external-link cover image is written under.
/// See [`ServedPath::for_remote_cover`].
pub const REMOTE_COVER_PREFIX: &str = "_moss/link/";

/// Prefix of the content-addressed directory the place-map explorer's
/// world/tile SVGs are written under: `_moss/map.<hash>/`, where `hash`
/// covers the embedded place-map pack plus the emitter's generator version
/// (never site config or page content — see
/// `build::emit::place_map_assets::assets_hash`). Unlike every other
/// `*_PREFIX` above, the hash names the DIRECTORY, not the filename: every
/// page's copy of the set shares one directory, so the world map and every
/// tile it references stay one content-addressed unit.
pub const PLACE_MAP_ASSET_PREFIX: &str = "_moss/map.";

/// A normalized served path. Directory segments are slugged; the basename
/// is preserved verbatim.
///
/// Why preserve the basename: third-party JS bundles (JupyterLite, MathJax,
/// p5.js) load asset files by their exact filenames. Slug-rewriting
/// `MathJax_Main-Bold.woff` to `mathjax-main-bold.woff` produces a 404 at
/// runtime. Directory segments, however, leak into URL routing on
/// case-sensitive servers (a real site's bug) so they must be normalized.
///
/// For *pretty URLs* of articles, the filename slug is applied separately
/// inside `compute_url_path` via `generate_slug(stem)` — that's intentional.
///
/// Construct via [`ServedPath::from_source`] (user-derived paths) or one of
/// the named `for_*` constructors (generated artifacts). The inner `String`
/// is private so the only way to produce a non-passthrough ServedPath is
/// through the normalizer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServedPath(String);

/// File name of an event page's calendar file (see [`ServedPath::for_event_ics`]).
pub const EVENT_ICS: &str = "event.ics";
/// File name of a folder's calendar file (see [`ServedPath::for_calendar`]).
pub const CALENDAR_ICS: &str = "calendar.ics";

/// Failure modes for ServedPath construction. Each variant corresponds to
/// one invariant the type enforces at parse time.
#[derive(Debug)]
pub enum ServedPathError {
    /// Path contains the literal segment `.moss/` — moss's internal
    /// workdir namespace, blocked by Caddy at the edge. Generated
    /// artifacts go to `_moss/` instead.
    ReservedMossPrefix,
    /// Path contains `..` — would let a user-source path escape the
    /// served root.
    ParentEscape,
    /// Path begins with `/`. ServedPath is relative-to-root by
    /// construction; the leading slash is added by `to_relative_url`.
    AbsolutePath,
    /// Input string is empty or whitespace-only after trim.
    Empty,
    /// Constructor input doesn't match the expected shape (e.g.,
    /// for_og_card got a non-hex hash, for_rss got a slug with `/`).
    InvalidInput(&'static str),
}

impl std::fmt::Display for ServedPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReservedMossPrefix => write!(f, "path contains forbidden segment '.moss/'"),
            Self::ParentEscape => write!(f, "path contains '..' segment"),
            Self::AbsolutePath => write!(f, "path is absolute (must be relative to served root)"),
            Self::Empty => write!(f, "path is empty"),
            Self::InvalidInput(what) => write!(f, "invalid input: {}", what),
        }
    }
}

impl std::error::Error for ServedPathError {}

/// Single source of truth for the theme mount directory (without leading `/` or
/// trailing `/`).  All `for_custom_*` / `for_theme_asset` / `theme_mount_url`
/// constructors are built on top of this constant so a rename can never silently
/// diverge.
const THEME_MOUNT: &str = "_moss/theme";

/// Single source of truth for the Pagefind search-index mount directory
/// (without leading `/` or trailing `/`). `for_search_asset` and
/// `search_mount_url` are both built on it; the client runtime reads the URL
/// form off `search_mount_url()`.
const SEARCH_MOUNT: &str = "_moss/pagefind";

/// Where the published copy of the site's source lives.
pub const SOURCE_COPY_MOUNT: &str = "_moss/source";

/// The reserved prefix that holds the members-only version of each gated
/// address. A host serves a file under it at the address without the prefix,
/// to members only, and never at its own path.
pub const GATED_PREFIX: &str = "_gated/";

/// Whether a path segment is the reserved members-only name. No file of the
/// site may sit under it at any depth, in any letter case: a host refuses it.
pub fn is_gated_segment(segment: &str) -> bool {
    segment.eq_ignore_ascii_case("_gated")
}

impl ServedPath {
    /// Normalize a source-derived path. Composes it (NFC), slugs directory
    /// segments and keeps the basename's letters and case. Idempotent —
    /// re-wrapping is safe.
    ///
    /// Returns `Err` if the input is empty, absolute, contains `..`, or
    /// contains the reserved segment `.moss/` or `_moss/`.
    pub fn from_source(s: &str) -> Result<Self, ServedPathError> {
        Self::validate_source(s)?;
        Ok(ServedPath(slugify_dir_path(s)))
    }

    /// Rehydrate a path previously stored by the build in a metadata cache.
    /// Cached paths are already generated and normalized, so unlike source
    /// paths they may use moss's reserved `_moss/` namespace.
    pub(crate) fn from_cached(s: &str) -> Result<Self, ServedPathError> {
        // A cached path may hold the disk's spelling.
        let normalized = crate::build::scan::path_collision::logical_path(Self::normalize_relative(s)?);
        if normalized.split('/').any(|segment| segment == ".") {
            return Err(ServedPathError::InvalidInput("cached path contains '.' segment"));
        }
        if normalized.split('/').any(|segment| segment == ".moss") {
            return Err(ServedPathError::ReservedMossPrefix);
        }
        Ok(ServedPath(normalized))
    }

    /// Run all parse-time invariants for user-source paths. Rejects both
    /// `.moss/` (moss internal workdir) and `_moss/` (moss framework
    /// namespace, reserved for build-emitted artifacts). The `for_*`
    /// constructors that legitimately produce `_moss/...` paths bypass
    /// this validator by constructing their inner String directly.
    fn validate_source(s: &str) -> Result<(), ServedPathError> {
        let trimmed = Self::normalize_relative(s)?;
        if trimmed.split('/').any(|seg| seg == ".moss" || seg == "_moss" || is_gated_segment(seg)) {
            return Err(ServedPathError::ReservedMossPrefix);
        }
        Ok(())
    }

    /// Normalize separators and validate the invariants shared by source and
    /// cached relative paths. Keeping this at the boundary prevents a Windows
    /// `..\\secret` from crossing into filesystem or HTML path handling.
    fn normalize_relative(s: &str) -> Result<String, ServedPathError> {
        let trimmed = moss_core::slug::normalize_separators(s.trim());
        if trimmed.is_empty() {
            return Err(ServedPathError::Empty);
        }
        if trimmed.starts_with('/') {
            return Err(ServedPathError::AbsolutePath);
        }
        if trimmed.split('/').any(|segment| segment == "..") {
            return Err(ServedPathError::ParentEscape);
        }
        Ok(trimmed)
    }

    /// The single legitimate third-party asset bypass: JupyterLite ships
    /// case-sensitive paths whose basenames are referenced by hardcoded
    /// runtime JS strings. Re-slugging would 404 at runtime. This
    /// constructor is the only way to produce a ServedPath whose disk
    /// layout matches the source bytes verbatim.
    ///
    /// Grep for callers of this method to audit every place where the
    /// served-path invariants are intentionally bypassed.
    pub fn for_jupyterlite_asset(rel: &std::path::Path) -> Self {
        ServedPath(rel.to_string_lossy().into_owned())
    }

    /// Auto-generated OG card. Hash is 16 lowercase hex chars (validated).
    /// The producer is `og_card::content_hash` which truncates SHA-256 to
    /// 8 bytes -> 16 hex chars; any length mismatch means the call site
    /// passed something other than that function's output.
    pub fn for_og_card(content_hash: &str) -> Result<Self, ServedPathError> {
        if content_hash.is_empty() {
            return Err(ServedPathError::InvalidInput("og card hash is empty"));
        }
        if content_hash.len() != 16 {
            return Err(ServedPathError::InvalidInput("og card hash must be 16 hex chars"));
        }
        if !content_hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
            return Err(ServedPathError::InvalidInput("og card hash must be lowercase hex"));
        }
        Ok(ServedPath(format!("{}{}.png", OG_CARD_PREFIX, content_hash)))
    }

    /// Email/RSS math PNG. Hash is 16 lowercase hex chars
    /// (validated), produced by `emit::math_png::content_hash` — SHA-256 over
    /// the full render input tuple, truncated to 8 bytes. Passthrough
    /// constructor on purpose: `from_source` slug-lowercases directory
    /// segments, and any future change to that normalization must never move
    /// a math PNG — the URL is baked into already-sent emails and cached
    /// forever by Gmail's image proxy / Apple MPP.
    pub fn for_math_png(content_hash: &str) -> Result<Self, ServedPathError> {
        Self::hosted_png(MATH_PNG_PREFIX, content_hash)
    }

    /// A diagram's email and feed picture; see [`Self::for_math_png`].
    pub fn for_diagram_png(content_hash: &str) -> Result<Self, ServedPathError> {
        Self::hosted_png(DIAGRAM_PNG_PREFIX, content_hash)
    }

    fn hosted_png(prefix: &str, content_hash: &str) -> Result<Self, ServedPathError> {
        if content_hash.is_empty() {
            return Err(ServedPathError::InvalidInput("png hash is empty"));
        }
        if content_hash.len() != 16 {
            return Err(ServedPathError::InvalidInput("png hash must be 16 hex chars"));
        }
        if !content_hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
            return Err(ServedPathError::InvalidInput("png hash must be lowercase hex"));
        }
        Ok(ServedPath(format!("{prefix}{content_hash}.png")))
    }

    /// A downloaded external-link cover image (an external `:::grid` card's
    /// `og:image`/`twitter:image`), named by the content hash of the
    /// downloaded IMAGE BYTES (16 hex chars of the object-store oid) —
    /// never by the linked page's URL or the remote image URL, and never
    /// under a source-derived path (`from_source` rejects `_moss/`
    /// entirely). Two pages whose og:image resolves to identical bytes
    /// share one cover. See `build::media::remote_cover`. `ext` is the
    /// format the download was sniffed as (never trusted from the URL or a
    /// `Content-Type` header alone) — one of the raster extensions the
    /// synthesizer's `<picture>` gate recognizes.
    pub fn for_remote_cover(content_hash: &str, ext: &str) -> Result<Self, ServedPathError> {
        if content_hash.is_empty() {
            return Err(ServedPathError::InvalidInput("remote cover hash is empty"));
        }
        if content_hash.len() != 16 {
            return Err(ServedPathError::InvalidInput("remote cover hash must be 16 hex chars"));
        }
        if !content_hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
            return Err(ServedPathError::InvalidInput("remote cover hash must be lowercase hex"));
        }
        if !matches!(ext, "jpg" | "jpeg" | "png" | "webp") {
            return Err(ServedPathError::InvalidInput("remote cover extension must be jpg, jpeg, png, or webp"));
        }
        Ok(ServedPath(format!("{}{}.{}", REMOTE_COVER_PREFIX, content_hash, ext)))
    }

    /// One asset (the world map, a tile, or the `tiles.json` index) inside
    /// a place-map assets directory `_moss/map.<assets_hash>/`.
    /// `assets_hash` is lowercase hex (the xxHash3 digest
    /// `compute_binary_hash` produces, 16 chars, though any non-empty
    /// lowercase-hex string is accepted so a future longer digest does not
    /// need a new constructor); `filename` is a bare basename — no `/`, no
    /// `..` — ending `.svg`, `.json` or `.txt`.
    pub fn for_place_map_asset(assets_hash: &str, filename: &str) -> Result<Self, ServedPathError> {
        if assets_hash.is_empty() {
            return Err(ServedPathError::InvalidInput("place-map assets hash is empty"));
        }
        if !assets_hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
            return Err(ServedPathError::InvalidInput("place-map assets hash must be lowercase hex"));
        }
        if filename.is_empty() || filename.contains('/') || filename.contains("..") {
            return Err(ServedPathError::InvalidInput("place-map asset filename must be a bare basename"));
        }
        if !(filename.ends_with(".svg") || filename.ends_with(".json") || filename.ends_with(".txt")) {
            return Err(ServedPathError::InvalidInput("place-map asset filename must end .svg, .json or .txt"));
        }
        Ok(ServedPath(format!("{PLACE_MAP_ASSET_PREFIX}{assets_hash}/{filename}")))
    }

    /// A file of a detail layer inside the place-map directory:
    /// `layers/<layer>/<rest>`. `layer` is a config key (letters, digits, `-`,
    /// `_`); `rest` is `index.json`, `crops/<hex>.webp` or `<level>/<i>/<j>.jpg`.
    pub fn for_place_map_layer_file(assets_hash: &str, layer: &str, rest: &str) -> Result<Self, ServedPathError> {
        let name_ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !name_ok(layer) {
            return Err(ServedPathError::InvalidInput("layer name must be letters, digits, - and _"));
        }
        let dir = Self::for_place_map_asset(assets_hash, "layers.json")?;
        let dir = dir.as_str().trim_end_matches("layers.json");
        let valid_rest = rest == "index.json"
            || rest.strip_prefix("crops/").and_then(|name| name.strip_suffix(".webp")).is_some_and(|stem| !stem.is_empty() && stem.chars().all(|c| c.is_ascii_hexdigit()))
            || rest.strip_suffix(".jpg").is_some_and(|stem| {
                let parts: Vec<&str> = stem.split('/').collect();
                parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
            });
        if !valid_rest {
            return Err(ServedPathError::InvalidInput("layer file must be index.json, crops/<hex>.webp or <level>/<i>/<j>.jpg"));
        }
        Ok(ServedPath(format!("{dir}layers/{layer}/{rest}")))
    }

    /// Site favicon. `ext` is a bare extension (no dot, no slash).
    pub fn for_favicon(ext: &str) -> Result<Self, ServedPathError> {
        if ext.is_empty() {
            return Err(ServedPathError::InvalidInput("favicon ext is empty"));
        }
        if ext.contains('.') || ext.contains('/') {
            return Err(ServedPathError::InvalidInput("favicon ext must not contain '.' or '/'"));
        }
        Ok(ServedPath(format!("assets/favicon.{}", ext)))
    }

    /// A PNG made from the site's favicon at `size` pixels.
    pub fn for_favicon_raster(size: u32) -> Self {
        ServedPath(format!("assets/favicon-{size}.png"))
    }

    /// Sitemap. Path is fixed.
    pub fn for_sitemap() -> Self {
        ServedPath("sitemap.xml".to_string())
    }

    /// RSS feed. `slug` may be empty (root) or a single segment (no slashes).
    pub fn for_rss(slug: &str) -> Result<Self, ServedPathError> {
        if slug.contains('/') {
            return Err(ServedPathError::InvalidInput("rss slug must be a single segment"));
        }
        let inner = if slug.is_empty() {
            "rss.xml".to_string()
        } else {
            format!("{}/rss.xml", slug)
        };
        Ok(ServedPath(inner))
    }

    /// A folder's subscribable calendar. `dir` is a served directory, `""` for
    /// the site root. Published: people subscribe to this address.
    pub fn for_calendar(dir: &str) -> Self {
        ServedPath(if dir.is_empty() { CALENDAR_ICS.to_string() } else { format!("{dir}/{CALENDAR_ICS}") })
    }

    /// An event page's own calendar file, beside the page's output: `a/b/index.html`
    /// gives `a/b/event.ics`, `a/b.html` gives `a/b.ics`. `None` for a path that
    /// is not an HTML document.
    pub fn for_event_ics(page: &ServedPath) -> Option<Self> {
        let out = page.as_str();
        if out == "index.html" {
            return Some(ServedPath(EVENT_ICS.to_string()));
        }
        if let Some(dir) = out.strip_suffix("/index.html") {
            return Some(ServedPath(format!("{dir}/{EVENT_ICS}")));
        }
        out.strip_suffix(".html").map(|stem| ServedPath(format!("{stem}.ics")))
    }

    /// A script or stylesheet a plugin block loads. The manifest check keeps
    /// `path` inside the plugin's folder.
    pub fn for_plugin_asset(plugin: &str, path: &str) -> Self {
        ServedPath(format!("_moss/plugins/{plugin}/{path}"))
    }

    /// The settings a plugin publishes for its elements to read.
    pub fn for_extension_data(plugin: &str) -> Self {
        ServedPath(format!("_moss/extensions/{plugin}.json"))
    }

    /// The site's public description of its request forms, at a fixed,
    /// unhashed address so a form service can fetch it by the site's URL.
    pub fn for_commerce_json() -> Self {
        ServedPath(crate::build::emit::commerce::COMMERCE_PATH.to_string())
    }

    /// The link hosts the site's comments refuse, as sha256 digests, at a
    /// fixed address the comment server reads.
    pub fn for_comments_json() -> Self {
        ServedPath(crate::build::features::comment::link_block::COMMENTS_PATH.to_string())
    }

    /// Membership admission at its stable address beside commerce settings.
    pub fn for_members_json() -> Self {
        ServedPath(crate::build::emit::members::MEMBERS_PATH.to_string())
    }

    /// The welcome email of one language tree, read by the hosting server
    /// when a subscriber is confirmed. `edition` is the language-tree folder
    /// name, or `default` for the root tree.
    pub fn for_welcome_email(edition: &str) -> Result<Self, ServedPathError> {
        if edition.is_empty() {
            return Err(ServedPathError::Empty);
        }
        if !edition.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(ServedPathError::InvalidInput("welcome-email edition must be a bare language-tree name"));
        }
        Ok(ServedPath(format!(".moss-email/welcome.{edition}.json")))
    }

    /// The site's own sender settings (its Reply-to), read by the hosting
    /// server for every mail to the site's readers.
    pub fn for_email_sender() -> Self {
        ServedPath(".moss-email/sender.json".to_string())
    }

    /// One file of the published source copy, `_moss/source/<rel>`, at the
    /// author's own relative path: not slugged, because the copy is read by
    /// path and its README names files as the author wrote them.
    pub fn for_source_copy(rel: &str) -> Result<Self, ServedPathError> {
        let rel = Self::normalize_relative(rel)?;
        if rel.split('/').any(|segment| segment.starts_with('.')) {
            return Err(ServedPathError::InvalidInput("source copy path has a hidden segment"));
        }
        Ok(ServedPath(format!("{}/{}", SOURCE_COPY_MOUNT, rel)))
    }

    /// The JSON Feed. Path is fixed.
    pub fn for_json_feed() -> Self {
        ServedPath("feed.json".to_string())
    }

    /// LLMs.txt. Path is fixed.
    pub fn for_llms_txt() -> Self {
        ServedPath("llms.txt".to_string())
    }

    /// The not-found page at the site root, where a static host looks for the
    /// page to show for an unknown address. Path is fixed.
    pub fn for_not_found() -> Self {
        ServedPath(NOT_FOUND_FILE.to_string())
    }

    /// robots.txt. Path is fixed.
    pub fn for_robots_txt() -> Self {
        ServedPath("robots.txt".to_string())
    }

    /// The site's web app manifest. A published address: other software stores it.
    pub fn for_web_manifest() -> Self {
        ServedPath("manifest.webmanifest".to_string())
    }

    /// The site's resolved colour and font tokens, read by moss's own services.
    /// Under `_moss/`, so an author's file in `assets/` never stands in for it.
    pub fn for_site_tokens() -> Self {
        ServedPath("_moss/tokens.json".to_string())
    }

    /// The TDM Reservation Protocol file. Path is fixed by the protocol.
    pub fn for_tdmrep_json() -> Self {
        ServedPath(".well-known/tdmrep.json".to_string())
    }

    /// An identity proof's file, at a path its network fixes under
    /// `.well-known/`. `None` for any other path.
    pub fn for_well_known(path: &str) -> Option<Self> {
        crate::plugins::contributions::identity::well_known_path_ok(path).ok().map(|()| ServedPath(path.to_string()))
    }

    /// Default theme CSS, emitted from the binary-embedded default stylesheet
    /// asset.
    pub fn for_default_stylesheet() -> Self {
        ServedPath("_moss/style.css".to_string())
    }

    /// User theme override CSS — content authored by the user in
    /// `.moss/theme/style.css`, served verbatim under the theme mount.
    pub fn for_custom_stylesheet() -> Self {
        ServedPath(format!("{}/style.css", THEME_MOUNT))
    }

    /// User runtime JS override — content authored by the user in
    /// `.moss/theme/script.js`, served verbatim under the theme mount.
    pub fn for_custom_script() -> Self {
        ServedPath(format!("{}/script.js", THEME_MOUNT))
    }

    /// moss runtime JavaScript module. `name` is the bare filename stem
    /// without extension (e.g., "theme", "iframe-bridge"); the constructor
    /// adds the `.js` and the `_moss/js/` prefix. Path-traversal-safe:
    /// rejects names containing `/`, `.`, or empty input.
    pub fn for_runtime_js(name: &str) -> Result<Self, ServedPathError> {
        if name.is_empty() {
            return Err(ServedPathError::InvalidInput("runtime JS name is empty"));
        }
        if name.contains('/') || name.contains('.') {
            return Err(ServedPathError::InvalidInput("runtime JS name must be a bare stem"));
        }
        Ok(ServedPath(format!("_moss/js/{}.js", name)))
    }

    /// moss runtime JavaScript module with content-hash embedded in filename.
    /// `name` is the bare stem (no dots, no slashes); `hash` is the 16-hex xxh3
    /// string from `compute_binary_hash`. Output: `_moss/js/{name}.{hash}.js`.
    /// Hyphens are permitted (e.g. "thumb-swap", "heading-anchor").
    pub fn for_runtime_js_hashed(name: &str, hash: &str) -> Result<Self, ServedPathError> {
        if name.is_empty() {
            return Err(ServedPathError::InvalidInput("runtime JS name is empty"));
        }
        if name.contains('/') || name.contains('.') {
            return Err(ServedPathError::InvalidInput(
                "runtime JS name must be a bare stem (no dots or slashes)",
            ));
        }
        Ok(ServedPath(format!("_moss/js/{}.{}.js", name, hash)))
    }

    /// Default theme CSS with content-hash embedded in filename.
    /// `hash` is the 16-hex xxh3 string from `compute_binary_hash`.
    /// Output: `_moss/style.{hash}.css`.
    pub fn for_default_stylesheet_hashed(hash: &str) -> Self {
        ServedPath(format!("_moss/style.{}.css", hash))
    }

    /// Feature stylesheet with content-hash embedded in filename.
    /// Output: `_moss/css/{name}.{hash}.css`.
    ///
    /// The `_moss/css/` mount is separate from the bare `_moss/style.<hash>.css`
    /// of the main sheet: these resolve a phase later (see
    /// `build::emit::feature_styles`) and are linked from a slot, not from the
    /// page template.
    pub fn for_feature_stylesheet_hashed(name: &str, hash: &str) -> Result<Self, ServedPathError> {
        if name.is_empty() {
            return Err(ServedPathError::InvalidInput("feature CSS name is empty"));
        }
        if name.contains('/') || name.contains('.') {
            return Err(ServedPathError::InvalidInput(
                "feature CSS name must be a bare stem (no dots or slashes)",
            ));
        }
        Ok(ServedPath(format!("_moss/css/{}.{}.css", name, hash)))
    }

    /// User theme override CSS with content-hash embedded in filename.
    /// Output: `_moss/theme/style.{hash}.css`.
    pub fn for_custom_stylesheet_hashed(hash: &str) -> Self {
        ServedPath(format!("{}/style.{}.css", THEME_MOUNT, hash))
    }

    /// User runtime JS override with content-hash embedded in filename.
    /// Output: `_moss/theme/script.{hash}.js`.
    pub fn for_custom_script_hashed(hash: &str) -> Self {
        ServedPath(format!("{}/script.{}.js", THEME_MOUNT, hash))
    }

    /// A theme JavaScript file with its content hash in the name. `rel` is the
    /// file's path under `.moss/theme/` (`lib/kernel.mjs`); the output is always
    /// `_moss/theme/lib/kernel.{hash}.js`, whatever the source extension, so a
    /// static host with no `.mjs` MIME mapping still serves a JavaScript type.
    pub fn for_theme_script_hashed(rel: &str, hash: &str) -> Result<Self, ServedPathError> {
        Self::validate_source(rel)?;
        let normalized = moss_core::slug::normalize_separators(rel.trim());
        let stem = normalized
            .strip_suffix(".mjs")
            .or_else(|| normalized.strip_suffix(".js"))
            .ok_or(ServedPathError::InvalidInput("theme script must end in .js or .mjs"))?;
        Ok(ServedPath(format!("{}/{}.{}.js", THEME_MOUNT, stem, hash)))
    }

    /// Places-explorer data file, content-hashed. Output:
    /// `_moss/places.{hash}.json`. Same shape as
    /// [`Self::for_default_stylesheet_hashed`]: the hash names the file, so
    /// no fixed URL exists for callers to guess — the page that links it
    /// reads the hash off the same build that produced it.
    pub fn for_places_data_hashed(hash: &str) -> Self {
        ServedPath(format!("_moss/places.{}.json", hash))
    }

    /// A single file inside the Pagefind search-index bundle.
    ///
    /// `rel` is the path *within* the bundle as Pagefind reports it from
    /// `PagefindIndex::get_files()` (e.g. `pagefind.js`, `wasm.en.pagefind`,
    /// `fragment/en_1a2b3c.pf_fragment`). Pagefind's own runtime resolves
    /// sibling chunk URLs relative to the directory it was loaded from, and
    /// those names are baked into `pagefind-entry.json` — so this constructor
    /// is a **passthrough** on `rel` (no slugging), like
    /// [`for_jupyterlite_asset`][Self::for_jupyterlite_asset]. Lowercasing a
    /// directory segment here would 404 at query time.
    ///
    /// Path-traversal-safe: rejects empty input, absolute paths, and `..`.
    /// Originally planned as `for_search_index()`; named
    /// `for_search_asset` because it addresses one file in a tree, not a
    /// single index blob.
    pub fn for_search_asset(rel: &str) -> Result<Self, ServedPathError> {
        let trimmed = moss_core::slug::normalize_separators(rel.trim());
        if trimmed.is_empty() {
            return Err(ServedPathError::Empty);
        }
        if trimmed.starts_with('/') {
            return Err(ServedPathError::AbsolutePath);
        }
        if trimmed.split('/').any(|seg| seg == "..") {
            return Err(ServedPathError::ParentEscape);
        }
        Ok(ServedPath(format!("{}/{}", SEARCH_MOUNT, trimmed)))
    }

    /// Root-relative URL of the search-index mount, with a trailing slash so
    /// it works as a base for `new URL(rel, base)` and as Pagefind's
    /// `bundlePath`. Example: "/_moss/pagefind/".
    pub fn search_mount_url() -> &'static str {
        "/_moss/pagefind/"
    }

    /// Root-relative URL where the preview serves its search delta: the pages
    /// edited since the held bundle, which the search panel merges into it.
    /// Never a prefix of [`Self::search_mount_url`], since Pagefind skips a
    /// merge whose path starts its own. Never written to the build output.
    pub fn search_delta_mount_url() -> &'static str {
        "/_moss/pagefind-delta/"
    }

    /// Whether a manifest key addresses the search-index bundle.
    ///
    /// Manifest-key domain (no leading slash), which is why this is not
    /// `search_mount_url().strip_prefix('/')` at every call site.
    pub fn is_search_asset(key: &str) -> bool {
        key.starts_with(SEARCH_MOUNT)
            && key.as_bytes().get(SEARCH_MOUNT.len()) == Some(&b'/')
    }

    /// moss preview manifest — the JSON file the moss editor uses to
    /// reconcile the build output with the source tree.
    pub fn for_previews_manifest() -> Self {
        ServedPath("_moss/previews.json".to_string())
    }

    /// The rows a word in the path opens, for the whole site (`folder_embed::path_menu`).
    pub fn for_folder_index() -> Self {
        ServedPath("_moss/folders.json".to_string())
    }

    /// Designer assets dropped into `.moss/theme/` (textures, fonts, video
    /// overlays referenced from the user's CSS / JS). `rel` is the path of the
    /// asset relative to `.moss/theme/`. Lands under `_moss/theme/<rel>`, a
    /// verbatim mirror of `.moss/theme/`, so relative URL references inside the
    /// user's CSS (`url("grain.png")`) and the entry `style.css`/`script.js`
    /// all sit as siblings under `/_moss/theme/`.
    pub fn for_theme_asset(rel: &str) -> Result<Self, ServedPathError> {
        if rel.is_empty() {
            return Err(ServedPathError::InvalidInput("theme asset path is empty"));
        }
        // Reuse the source-input validator: rejects `.moss/`, `_moss/`, `..`,
        // leading `/`, and empty. (`_moss/theme/` is fine as our PREFIX but
        // rejected as a user-supplied segment within `rel`.)
        Self::validate_source(rel)?;
        Ok(ServedPath(format!("{}/{}", THEME_MOUNT, rel)))
    }

    /// Root-relative URL of the theme mount, with a trailing slash so it works
    /// as a base for `new URL(rel, base)`. Single source of truth for the
    /// `window.mossTheme.base` global. Example: "/_moss/theme/".
    pub fn theme_mount_url() -> &'static str {
        "/_moss/theme/"
    }

    /// Where the members-only version of this address is written: the one
    /// function that names it, for a page's version and a folder file's alike.
    pub fn gated(&self) -> Self {
        ServedPath(format!("{GATED_PREFIX}{}", self.0))
    }

    /// A path the build wrote into the output: a source path, or the gated
    /// version of one, which [`from_source`][Self::from_source] refuses.
    pub(crate) fn from_output(s: &str) -> Result<Self, ServedPathError> {
        match s.strip_prefix(GATED_PREFIX) {
            Some(address) => Self::from_source(address).map(|p| p.gated()),
            None => Self::from_source(s),
        }
    }

    /// Borrow as `&str` for filesystem joins, manifest keys, log messages.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Move out into a `String`. Crate-internal: external callers must not
    /// be able to convert back and insert raw strings into untyped maps.
    /// Within `build::manifest` and `types::SiteHashes` accessors this is
    /// the legitimate way to produce a `String` key for storage.
    pub(crate) fn into_string(self) -> String {
        self.0
    }

    /// Disk location given the build output root.
    /// Example: ServedPath("assets/foo.png").to_disk("/tmp/site") -> /tmp/site/assets/foo.png
    pub fn to_disk(&self, output_root: &std::path::Path) -> std::path::PathBuf {
        output_root.join(&self.0)
    }

    /// Root-relative URL. Always begins with '/'.
    /// Example: ServedPath("assets/foo.png").to_relative_url() -> "/assets/foo.png"
    pub fn to_relative_url(&self) -> String {
        format!("/{}", self.0)
    }

    /// Absolute URL composed via SiteUrl::to_absolute.
    /// Example: ServedPath("assets/foo.png").to_absolute_url(&site) -> "https://example.com/assets/foo.png"
    ///
    /// Works for any SiteUrl, including the localhost defaults used by
    /// preview / non-deployed builds. Callers that emit absolute URLs
    /// into long-lived HTML (canonical, og:url, sitemap, RSS) should
    /// gate on `site_url.is_deployed()` first to avoid baking
    /// `http://localhost/...` into production output.
    pub fn to_absolute_url(&self, site_url: &crate::build::site_url::SiteUrl) -> String {
        site_url.to_absolute(&self.to_relative_url())
    }
}

impl fmt::Display for ServedPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ServedPath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl AsRef<std::path::Path> for ServedPath {
    fn as_ref(&self) -> &std::path::Path {
        std::path::Path::new(&self.0)
    }
}

// ---------------------------------------------------------------------------
// How ship treats a served path
// ---------------------------------------------------------------------------
//
// Here rather than in `ship` because `manifest` has to ask it (`register_held`
// refuses a path ship would rewrite) and `ship` depends on `manifest`. This
// module depends on neither. `ship` re-exports both names, and keeps
// `apply_transform`, the byte rewrite the enum selects.

/// How a file should be transformed when the ship pass writes it into a generation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShipTransform {
    /// Copy the file byte-for-byte.
    CopyAsIs,
    /// `.html` / `.htm`: strip preview-only source annotations, then put its
    /// URLs under the site's mount.
    StripPreviewAttrs,
    /// `.css`: put its URLs under the site's mount; a plain copy at the root.
    MountCss,
}

impl ShipTransform {
    /// True when ship can copy the file without reading it (`fs::copy` is COW
    /// on APFS/Btrfs, and the assets are large).
    pub fn copies(self, mount: &crate::build::site_meta::mount::Mount) -> bool {
        match self {
            Self::CopyAsIs => true,
            Self::MountCss => mount.is_root(),
            Self::StripPreviewAttrs => false,
        }
    }
}

/// Classify a relative path, by extension, into the transform ship applies.
pub fn transform_for(rel_path: &str) -> ShipTransform {
    if rel_path.ends_with(".html") || rel_path.ends_with(".htm") {
        ShipTransform::StripPreviewAttrs
    } else if rel_path.ends_with(".css") {
        ShipTransform::MountCss
    } else {
        ShipTransform::CopyAsIs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decomposed_name_is_served_composed() {
        let composed = "photos/caf\u{e9}/cr\u{e8}me.png";
        assert_eq!(ServedPath::from_source("photos/cafe\u{301}/cre\u{300}me.png").unwrap().as_str(), composed);
        assert_eq!(ServedPath::from_source(composed).unwrap().as_str(), composed);
        assert_eq!(ServedPath::from_cached("photos/cafe\u{301}/cre\u{300}me.png").unwrap().as_str(), composed);
    }

    #[test]
    fn transform_for_html_returns_strip() {
        assert_eq!(
            transform_for("index.html"),
            ShipTransform::StripPreviewAttrs
        );
        assert_eq!(
            transform_for("articles/foo/index.html"),
            ShipTransform::StripPreviewAttrs
        );
        assert_eq!(
            transform_for("legacy.htm"),
            ShipTransform::StripPreviewAttrs
        );
    }

    #[test]
    fn transform_for_non_html_returns_copy() {
        assert_eq!(transform_for("style.css"), ShipTransform::MountCss);
        assert_eq!(transform_for("og/home.png"), ShipTransform::CopyAsIs);
        assert_eq!(transform_for("rss.xml"), ShipTransform::CopyAsIs);
        assert_eq!(transform_for("data.json"), ShipTransform::CopyAsIs);
        assert_eq!(transform_for("video.mp4"), ShipTransform::CopyAsIs);
    }

    #[test]
    fn calendar_paths_sit_beside_the_page_output() {
        let page = |p: &str| ServedPath::from_source(p).unwrap();
        assert_eq!(ServedPath::for_event_ics(&page("events/talk/index.html")).unwrap().as_str(), "events/talk/event.ics");
        assert_eq!(ServedPath::for_event_ics(&page("index.html")).unwrap().as_str(), "event.ics");
        assert_eq!(ServedPath::for_event_ics(&page("events/talk.html")).unwrap().as_str(), "events/talk.ics");
        assert!(ServedPath::for_event_ics(&page("events/talk.pdf")).is_none());
        assert_eq!(ServedPath::for_calendar("events").as_str(), "events/calendar.ics");
        assert_eq!(ServedPath::for_calendar("").as_str(), "calendar.ics");
    }

    #[test]
    fn lowercases_directory_segments() {
        assert_eq!(
            ServedPath::from_source("Resources/tide-tables.html").unwrap().as_str(),
            "resources/tide-tables.html"
        );
    }

    #[test]
    fn lowercases_dirs_preserves_basename() {
        // Lowercase-only on dirs; basename verbatim. Spaces in dir names are
        // preserved (URLs with spaces are valid, browser encodes).
        assert_eq!(
            ServedPath::from_source("My Photos/Sunset.jpg").unwrap().as_str(),
            "my photos/Sunset.jpg"
        );
    }

    #[test]
    fn preserves_jupyterlite_asset_basenames_and_at_dirs() {
        // Real bug-trigger A: MathJax fonts have capital-cased filenames
        // hardcoded in JupyterLite's runtime JS. Lowercase-rewriting the
        // basename would 404. Preserved.
        assert_eq!(
            ServedPath::from_source("jupyter/static/lab/MathJax_Main-Bold.woff").unwrap().as_str(),
            "jupyter/static/lab/MathJax_Main-Bold.woff"
        );
        // Real bug-trigger B: JupyterLite ships extensions under npm-scope
        // dirs like `@jupyter-notebook/`. The earlier slug rule rewrote
        // `@` to `at` (via generate_slug), producing `atjupyter-notebook/`
        // in the manifest while disk had `@jupyter-notebook/` — manifest/
        // disk mismatch. Lowercase-only preserves `@`.
        assert_eq!(
            ServedPath::from_source("jupyter/extensions/@jupyterlite/p5-kernel/install.json").unwrap().as_str(),
            "jupyter/extensions/@jupyterlite/p5-kernel/install.json"
        );
    }

    #[test]
    fn idempotent() {
        let once = ServedPath::from_source("Foo Bar/Baz.html").unwrap();
        let twice = ServedPath::from_source(once.as_str()).unwrap();
        assert_eq!(once, twice);
        // Confirm dirs lowercased, basename verbatim.
        assert_eq!(once.as_str(), "foo bar/Baz.html");
    }

    #[test]
    fn preserves_cjk() {
        assert_eq!(
            ServedPath::from_source("文档/介绍.html").unwrap().as_str(),
            "文档/介绍.html"
        );
    }

    #[test]
    fn handles_already_normalized() {
        assert_eq!(
            ServedPath::from_source("resources/foo.html").unwrap().as_str(),
            "resources/foo.html"
        );
    }

    #[test]
    fn empty_input_now_errors() {
        assert!(matches!(ServedPath::from_source(""), Err(ServedPathError::Empty)));
    }

    #[test]
    fn leading_slash_now_errors() {
        assert!(matches!(
            ServedPath::from_source("/foo/bar.html"),
            Err(ServedPathError::AbsolutePath)
        ));
    }

    #[test]
    fn punctuated_filenames_preserved() {
        // Filename preservation: `photo (1).jpeg` stays exactly as the user
        // typed it. URLs with spaces/parens are valid (encoded by the
        // browser) and the user's link in markdown points at the same name.
        assert_eq!(
            ServedPath::from_source("Images/photo (1).jpeg").unwrap().as_str(),
            "images/photo (1).jpeg"
        );
    }

    #[test]
    fn for_jupyterlite_asset_passthrough() {
        let p = ServedPath::for_jupyterlite_asset(std::path::Path::new("Jupyter/STATIC/MathJax_Main-Bold.woff"));
        assert_eq!(p.as_str(), "Jupyter/STATIC/MathJax_Main-Bold.woff");
    }

    #[test]
    fn backslash_normalized_to_forward_slash() {
        // moss treats `\` as a path separator everywhere: a Windows-style source
        // path must normalize to the `/`-form (intermediate dir slugged, leaf
        // preserved), NOT round-trip the backslash into the output URL.
        let out = ServedPath::from_source("Foo\\Bar.html").unwrap();
        assert_eq!(out.as_str(), "foo/Bar.html");
        // ...and the `..` traversal guard must catch a backslash-hidden escape
        // (`..\secret` would otherwise be one segment and bypass validate_source).
        assert!(matches!(
            ServedPath::from_source("..\\secret"),
            Err(ServedPathError::ParentEscape)
        ));
    }

    #[test]
    fn to_disk_joins_output_root_with_inner_path() {
        let sp = ServedPath::from_source("assets/foo.png").unwrap();
        let root = std::path::Path::new("/tmp/build/site");
        assert_eq!(sp.to_disk(root), std::path::PathBuf::from("/tmp/build/site/assets/foo.png"));
    }

    #[test]
    fn to_relative_url_prepends_leading_slash() {
        let sp = ServedPath::from_source("assets/foo.png").unwrap();
        assert_eq!(sp.to_relative_url(), "/assets/foo.png");
    }

    #[test]
    fn to_absolute_url_uses_site_url_to_absolute() {
        let sp = ServedPath::from_source("assets/foo.png").unwrap();
        let site = crate::build::site_url::SiteUrl::parse("https://example.com").unwrap();
        assert_eq!(sp.to_absolute_url(&site), "https://example.com/assets/foo.png");
    }

    // --- validate_source tests ---

    #[test]
    fn validate_source_rejects_dotmoss_segment() {
        assert!(matches!(
            ServedPath::validate_source(".moss/og/abc.png"),
            Err(ServedPathError::ReservedMossPrefix)
        ));
        assert!(matches!(
            ServedPath::validate_source("assets/.moss/foo"),
            Err(ServedPathError::ReservedMossPrefix)
        ));
    }

    #[test]
    fn validate_source_rejects_underscore_moss_segment_in_user_input() {
        assert!(matches!(
            ServedPath::validate_source("_moss/og/abc.png"),
            Err(ServedPathError::ReservedMossPrefix)
        ));
        assert!(matches!(
            ServedPath::validate_source("assets/_moss/foo"),
            Err(ServedPathError::ReservedMossPrefix)
        ));
    }

    #[test]
    fn validate_source_accepts_filenames_containing_moss() {
        assert!(ServedPath::validate_source("notes/my-moss-archive.md").is_ok());
        assert!(ServedPath::validate_source("_moss-archive/file.txt").is_ok());
    }

    #[test]
    fn validate_source_rejects_parent_escape() {
        assert!(matches!(
            ServedPath::validate_source("foo/../bar"),
            Err(ServedPathError::ParentEscape)
        ));
    }

    #[test]
    fn validate_source_rejects_leading_slash() {
        assert!(matches!(
            ServedPath::validate_source("/foo/bar"),
            Err(ServedPathError::AbsolutePath)
        ));
    }

    #[test]
    fn validate_source_rejects_empty_and_whitespace() {
        assert!(matches!(ServedPath::validate_source(""), Err(ServedPathError::Empty)));
        assert!(matches!(ServedPath::validate_source("   "), Err(ServedPathError::Empty)));
    }

    #[test]
    fn cached_paths_use_relative_separator_and_segment_guards() {
        assert!(matches!(
            ServedPath::from_cached(".."),
            Err(ServedPathError::ParentEscape)
        ));
        assert!(matches!(
            ServedPath::from_cached(r"..\secret"),
            Err(ServedPathError::ParentEscape)
        ));
        assert!(matches!(
            ServedPath::from_cached("."),
            Err(ServedPathError::InvalidInput(_))
        ));
        assert!(matches!(
            ServedPath::from_cached("/_moss/link/cover.png"),
            Err(ServedPathError::AbsolutePath)
        ));
        assert_eq!(
            ServedPath::from_cached("_moss/link/cover.png").unwrap().as_str(),
            "_moss/link/cover.png"
        );
    }

    // --- for_* constructor tests ---

    #[test]
    fn for_og_card_lives_under_underscore_moss_og() {
        let sp = ServedPath::for_og_card("87ba30f2b3c09ca9").unwrap();
        assert_eq!(sp.as_str(), "_moss/og/87ba30f2b3c09ca9.png");
        assert_eq!(sp.to_relative_url(), "/_moss/og/87ba30f2b3c09ca9.png");
    }

    #[test]
    fn for_remote_cover_lives_under_underscore_moss_link() {
        let sp = ServedPath::for_remote_cover("87ba30f2b3c09ca9", "jpg").unwrap();
        assert_eq!(sp.as_str(), "_moss/link/87ba30f2b3c09ca9.jpg");
        assert_eq!(sp.to_relative_url(), "/_moss/link/87ba30f2b3c09ca9.jpg");
    }

    #[test]
    fn for_place_map_asset_names_the_directory_by_hash_not_the_file() {
        let world = ServedPath::for_place_map_asset("87ba30f2b3c09ca9", "world.svg").unwrap();
        assert_eq!(world.as_str(), "_moss/map.87ba30f2b3c09ca9/world.svg");
        let tile = ServedPath::for_place_map_asset("87ba30f2b3c09ca9", "tile-20-12.svg").unwrap();
        assert_eq!(tile.as_str(), "_moss/map.87ba30f2b3c09ca9/tile-20-12.svg");
        let index = ServedPath::for_place_map_asset("87ba30f2b3c09ca9", "tiles.json").unwrap();
        assert_eq!(index.as_str(), "_moss/map.87ba30f2b3c09ca9/tiles.json");
        let notice = ServedPath::for_place_map_asset("87ba30f2b3c09ca9", "NOTICE.txt").unwrap();
        assert_eq!(notice.as_str(), "_moss/map.87ba30f2b3c09ca9/NOTICE.txt");
    }

    #[test]
    fn for_place_map_asset_rejects_non_hex_hash_and_a_non_basename_filename() {
        assert!(matches!(
            ServedPath::for_place_map_asset("not-hex!", "world.svg"),
            Err(ServedPathError::InvalidInput(_))
        ));
        assert!(matches!(
            ServedPath::for_place_map_asset("87ba30f2b3c09ca9", "../world.svg"),
            Err(ServedPathError::InvalidInput(_))
        ));
        assert!(matches!(
            ServedPath::for_place_map_asset("87ba30f2b3c09ca9", "sub/world.svg"),
            Err(ServedPathError::InvalidInput(_))
        ));
        assert!(matches!(
            ServedPath::for_place_map_asset("87ba30f2b3c09ca9", "world.png"),
            Err(ServedPathError::InvalidInput(_))
        ));
    }

    #[test]
    fn for_remote_cover_rejects_non_hex_hash() {
        assert!(matches!(
            ServedPath::for_remote_cover("not-hex!", "png"),
            Err(ServedPathError::InvalidInput(_))
        ));
    }

    #[test]
    fn for_remote_cover_rejects_a_disallowed_extension() {
        assert!(matches!(
            ServedPath::for_remote_cover("87ba30f2b3c09ca9", "svg"),
            Err(ServedPathError::InvalidInput(_))
        ));
        assert!(matches!(
            ServedPath::for_remote_cover("87ba30f2b3c09ca9", "gif"),
            Err(ServedPathError::InvalidInput(_))
        ));
    }

    #[test]
    fn for_og_card_rejects_non_hex_hash() {
        assert!(matches!(
            ServedPath::for_og_card("not-hex!"),
            Err(ServedPathError::InvalidInput(_))
        ));
        assert!(matches!(
            ServedPath::for_og_card(""),
            Err(ServedPathError::InvalidInput(_))
        ));
    }

    #[test]
    fn for_og_card_rejects_wrong_length_hash() {
        // 15 chars - too short
        assert!(matches!(
            ServedPath::for_og_card("87ba30f2b3c09ca"),
            Err(ServedPathError::InvalidInput(_))
        ));
        // 32 chars - too long (full SHA-256 hex, not the truncated form)
        assert!(matches!(
            ServedPath::for_og_card("87ba30f2b3c09ca987ba30f2b3c09ca9"),
            Err(ServedPathError::InvalidInput(_))
        ));
    }

    #[test]
    fn for_math_png_lives_under_underscore_moss_math() {
        let sp = ServedPath::for_math_png("87ba30f2b3c09ca9").unwrap();
        assert_eq!(sp.as_str(), "_moss/math/87ba30f2b3c09ca9.png");
        assert_eq!(sp.to_relative_url(), "/_moss/math/87ba30f2b3c09ca9.png");
    }

    #[test]
    fn for_math_png_rejects_bad_hashes() {
        assert!(ServedPath::for_math_png("").is_err());
        assert!(ServedPath::for_math_png("not-hex!").is_err());
        assert!(ServedPath::for_math_png("87ba30f2b3c09ca").is_err()); // 15
        assert!(ServedPath::for_math_png("87BA30F2B3C09CA9").is_err()); // uppercase
        assert!(
            ServedPath::for_math_png("87ba30f2b3c09ca987ba30f2b3c09ca9").is_err() // 32
        );
    }

    #[test]
    fn for_favicon_with_supported_ext() {
        assert_eq!(ServedPath::for_favicon("png").unwrap().as_str(), "assets/favicon.png");
        assert_eq!(ServedPath::for_favicon("svg").unwrap().as_str(), "assets/favicon.svg");
    }

    #[test]
    fn for_favicon_rejects_dotted_or_slashed_ext() {
        assert!(ServedPath::for_favicon(".png").is_err());
        assert!(ServedPath::for_favicon("png/").is_err());
        assert!(ServedPath::for_favicon("").is_err());
    }

    #[test]
    fn for_sitemap_fixed_path() {
        assert_eq!(ServedPath::for_sitemap().as_str(), "sitemap.xml");
    }

    #[test]
    fn for_rss_with_slug() {
        assert_eq!(ServedPath::for_rss("blog").unwrap().as_str(), "blog/rss.xml");
    }

    #[test]
    fn for_rss_empty_slug_lands_at_root() {
        assert_eq!(ServedPath::for_rss("").unwrap().as_str(), "rss.xml");
    }

    #[test]
    fn for_rss_rejects_slashed_slug() {
        assert!(ServedPath::for_rss("a/b").is_err());
    }

    #[test]
    fn for_llms_txt_fixed_path() {
        assert_eq!(ServedPath::for_llms_txt().as_str(), "llms.txt");
    }

    #[test]
    fn for_robots_txt_fixed_path() {
        assert_eq!(ServedPath::for_robots_txt().as_str(), "robots.txt");
    }

    #[test]
    fn for_default_stylesheet_lives_under_underscore_moss() {
        assert_eq!(ServedPath::for_default_stylesheet().as_str(), "_moss/style.css");
    }

    #[test]
    fn for_custom_stylesheet_lives_under_underscore_moss() {
        assert_eq!(ServedPath::for_custom_stylesheet().as_str(), "_moss/theme/style.css");
    }

    #[test]
    fn for_custom_script_lives_under_underscore_moss() {
        assert_eq!(ServedPath::for_custom_script().as_str(), "_moss/theme/script.js");
    }

    #[test]
    fn for_runtime_js_lives_under_underscore_moss_js() {
        assert_eq!(ServedPath::for_runtime_js("theme").unwrap().as_str(), "_moss/js/theme.js");
        assert_eq!(ServedPath::for_runtime_js("iframe-bridge").unwrap().as_str(), "_moss/js/iframe-bridge.js");
    }

    #[test]
    fn for_runtime_js_rejects_unsafe_names() {
        assert!(ServedPath::for_runtime_js("").is_err());
        assert!(ServedPath::for_runtime_js("foo/bar").is_err());
        assert!(ServedPath::for_runtime_js("theme.js").is_err()); // has dot
    }

    #[test]
    fn for_search_asset_lives_under_underscore_moss_pagefind() {
        assert_eq!(
            ServedPath::for_search_asset("pagefind.js")
                .unwrap()
                .as_str(),
            "_moss/pagefind/pagefind.js"
        );
        assert_eq!(
            ServedPath::for_search_asset("fragment/en_1a2b3c.pf_fragment")
                .unwrap()
                .as_str(),
            "_moss/pagefind/fragment/en_1a2b3c.pf_fragment"
        );
    }

    #[test]
    fn for_search_asset_is_passthrough_on_case() {
        // Pagefind bakes its chunk filenames into pagefind-entry.json and
        // resolves them relative to the bundle dir — slug-lowercasing a
        // segment here would 404 at query time.
        assert_eq!(
            ServedPath::for_search_asset("Fragment/EN_ABC.pf_fragment")
                .unwrap()
                .as_str(),
            "_moss/pagefind/Fragment/EN_ABC.pf_fragment"
        );
    }

    #[test]
    fn for_search_asset_rejects_path_escapes() {
        assert!(ServedPath::for_search_asset("").is_err());
        assert!(ServedPath::for_search_asset("   ").is_err());
        assert!(ServedPath::for_search_asset("/absolute.js").is_err());
        assert!(ServedPath::for_search_asset("../escape.js").is_err());
        assert!(ServedPath::for_search_asset("..\\escape.js").is_err());
    }

    /// Binding test, mirroring `theme_mount_url_matches_theme_mount_constant`.
    #[test]
    fn search_mount_url_matches_search_mount_constant() {
        assert_eq!(
            ServedPath::search_mount_url(),
            format!("/{}/", SEARCH_MOUNT),
            "search_mount_url() must be /{SEARCH_MOUNT}/ — update the static str if SEARCH_MOUNT changes"
        );
    }

    #[test]
    fn for_previews_manifest_lives_under_underscore_moss() {
        assert_eq!(ServedPath::for_previews_manifest().as_str(), "_moss/previews.json");
    }

    #[test]
    fn for_theme_asset_lives_under_underscore_moss() {
        assert_eq!(ServedPath::for_theme_asset("background.png").unwrap().as_str(), "_moss/theme/background.png");
        assert_eq!(ServedPath::for_theme_asset("fonts/MyFont.woff").unwrap().as_str(), "_moss/theme/fonts/MyFont.woff");
    }

    #[test]
    fn for_theme_asset_rejects_path_escapes() {
        assert!(ServedPath::for_theme_asset("").is_err());
        assert!(ServedPath::for_theme_asset("../escape.png").is_err());
        assert!(ServedPath::for_theme_asset("/absolute.png").is_err());
    }

    /// Binding test: `theme_mount_url()` must always equal `"/" + THEME_MOUNT + "/"`.
    /// If THEME_MOUNT ever diverges from the hardcoded static str in `theme_mount_url`,
    /// this test will catch the drift at compile/test time.
    #[test]
    fn theme_mount_url_matches_theme_mount_constant() {
        assert_eq!(
            ServedPath::theme_mount_url(),
            format!("/{}/", THEME_MOUNT),
            "theme_mount_url() must be /{THEME_MOUNT}/ — update the static str if THEME_MOUNT changes"
        );
    }

    #[test]
    fn for_runtime_js_hashed_embeds_hash_in_stem() {
        let sp = ServedPath::for_runtime_js_hashed("theme", "abcd1234ef567890").unwrap();
        assert_eq!(sp.as_str(), "_moss/js/theme.abcd1234ef567890.js");
    }

    #[test]
    fn for_runtime_js_hashed_rejects_unsafe_names() {
        assert!(ServedPath::for_runtime_js_hashed("", "abc").is_err());
        assert!(ServedPath::for_runtime_js_hashed("foo/bar", "abc").is_err());
        assert!(ServedPath::for_runtime_js_hashed("theme.js", "abc").is_err());
        // Hyphens are valid (thumb-swap, heading-anchor use them).
        assert!(ServedPath::for_runtime_js_hashed("thumb-swap", "abc").is_ok());
        assert!(ServedPath::for_runtime_js_hashed("heading-anchor", "abc").is_ok());
    }

    #[test]
    fn for_default_stylesheet_hashed_embeds_hash() {
        let sp = ServedPath::for_default_stylesheet_hashed("abcd1234ef567890");
        assert_eq!(sp.as_str(), "_moss/style.abcd1234ef567890.css");
    }

    #[test]
    fn for_custom_stylesheet_hashed_embeds_hash() {
        let sp = ServedPath::for_custom_stylesheet_hashed("abcd1234ef567890");
        assert_eq!(sp.as_str(), "_moss/theme/style.abcd1234ef567890.css");
    }

    #[test]
    fn for_custom_script_hashed_embeds_hash() {
        let sp = ServedPath::for_custom_script_hashed("abcd1234ef567890");
        assert_eq!(sp.as_str(), "_moss/theme/script.abcd1234ef567890.js");
    }

    #[test]
    fn for_theme_script_hashed_forces_js_extension() {
        let sp = ServedPath::for_theme_script_hashed("lib/kernel.mjs", "abcd").unwrap();
        assert_eq!(sp.as_str(), "_moss/theme/lib/kernel.abcd.js");
        let sp = ServedPath::for_theme_script_hashed("kernel.js", "abcd").unwrap();
        assert_eq!(sp.as_str(), "_moss/theme/kernel.abcd.js");
        assert!(ServedPath::for_theme_script_hashed("../kernel.js", "abcd").is_err());
        assert!(ServedPath::for_theme_script_hashed("kernel.css", "abcd").is_err());
    }

    #[test]
    fn for_places_data_hashed_embeds_hash() {
        let sp = ServedPath::for_places_data_hashed("abcd1234ef567890");
        assert_eq!(sp.as_str(), "_moss/places.abcd1234ef567890.json");
    }

    #[test]
    fn hashed_constructor_to_relative_url_is_root_relative() {
        let sp = ServedPath::for_runtime_js_hashed("theme", "abc123").unwrap();
        assert_eq!(sp.to_relative_url(), "/_moss/js/theme.abc123.js");
    }
}
