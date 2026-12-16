//! Image compression pipeline (WebP variant generation).
//!
//! Mirrors the structure of `build/video.rs`: content-addressed cache,
//! async background task, per-asset error tolerance.
//!
//! ## Pipeline Overview
//!
//! ```text
//! Source (.jpg, .png) → Cache (.webp) → Output (staging_dir + canonical_dir)
//! ```
//!
//! Each image is processed through `convert_single_image()`:
//! 1. Cache lookup (return WebP from CAS if a prior encode matched current params)
//! 2. Decode via `image` crate (handles JPEG/PNG/WebP)
//! 3. Apply EXIF orientation to pixels
//! 4. Resize to `asset_paths::deployed_long_edge` (the `max_edge` cap, short-edge floor)
//! 5. Encode WebP at configured quality
//! 6. Validate encoded output
//! 7. CAS store + write transform record
//!
//! WebP is always written, even when the encoded output is larger than the
//! source. The synthesizer emits `<picture><source srcset="…webp">` for every
//! raster original; a missing variant 404s the `<source>` and the browser
//! does NOT fall back to the sibling `<img>` (HTML spec § update-the-source-set).
//! Skipping the encode to save bytes broke ~95% of imported journalism covers
//! on an imported site in the moss-import dogfood (2026-05-21).
//!
//! ## Cross-crate caveat
//!
//! The `webp` crate (v0.3) builds against `image = 0.25`, while this crate
//! uses `image = 0.24`. We therefore do not call `webp::Encoder::from_image`
//! — instead we extract raw RGB/RGBA bytes from the 0.24 `DynamicImage` and
//! pass them to `webp::Encoder::from_rgb` / `from_rgba`. This avoids pulling
//! in a second copy of the `image` crate and sidesteps the API mismatch.
//!
//! ## ICC profile preservation
//!
//! Deferred for v1. The `webp` 0.3 crate's simple encoder API does not expose
//! WebPMux-based ICCP chunk embedding; adding it would require using
//! `libwebp-sys` directly. Wide-gamut color preservation is tracked as a
//! follow-up (see plan "Risks & follow-ups" → wide-gamut color).
//! TODO: preserve ICC profile via WebPMux

use crate::build::scan::path_collision::on_disk;
use crate::moss_paths::MossPaths;
use crate::types::assets::Failure;
use crate::types::services::{BackgroundContext, BuildServices};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use tokio::sync::mpsc;

use crate::build::coordinator::EmitMessage;
use crate::build::lifecycle::cas_heal::{rematerialize_with_record, HealOutcome, StagedLinks};
use crate::build::manifest::HashBucket;
use crate::advisory::{Action, Advisory, Scope, Severity};
use crate::build::progress::{format_progress_message, PipelineEvent};
use serde::{Deserialize, Serialize};
// The rung encode unit lives in the sibling `rungs` module (extracted per
// MIGRATION-STATE's image.rs debt row, Task 10.5). The dispatch-side rung loop
// and the fingerprint-skip heal block stay here and CALL into it.
use super::rungs::{decode_oriented, encode_rungs, redispatch_note, RungOutcome};
use super::sniff::{has_cmyk_profile, is_animated_gif, is_animated_webp};

// ---------------------------------------------------------------------------
// Data types (foundation from Task 1)
// ---------------------------------------------------------------------------

/// One image queued for conversion to WebP.
///
/// Populated during scan, drained by the background image conversion task.
#[derive(Debug, Clone)]
pub struct ImageConversionItem {
    /// Source path relative to the scanned vault root.
    pub source_path: PathBuf,
    /// Content-addressed OID of the source file (sha256 hex).
    pub source_oid: String,
    /// Lowercase extension without dot ("jpg", "png", "webp", etc.).
    pub ext: String,
    /// Source pixel dimensions from the scan (`None` if the header read failed).
    /// Drives the background encoder's megapixels-in-flight memory budget so a
    /// handful of huge images can't decode concurrently and OOM the process.
    pub dimensions: Option<(u32, u32)>,
    /// `None`: encode. `Some`: this build will not encode the variants, but
    /// the item is collected anyway — deliberately — so it reaches the
    /// registration loop in `media/promise.rs`, which settles its variant
    /// URLs instead of leaving them unregistered. The synthesizer emits
    /// `<picture><source srcset="…webp">` for every png/jpg/jpeg from the
    /// extension alone and cannot see registration, and a chosen `<source>`
    /// that 404s is not recoverable.
    ///
    /// - [`SkipReason::SourceInTheCloud`]: registered Pending with
    ///   a source passthrough, because the bytes are on their way down. It
    ///   must NOT reach the encoder, which would read the source, take an
    ///   `EDEADLK`, and mark the variant `Failed` — turning "still
    ///   downloading" into "⚠ asset failed" in the preview. See
    ///   `build::cloud_ledger` for why the absence is recorded rather than
    ///   silently handled here.
    /// - [`SkipReason::Cmyk`] / [`SkipReason::NotAnImage`]: registered
    ///   `Failed`, so the post-seal degrade pass drops the
    ///   `<source>` and the page falls through to the original `<img>`.
    ///
    /// Every other verdict is a bare `<img>` on the emission side and needs
    /// no registration; those items are dropped in the collector.
    pub skip: Option<SkipReason>,
    /// What the dispatch that queued this item saw of its source, and so what its
    /// worker vouches for if it delivers. The worker takes no stat of its own: a later
    /// one pairs a rewrite's new stat with the old bytes' `source_oid`. `None` where no
    /// dispatch queued the item (a headless run, a test): nothing is marked for it.
    /// The `Arc` is the mark's identity: a later dispatch of the same unchanged
    /// source makes its own.
    pub(crate) fingerprint: Option<Arc<ImageFingerprint>>,
    /// The scan found no colour for this picture, so the dispatch asks whether a
    /// preview is waiting on it; a settled picture costs no read.
    pub(crate) scanned_without_colour: bool,
}

/// Where a picture's WebP base is written and served: under its folder's
/// address, which a WebP source shares with the picture itself.
pub(crate) fn webp_address(rel_source: &str, dir_overrides: &HashMap<String, String>) -> String {
    moss_core::asset_paths::to_webp(&crate::build::render::resolve_path_with_overrides(rel_source, dir_overrides))
}

impl ImageConversionItem {
    /// An encoded WebP source writes its resized base at the source's own
    /// output path. Other formats produce a separate variant; skipped items
    /// never own the base. Decide from the collected plan, never fresh I/O.
    pub(crate) fn owns_source_base(&self) -> bool {
        moss_core::asset_paths::is_webp_source_ext(&self.ext) && self.skip.is_none()
    }

    /// The worker is done with this image: its dispatch's marker ends and, when the
    /// worker `delivered`, the source it was queued for is recorded as delivered,
    /// alongside whatever `advisories` this delivery has to say about it.
    fn ended(&self, folder: &str, delivered: bool, advisories: &[Advisory]) {
        if let Some(fingerprint) = &self.fingerprint {
            end_image_item(folder, &self.source_path.to_string_lossy(), fingerprint, delivered, advisories);
        }
    }

    /// A later dispatch no longer wants this item's encode: the picture left
    /// every page, or was queued again over other bytes.
    fn withdrawn(&self, folder: &str) -> bool {
        self.fingerprint.as_ref().is_some_and(|mine| !image_mark_stands(folder, &self.source_path.to_string_lossy(), mine))
    }
}

/// Outcome of converting a single image to WebP.
///
/// This struct is the value carried through the singleflight dedup map so all
/// concurrent callers sharing a single conversion receive the full result —
/// including any error — without needing an out-of-band side channel.
///
/// Convention: when `error.is_some()`, the conversion failed. The other fields
/// hold placeholder zeroes/None and must not be interpreted as meaningful output.
#[allow(dead_code)] // Fields read by dispatch layer and tests
#[derive(Debug, Clone)]
pub struct ImageConversionOutcome {
    /// OID of the encoded WebP in the object store. `None` only on
    /// conversion error (in which case `error` is `Some`).
    pub webp_oid: Option<String>,
    /// Size of the encoded WebP in bytes (0 on error).
    pub webp_size: u64,
    /// Size of the source image in bytes (for size-reduction reporting).
    pub original_size: u64,
    /// Set when conversion failed. All other fields are placeholder values.
    /// Carried inside the outcome so singleflight waiters receive the error
    /// message in-band.
    pub error: Option<String>,
    /// Per-rung results of the responsive ladder encode (Task 5). Empty when
    /// the source has no ladder (below threshold / non-raster gate) or when
    /// the BASE conversion failed — rungs only run after base success. The
    /// dispatch layer walks these to link/`set_ready`/register each rung for
    /// ITS OWN item paths (the outcome may be singleflight-shared across
    /// duplicate-content items at different paths).
    pub rungs: Vec<RungOutcome>,
}

/// Knobs for the WebP encode pass.
#[derive(Debug, Clone)]
pub struct ImageCompressionConfig {
    /// WebP quality 0-100. 80 is the visually-lossless sweet spot.
    pub quality: u8,
    /// Long-edge cap for the deploy resize (`asset_paths::deployed_long_edge`,
    /// which also keeps an elongated image's short edge at `max_edge / 2`).
    /// Default: `asset_paths::DEPLOY_MAX_EDGE` (2400, retina).
    pub max_edge: u32,
    /// Drop EXIF metadata (privacy + ~10-50KB savings). ICC profile is preserved separately.
    pub strip_exif: bool,
    /// Skip processing if source is smaller than this AND fits in max_edge.
    pub min_size_kb: u64,
}

impl Default for ImageCompressionConfig {
    fn default() -> Self {
        Self {
            quality: 80,
            max_edge: moss_core::asset_paths::DEPLOY_MAX_EDGE,
            strip_exif: true,
            min_size_kb: 200,
        }
    }
}

impl ImageCompressionConfig {
    /// Serialize the encoding-relevant parameters for cache keying.
    ///
    /// `min_size_kb` is intentionally omitted — it's a skip-decision input,
    /// not an encoding parameter, so changing it should not invalidate
    /// cached encodings.
    pub(crate) fn to_params(&self) -> serde_json::Value {
        serde_json::json!({
            "quality": self.quality,
            "max_edge": self.max_edge,
            "strip_exif": self.strip_exif,
            "alpha_preserved": true,
            // 2 = `deployed_long_edge`'s short-edge floor. A kept entry made
            // under another rule is reused only while its pixel size still
            // fits (`Fit::Kept`); these keys force a re-encode only under
            // `Fit::Exact`.
            "resize_policy": 2,
            "method": WEBP_METHOD,
        })
    }
}

// ---------------------------------------------------------------------------
// Skip rules
// ---------------------------------------------------------------------------

/// Why `convert_single_image` was skipped for a particular source.
///
/// Each variant corresponds to a predicate in `should_skip`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SkipReason {
    /// SVG — vector, already small and not usefully rasterized to WebP here.
    Svg,
    /// Animated GIF — animation-preserving WebP is out of scope for v1.
    AnimatedGif,
    /// Animated WebP — already WebP and animation-preserving re-encode is out of scope.
    AnimatedWebp,
    /// HEIF on a computer with no HEIF decoder, and no encode of it kept.
    Heic,
    /// A JPEG with a CMYK print profile, which the browser colour-manages and
    /// a plain decode would not match.
    Cmyk,
    /// Source is small AND already fits within max_edge — re-encoding wastes CPU.
    AlreadySmall,
    /// File has an image extension but its magic bytes don't match any known
    /// image format. Common cause: an HTML 404 page saved with a .png/.jpg
    /// extension (e.g. from a broken download). Silently skipped so the user
    /// doesn't see a red advisory for a file that was never a real image.
    NotAnImage,
    /// The source bytes are still in the cloud, so nothing about this file's
    /// CONTENT can be decided yet.
    ///
    /// Unlike every other variant, this one is **never cached** — see the
    /// guard at the top of [`should_skip`]. It is also not really a skip: the
    /// caller still collects the item so its variant promise gets registered,
    /// and only the encode is skipped.
    SourceInTheCloud,
}

/// What the first bytes of a file say about it — including "they did not say".
///
/// The third case is the point. This was a `bool`, and `false` meant both "the
/// bytes are not an image" and "there were no bytes to look at", which is how a
/// perfectly good PNG became permanently cached as [`SkipReason::NotAnImage`]:
/// a verdict keyed by content OID, about content nobody read, for a file whose
/// content never changes. Reproduced end to end on a real vault — three valid
/// images, zero `.webp` variants emitted, `<source srcset>` still emitted for
/// all three, and no warning printed.
///
/// `should_skip` has a cloud guard upstream of this, but that guard asks
/// `icloud::is_evicted`, which is macOS-only and answers about *now* while the
/// read happens a moment later. This type is what makes the write-back safe
/// without depending on either.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MagicVerdict {
    /// Magic bytes matched a known raster format.
    Image,
    /// Bytes were read, and they are not any format moss knows.
    NotAnImage,
    /// The bytes could not be read at all — eviction, permissions, a vanished
    /// file. Says nothing about the content, so nothing about the content may
    /// be cached.
    Unreadable,
}

/// Classifies the first bytes of `path` against the known raster magic
/// sequences. Reads at most 12 bytes.
///
/// An I/O error is [`MagicVerdict::Unreadable`], never `NotAnImage` — see
/// [`MagicVerdict`] for why the distinction is load-bearing rather than tidy.
///
/// Recognised signatures:
/// - PNG:  `\x89PNG`
/// - JPEG: `\xFF\xD8\xFF`
/// - GIF:  `GIF8`
/// - WebP: `RIFF????WEBP` (bytes 0-3 + 8-11)
/// - BMP:  `BM`
/// - TIFF: `II\x2A\x00` (LE) or `MM\x00\x2A` (BE) — 4-byte check to avoid
///   false positives from text files whose first two bytes happen to be "II"/"MM"
/// - AVIF/HEIC: `ftyp` at offset 4 (ISO Base Media file format)
fn image_magic(path: &Path) -> MagicVerdict {
    use std::io::Read;
    let mut buf = [0u8; 12];
    let Ok(mut f) = std::fs::File::open(path) else {
        return MagicVerdict::Unreadable;
    };
    // `read`, not `unwrap_or(0)`. On a dataless file `File::open` SUCCEEDS —
    // the fail-fast policy surfaces `EDEADLK` here, at the first read — so
    // swallowing this error was the whole bug: "the download has not finished"
    // arrived as "zero bytes", and zero bytes read as "not an image".
    let Ok(n) = f.read(&mut buf) else {
        return MagicVerdict::Unreadable;
    };
    // A short read is genuinely inconclusive too: a provider can hand back a
    // prefix, and a 1-byte file is not a format moss can rule out from bytes
    // it does not have. Costs one re-probe next build; the alternative is a
    // permanent verdict.
    if n < 2 {
        return MagicVerdict::Unreadable;
    }
    // PNG
    if n >= 4 && buf[..4] == [0x89, b'P', b'N', b'G'] {
        return MagicVerdict::Image;
    }
    // JPEG
    if n >= 3 && buf[..3] == [0xFF, 0xD8, 0xFF] {
        return MagicVerdict::Image;
    }
    // GIF
    if n >= 4 && &buf[..4] == b"GIF8" {
        return MagicVerdict::Image;
    }
    // WebP: "RIFF" at 0..4, "WEBP" at 8..12
    if n >= 12 && &buf[..4] == b"RIFF" && &buf[8..12] == b"WEBP" {
        return MagicVerdict::Image;
    }
    // BMP
    if n >= 2 && &buf[..2] == b"BM" {
        return MagicVerdict::Image;
    }
    // TIFF: little-endian b"II\x2A\x00" or big-endian b"MM\x00\x2A"
    // 4-byte check avoids false positives from text starting with "II"/"MM".
    if n >= 4 && (&buf[..4] == b"II\x2A\x00" || &buf[..4] == b"MM\x00\x2A") {
        return MagicVerdict::Image;
    }
    // AVIF / HEIC / HEIF — ISO Base Media: "ftyp" box at offset 4
    if n >= 8 && &buf[4..8] == b"ftyp" {
        return MagicVerdict::Image;
    }
    MagicVerdict::NotAnImage
}

/// Transform name under which `should_skip`'s cached verdict is stored in
/// this computer's records
/// ([`crate::build::cache::TransformCache::machine_local`]). Not a real converted-image
/// output — the "output blob" is a tiny JSON encoding of the `Option<SkipReason>`
/// verdict itself, stored via `ObjectStore::store_bytes` so it can reuse the
/// exact same content-addressed, params-aware, existence-verified cache
/// already trusted for real conversion outputs (`image/webp`,
/// `image/sized-raster`).
const FORMAT_PROBE_TRANSFORM: &str = "format-probe";

/// Bump whenever `probe_cmyk_magic_already_small`'s decision rules change
/// (new magic signature, different CMYK heuristic, a changed
/// `raster_with_picture`/rung precedence, etc). Unlike the `image/webp`/
/// `image/sized-raster` caches — whose entire behavior is parameterized by
/// `ImageCompressionConfig`, so a config change is already a cache miss —
/// this cache's verdict also depends on Rust code that isn't expressed as a
/// config value. The records persist across moss
/// upgrades, so without a version in the key, a future logic change would
/// silently keep serving the OLD verdict for every unchanged file, forever.
/// Folded into `params` below so a version bump is an ordinary cache miss,
/// exactly like a config change.
///
/// **1 → 2**: an unreadable source used to be indistinguishable from
/// a file that is not an image, so a cloud-evicted PNG could be cached as
/// `NotAnImage` — permanently, since the verdict is keyed by content OID and an
/// evicted file's content never changes. The decision rule changed, so the
/// version changes with it; that also invalidates every entry a build made while
/// the bug was live, which is the cheapest possible migration for vaults nobody
/// can inspect. It costs a re-probe of each image once, not a re-encode.
///
/// **2 → 3**: the dimension read inside this probe (the `AlreadySmall` check)
/// switched from extension-only to content-sniffed, so a mislabeled file that
/// used to fail the read (and thus never skip) can now read real dimensions
/// and be judged `AlreadySmall` — a different, newly-correct verdict the old
/// version would still be serving.
///
/// **3 → 4**: a CMYK JPEG is skipped only when it embeds a CMYK profile.
/// One without a profile is decoded by plain inversion, as libjpeg, Chromium
/// and Firefox draw it (Safari assumes Generic CMYK), and is encoded.
const FORMAT_PROBE_VERSION: u32 = 4;

impl SkipReason {
    /// Whether a source skipped for this reason still has to be collected so
    /// the registration loop can settle the `<picture><source>` the
    /// synthesizer emits for it — see `ImageConversionItem::skip`.
    ///
    /// The promise exists only for the conversion set (png/jpg/jpeg): webp
    /// carries its ladder on `<img srcset>` whose base URL IS the source, so
    /// marking that URL `Failed` would replace the file itself with a warning.
    pub(crate) fn settles_a_promised_variant(&self, ext: &str) -> bool {
        match self {
            SkipReason::SourceInTheCloud => true,
            SkipReason::Heic => true,
            SkipReason::Cmyk | SkipReason::NotAnImage => {
                moss_core::asset_paths::is_ladder_source_ext(ext)
                    && !moss_core::asset_paths::is_webp_source_ext(ext)
            }
            _ => false,
        }
    }

    /// `Some` for a verdict whose variants settle `Failed` — the message is
    /// the preview's warning tile until the degrade pass removes the
    /// `<source>`. `None` for one whose variants stay Pending (the bytes are
    /// on their way down) and for every verdict that is never collected.
    pub(crate) fn failure_message(&self) -> Option<&'static str> {
        match self {
            SkipReason::Cmyk => Some(
                "CMYK JPEG with a print profile: published as the original",
            ),
            SkipReason::NotAnImage => Some("not a recognised image format"),
            SkipReason::Heic => Some("this computer cannot read HEIC pictures: build once on a Mac or iPhone"),
            _ => None,
        }
    }
}

/// Decide whether to skip encoding a given source image.
///
/// Called before any decoding work. Two tiers:
///
/// 1. Extension-only checks (`Svg`), a HEIF with no decoder and no kept encode, and the animated-gif/webp sniff —
///    always run fresh, never cached. The animated check is deliberately
///    left uncached per `scan.rs`'s documented policy (a stale cached
///    `is_animated` could silently mis-skip a file edited in place); it's
///    also already cheap (bounded ≤4 KB reads, extension-gated).
/// 2. The magic-byte / CMYK / AlreadySmall decision — genuinely expensive
///    (opens and decodes the file) and, unlike animated-ness, purely a
///    function of (source content, `min_size_kb`, `max_edge`): the same
///    bytes under the same config knobs always produce the same verdict.
///    Cached in `TransformCache` under [`FORMAT_PROBE_TRANSFORM`], keyed by
///    `source_oid` with those two config knobs as `params` — a changed
///    source or a changed config value is automatically a cache miss.
///    Covers every outcome uniformly, including `None` ("proceed to
///    conversion"), so skip-category images benefit exactly like
///    convert-bound ones.
pub(crate) fn should_skip(
    source_path: &Path,
    ext: &str,
    file_size: u64,
    config: &ImageCompressionConfig,
    transforms: &crate::build::cache::TransformCache,
    source_oid: &str,
    // Passed in rather than probed here so this function stays testable off
    // macOS, where `icloud::is_evicted` is a compile-time `false` and the
    // regression below could not otherwise be exercised at all.
    source_in_the_cloud: bool,
) -> Option<SkipReason> {
    // A source still in the cloud gets NO verdict, and — the part that matters
    // — no CACHED verdict.
    //
    // This must precede every branch below, including the cheap extension ones,
    // because the cache read/write straddles them. The failure it prevents:
    // `probe_cmyk_magic_already_small` calls `has_image_magic`, which cannot
    // tell an unreadable file from a file that is not an image. `File::open`
    // SUCCEEDS on a dataless file — the fail-fast policy only surfaces
    // `EDEADLK` at the first `read`, where `.unwrap_or(0)` becomes "zero bytes"
    // and `n < 2` returns `false`. Verdict: `NotAnImage`.
    //
    // That verdict was then written back to the TransformCache under the
    // source's CONTENT oid. The content of an evicted file never changes, so
    // the OID never changes, so the verdict outlives the eviction that caused
    // it — forever. The image is dropped from `image_items` on every future
    // build, so nothing calls `set_pending` and nothing registers a
    // passthrough, while the synthesizer keeps emitting
    // `<picture><source srcset="…webp">` from the extension alone. A chosen
    // `<source>` that 404s is not recoverable, and the image-set
    // fingerprint is stat-keyed while eviction preserves size and mtime, so the
    // heal pass never revisits it either. A transient cloud state became
    // permanent corruption of the published site.
    //
    // `scan.rs` already refuses to write non-answers into the stat cache for
    // this exact reason ("a cached `dimensions: None` would be permanent"). The
    // general rule, which this guard is one instance of: never persist a
    // verdict derived from bytes you could not read.
    if source_in_the_cloud {
        return Some(SkipReason::SourceInTheCloud);
    }

    let ext_lower = ext.to_ascii_lowercase();

    if ext_lower == "svg" {
        return Some(SkipReason::Svg);
    }
    // Before the format probe: a record another computer wrote says "encode
    // it", which this one cannot. Its encodes, travelling with the folder,
    // still serve; with none, nothing about the bytes is decided here, so
    // nothing is written down.
    if super::sniff::is_heif(source_path)
        && !super::decode::decodes_heif(source_path)
        && super::rungs::kept_base(transforms, source_oid, &config.to_params(), source_path, config.max_edge).is_none()
    {
        return Some(SkipReason::Heic);
    }
    if ext_lower == "gif" && is_animated_gif(source_path) {
        return Some(SkipReason::AnimatedGif);
    }
    if ext_lower == "webp" && is_animated_webp(source_path) {
        return Some(SkipReason::AnimatedWebp);
    }

    // `min_size_kb`/`max_edge` are the only config fields the probe below
    // reads (see the AlreadySmall branch inside `probe_cmyk_magic_already_small`).
    // Folded into the cache key so a config change can never serve a stale
    // verdict computed under different settings.
    //
    // `ext_lower` is ALSO part of the key, even though the source content is
    // what's hashed into `source_oid` — two files can share identical bytes
    // under different extensions (e.g. a small icon saved as both `.bmp` and
    // `.png`), and `probe_cmyk_magic_already_small` branches on extension for
    // the same reason as the guard above: `raster_with_picture` forbids
    // `AlreadySmall` for png/jpg/jpeg specifically because the synthesizer
    // emits an unconditional `<picture><source>` for those. Without `ext` in
    // the key, probing the `.bmp` copy first would cache `Some(AlreadySmall)`
    // and the `.png` copy would then inherit that verdict, skip conversion,
    // and strand the `<source>` the synthesizer still emits — the exact
    // 2026-05-19 failure class this guards against.
    let params = serde_json::json!({
        "min_size_kb": config.min_size_kb,
        "max_edge": config.max_edge,
        "ext": ext_lower,
        "v": FORMAT_PROBE_VERSION,
    });

    // Empty `source_oid` means the caller couldn't resolve one on the cheap
    // stat-match fast path (new/changed file, index miss — see
    // `collect_images_for_conversion`). Never consult or write the cache in
    // that case: a shared "" key would let one file's verdict leak into an
    // unrelated file's result if two different unresolved-OID images are
    // probed in the same build. Falling through just means this file
    // recomputes fresh, same as before this cache existed.
    //
    // Verdicts live in this computer's records, never the synced ones: cheap
    // to recompute (header reads), costly to sync (a rule change would rewrite
    // one synced record per picture). Older entries in the synced records are
    // left unread.
    let local = transforms.machine_local();
    let verdicts = local.as_ref().unwrap_or(transforms);
    let probe_key = (verdicts.root().to_path_buf(), source_oid.to_string(), params.to_string());
    if !source_oid.is_empty() {
        // A record whose blob vanished or is corrupt falls through to a fresh
        // probe below, whose write-back repairs the entry.
        let known = PROBED.get(&probe_key).or_else(|| {
            let cached_oid = verdicts.find_cached_output(source_oid, FORMAT_PROBE_TRANSFORM, &params, crate::build::cache::RecordMode::Request)?;
            serde_json::from_slice::<Option<SkipReason>>(&fs::read(verdicts.objects().get_path(&cached_oid)?).ok()?).ok()
        });
        if let Some(verdict) = known {
            PROBED.put(probe_key, verdict.clone());
            return verdict;
        }
    }

    let verdict = probe_cmyk_magic_already_small(source_path, &ext_lower, file_size, config);

    // The second half of "never persist a verdict derived from bytes you could
    // not read", and the half that does not depend on `icloud::is_evicted`.
    // The guard at the top of this function asks the provider, on macOS, about
    // the state a moment BEFORE the read; this asks the read itself, on every
    // platform, and so also covers a permissions error, a file deleted mid-build,
    // and the race between those two moments. Returned to the caller, never
    // written down.
    if verdict == Some(SkipReason::SourceInTheCloud) {
        return verdict;
    }

    // A lost write-back costs one re-probe next build; this call's verdict
    // is returned either way.
    if !source_oid.is_empty() {
        if let Ok(json_bytes) = serde_json::to_vec(&verdict) {
            if let Ok(blob_oid) = verdicts.objects().store_bytes(&json_bytes) {
                let merged = verdicts.merge(source_oid, file_size, crate::build::cache::RecordMode::Recomputable, |record| {
                    record.transforms.insert(
                        FORMAT_PROBE_TRANSFORM.to_string(),
                        crate::build::cache::TransformEntry {
                            validation: None,
                            oid: blob_oid,
                            size: json_bytes.len() as u64,
                            params,
                        },
                    );
                });
                if let Err(e) = merged {
                    log::info!("[format-probe] failed to write transform record: {}", e);
                }
            }
        }
        PROBED.put(probe_key, verdict.clone());
    }

    verdict
}

/// Format-probe verdicts this process has read or made, by the cache that
/// holds them and that cache's own key (source content, then params), so a
/// rebuild in a long-lived process reads no record for an image it has
/// already asked about.
static PROBED: crate::build::cache::KeyedMemo<(PathBuf, String, String), Option<SkipReason>> = crate::build::cache::KeyedMemo::new();

/// The expensive, content-stable portion of `should_skip`: magic-byte match,
/// CMYK-ness, and the AlreadySmall size/dimension carve-out. Extracted so
/// `should_skip` can cache its result as a single unit — see
/// [`FORMAT_PROBE_TRANSFORM`].
fn probe_cmyk_magic_already_small(
    source_path: &Path,
    ext_lower: &str,
    file_size: u64,
    config: &ImageCompressionConfig,
) -> Option<SkipReason> {
    if (ext_lower == "jpg" || ext_lower == "jpeg") && has_cmyk_profile(source_path) {
        return Some(SkipReason::Cmyk);
    }

    // Magic-byte check: if the file carries an image extension but its content
    // doesn't look like any known image format, skip it immediately.  The
    // canonical example is an HTML 404 page saved as .png (e.g. from a broken
    // download or a misconfigured server).  Without this guard the PNG decoder
    // attempts to parse HTML, fails, and surfaces a red "Image conversion
    // failed" advisory — alarming for something that was never an image.
    //
    // SVG is excluded above (no magic bytes to check for text formats).
    // For all other image extensions, a magic MISMATCH means NotAnImage —
    // an unreadable file means nothing at all, and takes the SourceInTheCloud
    // path so the caller registers the variant promise and the verdict is
    // never cached. "In the cloud" is the overwhelmingly common cause; a
    // chmod-000 file takes the same route and is re-probed next build, which
    // is the correct outcome for both.
    match image_magic(source_path) {
        MagicVerdict::Image => {}
        MagicVerdict::NotAnImage => return Some(SkipReason::NotAnImage),
        MagicVerdict::Unreadable => return Some(SkipReason::SourceInTheCloud),
    }

    // AlreadySmall: both size AND dimension constraints met. Note: if
    // sniff_dimensions() fails (corrupt / non-image), we do NOT skip — let
    // convert_single_image fail per-image with a warning, rather than
    // silently shipping the original.
    //
    // Restricted to the CONVERSION set (png|jpg|jpeg). The synthesizer
    // (`render/image.rs::is_raster_original`) emits `<picture><source
    // srcset="…webp">` for every png/jpg/jpeg unconditionally, so skipping the
    // encode for those would 404 the source and break the picture chain (HTML
    // spec § update-the-source-set — the browser does NOT fall back to the
    // sibling <img>). For other formats (gif, bmp, tiff) the synthesizer emits
    // a bare <img>, so AlreadySmall remains a valid CPU optimization.
    //
    // WebP is NOT in the conversion set — despite joining `is_ladder_source_ext`
    // in Phase B (Task 12). A webp SOURCE is already webp: emission gives it
    // `<img src="photo.webp" srcset=…>` where the base `src` IS the source
    // (served verbatim on a skip), so a rung-FREE small webp can still take the
    // AlreadySmall skip and avoid a wasteful webp→webp re-encode — hence the
    // `&& !is_webp_source_ext(&ext_lower)` keeping webp out of
    // `raster_with_picture` so it falls into the carve-out below.
    //
    // A webp that DOES carry rungs must encode them — skipping would strand
    // emitted-but-unencoded rung candidates (a non-recoverable srcset 404).
    // The `webp_carries_rungs` sub-test below draws that line.
    //
    // The `is_animated=false` literal is provably correct (an animated webp
    // returned SkipReason::AnimatedWebp above and never reaches here) — full
    // rationale on asset_paths::ladder_rungs.
    //
    // `webp_carries_rungs` must ask "does the ladder carry a rung?" on the SAME
    // oriented dims scan/emission/registration/encode use — scan now swaps EXIF
    // 5-8 dims for ladder sources (design follow-up #1). Else an EXIF-rotated
    // webp whose ORIENTED ladder is non-empty but STORED ladder is empty gets
    // AlreadySmall-skipped while emission still promises its rung → stranded,
    // never-encoded rung (a non-recoverable publish-404). Only width-
    // derived emptiness is orientation-sensitive; `w.max(h)` is invariant, and
    // the extra bounded EXIF read is webp-only.
    let raster_with_picture = moss_core::asset_paths::is_ladder_source_ext(ext_lower)
        && !moss_core::asset_paths::is_webp_source_ext(ext_lower);
    if !raster_with_picture && file_size < config.min_size_kb.saturating_mul(1024) {
        if let Ok((w, h)) = super::decode::sniff_dimensions(source_path) {
            let (lw, lh) = if ext_lower == "webp"
                && crate::build::scan::scan::should_swap_dimensions(read_exif_orientation(
                    source_path,
                )) {
                (h, w)
            } else {
                (w, h)
            };
            let webp_carries_rungs = ext_lower == "webp"
                && !moss_core::asset_paths::ladder_rungs(lw, lh, false).is_empty();
            if !webp_carries_rungs && w.max(h) < config.max_edge {
                return Some(SkipReason::AlreadySmall);
            }
        }
    }

    None
}

/// Collect encoding and promise-settlement decisions from scanned images.
/// Encoding items carry a stat-resolved source OID when available; a cache
/// miss defers hashing to the worker. Skipped items remain only when their
/// promised URLs need settlement before first paint.
pub(crate) fn collect_images_for_conversion(
    project_structure: &crate::types::content::ProjectStructure,
    transforms: &crate::build::cache::TransformCache,
    hash_index: &mut crate::build::cache::HashIndex,
    config: &ImageCompressionConfig,
    evidence: Option<&crate::build::cloud_ledger::InputEvidence>,
) -> Vec<ImageConversionItem> {
    let mut items = Vec::new();

    for media_meta in &project_structure.image_files {
        let file_path = on_disk(Path::new(&project_structure.root_path), &media_meta.path);

        // Resolve the source OID by STAT-MATCH ONLY — never hash here: the scan
        // has hashed every local image and saved the index. A miss (a file still
        // in the cloud, or one changed since the scan) leaves the OID empty, and
        // the background worker (`run_image_conversion`) resolves it.
        let source_oid = std::fs::metadata(&file_path)
            .ok()
            .and_then(|m| {
                hash_index
                    .lookup(&media_meta.path, &crate::build::stat::FileStat::of(&m))
                    .map(str::to_string)
            })
            .unwrap_or_default();

        // One `lstat`, no read — `is_evicted` never materializes anything, so
        // asking is cheap even for a vault that is entirely local.
        let source_in_the_cloud = crate::build::icloud::is_evicted(&file_path);
        if source_in_the_cloud {
            if let Some(evidence) = evidence { evidence.pending(&file_path); }
        }

        let file_size = media_meta.size;
        if let Some(reason) = should_skip(
            &file_path,
            &media_meta.file_type,
            file_size,
            config,
            transforms,
            &source_oid,
            source_in_the_cloud,
        ) {
            // A verdict that leaves an emitted `<source>` behind does NOT drop
            // the file: the item is collected, with the verdict, so the
            // registration loop can settle the variant URLs the synthesizer
            // has already promised — see `ImageConversionItem::skip`. The
            // `<picture>` promise is only ever made for png/jpg/jpeg, so a
            // `NotAnImage` gif or a mislabelled webp still drops here.
            if let (SkipReason::Heic, Some(message)) = (&reason, reason.failure_message()) {
                log::warn!("{}: {message}", media_meta.path);
            }
            if reason.settles_a_promised_variant(&media_meta.file_type) {
                log::debug!(
                    "Image {}: {:?} — registering its variants, skipping the encode",
                    media_meta.path,
                    reason
                );
                items.push(ImageConversionItem {
                    source_path: PathBuf::from(&media_meta.path),
                    source_oid,
                    ext: media_meta.file_type.clone(),
                    dimensions: media_meta.dimensions,
                    skip: Some(reason),
                    fingerprint: None,
                    scanned_without_colour: media_meta.dominant_color.is_none(),
                });
                continue;
            }
            if reason == SkipReason::NotAnImage {
                log::warn!(
                    "Skipping {}: file has an image extension but is not a recognised image format (magic bytes mismatch)",
                    media_meta.path
                );
            } else {
                log::trace!(
                    "Skipping image {}: {:?}",
                    media_meta.path, reason
                );
            }
            continue;
        }

        items.push(ImageConversionItem {
            source_path: PathBuf::from(&media_meta.path),
            source_oid,
            ext: media_meta.file_type.clone(),
            dimensions: media_meta.dimensions,
            skip: None,
            fingerprint: None,
            scanned_without_colour: media_meta.dominant_color.is_none(),
        });
    }

    items
}

// ---------------------------------------------------------------------------
// EXIF orientation handling
// ---------------------------------------------------------------------------

/// Apply one of the 8 EXIF orientation transforms to a decoded image.
///
/// Reference: https://www.exif.org/Exif2-2.PDF §4.6.4 tag 0x0112.
///
/// - 1 = identity
/// - 2 = flip horizontal
/// - 3 = rotate 180°
/// - 4 = flip vertical
/// - 5 = transpose (flip-h then rotate 270° cw, i.e. rotate 90° ccw)
/// - 6 = rotate 90° cw
/// - 7 = transverse (flip-h then rotate 90° cw)
/// - 8 = rotate 90° ccw (= rotate 270° cw)
pub(crate) fn apply_exif_orientation(img: image::DynamicImage, orientation: u32) -> image::DynamicImage {
    match orientation {
        1 => img,
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.fliph().rotate90(),
        6 => img.rotate90(),
        7 => img.fliph().rotate270(),
        8 => img.rotate270(),
        _ => img, // Unknown orientation — leave untouched.
    }
}

/// Read the EXIF Orientation tag (0x0112) from the PRIMARY IFD.
///
/// Returns 1 (identity) if absent, unreadable, or not applicable.
pub(crate) fn read_exif_orientation(path: &Path) -> u32 {
    fs::File::open(path).map_or(1, |file| exif_orientation(std::io::BufReader::new(file)))
}

/// [`read_exif_orientation`] of a picture already open.
pub(crate) fn exif_orientation(mut picture: impl std::io::BufRead + std::io::Seek) -> u32 {
    let Ok(exif) = exif::Reader::new().read_from_container(&mut picture) else {
        return 1;
    };
    if let Some(field) = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
        if let exif::Value::Short(ref values) = field.value {
            if let Some(&v) = values.first() {
                return v as u32;
            }
        }
    }
    1
}

// ---------------------------------------------------------------------------
// Alpha flattening
// ---------------------------------------------------------------------------

/// Composite an image with alpha against a white background.
///
/// Used only by the deployed JPEG fallback (`fallback_raster::encode_sized_raster`
/// / `encode_jpeg`): JPEG has no alpha channel, so a source with transparency
/// must be composited onto *something* before that encode. The WebP passes
/// (`image.rs`'s base encode, `rungs.rs`'s ladder encode) do not call this —
/// `encode_webp` encodes alpha directly via `from_rgba`, and a PNG's own
/// deployed fallback keeps its alpha too (`encode_sized_png`).
///
/// Non-alpha images are returned unchanged. The returned image always has
/// color type `Rgb8` when the input had alpha, or the original type otherwise.
pub(crate) fn flatten_alpha_to_white(img: image::DynamicImage) -> image::DynamicImage {
    if !img.color().has_alpha() {
        return img;
    }
    let (w, h) = (img.width(), img.height());
    let rgba = img.to_rgba8();
    let mut out = image::RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as f32 / 255.0;
        out.put_pixel(x, y, image::Rgb([
            (px[0] as f32 * a + 255.0 * (1.0 - a)) as u8,
            (px[1] as f32 * a + 255.0 * (1.0 - a)) as u8,
            (px[2] as f32 * a + 255.0 * (1.0 - a)) as u8,
        ]));
    }
    image::DynamicImage::ImageRgb8(out)
}

// ---------------------------------------------------------------------------
// WebP encoding
// ---------------------------------------------------------------------------

/// libwebp's speed/size trade-off, 0 (fastest) to 6; its default is 4. At 2
/// the encode takes about 43% less CPU for about 3% more bytes, with no change
/// a person sees at the quality moss uses.
pub(crate) const WEBP_METHOD: i32 = 2;

/// `webp::Encoder::encode`'s lossy settings, with `method` set.
pub(crate) fn encode_lossy(encoder: &webp::Encoder, quality: u8, method: i32) -> Vec<u8> {
    let Ok(mut config) = webp::WebPConfig::new() else { return Vec::new() };
    config.lossless = 0;
    config.alpha_compression = 1;
    config.quality = f32::from(quality);
    config.method = method;
    encoder.encode_advanced(&config).map(|m| m.to_vec()).unwrap_or_default()
}

/// Encode a `DynamicImage` as a WebP byte vector.
///
/// We explicitly feed raw pixel buffers to `webp::Encoder::from_rgb` /
/// `from_rgba` rather than using `from_image` — see the module-level doc
/// comment for the cross-crate version mismatch rationale.
///
/// `icc_profile` is ignored in v1 (documented TODO). When non-None, a
/// warning is logged so the caller knows color was preserved only
/// approximately.
pub(crate) fn encode_webp(
    img: &image::DynamicImage,
    quality: u8,
    icc_profile: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    super::count_encode();
    if icc_profile.is_some() {
        log::debug!("[image] ICC profile present but not preserved (v1 TODO)");
    }

    // Prefer RGBA if the image has alpha; otherwise RGB. Flatten to u8 buffers.
    let has_alpha = img.color().has_alpha();
    let (width, height) = (img.width(), img.height());

    let encoded = if has_alpha {
        let rgba = img.to_rgba8();
        encode_lossy(&webp::Encoder::from_rgba(rgba.as_raw(), width, height), quality, WEBP_METHOD)
    } else {
        let rgb = img.to_rgb8();
        encode_lossy(&webp::Encoder::from_rgb(rgb.as_raw(), width, height), quality, WEBP_METHOD)
    };

    if encoded.is_empty() {
        return Err("WebP encoder returned 0 bytes".to_string());
    }
    Ok(encoded)
}

/// Parse and dimension-check a WebP byte buffer.
///
/// Catches silent encoder failures that return the wrong number of pixels
/// (e.g., truncated input, or an oversize that libwebp clipped to its
/// maximum of 16,384).
pub(crate) fn validate_webp_output(bytes: &[u8], expected_dims: (u32, u32)) -> Result<(), String> {
    if bytes.len() < 16 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(format!(
            "WebP magic missing or file too short ({} bytes)",
            bytes.len()
        ));
    }
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP)
        .map_err(|e| format!("WebP decode failed: {}", e))?;
    let got = (img.width(), img.height());
    if got != expected_dims {
        return Err(format!(
            "WebP dimensions mismatch: expected {}x{}, got {}x{}",
            expected_dims.0, expected_dims.1, got.0, got.1
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Sized-raster encoding (deployed raster originals — plan 2026-07-06)
// ---------------------------------------------------------------------------

// `SIZED_JPEG_QUALITY`, `FALLBACK_MAX_EDGE`, `encode_sized_raster` and
// `sized_raster_oid_for_original` were extracted to the sibling
// `fallback_raster` module (MIGRATION-STATE image.rs debt row, same move as
// `rungs`). This file owns the WebP variant pass; that one owns the
// `<picture>` raster FALLBACK.

// ---------------------------------------------------------------------------
// Ladder rung encodes (Task 5)
// ---------------------------------------------------------------------------

// `decode_oriented`, `encode_rungs`, and `RungOutcome` were extracted to the
// sibling `rungs` module (MIGRATION-STATE image.rs debt row, Task 10.5);
// imported at the top of this file.

// ---------------------------------------------------------------------------
// Single-image conversion
// ---------------------------------------------------------------------------

/// Convert one image: cache lookup → decode → orient → resize → encode → store.
///
/// Mirrors `build::video::convert_single_video`:
///
/// 1. Cache hit with a non-empty OID matching current params → validate blob
///    size, link, return.
/// 2. Cache miss → decode, apply EXIF orientation, resize, encode, store in
///    CAS, link to staging + canonical, write record.
///
/// WebP is always written, regardless of whether the encoded output is larger
/// than the source. See the module-level doc for the picture-source 404
/// invariant that drove this choice.
///
/// The function is synchronous; the dispatch layer handles spawning.
///
/// Returns `ImageConversionOutcome` directly (never `Err`). Failures are
/// expressed as `outcome.error = Some(message)` so the outcome is
/// self-contained and singleflight waiters receive the full error.
#[allow(clippy::too_many_arguments)]
pub(crate) fn convert_single_image(
    source_file: &Path,
    source_oid: &str,
    relative_webp: &str,
    temp_dir: &Path,
    staging_dir: &Path,
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
    config: &ImageCompressionConfig,
    cancel_flag: Option<&AtomicBool>,
    // When `Some`, cache the placeholder metadata (dimensions + dominant color +
    // LQIP) under this stat key after decoding. The blocking scan skips the full
    // decode and reads dimensions only; we compute color/LQIP here for free from
    // the pixels we already decode for the WebP encode. See
    // `scan::image_meta_stat_key` / `scan::extract_media_metadata_cached`.
    meta_stat_key: Option<&str>,
    // The build's rung decision, threaded from registration (blocking.rs) via
    // `ImageRunContext`: the widths this picture offers, and the rung URLs a
    // user's own file holds, which `encode_rungs` never writes.
    rung_plan: &super::rungs::RungPlan,
) -> ImageConversionOutcome {
    use crate::build::cache::TransformEntry;

    let filename = Path::new(relative_webp)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| relative_webp.to_string());

    let original_size = fs::metadata(source_file).map(|m| m.len()).unwrap_or(0);
    let params = config.to_params();

    // Rung gate: png/jpg/jpeg AND webp (Phase B, Task 12) — the SAME extension
    // set the registration loop (blocking.rs) and the synthesizer gate on, so a
    // rung is encoded iff it was registered iff it was emitted.
    // Derived from the source extension, which is what `item.ext` carries too.
    // For a webp source the base pass below re-encodes webp→webp at the SAME
    // relative path (to_webp(webp)==webp), and the rung encodes reuse the same
    // decoded image — no special-casing needed.
    let rungs_gated = moss_core::asset_paths::is_ladder_source_ext(
        source_file.extension().and_then(|e| e.to_str()).unwrap_or(""),
    );

    // ---- Step 1: cache lookup ----
    // An old sentinel entry (oid="", params=Null) misses: its oid names no
    // blob. The new record overwrites it on `transforms.put`.
    let output_webp = staging_dir.join(relative_webp);
    if let Some(cached) = super::rungs::kept_base(transforms, source_oid, &params, source_file, config.max_edge) {
        let cached_oid = cached.oid;
        // Self-healing size guard (mirrors video.rs): compare cache record's
        // recorded size against actual blob size to catch iCloud-truncation
        // and similar short-write races.
        let recorded_size = cached.size;
        let blob_path = objects.get_path(&cached_oid);
        let actual_size = blob_path
            .as_ref()
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        if blob_path.is_some() && actual_size == recorded_size && recorded_size > 0 {
            // debug!, not info!: this fires once per cached image and is pure
            // per-file confirmation noise. One real "Send logs" bundle had 7,881
            // of these lines.
            log::trace!("Image cache hit for {} ({})", filename, cached_oid);

            // Track per-link success. The previous "warn-and-return-Ok"
            // pattern silently swallowed link failures — the outer loop
            // saw outcome.webp_oid.is_some() and emitted AssetReady, but
            // the file was never actually at the served path. This caused
            // the catastrophic <picture> 404 verified at user log
            // L2006/L2446/L2450 on 2026-05-19.
            //
            // Now: if the canonical link fails, propagate via outcome.error
            // so the outer loop transitions the registry to Failed (via
            // set_failed at image.rs:1195-1201 error arm) instead of
            // claiming Ready. Staging link failure is non-fatal here —
            // staging is the intermediate location; canonical is the
            // served path that the preview server reads from.
            //
            // Pattern: Bazel's FindMissingBlobs invariant
            // (bazel.build/remote/caching).
            if let Err(e) = objects.link_to(&cached_oid, &output_webp) {
                log::info!("Failed to link cached WebP to staging: {}", e);
            }
            settle_placeholder(transforms, meta_stat_key, source_oid, source_file, original_size, None);
            // Rungs ride the warm path too: registered rungs must land in
            // THIS build's staging even when the base is a cache hit — on
            // the first build after upgrading to a rung-aware moss, the
            // base cache is warm while every rung is cold, and skipping
            // here would seal a deploy with 404ing srcset candidates.
            // `encode_rungs` decodes lazily only on a rung
            // cache miss, so the all-warm rebuild stays decode-free.
            let rungs = if rungs_gated {
                encode_rungs(
                    source_file, source_oid, relative_webp, staging_dir,
                    objects, transforms, config, rung_plan, None,
                    actual_size,
                )
            } else {
                Vec::new()
            };
            return ImageConversionOutcome {
                webp_oid: Some(cached_oid),
                webp_size: actual_size,
                original_size,
                error: None,
                rungs,
            };
        } else {
            log::info!(
                "Cached WebP for {} failed size check (recorded={}, actual={}) — encoding again",
                filename, recorded_size, actual_size
            );
            // The record stays: the re-encode replaces this entry, and the others may be another computer's.
        }
    }

    // ---- Step 2: cancellation check ----
    if let Some(flag) = cancel_flag {
        if flag.load(Ordering::SeqCst) {
            return ImageConversionOutcome {
                webp_oid: None,
                webp_size: 0,
                original_size: 0,
                error: Some("Cancelled".to_string()),
                rungs: Vec::new(),
            };
        }
    }

    // ---- Step 3: decode ----
    // Sniff format by magic bytes (with_guessed_format) instead of image::open,
    // which picks the decoder by extension alone. Mislabeled files (e.g. an
    // Obsidian-pasted PNG saved with a `.gif` extension) decode fine but the
    // extension-based path rejects them with a "malformed Gif header" toast.
    // Decode + allocation cap + EXIF orientation live in `decode_oriented`
    // (shared with the rung encodes).
    let img = match decode_oriented(source_file) {
        Ok(i) => i,
        Err(e) => {
            return ImageConversionOutcome {
                webp_oid: None,
                webp_size: 0,
                original_size: 0,
                error: Some(e),
                rungs: Vec::new(),
            };
        }
    };

    // ---- Step 3b: placeholder metadata (deferred from the blocking scan) ----
    settle_placeholder(transforms, meta_stat_key, source_oid, source_file, original_size, Some(&img));

    // ---- Step 4: resize ----
    // The decoded ORIENTED original outlives the base resize when a ladder
    // exists: rung encodes (Step 10) scale from IT, not from the
    // max_edge-bounded base (no double resampling). `Option` lets the
    // no-ladder path move `img` into `resized` exactly as before — no clone.
    let (w, h) = (img.width(), img.height());
    let ladder_len = if rungs_gated {
        rung_plan.widths(relative_webp, w, h).len()
    } else {
        0
    };
    let mut original: Option<image::DynamicImage> = Some(img);
    let bound = moss_core::asset_paths::deployed_long_edge(w, h, config.max_edge);
    let resized = if bound < w.max(h) {
        let (fit_w, fit_h) = super::scale::fit_within(w, h, bound);
        super::scale::scale_exact(original.as_ref().unwrap(), fit_w, fit_h)
    } else if ladder_len > 0 {
        // Small-but-laddered source (e.g. 2000×1200 under the 2400 cap):
        // the base encodes the unresized pixels, and the original must stay
        // alive for the rung resizes. The clone is bounded — this arm's
        // images are ≤ max_edge on the long edge (≤ ~23 MB decoded RGBA), or
        // elongated with a short edge under max_edge / 2 and a long one
        // within WebP's limit (≤ 16383 × 1200, ~79 MB).
        original.as_ref().unwrap().clone()
    } else {
        original.take().unwrap()
    };
    let final_dims = (resized.width(), resized.height());

    // ---- Step 5: encode WebP ----
    // `encode_webp` already has an alpha-aware `from_rgba` branch — an image
    // with an alpha channel (a logo, an icon, a diagram PNG) keeps it; an
    // opaque source is unchanged. No flatten-to-white here: that used to run
    // unconditionally and silently turned every transparent PNG into an
    // opaque white box (see `flatten_alpha_to_white`'s doc comment for where
    // flattening is still correct — the JPEG-only deployed fallback, which
    // has no alpha channel to preserve in the first place).
    let webp_bytes = match encode_webp(&resized, config.quality, None) {
        Ok(b) => b,
        Err(e) => {
            return ImageConversionOutcome {
                webp_oid: None,
                webp_size: 0,
                original_size: 0,
                error: Some(e),
                rungs: Vec::new(),
            };
        }
    };
    if let Err(e) = validate_webp_output(&webp_bytes, final_dims) {
        return ImageConversionOutcome {
            webp_oid: None,
            webp_size: 0,
            original_size: 0,
            error: Some(e),
            rungs: Vec::new(),
        };
    }

    let encoded_len = webp_bytes.len() as u64;

    if encoded_len >= original_size {
        log::debug!(
            "WebP ({} bytes) >= original ({} bytes) for {} — writing anyway: \
             <picture> source 404s break the fallback chain per HTML spec.",
            encoded_len, original_size, filename
        );
    }

    // ---- Step 6: store in CAS ----
    let stem = Path::new(&filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let temp_path = temp_dir.join(format!("{}-{}.webp", stem, uuid::Uuid::new_v4()));
    if let Some(parent) = temp_path.parent() {
        let _ = crate::build::io_utils::create_output_dir_all(parent);
    }
    if let Err(e) = fs::write(&temp_path, &webp_bytes) {  // allow:raw_write the temp this fn just minted, before the encode result is placed
        return ImageConversionOutcome {
            webp_oid: None,
            webp_size: 0,
            original_size: 0,
            error: Some(format!("Failed to write temp WebP: {}", e)),
            rungs: Vec::new(),
        };
    }

    let oid = match objects.store_file(&temp_path) {
        Ok(o) => o,
        Err(e) => {
            // allow:unlink the encode temp this call wrote under cache/tmp
            let _ = fs::remove_file(&temp_path);
            return ImageConversionOutcome {
                webp_oid: None,
                webp_size: 0,
                original_size: 0,
                error: Some(format!("CAS store failed: {}", e)),
                rungs: Vec::new(),
            };
        }
    };

    // ---- Step 8: link to staging + canonical ----
    //
    // Both link failures are fatal: if either landing site does not receive
    // the file, downstream code (manifest registration, deploy validation)
    // observes register-without-write and the deploy aborts with `"Manifest
    // claims '<path>' exists but it's missing on disk"`.
    //
    // Why fatal for BOTH legs:
    //
    // * Staging is consulted by `emit_image_outputs_via_channel` to compute
    //   the manifest hash. If staging is missing the path it never reaches
    //   the manifest in the first place (good — pre-flight existence check
    //   skips emit), but the variant is also unavailable for any other
    //   consumer (preview HTTP server, ship phase).
    //
    // * The sealed generation (the eventual `.moss/build.nosync/current` symlink) is what the deploy
    //   reads via `canonicalize(site_dir / key)`. The blocking-phase
    //   `ship_phase` runs at `build/pipeline.rs:1020`, BEFORE the deferred
    //   image worker runs, so it cannot recover a missed canonical link.
    //   `copy_deferred_assets` does not re-mirror generated variants either.
    //   If the canonical link fails after the staging link succeeded, the
    //   variant lives in staging only, the manifest registers it (because
    //   staging exists), and deploy ENOENTs. Treating canonical-link failure
    //   as success would re-introduce the exact register-without-write class
    //   of bugs the staging-link guard closes.
    //
    // CAS is the source of bytes for both links, so a successful staging
    // link almost always implies a successful canonical link (same blob,
    // same disk). A canonical-link failure here is almost always a real
    // I/O error worth surfacing.
    // The temp is these bytes, so a blob another machine cached that has not
    // downloaded here is not waited for. Removed once the link is done.
    let linked = objects.link_to_inode(&oid, &output_webp, Some(&temp_path)).map(drop);
    // allow:unlink the encode temp this call wrote under cache/tmp
    let _ = fs::remove_file(&temp_path);
    if let Err(e) = linked {
        log::error!(
            "Failed to link WebP to staging ({}): {}",
            output_webp.display(),
            e
        );
        return ImageConversionOutcome {
            webp_oid: None,
            webp_size: 0,
            original_size,
            error: Some(format!("link_to staging failed: {}", e)),
            rungs: Vec::new(),
        };
    }
    // ---- Step 9: merge-preserve transform record ----
    let merged = transforms.merge(source_oid, original_size, crate::build::cache::RecordMode::Request, |record| {
        record.transforms.insert(
            "image/webp".to_string(),
            TransformEntry {
                validation: None,
                oid: oid.clone(),
                size: encoded_len,
                params: params.clone(),
            },
        );
    });
    if let Err(e) = merged {
        log::info!("Failed to write transform record: {}", e);
    }

    // ---- Step 10: ladder rung encodes (after base success only) ----
    // Reuses the decoded ORIENTED original held in `original` (Some whenever
    // `ladder_len > 0`). Per-rung failures are carried in each RungOutcome —
    // they must NOT roll back the base success above.
    let rungs = if ladder_len > 0 {
        encode_rungs(
            source_file,
            source_oid,
            relative_webp,
            staging_dir,
            objects,
            transforms,
            config,
            rung_plan,
            original.as_ref(),
            encoded_len,
        )
    } else {
        Vec::new()
    };

    ImageConversionOutcome {
        webp_oid: Some(oid),
        webp_size: encoded_len,
        original_size,
        error: None,
        rungs,
    }
}

/// Records the colour and blur the preview scan left to this phase, under the
/// scan's stat key, so a later scan bakes them into the page, and under the
/// picture's content hash when the record there is missing or out of date, so a
/// fresh copy of the folder finds them too. They are for the
/// published page only, never the preview's AssetRegistry: an author judging a
/// photo cannot tell a blurred stand-in from a bad encode, so the preview shows
/// the original.
///
/// `decoded` is the encode's pixels. A cache hit has none, and decodes only for
/// a picture the scan recorded without them: stat records stay on the machine
/// that made them, so every picture on a machine new to the folder is one,
/// though its encodes arrived with the folder. With no record at all no scan is
/// waiting (a build that is not a preview), and a hit stays decode-free.
fn settle_placeholder(transforms: &crate::build::cache::TransformCache, meta_stat_key: Option<&str>, source_oid: &str, source_file: &Path, original_size: u64, decoded: Option<&image::DynamicImage>) {
    use crate::build::scan::scan::{read_cached_meta, write_media_meta};
    let Some(key) = meta_stat_key else { return };
    let extension = source_file.extension().and_then(|e| e.to_str()).unwrap_or("");
    let prev = read_cached_meta(transforms, key, extension);
    if let Some(prev) = prev.as_ref().filter(|prev| prev.dominant_color.is_some()) {
        write_media_meta(transforms, None, Some(source_oid), extension, original_size, prev);
        return;
    }
    let decoded_here;
    let img = match decoded {
        Some(img) => img,
        None if prev.is_some() && !crate::build::icloud::is_evicted(source_file) => {
            let Ok(img) = decode_oriented(source_file) else { return };
            decoded_here = img;
            &decoded_here
        }
        None => return,
    };
    let (dominant_color, lqip_data_uri) = crate::build::scan::scan::compute_color_and_lqip_from_image(img);
    // The scan sniffed `is_animated`; this write replaces the whole entry.
    let meta = crate::build::cache::CachedMediaMeta { dimensions: Some((img.width(), img.height())), dominant_color, lqip_data_uri, is_animated: prev.map_or(false, |prev| prev.is_animated) };
    write_media_meta(transforms, Some(key), Some(source_oid), extension, original_size, &meta);
}

/// A picture a preview scan recorded under its stat key without the colour and
/// blur only a decode finds. No record means no scan is waiting (a build that
/// bakes them found none), and an evicted source cannot be decoded.
fn placeholder_unsettled(transforms: &crate::build::cache::TransformCache, rel_source: &str, stat: &crate::build::stat::FileStat, source_file: &Path) -> bool {
    let key = crate::build::scan::scan::image_meta_stat_key(rel_source, stat.size, stat.mtime);
    let extension = source_file.extension().and_then(|e| e.to_str()).unwrap_or("");
    crate::build::scan::scan::read_cached_meta(transforms, &key, extension).is_some_and(|meta| meta.dominant_color.is_none())
        && !crate::build::icloud::is_evicted(source_file)
}

// ---------------------------------------------------------------------------
// Fingerprint (identifies one dispatch's worker, for in-flight join + advisory
// carry-forward — the skip-on-no-change decision itself is now originated from
// the on-disk hash index / transform cache, not from this)
// ---------------------------------------------------------------------------

/// One dispatch's view of a source, for two things only: joining (and waiting for)
/// a worker that already has these exact bytes queued (`pending_image_mark`), and closing
/// out that worker's marker when it finishes (`end_image_item`). Its whole stat
/// record (a same-size rewrite in the same second, or a replace-via-rename,
/// must not look like the file it replaced) plus the compression params, so a
/// config change is never joined against a worker queued under the old one.
///
/// Per item, not per set: one added, changed or removed image must not invalidate
/// every other, untouched image's in-flight marker. Joined by value and ended by
/// the identity of the mark's allocation, in-process only: the cell below is keyed
/// by path.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ImageFingerprint {
    stat: crate::build::stat::FileStat,
    params: serde_json::Value,
}

/// `None` when the source can't be stat'd (missing / unreadable) or reports no
/// mtime at all (nothing to tell one write from the next) — the caller must treat
/// that as "cannot prove unchanged" and dispatch it.
pub(crate) fn compute_image_item_fingerprint(
    source_path: &str,
    item: &Path,
    config: &ImageCompressionConfig,
) -> Option<ImageFingerprint> {
    let stat = crate::build::stat::FileStat::of(&fs::metadata(Path::new(source_path).join(item)).ok()?);
    stat.mtime_nanos?;
    Some(ImageFingerprint { stat, params: config.to_params() })
}

/// What a dispatch remembers about each image's WORKER in one folder
/// (independent of `VideoConversionState`, which owns the video's), keyed by
/// the image's relative source path. Per item, not per set.
///
/// This no longer says anything about whether an image is unchanged — that
/// skip decision is now originated from the on-disk hash index and transform
/// cache (`dispatch_image_conversions`), which survives a process restart;
/// this ledger only tracks a worker in flight and the last thing it had to
/// say, neither of which the disk can answer.
///
/// Not shared with the video store, on purpose. Video runs supersede one another under an
/// epoch, so its ledger is cleared and owned per run; image workers are independent (a
/// dispatch never cancels an earlier one).
#[derive(Default)]
struct ImageLedger {
    /// The source each image was queued under, until the worker that has it is done.
    pending: HashMap<String, Arc<ImageFingerprint>>,
    /// The advisories the most recent delivered dispatch of each image produced.
    /// `dispatch_image_conversions` re-emits these for an image it carries
    /// forward without ever re-entering `run_image_conversion`, so that
    /// image's terminal tick still speaks for it instead of going silent the
    /// moment it stops changing. Empty for an item with nothing to say;
    /// absent for one never delivered in this process.
    advisories: HashMap<String, Vec<Advisory>>,
    /// The render of each build blocked in [`wait_for_joined_images`] (`None`
    /// where the build has no render number).
    join_waiters: Vec<Option<u64>>,
    /// Marks ever made. Every mark leaves `pending` once, so the ones gone
    /// are this less what `pending` still holds.
    queued: u64,
    /// A build left pages on a placeholder that moved to the build this work
    /// ends in ([`promise_settled_build`]).
    settle_promised: bool,
}

/// Images handed to a worker since the process started, and how many of
/// those are done: delivered, failed, replaced by a newer dispatch, or
/// dropped with their page. Both only grow; `queued - finished` is in flight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImageWork {
    pub queued: u64,
    pub finished: u64,
}

impl ImageLedger {
    fn work(&self) -> ImageWork {
        ImageWork { queued: self.queued, finished: self.queued.saturating_sub(self.pending.len() as u64) }
    }
}

/// [`ImageWork`] over every folder, for a reader that samples it over time.
pub fn image_work() -> ImageWork {
    let ledgers = IMAGE_LEDGERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    ledgers.values().map(ImageLedger::work).fold(ImageWork::default(), |a, w| ImageWork {
        queued: a.queued + w.queued,
        finished: a.finished + w.finished,
    })
}

#[cfg(test)]
pub(crate) fn image_work_in(folder: &str) -> ImageWork {
    with_image_ledger(folder, |ledger| ledger.work())
}

/// Promise one `ImagesSettled` build for `folder`, for a build that left the
/// pages showing a moved placeholder to it; [`take_settle_promise`] keeps it.
pub(crate) fn promise_settled_build(folder: &str) {
    with_image_ledger(folder, |ledger| ledger.settle_promised = true);
}

/// Whether a settled build is promised and no image is in flight. Takes the
/// promise when it answers yes. A promise made with pictures in flight is taken
/// at the next shipping seal after they drain (the next save, beside a watcher,
/// whose encodes are not joined to a seal); until then those pages are as stale
/// as any page between a detached encode and the next seal. A build that never
/// ships leaves only the restored digests, which the next build renders from.
pub(crate) fn take_settle_promise(folder: &str) -> bool {
    let mut ledgers = IMAGE_LEDGERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    ledgers.get_mut(folder).is_some_and(|ledger| ledger.pending.is_empty() && std::mem::take(&mut ledger.settle_promised))
}

/// `folder`'s ledger. One per folder, process-wide: two folders can hold an
/// image at the same relative path, and a dispatch prunes the ledger to its
/// own folder's images.
/// A folder reached under two spellings gets two ledgers: at worst an image
/// is encoded twice, never joined to another folder's worker.
//
// A poisoned lock is taken anyway: `PendingImageMarks` locks it while a
// worker's panic unwinds, where a second panic would abort the process.
fn with_image_ledger<R>(folder: &str, f: impl FnOnce(&mut ImageLedger) -> R) -> R {
    let mut ledgers = IMAGE_LEDGERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let result = f(ledgers.entry(folder.to_string()).or_default());
    // Any call may have ended a mark a joined build waits on: a worker finishing
    // it, a newer dispatch replacing it, a dispatch dropping a removed image.
    IMAGE_LEDGER_CHANGED.notify_all();
    result
}

static IMAGE_LEDGERS: LazyLock<Mutex<HashMap<String, ImageLedger>>> = LazyLock::new(Default::default);
static IMAGE_LEDGER_CHANGED: Condvar = Condvar::new();

/// The mark of a worker a dispatch spawned that has yet to finish `path`, from a
/// source with this fingerprint. A later dispatch that finds the same source joins
/// that worker instead of spawning another to encode the same bytes, and waits for
/// the mark to end ([`wait_for_joined_images`]).
pub(crate) fn pending_image_mark(folder: &str, path: &str, fingerprint: &ImageFingerprint) -> Option<Arc<ImageFingerprint>> {
    with_image_ledger(folder, |ledger| ledger.pending.get(path).filter(|marked| ***marked == *fingerprint).cloned())
}

/// Block until no mark in `joined` is still the ledger's mark for its path, and
/// say whether the joined work was waited out. A joining build's seal must see
/// the outputs of the work it joined, as a dispatching build's seal does by
/// holding its worker's channel; sealing without them promotes pages that name
/// pictures the generation lacks. Ends however the mark ends: the item
/// finished, failed or was cancelled, a newer dispatch replaced the mark, or the
/// image left the folder.
///
/// Returns `false` without waiting it out where `may_leave`, once a build of a
/// later render waits too: that build joined every mark of these that still
/// stands and seals with all of them, so this one need not hold a thread, a
/// cache lease and a manifest until then.
pub(crate) fn wait_for_joined_images(folder: &str, joined: &[(String, Arc<ImageFingerprint>)], render: Option<u64>, may_leave: bool) -> bool {
    let mut guard = IMAGE_LEDGERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.entry(folder.to_string()).or_default().join_waiters.push(render);
    IMAGE_LEDGER_CHANGED.notify_all();
    let waited_out = loop {
        let ledger = guard.entry(folder.to_string()).or_default();
        if !joined.iter().any(|(path, mark)| ledger.pending.get(path).is_some_and(|marked| Arc::ptr_eq(marked, mark))) {
            break true;
        }
        let overtaken = may_leave && render.is_some_and(|mine| ledger.join_waiters.iter().flatten().any(|other| *other > mine));
        if overtaken {
            break false;
        }
        // Not `wait_while`: on a poisoned lock it returns with the mark still there.
        guard = IMAGE_LEDGER_CHANGED.wait(guard).unwrap_or_else(std::sync::PoisonError::into_inner);
    };
    let waiters = &mut guard.entry(folder.to_string()).or_default().join_waiters;
    if let Some(at) = waiters.iter().position(|w| *w == render) {
        waiters.remove(at);
    }
    waited_out
}

/// A dispatch is about to hand these (path, fingerprint) to a worker. Before the
/// worker is spawned, or it could finish first and leave the marker behind for good.
/// The worker's run owns what this returns.
#[must_use]
pub(crate) fn mark_image_items_pending(folder: &str, items: impl IntoIterator<Item = (String, Arc<ImageFingerprint>)>) -> PendingImageMarks {
    let marked: Vec<_> = items.into_iter().collect();
    with_image_ledger(folder, |ledger| {
        ledger.queued += marked.len() as u64;
        ledger.pending.extend(marked.iter().cloned());
    });
    PendingImageMarks { folder: folder.to_string(), marked }
}

/// The marks one worker run was handed. Dropped when the run ends, however it
/// ends: a mark the run never reached (it panicked first) would otherwise have
/// every later build join a worker that is gone.
pub(crate) struct PendingImageMarks {
    folder: String,
    marked: Vec<(String, Arc<ImageFingerprint>)>,
}

impl Drop for PendingImageMarks {
    fn drop(&mut self) {
        for (path, queued_as) in &self.marked {
            end_image_item(&self.folder, path, queued_as, false, &[]);
        }
    }
}

/// The worker queued for `path` under `queued_as` is done with it, and, if it
/// `delivered`, has advisories to record. Only its own dispatch's mark ends, told
/// apart by identity, not value: a newer dispatch has marked the image for its own
/// worker (over a rewritten source, or the same one after this run was cancelled),
/// and one that dropped the path (`retain_image_item_fingerprints`) has said the
/// image left.
///
/// `advisories` is what THIS delivery has to say about `path` — possibly
/// empty, which correctly overwrites whatever a stale prior delivery left
/// behind (e.g. a rung failure since fixed). Recorded only when `delivered`:
/// an item that never delivers is always redispatched, so it never needs a
/// carried-forward advisory.
pub(crate) fn end_image_item(folder: &str, path: &str, queued_as: &Arc<ImageFingerprint>, delivered: bool, advisories: &[Advisory]) {
    with_image_ledger(folder, |ledger| {
        if !ledger.pending.get(path).is_some_and(|marked| Arc::ptr_eq(marked, queued_as)) {
            return;
        }
        ledger.pending.remove(path);
        if delivered {
            ledger.advisories.insert(path.to_string(), advisories.to_vec());
        }
    })
}

/// `do_work` of `convert` for `flight`, or `None` once `withdrawn`. A converter
/// whose own item is withdrawn while it waits for a core returns `None` from
/// `convert`; a waiter on it that is still wanted runs the work itself.
fn convert_unless_withdrawn(
    images: &crate::build::cache::Singleflight<Option<ImageConversionOutcome>>,
    flight: &str,
    withdrawn: &dyn Fn() -> bool,
    convert: impl Fn() -> Option<ImageConversionOutcome>,
) -> Option<(Option<ImageConversionOutcome>, bool)> {
    loop {
        match images.do_work(flight, &convert) {
            (Some(None), _) if withdrawn() => return None,
            (Some(None), _) => continue,
            (result, shared) => return Some((result.flatten(), shared)),
        }
    }
}

/// Whether `mark` is still the ledger's mark for `path`. Read-only, so it wakes
/// no joined build: a worker parked on the core budget asks it on every recheck.
fn image_mark_stands(folder: &str, path: &str, mark: &Arc<ImageFingerprint>) -> bool {
    let ledgers = IMAGE_LEDGERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    ledgers.get(folder).and_then(|ledger| ledger.pending.get(path)).is_some_and(|marked| Arc::ptr_eq(marked, mark))
}

/// Whether `folder`'s ledger still marks or advises on any image. Read-only, so
/// a folder that never had a picture gets no ledger.
fn image_ledger_records_any(folder: &str) -> bool {
    IMAGE_LEDGERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(folder)
        .is_some_and(|ledger| !ledger.pending.is_empty() || !ledger.advisories.is_empty())
}

/// The advisories recorded for `path` alongside its last delivered
/// fingerprint — what a skip-carried image still has to say, re-emitted by
/// `dispatch_image_conversions` in that image's stead when it carries the
/// image forward without re-running it.
pub(crate) fn image_item_advisories(folder: &str, path: &str) -> Vec<Advisory> {
    with_image_ledger(folder, |ledger| ledger.advisories.get(path).cloned().unwrap_or_default())
}

/// Drop stored state for paths not in `keep` — called once per dispatch with
/// the current image set, so a removed image's entry doesn't linger forever,
/// and a removed-then-re-added image starts fresh rather than joining a stale
/// in-flight marker for bytes that may since have changed. Mirrors
/// `VideoConversionState::retain_item_fingerprints`. A path whose worker is
/// still to finish loses its pending marker too, so that worker ends without
/// vouching for an image that has left.
///
/// Returns whether any dropped path still had a non-empty advisory recorded
/// — a deleted image whose problem the author never saw cleared must not
/// silently leave its advisory stranded in the app: the caller uses this to
/// fire a terminal tick even when nothing was dispatched, so the sweep on the
/// desktop app side can drop it.
pub(crate) fn retain_image_item_fingerprints(folder: &str, keep: &std::collections::HashSet<String>) -> bool {
    with_image_ledger(folder, |ledger| {
        ledger.pending.retain(|path, _| keep.contains(path));
        let mut dropped_advisory = false;
        ledger.advisories.retain(|path, advisories| {
            if keep.contains(path) {
                true
            } else {
                dropped_advisory |= !advisories.is_empty();
                false
            }
        });
        dropped_advisory
    })
}

// ---------------------------------------------------------------------------
// Batch runner
// ---------------------------------------------------------------------------

/// Lightweight context passed into the image conversion runner.
///
/// `BackgroundContext` is re-used for both video and image dispatch, so we
/// can't consume it. Instead we clone the few fields we actually need into
/// this small owned struct that is `Send + 'static`.
#[derive(Debug, Clone)]
pub(crate) struct ImageRunContext {
    pub items: Vec<ImageConversionItem>,
    pub source_path: String,
    pub staging_dir: PathBuf,
    pub moss_dir: PathBuf,
    pub config: ImageCompressionConfig,
    /// File-tree → page-tree path mappings. Cloned from `ctx.dir_overrides`
    /// so the runner remaps `item.source_path` (file-tree) onto page-tree paths
    /// before computing `.webp` output paths. Mirrors `video.rs:374`.
    pub dir_overrides: HashMap<String, String>,
    /// Coordinator channel for manifest registration. When `Some`, each produced
    /// `.webp` path is sent via `EmitMessage` with `HashBucket::ImageVariants`
    /// instead of writing to `hashes.json` via `update_image_hashes`.
    /// `None` in legacy / test paths that haven't been wired to `BackgroundHandle`.
    pub tx: Option<mpsc::Sender<EmitMessage>>,
    /// Cloned from `BackgroundContext::rung_plan`; never recomputed here.
    pub rung_plan: super::rungs::RungPlan,
    /// Advisories `dispatch_image_conversions` carried forward for images it
    /// skipped this round (disk-origin hit, output present) — read from
    /// the advisory cache (`image_item_advisories`), not recomputed here.
    /// `run_image_conversion` folds these into the same terminal tick as the
    /// advisories the items it actually dispatches produce, so the tick
    /// speaks for the whole item set even though only some of it ran.
    pub carried_advisories: Vec<Advisory>,
    /// The ship-time prune's verdict as `dispatch_image_conversions` read it
    /// (`suppressed_variants_for`). The dispatch already left every
    /// suppressed item out of `items`, so the worker needs the set only to
    /// keep an expected absence out of its violation report.
    pub suppressed: std::collections::HashSet<String>,
    /// The build's shared source hashes; see `BackgroundContext::source_oids`.
    pub(crate) source_oids: std::sync::Arc<crate::build::cache::source_oids::SourceOids>,
}

impl ImageRunContext {
    fn from_background(ctx: &BackgroundContext, config: ImageCompressionConfig) -> Self {
        Self {
            items: ctx.image_items.clone(),
            source_path: ctx.source_path.clone(),
            staging_dir: ctx.staging_dir.clone(),
            moss_dir: ctx.moss_dir.clone(),
            config,
            dir_overrides: ctx.dir_overrides.clone(),
            tx: None,
            rung_plan: ctx.rung_plan.clone(),
            carried_advisories: Vec::new(),
            suppressed: std::collections::HashSet::new(),
            source_oids: ctx.source_oids.clone(),
        }
    }

    /// Attach a coordinator channel sender for manifest registration.
    ///
    /// When set, `run_image_conversion` sends `EmitMessage`s via this channel
    /// instead of calling `update_image_hashes` (which writes to disk). The
    /// coordinator drains the channel and seals the manifest after all workers
    /// complete.
    pub(crate) fn with_tx(mut self, tx: mpsc::Sender<EmitMessage>) -> Self {
        self.tx = Some(tx);
        self
    }

    /// Attach advisories carried forward for images this dispatch skipped —
    /// see the field doc on `carried_advisories`.
    pub(crate) fn with_carried_advisories(mut self, advisories: Vec<Advisory>) -> Self {
        self.carried_advisories = advisories;
        self
    }
}

/// An item's source megapixels, rounded up; unknown dimensions count as the
/// largest possible.
fn item_megapixels(item: &ImageConversionItem) -> u64 {
    megapixels(item.dimensions)
}

/// Megapixels one build's full decodes may hold at once: ~64 MP ≈ ~256 MB of
/// decoded RGBA + ~2-3× that in resize/encode scratch, under a GB even with a
/// couple of huge images; an unbounded per-core decode runs out of memory on
/// large photos. `MOSS_ENCODE_MP_BUDGET` overrides it for lower-RAM hardware
/// without a recompile.
pub(crate) fn decode_budget_mp() -> u64 {
    std::env::var("MOSS_ENCODE_MP_BUDGET").ok().and_then(|s| s.parse::<u64>().ok()).filter(|&n| n > 0).unwrap_or(64)
}

/// Source megapixels to reserve; unknown dimensions reserve the whole budget.
pub(crate) fn megapixels(dimensions: Option<(u32, u32)>) -> u64 {
    dimensions.map_or(u64::MAX, |(w, h)| (w as u64 * h as u64).div_ceil(1_000_000))
}

/// A megapixels-in-flight budget: a counting semaphore whose unit is source
/// megapixels, used to bound the peak memory of the parallel encode.
///
/// Each image is fully decoded to RGBA (`w*h*4` bytes) plus resize + WebP-encode
/// scratch — and, since Task 5, the ladder rung passes: a laddered mid-size
/// item transiently holds the decoded original + the base copy/resize + one
/// rung resize buffer, so the source-megapixel reservation is a ~2-3×
/// under-proxy for such items. That head-room is what the scratch multiplier
/// already absorbs (rung buffers are ≤ 1600px wide, small next to their
/// sources); no accounting change. Bounding by *worker count* is wrong — a
/// handful of huge images
/// (a large demo vault: max 34 MP ≈ 135 MB decoded, several × that with scratch)
/// decoding at once OOM-SIGKILLs the process. Bounding by *megapixels in flight*
/// instead means many small images pack in (full parallelism) while huge images
/// self-throttle (a 34 MP image against a 64 MP budget runs ~alone). A permit is
/// released on drop, so it's returned on a normal return, an early bail, or a
/// panic mid-encode that unwinds.
pub(crate) struct MegapixelBudget {
    available: std::sync::Mutex<u64>,
    cv: std::sync::Condvar,
    total: u64,
}

pub(crate) struct MpPermit<'a> {
    budget: &'a MegapixelBudget,
    held: u64,
}

impl MegapixelBudget {
    pub(crate) fn new(total_mp: u64) -> Self {
        Self {
            available: std::sync::Mutex::new(total_mp),
            cv: std::sync::Condvar::new(),
            total: total_mp.max(1),
        }
    }

    /// Block until `want` megapixels are free (clamped to `[1, total]` so an
    /// image larger than the whole budget still runs — alone), then reserve them.
    pub(crate) fn acquire(&self, want: u64) -> MpPermit<'_> {
        let want = want.clamp(1, self.total);
        let mut available = self.available.lock().unwrap();
        while *available < want {
            available = self.cv.wait(available).unwrap();
        }
        *available -= want;
        MpPermit { budget: self, held: want }
    }
}

impl Drop for MpPermit<'_> {
    fn drop(&mut self) {
        // Best-effort: if the lock is poisoned we can't reclaim, but the encode
        // is already failing — don't compound it by panicking in a destructor.
        if let Ok(mut available) = self.budget.available.lock() {
            *available += self.held;
            self.budget.cv.notify_all();
        }
    }
}

/// The `.webp` keys this build must not put into staging, read from the last
/// build's ship-time prune rather than derived here.
///
/// Read once per build, by `dispatch_image_conversions`, which keeps every
/// suppressed image away from the encoder and hands the set on to it in
/// `ImageRunContext::suppressed` — one authority, never re-derived from the
/// disk scan. Rationale: `orphan_prune::suppressed_variants`.
fn suppressed_variants_for(
    paths: &MossPaths,
    staging_dir: &Path,
) -> std::collections::HashSet<String> {
    let previous: crate::types::content::SiteHashes = std::fs::read_to_string(paths.hashes())
        .ok()
        .and_then(|c| serde_json::from_str(&c).ok())
        .unwrap_or_default();
    crate::build::media::orphan_prune::suppressed_variants(
        staging_dir,
        &previous.pruned_image_outputs,
        Some(&paths.memo_dir()),
    )
}

/// The rung variants registration promised for `item`, as (width, url): derived from the
/// SAME inputs `blocking.rs` used (the scan's dimensions and the ladder gate, png/jpg/jpeg
/// AND webp per Phase B), less the URLs a user's own file holds. The one place they are
/// derived, for the worker that must settle every one of them, the dispatch that carries
/// them forward and the heal that re-materializes them. `source` is any spelling of the
/// image's page-tree path; the rung URL is built from its `.webp` form. The `false`
/// literal and the dims-agreement rationale live on `asset_paths::ladder_rungs`.
fn promised_rungs(
    item: &ImageConversionItem,
    source: &str,
    rung_plan: &super::rungs::RungPlan,
) -> Vec<(u32, String)> {
    if !moss_core::asset_paths::is_ladder_source_ext(&item.ext) {
        return Vec::new();
    }
    let Some((w, h)) = item.dimensions else { return Vec::new() };
    rung_plan.widths(&moss_core::asset_paths::to_webp(source), w, h).into_iter()
        .map(|rung| (rung, moss_core::asset_paths::to_webp_rung(source, rung)))
        .filter(|(_, rel)| !rung_plan.collisions.contains_key(rel))
        .collect()
}

// ---------------------------------------------------------------------------
// What happened to one image
// ---------------------------------------------------------------------------

/// What the conversion worker decided about one image.
///
/// Every exit of the per-item body returns one of these instead of running its
/// own teardown, so the census push, the `AssetReady` emit, the registry
/// transition, the converted-count bump and the progress tick happen in ONE
/// place and a new exit cannot skip a step: a failure that tells nobody (no
/// advisory, no `set_failed`) leaves the base `.webp` and every rung
/// blocking.rs promised Pending forever behind a placeholder.
///
/// The distinction the type exists to keep is Failed vs Pending. A source the
/// provider has not finished downloading is *deferred* and stays Pending (the
/// LQIP placeholder); a source that cannot be read or decoded is *failed* and
/// paints a warning. Collapsing them either hides a broken image or warns over
/// bytes that are still on their way.
enum ItemStep {
    /// `delivered` names every `.webp` URL now in staging paired with the CAS
    /// oid backing those exact bytes (`ensure_staged`'s own argument, so it is
    /// always `Some` on this path — ship-by-OID's fingerprint fallback covers
    /// every OTHER registration route, e.g. the carry-forward skip path in
    /// `dispatch_image_conversions`, which never populates `delivered` at
    /// all), `failed` every promised URL that will never be produced,
    /// `advisories` what to tell the user. `encoded` gates the media child Job
    /// on real work.
    Handled {
        delivered: Vec<(String, Option<String>)>,
        failed: Vec<(String, Failure)>,
        advisories: Vec<Advisory>,
        encoded: bool,
    },
    /// The user cancelled. Alone among the arms it emits no progress tick: the
    /// post-loop reduce bails before the completion event, so a tick here would
    /// advance a bar that never closes.
    Cancelled,
    /// Handed out again once every local picture is done: its cached work is
    /// on its way from the cloud.
    Deferred,
}

impl ItemStep {
    /// Nothing shipped and nothing is coming: retract the base promise and every
    /// rung promise registration made before the worker ran, and say why. The one
    /// owner of a policy the decode-failure arm spelled out in full and the
    /// hash-failure arm not at all.
    fn base_failed(source_path: &str, webp: &str, rungs: Vec<(u32, String)>, err: String) -> Self {
        let mut failed = vec![(webp.to_string(), Failure::encode(err.clone()))];
        failed.extend(rungs.into_iter().map(|(_, rung)| (rung, Failure::encode(err.clone()))));
        // Only Safari draws a HEIC, so its page has nothing to show until the
        // person re-exports it.
        let heif = Path::new(source_path).extension().and_then(|e| e.to_str()).is_some_and(moss_core::asset_paths::is_heif_source_ext);
        let (severity, key) = if heif { (Severity::NeedsAction, "heif_unreadable") } else { (Severity::ShippedDegraded, "shipped_without_optimizing") };
        Self::Handled {
            delivered: Vec::new(),
            failed,
            advisories: vec![Advisory::for_source(
                Scope::File,
                severity,
                source_path,
                crate::infra::app_advisory::fmt(key, &[("err", &err)]),
                Action::None,
            )],
            encoded: false,
        }
    }

    /// Handled without producing bytes and without retracting a promise — an
    /// empty `advisories` means there is nothing for the user to hear either.
    fn nothing_shipped(advisories: Vec<Advisory>) -> Self {
        Self::Handled { delivered: Vec::new(), failed: Vec::new(), advisories, encoded: false }
    }
}

use crate::build::cache;

/// Put a CAS blob at this item's staging path and say whether the bytes are
/// there. Idempotent: a singleflight-shared outcome linked only the FIRST
/// caller's paths, so a duplicate-content image at a different path has to link
/// its own or its `<source srcset>` 404s. Returning the verdict stops a URL from
/// being announced Ready for bytes that never landed — the base variant used to
/// warn and deliver anyway.
fn ensure_staged(objects: &cache::ObjectStore, oid: &str, out: &Path, url: &str) -> bool {
    if out.exists() {
        return true;
    }
    match objects.link_to(oid, out) {
        Ok(()) => true,
        Err(e) => {
            log::info!("Failed to link webp to staging {}: {}", url, e);
            false
        }
    }
}

/// Record one item's deliveries: the census the manifest reads, the live
/// `AssetReady` the preview swaps on, and the registry promise the URL was made
/// under. One function because the census is load-bearing — bytes staged
/// without being pushed here fall outside `image_outputs`, and the next build's
/// `remove_stale_files` deletes what no bucket claims. Base and rung used to
/// spell the triplet out separately.
fn record_deliveries(
    services: &BuildServices,
    produced: &std::sync::Mutex<Vec<(String, Option<String>)>>,
    delivered: Vec<(String, Option<String>)>,
) {
    if delivered.is_empty() {
        return;
    }
    produced.lock().unwrap().extend(delivered.iter().cloned());
    for (url, _oid) in delivered {
        services.reporter.report(&PipelineEvent::AssetReady {
            path: url.clone(),
            asset_type: "image".to_string(),
        });
        if let Some(ref registry) = services.assets {
            registry.set_ready(url);
        }
    }
}

/// Run image conversion over all items IN PARALLEL, memory-bounded.
///
/// ## Concurrency choice
///
/// Each image is independent (decode + resize + WebP encode). The fan-out uses
/// RAW OS THREADS, not rayon: a worker blocks on the core budget and on a
/// [`MegapixelBudget`], and a blocked rayon worker starves every other task on
/// its pool. The core budget (`DerivedWorkGate::cores`) bounds CPU; the
/// megapixel budget bounds memory — decoded pixels in flight, so N huge images
/// decoding at once (not N threads) is what OOMs. Each worker
/// decides an [`ItemStep`] and applies it as it finishes, so images stream into
/// the preview as they land; the accumulators are `Mutex`/atomic and reduced
/// after the scope, and the shared `AssetRegistry`, coordinator `Sender`
/// and singleflight are internally synchronized.
/// Returns whether the run was cancelled.
pub(crate) fn run_image_conversion(services: &BuildServices, ctx: &ImageRunContext) -> bool {
    use crate::build::cache::{ObjectStore, TransformCache};
    use moss_core::asset_paths;

    let is_headless = services.reporter.is_terminal();

    let total = ctx.items.len() as u32;
    if total == 0 {
        return false;
    }

    // The per-image work below runs in PARALLEL on raw OS threads (see the
    // std::thread::scope fan-out), so these accumulators are thread-safe. Each
    // worker applies its own `ItemStep` as it finishes, so images stream into
    // the preview as they land. A Mutex is fine: the push is trivial next to the
    // encode it guards.
    use std::sync::atomic::{AtomicU32, AtomicUsize};
    use std::sync::Mutex;
    let advisories: Mutex<Vec<Advisory>> = Mutex::new(Vec::new());
    // Count of images this run ACTUALLY converted (produced a webp at the served
    // path). `collect_images_for_conversion` already change-filters via `should_skip`,
    // so `ctx.items` only holds images that need conversion; this counts the ones
    // that landed. With zero advisories, a zero count gates out the media Jobs
    // (FIX 1b, invariant #6) — though in practice an images-only build that reaches
    // here had a non-empty item set, so it normally does real work.
    let converted_count = AtomicU32::new(0);
    // Track .webp paths actually produced during this run (for coordinator
    // registration), paired with the CAS oid backing each one's exact bytes.
    // Only paths that were successfully produced are sent; failed items are omitted.
    let produced_webp_paths: Mutex<Vec<(String, Option<String>)>> = Mutex::new(Vec::new());
    // Monotonic count of finished items (they complete out of order in parallel)
    // for the progress bar, and a flag observed if any item hits cancellation.
    let completed = AtomicU32::new(0);
    let any_cancelled = std::sync::atomic::AtomicBool::new(false);
    // Cancellation flag: bridged from `FolderSession::cancel` to a local
    // AtomicBool so the existing per-image cancel-check (`AtomicBool::load`)
    // is preserved. In headless mode (no session) the flag stays false.
    //
    // `bridge_to_atomic` seeds the AtomicBool synchronously from
    // `token.is_cancelled()` before spawning the async bridge task, so a
    // session that's already cancelled at dispatch time is observed by
    // the synchronous runner on its first cancel check (no need to wait
    // for the bridge task to be polled — historically the source of a
    // batched-test flake).
    let local_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Some(s) = services.session.as_ref() {
        s.bridge_to_atomic(local_cancel.clone());
    }
    let cancel_flag: Option<&std::sync::atomic::AtomicBool> = Some(&*local_cancel);

    if is_headless {
        crate::cli_eprintln!("Compressing {} image(s)...", total);
        log::info!("Starting headless image conversion for {} image(s)", total);
    }

    services.reporter.report(&PipelineEvent::BackgroundProgress {
        task: "images".to_string(),
        current: 0,
        total,
        message: format_progress_message("images", 0, total),
        completed: false,
        advisories: vec![],
    });

    let moss_paths = MossPaths::from_moss_dir(ctx.moss_dir.clone());
    let suppressed = &ctx.suppressed;
    let objects = ObjectStore::for_site(&moss_paths);
    let transforms = TransformCache::for_site(&moss_paths);

    // Deferred hashing (mirrors the video worker): the blocking collect leaves
    // each item's source_oid empty (stat-match only) so first paint isn't gated
    // on hashing. We resolve the hashes here and persist the index below so the
    // next build's collect stat-matches instead of re-hashing every image.
    let hash_index_path = moss_paths.cache_hash_index();
    // Mutex: workers resolve deferred hashes concurrently. Contention is low —
    // most items stat-match (microseconds under lock); only cold misses hash.
    let bg_hash_index = Mutex::new(crate::build::cache::HashIndex::load(&hash_index_path));

    // This batch's own scratch, removed when the batch returns.
    let scratch = crate::build::io_utils::ScratchDir::new(&moss_paths.cache_tmp(), "image");
    let temp_dir = scratch.path().to_path_buf();

    // dir_overrides for page-tree mapping. Mirrors `run_video_conversion`
    // (video.rs:374): scan/render populate `item.source_path` with the
    // file-tree path; the runner remaps onto page-tree paths so the `.webp`
    // lands next to the original image reference in the built site.
    let dir_overrides = &ctx.dir_overrides;
    let project_root = Path::new(&ctx.source_path);

    {
        let n_items = ctx.items.len();
        // A worker per core, parked on the core budget: the budget, not the
        // thread count, decides how many encode, so a publish that starts
        // mid-batch widens it at the next item.
        let n_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(n_items.max(1));
        let mp_budget = MegapixelBudget::new(decode_budget_mp());
        // Encodes keep running while the window is hidden, at their own class:
        // a publish waits for the ones under way.
        let gate = services.derived_work_gate();
        let work = crate::build::cache::LocalFirst::new(n_items);
        let encodes = AtomicUsize::new(0);
        let cancelled = || cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst));
        std::thread::scope(|scope| {
            for _ in 0..n_threads {
                scope.spawn(|| loop {
                    let Some(ticket) = work.take() else { break };
                    let index = ticket.index;
                    let item = &ctx.items[index];
                    // The whole of one image's decision. Every exit is a value,
                    // never a `return` with teardown attached — see `ItemStep`.
                    // Nothing in here pushes to the census, ticks progress or
                    // touches the registry.
                    let step: ItemStep = (|| {
        // Cancellation: skip remaining work. `any_cancelled` drives the
        // partial-output registration and the early bail AFTER the loop.
        if cancel_flag.map_or(false, |f| f.load(Ordering::SeqCst)) {
            return ItemStep::Cancelled;
        }

        let rel_source_str = item.source_path.to_string_lossy().to_string();
        let source_file = on_disk(project_root, &item.source_path.to_string_lossy());
        let filename = item
            .source_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "image".to_string());

        if !source_file.exists() && !crate::build::icloud::is_still_in_the_cloud(&source_file) {
            log::warn!("Image not found: {}", rel_source_str);
            return ItemStep::nothing_shipped(vec![Advisory::for_source(
                Scope::File,
                Severity::NeedsAction,
                &rel_source_str,
                crate::infra::app_advisory::t("not_found"),
                Action::None,
            )]);
        }

        // Cloud gate. On a 1077-image Google Drive vault ~250 sources were
        // dataless: each was hashed, decoded and re-decoded per rung, failed
        // `EDEADLK` every time (591 events in one session) and ended up Failed,
        // so the work was wasted AND the site shipped full-size originals in
        // place of its `w800`/`w1600` rungs.
        //
        // Does not wait: `not_yet` requests the download, and the rebuild that
        // the arrival triggers is what ships this item, so a fan-out over the
        // whole vault never queues behind a download.
        //
        // Two lstats per item, so this is also the negative cache: nothing to
        // remember between builds when re-deciding is this cheap.
        if crate::build::outcome::not_yet(project_root, &source_file) {
            return ItemStep::nothing_shipped(Vec::new());
        }

        // Derived before the hash resolution below, not after: a hash failure
        // has to retract the promises made under these URLs.
        let relative_webp = webp_address(&rel_source_str, dir_overrides);

        // A base failure retracts the rung promises registration made for THIS item;
        // the success arm sweeps any the encode did not resolve, so a registered
        // rung never sits Pending forever behind its LQIP/passthrough
        // placeholder (honest-mirror Layer 5B stuck-Pending class).
        let registered_rungs = || promised_rungs(item, &relative_webp, &ctx.rung_plan);

        // Resolve the content hash. The blocking collect deferred it (stat-match
        // only), so first paint wasn't gated on hashing hundreds of MB of images;
        // we do it here on the background worker. `HashIndex::resolve` stat-matches
        // `bg_hash_index` and hashes only on a miss; the index is persisted after
        // the loop so the next build's collect stat-matches cheaply.
        //
        // A failure here is a source moss cannot read at all, so it gets the same
        // answer as a failed decode, not the silent `return` it used to be — except
        // the one transient reason for it: the gate above took the source while it was
        // local, and `resolve` refuses one that has gone back to the cloud since.
        let source_oid = if item.source_oid.is_empty() {
            // Waits for the asset walk outside the index lock, which every worker shares.
            let shared = ctx.source_oids.resolve(&source_file, &rel_source_str, || bg_hash_index.lock().unwrap().resolve(&source_file, &rel_source_str));
            match shared.map(|(stat, oid)| oid.recorded_in(&mut bg_hash_index.lock().unwrap(), &rel_source_str, &stat, false)) {
                Ok(oid) => oid,
                Err(_) if crate::build::outcome::not_yet(project_root, &source_file) => {
                    return ItemStep::nothing_shipped(Vec::new());
                }
                Err(e) => {
                    log::info!("Failed to hash image {}: {}", rel_source_str, e);
                    return ItemStep::base_failed(&rel_source_str, &relative_webp, registered_rungs(), e);
                }
            }
        } else {
            item.source_oid.clone()
        };

        // Work another machine made, still in the cloud here, is fetched rather
        // than made again: asked for now, waited for after every local picture.
        if ticket.defer_if_cloud_held(&transforms, &source_oid, "image/") {
            return ItemStep::Deferred;
        }

        // Singleflight dedup: if another task is already converting this source_oid,
        // block until it finishes and reuse its result. Only the first caller runs
        // the encoder — generalizes the video-only dedup pattern to images.
        //
        // The error is carried inside ImageConversionOutcome.error so all waiters
        // (shared callers) receive the full error message, not just a silent sentinel.
        // Stat key for the placeholder-metadata cache — MUST byte-match the key
        // the blocking scan writes (scan::image_meta_stat_key), so the dominant
        // color + LQIP we compute during the encode land where a later (warm)
        // scan looks for them.
        let meta_stat_key: Option<String> = fs::metadata(&source_file).ok().map(|m| {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            crate::build::scan::scan::image_meta_stat_key(&rel_source_str, m.len(), mtime)
        });

        // Singleflight dedups concurrent duplicate-content conversions so a
        // repeated image decodes once (waiters block on its condvar and reuse
        // the result).
        //
        // The megapixel permit is acquired INSIDE the converter closure, so
        // ONLY the actual converter reserves budget. A waiting duplicate
        // holds no budget while parked, so it can't starve its own converter
        // (which would deadlock the budget). do_work wraps the closure in
        // catch_unwind, and the permit drops as the panic unwinds, so a
        // panicking encode cannot wedge the budget.
        let withdrawn = || item.withdrawn(&ctx.source_path);
        let Some((sf_result, was_shared)) = convert_unless_withdrawn(&services.in_flight_images, &ctx.rung_plan.flight(&source_oid, &relative_webp), &withdrawn, || {
            // Before the permit: a picture waiting for its download holds
            // no encode capacity.
            ticket.fetch(&transforms, &source_oid, "image/", &cancelled);
            // Cores before megapixels, never the reverse. Cancelled while
            // waiting, the converter sees the flag and returns at once.
            let cores = gate.take_cores(crate::system::folder_session::Encoder::Picture, &|| cancelled() || withdrawn());
            if cores.is_none() && !cancelled() { return None }
            let _permit = mp_budget.acquire(item_megapixels(item));
            let before = super::encodes_on_this_thread();
            let outcome = convert_single_image(
                &source_file,
                &source_oid,
                &relative_webp,
                &temp_dir,
                &ctx.staging_dir,
                &objects,
                &transforms,
                &ctx.config,
                cancel_flag,
                meta_stat_key.as_deref(),
                &ctx.rung_plan,
            );
            encodes.fetch_add(super::encodes_on_this_thread() - before, Ordering::Relaxed);
            Some(outcome)
        }) else {
            return ItemStep::nothing_shipped(Vec::new());
        };

        if was_shared {
            log::debug!("Image {} shared result from concurrent conversion", filename);
        }

        // Unpack the outcome; error is self-contained in the struct.
        let convert_result: Result<ImageConversionOutcome, String> = match sf_result {
            Some(outcome) => match outcome.error.clone() {
                Some(err) => Err(err),
                None => Ok(outcome),
            },
            None => {
                // singleflight returned None — another concurrent task panicked.
                // Treat as a transient failure; log and continue.
                log::info!("Image singleflight returned None for {}", filename);
                Err(format!("singleflight returned None for {}", filename))
            }
        };

        match convert_result {
            Ok(outcome) => {
                if is_headless && outcome.webp_oid.is_some() {
                    crate::cli_eprintln!(
                        "  [{}/{}] Done: {} ({} → {} bytes)",
                        index + 1, total, filename, outcome.original_size, outcome.webp_size
                    );
                }
                // A variant counts only when it was produced AND landed at the
                // served path: the cache-hit branch returns Some even when
                // link_to(canonical) failed. Unreachable in practice — every
                // `webp_oid: None` return from `convert_single_image` carries an
                // error the unpack turned into `Err` — but answered with a
                // retraction anyway, because silence here is the exact shape of
                // the "warn-and-return-Ok" pattern that caused the broken-hero
                // bug (a live `<picture>` 404 on a real site, 2026-05-19).
                let Some(ref base_oid) = outcome.webp_oid.clone().filter(|_| outcome.error.is_none())
                else {
                    return ItemStep::base_failed(
                        &rel_source_str,
                        &relative_webp,
                        registered_rungs(),
                        "encode reported success without producing a variant".to_string(),
                    );
                };

                let mut delivered: Vec<(String, Option<String>)> = Vec::new();
                let mut failed: Vec<(String, Failure)> = Vec::new();
                let mut item_advisories: Vec<Advisory> = Vec::new();
                {
                    let out = ctx.staging_dir.join(&relative_webp);
                    if !ensure_staged(&objects, base_oid, &out, &relative_webp) {
                        return ItemStep::base_failed(
                            &rel_source_str,
                            &relative_webp,
                            registered_rungs(),
                            "link_to staging failed".to_string(),
                        );
                    }
                    delivered.push((relative_webp.clone(), Some(base_oid.clone())));

                    // Collision membership is re-tested per ITEM: a
                    // singleflight-shared outcome spans duplicate-content items
                    // at DIFFERENT paths, and a collided path must never be
                    // written or flipped Ready — the user's file wins there.
                    for r in &outcome.rungs {
                        let rung_rel =
                            asset_paths::to_webp_rung(&relative_webp, r.width);
                        if ctx.rung_plan.collisions.contains_key(&rung_rel) {
                            log::debug!(
                                "[image] rung {} collides with a user file — leaving the user's file in place",
                                rung_rel
                            );
                            continue;
                        }
                        let rung_err = match (&r.oid, &r.error) {
                            (Some(oid), None) => {
                                let out = ctx.staging_dir.join(&rung_rel);
                                if ensure_staged(&objects, oid, &out, &rung_rel) {
                                    delivered.push((rung_rel.clone(), Some(oid.clone())));
                                    None
                                } else {
                                    Some("link_to staging failed".to_string())
                                }
                            }
                            _ => Some(
                                r.error
                                    .clone()
                                    .unwrap_or_else(|| "rung encode failed".to_string()),
                            ),
                        };
                        // Per-rung failure: THAT rung goes Failed in the
                        // registry (visible warning instead of a stuck
                        // placeholder) + an advisory; the base success above
                        // stands and later rungs were still attempted.
                        if let Some(err) = rung_err {
                            log::info!(
                                "Rung {}w conversion failed for {}: {}",
                                r.width, filename, err
                            );
                            // Names the SOURCE image, not the failed rung's own
                            // (build-output) path — `item` only ever means "the
                            // source file this is about", and the rung width the
                            // filename used to carry is said in `what` instead.
                            item_advisories.push(Advisory::for_source(
                                Scope::File,
                                Severity::ShippedDegraded,
                                &rel_source_str,
                                crate::infra::app_advisory::fmt(
                                    "shipped_without_optimizing",
                                    &[("err", &format!("{}w: {}", r.width, err))],
                                ),
                                Action::None,
                            ));
                            failed.push((rung_rel.clone(), Failure::encode(err)));
                        }
                    }

                    // Unresolved-promise sweep: a REGISTERED rung the outcome
                    // does not carry at all (dims-unreadable fallback in
                    // encode_rungs, scan/decode dims divergence, a first-caller
                    // collision) goes Failed — never left Pending forever.
                    for (rw, rung_rel) in registered_rungs() {
                        if outcome.rungs.iter().any(|r| r.width == rw) {
                            continue;
                        }
                        log::info!(
                            "Registered rung {} was not produced by the encode for {} — marking failed",
                            rung_rel, filename
                        );
                        failed.push((rung_rel, Failure::encode("rung not produced by encode")));
                    }
                }
                ItemStep::Handled {
                    delivered,
                    failed,
                    advisories: item_advisories,
                    // Real work: a webp landed at the served path (FIX 1b gate input).
                    encoded: true,
                }
            }
            Err(ref e) if e == "Cancelled" => {
                // Observed cancellation mid-encode. Bail this item; the post-loop
                // reduce registers the partial outputs and returns early.
                ItemStep::Cancelled
            }
            // The source went back to the cloud between the gate above and the
            // decode — a live possibility on a vault the provider is actively
            // evicting, and the one failure here that is not the image's fault.
            // Answer it the way the gate does (Pending, nothing shipped), not
            // the way a corrupt file is answered (Failed + a warning SVG), or a
            // race decides whether the user sees a broken image.
            Err(_) if crate::build::outcome::not_yet(project_root, &source_file) => {
                ItemStep::nothing_shipped(Vec::new())
            }
            // Bazel's FindMissingBlobs invariant — a manifest-level "hit" must
            // not stand in for a filesystem-level "present". Failed is the
            // negative form.
            Err(e) => {
                if is_headless {
                    crate::cli_eprintln!("  [{}/{}] Failed: {}: {}", index + 1, total, filename, e);
                }
                log::info!("Image conversion failed for {}: {}", filename, e);
                ItemStep::base_failed(&rel_source_str, &relative_webp, registered_rungs(), e)
            }
        }
                    })();

                    // The one teardown.
                    match step {
                        ItemStep::Handled { delivered, failed, advisories: item_advisories, encoded } => {
                            item.ended(&ctx.source_path, !delivered.is_empty(), &item_advisories);
                            record_deliveries(services, &produced_webp_paths, delivered);
                            if let Some(ref registry) = services.assets {
                                for (url, err) in failed {
                                    registry.set_failed(url, err);
                                }
                            }
                            if !item_advisories.is_empty() {
                                advisories.lock().unwrap().extend(item_advisories);
                            }
                            if encoded {
                                converted_count.fetch_add(1, Ordering::SeqCst);
                            }
                            // Progress ticks on COMPLETION: items finish out of
                            // order, so a monotonic done-count beats the index.
                            let done = completed.fetch_add(1, Ordering::SeqCst) + 1;
                            services.reporter.report(&PipelineEvent::BackgroundProgress {
                                task: "images".to_string(),
                                current: done,
                                total,
                                message: format_progress_message("images", done, total),
                                completed: false,
                                advisories: vec![],
                            });
                        }
                        ItemStep::Cancelled => {
                            item.ended(&ctx.source_path, false, &[]);
                            any_cancelled.store(true, Ordering::SeqCst);
                        }
                        ItemStep::Deferred => {}
                    }
                });
            }
        });
        let encodes = encodes.into_inner();
        work.report("image outputs", encodes);
        crate::build::phase::record_count("image_encodes", encodes);
    }

    // ---- Reduce the parallel accumulators ----
    let advisories = advisories.into_inner().unwrap();
    let converted_count = converted_count.load(Ordering::SeqCst);
    let produced_webp_paths = produced_webp_paths.into_inner().unwrap();

    // Persist the hash index so the next build's blocking `collect_images_for_
    // conversion` stat-matches instead of re-hashing every image (mirrors the
    // video worker at video.rs). save_merging (not save): the video worker writes
    // the same file concurrently and holds only video entries — a plain overwrite
    // would clobber whichever category was written first. Merge preserves both.
    if let Err(e) = bg_hash_index.into_inner().unwrap().save_merging(&hash_index_path) {
        log::info!("Failed to save image HashIndex: {}", e);
    }

    // Cancelled mid-run: register whatever landed so the next rebuild's stale
    // cleanup preserves it, then bail before the completion emits — matching the
    // old early-return cancel behavior.
    if any_cancelled.load(Ordering::SeqCst) {
        log::info!(
            "Image conversion cancelled ({} converted before cancel)",
            converted_count
        );
        emit_image_outputs_via_channel(project_root, &ctx.tx, &produced_webp_paths, &ctx.staging_dir, &objects, suppressed, services.assets.as_deref());
        return true;
    }

    // Fold in whatever `dispatch_image_conversions` carried forward for
    // images it skipped this round (see `ImageRunContext::carried_advisories`)
    // — the terminal tick below must speak for the whole item set, not just
    // the subset this run actually dispatched.
    let advisories: Vec<Advisory> = advisories.into_iter().chain(ctx.carried_advisories.iter().cloned()).collect();

    if is_headless {
        if advisories.is_empty() {
            crate::cli_eprintln!("Image conversion complete ({} images)", total);
        } else {
            crate::cli_eprintln!(
                "Image conversion complete ({} images, {} advisories)",
                total,
                advisories.len()
            );
            for a in &advisories {
                match &a.item {
                    Some(f) => crate::cli_eprintln!("  Advisory: {}: {}", f, a.what),
                    None => crate::cli_eprintln!("  Advisory: {}", a.what),
                }
            }
        }
    }

    // Register .webp output paths in the manifest coordinator. Without
    // registration, generated WebP files get deleted on the next rebuild
    // because they have no entry in `image_outputs`.
    emit_image_outputs_via_channel(project_root, &ctx.tx, &produced_webp_paths, &ctx.staging_dir, &objects, suppressed, services.assets.as_deref());

    // Dual-emit: legacy BackgroundProgress + a media child Job
    // under the Build parent. Gated on REAL work.
    crate::build::progress::spawn_media_child_job(
        services,
        "images",
        converted_count,
        advisories.clone(),
    );
    services.reporter.report(&PipelineEvent::BackgroundProgress {
        task: "images".to_string(),
        current: total,
        total,
        message: format_progress_message("images", total, total),
        completed: true,
        advisories,
    });
    log::info!("Image conversion complete ({} images)", total);

    // No terminal receipt here, and none in the video worker either: both now
    // belong to `BuildTerminalBarrier`, the single post-join point. The comment
    // this replaced claimed video dispatch "runs on every build" and left the
    // receipt to it; it does not, so image-only sites emitted no `BuildComplete`
    // at all and their preview never refreshed after the first build.
    false
}

/// Send produced `.webp` paths to the manifest coordinator, one
/// `HashBucket::ImageVariants` message each, called at every exit of
/// `run_image_conversion`. Runs inside `Spawner::spawn_blocking`.
///
/// Probe, heal, settle and hash are the shared `output_emit` pass; `suppressed`
/// is the ship-time prune's verdict. Returns the violation lines logged, for
/// tests.
fn emit_image_outputs_via_channel(
    root: &Path,
    tx: &Option<mpsc::Sender<EmitMessage>>,
    paths: &[(String, Option<String>)],
    staging_dir: &Path,
    objects: &crate::build::cache::ObjectStore,
    suppressed: &std::collections::HashSet<String>,
    registry: Option<&crate::types::assets::AssetRegistry>,
) -> Vec<String> {
    super::output_emit::OutputEmit { kind: &IMAGE_OUTPUTS, root, tx, staging_dir, objects, suppressed, registry }.run(paths)
}

static IMAGE_OUTPUTS: super::output_emit::OutputKind = super::output_emit::OutputKind {
    label: "image",
    what: "staged .webp",
    bucket: HashBucket::ImageVariants,
};

// `update_image_hashes` was removed. It used to perform a read-modify-write
// on `hashes.json::image_outputs`; the runner now sends
// every produced `.webp` path through the coordinator channel
// (`emit_image_outputs_via_channel`) and the coordinator merges into the
// SealedManifest. There is no longer an on-disk fallback.

/// The shared second half of a disk-origin skip candidate's per-key check —
/// base webp and each ladder rung alike. A suppressed (unreferenced, per the
/// last ship-time scan) key never ships either way. Every other key needs
/// matching encode parameters and a staged receipt for that exact blob.
/// Missing, changed or evicted staged files use the validated CAS recovery
/// path. Presence alone never establishes the identity of staged bytes.
fn heal_and_verify_variant(
    heal_objects: &crate::build::cache::ObjectStore,
    record: Option<&crate::build::cache::TransformRecord>,
    heal_params: &serde_json::Value,
    staged: &mut StagedLinks,
    staging_path: &Path,
    transform: &str,
    suppressed: bool,
    key: &str,
    healed: &mut std::collections::HashSet<String>,
) -> (bool, Option<String>) {
    if suppressed {
        return (crate::build::io_utils::output_present(staging_path), None);
    }
    // Today's recipe only; a kept variant goes to the worker, which measures
    // it each build and writes nothing.
    match rematerialize_with_record(heal_objects, record, heal_params, crate::build::cache::Fit::Exact, staged, staging_path, transform) {
        HealOutcome::Healed { oid } => {
            healed.insert(key.to_string());
            (true, Some(oid))
        }
        HealOutcome::AlreadyPresent { oid } => {
            crate::build::phase::record_count("image_variants_stat_only", 1);
            (true, oid)
        }
        HealOutcome::NotCached | HealOutcome::Unverified(_) => (false, None),
    }
}

/// Dispatch image conversion. The skip/dispatch decision below runs the same
/// way for every caller; only what happens with the result differs — GUI
/// spawns the dispatched subset async, headless (CLI, no spawner) runs it
/// synchronously inline. See the branch at the bottom.
///
/// Takes `ctx` by reference because both `dispatch_video_conversions` and
/// `dispatch_image_conversions` are called back-to-back from build.rs with
/// the same `BackgroundContext`. We clone only what we need into an owned
/// `ImageRunContext` for the `'static` spawn.
///
/// Returns early when there is no image and the folder's ledger records none
/// (see the guard). Terminal receipts are not this worker's concern at all —
/// see `BuildTerminalBarrier`.
///
/// When `tx` is `Some`, each produced `.webp` path is registered via the
/// coordinator channel instead of the legacy `update_image_hashes` disk write.
///
/// The skip/dispatch decision is made per image, not for the set as a whole,
/// and it is originated from the ON-DISK caches, not from anything this
/// process remembers: each image's current stat is looked up directly in the
/// on-disk hash index (`HashIndex::lookup` — a stat comparison, no hashing),
/// and a hit's content hash is looked up in the on-disk transform cache for a
/// matching encode. A hit on both is a skip candidate; self-heal
/// (re-materializing its `.webp` from the CAS blob store) is attempted before
/// deciding, and only if that leaves the output present is the image carried
/// forward without ever entering `run_image_conversion` — its output keys
/// (base + any ladder rungs) are re-registered so seal() doesn't prune them.
/// Everything else — new, changed, an index miss, or an unchanged image whose
/// self-heal still leaves the output missing — is dispatched. One added or
/// changed image therefore no longer forces every other, untouched image to
/// re-dispatch and drop out of this round's manifest before the async batch
/// finishes registering them (mirrors `dispatch_video_conversions`,
/// build/media/video.rs, commit 5323496908).
///
/// This decision used to run only for a spawner-backed (GUI) caller, on the
/// theory that a headless CLI build is called once per invocation and so has
/// no PREVIOUS dispatch in this process to compare against. On-disk origin
/// removes that premise — the comparison is against what an earlier build
/// (this process's or any other's) already wrote to disk, so a headless
/// `moss build`'s very first and only dispatch benefits from it too; the
/// skip loop below now runs unconditionally, before the spawner branch.
///
/// Deliberately never hashes to make this decision (see the comment at the
/// stat lookup below): a hash index MISS is not proof the file changed, only
/// that this decision cannot afford to find out, so it dispatches — the
/// worker it dispatches to resolves the hash anyway, off this hot path.
pub(crate) fn dispatch_image_conversions(
    services: Option<&BuildServices>,
    ctx: &BackgroundContext,
    tx: Option<mpsc::Sender<EmitMessage>>,
    render: Option<u64>,
) -> Result<(), crate::build::background::BuildError> {
    dispatch_image_conversions_at(services, ctx, tx, &redispatch_note::system_clock(), render)
}

/// [`dispatch_image_conversions`] with its clock supplied, which only the
/// re-dispatch note reads. `Err` when the build left the work it joined to the
/// build of a later `render`, and must not seal.
pub(crate) fn dispatch_image_conversions_at(
    services: Option<&BuildServices>,
    ctx: &BackgroundContext,
    tx: Option<mpsc::Sender<EmitMessage>>,
    clock: &redispatch_note::Clock,
    render: Option<u64>,
) -> Result<(), crate::build::background::BuildError> {
    let prelude = crate::build::phase::PhaseTrace::start("media_prelude");
    // A site whose last picture just left still ends that picture's mark and
    // sweeps its advisory, so only a folder with nothing recorded returns here.
    let has_work = !ctx.image_items.is_empty() || image_ledger_records_any(&ctx.source_path);
    let Some(svc) = services.filter(|_| has_work) else { return Ok(()) };

    let config = ImageCompressionConfig::default();

    {
        use std::collections::HashSet;

        let heal_paths = MossPaths::from_moss_dir(ctx.moss_dir.clone());
        let heal_objects = crate::build::cache::ObjectStore::for_site(&heal_paths);
        let heal_transforms = crate::build::cache::TransformCache::for_site(&heal_paths);
        let heal_params = config.to_params();
        let heal_index = crate::build::cache::HashIndex::load(&heal_paths.cache_hash_index());
        let mut staged = StagedLinks::load(&heal_paths, "image-variants", &ctx.staging_dir);

        // WHAT to heal is the ship-time prune's verdict, not the disk scan
        // this loop walks: `ctx.image_items` is every image
        // file under the vault, and the prune keeps only what something
        // points at. See `orphan_prune::suppressed_variants`.
        let heal_suppressed = suppressed_variants_for(&heal_paths, &ctx.staging_dir);
        let total_items = ctx.image_items.len();
        // No `Option<String>` is ever a fresh oid here — this is the
        // carry-forward skip path (`rematerialize` relinks a cached blob but
        // does not surface which one), never the just-encoded main path — so
        // every push below pairs its path with `None`, ship-by-OID's
        // fingerprint fallback covers it.
        let mut skip_paths: Vec<(String, Option<String>)> = Vec::new();
        let mut to_dispatch: Vec<ImageConversionItem> = Vec::new();
        // The workers this dispatch joined, and the outputs they will stage: registered
        // once those workers are done, so this build's seal holds them.
        let mut parked: Vec<(String, Arc<ImageFingerprint>, Vec<String>)> = Vec::new();
        let mut current_paths: HashSet<String> = HashSet::new();
        let mut healed: HashSet<String> = HashSet::new();
        // Sizes sent back to the worker to be produced; see `redispatch_note`.
        let mut redispatched: Vec<(String, String)> = Vec::new();
        // Advisories re-emitted on behalf of an image this dispatch skips
        // (fingerprint matched, output present) — read from the fingerprint
        // cache, never recomputed. See `ImageRunContext::carried_advisories`.
        let mut carried_advisories: Vec<Advisory> = Vec::new();

        for item in &ctx.image_items {
            let rel_source = item.source_path.to_string_lossy().to_string();
            current_paths.insert(rel_source.clone());

            let mapped = crate::build::scan::page_map::resolve_path_with_overrides(
                &rel_source,
                &ctx.dir_overrides,
            );
            let relative_webp = moss_core::asset_paths::to_webp(&mapped);
            // Nothing points at this image, and the worker drops a suppressed
            // item before encoding it. Dispatching it anyway found its `.webp`
            // missing on every build — the prune removed it on purpose — and
            // queued a self-heal that could never happen. A page that starts
            // referencing it takes it out of this set, since
            // `suppressed_variants` re-reads this build's staging.
            if heal_suppressed.contains(&relative_webp) {
                continue;
            }
            let staging_path = ctx.staging_dir.join(&relative_webp);

            // A fingerprint that can't be computed (source unreadable) can't
            // be proven unchanged either — dispatch it rather than risk
            // carrying forward a stale skip.
            let fingerprint = compute_image_item_fingerprint(&ctx.source_path, &item.source_path, &config);

            // Join before anything else: a worker already has these exact bytes, so
            // another would encode them twice — each with a thread pool and a
            // megapixel budget of its own — and a heal here would put this dispatch's
            // link on a target that worker is about to link.
            if let Some(mark) = fingerprint.as_ref().and_then(|fp| pending_image_mark(&ctx.source_path, &rel_source, fp)) {
                let keys: Vec<String> = std::iter::once(relative_webp).chain(promised_rungs(item, &mapped, &ctx.rung_plan).into_iter().map(|(_, key)| key)).collect();
                parked.push((rel_source, mark, keys));
                continue;
            }
            // The skip candidate's origin: a STRICT stat comparison against the
            // on-disk hash index (`HashIndex::lookup`, never `resolve` — this must
            // not hash the file). A hit means the index already knows this exact
            // content under `rel_source`, regardless of which process, or which of
            // this process's builds, put it there; a miss (new file, changed file,
            // or a file the index has simply never seen — including on the very
            // first build after a relaunch) is not a skip candidate, full stop, and
            // costs nothing but the stat `fingerprint` already took.
            let disk_source_oid = fingerprint
                .as_ref()
                .and_then(|fp| heal_index.lookup(&rel_source, &fp.stat));
            let transform_record = disk_source_oid.as_deref().and_then(|oid| {
                crate::build::phase::record_count("image_transform_records_loaded", 1);
                heal_transforms.get_with(oid, crate::build::cache::RecordMode::Request)
            });

            // A disk-index hit is only proof of the SOURCE's current content —
            // never proof that whatever is sitting at `staging_path` was encoded
            // from it. Staging carries content forward between builds, so a
            // just-changed source can still find its PREVIOUS build's output
            // physically present. `heal_and_verify_variant` accounts for exactly
            // this: it never trusts presence alone, always re-verifying the
            // exact oid against the transform cache and relinking unless its
            // own record of the last link still vouches for the file — so a
            // stale file left here by an earlier generation is overwritten
            // with the correct bytes rather than silently shipped. The source
            // hash itself is never re-derived here (never hashed on this hot
            // path) — a genuinely changed image is about to be dispatched and
            // hashed on the worker anyway, so doing it here first would pay
            // that cost twice.
            // `verified_webp_oid` is `Some` only when the base webp is BOTH
            // verified present AND backed by a real CAS blob for THIS
            // content — never guessed — so the manifest registration below
            // can carry a genuine `ShipSource::Cas` instead of falling back
            // to the weaker, audit-only `ShipSource::Fingerprint` (see
            // `manifest/ship_source.rs`'s doc: `Fingerprint` "is the audit
            // for the rest, and only ever logs" — it does not stop a later,
            // overlapping build's stage rewrite from shipping under THIS
            // generation's hash). A skip-carried image is exactly the entry
            // `ship_phase`'s overlap protection was built to cover for
            // "image variants"; registering it with no oid at all reopened
            // that gap the moment this path started reaching content
            // nothing had previously proven present.
            let (outputs_present, verified_webp_oid) = heal_and_verify_variant(
                &heal_objects,
                transform_record.as_ref(),
                &heal_params,
                &mut staged,
                &staging_path,
                "image/webp",
                false, // a suppressed base never gets here — see the `continue` above
                &relative_webp,
                &mut healed,
            );

            // The promised rungs are part of "unchanged and present": one that is neither on
            // disk nor healable from the store sends the image to the worker, which reuses the
            // cached base and encodes only the cold rungs. Suppressed rungs never count.
            let rung_verdicts: Vec<(String, bool, Option<String>)> = match disk_source_oid.as_deref() {
                Some(_) if outputs_present => promised_rungs(item, &mapped, &ctx.rung_plan)
                    .into_iter()
                    .map(|(rung, rung_rel)| {
                        let (present, oid) = heal_and_verify_variant(
                            &heal_objects,
                            transform_record.as_ref(),
                            &heal_params,
                            &mut staged,
                            &ctx.staging_dir.join(&rung_rel),
                            &format!("image/webp-w{}", rung),
                            heal_suppressed.contains(&rung_rel),
                            &rung_rel,
                            &mut healed,
                        );
                        (rung_rel, present, oid)
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let missing_rungs: Vec<&str> =
                rung_verdicts.iter().filter(|(rel, present, _)| !present && !heal_suppressed.contains(rel)).map(|(rel, _, _)| rel.as_str()).collect();
            // A size an earlier re-dispatch did not produce is left alone for a while, so a
            // cause that persists does not re-encode this image on every build.
            let missing_rung = redispatch_note::to_retry(&ctx.moss_dir, disk_source_oid.as_deref().unwrap_or_default(), &missing_rungs, clock());

            // The worker's cache hit settles a placeholder without encoding again.
            let unsettled = item.scanned_without_colour
                && fingerprint.as_ref().is_some_and(|fp| placeholder_unsettled(&heal_transforms, &rel_source, &fp.stat, &on_disk(Path::new(&ctx.source_path), &rel_source)));
            if disk_source_oid.is_some() && outputs_present && missing_rung.is_none() && !unsettled {
                // Re-register every key the encode path delivers for this
                // image so seal() keeps them. `emit_image_outputs_via_channel`'s
                // existence check drops any key whose staging file is absent
                // rather than registering a lie.
                skip_paths.push((relative_webp.clone(), verified_webp_oid));
                // This image will not re-enter `run_image_conversion` this
                // round, so it cannot re-raise its own advisory there — carry
                // forward whatever the fingerprint cache still has on file
                // for it.
                carried_advisories.extend(image_item_advisories(&ctx.source_path, &rel_source));
                if let Some(ref asset_reg) = svc.assets {
                    // Relay an AssetReady swap only for a file this dispatch
                    // linked back into staging: a fetch before the link got
                    // the pending answer and needs the swap. A file already
                    // staged was always served, and the registry is rebuilt
                    // each build, so every picture flips Pending→Ready: an
                    // emit on that flip alone would fetch every on-page
                    // picture again on every save.
                    if asset_reg.set_ready(relative_webp.clone()) && healed.contains(&relative_webp) {
                        svc.reporter.report(&PipelineEvent::AssetReady {
                            path: relative_webp,
                            asset_type: "image".to_string(),
                        });
                    }
                }

                // Ladder rungs register with the CAS oid their own heal verified, so a rung the
                // current content never produced is not registered from a stale file at its path.
                for (rung_rel, rung_present, rung_oid) in rung_verdicts {
                    if rung_present {
                        skip_paths.push((rung_rel.clone(), rung_oid));
                        if let Some(ref asset_reg) = svc.assets {
                            if asset_reg.set_ready(rung_rel.clone()) && healed.contains(&rung_rel) {
                                svc.reporter.report(&PipelineEvent::AssetReady {
                                    path: rung_rel,
                                    asset_type: "image".to_string(),
                                });
                            }
                        }
                    }
                }
            } else {
                if disk_source_oid.is_some() && !(outputs_present && missing_rung.is_none()) {
                    log::info!(
                        "Image '{}' unchanged but {} is missing — \
                         re-dispatching to self-heal instead of skipping",
                        rel_source,
                        missing_rung.unwrap_or("its .webp")
                    );
                    let oid = disk_source_oid.as_deref().unwrap_or_default();
                    redispatched.extend(missing_rungs.iter().map(|rel| (oid.to_string(), rel.to_string())));
                }
                to_dispatch.push(ImageConversionItem { fingerprint: fingerprint.map(Arc::new), ..item.clone() });
            }
        }

        // A parked picture no page and no file of the folder names leaves the
        // set, so the retain below ends its worker's mark and the worker skips it.
        // A feed a worker writes after this scan costs the picture this build only:
        // the ship-time scan reads the finished stage and keeps it out of its verdict.
        if !parked.is_empty() {
            let unnamed = crate::build::media::orphan_prune::unnamed_sources(&ctx.staging_dir, &heal_paths.memo_dir(), Path::new(&ctx.source_path), parked.iter().map(|(source, _, keys)| (source.as_str(), keys.as_slice())));
            parked.retain(|(source, _, _)| !unnamed.contains(source));
            current_paths.retain(|path| !unnamed.contains(path));
        }
        let joined_marks: Vec<(String, Arc<ImageFingerprint>)> = parked.iter().map(|(source, mark, _)| (source.clone(), mark.clone())).collect();
        let joined_keys: Vec<String> = parked.into_iter().flat_map(|(_, _, keys)| keys).collect();

        // Drop stored fingerprints for images no longer in the current set,
        // so a removed-then-re-added image starts fresh rather than
        // replaying a stale match against bytes that may since have
        // changed. Bounds the map to the live image set. A dropped image's
        // own advisory (if it had one) goes with it — see the `to_dispatch.
        // is_empty()` branch below for why that still needs a tick.
        let dropped_advisory = retain_image_item_fingerprints(&ctx.source_path, &current_paths);
        staged.save();

        // ONE line, not one per file: the per-file form was 96% of an upload.
        // Counts real links only: a staged file still vouched for as the
        // blob last linked there is left alone (`StagedLinks`).
        if !healed.is_empty() {
            log::info!(
                "[image] carried forward {} staged .webp file(s) from CAS",
                healed.len()
            );
        }
        // Emit the manifest registrations so seal+stale-cleanup preserves
        // the carried-forward files. No registry: absent here means
        // not-yet-encoded, not vanished, so the contract keeps these
        // `Pending` and preview serves the original. `Failed` would kill
        // that passthrough — and since `output_present` is false for a
        // cloud-evicted file, it would strip the `<source>` of a healthy
        // variant on a synced vault.
        if !skip_paths.is_empty() {
            super::output_emit::OutputEmit { kind: &IMAGE_OUTPUTS, root: Path::new(&ctx.source_path), tx: &tx, staging_dir: &ctx.staging_dir,
                objects: &heal_objects, suppressed: &heal_suppressed, registry: None }.run_remembering(&skip_paths, &heal_paths.cache_image_output_hash_memo());
        }

        let joined = joined_marks.len();
        crate::build::phase::record_count("images_unchanged", total_items - to_dispatch.len() - joined);
        crate::build::phase::record_count("images_dispatched", to_dispatch.len());
        crate::build::phase::record_count("images_joined", joined);
        drop(prelude);
        let joined_note = if joined > 0 { format!(", {joined} joined a conversion already running") } else { String::new() };
        // Only a build that reports nothing under its own build job (no encode,
        // no removed image's advisory) may leave, in a host that keeps running:
        // a one-shot build has no newer build to leave to.
        let may_leave = to_dispatch.is_empty() && !dropped_advisory && svc.spawner.is_some();
        let joined_images = JoinedImages { marks: &joined_marks, keys: &joined_keys, render, may_leave };
        if to_dispatch.is_empty() {
            log::info!(
                "Image set unchanged ({} images{}), skipping re-dispatch — re-registered carry-forward output keys",
                total_items, joined_note
            );
            // Nothing to dispatch means `run_image_conversion` (the only
            // other place this task's terminal tick fires) never runs this
            // round. That is fine when nothing changed — there is nothing to
            // sweep. But a deletion just dropped a still-recorded advisory
            // (`dropped_advisory`), and with no tick at all the app's
            // advisory store has no way to learn that: fire one directly,
            // carrying whatever advisories survive, so the sweep this task
            // now supports actually runs.
            if dropped_advisory {
                let total = total_items as u32;
                crate::build::progress::spawn_media_child_job(svc, "images", 0, carried_advisories.clone());
                svc.reporter.report(&PipelineEvent::BackgroundProgress {
                    task: "images".to_string(),
                    current: total,
                    total,
                    message: format_progress_message("images", total, total),
                    completed: true,
                    advisories: carried_advisories,
                });
            }
            return register_joined_images(svc, ctx, joined_images, &tx, &heal_objects);
        }
        if to_dispatch.len() < total_items {
            log::info!(
                "{} of {} images unchanged{}, carrying forward output keys; dispatching {} for conversion",
                total_items - to_dispatch.len(),
                total_items,
                joined_note,
                to_dispatch.len()
            );
        }

        // (Pre-Track A, this called `svc.image_cancellation.start_new_conversion()`
        // to clear the legacy AtomicBool flag before spawning. The flag is
        // gone — folder-switch cancel now flows through `FolderSession::cancel`
        // and the bridge inside `run_image_conversion` reads from a fresh
        // local AtomicBool seeded `false` per call. No reset needed.)

        // Only the changed/new/missing-output subset ever enters
        // run_image_conversion's loop — unchanged images never contend for
        // an encode permit or a megapixel-budget slot behind one large
        // encode. This holds for a headless CLI build exactly as it does for
        // the app: the skip decision above is disk-origin, not a comparison
        // against a previous dispatch this process remembers, so a one-shot
        // `moss build` benefits from it on its very first (and only) call —
        // unlike the old in-process ledger, which had nothing to compare
        // against and so never attempted a skip in headless mode at all.
        // The worker takes the channel; the joined registration after it needs its own.
        let joined_tx = if joined > 0 { tx.clone() } else { None };
        let mut run_ctx = ImageRunContext::from_background(ctx, config.clone());
        run_ctx.items = to_dispatch;
        run_ctx.suppressed = heal_suppressed;
        let run_ctx = run_ctx.with_carried_advisories(carried_advisories);
        let run_ctx = if let Some(t) = tx {
            run_ctx.with_tx(t)
        } else {
            run_ctx
        };

        let total = run_ctx.items.len() as u32;
        let converting = svc.session.as_ref().map(|s| s.hold_converting());

        // Image dispatch does not use epochs, and a newer build never cancels
        // an older build's worker: a later dispatch that finds an image already
        // queued joins that worker instead (`pending_image_mark` above).
        // The only stop is the folder session's cancel token, bridged into a
        // local flag that `convert_single_image` checks before each image, so
        // an encode already underway always runs to the end.
        //
        // This task runs beside the asset walk (`copy_deferred_assets`).
        // Neither writes `hashes.json`: both send their outputs to the build's
        // coordinator, which seals them into `image_outputs`. Staging is swept
        // only under a sweep permit, against the previous sealed manifest, and
        // the permit keeps an encode's output until a build registers it.
        let marks = mark_image_items_pending(
            &ctx.source_path,
            run_ctx.items.iter().filter_map(|item| Some((item.source_path.to_string_lossy().into_owned(), item.fingerprint.clone()?))),
        );

        // GUI spawns async (`tauri::async_runtime::spawn` behind `Spawner`);
        // headless (no spawner: `BuildServices::headless_for` leaves it
        // `None`, see its doc) runs `run_image_conversion` synchronously
        // inline, exactly as a one-shot `moss build` always has.
        if let Some(spawner) = svc.spawner.clone() {
            let services_arc = std::sync::Arc::new(svc.clone());
            log::info!("Spawning background image conversion for {} images", total);
            let clock = clock.clone();
            spawner.spawn_blocking(Box::new(crate::build::phase::inherit_blocking(move || {
                // Declared last, so dropped first: the marks end before the
                // folder stops being busy.
                let _converting = converting;
                let _marks = marks;
                let cancelled = run_image_conversion(&services_arc, &run_ctx);
                redispatch_note::settle(&run_ctx.moss_dir, &run_ctx.staging_dir, &redispatched, clock(), cancelled);
            })));
        } else {
            log::info!("Running headless image conversion for {} images", total);
            let cancelled = run_image_conversion(svc, &run_ctx);
            redispatch_note::settle(&run_ctx.moss_dir, &run_ctx.staging_dir, &redispatched, clock(), cancelled);
        }
        // Last, after this build's own encodes are under way.
        register_joined_images(svc, ctx, joined_images, &joined_tx, &heal_objects)
    }
}

/// The workers a dispatch joined: their marks, the outputs they will stage, and
/// whether this build may leave them to a later render's build.
struct JoinedImages<'a> {
    marks: &'a [(String, Arc<ImageFingerprint>)],
    keys: &'a [String],
    render: Option<u64>,
    may_leave: bool,
}

/// Wait for the workers a dispatch joined, then register what they staged
/// through this build's channel, so its seal holds them, and settle them as Ready
/// in this build's registry: the joined worker settles the one it started with,
/// which this build's own promises have replaced.
///
/// Each item's mark ends as it finishes, and its worker saves the hash index
/// only once its whole run ends, so nothing vouches for these outputs by oid
/// yet: they register by what is staged. One that is not staged (its encode
/// failed or was cancelled) is left out, as from any build: it registers
/// nothing and the seal's repair drops the page's reference to it.
///
/// A build that stops waiting (see [`wait_for_joined_images`]) registers
/// nothing and answers [`BuildError::LeftToNewerBuild`](crate::build::background::BuildError::LeftToNewerBuild).
fn register_joined_images(svc: &BuildServices, ctx: &BackgroundContext, joined: JoinedImages, tx: &Option<mpsc::Sender<EmitMessage>>,
    objects: &crate::build::cache::ObjectStore) -> Result<(), crate::build::background::BuildError> {
    if joined.marks.is_empty() {
        return Ok(());
    }
    let _wait = crate::build::phase::PhaseTrace::start("image_join_wait");
    if !wait_for_joined_images(&ctx.source_path, joined.marks, joined.render, joined.may_leave) {
        log::info!("render #{} left the {} image(s) it joined to a newer build", joined.render.unwrap_or_default(), joined.marks.len());
        return Err(crate::build::background::BuildError::LeftToNewerBuild);
    }
    let staged: Vec<(String, Option<String>)> =
        joined.keys.iter().filter(|key| crate::build::io_utils::output_present(&ctx.staging_dir.join(key))).map(|key| (key.clone(), None)).collect();
    super::output_emit::OutputEmit { kind: &IMAGE_OUTPUTS, root: Path::new(&ctx.source_path), tx, staging_dir: &ctx.staging_dir,
        objects, suppressed: &Default::default(), registry: None }.run(&staged);
    if let Some(registry) = svc.assets.as_deref() {
        for (key, _) in staged {
            if registry.set_ready(key.clone()) {
                svc.reporter.report(&PipelineEvent::AssetReady { path: key, asset_type: "image".to_string() });
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "image_tests.rs"]
pub(crate) mod tests;
