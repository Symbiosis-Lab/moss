//! Video transcoding and conversion pipeline.
//!
//! ```text
//! Source (.mov)  →  Cache (.mp4)  →  Output (staging_dir + canonical_dir)
//! ```
//!
//! `convert_single_video()` runs one video through cache lookup, thumbnail,
//! MP4 conversion and CAS storage. `dispatch_video_conversions()` is the batch
//! entry point — background tasks in GUI mode, synchronous headlessly — and
//! `run_video_conversion()` is the loop it runs. What happens to one video in
//! that loop is an [`ItemStep`], and everything derived from it (the census,
//! `AssetReady`, the registry) is applied in one place.

use crate::moss_paths::MossPaths;
use crate::types::assets::Failure;
use crate::types::services::{BackgroundContext, BuildServices};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;

use crate::build::coordinator::EmitMessage;
use crate::build::lifecycle::cas_heal::{rematerialize, HealOutcome};
use crate::build::manifest::HashBucket;
use crate::advisory::{Action, Advisory, Scope, Severity};
use crate::build::progress::{format_progress_message, spawn_media_child_job, PipelineEvent};

/// Merge transform entries into a source's record, preserving everything else
/// already in it — scan metadata, and outputs written by an earlier step of the
/// same conversion.
fn mutate_transform_record(
    transforms: &crate::build::cache::TransformCache,
    source_oid: &str,
    source_file: &Path,
    mutate: impl FnOnce(&mut crate::build::cache::TransformRecord),
) {
    let source_size = fs::metadata(source_file).map(|m| m.len()).unwrap_or(0);
    if let Err(e) = transforms.merge(source_oid, source_size, crate::build::cache::RecordMode::Request, mutate) {
        log::info!("Failed to write transform record: {}", e);
    }
}

fn record_transforms(
    transforms: &crate::build::cache::TransformCache,
    source_oid: &str,
    source_file: &Path,
    entries: impl IntoIterator<Item = (String, crate::build::cache::TransformEntry)>,
) {
    mutate_transform_record(transforms, source_oid, source_file, |record| {
        record.transforms.extend(entries);
    });
}

/// Record a freshly produced HLS ladder, replacing whatever `video/hls/` keys
/// the record already carries — a ladder's rungs are a SET, not entries that
/// only ever accumulate.
///
/// `record_transforms`' plain merge is wrong here specifically: `cached_ladder`
/// (hls.rs) infers a cached ladder's rung count by counting `video/hls/v*.m3u8`
/// keys in the record, so when a ladder SHRINKS — a tighter per-file budget or
/// a table edit dropping the top rung — a merge leaves the old top rung's
/// `video/hls/v5.*` keys behind. `cached_ladder` then counts one rung too many,
/// looks the extra one up under today's params, misses, and re-encodes the
/// whole ladder on every subsequent build forever, not just once. Dropping
/// every `video/hls/` key before inserting the fresh set is what keeps a
/// shrunk ladder a cache hit.
///
/// `pub(crate)`, not private: `hls_tests.rs` exercises this against
/// `hls::cached_ladder` directly to prove the shrink-stays-a-hit property,
/// rather than through a full `produce_ladder` encode.
pub(crate) fn record_ladder(
    transforms: &crate::build::cache::TransformCache,
    source_oid: &str,
    source_file: &Path,
    entries: impl IntoIterator<Item = (String, crate::build::cache::TransformEntry)>,
) {
    mutate_transform_record(transforms, source_oid, source_file, |record| {
        record.transforms.retain(|k, _| !k.starts_with(crate::build::media::hls::HLS_TRANSFORM_PREFIX));
        record.transforms.extend(entries);
    });
}

/// Drop a source's `video/hls/` keys after `produce_ladder` returns `Ok(None)`
/// — the rung count collapsed below 2 (a tighter per-file budget, a shorter
/// `video_max_size_mb` from a deploy plugin, or a table edit), so no ladder is
/// owed this build, but a record from an EARLIER build may still carry the
/// old one's entries.
///
/// Left in place, those stale entries are wrong in two ways at once. The
/// vacuum pass (`cache.rs`) treats every oid a surviving record names as
/// reachable, so the stale blobs — including the very over-cap file
/// `record_ladder`'s budget exists to stop shipping — are never collected.
/// And `cached_ladder` (hls.rs) keeps counting the stale rungs on every later
/// build, misses looking the extra one up under today's params, and pays a
/// `probe_source` it would otherwise skip, forever — the same failure mode
/// `record_ladder` fixes for a SHRUNK ladder, here for a ladder that
/// disappeared entirely.
///
/// A no-op, with no record write, when the record has no `video/hls/` keys to
/// clear: most sources never had a ladder, this runs on every build's
/// `Ok(None)` arm, and a write nothing needs is still a write.
fn clear_stale_ladder(
    transforms: &crate::build::cache::TransformCache,
    source_oid: &str,
    source_file: &Path,
) {
    let Some(record) = transforms.get_with(source_oid, crate::build::cache::RecordMode::Request) else {
        return;
    };
    if !record.transforms.keys().any(|k| k.starts_with(crate::build::media::hls::HLS_TRANSFORM_PREFIX)) {
        return;
    }
    mutate_transform_record(transforms, source_oid, source_file, |record| {
        record.transforms.retain(|k, _| !k.starts_with(crate::build::media::hls::HLS_TRANSFORM_PREFIX));
    });
}

/// Link one stored MP4 into staging. Staging is the page's copy, so a store or
/// link that failed is a failed conversion, not a warning.
fn stage_mp4(
    objects: &crate::build::cache::ObjectStore,
    stored: Result<String, String>,
    output_mp4: &Path,
) -> Result<String, String> {
    let oid = stored?;
    objects.link_to(&oid, output_mp4)?;
    Ok(oid)
}

/// A cached thumbnail blob is usable: non-empty, and fully decodable.
///
/// The MP4 self-heal a few lines down (`ffmpeg.validate_encoded_video`) has
/// no analogue for the thumbnail, so a thumbnail written before the seek/pixel-
/// format fix stayed a permanent cache hit: `thumb_params` carries nothing
/// that changed, so nothing about the fix ever invalidates it. A literal
/// 0-byte blob is already excluded from reuse one layer down — `ObjectStore`
/// treats zero length the same as a cloud-evicted placeholder
/// (`io_utils::probe_path`) — but a NON-empty, truncated or otherwise corrupt
/// JPEG (a partial write from an encoder that errored mid-stream) clears that
/// check untouched.
///
fn thumbnail_blob_is_valid(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > 0 => {
            crate::build::media::decode::sniff_decode(path).is_ok()
        }
        _ => false,
    }
}

/// Bump when the MP4, thumbnail or poster acceptance rules change.
const VALIDATOR_VERSION: u32 = 1;

fn validation_matches(entry: &crate::build::cache::TransformEntry, size: u64, version: u32) -> bool {
    size > 0 && entry.validation.as_ref().is_some_and(|v| v.version >= version && v.size == size)
}

/// Only resident, integrity-checked CAS bytes reach the semantic validator.
/// Persist after success, without stamping a concurrently replaced entry.
fn validate_cached_blob(
    transforms: &crate::build::cache::TransformCache,
    source_oid: &str,
    kind: &str,
    entry: &crate::build::cache::TransformEntry,
    validate: impl FnOnce(&Path) -> bool,
) -> bool {
    let Some(path) = transforms.objects().get_path(&entry.oid) else { return false };
    let Ok(meta) = fs::metadata(&path) else { return false };
    if validation_matches(entry, meta.len(), VALIDATOR_VERSION) { return true; }
    crate::build::phase::record_count("video_blobs_validated", 1);
    if !validate(&path) { return false; }
    let _ = transforms.merge(source_oid, 0, crate::build::cache::RecordMode::Request, |record| {
        if let Some(current) = record.transforms.get_mut(kind).filter(|e| e.oid == entry.oid && e.params == entry.params) {
            current.validation = Some(crate::build::cache::BlobValidation { version: VALIDATOR_VERSION, size: meta.len() });
        }
    });
    true
}

/// Generate a fresh still (the thumbnail, or a hero's poster), store it in the
/// CAS, and link it into staging. `generate` writes the JPEG to the temp path
/// it is given; `kind` ("thumb" or "poster") names that temp file and the log
/// lines.
/// `Ok((oid, linked))`: `oid` is `Some` once storage succeeds, `linked` is
/// true only once the bytes also reached staging — the same "stored but
/// maybe not linked" split `VideoConversionOutcome::thumb_oid`/`thumb_linked`
/// already carry. `Err("Cancelled")` is the one failure the caller must
/// treat as fatal; every other failure is logged and folded into
/// `Ok((None, false))`, matching how a plain thumbnail miss always has.
///
/// Shared by the ordinary cache-miss path (3a below) and the thumbnail-only
/// self-heal a cache hit with a valid MP4 but a corrupt thumbnail takes — both
/// need the identical generate → store → link sequence, and the video's own
/// bytes are none of this function's concern either way.
fn regenerate_still(
    kind: &str,
    generate: &dyn Fn(&Path) -> Result<bool, String>,
    temp_dir: &Path,
    output: &Path,
    objects: &crate::build::cache::ObjectStore,
    filename: &str,
) -> Result<(Option<String>, bool), String> {
    let temp = temp_dir.join(format!("{}-{}.{kind}.jpg", filename, uuid::Uuid::new_v4()));
    let outcome = match generate(&temp) {
        Ok(true) => {
            // No 0-byte check here: `generate_thumbnail` itself now treats a
            // 0-byte output as a failure (see its own doc), so `Ok(true)`
            // already means a real, non-empty file.
            log::debug!("Generated {kind} for {}", filename);
            let mut oid_result = None;
            let mut linked = false;
            match objects.store_file(&temp) {
                Ok(oid) => {
                    match objects.link_to(&oid, output) {
                        Ok(()) => linked = true,
                        Err(e) => log::info!("Failed to link {kind} to output: {}", e),
                    }
                    oid_result = Some(oid);
                }
                Err(e) => log::info!("Failed to store {kind} in CAS: {}", e),
            }
            Ok((oid_result, linked))
        }
        Ok(false) => Ok((None, false)),
        Err(ref e) if e == "Cancelled" => Err("Cancelled".to_string()),
        Err(e) => {
            log::info!("{kind} generation failed for {}: {}", filename, e);
            Ok((None, false))
        }
    };
    // allow:unlink an encode temp this call wrote under cache/tmp
    let _ = fs::remove_file(&temp);
    outcome
}

/// The recipe a hero poster is cut with: the frame's box and the JPEG quality.
/// A kept still of an unchanged source serves whatever recipe cut it.
pub(crate) fn poster_params() -> serde_json::Value {
    let rung = &moss_core::asset_paths::VIDEO_LADDER[moss_core::asset_paths::VIDEO_LADDER.len() - 1];
    serde_json::json!({
        "box": [rung.width, rung.height],
        "q": crate::build::media::ffmpeg::POSTER_JPEG_QUALITY,
    })
}

/// Bumped when moss changes what it asks of the encoder in a way no parameter
/// below shows, so every rendition is encoded and published again once.
const RENDITION_RECIPE: u32 = 1;

/// The derivation key of every rendition made from `source_oid` under
/// `config`: the progressive MP4, the HLS ladder, the thumbnail and the poster.
/// The thumbnail takes no parameters, so only [`RENDITION_RECIPE`] covers it.
/// It names the work, not its bytes: the encoder's build is deliberately left
/// out, since a rendition from an older encoder with the same parameters is
/// equivalent and keying on it would publish every video again after an
/// encoder update.
pub(crate) fn rendition_key(source_oid: &str, config: &crate::build::media::ffmpeg::VideoCompressionConfig) -> String {
    use sha2::{Digest, Sha256};
    let recipe = serde_json::json!({
        "recipe": RENDITION_RECIPE,
        "mp4": config.to_params(),
        "hls": crate::build::media::hls::recipe_params(config),
        "poster": poster_params(),
    });
    let mut hasher = Sha256::new();
    hasher.update(source_oid.as_bytes());
    hasher.update(b"\0");
    hasher.update(recipe.to_string().as_bytes());
    format!("{:x}", hasher.finalize())
}

/// A hero's poster for one video: the cached still relinked into staging, or a
/// fresh cut that is stored, linked and recorded. Independent of the MP4's own
/// cache entry, so a video cached before posters existed gains one on its next
/// build without being re-encoded. Optional like the thumbnail: any failure but
/// cancellation is logged and yields `None`, and the hero keeps the thumbnail.
#[allow(clippy::too_many_arguments)]
fn produce_hero_poster(
    ffmpeg: &crate::build::media::ffmpeg::FFmpegManager,
    source_file: &Path,
    source_oid: &str,
    output_poster: &Path,
    temp_dir: &Path,
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
    filename: &str,
    registry: Option<&crate::types::runtime::ChildProcessRegistry>,
    cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    record: Option<&crate::build::cache::TransformRecord>,
) -> Result<Option<String>, String> {
    use crate::build::cache::TransformEntry;
    let params = poster_params();
    let cached = record.and_then(|r| transforms.kept_entry(r, "video/poster", &params, crate::build::cache::Fit::Kept(&|| Some(crate::build::cache::Need::Any))));
    if let Some(entry) = cached {
        if validate_cached_blob(transforms, source_oid, "video/poster", &entry, thumbnail_blob_is_valid) {
            match objects.link_to(&entry.oid, output_poster) {
                Ok(()) => return Ok(Some(entry.oid)),
                Err(e) => log::warn!("Failed to link cached poster to output: {}", e),
            }
        }
    }
    let (oid, linked) = regenerate_still(
        "poster",
        &|tmp| ffmpeg.generate_poster(source_file, tmp, registry, cancel_flag),
        temp_dir,
        output_poster,
        objects,
        filename,
    )?;
    if let Some(ref oid) = oid {
        let size = objects
            .get_path(oid)
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        record_transforms(
            transforms,
            source_oid,
            source_file,
            [("video/poster".to_string(), TransformEntry { validation: None, oid: oid.clone(), size, params })],
        );
    }
    Ok(oid.filter(|_| linked))
}

/// The ladder's slice of one video's progress bar; it runs first. Measured on
/// 30 seconds of 1080p, the ladder took 76% of the encode time for film
/// footage and 64% for a screen recording.
const HLS_PROGRESS_SHARE: f64 = 0.7;

/// Outcome of converting a single video file.
///
/// This struct is the value carried through the singleflight dedup map so all
/// concurrent callers sharing a single conversion receive the full result —
/// including any error — without needing an out-of-band side channel.
///
/// Convention: `error.is_some()` means the conversion failed and the caller
/// (`run_video_conversion`) discards the whole outcome for the
/// `shipped_original` fallback, so `mp4_oid`/`thumb_oid`/`hls_entries` are
/// never read on that path and every early-return leaves them at their
/// zero value rather than bothering to thread a real one through.
///
/// Success carries the just-staged outputs' CAS oids: they were once on this
/// struct and removed because nothing read them (see git history) — ship-by-
/// OID is the real reader this reintroduces them for, so
/// `run_video_conversion` can hand `ship_phase` an immutable blob instead of
/// the mutable stage path a concurrent build can rewrite.
#[derive(Clone, Debug)]
pub struct VideoConversionOutcome {
    pub(crate) mp4_from: Mp4From,
    /// Set when conversion failed. Carried inside the outcome so singleflight
    /// waiters receive the error message rather than an opaque sentinel.
    pub(crate) error: Option<String>,
    /// The thumbnail reached staging. Absent, it is not delivered: a thumbnail
    /// is optional, a promised URL is not.
    pub(crate) thumb_linked: bool,
    /// The CAS oid backing the exact bytes just linked to the `.mp4`'s
    /// staging path — set on both the cache-hit and the freshly-encoded
    /// success path, `None` everywhere else (including every early-return,
    /// where it is never read).
    pub(crate) mp4_oid: Option<String>,
    /// The CAS oid backing the thumbnail's staged bytes, `Some` only when
    /// `thumb_linked` is true — a store that succeeded but whose `link_to` failed
    /// leaves both `false`/`None`, since no bytes actually reached staging.
    pub(crate) thumb_oid: Option<String>,
    /// The CAS oid backing the hero poster now linked into staging
    /// (`<stem>.poster.jpg`), `None` when none was produced. Success paths only,
    /// like `thumb_oid`.
    pub(crate) hero_poster_oid: Option<String>,
    /// `(member filename, CAS oid)` for every file the HLS ladder staged this
    /// call, filename bare (e.g. `"v0.m3u8"`, no `video/hls/` prefix). This is
    /// the one thing the caller builds `Delivery`s from (`hls_deliveries`) —
    /// not reconstructed from a rung count, because a silent source's own
    /// entries are already narrower than the rung table would assume (no
    /// audio-group members). Populated whenever `produce_ladder` returns
    /// entries — cache hit or fresh encode alike, since that function's own
    /// cache check runs independently of the mp4/thumb one above it.
    pub(crate) hls_entries: Vec<(String, String)>,
}

/// Where an outcome's MP4 came from: this run's encode, the transform cache,
/// or neither (the source shipped as it is, or the conversion failed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mp4From { Encoded, Cache, Nothing }

impl VideoConversionOutcome {
    /// A failed conversion: nothing staged, so no oids. The caller discards the
    /// rest of the outcome for the `shipped_original` fallback.
    fn failed(error: impl Into<String>) -> Self {
        Self {
            mp4_from: Mp4From::Nothing,
            error: Some(error.into()),
            thumb_linked: false,
            mp4_oid: None,
            thumb_oid: None,
            hero_poster_oid: None,
            hls_entries: Vec::new(),
        }
    }
}

/// The whole pipeline for one video: cache lookup, thumbnail, MP4, CAS store.
///
/// A cache hit validates the cached blob and links it to the output; a blob that
/// fails validation is evicted and re-converted. Either way the transform record
/// is written, so the next build hits the cache.
///
/// Output paths come from `relative_mp4` / `relative_thumb` — the caller's own
/// derivation, passed in rather than re-derived here, so there is one spelling
/// of where a video's outputs live. The optional callbacks are GUI-only
/// (progress, cancellation) and `None` headlessly.
pub(crate) fn convert_single_video(
    ffmpeg: &crate::build::media::ffmpeg::FFmpegManager,
    source_file: &Path,
    source_oid: &str,
    relative_mp4: &str,
    relative_thumb: &str,
    temp_dir: &Path,
    staging_dir: &Path,
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
    compression_config: &crate::build::media::ffmpeg::VideoCompressionConfig,
    mp4_params: &serde_json::Value,
    thumb_params: &serde_json::Value,
    // GUI-specific, None for headless:
    registry: Option<&crate::types::runtime::ChildProcessRegistry>,
    cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    progress_callback: Option<&dyn Fn(f64)>,
) -> VideoConversionOutcome {
    use crate::build::cache::{Fit, TransformEntry};

    let filename = Path::new(relative_mp4)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(relative_mp4);

    let output_mp4 = staging_dir.join(relative_mp4);
    let output_thumb = staging_dir.join(relative_thumb);

    // Two encodes share one progress bar, so each reports a slice of it, in
    // the order they actually run: the ladder first, then the MP4.
    let hls_progress = progress_callback.map(|cb| move |f: f64| cb(f * HLS_PROGRESS_SHARE));
    let mp4_progress = progress_callback
        .map(|cb| move |f: f64| cb(HLS_PROGRESS_SHARE + f * (1.0 - HLS_PROGRESS_SHARE)));

    // The adaptive ladder, beside the progressive MP4 rather than instead of
    // it, and BEFORE the MP4's own cache check: `produce_ladder` caches itself,
    // and a video whose MP4 is a cache hit still needs its ladder linked into
    // staging. A failure here is not a failed conversion — the MP4 is still the
    // page's video and the emitter simply has no ladder to offer.
    //
    // (bare member filename, CAS oid) for every ladder file `produce_ladder`
    // just linked — same census `entries` carries, minus the `video/hls/`
    // transform-cache prefix, so it lines up with `asset_paths::hls_members`'
    // own naming for the caller that builds `Delivery`s from it.
    let mut hls_entries: Vec<(String, String)> = Vec::new();
    match crate::build::media::hls::produce_ladder(
        ffmpeg,
        source_file,
        source_oid,
        &staging_dir.join(moss_core::asset_paths::to_hls_dir(relative_mp4)),
        temp_dir,
        transforms,
        compression_config,
        hls_progress.as_ref().map(|f| f as &dyn Fn(f64)),
        registry,
        cancel_flag,
    ) {
        Ok(Some(entries)) => {
            hls_entries = entries
                .iter()
                .filter_map(|(name, entry)| {
                    name.strip_prefix(crate::build::media::hls::HLS_TRANSFORM_PREFIX)
                        .map(|bare| (bare.to_string(), entry.oid.clone()))
                })
                .collect();
            // Recorded here rather than with the MP4's own outputs: four
            // early returns sit between this point and that write, and a
            // ladder that reached the object store without reaching the record
            // is a ladder's blobs re-encoded on every build. `record_ladder`,
            // not `record_transforms`: see its own doc for why a plain merge
            // would strand a shrunk ladder's dropped rung keys.
            record_ladder(transforms, source_oid, source_file, entries);
        }
        Ok(None) => {
            log::debug!("No HLS ladder for {}: source fills one rung", filename);
            // A record from an earlier build may still carry a ladder this
            // one no longer owes — see `clear_stale_ladder`'s own doc for
            // what leaving it behind costs.
            clear_stale_ladder(transforms, source_oid, source_file);
        }
        Err(ref e) if e == "Cancelled" => {
            return VideoConversionOutcome::failed("Cancelled".to_string());
        }
        Err(e) => log::info!("HLS ladder failed for {} (MP4 still served): {}", filename, e),
    }

    // Step 1: Check transform cache for both MP4 and thumbnail
    let record = transforms.get_with(source_oid, crate::build::cache::RecordMode::Request);
    // Kept across recipes: the web file while it is within the host's per-file cap.
    let cap = u64::from(compression_config.max_size_mb) * 1024 * 1024;
    let within = || Some(crate::build::cache::Need::AtMost(cap));
    let cached_mp4 = record.as_ref().and_then(|r| transforms.kept_entry(r, "video/mp4", mp4_params, Fit::Kept(&within)));
    let cached_thumb = record.as_ref().and_then(|r| transforms.kept_entry(r, "video/thumbnail", thumb_params, Fit::Kept(&|| Some(crate::build::cache::Need::Any))));

    // Hoisted above Step 2 as well as Step 4: the thumbnail-only self-heal
    // branch needs it to record a fresh thumbnail entry exactly the way a
    // full conversion's Step 4 already does, for the same TransformEntry
    // shape either way. `validated` stamps bytes this call already probed.
    let stored_entry = |oid: &String, params: &serde_json::Value, validated: bool| {
        let size = objects.get_path(oid).and_then(|p| fs::metadata(p).ok()).map_or(0, |m| m.len());
        TransformEntry {
            validation: validated.then_some(crate::build::cache::BlobValidation { version: VALIDATOR_VERSION, size }),
            oid: oid.clone(),
            size,
            params: params.clone(),
        }
    };

    // The hero's poster, before the MP4's cache check for the same reason as
    // the ladder: it caches itself, and a video whose MP4 is a hit still needs
    // one linked into staging.
    let output_poster = staging_dir.join(moss_core::asset_paths::to_poster(relative_mp4));
    let hero_poster_oid = match produce_hero_poster(
        ffmpeg, source_file, source_oid, &output_poster, temp_dir, objects, transforms, filename, registry, cancel_flag,
        record.as_ref(),
    ) {
        Ok(oid) => oid,
        Err(_) => {
            return VideoConversionOutcome::failed("Cancelled".to_string());
        }
    };

    // Step 2: On cache hit, validate and link.
    if let Some(ref mp4_entry) = cached_mp4 {
        let mp4_oid = &mp4_entry.oid;
        // Self-healing: a cached MP4 is probed and a cached thumbnail fully
        // decoded once per blob, then trusted while its size and the stamped
        // validator version hold. A thumbnail written before a fix to
        // `generate_thumbnail` (nothing in `thumb_params` names the encoder's
        // own seek/pixel-format logic) would otherwise stay a broken cache hit
        // forever; bump `VALIDATOR_VERSION` with such a fix.
        let mp4_valid = validate_cached_blob(transforms, source_oid, "video/mp4", mp4_entry,
            |p| ffmpeg.validate_encoded_video(p).unwrap_or(false));
        let thumb_valid = cached_thumb.as_ref().is_some_and(|entry|
            validate_cached_blob(transforms, source_oid, "video/thumbnail", entry, thumbnail_blob_is_valid));
        let cached_thumb = cached_thumb.as_ref().map(|entry| entry.oid.clone());

        if mp4_valid && thumb_valid {
            log::debug!("Cache hit for {} (content-addressed)", filename);

            let thumb_oid = cached_thumb.as_ref().expect("a valid poster has an OID");

            // Link thumbnail to staging. Optional: a failed link just means no
            // thumbnail ships, tracked below so the caller doesn't promise a URL
            // for bytes that never landed.
            let thumb_linked = match objects.link_to(thumb_oid, &output_thumb) {
                Ok(()) => true,
                Err(e) => {
                    log::info!("Failed to link cached thumbnail to output: {}", e);
                    false
                }
            };

            // The cached MP4 is a hit only once it is in staging, the page's copy.
            if let Err(e) = objects.link_to(mp4_oid, &output_mp4) {
                return VideoConversionOutcome::failed(format!("could not stage {}: {}", filename, e));
            }
            return VideoConversionOutcome {
                mp4_from: Mp4From::Cache,
                error: None,
                thumb_linked,
                mp4_oid: Some(mp4_oid.clone()),
                // Only when the bytes actually reached staging — a store hit
                // whose link failed ships nothing at this URL, so no oid
                // should claim to back it either.
                thumb_oid: thumb_linked.then(|| thumb_oid.clone()),
                hls_entries,
                hero_poster_oid,
            };
        }

        if mp4_valid {
            // The defect is scoped to the thumbnail alone — the video's own
            // bytes already validate — so only the thumbnail entry is
            // evicted and regenerated. Re-encoding the MP4 (~30s)
            // over a thumbnail-only defect (a ~2s ffmpeg call) would be real,
            // avoidable cost for every site that already has a bad thumbnail
            // cached.
            log::info!("Cached thumbnail missing or failed validation, regenerating just the thumbnail: {}", filename);

            if let Err(e) = objects.link_to(mp4_oid, &output_mp4) {
                return VideoConversionOutcome::failed(format!("could not stage {}: {}", filename, e));
            }

            let (thumb_oid_result, thumb_linked) = match regenerate_still(
                "thumb",
                &|tmp| ffmpeg.generate_thumbnail(source_file, tmp, registry, cancel_flag),
                temp_dir, &output_thumb, objects, filename,
            ) {
                Ok(pair) => pair,
                Err(_) => {
                    return VideoConversionOutcome::failed("Cancelled".to_string());
                }
            };

            if let Some(ref oid) = thumb_oid_result {
                record_transforms(
                    transforms,
                    source_oid,
                    source_file,
                    [("video/thumbnail".to_string(), stored_entry(oid, thumb_params, false))],
                );
            }

            return VideoConversionOutcome {
                mp4_from: Mp4From::Cache,
                error: None,
                thumb_linked,
                mp4_oid: Some(mp4_oid.clone()),
                thumb_oid: if thumb_linked { thumb_oid_result } else { None },
                hls_entries,
                hero_poster_oid,
            };
        }

        // The MP4 itself failed validation: a fresh encode is unavoidable.
        // Leave the stale entry in place until the fresh conversion records
        // its replacement. If conversion fails, the next build detects it
        // again; leaving it avoids clobbering a concurrent repair.
        log::info!("Cached video failed validation, re-encoding: {}", mp4_oid);
    }

    // Step 3: Cache miss -- run ffmpeg pipeline
    log::info!("Converting video: {}", filename);

    // 3a. Thumbnail FIRST (preserve fast preview swap -- 2s vs 30s)
    log::debug!("Generating thumbnail first for fast preview: {}", filename);
    let (thumb_oid_result, thumb_linked) = match regenerate_still(
        "thumb",
        &|tmp| ffmpeg.generate_thumbnail(source_file, tmp, registry, cancel_flag),
        temp_dir, &output_thumb, objects, filename,
    ) {
        Ok(pair) => pair,
        Err(_) => {
            return VideoConversionOutcome::failed("Cancelled".to_string());
        }
    };

    // 3b. The video's bytes. Every video passes through here — `plan_video_encode`
    // decides inside `convert_to_mp4_with_config` whether that means a re-encode
    // or the source bytes unchanged, and either way the output is this worker's.
    let temp_mp4 = temp_dir.join(format!("{}-{}.mp4", filename, uuid::Uuid::new_v4()));
    let conversion_result = ffmpeg.convert_to_mp4_with_config(
        source_file,
        &temp_mp4,
        compression_config,
        mp4_progress.as_ref().map(|f| f as &dyn Fn(f64)),
        registry,
        cancel_flag,
    );

    let mut kept_original = false;
    match conversion_result {
        Ok(crate::build::media::ffmpeg::EncodingResult::Encoded { size_bytes }) => {
            let size_mb = size_bytes as f64 / 1024.0 / 1024.0;
            log::info!("Converted ({:.1} MB): {}", size_mb, filename);
        }
        Ok(crate::build::media::ffmpeg::EncodingResult::KeptOriginal) => {
            kept_original = true;
        }
        Err(ref e) if e == "Cancelled" => {
            // allow:unlink an encode temp this call wrote under cache/tmp
            let _ = fs::remove_file(&temp_mp4);
            return VideoConversionOutcome::failed("Cancelled".to_string());
        }
        Err(e) => {
            // allow:unlink an encode temp this call wrote under cache/tmp
            let _ = fs::remove_file(&temp_mp4);
            return VideoConversionOutcome::failed(e);
        }
    }

    let staged = if kept_original {
        // The source already is its web file: store the ORIGINAL as its own
        // transform output. The seal/registry flow and future cache hits are
        // then identical to a real encode — rebuilds link the original
        // without re-probing.
        stage_mp4(objects, objects.store_source_file(source_file), &output_mp4)
    } else {
        // 3c. Validate converted MP4 via ffprobe before storing in CAS
        if !ffmpeg.validate_encoded_video(&temp_mp4).unwrap_or(false) {
            log::info!("Converted video failed validation, not storing: {}", filename);
            // allow:unlink an encode temp this call wrote under cache/tmp
            let _ = fs::remove_file(&temp_mp4);
            return VideoConversionOutcome::failed(format!("Validation failed for {}", filename));
        }

        stage_mp4(objects, objects.store_file(&temp_mp4), &output_mp4)
    };
    // allow:unlink an encode temp this call wrote under cache/tmp
    let _ = fs::remove_file(&temp_mp4);
    let mp4_oid_result = match staged {
        Ok(oid) => Some(oid),
        Err(e) => {
            return VideoConversionOutcome::failed(format!("could not stage {}: {}", filename, e))
        }
    };

    // Step 4: Write transform record (if we have at least one output).
    // `stored_entry` is the one hoisted above Step 2.
    let entries: Vec<_> = [
        mp4_oid_result
            .as_ref()
            .map(|oid| ("video/mp4".to_string(), stored_entry(oid, mp4_params, !kept_original))),
        thumb_oid_result
            .as_ref()
            .map(|oid| ("video/thumbnail".to_string(), stored_entry(oid, thumb_params, false))),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !entries.is_empty() {
        record_transforms(transforms, source_oid, source_file, entries);
    }

    VideoConversionOutcome {
        mp4_from: if kept_original { Mp4From::Nothing } else { Mp4From::Encoded },
        error: None,
        thumb_linked,
        mp4_oid: mp4_oid_result,
        // As above: a stored-but-unlinked thumbnail has no bytes at the URL
        // `thumb_linked` says nothing shipped for, so it gets no oid.
        thumb_oid: if thumb_linked { thumb_oid_result } else { None },
        hls_entries,
        hero_poster_oid,
    }
}

/// Resolve the content hash for a VIDEO source file, using HashIndex as a cache.
///
/// Matches by (size, whole-second mtime) only — the rule video keeps on purpose, see
/// [`HashIndex::lookup_whole_second`]; images take [`HashIndex::resolve`]. On a miss,
/// hashes the file via `ObjectStore::hash_file()` and updates the index.
pub(crate) fn resolve_source_hash(
    source_file: &Path,
    relative_path: &str,
    hash_index: &mut crate::build::cache::HashIndex,
) -> Result<String, String> {
    use crate::build::cache::ObjectStore;

    let meta = fs::metadata(source_file)
        .map_err(|e| format!("Failed to stat {}: {}", source_file.display(), e))?;
    let size = meta.len();
    let mtime = meta.modified()
        .map_err(|e| format!("Failed to get mtime for {}: {}", source_file.display(), e))?
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Check HashIndex cache: if (size, mtime) match, use cached hash
    if let Some(cached_hash) = hash_index.lookup_whole_second(relative_path, size, mtime) {
        return Ok(cached_hash.to_string());
    }

    // Cache miss: hash the file and update index
    let hash = ObjectStore::hash_file(source_file)?;
    hash_index.update_whole_second(relative_path.to_string(), size, mtime, hash.clone());
    Ok(hash)
}

// ---------------------------------------------------------------------------
// What happened to one video
// ---------------------------------------------------------------------------

/// What the rest of the build calls a file the video worker put on disk: the
/// `.mp4` and the HLS ladder's members are `Video`, the 800-pixel thumbnail
/// `Thumbnail`, a hero's full-size still `HeroPoster`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeliveryKind {
    Video,
    Thumbnail,
    /// The full-size poster a hero names (`<stem>.poster.jpg`).
    HeroPoster,
}

impl DeliveryKind {
    /// The `AssetReady` asset_type the preview's iframe bridge swaps on.
    fn asset_type(self) -> &'static str {
        match self {
            Self::Video => "video",
            // A poster that settles re-renders the pages, like a thumbnail:
            // that render is what lets a hero start naming it.
            Self::Thumbnail | Self::HeroPoster => "thumbnail",
        }
    }

    /// Whether the asset registry tracks this URL. Videos yes: `blocking.rs`
    /// promises the `.mp4` with `set_pending`, and the ladder's rungs — whose
    /// count is known only after the encode, so never promised at render time —
    /// are registered late by the `set_ready` here. The thumbnail is tracked by
    /// neither; marking it ready would invent an entry nobody looks up. The hero
    /// poster is the exception: a hero asks the registry whether the file
    /// exists before it names it.
    fn registry_tracked(self) -> bool {
        matches!(self, Self::Video | Self::HeroPoster)
    }
}

/// A URL whose bytes are on disk under `staging_dir`.
struct Delivery {
    url: String,
    kind: DeliveryKind,
    /// The CAS oid backing these exact bytes, when the caller already knows
    /// one — `None` for the raw fallback copy (`shipped_original`, no CAS
    /// interaction at all) and for a `Delivery` this file cannot yet name an
    /// oid for. Threaded through to `EmitMessage::File.oid` so `ship_phase`
    /// can read the immutable blob instead of the mutable stage path.
    oid: Option<String>,
}

/// What the conversion loop decided about one video.
///
/// Every arm of the per-item body returns one of these instead of running its
/// own teardown, so the census push, the `AssetReady` emit and the registry
/// `set_ready` happen in exactly ONE place and a new exit arm cannot skip a
/// step, as the fallback arms once skipped the census push and had
/// `remove_stale_files` delete the bytes they had just staged.
enum ItemStep {
    /// Handled. `delivered` names every URL now on disk (empty when nothing
    /// shipped) and `advisories` is what to tell the user about this video.
    /// `encoded` is true only when this run actually produced the video's
    /// bytes — it gates the media child Job (FIX 1b).
    Handled {
        delivered: Vec<Delivery>,
        advisories: Vec<Advisory>,
        encoded: bool,
        /// The rendition key of what `delivered` was encoded as; `None` for a
        /// shipped original, which is the source's own bytes.
        derived: Option<String>,
    },
    /// A newer dispatch owns this vault now. Release the remaining budget and
    /// leave `videos_converted` alone: the receipt counter belongs to the fresh
    /// epoch, and storing ours would clobber a count that is still growing.
    Superseded,
    /// The user cancelled. Release the remaining budget and publish the count
    /// reached so far.
    Cancelled,
    /// Its encodes are in the cloud, their download asked for: the video
    /// comes round again after every local one.
    Deferred,
}

impl ItemStep {
    /// Ship the source bytes unchanged at the video's own output URL, with the
    /// advisory explaining why, if there is one to give.
    ///
    /// The one owner of the fallback that three arms spell out (no FFmpeg, a
    /// failed hash, a failed encode). Each copy wrote the original to the SOURCE path — `videos/clip.mov` —
    /// while announcing `to_mp4`'s `videos/clip.mp4`, so a published site
    /// referenced a file that existed nowhere; preview hid it, because
    /// `set_source_passthrough` serves the original at the `.mp4` URL there.
    /// A failed copy delivers nothing, rather than promising a URL for bytes
    /// that never landed — and says so in an advisory of its own. `encoded` is
    /// false by construction: no new bytes means no media child Job (FIX 1b).
    ///
    /// A failed copy also retracts the `.mp4` promise via `set_failed`. The key
    /// `blocking.rs`'s `set_pending` registered would otherwise stay `Pending`,
    /// and the publish promise gate this arm feeds
    /// (`link_audit::dead_links_among_promises`) has no override, so the
    /// folder's publish would be blocked indefinitely. `services` is only
    /// needed for this registry write; every other outcome here (delivered
    /// bytes, or none at all) still flows through the caller's one
    /// `record_deliveries` call.
    fn shipped_original(
        services: &BuildServices,
        root: &Path,
        source_file: &Path,
        staging_dir: &Path,
        mapped_source: &str,
        item: &str,
        advisory: Option<Advisory>,
    ) -> Self {
        if crate::build::outcome::not_yet(root, source_file) {
            return Self::awaiting_cloud();
        }
        let url = moss_core::asset_paths::to_mp4(mapped_source);
        let mut advisories: Vec<Advisory> = advisory.into_iter().collect();
        let delivered = match crate::build::io_utils::copy_output(source_file, &staging_dir.join(&url)) {
            // A raw fs copy of the source, not a CAS write — no oid to offer.
            Ok(()) => vec![Delivery { url, kind: DeliveryKind::Video, oid: None }],
            Err(e) => match crate::build::outcome::classify_unreadable(root, source_file, e) {
                crate::build::outcome::Unreadable::NotYet => return Self::awaiting_cloud(),
                crate::build::outcome::Unreadable::Broken(io) => {
                    let e = format!("Failed to copy video: {}", io);
                    log::info!("Fallback copy failed for {}: {}", mapped_source, e);
                    // The caller's advisory says why moss could not OPTIMIZE the
                    // video; only this arm knows the worse fact, that the page has
                    // no video at all. `item`, not `mapped_source`: the advisory
                    // names the SOURCE file, and a `url:` override can make those
                    // two paths diverge (mapped_source is the OUTPUT's page-tree
                    // path, which need not exist anywhere on disk).
                    advisories.push(Advisory::blocking_file(
                        item,
                        crate::infra::app_advisory::fmt("video_not_published", &[("err", &e)]),
                    ));
                    // Terminal: this key leaves `pending_keys()` so the promise
                    // gate stops refusing this folder's publish over a video that
                    // will never arrive (a permanently failed encode already
                    // takes this same exit through `set_failed`).
                    if let Some(ref registry) = services.assets {
                        if let Some(failure) = crate::types::assets::Failure::unreadable("Failed to copy video", crate::build::outcome::Unreadable::Broken(io)) {
                            registry.set_failed(url, failure);
                        }
                    }
                    Vec::new()
                }
            },
        };
        Self::Handled { delivered, advisories, encoded: false, derived: None }
    }

    /// Still in the cloud: nothing shipped and the promise left Pending, because
    /// the rebuild that the file's arrival triggers runs this item again.
    fn awaiting_cloud() -> Self {
        Self::Handled { delivered: Vec::new(), advisories: Vec::new(), encoded: false, derived: None }
    }

    /// Nothing shipped, but the user should hear why.
    fn advise(advisory: Advisory) -> Self {
        Self::Handled { delivered: Vec::new(), advisories: vec![advisory], encoded: false, derived: None }
    }
}

/// Which ending an abandoned item had. The waits inside the item body share
/// one predicate for "stop"; only the cancel flag tells a cancel from a newer
/// epoch. Naming it here is what stops the LAST item's abandonment from being
/// reported as a completed run — there is no next iteration to notice it.
fn abandonment(cancelled: bool) -> ItemStep {
    if cancelled {
        ItemStep::Cancelled
    } else {
        ItemStep::Superseded
    }
}

/// One `Delivery` per HLS file `produce_ladder` actually linked for this
/// item, straight from `hls_entries` — the authoritative census, not
/// reconstructed from the rung table. A silent source's `hls_entries` is
/// already narrower than `asset_paths::hls_members(rungs)` would assume
/// (see `hls::ladder_members`), and zipping the full table's names against
/// it by lookup would deliver phantom entries — a URL for the audio-group
/// files nothing on disk backs, reported `AssetReady` anyway — for every
/// name `hls_entries` has no oid for.
fn hls_deliveries(mapped_source: &str, hls_entries: &[(String, String)]) -> Vec<Delivery> {
    use moss_core::asset_paths;
    let hls_dir = asset_paths::to_hls_dir(mapped_source);
    hls_entries
        .iter()
        .map(|(name, oid)| Delivery { url: format!("{hls_dir}/{name}"), kind: DeliveryKind::Video, oid: Some(oid.clone()) })
        .collect()
}

/// Record one item's deliveries: the census the manifest reads, the live
/// `AssetReady` the preview swaps on, and the registry promise the URL was made
/// under. The census is why this is one function — bytes staged without being
/// registered here fall outside `video_outputs`, and `remove_stale_files`
/// deletes anything in the output tree that no bucket claims.
fn record_deliveries(
    services: &BuildServices,
    produced: &mut Vec<(String, Option<String>)>,
    delivered: Vec<Delivery>,
) {
    for Delivery { url, kind, oid } in delivered {
        produced.push((url.clone(), oid));
        services.reporter.report(&PipelineEvent::AssetReady {
            path: url.clone(),
            asset_type: kind.asset_type().to_string(),
        });
        if kind.registry_tracked() {
            if let Some(ref registry) = services.assets {
                registry.set_ready(url);
            }
        }
    }
}

/// The run's one completion tail: register the census, print the CLI summary,
/// mint the media child Job, emit the completion event and publish the receipt
/// count.
///
/// Reached by every path that finishes the run, the FFmpeg-unavailable exit
/// included — that exit used to carry its own copy of four of these five steps
/// and skip the census, leaving the originals it copied unclaimed by any
/// manifest bucket. `converted_count` gates the media Job — videos this run actually re-encoded.
fn finish_run(
    services: &BuildServices,
    ctx: &BackgroundContext,
    tx: &Option<mpsc::Sender<EmitMessage>>,
    produced_video_paths: &[(String, Option<String>)],
    derived_paths: Vec<(String, String)>,
    objects: &crate::build::cache::ObjectStore,
    advisories: Vec<Advisory>,
    converted_count: u32,
) {
    let total = ctx.video_items.len() as u32;
    emit_video_outputs_via_channel(Path::new(&ctx.source_path), tx, produced_video_paths, &ctx.staging_dir, objects, services.assets.as_deref(),
        &MossPaths::from_moss_dir(ctx.moss_dir.clone()).cache_video_output_hash_memo());
    super::output_emit::send_derivations(tx, derived_paths);

    // CLI stderr summary (headless only)
    if services.reporter.is_terminal() {
        if advisories.is_empty() {
            crate::cli_eprintln!("Video conversion complete ({} videos)", total);
        } else {
            crate::cli_eprintln!("Video conversion complete ({} videos, {} advisories)", total, advisories.len());
            for a in &advisories {
                match &a.item {
                    Some(f) => crate::cli_eprintln!("  Advisory: {}: {}", f, a.what),
                    None => crate::cli_eprintln!("  Advisory: {}", a.what),
                }
                if let Some(hint) = a.action.cli_hint() {
                    crate::cli_eprintln!("    {}", hint);
                }
            }
        }
    }

    // Dual-emit: legacy BackgroundProgress + a media child Job
    // under the Build parent. Gated on REAL work: a content-only rebuild
    // cache-skips every video → `converted_count == 0` + no advisories → no Job.
    spawn_media_child_job(services, "videos", converted_count, advisories.clone());
    // Final completion (discarded on a headless build)
    services.reporter.report(&PipelineEvent::BackgroundProgress {
        task: "videos".to_string(),
        current: total,
        total,
        message: format_progress_message("videos", total, total),
        completed: true,
        advisories,
    });

    // Publish the count for the terminal receipt. Emitting it from here is what
    // this module used to do, and what `BuildTerminalBarrier` now owns — see
    // that type's doc for why a worker that may not run cannot own a receipt.
    services
        .videos_converted
        .store(converted_count, std::sync::atomic::Ordering::Relaxed);
}

/// How one conversion run ended: how many items put bytes on disk, and how many
/// were left behind when a newer dispatch or a cancel stopped it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RunEnd {
    pub delivered: usize,
    pub abandoned: usize,
}

impl RunEnd {
    /// The outcome a detached run's profile record carries.
    pub(crate) fn outcome(&self) -> &'static str {
        if self.abandoned > 0 { "abandoned" } else { "ok" }
    }

    /// `video run #<e> ended: <d> delivered, <a> abandoned — rebuild requested: yes|no`
    pub(crate) fn log(self, epoch: u64, rebuild_requested: bool) {
        log::info!(
            "video run #{} ended: {} delivered, {} abandoned — rebuild requested: {}",
            epoch,
            self.delivered,
            self.abandoned,
            if rebuild_requested { "yes" } else { "no" }
        );
    }
}

/// Video conversion for both GUI and headless modes — one synchronous function,
/// run inside `spawn_blocking`.
///
/// `epoch` selects the mode. GUI passes a live epoch and the loop exits when a
/// newer dispatch bumps it; headless passes 0, so the staleness check `0 != 0`
/// is never true. Every other GUI/headless difference is an `Option` on
/// `BuildServices` that is `None` headlessly — progress events and `AssetReady`
/// are discarded, the cancel flag stays false, the dedup set is empty. Only the
/// stderr lines are gated explicitly, on `reporter.is_terminal()`.
///
/// The loop body decides and returns an [`ItemStep`]; the loop applies it.
/// Nothing inside the body pushes to the census or emits an `AssetReady` of
/// its own — that is what keeps the two from ever getting out of step.
pub(crate) fn run_video_conversion(
    services: &BuildServices,
    ctx: &BackgroundContext,
    epoch: u64,
    tx: Option<mpsc::Sender<EmitMessage>>,
) -> RunEnd {
    let _phase = crate::build::phase::PhaseTrace::start("video_handling");
    use crate::build::media::ffmpeg::FFmpegManager;
    // Uses centralized asset_paths for consistent path derivation
    use moss_core::asset_paths;
    use crate::build::render::resolve_path_with_overrides;

    let is_headless = services.reporter.is_terminal();

    // Extract dir_overrides for file-tree → page-tree mapping.
    // All output paths (staging, canonical, AssetReady events, registry keys)
    // must use mapped paths so they match HTML references.
    let dir_overrides = &ctx.dir_overrides;
    let total = ctx.video_items.len() as u32;
    if total == 0 {
        return RunEnd::default();
    }
    let mut end = RunEnd::default();
    // Every exit, early returns included, takes this run's items out of
    // `running`, so a later dispatch never joins a run that is gone.
    struct RunOwnership<'a>(&'a crate::types::runtime::VideoConversionState, u64);
    impl Drop for RunOwnership<'_> {
        fn drop(&mut self) {
            self.0.end_run(self.1);
        }
    }
    let _ownership = RunOwnership(&services.cancellation, epoch);

    let mut advisories: Vec<Advisory> = vec![];
    // Count of videos this run ACTUALLY converted (ran FFmpeg / produced a fresh
    // mp4). Cache-skipped videos do NOT increment it — so a content-only rebuild
    // on a video site ends with `converted_count == 0`, which (with zero advisories)
    // gates out the media child + parent Jobs (FIX 1b, invariant #6).
    let mut converted_count: u32 = 0;
    // Every output path this run put on disk, paired with the CAS oid backing
    // it when known — the census `video_outputs` is built from. Written only
    // by `record_deliveries`.
    let mut produced_video_paths: Vec<(String, Option<String>)> = Vec::new();
    let mut derived_paths: Vec<(String, String)> = Vec::new();

    // Bridged from `FolderSession::cancel` to an AtomicBool, the signature the
    // ffmpeg progress callback takes. Headless (no session): false forever.
    let local_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Some(s) = services.session.as_ref() {
        s.bridge_to_atomic(local_cancel.clone());
    }
    let is_cancelled = || local_cancel.load(Ordering::SeqCst);

    // CLI stderr output (headless only)
    if is_headless {
        crate::cli_eprintln!("Converting {} video(s)...", total);
        log::info!("Starting headless video conversion for {} video(s)", total);
    }

    // Initial progress toast (discarded on a headless build)
    services.reporter.report(&PipelineEvent::BackgroundProgress {
        task: "videos".to_string(),
        current: 0,
        total,
        message: format_progress_message("videos", 0, total),
        completed: false,
        advisories: vec![],
    });

    // FFmpeg, or the reason there is none — reusing the path from the scan when
    // it has one. Missing is not fatal and is not
    // a separate run: it becomes one advisory plus a per-item outcome, so the
    // originals it ships reach the census through the same owner as every other
    // delivery. They did not, before, and the stale sweep deleted them.
    let ffmpeg = match ctx.ffmpeg_bin_path {
        Some(ref path) => Some(FFmpegManager::from_bin_path(path.clone())),
        None => {
            log::info!("Video conversion skipped: FFmpeg not found during scan");
            // Offer the download only where moss has a source for it.
            let (what, action) =
                if crate::build::assets::binary_resolver::Tool::Ffmpeg.download_available() {
                    (
                        crate::infra::app_advisory::t("ffmpeg_offer"),
                        Action::InApp {
                            op: crate::advisory::AppOp::DownloadTool,
                            args: serde_json::json!({ "tool": "ffmpeg" }),
                            label: crate::infra::app_advisory::t("download_ffmpeg"),
                        },
                    )
                } else {
                    (crate::infra::app_advisory::t("ffmpeg_install"), Action::None)
                };
            advisories.push(Advisory {
                scope: Scope::Environment,
                severity: Severity::NeedsAction,
                item: None,
                what,
                action,
            });
            None
        }
    };

    let project_root = Path::new(&ctx.source_path);

    use crate::build::media::ffmpeg::VideoCompressionConfig;
    let gate = services.derived_work_gate();
    let compression_config = match services.deploy_video_max_size_mb {
        // The plugin host's own per-file limit, so it bounds BOTH files this
        // worker can produce for one video: the progressive MP4 directly, and
        // every HLS rung/audio file `hls_max_file_mb` gates — a host that caps
        // uploads at `mb` rejects an oversized ladder rung exactly as it would
        // an oversized MP4.
        Some(mb) => VideoCompressionConfig { max_size_mb: mb, hls_max_file_mb: mb, ..Default::default() },
        None => VideoCompressionConfig::default(),
    };

    use crate::build::cache::{HashIndex, ObjectStore};
    let vid_paths = MossPaths::from_moss_dir(ctx.moss_dir.clone());
    let objects = ObjectStore::for_video_run(&vid_paths);
    let transforms = crate::build::cache::TransformCache::over(&vid_paths, &objects);
    let mp4_params = compression_config.to_params();
    let thumb_params = serde_json::json!({});

    // Load HashIndex for fast hash lookups (avoids re-reading large video files)
    let hash_index_path = vid_paths.cache_hash_index();
    let mut hash_index = HashIndex::load(&hash_index_path);

    // This run's own scratch: its temps, never another run's
    // or an image batch's. Removed when the run returns.
    let scratch = crate::build::io_utils::ScratchDir::new(&vid_paths.cache_tmp(), &format!("video-{epoch}"));
    let temp_dir = scratch.path().to_path_buf();

    // Local videos first: one whose encodes the cloud still holds waits for
    // its download after every other video is done.
    let work = crate::build::cache::LocalFirst::new(ctx.video_items.len());
    let mut finished = 0u32;
    while let Some(ticket) = work.take() {
        let item = &ctx.video_items[ticket.index];
        let current = finished + 1;
        let filename = Path::new(&item)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "video".to_string());

        // Map source path through dir_overrides for all OUTPUT operations.
        // source_file below still uses the raw filesystem path for READING.
        let source_file = crate::build::scan::path_collision::on_disk(project_root, &item);
        let mapped_source = resolve_path_with_overrides(&item, &dir_overrides);

        // The whole of one video's decision. Every exit is a value, never a
        // `continue` with teardown attached — see `ItemStep`.
        let step: ItemStep = 'item: {
            // Epoch staleness check: if a newer dispatch has started, this task is
            // obsolete. This prevents multiple concurrent FFmpeg processes from
            // piling up when rebuilds trigger during video conversion (common on
            // iCloud Drive folders). In headless mode: epoch=0, current_id()=0, so
            // (0 != 0) is false — no-op.
            let current_epoch = services.cancellation.current_id();
            if current_epoch != epoch {
                log::info!(
                    "[epoch {}] Superseded by epoch {} at video {}/{}, exiting",
                    epoch, current_epoch, current, total
                );
                break 'item ItemStep::Superseded;
            }

            // Check cancellation before each video.
            // In headless mode: cancel_flag stays false — this never triggers.
            if is_cancelled() {
                log::info!("[epoch {}] Video conversion cancelled at {}/{}", epoch, current, total);
                break 'item ItemStep::Cancelled;
            }

            // Update progress toast (discarded on a headless build)
            services.reporter.report(&PipelineEvent::BackgroundProgress {
                task: "videos".to_string(),
                current,
                total,
                message: format_progress_message("videos", current, total),
                completed: false,
                advisories: vec![],
            });

            if !source_file.exists() {
                log::warn!("Video not found: {}", item);
                break 'item ItemStep::advise(Advisory::for_source(
                    Scope::File,
                    Severity::NeedsAction,
                    item,
                    crate::infra::app_advisory::t("not_found"),
                    Action::None,
                ));
            }

            // No encoder: the original bytes ARE the deliverable. Decided here,
            // inside the item body, so this ships through the same owner, census
            // and budget as every other outcome — and so a superseded or
            // cancelled run still stops instead of copying the whole vault.
            let Some(ffmpeg) = ffmpeg.as_ref() else {
                // No advisory: this one is the environment's, pushed once above.
                break 'item ItemStep::shipped_original(
                    services,
                    project_root,
                    &source_file,
                    &ctx.staging_dir,
                    &mapped_source,
                    item,
                    None,
                );
            };

            // iCloud readiness: a source still in the cloud is not waited for. Its
            // download is requested, and the arrival's rebuild through the folder
            // watcher runs this item again; waiting here only serialized every video
            // behind the slowest download. Placed after the fast-path skip so
            // cached-output files never wait.
            if crate::build::outcome::not_yet(project_root, &source_file) {
                break 'item ItemStep::awaiting_cloud();
            }
            let superseded_or_cancelled =
                || services.cancellation.current_id() != epoch || is_cancelled();

            // The asset walk may be hashing this file now, or has: take its oid.
            let shared = ctx.source_oids.resolve(&source_file, item, || resolve_source_hash(&source_file, item, &mut hash_index))
                .map(|(stat, oid)| oid.recorded_in(&mut hash_index, item, &stat, true));
            let source_oid = match shared {
                Ok(oid) => oid,
                Err(e) => {
                    // The read failed, so there is nothing to encode — but the bytes
                    // may still be copyable (a stat/mtime failure is not a read
                    // failure), and shipping them is what every other can't-encode
                    // arm does. Before the outcome model this arm alone shipped
                    // nothing, leaving the page with no video at all.
                    log::info!("Failed to hash video {}: {}", filename, e);
                    break 'item ItemStep::shipped_original(
                        services,
                        project_root,
                        &source_file,
                        &ctx.staging_dir,
                        &mapped_source,
                        item,
                        Some(Advisory::for_source(
                            Scope::File,
                            Severity::NeedsAction,
                            item,
                            crate::infra::app_advisory::t("could_not_read_file"),
                            Action::None,
                        )),
                    );
                }
            };

            // Encodes another machine made and the cloud still holds are
            // downloaded, not made again: an encode is not byte-identical, so a
            // new one would publish every file of the video again. Asked for
            // now, waited for after every local video, before the cores, so a
            // download holds none.
            if ticket.defer_if_cloud_held(&transforms, &source_oid, "video/") {
                break 'item ItemStep::Deferred;
            }
            ticket.fetch(&transforms, &source_oid, "video/", &superseded_or_cancelled);

            // The video's share of the process's encode cores, across dispatch
            // epochs and folders. LOCK ORDER (global, never reversed): cloud
            // gate -> cores -> singleflight -> ffmpeg.
            // - Taken after the cloud check: a source still downloading holds no cores.
            // - Taken BEFORE do_work: a cancelled wait must not flow through
            //   VideoConversionOutcome.error (that path ships a fallback copy).
            // - A singleflight waiter holds its cores while blocked: bounded waste,
            //   no cycle — the leader took its cores before entering do_work and
            //   never takes more.
            let Some(cores) = gate.take_cores(crate::system::folder_session::Encoder::Video, &superseded_or_cancelled) else {
                log::info!("[epoch {}] encode-slot wait cancelled for {}", epoch, filename);
                break 'item abandonment(is_cancelled());
            };
            let item_config = VideoCompressionConfig { encode_threads: cores.count() as u32, ..compression_config.clone() };

            let relative_mp4 = asset_paths::to_mp4(&mapped_source);
            let relative_thumb = asset_paths::to_thumb(&mapped_source);
            let output_mp4 = ctx.staging_dir.join(&relative_mp4);

            // Build progress callback closure for fine-grained encoding updates.
            // Fires in both modes; a headless build's reporter discards.
            let reporter = services.reporter.as_ref();
            let progress_callback = |fraction: f64| {
                let overall_fraction = (finished as f64 + fraction) / total as f64;
                reporter.report(&PipelineEvent::VideoProgress {
                    filename: filename.clone(),
                    current_video: current,
                    total_videos: total,
                    phase: "encoding".to_string(),
                    video_fraction: fraction,
                    overall_fraction,
                });
            };
            // Process registry and cancel flag: always passed. Harmless in
            // headless (registry is empty, cancel_flag stays false).
            let convert = || convert_single_video(
                &ffmpeg, &source_file, &source_oid, &relative_mp4, &relative_thumb,
                &temp_dir, &ctx.staging_dir, &objects, &transforms,
                &item_config, &mp4_params, &thumb_params,
                Some(&*services.processes), Some(&*local_cancel), Some(&progress_callback),
            );

            // Singleflight dedup: if another task is already converting this source_oid,
            // block until it finishes. Only the first caller runs FFmpeg.
            //
            // The error is carried inside VideoConversionOutcome.error so all waiters
            // (shared callers) receive the full error message, not just a silent sentinel.
            let (mut sf_result, was_shared) = services.in_flight_videos.do_work(&source_oid, &convert);

            // The first caller linked its own paths, and another file with the same
            // bytes has other ones: a cache hit now links this item's.
            if was_shared && sf_result.as_ref().is_some_and(|o| o.error.is_none()) {
                if superseded_or_cancelled() {
                    break 'item abandonment(is_cancelled());
                }
                sf_result = Some(convert());
            }

            // Release the encode slot before the fallback-copy / event-emission
            // tail — only the singleflight block needs to hold it.
            drop(cores);

            if was_shared {
                log::debug!("[epoch {}] Video {} shared result from concurrent conversion", epoch, filename);
            }

            let Some(outcome) = sf_result.as_ref().filter(|o| o.error.is_none()) else {
                // An abandoned run outranks failure: the error is an artifact of the
                // cancel or of a newer dispatch taking over, not a defect in the
                // video, and the run is ending either way. Checking only the cancel
                // flag was not enough — `start_new_conversion` is a bare fetch_add
                // and never sets it, so a superseded encode used to fall through to
                // the failure path and write fallback bytes into the staging tree
                // the fresh epoch was already rewriting, with a "shipped without
                // optimizing" advisory for a video being re-encoded right then.
                if superseded_or_cancelled() {
                    log::info!("[epoch {}] Video conversion abandoned during {}", epoch, filename);
                    break 'item abandonment(is_cancelled());
                }
                let err_detail = sf_result
                    .as_ref()
                    .and_then(|o| o.error.as_deref())
                    .unwrap_or("unknown error");
                if is_headless && !was_shared {
                    crate::cli_eprintln!("  [{}/{}] Failed: {} ({})", current, total, filename, err_detail);
                }
                log::error!("Conversion failed for {}: {}", filename, err_detail);
                // Shipped for a shared waiter too: the leader wrote ITS output
                // path, which is a different file when two sources share an oid.
                break 'item ItemStep::shipped_original(
                    services,
                    project_root,
                    &source_file,
                    &ctx.staging_dir,
                    &mapped_source,
                    item,
                    Some(Advisory::for_source(
                        Scope::File,
                        Severity::ShippedDegraded,
                        item,
                        crate::infra::app_advisory::fmt("shipped_without_optimizing", &[("err", err_detail)]),
                        Action::None,
                    )),
                );
            };

            // The thumbnail, the hero poster and the video, then the ladder's rungs. Registered only
            // now, with the files on disk: a <video> advances past a failed
            // <source> only until HAVE_METADATA, after which the chosen resource
            // is final (incident 8690101ac), so the emitter learns about a rung
            // only in a render that follows the one that encoded it. The master playlist
            // marks the stem as laddered; the rest are registered to resolve.
            let mut delivered = vec![Delivery {
                url: relative_mp4.clone(),
                kind: DeliveryKind::Video,
                oid: outcome.mp4_oid.clone(),
            }];
            if outcome.thumb_linked {
                delivered.push(Delivery {
                    url: asset_paths::to_thumb(&mapped_source),
                    kind: DeliveryKind::Thumbnail,
                    oid: outcome.thumb_oid.clone(),
                });
            }
            if outcome.hero_poster_oid.is_some() {
                delivered.push(Delivery {
                    url: asset_paths::to_poster(&mapped_source),
                    kind: DeliveryKind::HeroPoster,
                    oid: outcome.hero_poster_oid.clone(),
                });
            }
            delivered.extend(hls_deliveries(&mapped_source, &outcome.hls_entries));

            if !was_shared && is_headless {
                crate::cli_eprintln!("  [{}/{}] Done: {}", current, total, filename);
                log::info!("[{}/{}] Converted successfully: {}", current, total, filename);
            }

            // Cap-overrun visibility: a video too long for even the bottom
            // rung to fit deliberately exceeds max_size_mb (which may be a
            // deploy-plugin PLATFORM cap). Surface the trade-off instead of letting the user's first signal
            // be a 413 at deploy time. Stat-based so cache-hit rebuilds report it too.
            let cap_bytes = compression_config.max_size_mb as u64 * 1024 * 1024;
            let over_cap = fs::metadata(&output_mp4)
                .ok()
                .map(|m| m.len())
                .filter(|len| *len > cap_bytes);

            if outcome.mp4_from == Mp4From::Cache {
                crate::build::phase::record_count("videos_cache_hit", 1);
            }
            ItemStep::Handled {
                delivered,
                advisories: over_cap
                    .map(|len| Advisory::for_source(
                        Scope::File,
                        Severity::ShippedDegraded,
                        item,
                        crate::infra::app_advisory::fmt(
                            "video_exceeds_size_target",
                            &[
                                ("size", &format!("{:.0}", len as f64 / 1024.0 / 1024.0)),
                                ("cap", &compression_config.max_size_mb.to_string()),
                            ],
                        ),
                        Action::None,
                    ))
                    .into_iter()
                    .collect(),
                encoded: outcome.mp4_from == Mp4From::Encoded,
                derived: Some(rendition_key(&source_oid, &compression_config)),
            }
        };

        match step {
            ItemStep::Deferred => {}
            ItemStep::Handled { delivered, advisories: item_advisories, encoded, derived } => {
                derived_paths.extend(derived.iter().flat_map(|key| delivered.iter().map(move |d| (d.url.clone(), key.clone()))));
                finished += 1;
                let delivered_any = !delivered.is_empty();
                end.delivered += usize::from(delivered_any);
                // A detached run registers nothing itself (its coordinator is
                // gone), so what it put in staging is protected from the sweep
                // until the rebuild it asks for registers it.
                let landed: Vec<String> = if tx.is_none() { delivered.iter().map(|d| d.url.clone()).collect() } else { Vec::new() };
                record_deliveries(services, &mut produced_video_paths, delivered);
                services.cancellation.end_item(item, epoch, landed, delivered_any, derived.is_none() && ffmpeg.is_some(), &item_advisories);
                advisories.extend(item_advisories);
                if encoded {
                    converted_count += 1;
                    crate::build::phase::record_count("videos_converted", 1);
                }
            }
            // Neither abandonment emits the census: this dispatch's coordinator may already be gone,
            // and the next build's carry-forward re-registers the previous
            // build's outputs. The one thing they do not share is the receipt —
            // a superseded run must leave it to the fresh epoch, whose count is
            // still growing, while a cancelled run publishes what it reached.
            abandoned @ (ItemStep::Superseded | ItemStep::Cancelled) => {
                if matches!(abandoned, ItemStep::Cancelled) {
                    services
                        .videos_converted
                        .store(converted_count, std::sync::atomic::Ordering::Relaxed);
                }
                end.abandoned = (total - finished) as usize;
                return end;
            }
        }
    }

    // Save HashIndex so subsequent builds can skip re-hashing unchanged videos.
    // save_merging (not save): the image worker writes the same file concurrently
    // and holds only image entries — a plain overwrite would clobber whichever
    // category was written first. Merge preserves both.
    if let Err(e) = hash_index.save_merging(&hash_index_path) {
        log::info!("Failed to save HashIndex: {}", e);
    }
    if let Err(e) = objects.save_verified_keeping_unchecked() {
        log::info!("Failed to save the verified video blobs: {}", e);
    }

    log::info!("[epoch {}] Video conversion complete ({} videos, {} converted)", epoch, total, converted_count);
    work.report("videos", converted_count as usize);
    // Fold in whatever `dispatch_video_conversions` carried forward for
    // videos it skipped this round (see `BackgroundContext::carried_
    // advisories`) — the terminal tick `finish_run` fires below must speak
    // for the whole item set, not just the subset this run dispatched.
    advisories.extend(ctx.carried_advisories.iter().cloned());
    finish_run(
        services,
        ctx,
        &tx,
        &produced_video_paths,
        derived_paths,
        &objects,
        advisories,
        converted_count,
    );
    end
}

static VIDEO_OUTPUTS: super::output_emit::OutputKind = super::output_emit::OutputKind {
    label: "video",
    what: "staged output",
    bucket: HashBucket::VideoOutputs,
};

/// Send produced video paths to the manifest coordinator, one
/// `HashBucket::VideoOutputs` message each. `blocking_send`, because this runs
/// inside `Spawner::spawn_blocking`. No-op when `paths` is empty.
fn emit_video_outputs_via_channel(
    root: &Path,
    tx: &Option<mpsc::Sender<EmitMessage>>,
    paths: &[(String, Option<String>)],
    staging_dir: &Path,
    objects: &crate::build::cache::ObjectStore,
    registry: Option<&crate::types::assets::AssetRegistry>,
    hash_memo: &Path,
) {
    super::output_emit::OutputEmit {
        kind: &VIDEO_OUTPUTS,
        root,
        tx,
        staging_dir,
        objects,
        suppressed: &std::collections::HashSet::new(),
        registry,
    }
    .run_remembering(paths, hash_memo);
}

/// A SHA-256 over one video's `(path, size, mtime)` plus the compression
/// config. Matching the previous dispatch's fingerprint for THIS path means
/// this one video is unchanged, and — combined with its outputs still being
/// present on disk, checked separately in `dispatch_video_conversions` —
/// there is no reason to re-encode it. The compression params are folded in
/// so a config change (`video_max_size_mb` from a deploy plugin) invalidates
/// every video's fingerprint even when no file moved.
///
/// Per item, not per set (a prerequisite for sealing a build before slow
/// video encodes finish): the old scheme hashed the whole sorted video list
/// into one fingerprint, so any single added/changed/removed video
/// invalidated it and forced a full re-dispatch — cancelling and re-running
/// every OTHER, untouched video too. Same identity scheme as
/// `compute_image_item_fingerprint` (build/media/image.rs), which mirrored
/// this fix for images in turn.
///
/// Returns `None` when the source can't be stat'd (missing / unreadable) —
/// the caller must treat that as "cannot prove unchanged" and dispatch it.
pub(crate) fn compute_video_item_fingerprint(
    source_path: &str,
    item: &str,
    compression_config: &crate::build::media::ffmpeg::VideoCompressionConfig,
) -> Option<String> {
    use sha2::{Digest, Sha256};

    let source = Path::new(source_path).join(item);
    let meta = fs::metadata(&source).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();

    let mut hasher = Sha256::new();
    hasher.update(item.as_bytes());
    hasher.update(b"\0");
    hasher.update(meta.len().to_le_bytes());
    hasher.update(mtime.to_le_bytes());

    // Include compression params so config changes trigger re-dispatch
    let params = compression_config.to_params();
    hasher.update(params.to_string().as_bytes());

    Some(format!("{:x}", hasher.finalize()))
}

/// `published_paths`, narrowed to what's actually staged right now — for a
/// video whose outputs are being registered as ALREADY DELIVERED (skip_paths,
/// carry_forward_paths), not merely reserved for a run in flight.
///
/// Unlike mp4/thumbnail, having no HLS ladder (a narrow source) or a shorter one
/// (a smaller source, or a long one the budget narrowed) is an everyday outcome for a
/// video, not a coherence violation — so unlike `published_paths`, the
/// ladder half is never the full static table. It is
/// `hls::ladder_members_from_master`'s reading of the gate's own references
/// — the master playlist is the one file a bigger, EARLIER ladder's now-
/// dropped rung is never named by, so asking it instead of the directory is
/// what keeps a stale file this video's own ladder no longer owns from ever
/// reaching `emit_video_outputs_via_channel` as if it were current, on top
/// of the presence filter every member (current or not) still has to pass —
/// a gate vouches for what SHOULD be on disk, not for a read that raced a
/// write and lost. `None` (no gate at all — a narrow source, or a ladder
/// mid-encode with nothing to advertise yet) contributes no ladder keys,
/// same as before. The mp4 is never filtered here: every caller confirmed (or
/// just healed) it, so `emit_video_outputs_via_channel` still catches a genuine
/// last-instant loss, the check this file's module doc says never to weaken.
/// The thumbnail is optional like the poster: an original shipped without
/// FFmpeg, or after a failed encode, has neither.
fn present_video_output_keys(mapped: &str, staging: &Path) -> Vec<String> {
    use moss_core::asset_paths;
    let mut keys = vec![asset_paths::to_mp4(mapped)];
    keys.extend([asset_paths::to_thumb(mapped), asset_paths::to_poster(mapped)].into_iter()
        .filter(|key| crate::build::io_utils::output_present(&staging.join(key))));
    let hls_dir = asset_paths::to_hls_dir(mapped);
    if let Some(members) = crate::build::media::hls::ladder_members_from_master(&staging.join(&hls_dir)) {
        keys.extend(
            members
                .into_iter()
                .map(|name| format!("{hls_dir}/{name}"))
                .filter(|key| crate::build::io_utils::output_present(&staging.join(key))),
        );
    }
    keys
}

/// What staging holds for one video's mp4 and thumbnail.
enum StagedVideo {
    /// Both are there; `healed` when the object store had to put one back.
    Present { healed: bool },
    /// At least one is gone and the store has no copy to relink.
    Missing,
    /// A check failed with an error that is not a positive `NotFound`: nothing
    /// is known, so nothing may be dispatched, relinked or registered.
    Unverified(String),
}

/// The object store a dispatch relinks cached video outputs from. The index is
/// read, never saved: `StatOnly` only looks entries up.
struct VideoStore {
    objects: crate::build::cache::ObjectStore,
    transforms: crate::build::cache::TransformCache,
    index: crate::build::cache::HashIndex,
    // Kept whole, not reduced to `to_params()`'s JSON: the HLS heal leg needs
    // `hls_max_file_mb`/`preset` to reconstruct `hls::ladder_params`.
    compression_config: crate::build::media::ffmpeg::VideoCompressionConfig,
}

impl VideoStore {
    fn open(moss_dir: &Path, config: &crate::build::media::ffmpeg::VideoCompressionConfig) -> Self {
        let paths = MossPaths::from_moss_dir(moss_dir.to_path_buf());
        let objects = crate::build::cache::ObjectStore::for_site(&paths);
        Self {
            transforms: crate::build::cache::TransformCache::over(&paths, &objects),
            objects,
            index: crate::build::cache::HashIndex::load(&paths.cache_hash_index()),
            compression_config: config.clone(),
        }
    }

    /// Probe `mp4` and `thumb` in `staging`, relinking from the store whichever
    /// is absent or evicted, then do the same for the HLS ladder at `mapped`'s
    /// `.hls/` directory. A cached video whose output left staging (a sweep,
    /// an eviction) comes back here in milliseconds instead of queueing behind
    /// a real encode and being cancelled with it. `StatOnly`, because this runs
    /// on the render thread; it needs no fingerprint, so it works on the first
    /// build after a relaunch.
    ///
    /// Probed, not stat'd: an output that cannot be checked is neither present
    /// nor missing. Re-encoding it would redo work whose bytes may be fine, and
    /// registering it would claim bytes nobody read.
    ///
    /// The ladder leg runs whenever mp4+thumb end this call present — including
    /// the fast path where both already were, which is the steady-state case a
    /// long encode's staging sweep loses the ladder in (see `heal_ladder`'s own
    /// doc): mp4/thumb never having needed healing is no evidence the ladder
    /// didn't.
    ///
    /// Only the mp4 is required when `original_shipped` (no FFmpeg, or the
    /// encode failed): no thumbnail or poster is cut then, and asking for
    /// outputs that can never exist would queue the video on every build.
    fn stage(&mut self, staging: &Path, source_root: &str, item: &str, mp4: &str, thumb: &str, mapped: &str, original_shipped: bool) -> StagedVideo {
        use crate::build::io_utils::{probe_output, Presence};
        // The poster is probed and healed with the other two so that a video
        // cached before posters existed reads as "missing one output" and is
        // dispatched; `convert_single_video` then cuts it without a re-encode.
        let poster = moss_core::asset_paths::to_poster(mapped);
        let poster = poster.as_str();
        let required: &[&str] = if original_shipped { &[mp4] } else { &[mp4, thumb, poster] };
        let probes: Vec<_> = required.iter().map(|key| probe_output(&staging.join(key), crate::types::content::MODE_FILE)).collect();
        if let Some(Presence::Unverified(e)) = probes.iter().find(|p| matches!(p, Presence::Unverified(_))) {
            return StagedVideo::Unverified(e.to_string());
        }
        let mut healed = false;
        if !probes.iter().all(Presence::is_present) {
            let source_file = Path::new(source_root).join(item);
            let mp4_params = self.compression_config.to_params();
            let thumb_params = serde_json::json!({});
            let poster_params = poster_params();
            let mut missing = false;
            for (key, transform, params) in [
                (mp4, "video/mp4", &mp4_params),
                (thumb, "video/thumbnail", &thumb_params),
                (poster, "video/poster", &poster_params),
            ]
            .into_iter()
            .filter(|(key, ..)| required.contains(key))
            {
                match rematerialize(
                    &self.objects,
                    &self.transforms,
                    params,
                    &self.index,
                    &source_file,
                    item,
                    &staging.join(key),
                    transform,
                ) {
                    HealOutcome::AlreadyPresent { .. } => {}
                    HealOutcome::Healed { .. } => healed = true,
                    HealOutcome::NotCached => missing = true,
                    HealOutcome::Unverified(e) => return StagedVideo::Unverified(e.to_string()),
                }
            }
            if missing {
                return StagedVideo::Missing;
            }
        }
        match self.heal_ladder(staging, source_root, item, mapped) {
            crate::build::media::hls::LadderHeal::Healed => healed = true,
            crate::build::media::hls::LadderHeal::Nothing => {}
            // The record holds ladder keys this no-probe path can't vouch
            // for (legacy form, most likely) — reading mp4+thumb as "this
            // item is fine" would strand the ladder for the rest of the
            // session (the same fingerprint keeps taking the skip branch
            // above without ever calling `heal_ladder` again). Missing sends
            // it to a real dispatch instead, where `produce_ladder`'s own
            // legacy-migration path — which may probe — gets a chance at it.
            crate::build::media::hls::LadderHeal::NeedsDispatch => return StagedVideo::Missing,
        }
        StagedVideo::Present { healed }
    }

    /// The rendition key of `item`'s outputs, when the hash index already
    /// knows its source: this runs on the render thread and never hashes.
    fn rendition_key(&self, source_root: &str, item: &str) -> Option<String> {
        let source_file = Path::new(source_root).join(item);
        crate::build::lifecycle::cas_heal::indexed_hash(&self.index, &source_file, item)
            .map(|oid| rendition_key(&oid, &self.compression_config))
    }

    /// Relink an existing HLS ladder into staging when its gate file
    /// (`<stem>.hls/master.m3u8`, the same file `hls::register_existing_ladders`
    /// reads to decide a ladder is real) is missing — `rematerialize`'s
    /// counterpart for the one output it cannot cover, because a ladder is
    /// several cross-referencing files rather than the one path it relinks.
    ///
    /// A gate that IS there is left alone, same as an mp4/thumb probe finding
    /// the file present: this only ever recovers a ladder the cache already
    /// proved complete, never partially patches one. `LadderHeal::Nothing` —
    /// no cached ladder for `item` at all, or the source oid couldn't be
    /// resolved without hashing (this runs on the render thread and must
    /// never hash a multi-GB source) — leaves the item exactly as
    /// present/absent as its mp4+thumb already said, the same as a genuine
    /// miss: the normal conversion path owns producing a ladder then.
    /// `LadderHeal::NeedsDispatch` is different — see `stage`'s own call
    /// site for why the caller must not treat that one as harmless. Needs no
    /// ffmpeg and no temp directory itself, so a `Nothing`/`Healed` outcome
    /// costs the render thread only a HashIndex lookup and, on a hit, a
    /// handful of `link_to` calls.
    fn heal_ladder(
        &mut self,
        staging: &Path,
        source_root: &str,
        item: &str,
        mapped: &str,
    ) -> crate::build::media::hls::LadderHeal {
        use crate::build::media::hls::LadderHeal;
        use moss_core::asset_paths;
        let ladder_dir = staging.join(asset_paths::to_hls_dir(mapped));
        let gate = ladder_dir.join(asset_paths::HLS_MASTER_NAME);
        if crate::build::io_utils::probe_output(&gate, crate::types::content::MODE_FILE).is_present() {
            return LadderHeal::Nothing;
        }
        let source_file = Path::new(source_root).join(item);
        // Same policy as the mp4/thumb loop above: this runs on the render
        // thread and must never hash a multi-GB source here.
        let Some(source_oid) = crate::build::lifecycle::cas_heal::indexed_hash(&self.index, &source_file, item)
        else {
            return LadderHeal::Nothing;
        };
        match crate::build::media::hls::heal_cached_ladder(&self.transforms, &source_oid, &ladder_dir, &self.compression_config) {
            Ok(outcome) => outcome,
            Err(e) => {
                log::info!("[video] HLS ladder heal failed for {}: {}", item, e);
                LadderHeal::Nothing
            }
        }
    }
}

/// Register the hero posters an earlier pass left in `staging`, so this
/// render's hero markup can name them (a one-shot build's second pass, a warm
/// build, a watch rebuild). Read off disk before the lookup folds the
/// registry into its snapshot, for the same reason `hls::register_existing_ladders`
/// is: the snapshot is built once, and a poster registered after that line is
/// invisible for the rest of the build. Returns how many it found.
pub(crate) fn register_existing_posters(staging: &Path, registry: &crate::types::assets::AssetRegistry) -> usize {
    let mut found = 0;
    for entry in walkdir::WalkDir::new(staging).into_iter().filter_map(Result::ok) {
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(staging) else { continue };
        let url = moss_core::slug::slashed(rel);
        if moss_core::asset_paths::poster_stem(&url).is_none() || !crate::build::io_utils::output_present(path) {
            continue;
        }
        registry.set_pending(url.clone(), None, None);
        registry.set_ready(url);
        found += 1;
    }
    found
}

/// Spawn the video worker — one owner for both the first-build and rebuild
/// paths in `build_inner()`.
///
/// The skip/dispatch decision is made per video, not for the set as a whole:
/// each video's own fingerprint (`compute_video_item_fingerprint`) is compared
/// against the fingerprint recorded when a run last delivered THAT video.
/// A video whose fingerprint matches and whose canonical outputs (mp4 +
/// thumbnail) are still present on disk is carried forward — its output keys are
/// re-registered so seal() doesn't prune them — without ever entering
/// `run_video_conversion`. Only the changed / new / missing-output subset is
/// actually dispatched to the encoder, so one added video no longer cancels
/// and re-runs every other, untouched video (a prerequisite for sealing a
/// build before slow video encodes finish).
pub(crate) fn dispatch_video_conversions(
    services: Option<&BuildServices>,
    mut background_ctx: BackgroundContext,
    tx: Option<mpsc::Sender<EmitMessage>>,
) {
    if background_ctx.video_items.is_empty() {
        // Nothing to convert. This branch used to be the "no videos" seam for the
        // `BuildComplete` event — a seam `pipeline.rs` never reaches, because it
        // only spawns this worker when the site HAS videos. That is the bug
        // `BuildTerminalBarrier` exists to make unrepeatable: a receipt owned by
        // a worker that may not run is not a receipt.
        return;
    }

    if let Some(svc) = services {
        if let Some(spawner) = svc.spawner.clone() {
            // Fingerprint-based skip: only relevant in GUI mode where rebuilds may
            // overlap with in-progress conversions. Headless is called once per
            // invocation, so there's no previous dispatch to compare against.
            let compression_config = match svc.deploy_video_max_size_mb {
                // Mirrors the override arm in `run_video_conversion`: the
                // plugin host's per-file limit bounds both the MP4 and the
                // HLS ladder's own files.
                Some(mb) => crate::build::media::ffmpeg::VideoCompressionConfig {
                    max_size_mb: mb,
                    hls_max_file_mb: mb,
                    ..Default::default()
                },
                None => crate::build::media::ffmpeg::VideoCompressionConfig::default(),
            };

            use crate::build::render::resolve_path_with_overrides;
            use moss_core::asset_paths;
            let dir_overrides = background_ctx.dir_overrides.clone();
            let total_items = background_ctx.video_items.len();

            // Per-item decision. `skip_paths` carries forward the output keys
            // of videos staying put — still re-registered every round, or
            // seal()'s `video_outputs.retain` prunes them as untouched and the
            // stale sweep deletes a physically-present file (the same class of
            // bug 71ee43bc1c fixed for the whole set, now enforced per item).
            // `to_dispatch` is the subset that actually needs the encoder.
            //
            // Neither of these two carries a fresh oid: `store.stage`'s
            // self-heal (below) relinks a cached blob without surfacing which
            // one, and a video that is simply unchanged never calls
            // `convert_single_video` at all this round. Every push pairs its
            // path with `None`; ship-by-OID's fingerprint fallback covers it.
            let mut skip_paths: Vec<(String, Option<String>)> = Vec::new();
            let mut skip_derived: Vec<(String, String)> = Vec::new();
            // Outputs of a video that IS being re-dispatched below, but whose
            // previous mp4/thumbnail are still sitting at that same path (the
            // encode hasn't reached its atomic `link_to` swap yet). Registered
            // as this build's own output too, same as `skip_paths`, so the
            // core seal — which no longer waits for the encode, see below —
            // does not read "not re-emitted this round" as "gone" and let the
            // stale sweep delete a video that is still serving fine.
            let mut carry_forward_paths: Vec<(String, Option<String>)> = Vec::new();
            // (path, fingerprint): what a new run would own if one is spawned.
            let mut to_dispatch: Vec<(String, Option<String>)> = Vec::new();
            // Items a run already spawned is converting from these same bytes.
            let mut joined: Vec<(String, Option<String>)> = Vec::new();
            let mut current_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
            // One summary line per dispatch, never one per video: this runs on
            // every rebuild, and a storm of them is exactly when the log matters.
            let mut carried = 0usize;
            let mut healed = 0usize;
            let mut unverified = 0usize;
            let mut queued_why: Vec<String> = Vec::new();
            // Advisories re-emitted on behalf of a video this dispatch skips
            // (fingerprint matched or healed, output present) — read from
            // `VideoConversionState::item_advisories`, never recomputed. See
            // `BackgroundContext::carried_advisories`.
            let mut carried_advisories: Vec<Advisory> = Vec::new();

            let mut store = VideoStore::open(&background_ctx.moss_dir, &compression_config);

            for item in &background_ctx.video_items {
                current_paths.insert(item.clone());
                let mapped = resolve_path_with_overrides(item, &dir_overrides);
                let mp4 = asset_paths::to_mp4(&mapped);
                let thumb = asset_paths::to_thumb(&mapped);

                // A fingerprint that can't be computed (source unreadable)
                // can't be proven unchanged either — dispatch it rather than
                // risk carrying forward a stale skip.
                let seen_before = svc.cancellation.has_item_fingerprint(item);
                let fingerprint =
                    compute_video_item_fingerprint(&background_ctx.source_path, item, &compression_config);
                let fingerprint_matched = fingerprint
                    .as_deref()
                    .is_some_and(|fp| svc.cancellation.item_fingerprint_matches(item, fp));

                // Join before anything else: the running encode is converting
                // these exact bytes, so superseding it restarts minutes of work
                // for nothing, and healing its outputs would put the dispatcher's
                // link on a target the encode is about to link. Whatever an
                // earlier build left staged is still carried forward.
                if fingerprint.as_deref().is_some_and(|fp| svc.cancellation.is_running(item, fp)) {
                    let staged = |key: &String| {
                        crate::build::io_utils::output_present(&background_ctx.staging_dir.join(key))
                    };
                    if staged(&mp4) && staged(&thumb) {
                        carry_forward_paths.extend(
                            present_video_output_keys(&mapped, &background_ctx.staging_dir)
                                .into_iter()
                                .map(|key| (key, None)),
                        );
                    }
                    joined.push((item.clone(), fingerprint));
                    continue;
                }

                // The output check is the self-heal seam — without it, a
                // previous dispatch killed mid-`link_to` leaves 0-byte stubs
                // in canonical and every subsequent dispatch with a matching
                // fingerprint skips, so the user sees a permanent loader on
                // the affected card. Requiring the files to actually be there
                // is what `run_video_conversion`'s per-video fast path
                // already promises, but the code must check it here too or
                // that fast path never runs.
                // FFmpeg's absence is read now, so installing it queues the video again.
                let original_shipped = background_ctx.ffmpeg_bin_path.is_none() || svc.cancellation.encode_failed(item);
                let (outputs_present, healed_item) = match store.stage(&background_ctx.staging_dir, &background_ctx.source_path, item, &mp4, &thumb, &mapped, original_shipped) {
                    StagedVideo::Present { healed } => (true, healed),
                    StagedVideo::Missing => (false, false),
                    // Both keys reported unverified withholds this generation.
                    StagedVideo::Unverified(detail) => {
                        unverified += 1;
                        if let Some(tx) = &tx {
                            for key in [&mp4, &thumb, &asset_paths::to_poster(&mapped)] {
                                let _ = tx.blocking_send(EmitMessage::Unverified { rel_path: key.clone(), detail: detail.clone() });
                            }
                        }
                        continue;
                    }
                };

                if outputs_present && (fingerprint_matched || healed_item) {
                    if healed_item {
                        healed += 1;
                        // The dispatcher put this source's cached output back itself: no run will vouch for it.
                        fingerprint.iter().for_each(|fp| svc.cancellation.record_item_fingerprint(item, fp));
                    } else {
                        carried += 1;
                    }
                    // The render promised this mp4 as pending and no run will settle it; left pending,
                    // publish waits on its thumbnail, which a video shipped without FFmpeg never gets.
                    if let Some(registry) = &svc.assets { registry.set_ready(mp4.clone()); }
                    // Re-register every key the encode path delivers for this
                    // video so seal() keeps them. `present_video_output_keys`
                    // already narrowed the HLS half to what's actually staged,
                    // so every key here is real — nothing left for a downstream
                    // existence check to have to silently drop.
                    let present = present_video_output_keys(&mapped, &background_ctx.staging_dir);
                    // Only here, not for a carry-forward below: these outputs
                    // were made from the source as it is now.
                    if let Some(key) = store.rendition_key(&background_ctx.source_path, item) {
                        skip_derived.extend(present.iter().map(|path| (path.clone(), key.clone())));
                    }
                    skip_paths.extend(present.into_iter().map(|key| (key, None)));
                    // This video will not re-enter `run_video_conversion` this
                    // round, so it cannot re-raise its own advisory there —
                    // carry forward whatever the fingerprint cache still has
                    // on file for it (moss#1205's partial-dispatch gap).
                    carried_advisories.extend(svc.cancellation.item_advisories(item));
                } else {
                    // `seen_before` is per-process, not the on-disk cache.
                    let why = if fingerprint_matched {
                        "no cached output"
                    } else if seen_before {
                        "changed"
                    } else {
                        "first this session"
                    };
                    if queued_why.len() < 3 {
                        queued_why.push(format!("{item}: {why}"));
                    }
                    // A video with no prior output (first-ever encode) has
                    // nothing to carry forward: it stays absent from this
                    // build's manifest until its own encode finishes and the
                    // follow-up rebuild (triggered below) registers it for
                    // real — never a half-written or stale entry.
                    if outputs_present {
                        carry_forward_paths.extend(
                            present_video_output_keys(&mapped, &background_ctx.staging_dir)
                                .into_iter()
                                .map(|key| (key, None)),
                        );
                    }
                    to_dispatch.push((item.clone(), fingerprint));
                }
            }

            // Drop stored fingerprints for videos no longer in the current
            // set, so a removed-then-re-added video starts fresh rather than
            // replaying a stale match against bytes that may since have
            // changed. Bounds the map to the live video set. A dropped
            // video's own advisory (if it had one) goes with it — see the
            // `to_dispatch.is_empty()` branch below for why that still needs
            // a tick.
            let dropped_advisory = svc.cancellation.retain_item_fingerprints(&current_paths);

            let root = Path::new(&background_ctx.source_path);
            let hash_memo = MossPaths::from_moss_dir(background_ctx.moss_dir.clone()).cache_video_output_hash_memo();
            for paths in [&skip_paths, &carry_forward_paths] {
                emit_video_outputs_via_channel(root, &tx, paths, &background_ctx.staging_dir, &store.objects, svc.assets.as_deref(), &hash_memo);
            }
            super::output_emit::send_derivations(&tx, skip_derived);
            svc.cancellation.forget_landed(
                skip_paths.iter().map(|(p, _)| p).chain(carry_forward_paths.iter().map(|(p, _)| p)),
            );

            crate::build::phase::record_count("videos_cache_hit", carried + healed);
            log::info!(
                "video dispatch: {} items — {} carried, {} healed from CAS, {} joined running encode, \
                 {} unverified, {} queued{}",
                total_items,
                carried,
                healed,
                joined.len(),
                unverified,
                to_dispatch.len(),
                if queued_why.is_empty() { String::new() } else { format!(" (queued: {})", queued_why.join(", ")) }
            );
            // Nothing new: every joined item keeps its run, its epoch and its
            // singleflight entry.
            if to_dispatch.is_empty() {
                // Nothing to dispatch means `run_video_conversion` (the only
                // other place this task's terminal tick fires) never runs
                // this round. That is fine when nothing changed — there is
                // nothing to sweep. But a deletion just dropped a
                // still-recorded advisory (`dropped_advisory`), and with no
                // tick at all the app's advisory store has no way to learn
                // that: fire one directly, carrying whatever advisories
                // survive, so the sweep this task now supports actually runs.
                if dropped_advisory {
                    let total = total_items as u32;
                    spawn_media_child_job(svc, "videos", 0, carried_advisories.clone());
                    svc.reporter.report(&PipelineEvent::BackgroundProgress {
                        task: "videos".to_string(),
                        current: total,
                        total,
                        message: format_progress_message("videos", total, total),
                        completed: true,
                        advisories: carried_advisories,
                    });
                }
                return;
            }

            // Something new does need the encoder, and a new epoch stops the
            // run in flight — so the videos it was still converting, if this
            // build still wants them, ride along into the new run. Only the
            // changed/new/missing-output subset ever enters it; unchanged
            // videos never contend for an encode permit or an iCloud
            // materialization wait behind one slow encode.
            to_dispatch.extend(joined);

            // Bump the epoch so stale tasks exit on their next epoch check — the
            // sole halt signal for a prior epoch, and what keeps concurrent
            // FFmpeg processes from piling up. Clearing singleflight lets the
            // superseded videos be re-dispatched while the old task drains.
            // This clears the WHOLE map: narrowing it to the dispatched subset's
            // source_oids would mean hashing every video up front, which is
            // exactly the multi-GB-file cost per-item fingerprinting avoids.
            svc.in_flight_videos.clear();
            let epoch = svc.cancellation.start_new_conversion();
            svc.cancellation.begin_run(
                epoch,
                to_dispatch.iter().filter_map(|(item, fp)| {
                    // Every name the run may still write, the full ladder included,
                    // so a concurrent sweep never deletes a file that appears
                    // mid-encode. Never registered as delivered: see
                    // `present_video_output_keys`.
                    let outputs = moss_core::asset_paths::published_paths(&resolve_path_with_overrides(item, &dir_overrides));
                    Some((item.clone(), fp.clone()?, outputs))
                }),
            );
            background_ctx.video_items = to_dispatch.into_iter().map(|(item, _)| item).collect();
            background_ctx.carried_advisories = carried_advisories;

            // Held from before the spawn: a wait on `has_ui_bound()` between
            // the spawn and the task starting would otherwise find the folder
            // idle and exit early.
            let total = background_ctx.video_items.len() as u32;
            let converting = svc.session.as_ref().map(|s| s.hold_converting());

            // Field-wise Arc::clone: the same counters, tokens and parent cell,
            // reached from the spawned task. See `BuildServices`'s own doc.
            let services_arc = std::sync::Arc::new(svc.clone());
            log::info!(
                "[epoch {}] Spawning background video conversion for {} videos",
                epoch,
                background_ctx.video_items.len()
            );
            // The core seal must not wait for this encode — PROVIDED someone
            // will notice when it finishes. `tx` is the manifest
            // coordinator's sender; holding it open across a multi-minute
            // encode is what used to block `seal+persist` behind
            // one slow video. Every video this build isn't re-encoding has
            // already registered its output above (skip_paths unchanged,
            // carry_forward_paths mid-re-encode), so dropping `tx` early
            // lets the coordinator close its channel as soon as every OTHER
            // background worker finishes.
            //
            // That only converges, though, if something is watching this
            // folder for the follow-up rebuild the encode asks for below —
            // `ops::watch::worker` (the same lever a file edit already
            // drives, and `trigger_media_settle_rerender` uses for an
            // in-build poster settle). `register_worker`/`ensure_worker`
            // register it at folder-open, before the first build ever runs
            // (`ops/watch.rs`), so this read is reliable on every build
            // including the first. Only a host that supplies a spawner gets
            // this far: a headless build, `moss build --serve --watch`
            // included, has none and takes the synchronous branch below, so
            // its seal waits for the encode. A one-shot `moss build`, `moss publish`, or a plugin
            // install has no such worker and will exit the moment this
            // function returns — there is nobody left to pick up a later
            // "enqueue a rebuild", so a manifest sealed without this video
            // would publish (or simply finish) permanently incomplete. For
            // that case the split does not apply: the seal waits for this
            // encode exactly as it did before this change.
            let folder_path = background_ctx.source_path.clone();
            if crate::ops::watch::worker::get(&folder_path).is_some() {
                drop(tx);
                // The encode outlives this build's cache lease; its own keeps
                // a cache GC off the blobs and records it stores before the
                // run's hash index, which marks them live, is saved.
                let encode_lease = crate::build::lifecycle::detached_cache_lease(&MossPaths::from_moss_dir(
                    background_ctx.moss_dir.clone(),
                ));
                crate::build::phase::record_value("videos_detached", total as usize);
                let profile = MossPaths::from_moss_dir(background_ctx.moss_dir.clone()).profile();
                spawner.spawn_blocking(Box::new(move || {
                    let _converting = converting;
                    let _encode_lease = encode_lease;
                    let end = crate::build::phase::run_detached(profile, || run_video_conversion(&services_arc, &background_ctx, epoch, None), RunEnd::outcome);
                    // Only a run that put bytes on disk has anything for a
                    // rebuild to register. A superseded or cancelled one asking
                    // anyway is what kept the storm going: its rebuild found
                    // the outputs still missing, dispatched again, superseded
                    // the next run, and so on with no user input.
                    let worker = crate::ops::watch::worker::get(&folder_path).filter(|_| end.delivered > 0);
                    end.log(epoch, worker.is_some());
                    if let Some(worker) = worker {
                        worker.enqueue(crate::ops::watch::worker::RebuildRequest::full());
                    }
                }));
            } else {
                spawner.spawn_blocking(Box::new(crate::build::phase::inherit_blocking(move || {
                    let _converting = converting;
                    run_video_conversion(&services_arc, &background_ctx, epoch, tx).log(epoch, false);
                })));
            }
        } else {
            // Headless mode: run synchronously with epoch=0
            let _converting = svc.session.as_ref().map(|s| s.hold_converting());
            log::info!(
                "Running headless video conversion for {} videos",
                background_ctx.video_items.len()
            );
            run_video_conversion(svc, &background_ctx, 0, tx).log(0, false);
        }
    }
}

/// One-time migration: remove the legacy path-keyed video cache that CAS
/// replaced. Only once the CAS objects directory exists, so the old cache is
/// never dropped before its replacement is in place.
pub(crate) fn cleanup_legacy_video_cache(moss_dir: &Path) {
    let paths = MossPaths::from_moss_dir(moss_dir.to_path_buf());
    let legacy_video_cache = paths.cache_videos_legacy();
    if legacy_video_cache.exists() && paths.cache_objects().exists() {
        // allow:unlink the retired .moss/cache/videos tree, not staging
        if let Err(e) = fs::remove_dir_all(&legacy_video_cache) {
            log::info!("Failed to remove legacy video cache: {}", e);
        } else {
            log::info!("Removed legacy path-based video cache (.moss/build.nosync/cache/videos/)");
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #[cfg(unix)]
    #[test]
    fn a_regenerated_mp4_stages_when_its_cached_oid_remains_in_the_cloud() {
        let dir = tempfile::tempdir().unwrap();
        let objects = crate::build::cache::ObjectStore::new(dir.path().join("objects"));
        let encoded = dir.path().join("encoded.mp4");
        std::fs::write(&encoded, b"encoded video bytes").unwrap();
        let store = || objects.store_file(&encoded);
        let oid = super::stage_mp4(&objects, store(), &dir.path().join("first.mp4")).unwrap();
        let blob = objects.blob_path(&oid);
        let _cloud = crate::build::icloud::pretend::evicted_until_replaced(&blob);
        crate::build::cloud_readiness::TEST_DEADLINE.with(|d| d.set(Some(std::time::Duration::from_millis(20))));
        let regenerated = super::stage_mp4(&objects, store(), &dir.path().join("second.mp4"));
        crate::build::cloud_readiness::TEST_DEADLINE.with(|d| d.set(None));
        assert_eq!(regenerated.expect("fresh encoded bytes are sufficient for staging"), oid);
        assert_eq!(std::fs::read(dir.path().join("second.mp4")).unwrap(), b"encoded video bytes");
    }

    #[test]
    fn an_original_kept_as_its_web_file_is_stored_on_this_machine_only() {
        use crate::build::media::ffmpeg::{ffmpeg_or_skip, synthesise, FFmpegManager, VideoCompressionConfig};
        let Some(bin) = ffmpeg_or_skip() else { return };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("clip.mp4");
        synthesise(&bin, &source, "320x240");
        let mp = crate::moss_paths::MossPaths::from_moss_dir(dir.path().join(".moss"));
        let objects = crate::build::cache::ObjectStore::for_site(&mp);
        let transforms = crate::build::cache::TransformCache::for_site(&mp);
        let (staging, temp) = (dir.path().join("stage"), dir.path().join("temp"));
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        let config = VideoCompressionConfig::default();
        let outcome = super::convert_single_video(
            &FFmpegManager::from_bin_path(bin.clone()), &source, "oid-clip", "videos/clip.mp4", "videos/clip.thumb.jpg",
            &temp, &staging, &objects, &transforms, &config, &config.to_params(), &serde_json::json!({}), None, None, None,
        );
        let oid = outcome.mp4_oid.expect("the clip converts");
        assert_eq!(oid, crate::build::cache::ObjectStore::hash_file(&source).unwrap(), "a web-ready mp4 is kept as its web file");
        assert!(crate::build::cache::ObjectStore::new(mp.cache_local_objects()).blob_path(&oid).exists());
        assert!(!objects.blob_path(&oid).exists(), "the original syncs itself; the synced store gets no copy");
    }
    use super::*;

    // ===========================================
    // hls_deliveries: the Delivery census for one item's ladder
    // ===========================================

    /// The defect this guards: reconstructing names from the rung table
    /// (`asset_paths::hls_members(rungs)`) and zipping them against
    /// `hls_entries` by lookup would deliver four phantom audio-group
    /// entries for a silent source, whose `hls_entries` never had them —
    /// `oid: None`, a URL nothing on disk backs, reported `AssetReady`
    /// anyway. Building straight from `hls_entries` cannot produce more
    /// deliveries than files that actually exist.
    #[test]
    fn hls_deliveries_for_a_silent_ladder_has_no_phantom_audio_entries() {
        let hls_entries = vec![
            (moss_core::asset_paths::HLS_MASTER_NAME.to_string(), "oid-master".to_string()),
            ("v0.m3u8".to_string(), "oid-v0-m3u8".to_string()),
            ("v0.m4s".to_string(), "oid-v0-m4s".to_string()),
        ];
        let deliveries = hls_deliveries("videos/quiet.mov", &hls_entries);
        assert_eq!(deliveries.len(), hls_entries.len(), "one Delivery per actually-produced file, no more");
        for d in &deliveries {
            assert!(!d.url.contains("alo") && !d.url.contains("ahi"), "phantom audio delivery: {}", d.url);
            assert_eq!(d.oid.as_deref(), hls_entries.iter().find(|(n, _)| d.url.ends_with(n.as_str())).map(|(_, o)| o.as_str()));
        }
    }

    /// A source with audio keeps every one of its entries, including the
    /// audio-group files — this must not regress while the silent case above
    /// is fixed.
    #[test]
    fn hls_deliveries_for_a_normal_ladder_keeps_audio_entries() {
        let hls_entries = vec![
            (moss_core::asset_paths::HLS_MASTER_NAME.to_string(), "oid-master".to_string()),
            ("v0.m3u8".to_string(), "oid-v0-m3u8".to_string()),
            ("alo.m3u8".to_string(), "oid-alo-m3u8".to_string()),
            ("alo.m4s".to_string(), "oid-alo-m4s".to_string()),
        ];
        let deliveries = hls_deliveries("videos/loud.mov", &hls_entries);
        assert_eq!(deliveries.len(), 4);
        assert!(deliveries.iter().any(|d| d.url.ends_with("alo.m3u8")));
    }

    // ===========================================
    // clear_stale_ladder: the Ok(None) record cleanup
    // ===========================================

    /// A record left over from a build where this source HAD a ladder — its
    /// `video/hls/` keys must be gone after `clear_stale_ladder`, and every
    /// other key (the mp4, the thumbnail) must survive untouched.
    #[test]
    fn clear_stale_ladder_drops_only_the_hls_keys() {
        use crate::build::cache::{ObjectStore, TransformCache, TransformEntry, TransformRecord};

        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("clip.mov");
        std::fs::write(&source, b"source bytes").unwrap();
        let transforms = TransformCache::new(
            dir.path().join("transforms"),
            ObjectStore::new(dir.path().join("objects")),
        );
        let entry = |tag: &str| TransformEntry {
            validation: None,
            oid: format!("oid-{tag}"),
            size: 1,
            params: serde_json::json!({}),
        };
        let source_oid = "oid-collapsed";
        transforms
            .put(&TransformRecord {
                source_oid: source_oid.to_string(),
                source_size: 0,
                transforms: [
                    ("video/mp4".to_string(), entry("mp4")),
                    ("video/thumbnail".to_string(), entry("thumb")),
                    ("video/hls/master.m3u8".to_string(), entry("master")),
                    ("video/hls/v0.m3u8".to_string(), entry("v0")),
                    ("video/hls/v0.m4s".to_string(), entry("v0seg")),
                ]
                .into_iter()
                .collect(),
            }, crate::build::cache::RecordMode::Request)
            .unwrap();

        clear_stale_ladder(&transforms, source_oid, &source);

        let after = transforms.get_with(source_oid, crate::build::cache::RecordMode::Request).expect("the record itself must survive");
        assert!(
            after.transforms.keys().all(|k| !k.starts_with(crate::build::media::hls::HLS_TRANSFORM_PREFIX)),
            "every video/hls/ key must be gone: {:?}",
            after.transforms.keys().collect::<Vec<_>>()
        );
        assert_eq!(after.transforms.len(), 2, "the mp4 and thumbnail entries must survive untouched");
        assert!(after.transforms.contains_key("video/mp4"));
        assert!(after.transforms.contains_key("video/thumbnail"));
    }

    /// `clear_stale_ladder` runs on every `Ok(None)` — every video that was
    /// never wide enough for a ladder in the first place, on every build.
    /// Most sources never had one, so it must not pay a record write when
    /// there is nothing to clear: no record where none existed, and no
    /// rewrite of a record that already carries no `video/hls/` keys.
    #[test]
    fn clear_stale_ladder_is_a_no_op_when_there_is_nothing_to_clear() {
        use crate::build::cache::{ObjectStore, TransformCache, TransformEntry, TransformRecord};

        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("clip.mov");
        std::fs::write(&source, b"source bytes").unwrap();
        let transforms = TransformCache::new(
            dir.path().join("transforms"),
            ObjectStore::new(dir.path().join("objects")),
        );

        // No record at all — a source too narrow for a ladder on its very
        // first build. Must not fabricate one.
        let untouched_oid = "oid-never-had-a-record";
        clear_stale_ladder(&transforms, untouched_oid, &source);
        assert!(
            transforms.get_with(untouched_oid, crate::build::cache::RecordMode::Request).is_none(),
            "a source with no record at all must still have none"
        );

        // A record exists, but carries no video/hls/ keys (mp4 already
        // converted, ladder never attempted) — must come back byte-for-byte
        // the same record, not merely an equivalent one written fresh.
        let mp4_only_oid = "oid-mp4-only";
        let seeded = TransformRecord {
            source_oid: mp4_only_oid.to_string(),
            source_size: 0,
            transforms: [(
                "video/mp4".to_string(),
                TransformEntry { validation: None, oid: "oid-mp4".to_string(), size: 1, params: serde_json::json!({}) },
            )]
            .into_iter()
            .collect(),
        };
        transforms.put(&seeded, crate::build::cache::RecordMode::Request).unwrap();

        clear_stale_ladder(&transforms, mp4_only_oid, &source);

        assert_eq!(
            transforms.get_with(mp4_only_oid, crate::build::cache::RecordMode::Request).expect("the record must still be there"),
            seeded,
            "a record with no video/hls/ keys must come back exactly as seeded"
        );
    }

    // ── Gap #2: untouched video keys survive the seal on dispatch-skip ──

    /// Helper: create a portable TempDir inside the repo's target/test-tmp.
    fn portable_tmpdir() -> tempfile::TempDir {
        let test_tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
            .parent()
            .unwrap()
            .join("target")
            .join("test-tmp");
        std::fs::create_dir_all(&test_tmp).unwrap();
        tempfile::TempDir::new_in(&test_tmp).unwrap()
    }

    // ── Per-item dispatch: one video's fate must not follow its siblings' ──
    //
    // These four tests replace `a_skip_dispatch_keeps_the_hls_ladder_through_
    // stale_cleanup` and `a_matched_fingerprint_with_missing_outputs_is_not_
    // skipped` (both whole-set), which they subsume: the ladder-carry-forward
    // property lives on in test (a) below, and the missing-output self-heal
    // lives on in test (c) — both now proven per item instead of per set.

    /// Shared rig: writes `item`'s bytes into `vault`, stages a full output
    /// set (mp4 + thumbnail, plus an HLS ladder when `ladder` is true) under
    /// `staging` with SENTINEL bytes that are deliberately NOT what a real
    /// encode of `source_bytes` would produce, and primes `svc`'s per-item
    /// fingerprint so a following dispatch with the SAME source bytes takes
    /// the skip branch for `item` alone.
    ///
    /// The sentinel-vs-real-bytes gap is the whole test mechanism below:
    /// every test's `ffmpeg_bin_path` points at a binary that does not
    /// exist, so a DISPATCHED item's mp4 is overwritten by
    /// `ItemStep::shipped_original`'s fallback copy of the CURRENT vault
    /// bytes (same technique as `a_video_that_could_not_even_be_copied_
    /// fails_the_media_job`). A SKIPPED item's mp4 never goes through that
    /// path, so it keeps the sentinel unchanged — the observable, disk-level
    /// proof of "was not re-dispatched" this suite is built on.
    fn stage_and_prime_video(
        svc: &BuildServices,
        vault: &Path,
        staging: &Path,
        item: &str,
        source_bytes: &[u8],
        ladder: bool,
    ) -> Vec<String> {
        use moss_core::asset_paths;

        std::fs::create_dir_all(vault.join(item).parent().unwrap()).unwrap();
        std::fs::write(vault.join(item), source_bytes).unwrap();

        let mut staged = vec![asset_paths::to_mp4(item), asset_paths::to_thumb(item), asset_paths::to_poster(item)];
        let rungs = asset_paths::video_ladder_rungs((640, 360));
        if ladder {
            staged.extend(asset_paths::hls_outputs(item, &rungs));
        }
        let master_key = asset_paths::to_hls_master(item);
        for key in &staged {
            let abs = staging.join(key);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            // The gate needs real, parseable master-playlist bytes — the
            // census reads them for real now, not just their presence — so
            // it alone does not get the sentinel every other file keeps.
            if ladder && *key == master_key {
                std::fs::write(&abs, synthetic_master(&rungs)).unwrap();
            } else {
                std::fs::write(&abs, b"STAGED-SENTINEL").unwrap();
            }
        }

        let fingerprint = compute_video_item_fingerprint(
            &vault.display().to_string(),
            item,
            &crate::build::media::ffmpeg::VideoCompressionConfig::default(),
        )
        .expect("source file exists and is stat-able");
        svc.cancellation.record_item_fingerprint(item, &fingerprint);

        staged
    }

    /// Register `folder`'s rebuild-worker slot for the duration of a test
    /// unless the caller already registered one itself (found via `get`,
    /// reused rather than replaced — replacing would orphan a handle the
    /// caller is holding). Returns the handle and whether this call is the
    /// owner responsible for deregistering it.
    ///
    /// `dispatch_video_conversions` only takes the seal/video split when
    /// `ops::watch::worker::get(folder)` finds a registered worker (see its
    /// doc) — matching the app and `moss build --serve --watch`, both of
    /// which register at folder-open, before the first build. Most of this
    /// suite wants that branch exercised; the one test that deliberately
    /// does NOT (`a_build_with_no_registered_worker_waits_for_the_video_before_sealing`)
    /// skips this helper.
    fn ensure_worker_for_test(folder: &str) -> (std::sync::Arc<crate::ops::watch::worker::WorkerHandle>, bool) {
        match crate::ops::watch::worker::get(folder) {
            Some(existing) => (existing, false),
            None => (crate::ops::watch::worker::register(folder), true),
        }
    }

    /// Run `dispatch_video_conversions` against `video_items` (an ffmpeg
    /// binary that doesn't exist, so any real dispatch takes the
    /// `shipped_original` fallback path) and seal, returning the manifest.
    ///
    /// Registers `vault`'s rebuild-worker slot for the call (see
    /// `ensure_worker_for_test`) so the split applies, then deliberately does
    /// NOT wait for the spawned background conversion to finish — proving
    /// that is the point of the seal/video split this helper exercises.
    /// Wrapped in a bounded timeout rather than a bare `.await`: a regression
    /// that goes back to holding the coordinator's sender open across the
    /// encode must fail this test fast, not hang the suite. Callers that need
    /// to inspect a DISPATCHED video's on-disk result after its encode runs
    /// use `dispatch_with_controlled_spawner` below, which hands back a
    /// spawner the test drives explicitly instead of racing a real one.
    async fn dispatch_and_seal(
        svc: &BuildServices,
        vault: &Path,
        staging: &Path,
        moss_dir: &Path,
        video_items: Vec<String>,
    ) -> crate::build::manifest::SealedManifest {
        use crate::build::coordinator::test_utils;
        use crate::types::content::SiteHashes;
        use crate::types::services::BackgroundContext;

        let folder = vault.display().to_string();
        let (worker, owns_worker) = ensure_worker_for_test(&folder);

        let ctx = BackgroundContext {
            video_items,
            source_path: folder.clone(),
            staging_dir: staging.to_path_buf(),
            moss_dir: moss_dir.to_path_buf(),
            ffmpeg_bin_path: Some(moss_dir.join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        let (tx, rx) = test_utils::build_test_coordinator();
        // `cancellation` is Arc-shared across the clone, so the caller's
        // `svc` observes the same epoch/fingerprint state afterward.
        let svc_for_dispatch = svc.clone();
        // blocking_send requires a non-async thread — as in production, where
        // the dispatcher is called from the blocking render phase.
        tokio::task::spawn_blocking(move || {
            dispatch_video_conversions(Some(&svc_for_dispatch), ctx, Some(tx));
        })
        .await
        .unwrap();
        let sealed = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            test_utils::drain_into_sealed(rx, SiteHashes::default()),
        )
        .await
        .expect(
            "the core seal must not wait for a still-running video encode — \
             it hung instead of closing the coordinator's channel",
        );
        if owns_worker {
            crate::ops::watch::worker::deregister(&folder, &worker);
        }
        sealed
    }

    /// A `Spawner` that CAPTURES `spawn_blocking` closures instead of running
    /// them, so a test can assert on the seal's own state before a deferred
    /// video encode ever runs (the point of the seal/video split), then run
    /// the encode explicitly to observe what changes once it lands — without
    /// racing a real background thread.
    #[derive(Default)]
    struct ControlledSpawner {
        captured: std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>>,
    }

    impl crate::build::ports::spawner::Spawner for ControlledSpawner {
        fn spawn_blocking(&self, task: Box<dyn FnOnce() + Send + 'static>) {
            self.captured.lock().unwrap().push(task);
        }
        fn spawn(&self, _task: crate::build::ports::spawner::Task) -> crate::build::ports::spawner::Joining {
            unimplemented!("the video dispatch path under test never uses the async spawn half")
        }
    }

    impl ControlledSpawner {
        /// Run every captured task, in the order they were queued, and clear
        /// the queue. Simulates "the deferred video encode finishes now".
        fn run_captured(&self) {
            let tasks: Vec<_> = std::mem::take(&mut *self.captured.lock().unwrap());
            for task in tasks {
                task();
            }
        }

        fn captured_count(&self) -> usize {
            self.captured.lock().unwrap().len()
        }
    }

    /// Like `dispatch_and_seal`, but installs a `ControlledSpawner` on `svc`
    /// and hands it back instead of letting the deferred encode run on its
    /// own. The returned manifest is exactly what the core seal produced —
    /// still true to "does not wait" — and the caller decides when (or
    /// whether) to call `.run_captured()` on the spawner to simulate the
    /// encode landing. Also registers `vault`'s rebuild-worker slot (see
    /// `ensure_worker_for_test`) so the split applies.
    async fn dispatch_with_controlled_spawner(
        svc: &mut BuildServices,
        vault: &Path,
        staging: &Path,
        moss_dir: &Path,
        video_items: Vec<String>,
    ) -> (crate::build::manifest::SealedManifest, std::sync::Arc<ControlledSpawner>) {
        let ffmpeg = Some(moss_dir.join("no-such-ffmpeg").display().to_string());
        dispatch_with_ffmpeg(svc, vault, staging, moss_dir, video_items, ffmpeg).await
    }

    /// `dispatch_with_controlled_spawner` with the FFmpeg the scan found, or `None` for none.
    async fn dispatch_with_ffmpeg(
        svc: &mut BuildServices,
        vault: &Path,
        staging: &Path,
        moss_dir: &Path,
        video_items: Vec<String>,
        ffmpeg_bin_path: Option<String>,
    ) -> (crate::build::manifest::SealedManifest, std::sync::Arc<ControlledSpawner>) {
        use crate::build::coordinator::test_utils;
        use crate::types::content::SiteHashes;
        use crate::types::services::BackgroundContext;

        let folder = vault.display().to_string();
        let (worker, owns_worker) = ensure_worker_for_test(&folder);

        let spawner = std::sync::Arc::new(ControlledSpawner::default());
        svc.spawner = Some(spawner.clone());

        let ctx = BackgroundContext {
            video_items,
            source_path: folder.clone(),
            staging_dir: staging.to_path_buf(),
            moss_dir: moss_dir.to_path_buf(),
            ffmpeg_bin_path,
            ..BackgroundContext::for_test()
        };
        let (tx, rx) = test_utils::build_test_coordinator();
        let svc_for_dispatch = svc.clone();
        tokio::task::spawn_blocking(crate::build::phase::inherit_blocking(move || {
            dispatch_video_conversions(Some(&svc_for_dispatch), ctx, Some(tx));
        }))
        .await
        .unwrap();
        let sealed = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            test_utils::drain_into_sealed(rx, SiteHashes::default()),
        )
        .await
        .expect(
            "the core seal must not wait for a still-running video encode — \
             it hung instead of closing the coordinator's channel",
        );
        if owns_worker {
            crate::ops::watch::worker::deregister(&folder, &worker);
        }
        (sealed, spawner)
    }

    /// An encode the build does not wait for finishes after the build's record
    /// is written, so it writes a record of its own; the build's says how many
    /// it left running.
    #[tokio::test]
    async fn a_detached_encode_writes_its_own_profile_record() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(vault.join("videos/new.mov"), b"never encoded").unwrap();
        let mut svc = BuildServices::headless();
        let ((_, spawner), collector) = crate::build::phase::with_collector(
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec!["videos/new.mov".into()]),
        )
        .await;
        assert_eq!(spawner.captured_count(), 1);
        // Off the build's task, as the real spawner runs it.
        std::thread::spawn(move || spawner.run_captured()).join().unwrap();

        let build = collector.lock().unwrap();
        assert!(build.counts.contains(&("videos_detached", 1)), "{:?}", build.counts);
        assert!(!build.phases.iter().any(|p| p.name == "video_handling"), "the encode's time is not the build's");
        let profile = std::fs::read_to_string(MossPaths::from_moss_dir(moss_dir).profile()).unwrap();
        let records: Vec<serde_json::Value> = profile.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(records.len(), 1, "{profile}");
        assert_eq!(records[0]["kind"], "video_encode");
        assert!(records[0]["phases"].as_array().unwrap().iter().any(|p| p["name"] == "video_handling"), "{profile}");
        assert!(records[0]["counts"]["videos_converted"].is_number(), "{profile}");
    }

    /// Put `item`'s source in the vault and its encode in the object store, as
    /// a previous process left them: mp4 and thumbnail blobs, the transform record
    /// under today's compression params, and a saved hash-index entry for the
    /// source's current size and mtime. Staging is left untouched.
    pub(crate) fn seed_cached_video(vault: &Path, moss_dir: &Path, item: &str, mp4: &[u8], poster: &[u8]) {
        seed_cached_video_entries(vault, moss_dir, item, mp4, poster, Some(b"cached hero poster"));
    }

    /// `seed_cached_video`, with the hero poster's cache entry optional: `None`
    /// is a video cached before posters existed.
    pub(crate) fn seed_cached_video_entries(
        vault: &Path,
        moss_dir: &Path,
        item: &str,
        mp4: &[u8],
        poster: &[u8],
        hero_poster: Option<&[u8]>,
    ) {
        use crate::build::cache::{HashIndex, ObjectStore, TransformCache, TransformEntry, TransformRecord};

        let source = vault.join(item);
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        if !source.exists() {
            std::fs::write(&source, format!("source of {item}")).unwrap();
        }
        let paths = MossPaths::from_moss_dir(moss_dir.to_path_buf());
        let objects = ObjectStore::for_site(&paths);
        let transforms = TransformCache::for_site(&paths);
        let source_oid = ObjectStore::hash_file(&source).unwrap();
        let entry = |bytes: &[u8], params: serde_json::Value| TransformEntry {
            validation: None,
            oid: objects.store_bytes(bytes).unwrap(),
            size: bytes.len() as u64,
            params,
        };
        let config = crate::build::media::ffmpeg::VideoCompressionConfig::default();
        transforms
            .put(&TransformRecord {
                source_oid: source_oid.clone(),
                source_size: std::fs::metadata(&source).unwrap().len(),
                transforms: [
                    ("video/mp4".to_string(), entry(mp4, config.to_params())),
                    ("video/thumbnail".to_string(), entry(poster, serde_json::json!({}))),
                ]
                .into_iter()
                .chain(hero_poster.map(|bytes| ("video/poster".to_string(), entry(bytes, poster_params()))))
                .collect(),
            }, crate::build::cache::RecordMode::Request)
            .unwrap();
        let index_path = paths.cache_hash_index();
        let mut index = HashIndex::load(&index_path);
        let meta = std::fs::metadata(&source).unwrap();
        let mtime = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        index.update_whole_second(item.to_string(), meta.len(), mtime, source_oid);
        index.save(&index_path).unwrap();
    }

    /// Like `seed_cached_video`, but the transform record it writes also
    /// carries a complete cached HLS ladder of `rung_count` rungs — every
    /// `video/hls/` key a real encode would have left, each backed by a real
    /// (if inert) CAS blob so `find_cached_output` sees it, under
    /// `hls::ladder_params` for today's default compression config, with
    /// fabricated (but self-consistent) probe facts chosen so recomputing
    /// them against that same config reproduces exactly `rung_count` rungs —
    /// a width narrow enough to cap it there, a duration far under the
    /// per-file budget so nothing narrows it further — so `cached_ladder`/
    /// `heal_cached_ladder`'s no-probe recompute reads the record as a hit.
    /// Staging is left untouched, same as `seed_cached_video`. Returns the
    /// ladder's staging-relative member paths (`<stem>.hls/<name>`, master
    /// first).
    pub(crate) fn seed_cached_video_with_ladder(
        vault: &Path,
        moss_dir: &Path,
        item: &str,
        mp4: &[u8],
        poster: &[u8],
        rung_count: usize,
    ) -> Vec<String> {
        use crate::build::cache::{ObjectStore, TransformCache, TransformEntry};
        use moss_core::asset_paths;

        seed_cached_video(vault, moss_dir, item, mp4, poster);

        let paths = MossPaths::from_moss_dir(moss_dir.to_path_buf());
        let objects = ObjectStore::for_site(&paths);
        let transforms = TransformCache::for_site(&paths);
        let source_oid = ObjectStore::hash_file(&vault.join(item)).unwrap();
        let mut record = transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).expect("seed_cached_video just wrote this record");

        let config = crate::build::media::ffmpeg::VideoCompressionConfig::default();
        assert!((2..=asset_paths::VIDEO_LADDER.len()).contains(&rung_count), "{rung_count} is not a real rung count");
        // A source exactly the size of a table row gets the rows below it and
        // itself: the table's first `rung_count` rows.
        let rungs = &asset_paths::VIDEO_LADDER[..rung_count];
        let source = crate::build::media::ffmpeg::SourceVideo {
            width: asset_paths::VIDEO_LADDER[rung_count - 1].width,
            height: asset_paths::VIDEO_LADDER[rung_count - 1].height,
            sar: 1.0,
            duration_secs: 60.0,
            fps: 30.0,
            total_kbps: None,
            web_playable: false,
            has_audio: true,
        };
        let params = crate::build::media::hls::ladder_params(&config, rungs, &source);
        let master = synthetic_master(rungs);
        for name in asset_paths::hls_members(rungs) {
            // The gate gets REAL, parseable master-playlist bytes —
            // `hls::ladder_members_from_master` reads them for real now, so
            // a sentinel here would seed a "ladder" whose own gate names no
            // members at all. Every other file's bytes are never parsed,
            // only relinked and checked for presence.
            let bytes = if name == moss_core::asset_paths::HLS_MASTER_NAME {
                master.clone()
            } else {
                format!("ladder file {name} for {item}")
            };
            record.transforms.insert(
                format!("video/hls/{name}"),
                TransformEntry {
                    validation: None,
                    oid: objects.store_bytes(bytes.as_bytes()).unwrap(),
                    size: bytes.len() as u64,
                    params: params.clone(),
                },
            );
        }
        transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();

        asset_paths::hls_outputs(item, rungs)
    }

    /// A minimal but real master playlist for `rungs`, parseable by
    /// `hls::ladder_members_from_master` exactly like a real ffmpeg encode's
    /// output — built from the SAME rung data `hls_members`/`audio_groups`
    /// derive their own file list from, so a test fixture built from this
    /// can never name a different file set than the real functions expect
    /// for the same `rungs`. Every test in this module that stages a ladder
    /// without running real ffmpeg (`seed_cached_video_with_ladder` and any
    /// direct staging in this file) needs this for the gate specifically;
    /// every other member's bytes are never parsed.
    pub(crate) fn synthetic_master(rungs: &[moss_core::asset_paths::VideoRung]) -> String {
        use moss_core::asset_paths::audio_groups;
        let mut out = String::from("#EXTM3U\n#EXT-X-VERSION:7\n");
        for group in audio_groups(rungs) {
            out.push_str(&format!(
                "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"{a}\",NAME=\"{a}\",AUTOSELECT=YES,DEFAULT=YES,URI=\"{a}.m3u8\"\n",
                a = group.as_str()
            ));
        }
        for (i, rung) in rungs.iter().enumerate() {
            out.push_str(&format!(
                "#EXT-X-STREAM-INF:BANDWIDTH={},RESOLUTION={}x{},AUDIO=\"{}\"\n",
                u64::from(rung.video_kbps) * 1000,
                rung.width,
                rung.height,
                rung.audio_group().as_str(),
            ));
            out.push_str(&format!("v{i}.m3u8\n"));
        }
        out
    }

    /// Like `seed_cached_video_with_ladder`, but the ladder it seeds is in
    /// one of the two REAL shapes `hls::ladder_params` built before this
    /// crate's rekeying (`hls::LegacyShape` — no `"source"` block, so `hls::
    /// cached_ladder`'s no-probe recompute cannot vouch for it and reads it
    /// as a miss). Exercises the staging heal's own legacy handling without
    /// needing real ffmpeg — `hls::produce_ladder`'s migration path (which
    /// DOES probe, and IS the thing that would actually recover this ladder)
    /// is covered separately, in hls_tests.rs, against real encodes.
    pub(crate) fn seed_cached_video_with_legacy_ladder(
        vault: &Path,
        moss_dir: &Path,
        item: &str,
        mp4: &[u8],
        poster: &[u8],
        shape: crate::build::media::hls::LegacyShape,
        real_master: bool,
    ) -> Vec<String> {
        use crate::build::cache::{ObjectStore, TransformCache, TransformEntry};
        use moss_core::asset_paths;

        seed_cached_video(vault, moss_dir, item, mp4, poster);

        let paths = MossPaths::from_moss_dir(moss_dir.to_path_buf());
        let objects = ObjectStore::for_site(&paths);
        let transforms = TransformCache::for_site(&paths);
        let source_oid = ObjectStore::hash_file(&vault.join(item)).unwrap();
        let mut record = transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).expect("seed_cached_video just wrote this record");

        let config = crate::build::media::ffmpeg::VideoCompressionConfig::default();
        let params = crate::build::media::hls::legacy_form_params(&config, shape);
        let members = asset_paths::hls_members(&asset_paths::VIDEO_LADDER);
        let master = crate::build::media::hls::master_naming(&members);
        for name in &members {
            let bytes = match name.as_str() {
                asset_paths::HLS_MASTER_NAME if real_master => master.clone(),
                _ => format!("legacy ladder file {name} for {item}"),
            };
            record.transforms.insert(
                format!("video/hls/{name}"),
                TransformEntry {
                    validation: None,
                    oid: objects.store_bytes(bytes.as_bytes()).unwrap(),
                    size: bytes.len() as u64,
                    params: params.clone(),
                },
            );
        }
        transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();

        asset_paths::hls_outputs(item, &asset_paths::VIDEO_LADDER)
    }

    /// A cached video whose outputs left staging is relinked from the object
    /// store by the dispatcher itself, never queued for the encoder: queued, it
    /// waits behind whatever real encode is ahead of it and is cancelled with
    /// it, which is how ten cached videos stayed "missing" through a rebuild
    /// storm. The services are fresh (no fingerprint seen), as on the first
    /// build after a relaunch; a video neither cached nor staged still queues.
    #[tokio::test]
    async fn a_cached_video_missing_from_staging_is_relinked_not_encoded() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(&staging).unwrap();
        let mut svc = BuildServices::headless();

        let cached = "videos/cached.mov".to_string();
        let running = "videos/running.mov".to_string();
        let uncached = "videos/new.mov".to_string();
        seed_cached_video(&vault, &moss_dir, &cached, b"cached mp4", b"cached poster");
        seed_cached_video(&vault, &moss_dir, &running, b"running mp4", b"running poster");
        std::fs::write(vault.join(&uncached), b"never encoded").unwrap();
        // An earlier build's run is still converting `running` from these bytes.
        let config = crate::build::media::ffmpeg::VideoCompressionConfig::default();
        let fingerprint = compute_video_item_fingerprint(&vault.display().to_string(), &running, &config).unwrap();
        svc.cancellation.begin_run(svc.cancellation.start_new_conversion(), [(running.clone(), fingerprint, vec![])]);
        let epoch_before = svc.cancellation.current_id();

        let folder = vault.display().to_string();
        let worker = crate::ops::watch::worker::register(&folder);
        let (sealed, spawner) = dispatch_with_controlled_spawner(
            &mut svc,
            &vault,
            &staging,
            &moss_dir,
            vec![running.clone(), cached.clone()],
        )
        .await;

        assert_eq!(spawner.captured_count(), 0, "a cached video must not be sent to the encoder");
        assert_eq!(svc.cancellation.current_id(), epoch_before, "nothing new, so the running run is not superseded");
        assert!(
            !staging.join(asset_paths::to_mp4(&running)).exists(),
            "a video a run is converting is joined, never healed under it"
        );
        assert!(!worker.slot_occupied(), "a relink delivers nothing that needs a follow-up rebuild");
        for (key, bytes) in [
            (asset_paths::to_mp4(&cached), &b"cached mp4"[..]),
            (asset_paths::to_thumb(&cached), &b"cached poster"[..]),
        ] {
            assert_eq!(std::fs::read(staging.join(&key)).unwrap(), bytes, "{key} relinked from the store");
            assert!(sealed.files().contains_key(&key), "{key} registered this build: {:?}", sealed.files());
        }
        let oid = crate::build::cache::ObjectStore::hash_file(&vault.join(&cached)).unwrap();
        assert_eq!(
            sealed.derivations().get(&asset_paths::to_mp4(&cached)),
            Some(&rendition_key(&oid, &config)),
            "a relinked rendition keeps the key a cold build elsewhere would give it"
        );

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![uncached]).await;
        assert_eq!(spawner.captured_count(), 1, "missing and not in the store still queues an encode");
        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// The real incident this fix exists for: a long video's mp4 and thumbnail
    /// are exactly as `a_cached_video_missing_from_staging_is_relinked_not_
    /// encoded` proved they'd be — untouched in staging, needing no heal at
    /// all — but its `.hls/` ladder is gone (a build that outlived a slow
    /// encode had `sweep_staging` remove it against a stale hashes.json).
    /// Before the third leg on `VideoStore::stage`, the "both present" fast
    /// path returned before ever looking at the ladder directory, so this
    /// case relinked mp4/thumbnail and silently dropped the ladder from the
    /// manifest forever. It must instead relink every ladder member from the
    /// object store — no ffmpeg, no re-encode — and register them all.
    #[tokio::test]
    async fn a_cached_videos_ladder_missing_from_staging_is_relinked_not_encoded() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(&staging).unwrap();
        let mut svc = BuildServices::headless();

        let item = "videos/long-1080p.mov".to_string();
        let ladder_paths = seed_cached_video_with_ladder(&vault, &moss_dir, &item, b"real mp4 bytes", b"real poster bytes", 6);

        // Mirror the incident precisely: mp4 and thumbnail are ALREADY staged,
        // never evicted — the fast "both present" branch — while the ladder
        // directory does not exist at all.
        let mp4_key = asset_paths::to_mp4(&item);
        let thumb_key = asset_paths::to_thumb(&item);
        for (key, bytes) in [(&mp4_key, &b"real mp4 bytes"[..]), (&thumb_key, &b"real poster bytes"[..])] {
            let abs = staging.join(key);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            std::fs::write(&abs, bytes).unwrap();
        }
        assert!(!staging.join(asset_paths::to_hls_dir(&item)).exists(), "precondition: no ladder in staging");

        let folder = vault.display().to_string();
        let worker = crate::ops::watch::worker::register(&folder);
        let (sealed, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;

        assert_eq!(
            spawner.captured_count(),
            0,
            "a video with a complete cached ladder must not be sent to the encoder just to recover it"
        );
        assert_eq!(
            std::fs::read(staging.join(&mp4_key)).unwrap(),
            b"real mp4 bytes",
            "mp4 needed no heal and must be left exactly as it was"
        );
        for key in &ladder_paths {
            assert!(staging.join(key).exists(), "{key} was not relinked from the object store");
            assert!(sealed.files().contains_key(key), "{key} not registered this build: {:?}", sealed.files());
        }
        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// The other half of the real incident: a video whose fingerprint hasn't
    /// changed and whose mp4/thumbnail/ladder are ALL already staged takes
    /// `heal_ladder`'s gate-already-there branch, which never touches the
    /// ladder directory. A surplus rung a BIGGER, earlier ladder left beside
    /// it (a tighter per-file budget or a table edit narrowing today's
    /// ladder) used to still get registered as delivered, because
    /// `present_video_output_keys` read the full static rung table filtered
    /// only by presence-on-disk — the surplus file is present, so it passed.
    /// This is the shape the real incident had: staging was already dirty,
    /// and the very next build carried the video forward with no re-encode
    /// and no heal, yet still had to publish only today's ladder.
    #[tokio::test]
    async fn a_carried_forward_video_excludes_a_surplus_rung_left_by_a_bigger_ladder() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(&staging).unwrap();
        let mut svc = BuildServices::headless();

        let item = "videos/clip.mov".to_string();
        let ladder_paths =
            seed_cached_video_with_ladder(&vault, &moss_dir, &item, b"real mp4 bytes", b"real poster bytes", 4);

        // Stage everything today's cache record says the ladder is, exactly
        // as an earlier build already would have. The gate gets REAL master
        // playlist content — the census now reads it, not just its presence.
        let mp4_key = asset_paths::to_mp4(&item);
        let thumb_key = asset_paths::to_thumb(&item);
        std::fs::create_dir_all(staging.join(&mp4_key).parent().unwrap()).unwrap();
        std::fs::write(staging.join(&mp4_key), b"real mp4 bytes").unwrap();
        std::fs::write(staging.join(&thumb_key), b"real poster bytes").unwrap();
        let master_key = asset_paths::to_hls_master(&item);
        for key in &ladder_paths {
            let abs = staging.join(key);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            if *key == master_key {
                std::fs::write(&abs, synthetic_master(&asset_paths::VIDEO_LADDER[..4])).unwrap();
            } else {
                std::fs::write(&abs, format!("ladder file {key}")).unwrap();
            }
        }

        // A bigger, earlier ladder's now-dropped top rung, left exactly
        // where that build's `link_members` put it — real files on disk,
        // just not named by today's master playlist or cache record.
        let hls_dir = asset_paths::to_hls_dir(&item);
        let surplus_playlist = format!("{hls_dir}/v4.m3u8");
        let surplus_segment = format!("{hls_dir}/v4.m4s");
        for key in [&surplus_playlist, &surplus_segment] {
            std::fs::write(staging.join(key), b"stale rung from a bigger ladder").unwrap();
        }
        assert!(!ladder_paths.contains(&surplus_playlist), "sanity: v4 is not part of today's 4-rung ladder");

        // Prime the fingerprint so this dispatch takes the carry-forward
        // branch — nothing changed, nothing needs the encoder, same as any
        // rebuild that is not the first one after a relaunch.
        let config = crate::build::media::ffmpeg::VideoCompressionConfig::default();
        let fingerprint = compute_video_item_fingerprint(&vault.display().to_string(), &item, &config)
            .expect("source file exists and is stat-able");
        svc.cancellation.record_item_fingerprint(&item, &fingerprint);

        let folder = vault.display().to_string();
        let worker = crate::ops::watch::worker::register(&folder);
        let (sealed, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;

        assert_eq!(spawner.captured_count(), 0, "nothing changed and nothing needed healing — no encode owed");
        // Nothing deletes the surplus files here — an active unlink would
        // race a still-draining background encode on the same directory.
        // The census simply never counts them, which is what keeps them out
        // of the manifest; the general staging sweep (gated by its own
        // SweepPermit, comparing THIS build's manifest as "previous" on a
        // later one) is what eventually reclaims the disk space.
        assert!(staging.join(&surplus_playlist).exists(), "sanity: nothing unlinks the surplus file directly");
        assert!(
            !sealed.files().contains_key(&surplus_playlist),
            "a surplus rung must never reach the manifest: {:?}",
            sealed.files().keys().collect::<Vec<_>>()
        );
        assert!(
            !sealed.video_outputs().contains(&surplus_playlist),
            "a surplus rung must never be protected from the stale sweep either: {:?}",
            sealed.video_outputs()
        );
        for key in &ladder_paths {
            assert!(sealed.files().contains_key(key), "{key} must still be registered: {:?}", sealed.files());
        }
        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// A cached ladder this no-probe path cannot vouch for (here a legacy
    /// key whose master names none of its files) must not be read as "this
    /// item is fine" because its mp4/thumbnail healed: the skip branch would
    /// keep the item there for the session with its ladder silently dropped.
    /// It is dispatched for real, where `produce_ladder` can probe and encode.
    #[tokio::test]
    async fn a_ladder_whose_master_names_nothing_is_dispatched_not_silently_dropped() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(&staging).unwrap();
        let mut svc = BuildServices::headless();

        let item = "videos/legacy.mov".to_string();
        seed_cached_video_with_legacy_ladder(
            &vault,
            &moss_dir,
            &item,
            b"legacy-cached mp4",
            b"legacy-cached poster",
            crate::build::media::hls::LegacyShape::WithBudget,
            false,
        );
        assert!(!staging.join(asset_paths::to_hls_dir(&item)).exists(), "precondition: no ladder in staging");
        assert!(!staging.join(asset_paths::to_mp4(&item)).exists(), "precondition: no mp4 in staging either");

        let folder = vault.display().to_string();
        let worker = crate::ops::watch::worker::register(&folder);
        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;

        assert_eq!(
            spawner.captured_count(),
            1,
            "a legacy-form ladder must be dispatched for real, not read as fine because mp4/thumbnail healed"
        );
        // mp4/thumbnail still healed from the object store on this same call —
        // only the ladder's legacy form forced the item into a real dispatch.
        assert!(staging.join(asset_paths::to_mp4(&item)).exists(), "mp4 should still have healed");
        assert!(staging.join(asset_paths::to_thumb(&item)).exists(), "poster should still have healed");
        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// A whole ladder under a legacy key is kept like any other: relinked from
    /// the object store, with no dispatch.
    #[tokio::test]
    async fn a_whole_legacy_form_cached_ladder_is_relinked_without_a_dispatch() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(&staging).unwrap();
        let mut svc = BuildServices::headless();

        let item = "videos/legacy.mov".to_string();
        seed_cached_video_with_legacy_ladder(
            &vault,
            &moss_dir,
            &item,
            b"legacy-cached mp4",
            b"legacy-cached poster",
            crate::build::media::hls::LegacyShape::WithBudget,
            true,
        );
        assert!(!staging.join(asset_paths::to_hls_dir(&item)).exists(), "precondition: no ladder in staging");
        assert!(!staging.join(asset_paths::to_mp4(&item)).exists(), "precondition: no mp4 in staging either");

        let folder = vault.display().to_string();
        let worker = crate::ops::watch::worker::register(&folder);
        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;

        assert_eq!(spawner.captured_count(), 0, "a whole legacy-form ladder is relinked, not dispatched");
        assert!(staging.join(asset_paths::to_hls_master(&item)).exists(), "the ladder's master is back in staging");
        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// `published_paths`' full `VIDEO_LADDER` table is a candidate set, not
    /// a promise every video has every file of the full table — a narrower ladder (fewer
    /// rungs, from a smaller source or the per-file budget) is
    /// an everyday outcome, not damage. The names above a real ladder's own
    /// width must never reach `emit_video_outputs_via_channel`'s existence
    /// check, which logs anything it finds missing as a coherence violation
    /// and would otherwise do that for every one of those names, every build,
    /// for as long as the video exists.
    #[test]
    fn a_shorter_ladder_produces_no_coherence_violation_noise() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let staging = tmp.path().join("stage");
        std::fs::create_dir_all(&staging).unwrap();

        let item = "videos/narrow.mov".to_string();
        let rungs = &asset_paths::VIDEO_LADDER[..4];
        let staged_ladder = asset_paths::hls_outputs(&item, rungs);
        let master_key = asset_paths::to_hls_master(&item);
        for key in [asset_paths::to_mp4(&item), asset_paths::to_thumb(&item), asset_paths::to_poster(&item)]
            .into_iter()
            .chain(staged_ladder.clone())
        {
            let abs = staging.join(&key);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            // The gate gets real, parseable master-playlist bytes — the
            // census reads them for real now, not just their presence.
            if key == master_key {
                std::fs::write(&abs, synthetic_master(rungs)).unwrap();
            } else {
                std::fs::write(&abs, b"STAGED").unwrap();
            }
        }

        let candidates = present_video_output_keys(&item, &staging);
        assert_eq!(
            candidates.len(),
            3 + staged_ladder.len(),
            "candidates must be exactly what's staged (mp4 + posters + the real ladder), not the full 6-rung table"
        );
        for key in &candidates {
            assert!(
                staging.join(key).exists(),
                "{key} is a phantom candidate this ladder never produced — the false coherence violation"
            );
        }

        // Handing these to the real emission path must register every one of
        // them; a candidate silently dropped there is exactly the "staged
        // output missing" log line this test is proving absent.
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        emit_video_outputs_via_channel(
            Path::new(""),
            &Some(tx),
            &candidates.iter().cloned().map(|k| (k, None)).collect::<Vec<_>>(),
            &staging,
            &crate::build::cache::ObjectStore::new(tmp.path().join("cache")),
            None,
            &tmp.path().join("memo.json"),
        );
        let mut registered = 0;
        while let Ok(msg) = rx.try_recv() {
            if matches!(msg, EmitMessage::File { .. }) {
                registered += 1;
            }
        }
        assert_eq!(registered, candidates.len(), "no candidate was silently dropped as a coherence violation");
    }

    /// A video whose source changed is re-dispatched for a real re-encode,
    /// but its EXISTING ladder — encoded from the previous bytes — is still
    /// sitting in staging while the new encode runs. `carry_forward_paths`
    /// must protect the whole thing, ladder included, not just mp4/thumbnail:
    /// otherwise the manifest drops the old ladder's keys the moment a video
    /// changes, and a build that seals before the re-encode finishes (the
    /// whole point of the seal/video split) ships a page whose ladder 404s
    /// until the encode lands.
    #[tokio::test]
    async fn a_re_encoding_videos_existing_ladder_stays_in_the_manifest() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(&staging).unwrap();
        let mut svc = BuildServices::headless();

        let item = "videos/reencoding.mov".to_string();
        std::fs::create_dir_all(vault.join(&item).parent().unwrap()).unwrap();
        std::fs::write(vault.join(&item), b"NEW bytes, different from what the staged ladder was encoded from").unwrap();

        // A previous build's full output set, still in staging from an older
        // version of this source.
        let rungs = &asset_paths::VIDEO_LADDER[..6];
        let mut staged = vec![asset_paths::to_mp4(&item), asset_paths::to_thumb(&item), asset_paths::to_poster(&item)];
        staged.extend(asset_paths::hls_outputs(&item, rungs));
        let master_key = asset_paths::to_hls_master(&item);
        for key in &staged {
            let abs = staging.join(key);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            // The gate gets real, parseable master-playlist bytes — the
            // census reads them for real now, not just their presence.
            if *key == master_key {
                std::fs::write(&abs, synthetic_master(rungs)).unwrap();
            } else {
                std::fs::write(&abs, b"STALE-BUT-STILL-SERVING").unwrap();
            }
        }
        // A fingerprint IS on record (so the dispatch log reads "changed" not
        // "new"), but it cannot match today's bytes — it names no real content.
        svc.cancellation.record_item_fingerprint(&item, "stale-fingerprint-from-a-previous-version");

        let folder = vault.display().to_string();
        let worker = crate::ops::watch::worker::register(&folder);
        let (sealed, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;

        assert_eq!(spawner.captured_count(), 1, "changed bytes must still be sent to the encoder");
        for key in &staged {
            assert!(
                sealed.files().contains_key(key),
                "{key} dropped from the manifest while its video re-encodes: {:?}",
                sealed.files()
            );
        }
        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// Every run and image batch writes its temps in its own scratch directory
    /// and removes only that. A video run used to wipe the shared `cache/tmp`
    /// on entry, taking an image batch's temps — or the temps of the run it
    /// had just joined — mid-write.
    #[tokio::test]
    async fn a_video_run_removes_its_own_scratch_and_no_one_elses() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::write(vault.join("videos/clip.mov"), b"clip bytes").unwrap();
        let cache_tmp = MossPaths::from_moss_dir(moss_dir.clone()).cache_tmp();
        let image_batch = crate::build::io_utils::ScratchDir::new(&cache_tmp, "image");
        let image_temp = image_batch.path().join("photo.webp.tmp");
        std::fs::write(&image_temp, b"an image batch mid-encode").unwrap();

        let svc = std::sync::Arc::new(BuildServices::headless());
        let ctx = std::sync::Arc::new(BackgroundContext {
            video_items: vec!["videos/clip.mov".to_string()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(moss_dir.join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        });
        // One run that finishes, one superseded before its first item.
        for epoch in [svc.cancellation.current_id(), svc.cancellation.current_id() + 7] {
            let (svc, ctx) = (svc.clone(), ctx.clone());
            tokio::task::spawn_blocking(move || run_video_conversion(&svc, &ctx, epoch, None)).await.unwrap();
        }

        assert!(image_temp.exists(), "a video run must not take an image batch's temp");
        let left: Vec<_> = std::fs::read_dir(&cache_tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, vec![image_batch.path().file_name().unwrap().to_owned()], "each run removes its own scratch");
    }

    /// A video the asset walk hashed this build is not read again: the lane takes
    /// the walk's oid and records it in its own index.
    #[tokio::test]
    async fn a_video_the_walk_hashed_this_build_is_not_read_again() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::write(vault.join("videos/clip.mp4"), b"clip bytes").unwrap();
        let stat = crate::build::stat::FileStat::of(&std::fs::metadata(vault.join("videos/clip.mp4")).unwrap());
        let ctx = BackgroundContext {
            video_items: vec!["videos/clip.mp4".to_string()],
            source_path: vault.display().to_string(),
            staging_dir: tmp.path().join("stage"),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(moss_dir.join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        ctx.source_oids.resolve_at("videos/clip.mp4", &stat, || Ok("oid-from-the-walk".into())).unwrap();

        let svc = BuildServices::headless();
        let epoch = svc.cancellation.current_id();
        tokio::task::spawn_blocking(move || run_video_conversion(&svc, &ctx, epoch, None)).await.unwrap();

        let index = crate::build::cache::HashIndex::load(&MossPaths::from_moss_dir(moss_dir).cache_hash_index());
        assert_eq!(index.lookup_whole_second("videos/clip.mp4", stat.size, stat.mtime), Some("oid-from-the-walk"));
    }

    /// A run that ends having delivered nothing asks for no rebuild. Asking
    /// anyway was the storm's engine: the rebuild found the outputs still
    /// missing, dispatched again, superseded the next run, and that run's end
    /// asked again — with no user input, for as long as the encode took.
    #[tokio::test]
    async fn a_run_superseded_before_it_delivers_requests_no_rebuild() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::write(vault.join("videos/clip.mov"), b"clip bytes").unwrap();
        let mut svc = BuildServices::headless();

        let folder = vault.display().to_string();
        let worker = crate::ops::watch::worker::register(&folder);
        let (_, spawner) = dispatch_with_controlled_spawner(
            &mut svc,
            &vault,
            &staging,
            &moss_dir,
            vec!["videos/clip.mov".to_string()],
        )
        .await;
        assert_eq!(spawner.captured_count(), 1);

        // A newer dispatch lands before this run reaches its first video.
        svc.cancellation.start_new_conversion();
        tokio::task::spawn_blocking(move || spawner.run_captured()).await.unwrap();

        assert!(!worker.slot_occupied(), "a run that delivered nothing must not enqueue a rebuild");
        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// A dispatch that records the video's fingerprint has vouched for a source its
    /// run may never deliver. A run the user cancelled before it reached the video
    /// leaves the previous version's mp4 and thumbnail in staging, where the next
    /// build's skip check finds them present under a fingerprint that matches — and
    /// carries the old video forward over a source that changed. The fingerprint is
    /// recorded when the run delivers, so that build queues the video again.
    #[tokio::test]
    async fn a_video_changed_under_a_cancelled_run_is_queued_again_by_the_next_build() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let mut svc = BuildServices::headless();
        svc.session = Some(crate::system::folder_session::FolderSession::new(vault.clone()));

        let item = "videos/clip.mov".to_string();
        stage_and_prime_video(&svc, &vault, &staging, &item, b"clip bytes", false);
        std::fs::write(vault.join(&item), b"clip bytes, edited").unwrap();

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
        assert_eq!(spawner.captured_count(), 1, "premise: a video whose source changed is queued");

        // The user cancels before the run reaches the video.
        svc.session.as_ref().unwrap().cancel.cancel();
        tokio::task::spawn_blocking(move || spawner.run_captured()).await.unwrap();
        assert_eq!(
            std::fs::read(staging.join(asset_paths::to_mp4(&item))).unwrap(),
            b"STAGED-SENTINEL",
            "premise: the run that left delivered nothing, so the old video is still staged"
        );

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
        assert_eq!(spawner.captured_count(), 1, "the source changed and nothing ever delivered it: queue it again");
    }

    /// The other half: a run that delivers records the fingerprint it was dispatched under,
    /// so the next build carries the video forward instead of encoding it again. Without an
    /// ffmpeg the run ships the original as the mp4, which is a delivery.
    #[tokio::test]
    async fn a_video_a_run_delivered_is_carried_forward_by_the_next_build() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let mut svc = BuildServices::headless();

        let item = "videos/clip.mov".to_string();
        // Staged and sourced as `stage_and_prime_video` leaves them, but no run has
        // vouched for the source yet.
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::write(vault.join(&item), b"clip bytes").unwrap();
        for key in [asset_paths::to_mp4(&item), asset_paths::to_thumb(&item), asset_paths::to_poster(&item)] {
            std::fs::create_dir_all(staging.join(&key).parent().unwrap()).unwrap();
            std::fs::write(staging.join(&key), b"STAGED-SENTINEL").unwrap();
        }

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
        assert_eq!(spawner.captured_count(), 1, "premise: nothing has delivered this source, so it is queued");
        tokio::task::spawn_blocking(move || spawner.run_captured()).await.unwrap();
        assert_eq!(
            std::fs::read(staging.join(asset_paths::to_mp4(&item))).unwrap(),
            b"clip bytes",
            "premise: the run delivered the source as the mp4"
        );

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
        assert_eq!(spawner.captured_count(), 0, "the run delivered this source: nothing to queue");
    }

    /// With no FFmpeg a run ships the original as the mp4 and makes no thumbnail or
    /// poster, so those two can never be there. The next build carries the mp4 forward,
    /// not queued again, until FFmpeg is installed.
    #[tokio::test]
    async fn a_video_shipped_without_ffmpeg_is_not_queued_again() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let mut svc = BuildServices::headless();

        let item = "assets/clip.MOV".to_string();
        std::fs::create_dir_all(vault.join("assets")).unwrap();
        std::fs::write(vault.join(&item), b"clip bytes").unwrap();

        let (_, spawner) = dispatch_with_ffmpeg(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()], None).await;
        assert_eq!(spawner.captured_count(), 1, "premise: a new video is queued");
        tokio::task::spawn_blocking(move || spawner.run_captured()).await.unwrap();
        assert_eq!(std::fs::read(staging.join(asset_paths::to_mp4(&item))).unwrap(), b"clip bytes");
        assert!(!staging.join(asset_paths::to_thumb(&item)).exists(), "premise: no thumbnail without FFmpeg");

        for build in 2..=3 {
            // Each build promises the mp4 afresh, as the render does; the publish gate
            // waits on a pending video's thumbnail, which no FFmpeg will ever cut.
            let assets = std::sync::Arc::new(crate::types::assets::AssetRegistry::new());
            assets.set_pending(asset_paths::to_mp4(&item), None, None);
            svc.assets = Some(assets.clone());
            let (_, spawner) =
                dispatch_with_ffmpeg(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()], None).await;
            assert_eq!(spawner.captured_count(), 0, "build {build}: the shipped original is carried forward");
            assert!(assets.pending_keys().is_empty(), "build {build}: a carried video is not still pending");
        }
        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
        assert_eq!(spawner.captured_count(), 1, "FFmpeg installed: the video is queued for its encode");
    }

    /// The same with an FFmpeg whose encode fails: the original ships and no thumbnail
    /// or poster is cut, so the next build must not ask for them and queue it again.
    #[tokio::test]
    async fn a_video_shipped_after_a_failed_encode_is_not_queued_again() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let mut svc = BuildServices::headless();

        let item = "assets/clip.MOV".to_string();
        std::fs::create_dir_all(vault.join("assets")).unwrap();
        std::fs::write(vault.join(&item), b"clip bytes").unwrap();

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
        assert_eq!(spawner.captured_count(), 1, "premise: a new video is queued");
        tokio::task::spawn_blocking(move || spawner.run_captured()).await.unwrap();
        assert_eq!(std::fs::read(staging.join(asset_paths::to_mp4(&item))).unwrap(), b"clip bytes");
        assert!(!staging.join(asset_paths::to_thumb(&item)).exists(), "premise: the failed encode cut no thumbnail");

        for build in 2..=3 {
            let (_, spawner) =
                dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
            assert_eq!(spawner.captured_count(), 0, "build {build}: the shipped original is carried forward");
        }
    }

    /// A video that leaves the site loses the fingerprint a run recorded for it: every
    /// dispatch prunes the records to the current set. Kept, it would vouch for the video
    /// when it returns — its outputs are still in staging, its size and second still
    /// match — though nothing watched the file while it was gone, and the store would
    /// hold a record for every video any folder ever had. So a video that left and came
    /// back is queued as the new video it is, and one that stayed is carried forward.
    #[tokio::test]
    async fn a_video_that_left_the_site_and_came_back_is_queued_again_and_one_that_stayed_is_not() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let mut svc = BuildServices::headless();

        let (clip, other) = ("videos/clip.mov".to_string(), "videos/other.mov".to_string());
        stage_and_prime_video(&svc, &vault, &staging, &clip, b"clip bytes", false);
        stage_and_prime_video(&svc, &vault, &staging, &other, b"other bytes", false);

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![other.clone()]).await;
        assert_eq!(spawner.captured_count(), 0, "premise: the video that stayed is unchanged, so nothing is queued");

        let (_, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![clip.clone(), other.clone()]).await;

        assert_eq!(spawner.captured_count(), 1, "the video that came back was carried forward on its old record");
        let queued = svc.cancellation.protected_outputs();
        assert!(queued.contains(&asset_paths::to_mp4(&clip)), "the video that came back is what the run converts");
        assert!(!queued.contains(&asset_paths::to_mp4(&other)), "the video that stayed was queued again");
    }

    /// A staged output that cannot be checked is neither present nor missing.
    /// Dispatching it would re-encode a video whose bytes may be fine, and
    /// carrying it forward would register bytes nobody read — so the dispatch
    /// does neither and reports both keys `Unverified`, which withholds the
    /// generation instead.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_unreadable_staged_video_is_reported_not_dispatched() {
        use moss_core::asset_paths;
        use std::os::unix::fs::PermissionsExt;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let mut svc = BuildServices::headless();

        let item = "videos/clip.mov".to_string();
        stage_and_prime_video(&svc, &vault, &staging, &item, b"clip bytes", false);
        let videos_dir = staging.join("videos");
        std::fs::set_permissions(&videos_dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&videos_dir).is_ok() {
            std::fs::set_permissions(&videos_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            crate::skipped::skipped("this process can read a 0o000 directory (running as root?)");
            return;
        }

        let (sealed, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;
        std::fs::set_permissions(&videos_dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(spawner.captured_count(), 0, "an unverifiable video must not be sent to the encoder");
        assert!(sealed.files().is_empty(), "nothing unread may be registered: {:?}", sealed.files());
        for key in [asset_paths::to_mp4(&item), asset_paths::to_thumb(&item)] {
            assert!(
                sealed.unverified().contains_key(&key),
                "{key} must be reported unverified: {:?}",
                sealed.unverified()
            );
        }
    }

    /// (a) The data-loss guard this whole change exists for: a vault with 3
    /// already-converted videos, adding a 4th, must dispatch ONLY the new
    /// one. Before per-item fingerprinting, adding any one video invalidated
    /// the WHOLE-SET fingerprint and re-dispatched all four; combined with
    /// seal()'s `video_outputs.retain` pruning untouched keys, a round that
    /// dispatches in the background could seal before re-registering the
    /// three untouched videos and the stale sweep would then delete their
    /// physically-present files. Also carries forward the HLS-ladder-survival
    /// property the whole-set predecessor test covered (video #1).
    #[tokio::test]
    async fn a_new_video_only_dispatches_the_new_one_others_survive_seal_and_stale_sweep() {
        use crate::build::media::pipeline::{compute_expected_dirs, remove_stale_dirs, remove_stale_files};
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();

        let item1 = "videos/one.mov".to_string();
        let item2 = "videos/two.mov".to_string();
        let item3 = "videos/three.mov".to_string();
        let item4 = "videos/four.mov".to_string(); // brand new: never staged or primed

        let mut untouched = stage_and_prime_video(&svc, &vault, &staging, &item1, b"one-bytes", true);
        untouched.extend(stage_and_prime_video(&svc, &vault, &staging, &item2, b"two-bytes", false));
        untouched.extend(stage_and_prime_video(&svc, &vault, &staging, &item3, b"three-bytes", false));
        std::fs::write(vault.join(&item4), b"four-bytes").unwrap();

        // The core seal below must not wait for item4's encode — proven by
        // never calling `spawner.run_captured()` until after every stale-
        // sweep assertion has already run against the SEALED view.
        let (sealed, spawner) = dispatch_with_controlled_spawner(
            &mut svc,
            &vault,
            &staging,
            &moss_dir,
            vec![item1.clone(), item2.clone(), item3.clone(), item4.clone()],
        )
        .await;
        assert_eq!(
            spawner.captured_count(),
            1,
            "exactly one deferred encode (item4) must have been dispatched"
        );

        let view = sealed.site_hashes_view();
        remove_stale_files(&staging, view, "test", &crate::build::lifecycle::permit_for_test());
        remove_stale_dirs(&staging, &compute_expected_dirs(view), &crate::build::lifecycle::permit_for_test());

        let master_key = asset_paths::to_hls_master(&item1);
        let master_bytes = synthetic_master(&asset_paths::video_ladder_rungs((640, 360)));
        for key in &untouched {
            let abs = staging.join(key);
            assert!(
                abs.exists(),
                "'{}' (untouched video output) was deleted by the stale sweep after a \
                 sibling video was added — sealed video_outputs: {:?}",
                key,
                view.video_outputs
            );
            // item1's gate was seeded with real playlist bytes (`stage_and_
            // prime_video`'s own carve-out, so the census can read it);
            // every other untouched key, item1's ladder members included,
            // still gets the plain sentinel check.
            let expected: &[u8] = if *key == master_key { master_bytes.as_bytes() } else { b"STAGED-SENTINEL" };
            assert_eq!(
                std::fs::read(&abs).unwrap(),
                expected,
                "'{}' content changed — it was re-dispatched even though its own \
                 fingerprint and outputs were unchanged",
                key
            );
        }

        // item4 has no prior output, so the seal above shipped without it —
        // "current" is usable (every other video survived) even though this
        // one video never finished. Only now does the encode run.
        let new_mp4 = staging.join(asset_paths::to_mp4(&item4));
        assert!(!new_mp4.exists(), "the new video must not exist before its encode runs");
        spawner.run_captured();
        assert_eq!(
            std::fs::read(&new_mp4).unwrap(),
            b"four-bytes",
            "the new video must have been dispatched and produced an mp4 output"
        );
    }

    /// (b) Editing one video's bytes must dispatch only that video.
    #[tokio::test]
    async fn a_changed_videos_bytes_only_dispatches_that_video() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();

        let item1 = "videos/one.mov".to_string();
        let item2 = "videos/two.mov".to_string();

        let staged1 = stage_and_prime_video(&svc, &vault, &staging, &item1, b"one-bytes", false);
        let staged2 = stage_and_prime_video(&svc, &vault, &staging, &item2, b"two-bytes", false);

        // A re-encode, not an add/remove: video #2's SOURCE bytes change.
        std::fs::write(vault.join(&item2), b"two-bytes-CHANGED").unwrap();

        let (sealed, spawner) = dispatch_with_controlled_spawner(
            &mut svc,
            &vault,
            &staging,
            &moss_dir,
            vec![item1.clone(), item2.clone()],
        )
        .await;

        // Video #2's OLD output is still what's on disk — its re-encode
        // hasn't run yet — and the core seal must carry it forward as this
        // build's own output too, exactly like an unchanged video, so a
        // stale sweep run against THIS seal (as the next build's
        // `pipeline::sweep_staging` does, off the `hashes.json` this seal
        // writes) does not delete a video that is still serving fine
        // mid-re-encode.
        let view = sealed.site_hashes_view();
        for key in &staged2 {
            assert!(
                view.video_outputs.contains(key),
                "'{}' (mid-re-encode video's OLD output) must be carried forward into the \
                 core seal — sealed video_outputs: {:?}",
                key,
                view.video_outputs
            );
        }
        use crate::build::media::pipeline::{compute_expected_dirs, remove_stale_dirs, remove_stale_files};
        remove_stale_files(&staging, view, "test", &crate::build::lifecycle::permit_for_test());
        remove_stale_dirs(&staging, &compute_expected_dirs(view), &crate::build::lifecycle::permit_for_test());
        for key in &staged2 {
            assert_eq!(
                std::fs::read(staging.join(key)).unwrap(),
                b"STAGED-SENTINEL",
                "'{}' (mid-re-encode video's OLD output) must survive the seal's stale-cleanup \
                 byte-identically while the new encode is still running",
                key
            );
        }
        for key in &staged1 {
            assert_eq!(
                std::fs::read(staging.join(key)).unwrap(),
                b"STAGED-SENTINEL",
                "'{}' (unchanged video) must not be re-dispatched when a SIBLING video's bytes change",
                key
            );
        }

        // Only now does the deferred encode run.
        spawner.run_captured();
        let mp4_2 = staging.join(asset_paths::to_mp4(&item2));
        assert_eq!(
            std::fs::read(&mp4_2).unwrap(),
            b"two-bytes-CHANGED",
            "the changed video must be re-dispatched and its mp4 must reflect the new bytes"
        );
    }

    /// (c) A missing required output with nothing in the object store to
    /// relink (the 71ee43bc1c gap, now per item) must re-dispatch only the
    /// video whose output vanished.
    #[tokio::test]
    async fn a_missing_output_only_dispatches_that_video() {
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();

        let item1 = "videos/one.mov".to_string();
        let item2 = "videos/two.mov".to_string();

        let staged1 = stage_and_prime_video(&svc, &vault, &staging, &item1, b"one-bytes", false);
        let _staged2 = stage_and_prime_video(&svc, &vault, &staging, &item2, b"two-bytes", false);

        // Video #2's mp4 vanished (a stale sweep / crash artifact) even
        // though its source never changed.
        let mp4_2 = staging.join(asset_paths::to_mp4(&item2));
        std::fs::remove_file(&mp4_2).unwrap();

        let epoch_before = svc.cancellation.current_id();
        let (_sealed, spawner) = dispatch_with_controlled_spawner(
            &mut svc,
            &vault,
            &staging,
            &moss_dir,
            vec![item1.clone(), item2.clone()],
        )
        .await;

        assert!(
            svc.cancellation.current_id() > epoch_before,
            "a video with a matched fingerprint but a missing required output must still re-dispatch"
        );
        for key in &staged1 {
            assert_eq!(
                std::fs::read(staging.join(key)).unwrap(),
                b"STAGED-SENTINEL",
                "'{}' (unaffected video) must not be re-dispatched when a SIBLING video's output is missing",
                key
            );
        }
        spawner.run_captured();
        assert_eq!(
            std::fs::read(&mp4_2).unwrap(),
            b"two-bytes",
            "the missing output must be self-healed (recreated) by the re-dispatch"
        );
    }

    /// (d) Removing a video from the vault must clean only its own outputs;
    /// every other video's outputs survive the seal and the stale sweep.
    #[tokio::test]
    async fn a_removed_video_is_cleaned_others_survive() {
        use crate::build::media::pipeline::{compute_expected_dirs, remove_stale_dirs, remove_stale_files};

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();
        svc.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));

        let item1 = "videos/one.mov".to_string();
        let item2 = "videos/two.mov".to_string();

        let staged1 = stage_and_prime_video(&svc, &vault, &staging, &item1, b"one-bytes", false);
        let staged2 = stage_and_prime_video(&svc, &vault, &staging, &item2, b"two-bytes", false);

        // Video #2 is gone from the vault, and therefore from this build's
        // video_items — dispatch never even sees it.
        std::fs::remove_file(vault.join(&item2)).unwrap();

        let sealed = dispatch_and_seal(&svc, &vault, &staging, &moss_dir, vec![item1.clone()]).await;
        let view = sealed.site_hashes_view();
        remove_stale_files(&staging, view, "test", &crate::build::lifecycle::permit_for_test());
        remove_stale_dirs(&staging, &compute_expected_dirs(view), &crate::build::lifecycle::permit_for_test());

        for key in &staged1 {
            assert!(
                staging.join(key).exists(),
                "'{}' (still-live video) must survive a sibling video's removal",
                key
            );
            assert_eq!(std::fs::read(staging.join(key)).unwrap(), b"STAGED-SENTINEL");
        }
        for key in &staged2 {
            assert!(
                !staging.join(key).exists(),
                "'{}' (removed video's output) must be cleaned by the stale sweep",
                key
            );
        }
    }

    // ── Partial-dispatch advisory carry-forward (moss#1205's remaining gap) ──

    /// Like [`stage_and_prime_video`], but also records `advisory` as what
    /// that delivery had to say about `item` — the carry-forward fixture for
    /// the tests below. Goes through `begin_run`/`end_item` (rather than
    /// `record_item_fingerprint` alone) so `VideoConversionState::
    /// item_advisories` has something to serve back.
    fn stage_and_prime_video_with_advisory(
        svc: &BuildServices,
        vault: &Path,
        staging: &Path,
        item: &str,
        source_bytes: &[u8],
        advisory: Advisory,
    ) -> Vec<String> {
        let staged = stage_and_prime_video(svc, vault, staging, item, source_bytes, false);
        let fingerprint = compute_video_item_fingerprint(
            &vault.display().to_string(),
            item,
            &crate::build::media::ffmpeg::VideoCompressionConfig::default(),
        )
        .expect("source file exists and is stat-able");
        let epoch = svc.cancellation.start_new_conversion();
        svc.cancellation.begin_run(epoch, [(item.to_string(), fingerprint.clone(), vec![])]);
        svc.cancellation.end_item(item, epoch, [], true, false, std::slice::from_ref(&advisory));
        staged
    }

    /// A `Spawner` that runs `spawn_blocking` inline, synchronously, on
    /// whatever thread calls it — so a test can await the whole dispatch
    /// (including any real dispatch it triggers) in one call, with no
    /// separate wait and no registered watch worker (which would otherwise
    /// route through the detached-encode split these tests don't need).
    struct InlineSpawner;
    impl crate::build::ports::spawner::Spawner for InlineSpawner {
        fn spawn_blocking(&self, task: Box<dyn FnOnce() + Send + 'static>) {
            task();
        }
        fn spawn(
            &self,
            _task: crate::build::ports::spawner::Task,
        ) -> crate::build::ports::spawner::Joining {
            Box::pin(async { Ok(()) })
        }
    }

    #[derive(Default)]
    struct RecordingReporter(std::sync::Mutex<Vec<PipelineEvent>>);
    impl crate::build::ports::reporter::BuildReporter for RecordingReporter {
        fn report(&self, event: &PipelineEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
    }

    /// `dispatch_video_conversions` carries an unchanged video forward
    /// without ever re-entering `run_video_conversion` — so before this fix,
    /// that video's advisory (e.g. an oversized-encode notice) was simply
    /// absent from every later completed tick the moment a SIBLING video
    /// needed dispatching, and the app-side sweep (which trusts an absent key
    /// as "fixed") deleted a still-true advisory. `VideoConversionState` now
    /// carries the advisory forward alongside the fingerprint it already
    /// stores, so the terminal tick speaks for the whole item set even though
    /// only the new video actually ran.
    ///
    /// Ablate by reverting the `carried_advisories` plumbing
    /// (`VideoConversionState::item_advisories`, `BackgroundContext::
    /// carried_advisories`) and this goes red: "broken.mov" is absent from
    /// the terminal tick's advisories.
    #[tokio::test]
    async fn a_skip_carried_videos_advisory_rides_the_terminal_ticks_full_set() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();
        svc.spawner = Some(std::sync::Arc::new(InlineSpawner));
        let recorder = std::sync::Arc::new(RecordingReporter::default());
        svc.reporter = recorder.clone();

        let broken = "videos/broken.mov".to_string();
        let fresh = "videos/fresh.mov".to_string();

        let broken_advisory = Advisory::for_source(
            Scope::File,
            Severity::ShippedDegraded,
            &broken,
            "published over the size target".to_string(),
            Action::None,
        );
        stage_and_prime_video_with_advisory(&svc, &vault, &staging, &broken, b"broken-bytes", broken_advisory);

        // "fresh.mov" is brand new: no staged output, no primed fingerprint,
        // so it must be dispatched. The fake ffmpeg path (below) means it
        // ships via the original-bytes fallback rather than a real encode —
        // this test does not care whether THAT lands its own advisory, only
        // that "broken.mov"'s survives the round.
        std::fs::create_dir_all(vault.join(&fresh).parent().unwrap()).unwrap();
        std::fs::write(vault.join(&fresh), b"fresh-bytes").unwrap();

        let ctx = BackgroundContext {
            video_items: vec![broken.clone(), fresh.clone()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(moss_dir.join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        tokio::task::spawn_blocking(move || {
            dispatch_video_conversions(Some(&svc), ctx, None);
        })
        .await
        .unwrap();

        let events = recorder.0.lock().unwrap();
        let terminal = events
            .iter()
            .find(|e| matches!(e, PipelineEvent::BackgroundProgress { task, completed: true, .. } if task == "videos"))
            .expect("the videos task must reach its own completed:true tick");
        let PipelineEvent::BackgroundProgress { advisories, .. } = terminal else { unreachable!() };
        assert!(
            advisories.iter().any(|a| a.item.as_deref() == Some(broken.as_str())),
            "the skip-carried video's advisory must ride the terminal tick even though only \
             the new video actually ran, got: {advisories:?}"
        );
    }

    /// The deletion side of the same gap: the author deletes "broken.mov"
    /// outright while the only remaining video stays unchanged, so nothing
    /// needs the encoder this round. Before this fix `dispatch_video_
    /// conversions` returned with no tick at all when `to_dispatch` was
    /// empty — so a stale advisory for a file that no longer exists on disk
    /// would sit until some UNRELATED future dispatch happened to touch the
    /// videos task again, which is not guaranteed to ever happen.
    ///
    /// Ablate by reverting the `dropped_advisory` early-fire branch in
    /// `dispatch_video_conversions` and this goes red: no `videos` tick is
    /// observed at all.
    #[tokio::test]
    async fn a_deleted_videos_advisory_still_fires_a_tick_with_nothing_to_dispatch() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();
        svc.spawner = Some(std::sync::Arc::new(InlineSpawner));
        let recorder = std::sync::Arc::new(RecordingReporter::default());
        svc.reporter = recorder.clone();

        let broken = "videos/broken.mov".to_string();
        let safe = "videos/safe.mov".to_string();

        let broken_advisory = Advisory::for_source(
            Scope::File,
            Severity::ShippedDegraded,
            &broken,
            "published over the size target".to_string(),
            Action::None,
        );
        stage_and_prime_video_with_advisory(&svc, &vault, &staging, &broken, b"broken-bytes", broken_advisory);
        stage_and_prime_video(&svc, &vault, &staging, &safe, b"safe-bytes", false);

        // "broken.mov" is deleted: this build's video set names ONLY "safe.mov".
        let ctx = BackgroundContext {
            video_items: vec![safe.clone()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(moss_dir.join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        tokio::task::spawn_blocking(move || {
            dispatch_video_conversions(Some(&svc), ctx, None);
        })
        .await
        .unwrap();

        let events = recorder.0.lock().unwrap();
        let terminal = events
            .iter()
            .find(|e| matches!(e, PipelineEvent::BackgroundProgress { task, completed: true, .. } if task == "videos"))
            .expect(
                "a deletion that drops a recorded advisory must still fire the videos \
                 task's completed:true tick even with nothing to dispatch",
            );
        let PipelineEvent::BackgroundProgress { advisories, .. } = terminal else { unreachable!() };
        assert!(
            !advisories.iter().any(|a| a.item.as_deref() == Some(broken.as_str())),
            "the deleted video's advisory must not ride forward, got: {advisories:?}"
        );
    }

    // ── The seal/video split: an in-flight encode must not hold the seal ──

    /// When no rebuild worker is registered for the folder — a one-shot
    /// `moss build`, `moss publish`, or a plugin install, none of which stick
    /// around to pick up a later "enqueue a rebuild" — the split must not
    /// apply: the seal waits for the video exactly as it did before this
    /// change, because nothing else will ever converge it. Without this
    /// guard, a one-shot publish could adopt a manifest missing (or carrying
    /// stale bytes for) a video that then never gets encoded at all in that
    /// process's lifetime — a permanently broken link on a published site.
    #[tokio::test]
    async fn a_build_with_no_registered_worker_waits_for_the_video_before_sealing() {
        // Deliberately NOT `dispatch_and_seal` / `dispatch_with_controlled_spawner`
        // — both ensure a worker is registered so the split applies, which is
        // exactly the one thing this test must not have. Inlines the same
        // dispatch-and-drain shape without that step.
        use crate::build::coordinator::test_utils;
        use crate::types::content::SiteHashes;
        use crate::types::services::BackgroundContext;
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();
        svc.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));

        let item = "videos/clip.mov".to_string();
        std::fs::create_dir_all(vault.join(&item).parent().unwrap()).unwrap();
        std::fs::write(vault.join(&item), b"clip-bytes").unwrap();

        let folder = vault.display().to_string();
        assert!(
            crate::ops::watch::worker::get(&folder).is_none(),
            "precondition: no worker registered for this folder"
        );

        let ctx = BackgroundContext {
            video_items: vec![item.clone()],
            source_path: folder.clone(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(moss_dir.join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        let (tx, rx) = test_utils::build_test_coordinator();
        let svc_for_dispatch = svc.clone();
        tokio::task::spawn_blocking(move || {
            dispatch_video_conversions(Some(&svc_for_dispatch), ctx, Some(tx));
        })
        .await
        .unwrap();
        // No worker was ever registered, so the fallback (unsplit) path
        // applies: this must resolve once the encode actually finishes, not
        // hang — a bounded timeout distinguishes "waited correctly" from "wedged".
        let sealed = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            test_utils::drain_into_sealed(rx, SiteHashes::default()),
        )
        .await
        .expect("with no watcher, the seal must still complete once the encode finishes");

        let mp4 = staging.join(asset_paths::to_mp4(&item));
        assert_eq!(
            std::fs::read(&mp4).unwrap(),
            b"clip-bytes",
            "with no watcher to pick up a later rebuild, the seal must wait for the encode"
        );
        assert!(
            sealed.files().contains_key(&asset_paths::to_mp4(&item)),
            "the sealed manifest must register the video's real output, not carry nothing forward"
        );
    }

    /// A build whose one video never finishes still seals and leaves a
    /// usable `current` — the whole point of this change. The deferred
    /// encode's captured task is never run; if the core seal still depended
    /// on it, `dispatch_with_controlled_spawner`'s bounded timeout would
    /// panic instead of the assertions below ever running.
    #[tokio::test]
    async fn a_video_that_never_finishes_still_seals_and_leaves_a_usable_current() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();
        let item = "videos/slow.mov".to_string();
        std::fs::create_dir_all(vault.join(&item).parent().unwrap()).unwrap();
        std::fs::write(vault.join(&item), b"slow-source-bytes").unwrap();

        let (sealed, spawner) = dispatch_with_controlled_spawner(
            &mut svc,
            &vault,
            &staging,
            &moss_dir,
            vec![item.clone()],
        )
        .await;

        // Nothing panicked and nothing hung: the seal completed. A
        // first-ever video has no prior output to carry forward, so it is
        // correctly absent from this generation rather than half-written —
        // "usable" means the rest of the site shipped, not that this one
        // brand-new video did.
        assert!(sealed.files().is_empty(), "a first-ever video has nothing to register yet");
        assert_eq!(spawner.captured_count(), 1, "the encode was dispatched, just never run");
    }

    /// The video's later completion updates the page: once the deferred
    /// encode lands, it asks for exactly one follow-up rebuild through the
    /// same lever a file edit already drives (`ops::watch::worker`) — the
    /// settle → re-render path picks it up from there, unchanged by this
    /// fix. Inspects the worker's queue slot directly rather than running a
    /// real rebuild: this test is about the SIGNAL, not the rebuild itself.
    #[tokio::test]
    async fn the_videos_later_completion_enqueues_exactly_one_rebuild() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let folder = vault.display().to_string();

        let mut svc = BuildServices::headless();
        let item = "videos/clip.mov".to_string();
        std::fs::create_dir_all(vault.join(&item).parent().unwrap()).unwrap();
        std::fs::write(vault.join(&item), b"clip-bytes").unwrap();

        let worker = crate::ops::watch::worker::register(&folder);

        let (_sealed, spawner) = dispatch_with_controlled_spawner(
            &mut svc,
            &vault,
            &staging,
            &moss_dir,
            vec![item.clone()],
        )
        .await;
        assert!(
            worker.take().is_none(),
            "the seal must not enqueue a rebuild before the deferred encode has run"
        );

        spawner.run_captured();
        assert_eq!(
            worker.take(),
            Some(crate::ops::watch::worker::RebuildRequest::full()),
            "the video's completion must enqueue exactly one follow-up rebuild"
        );

        crate::ops::watch::worker::deregister(&folder, &worker);
    }

    /// A build with no videos is unchanged: the early return at the top of
    /// `dispatch_video_conversions` fires before any of this change's
    /// machinery (carry-forward registration, the `tx` drop, the spawner)
    /// runs at all.
    #[tokio::test]
    async fn a_build_with_no_videos_is_unchanged() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");

        let mut svc = BuildServices::headless();
        let (sealed, spawner) =
            dispatch_with_controlled_spawner(&mut svc, &vault, &staging, &moss_dir, Vec::new()).await;

        assert!(sealed.files().is_empty());
        assert_eq!(spawner.captured_count(), 0, "no video items means no encode is ever dispatched");
    }

    /// Negative case: when staging files are absent, keys are NOT emitted.
    #[tokio::test]
    async fn emit_video_outputs_skips_keys_when_staging_files_absent() {
        use crate::build::coordinator::test_utils;
        use crate::types::content::SiteHashes;
        use moss_core::asset_paths;

        let tmp = portable_tmpdir();
        let staging = tmp.path().to_path_buf();

        let source = "videos/missing.mov";
        let mp4_key = asset_paths::to_mp4(source);
        let thumb_key = asset_paths::to_thumb(source);
        // Deliberately do NOT create the staging files.

        let (tx, rx) = test_utils::build_test_coordinator();
        let paths = vec![(mp4_key.clone(), None), (thumb_key.clone(), None)];
        // blocking_send requires a non-async thread.
        tokio::task::spawn_blocking(move || {
            emit_video_outputs_via_channel(Path::new(""), &Some(tx), &paths, &staging, &crate::build::cache::ObjectStore::new(staging.join("cache")), None, &staging.join("memo.json"));
        })
        .await
        .unwrap();
        let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

        let files = sealed.files();
        assert!(
            !files.contains_key(&mp4_key),
            "absent mp4 must not be registered; got files: {:?}",
            files.keys().collect::<Vec<_>>()
        );
        assert!(
            !files.contains_key(&thumb_key),
            "absent thumbnail must not be registered; got files: {:?}",
            files.keys().collect::<Vec<_>>()
        );
    }

    /// A 0-byte cloud-evicted stub passes `exists()`, so it must be probed, not
    /// merely stat'd: never registered as the output, and rebuilt from the CAS
    /// blob when the caller knows the oid behind the bytes.
    #[tokio::test]
    async fn emit_video_outputs_does_not_register_a_zero_byte_stub_and_heals_it() {
        use crate::build::assets::paths::compute_binary_hash;
        use crate::build::coordinator::test_utils;
        use crate::types::content::{file_entry, SiteHashes};

        let tmp = portable_tmpdir();
        let staging = tmp.path().join("stage");
        std::fs::create_dir_all(&staging).unwrap();
        let objects = crate::build::cache::ObjectStore::new(tmp.path().join("cache"));
        let blob = tmp.path().join("blob.mp4");
        std::fs::write(&blob, b"REAL-MP4-BYTES").unwrap();
        let oid = objects.store_file(&blob).unwrap();
        for key in ["a.mp4", "b.mp4"] {
            std::fs::write(staging.join(key), b"").unwrap();
        }

        // `a.mp4` has no known oid: nothing to heal from, so it must not register.
        // `b.mp4` carries the oid: healed, registered with the real hash.
        let (tx, rx) = test_utils::build_test_coordinator();
        let paths = vec![("a.mp4".to_string(), None), ("b.mp4".to_string(), Some(oid))];
        let staging_c = staging.clone();
        tokio::task::spawn_blocking(move || {
            emit_video_outputs_via_channel(Path::new(""), &Some(tx), &paths, &staging_c, &objects, None, &staging_c.join("memo.json"));
        })
        .await
        .unwrap();
        let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
        let files = sealed.files();
        assert!(!files.contains_key("a.mp4"), "a 0-byte stub must not be registered; got {:?}", files.keys().collect::<Vec<_>>());
        assert_eq!(files.get("b.mp4"), Some(&file_entry(&compute_binary_hash(b"REAL-MP4-BYTES"))));
        assert_eq!(std::fs::read(staging.join("b.mp4")).unwrap(), b"REAL-MP4-BYTES");
    }

    /// A staged output missing at registration settles its promise `Failed`;
    /// otherwise the page's promise stays pending for a file that never ships.
    #[tokio::test]
    async fn emit_video_outputs_settles_a_missing_output_failed() {
        use crate::build::coordinator::test_utils;
        use crate::types::assets::{AssetRegistry, AssetState};

        let tmp = portable_tmpdir();
        let staging = tmp.path().join("stage");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("here.mp4"), b"BYTES").unwrap();
        let objects = crate::build::cache::ObjectStore::new(tmp.path().join("cache"));
        let registry = std::sync::Arc::new(AssetRegistry::new());
        registry.set_pending("here.mp4".to_string(), None, None);
        registry.set_pending("gone.mp4".to_string(), None, None);

        let (tx, _rx) = test_utils::build_test_coordinator();
        let paths = vec![("here.mp4".to_string(), None), ("gone.mp4".to_string(), None)];
        let reg = registry.clone();
        tokio::task::spawn_blocking(move || {
            emit_video_outputs_via_channel(Path::new(""), &Some(tx), &paths, &staging, &objects, Some(reg.as_ref()), &staging.join("memo.json"));
        })
        .await
        .unwrap();
        assert!(matches!(registry.get("gone.mp4"), Some(AssetState::Failed(_))), "got {:?}", registry.get("gone.mp4"));
        assert!(!matches!(registry.get("here.mp4"), Some(AssetState::Failed(_))));
    }

    /// Content-hash correctness: the emitted manifest hash must equal
    /// `file_entry(compute_binary_hash(bytes))` for the actual file bytes —
    /// NOT the empty-hash sentinel `"100644:"`.
    ///
    /// Also verifies that DIFFERENT bytes produce a DIFFERENT manifest hash
    /// (proves changed-video detection: a re-encoded video with the same name
    /// will be detected as changed and re-uploaded on the next deploy).
    #[tokio::test]
    async fn emit_video_outputs_hash_is_real_and_content_sensitive() {
        use crate::build::assets::paths::compute_binary_hash;
        use crate::build::coordinator::test_utils;
        use crate::types::content::{file_entry, SiteHashes};
        use moss_core::asset_paths;

        // ── First video: bytes b"AAAA" ──────────────────────────────────────
        let tmp_a = portable_tmpdir();
        let staging_a = tmp_a.path().to_path_buf();

        let source = "videos/talk.mov";
        let mp4_key = asset_paths::to_mp4(source);
        let thumb_key = asset_paths::to_thumb(source);

        let mp4_abs = staging_a.join(&mp4_key);
        std::fs::create_dir_all(mp4_abs.parent().unwrap()).unwrap();
        std::fs::write(&mp4_abs, b"AAAA").unwrap();
        let thumb_abs = staging_a.join(&thumb_key);
        std::fs::write(&thumb_abs, b"AAAA").unwrap();

        let (tx_a, rx_a) = test_utils::build_test_coordinator();
        let paths = vec![(mp4_key.clone(), None), (thumb_key.clone(), None)];
        let staging_a_clone = staging_a.clone();
        tokio::task::spawn_blocking(move || {
            emit_video_outputs_via_channel(Path::new(""), &Some(tx_a), &paths, &staging_a_clone, &crate::build::cache::ObjectStore::new(staging_a_clone.join("cache")), None, &staging_a_clone.join("memo.json"));
        })
        .await
        .unwrap();
        let sealed_a = test_utils::drain_into_sealed(rx_a, SiteHashes::default()).await;
        let files_a = sealed_a.files();

        let expected_hash_aaaa = file_entry(&compute_binary_hash(b"AAAA"));

        let mp4_entry_a = files_a.get(&mp4_key).expect("mp4 key must be present");
        assert_eq!(
            mp4_entry_a,
            &expected_hash_aaaa,
            "mp4 hash for b\"AAAA\" must equal file_entry(compute_binary_hash(b\"AAAA\")); \
             got {:?} — empty-hash sentinel \"100644:\" is a bug",
            mp4_entry_a
        );

        let thumb_entry_a = files_a.get(&thumb_key).expect("thumb key must be present");
        assert_eq!(
            thumb_entry_a,
            &expected_hash_aaaa,
            "thumb hash for b\"AAAA\" must equal file_entry(compute_binary_hash(b\"AAAA\")); \
             got {:?} — empty-hash sentinel \"100644:\" is a bug",
            thumb_entry_a
        );

        // ── Second video: bytes b"BBBB" — must produce a DIFFERENT hash ─────
        let tmp_b = portable_tmpdir();
        let staging_b = tmp_b.path().to_path_buf();

        let mp4_abs_b = staging_b.join(&mp4_key);
        std::fs::create_dir_all(mp4_abs_b.parent().unwrap()).unwrap();
        std::fs::write(&mp4_abs_b, b"BBBB").unwrap();
        let thumb_abs_b = staging_b.join(&thumb_key);
        std::fs::write(&thumb_abs_b, b"BBBB").unwrap();

        let (tx_b, rx_b) = test_utils::build_test_coordinator();
        let paths_b = vec![(mp4_key.clone(), None), (thumb_key.clone(), None)];
        let staging_b_clone = staging_b.clone();
        tokio::task::spawn_blocking(move || {
            emit_video_outputs_via_channel(Path::new(""), &Some(tx_b), &paths_b, &staging_b_clone, &crate::build::cache::ObjectStore::new(staging_b_clone.join("cache")), None, &staging_b_clone.join("memo.json"));
        })
        .await
        .unwrap();
        let sealed_b = test_utils::drain_into_sealed(rx_b, SiteHashes::default()).await;
        let files_b = sealed_b.files();

        let expected_hash_bbbb = file_entry(&compute_binary_hash(b"BBBB"));

        let mp4_entry_b = files_b.get(&mp4_key).expect("mp4 key (BBBB) must be present");
        assert_ne!(
            mp4_entry_b, mp4_entry_a,
            "different bytes (AAAA vs BBBB) must produce different manifest hashes; \
             both got {:?} — empty-hash sentinel is a bug (changed videos would never \
             be detected as changed on re-deploy)",
            mp4_entry_b
        );
        assert_eq!(
            mp4_entry_b,
            &expected_hash_bbbb,
            "mp4 hash for b\"BBBB\" must equal file_entry(compute_binary_hash(b\"BBBB\")); \
             got {:?}",
            mp4_entry_b
        );
    }

    // ── The honest mirror: a failure the author has to hear ───────────────
    // Both tests below drive the real worker against a real vault, because both
    // defects were in the WIRING — each unit they sit in already returned the
    // right value, and the call site dropped it ("watch, rebuild, cache, atomic
    // write, path handling → Rust test + a run against a real vault").

    /// A video encodes only once it holds its share of the folder's core
    /// budget: with every core of an open folder's budget held elsewhere, it
    /// waits.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[allow(clippy::await_holding_lock)] // A publish anywhere in the process widens the budget to every core.
    async fn a_video_waits_for_its_share_of_the_folder_budget() {
        let _latch = crate::deploy::freeze::single_flight_tests::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::write(vault.join("videos/clip.mov"), b"bytes that are not a video").unwrap();
        let session = crate::system::folder_session::FolderSession::new(vault.clone());
        let (_tx, live) = tokio::sync::watch::channel(crate::ops::watch::cadence::Cadence::Live);
        session.follow_cadence(live);
        let gate = session.derived_work_gate();
        let held: Vec<_> = (0..gate.cores())
            .map(|_| gate.take_cores(crate::system::folder_session::Encoder::Picture, &|| false).unwrap())
            .collect();

        let mut svc = BuildServices::headless();
        svc.session = Some(session);
        let ctx = BackgroundContext {
            video_items: vec!["videos/clip.mov".to_string()],
            source_path: vault.display().to_string(),
            staging_dir: tmp.path().join("stage"),
            moss_dir: tmp.path().join(".moss"),
            ffmpeg_bin_path: Some(tmp.path().join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        let staging = ctx.staging_dir.clone();
        let run = tokio::task::spawn_blocking(move || run_video_conversion(&svc, &ctx, 0, None).delivered);
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(!run.is_finished(), "the video must wait for its cores");
        assert!(!staging.join("videos/clip.mp4").exists());

        drop(held);
        tokio::time::timeout(std::time::Duration::from_secs(60), run).await.unwrap().unwrap();
        assert!(staging.join("videos/clip.mp4").exists(), "the fallback copy lands once the video has its cores");
    }

    /// The progressive MP4 is the floor under every can't-encode path. When
    /// even the fallback copy fails, nothing at all reaches the site — and that
    /// is a strictly worse fact than whatever stopped the encode. It must reach
    /// the author, which means a `Blocking` advisory (and so a *failed* media
    /// Job), not a `log::warn!` beside a Job that says it succeeded.
    #[test]
    fn a_video_that_could_not_even_be_copied_fails_the_media_job() {
        use crate::tasks::{TaskScope, TaskState, WindowId};
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::write(vault.join("videos/clip.mov"), b"bytes that are not a video").unwrap();
        // The fallback copies to `<staging>/videos/clip.mp4`. A plain FILE where
        // that path's parent directory belongs makes the copy fail for real —
        // the read-only-output / disk-full shape, reproducible without root.
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("videos"), b"in the way").unwrap();

        let (svc, registry) = BuildServices::with_task_registry();
        let ctx = BackgroundContext {
            video_items: vec!["videos/clip.mov".to_string()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir: tmp.path().join(".moss"),
            // A binary that is not there: every encode fails, so the item takes
            // a can't-encode path and lands in `shipped_original`.
            ffmpeg_bin_path: Some(tmp.path().join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        run_video_conversion(&svc, &ctx, 0, None);

        assert!(
            !staging.join("videos/clip.mp4").exists(),
            "precondition: the fallback copy must really have failed"
        );
        let tasks = registry.tasks(&WindowId::from("main"), TaskScope::Preview);
        let child = tasks
            .iter()
            .find(|t| t.parent.is_some())
            .expect("a video that shipped nothing is real work — it must mint a media Job");
        match &child.state {
            TaskState::Failed { advisory } => {
                assert_eq!(advisory.severity, Severity::Blocking);
                // The site-relative path, not the basename: a click has to
                // resolve this against the open folder and find the real file.
                assert_eq!(advisory.item.as_deref(), Some("videos/clip.mov"));
            }
            TaskState::Succeeded { advisories, .. } => panic!(
                "no bytes reached the site and the media Job says it SUCCEEDED; \
                 the author hears only {:?}",
                advisories.iter().map(|a| &a.what).collect::<Vec<_>>()
            ),
            other => panic!("expected a failed media Job, got {other:?}"),
        }
    }

    /// A source still in the cloud is not a failure. The fallback copy ships
    /// nothing and raises nothing, and the promise stays Pending for the rebuild
    /// that the file's arrival triggers. Calls `shipped_original` directly, so
    /// this covers the no-encoder path as well as the gate.
    #[test]
    fn a_video_still_in_the_cloud_stays_pending_and_says_nothing() {
        let tmp = portable_tmpdir();
        let root = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        std::fs::create_dir_all(root.join("videos")).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        let source = root.join("videos/clip.mov");
        std::fs::write(&source, b"bytes that have not arrived").unwrap();
        let _cloud = crate::build::icloud::pretend::evicted(&source);

        let (svc, _tasks) = BuildServices::with_task_registry();
        let assets = svc.assets.clone().expect("the harness wires an asset registry");
        assets.set_pending("videos/clip.mp4".to_string(), None, None);

        match ItemStep::shipped_original(&svc, &root, &source, &staging, "videos/clip.mov", "videos/clip.mov", None) {
            ItemStep::Handled { delivered, advisories, .. } => {
                assert!(delivered.is_empty(), "nothing is copied while the bytes are in the cloud");
                assert!(advisories.is_empty(), "the user can do nothing about a download, so nothing is raised");
            }
            _ => panic!("expected a handled step"),
        }
        assert!(
            matches!(assets.get("videos/clip.mp4"), Some(crate::types::assets::AssetState::Pending(_))),
            "the promise must stay Pending, not Failed"
        );
        assert_eq!(crate::build::icloud::pretend::requests_for(&source), 1, "one download request");
    }

    /// The same source through the whole item loop: the gate defers it, so the
    /// media Job must not report a failure.
    #[test]
    fn a_video_still_in_the_cloud_does_not_fail_its_media_job() {
        use crate::tasks::{TaskScope, TaskState, WindowId};
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        std::fs::create_dir_all(vault.join("videos")).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        let source = vault.join("videos/clip.mov");
        std::fs::write(&source, b"bytes that have not arrived").unwrap();
        let _cloud = crate::build::icloud::pretend::evicted(&source);

        let (svc, registry) = BuildServices::with_task_registry();
        let ctx = BackgroundContext {
            video_items: vec!["videos/clip.mov".to_string()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir: tmp.path().join(".moss"),
            ffmpeg_bin_path: Some(tmp.path().join("no-such-ffmpeg").display().to_string()),
            ..BackgroundContext::for_test()
        };
        run_video_conversion(&svc, &ctx, 0, None);

        assert!(!staging.join("videos/clip.mp4").exists(), "nothing is copied while the bytes are in the cloud");
        let tasks = registry.tasks(&WindowId::from("main"), TaskScope::Preview);
        for t in &tasks {
            match &t.state {
                TaskState::Failed { advisory } => panic!("a download in progress must not fail the job: {advisory:?}"),
                TaskState::Succeeded { advisories, .. } => assert!(advisories.is_empty(), "no advisory for a download in progress"),
                _ => {}
            }
        }
        assert_eq!(crate::build::icloud::pretend::requests_for(&source), 1, "one download request");
    }

    /// Shared rig for the three "staging is obstructed" tests below:
    /// synthesise a source, populate a cache hit when `cached`, then put a
    /// plain FILE at `staging/<obstruct>` so a later `link_to`'s
    /// `create_dir_all` fails for real. `relative_thumb` lets the poster test
    /// target `staging/posters` instead of `staging/videos`. `None` means
    /// ffmpeg isn't on PATH, a named skip — callers return.
    fn convert_with_staging_obstructed(
        cached: bool,
        relative_thumb: &str,
        obstruct: &str,
    ) -> Option<VideoConversionOutcome> {
        use crate::build::cache::{ObjectStore, TransformCache, TransformEntry, TransformRecord};
        use crate::build::media::ffmpeg::{ffmpeg_or_skip, synthesise, FFmpegManager, VideoCompressionConfig};

        let bin = ffmpeg_or_skip()?;
        let tmp = portable_tmpdir();
        let source = tmp.path().join("clip.mov");
        synthesise(&bin, &source, "320x240");

        let objects = ObjectStore::new(tmp.path().join("objects"));
        let transforms = TransformCache::new(
            tmp.path().join("transforms"),
            ObjectStore::new(tmp.path().join("objects")),
        );
        let config = VideoCompressionConfig::default();
        let mp4_params = config.to_params();
        let thumb_params = serde_json::json!({});

        if cached {
            // Both blobs are real and present, so `find_cached_output` takes
            // this as a hit — the failure has to come from staging.
            let mp4_oid = objects.store_file(&source).expect("store the cached mp4");
            let poster = tmp.path().join("poster.jpg");
            std::fs::write(&poster, b"not really a jpeg, just non-empty").unwrap();
            let thumb_oid = objects.store_file(&poster).expect("store the cached poster");
            transforms
                .put(&TransformRecord {
                    source_oid: "oid-clip".to_string(),
                    source_size: std::fs::metadata(&source).unwrap().len(),
                    transforms: std::collections::HashMap::from([
                        (
                            "video/mp4".to_string(),
                            TransformEntry { validation: None, oid: mp4_oid, size: 1, params: mp4_params.clone() },
                        ),
                        (
                            "video/thumbnail".to_string(),
                            TransformEntry { validation: None, oid: thumb_oid, size: 1, params: thumb_params.clone() },
                        ),
                    ]),
                }, crate::build::cache::RecordMode::Request)
                .expect("write the transform record");
        }

        let staging = tmp.path().join("stage");
        let temp = tmp.path().join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join(obstruct), b"in the way").unwrap();

        Some(convert_single_video(
            &FFmpegManager::from_bin_path(bin),
            &source,
            "oid-clip",
            "videos/clip.mp4",
            relative_thumb,
            &temp,
            &staging,
            &objects,
            &transforms,
            &config,
            &mp4_params,
            &thumb_params,
            None,
            None,
            None,
        ))
    }

    /// A cache hit whose MP4 blob cannot reach staging is not a hit. It used
    /// to report success with nothing on disk: the registry said `Ready`, the
    /// manifest skipped the absent file, and the staged HTML kept a
    /// `<source>` pointing at nothing.
    #[test]
    fn a_cache_hit_whose_mp4_cannot_reach_staging_is_a_failed_conversion() {
        let Some(outcome) = convert_with_staging_obstructed(true, "videos/clip.thumb.jpg", "videos") else { return };
        assert!(outcome.error.is_some(), "a hit that never reached staging must not be reported as success");
    }

    /// A freshly encoded MP4 that cannot reach staging is not a success
    /// either — the video only exists in a temp file the build is about to
    /// delete.
    #[test]
    fn an_encoded_mp4_that_cannot_reach_staging_is_a_failed_conversion() {
        let Some(outcome) = convert_with_staging_obstructed(false, "videos/clip.thumb.jpg", "videos") else { return };
        assert!(outcome.error.is_some(), "an encode that never reached staging must not be reported as success");
    }

    /// A cached video's blobs are gigabytes: one run hashes each at most once,
    /// and a later run, a new process, trusts what an earlier one verified while
    /// the blob's stat holds, also when the run between them saw other videos.
    #[test]
    fn a_rerun_over_cached_videos_hashes_none_of_their_blobs() {
        use crate::build::cache::{blob_residency::HASH_READS, BlobValidation, ObjectStore, RecordMode, TransformCache};
        let Some(bin) = crate::build::media::ffmpeg::ffmpeg_or_skip() else { return };
        let tmp = portable_tmpdir();
        let (vault, staging, moss_dir) = (tmp.path().join("vault"), tmp.path().join("stage"), tmp.path().join(".moss"));
        std::fs::create_dir_all(&staging).unwrap();
        let paths = MossPaths::from_moss_dir(moss_dir.clone());
        let transforms = TransformCache::for_site(&paths);
        let videos = ["videos/a.mov", "videos/b.mov"];
        for item in videos {
            seed_cached_video_entries(&vault, &moss_dir, item, format!("{item} mp4").as_bytes(), format!("{item} thumb").as_bytes(), Some(format!("{item} poster").as_bytes()));
            // Validated by an earlier run, so no probe needs real video bytes.
            let source_oid = ObjectStore::hash_file(&vault.join(item)).unwrap();
            let mut record = transforms.get_with(&source_oid, RecordMode::Request).unwrap();
            for entry in record.transforms.values_mut() {
                entry.validation = Some(BlobValidation { version: VALIDATOR_VERSION, size: entry.size });
            }
            transforms.put(&record, RecordMode::Request).unwrap();
        }

        let run = |items: &[&str]| {
            let mp4s: Vec<_> = items.iter().map(|item| staging.join(moss_core::asset_paths::to_mp4(item))).collect();
            for mp4 in &mp4s {
                let _ = std::fs::remove_file(mp4);
            }
            let ctx = BackgroundContext {
                video_items: items.iter().map(|item| item.to_string()).collect(),
                source_path: vault.display().to_string(),
                staging_dir: staging.clone(),
                moss_dir: moss_dir.clone(),
                ffmpeg_bin_path: Some(bin.clone()),
                ..BackgroundContext::for_test()
            };
            HASH_READS.with(|count| count.set(0));
            let end = run_video_conversion(&BuildServices::headless(), &ctx, 0, None);
            for (item, mp4) in items.iter().zip(&mp4s) {
                assert_eq!(std::fs::read(mp4).unwrap(), format!("{item} mp4").as_bytes(), "{end:?}");
            }
            HASH_READS.with(|count| count.get())
        };
        assert_eq!(run(&videos), 6, "each video's MP4, thumbnail and hero poster, each read once");
        assert_eq!(run(&["videos/b.mov"]), 0, "a rerun trusts the blobs the last run verified");
        assert_eq!(run(&["videos/a.mov"]), 0, "a run over other videos kept them");
    }

    /// The poster is optional, the MP4 is not: a cache hit whose MP4 links
    /// fine but whose poster cannot must still succeed, and must not claim a
    /// poster URL that never reached staging.
    #[test]
    fn a_cache_hit_whose_poster_cannot_reach_staging_still_succeeds_without_one() {
        let Some(outcome) = convert_with_staging_obstructed(true, "posters/clip.thumb.jpg", "posters") else { return };
        assert!(outcome.error.is_none());
        assert!(!outcome.thumb_linked);
    }

    /// The bug this fix closes: `thumb_params` never changes when only
    /// `generate_thumbnail`'s own seek/pixel-format logic is fixed, so a
    /// bad poster stored under the old code stayed a permanent cache hit —
    /// nothing about the fix ever invalidated it. A cache hit must validate
    /// the poster the same way it already validates the MP4, and regenerate
    /// it — without touching an MP4 that still validates: a poster-only
    /// defect does not owe the video a fresh encode.
    ///
    /// The seeded blob is non-empty garbage, not literally 0 bytes: a
    /// LITERAL 0-byte blob never reaches this code at all —
    /// `io_utils::probe_path` already treats `meta.len() == 0` as `Evicted`
    /// (the same rule a cloud-dataless placeholder trips), so `ready_blob`
    /// already reports no cache hit and `convert_single_video` falls through
    /// to Step 3's ordinary miss path regardless of this fix. The gap this
    /// closes is a poster lookup that is absent even though the MP4 is valid.
    ///
    /// The source is named `.mov`: `plan_video_encode`'s `web_playable` gate
    /// only recognises `mp4`/`m4v`/`webm` containers, so a `.mov` source can
    /// never take the `KeepOriginal` path — any real re-encode always runs a
    /// genuine libx264 encode and so always produces DIFFERENT
    /// bytes (a different oid) than the raw source bytes seeded as the
    /// cached MP4 below. That is what makes "the MP4 oid is unchanged" a
    /// sound proxy here for "the MP4 was not re-encoded" — with an mp4/m4v/
    /// webm source, `KeepOriginal` could re-store byte-identical bytes under
    /// the ordinary miss path too, and the same assertion would prove nothing.
    #[test]
    fn a_cache_hit_with_a_corrupt_thumbnail_regenerates_a_real_one() {
        use crate::build::cache::{ObjectStore, TransformCache, TransformEntry, TransformRecord};
        use crate::build::media::ffmpeg::{ffmpeg_or_skip, synthesise, FFmpegManager, VideoCompressionConfig};

        let Some(bin) = ffmpeg_or_skip() else { return };
        let tmp = portable_tmpdir();
        let source = tmp.path().join("clip.mov");
        synthesise(&bin, &source, "320x240");

        let objects = ObjectStore::new(tmp.path().join("objects"));
        let transforms = TransformCache::new(
            tmp.path().join("transforms"),
            ObjectStore::new(tmp.path().join("objects")),
        );
        let config = VideoCompressionConfig::default();
        let mp4_params = config.to_params();
        let thumb_params = serde_json::json!({});

        // A real, playable MP4 blob with no poster entry at all.
        let mp4_oid = objects.store_file(&source).expect("store the cached mp4");
        let original_mp4_oid = mp4_oid.clone();
        transforms
            .put(&TransformRecord {
                source_oid: "oid-clip".to_string(),
                source_size: std::fs::metadata(&source).unwrap().len(),
                transforms: std::collections::HashMap::from([
                    (
                        "video/mp4".to_string(),
                        TransformEntry { validation: None, oid: mp4_oid, size: 1, params: mp4_params.clone() },
                    ),
                ]),
            }, crate::build::cache::RecordMode::Request)
            .expect("write the transform record");

        let staging = tmp.path().join("stage");
        let temp = tmp.path().join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::create_dir_all(&staging).unwrap();

        let outcome = convert_single_video(
            &FFmpegManager::from_bin_path(bin.clone()),
            &source,
            "oid-clip",
            "videos/clip.mp4",
            "videos/clip.thumb.jpg",
            &temp,
            &staging,
            &objects,
            &transforms,
            &config,
            &mp4_params,
            &thumb_params,
            None,
            None,
            None,
        );

        assert!(outcome.error.is_none(), "expected success, got {:?}", outcome.error);
        assert!(outcome.thumb_linked, "a real thumbnail must be regenerated, not the stale corrupt one");
        assert_eq!(
            outcome.mp4_oid.as_deref(),
            Some(original_mp4_oid.as_str()),
            "the cached MP4 must be kept, not re-encoded, over a thumbnail-only defect"
        );
        let staged_thumb = staging.join("videos/clip.thumb.jpg");
        assert!(
            crate::build::media::decode::sniff_decode(&staged_thumb).is_ok(),
            "the staged poster must be a fully decodable image"
        );

        let repaired_thumb_oid = outcome.thumb_oid.clone().expect("repair records the poster");
        std::fs::remove_file(&staged_thumb).unwrap();
        let second = convert_single_video(
            &FFmpegManager::from_bin_path(bin),
            &source,
            "oid-clip",
            "videos/clip.mp4",
            "videos/clip.thumb.jpg",
            &temp,
            &staging,
            &objects,
            &transforms,
            &config,
            &mp4_params,
            &thumb_params,
            None,
            None,
            None,
        );
        assert!(second.error.is_none(), "second call should use persisted cache: {:?}", second.error);
        assert!(second.thumb_linked);
        assert_eq!(second.mp4_oid.as_deref(), Some(original_mp4_oid.as_str()));
        assert_eq!(second.thumb_oid.as_deref(), Some(repaired_thumb_oid.as_str()));
        assert!(crate::build::media::decode::sniff_decode(&staged_thumb).is_ok());
    }

    /// One worker run over `items`, registered through a coordinator.
    async fn convert_and_seal(svc: &BuildServices, ctx: &crate::types::services::BackgroundContext) -> crate::build::manifest::SealedManifest {
        use crate::build::coordinator::test_utils;
        let (tx, rx) = test_utils::build_test_coordinator();
        let (svc, ctx) = (svc.clone(), ctx.clone());
        let run = tokio::task::spawn_blocking(move || {
            run_video_conversion(&svc, &ctx, 0, Some(tx));
        });
        let sealed = test_utils::drain_into_sealed(rx, crate::types::content::SiteHashes::default()).await;
        run.await.unwrap();
        sealed
    }

    /// Unchanged outputs are hashed once: the next run takes each hash from the
    /// memo by oid and reads no staged file.
    #[tokio::test]
    async fn an_unchanged_video_output_is_not_read_again_to_register_it() {
        use crate::build::media::manifest_hash_memo::ManifestHashMemo;
        use crate::types::content::file_entry;
        let Some(bin) = crate::build::media::ffmpeg::ffmpeg_or_skip() else { return };
        let tmp = portable_tmpdir();
        let (vault, staging, moss_dir) = (tmp.path().join("vault"), tmp.path().join("stage"), tmp.path().join(".moss"));
        std::fs::create_dir_all(&staging).unwrap();
        let item = "videos/clip.mov";
        seed_cached_video_entries(&vault, &moss_dir, item, b"the mp4", b"the thumb", Some(b"the poster"));
        mark_cached_video_valid(&vault, &moss_dir, item);
        let ctx = BackgroundContext {
            video_items: vec![item.to_string()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(bin),
            ..BackgroundContext::for_test()
        };
        let svc = BuildServices::headless();
        let memo_path = MossPaths::from_moss_dir(moss_dir).cache_video_output_hash_memo();
        let real = crate::build::assets::paths::compute_binary_hash(b"the mp4");

        let first = convert_and_seal(&svc, &ctx).await;
        let oid = first.staged_oid("videos/clip.mp4").expect("a cached mp4 is sent with its oid").to_string();
        assert_eq!(first.files()["videos/clip.mp4"], file_entry(&real));
        let memo = ManifestHashMemo::load(&memo_path);
        assert_eq!(memo.get(&oid), Some(real), "the first read is remembered by oid");

        // A remembered hash the file does not have shows the file was not read.
        memo.record(&oid, "0123456789abcdef".to_string());
        memo.save(&memo_path).unwrap();
        let second = convert_and_seal(&svc, &ctx).await;
        assert_eq!(second.files()["videos/clip.mp4"], file_entry("0123456789abcdef"));
    }

    /// Two files with the same bytes share one conversion, but each has its own
    /// outputs: the run that waited must replace what an earlier build left at
    /// its path, not register the shared oid over it.
    #[tokio::test]
    async fn a_run_that_waited_for_a_shared_conversion_links_its_own_outputs() {
        let Some(bin) = crate::build::media::ffmpeg::ffmpeg_or_skip() else { return };
        let tmp = portable_tmpdir();
        let (vault, staging, moss_dir) = (tmp.path().join("vault"), tmp.path().join("stage"), tmp.path().join(".moss"));
        let item = "videos/second.mov";
        seed_cached_video_entries(&vault, &moss_dir, item, b"new mp4", b"new thumb", Some(b"new poster"));
        mark_cached_video_valid(&vault, &moss_dir, item);
        std::fs::create_dir_all(staging.join("videos")).unwrap();
        std::fs::write(staging.join("videos/second.mp4"), b"old mp4").unwrap();
        let ctx = BackgroundContext {
            video_items: vec![item.to_string()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(bin),
            ..BackgroundContext::for_test()
        };
        let svc = BuildServices::headless();
        let objects = crate::build::cache::ObjectStore::for_site(&MossPaths::from_moss_dir(moss_dir));
        // What the other run answers with: its own copies, linked at its own path.
        let theirs = VideoConversionOutcome {
            mp4_from: Mp4From::Cache,
            error: None,
            thumb_linked: true,
            mp4_oid: Some(objects.store_bytes(b"new mp4").unwrap()),
            thumb_oid: Some(objects.store_bytes(b"new thumb").unwrap()),
            hero_poster_oid: Some(objects.store_bytes(b"new poster").unwrap()),
            hls_entries: Vec::new(),
        };
        let source_oid = crate::build::cache::ObjectStore::hash_file(&vault.join(item)).unwrap();
        let (started, has_started) = std::sync::mpsc::channel();
        let flights = svc.in_flight_videos.clone();
        let leader = std::thread::spawn(move || {
            flights.do_work(&source_oid, || {
                started.send(()).unwrap();
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while flights.waiting(&source_oid) == 0 {
                    assert!(std::time::Instant::now() < deadline, "the second run never waited");
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                theirs
            });
        });
        has_started.recv().unwrap();
        let sealed = convert_and_seal(&svc, &ctx).await;
        leader.join().expect("the second run waited for the first");

        assert_eq!(std::fs::read(staging.join("videos/second.mp4")).unwrap(), b"new mp4");
        let hash = crate::build::assets::paths::compute_binary_hash(b"new mp4");
        assert_eq!(sealed.files()["videos/second.mp4"], crate::types::content::file_entry(&hash));
    }

    /// Stamp a seeded video's cached outputs as validated, so a run takes them
    /// as they are instead of probing bytes no encoder made.
    fn mark_cached_video_valid(vault: &Path, moss_dir: &Path, item: &str) {
        use crate::build::cache::{BlobValidation, ObjectStore, RecordMode, TransformCache};
        let transforms = TransformCache::for_site(&MossPaths::from_moss_dir(moss_dir.to_path_buf()));
        let mut record = transforms.get_with(&ObjectStore::hash_file(&vault.join(item)).unwrap(), RecordMode::Request).unwrap();
        for entry in record.transforms.values_mut() {
            entry.validation = Some(BlobValidation { version: VALIDATOR_VERSION, size: entry.size });
        }
        transforms.put(&record, RecordMode::Request).unwrap();
    }

    /// A video another machine encoded, its MP4 still in the cloud here, is
    /// downloaded rather than encoded again, so the published file keeps its
    /// bytes, and a local video listed after it is not kept waiting for it.
    #[test]
    fn a_cloud_held_video_encode_is_fetched_after_the_local_ones_not_made_again() {
        use crate::build::cache::{ObjectStore, RecordMode, TransformCache};
        use crate::build::ports::reporter::BuildReporter;
        #[derive(Default)]
        struct Ready(std::sync::Mutex<Vec<String>>);
        impl BuildReporter for Ready {
            fn report(&self, event: &PipelineEvent) {
                if let PipelineEvent::AssetReady { path, .. } = event {
                    self.0.lock().unwrap().push(path.clone());
                }
            }
        }
        let Some(bin) = crate::build::media::ffmpeg::ffmpeg_or_skip() else { return };
        let tmp = portable_tmpdir();
        let (vault, staging, moss_dir) = (tmp.path().join("vault"), tmp.path().join("stage"), tmp.path().join(".moss"));
        std::fs::create_dir_all(&staging).unwrap();
        let paths = MossPaths::from_moss_dir(moss_dir.clone());
        let transforms = TransformCache::for_site(&paths);
        let (held, local) = ("videos/held.mov", "videos/local.mov");
        let mut held_mp4 = std::path::PathBuf::new();
        for (item, mp4) in [(held, b"published mp4".as_slice()), (local, b"local mp4".as_slice())] {
            seed_cached_video_entries(&vault, &moss_dir, item, mp4, b"published thumb", Some(b"published poster"));
            mark_cached_video_valid(&vault, &moss_dir, item);
            if item == held {
                let record = transforms.get_with(&ObjectStore::hash_file(&vault.join(item)).unwrap(), RecordMode::Request).unwrap();
                held_mp4 = ObjectStore::for_site(&paths).blob_path(&record.transforms["video/mp4"].oid);
            }
        }
        let _in_cloud = crate::build::icloud::pretend::evicted_until_requested(&held_mp4);

        let ctx = BackgroundContext {
            video_items: vec![held.to_string(), local.to_string()],
            source_path: vault.display().to_string(),
            staging_dir: staging.clone(),
            moss_dir,
            ffmpeg_bin_path: Some(bin),
            ..BackgroundContext::for_test()
        };
        let ready = std::sync::Arc::new(Ready::default());
        let services = BuildServices { reporter: ready.clone(), ..BuildServices::headless() };
        let end = run_video_conversion(&services, &ctx, 0, None);

        assert_eq!(std::fs::read(staging.join("videos/held.mp4")).unwrap(), b"published mp4", "{end:?}");
        assert_eq!(crate::build::icloud::pretend::requests_for(&held_mp4), 1);
        let ready = ready.0.lock().unwrap();
        let at = |url: &str| ready.iter().position(|p| p == url).unwrap_or_else(|| panic!("{url} never ready: {ready:?}"));
        assert!(at("videos/local.mp4") < at("videos/held.mp4"), "the local video waited for the download: {ready:?}");
    }

    /// A video cached before hero posters existed has a valid MP4 and thumbnail
    /// and no poster entry. The next build must cut the poster from the source
    /// without touching the video: the MP4 oid is the cached one, and the
    /// poster is recorded so the build after that only relinks it.
    #[test]
    fn a_cached_video_without_a_hero_poster_gains_one_without_a_re_encode() {
        use crate::build::cache::{ObjectStore, TransformCache, TransformEntry, TransformRecord};
        use crate::build::media::ffmpeg::{ffmpeg_or_skip, synthesise, FFmpegManager, VideoCompressionConfig};

        let Some(bin) = ffmpeg_or_skip() else { return };
        let tmp = portable_tmpdir();
        // `.mov`, so a re-encode could not reproduce the cached bytes (see the
        // corrupt-thumbnail test above for why that makes the oid a sound proxy).
        let source = tmp.path().join("clip.mov");
        synthesise(&bin, &source, "320x240");
        let ffmpeg = FFmpegManager::from_bin_path(bin);
        let objects = ObjectStore::new(tmp.path().join("objects"));
        let transforms = TransformCache::new(tmp.path().join("transforms"), ObjectStore::new(tmp.path().join("objects")));
        let config = VideoCompressionConfig::default();
        let mp4_params = config.to_params();
        let thumb_params = serde_json::json!({});

        let thumb = tmp.path().join("thumb.jpg");
        assert_eq!(ffmpeg.generate_thumbnail(&source, &thumb, None, None), Ok(true));
        let mp4_oid = objects.store_file(&source).unwrap();
        let thumb_oid = objects.store_file(&thumb).unwrap();
        let record = |extra: Option<(String, TransformEntry)>| TransformRecord {
            source_oid: "oid-clip".to_string(),
            source_size: std::fs::metadata(&source).unwrap().len(),
            transforms: [
                Some(("video/mp4".to_string(), TransformEntry { validation: None, oid: mp4_oid.clone(), size: 1, params: mp4_params.clone() })),
                Some(("video/thumbnail".to_string(), TransformEntry { validation: None, oid: thumb_oid.clone(), size: 1, params: thumb_params.clone() })),
                extra,
            ]
            .into_iter()
            .flatten()
            .collect(),
        };
        transforms.put(&record(None), crate::build::cache::RecordMode::Request).unwrap();

        let staging = tmp.path().join("stage");
        let temp = tmp.path().join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        let convert = || {
            convert_single_video(
                &ffmpeg, &source, "oid-clip", "videos/clip.mp4", "videos/clip.thumb.jpg", &temp, &staging,
                &objects, &transforms, &config, &mp4_params, &thumb_params, None, None, None,
            )
        };

        let first = convert();
        assert!(first.error.is_none(), "{:?}", first.error);
        assert_eq!(first.mp4_oid.as_deref(), Some(mp4_oid.as_str()), "the cached video is kept, not re-encoded");
        let poster_oid = first.hero_poster_oid.clone().expect("the poster was cut");
        let staged = staging.join("videos/clip.poster.jpg");
        // A 320x240 source is not enlarged to the top rung's box.
        assert_eq!(image::image_dimensions(&staged).unwrap(), (320, 240));

        // Now recorded: with the staged copy gone, the next build relinks the
        // same blob rather than cutting another.
        std::fs::remove_file(&staged).unwrap();
        let second = convert();
        assert_eq!(second.hero_poster_oid.as_deref(), Some(poster_oid.as_str()));
        assert!(staged.is_file());
        assert!(transforms
            .find_cached_output("oid-clip", "video/poster", &poster_params(), crate::build::cache::RecordMode::Request)
            .is_some());
    }

    /// Converts a cached video whose `older` output was made with another
    /// recipe, its web file `mp4_len` bytes. There is no ffmpeg, so an output
    /// can only come from the cache. Returns the outcome, the seeded oid of each
    /// output and the staging directory.
    fn convert_with_one_older_output(older: &str, mp4_len: usize, max_size_mb: u32) -> (VideoConversionOutcome, std::collections::HashMap<String, String>, tempfile::TempDir) {
        use std::collections::HashMap;
        use crate::build::cache::{BlobValidation, ObjectStore, RecordMode, TransformCache, TransformEntry, TransformRecord};
        use crate::build::media::ffmpeg::{FFmpegManager, VideoCompressionConfig};

        let tmp = portable_tmpdir();
        let source = tmp.path().join("clip.mov");
        std::fs::write(&source, b"not a video ffmpeg could read").unwrap();
        let objects = ObjectStore::new(tmp.path().join("objects"));
        let transforms = TransformCache::new(tmp.path().join("transforms"), ObjectStore::new(tmp.path().join("objects")));
        let config = VideoCompressionConfig { max_size_mb, ..VideoCompressionConfig::default() };
        let (mp4_params, thumb_params) = (config.to_params(), serde_json::json!({}));
        let still = |shade: u8| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(8, 6, image::Rgb([shade, 90, 40]))).write_to(&mut bytes, image::ImageFormat::Jpeg).unwrap();
            bytes.into_inner()
        };
        let outputs = [
            ("video/mp4", vec![7u8; mp4_len], mp4_params.clone()),
            ("video/thumbnail", still(10), thumb_params.clone()),
            ("video/poster", still(200), poster_params()),
        ];
        let mut oids = HashMap::new();
        let mut record = TransformRecord { source_oid: "oid-clip".to_string(), source_size: 1, transforms: HashMap::new() };
        for (name, bytes, params) in outputs {
            let oid = objects.store_bytes(&bytes).unwrap();
            let size = bytes.len() as u64;
            // Probed by an earlier build, so the web file needs no ffprobe.
            let validation = (name == "video/mp4").then_some(BlobValidation { version: VALIDATOR_VERSION, size });
            let params = if name == older { serde_json::json!({ "older": true }) } else { params };
            record.transforms.insert(name.to_string(), TransformEntry { validation, oid: oid.clone(), size, params });
            oids.insert(name.to_string(), oid);
        }
        transforms.put(&record, RecordMode::Request).unwrap();

        let staging = tmp.path().join("stage");
        let temp = tmp.path().join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        let ffmpeg = FFmpegManager::from_bin_path(tmp.path().join("no-such-ffmpeg").display().to_string());
        let outcome = convert_single_video(
            &ffmpeg, &source, "oid-clip", "videos/clip.mp4", "videos/clip.thumb.jpg", &temp, &staging,
            &objects, &transforms, &config, &mp4_params, &thumb_params, None, None, None,
        );
        (outcome, oids, tmp)
    }

    #[test]
    fn kept_recipe_a_hero_poster_from_an_older_recipe_is_served() {
        let (outcome, oids, tmp) = convert_with_one_older_output("video/poster", 64, 100);
        assert_eq!(outcome.hero_poster_oid.as_ref(), Some(&oids["video/poster"]), "{:?}", outcome.error);
        let staged = crate::build::cache::ObjectStore::hash_file(&tmp.path().join("stage/videos/clip.poster.jpg"));
        assert_eq!(staged.as_ref(), Ok(&oids["video/poster"]));
    }

    #[test]
    fn kept_recipe_a_thumbnail_from_an_older_recipe_is_served() {
        let (outcome, oids, tmp) = convert_with_one_older_output("video/thumbnail", 64, 100);
        assert!(outcome.thumb_linked, "{:?}", outcome.error);
        assert_eq!(outcome.thumb_oid.as_ref(), Some(&oids["video/thumbnail"]));
        let staged = crate::build::cache::ObjectStore::hash_file(&tmp.path().join("stage/videos/clip.thumb.jpg"));
        assert_eq!(staged.as_ref(), Ok(&oids["video/thumbnail"]));
    }

    /// The web file is kept across recipes only while it is within the host's
    /// per-file cap. Over it, the cache entry is refused and the video goes to
    /// the encoder, which here does not exist.
    #[test]
    fn kept_recipe_a_web_video_is_served_only_within_the_cap() {
        let (outcome, oids, tmp) = convert_with_one_older_output("video/mp4", 64, 100);
        assert_eq!(outcome.mp4_from, Mp4From::Cache, "{:?}", outcome.error);
        assert_eq!(outcome.mp4_oid.as_ref(), Some(&oids["video/mp4"]));
        assert_eq!(std::fs::read(tmp.path().join("stage/videos/clip.mp4")).unwrap(), vec![7u8; 64]);

        let (outcome, oids, _tmp) = convert_with_one_older_output("video/mp4", 1024 * 1024 + 1, 1);
        assert_ne!(outcome.mp4_from, Mp4From::Cache);
        assert_ne!(outcome.mp4_oid.as_ref(), Some(&oids["video/mp4"]));
    }

    /// The dispatcher's skip decision must see a missing poster: a video whose
    /// mp4 and thumbnail are staged but whose poster is not is "missing one
    /// output", so it is sent to the worker (which cuts the poster without a
    /// re-encode) instead of being carried forward forever without one.
    #[test]
    fn a_video_staged_without_its_hero_poster_is_not_carried_forward() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let moss_dir = tmp.path().join(".moss");
        let staging = tmp.path().join("stage");
        std::fs::create_dir_all(&vault).unwrap();
        std::fs::create_dir_all(staging.join("videos")).unwrap();
        // Cached mp4 + thumbnail only: the state before posters existed.
        seed_cached_video_entries(&vault, &moss_dir, "videos/clip.mov", b"mp4 bytes", b"thumb bytes", None);
        std::fs::write(staging.join("videos/clip.mp4"), b"mp4 bytes").unwrap();
        std::fs::write(staging.join("videos/clip.thumb.jpg"), b"thumb bytes").unwrap();

        let config = crate::build::media::ffmpeg::VideoCompressionConfig::default();
        let mut store = VideoStore::open(&moss_dir, &config);
        let staged = store.stage(
            &staging, vault.to_str().unwrap(), "videos/clip.mov", "videos/clip.mp4", "videos/clip.thumb.jpg", "videos/clip.mov", false,
        );
        assert!(matches!(staged, StagedVideo::Missing), "a poster nobody has cut yet is a missing output");

        // Once the poster is staged the video is whole again.
        std::fs::write(staging.join("videos/clip.poster.jpg"), b"poster bytes").unwrap();
        let staged = store.stage(
            &staging, vault.to_str().unwrap(), "videos/clip.mov", "videos/clip.mp4", "videos/clip.thumb.jpg", "videos/clip.mov", false,
        );
        assert!(matches!(staged, StagedVideo::Present { .. }));
    }

    #[test]
    fn existing_posters_on_disk_are_registered_so_a_hero_can_name_them() {
        let tmp = portable_tmpdir();
        std::fs::create_dir_all(tmp.path().join("v")).unwrap();
        std::fs::write(tmp.path().join("v/clip.poster.jpg"), b"jpeg").unwrap();
        std::fs::write(tmp.path().join("v/other.poster.jpg"), b"").unwrap();
        std::fs::write(tmp.path().join("v/clip.thumb.jpg"), b"jpeg").unwrap();
        let registry = crate::types::assets::AssetRegistry::new();
        assert_eq!(register_existing_posters(tmp.path(), &registry), 1, "only a non-empty poster counts");
        let variants = registry.iter_registered_variants();
        assert!(variants.get(std::path::Path::new("v/clip")).is_some_and(|v| v.poster));
        assert!(!variants.get(std::path::Path::new("v/other")).is_some_and(|v| v.poster));
    }

    #[test]
    fn thumbnail_validation_rejects_a_valid_header_with_truncated_jpeg() {
        let tmp = portable_tmpdir();
        let full = tmp.path().join("full.jpg");
        let mut image = image::RgbImage::new(256, 256);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgb([(x ^ y) as u8, x as u8, y as u8]);
        }
        image
            .save_with_format(&full, image::ImageFormat::Jpeg)
            .expect("write jpeg fixture");
        let bytes = std::fs::read(&full).unwrap();
        assert!(crate::build::media::decode::sniff_dimensions(&full).is_ok());
        let scan = bytes
            .windows(2)
            .position(|window| window == [0xff, 0xda])
            .expect("JPEG start-of-scan marker");
        let scan_len = u16::from_be_bytes([bytes[scan + 2], bytes[scan + 3]]) as usize;
        let mut truncated = bytes[..scan + 2 + scan_len].to_vec();
        // Keep the SOF and SOS headers complete, but declare a deliberately
        // oversized frame and omit its entropy stream. Header sniffing still
        // returns dimensions; the bounded decoder must reject the fixture.
        let sof = bytes
            .windows(2)
            .position(|window| matches!(window, [0xff, 0xc0] | [0xff, 0xc1] | [0xff, 0xc2]))
            .expect("JPEG start-of-frame marker");
        truncated[sof + 5..sof + 9].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        std::fs::write(&full, truncated).unwrap();
        assert_eq!(&bytes[..3], &[0xff, 0xd8, 0xff]);
        assert!(crate::build::media::decode::sniff_dimensions(&full).is_ok());
        assert!(crate::build::media::decode::sniff_decode(&full).is_err());
        assert!(!thumbnail_blob_is_valid(&full));
    }

    // ------------------------------------------------------------------
    // Thread the just-staged CAS oid through to the manifest
    // ------------------------------------------------------------------

    /// Mirrors `ship_phase_ships_correct_bytes_from_cas_despite_stage_dir_
    /// being_overwritten` (`ship.rs`) for the video worker's own encode path:
    /// `convert_single_video` now carries its mp4's CAS oid out to the
    /// manifest instead of discarding it (the mechanical `oid: None` this
    /// whole change closes the gap on), so `ship_phase` can read the
    /// immutable blob instead of the mutable stage path a concurrent build
    /// can rewrite between seal and ship. Driven through the real
    /// `dispatch_video_conversions` producer end to end, with a real ffmpeg
    /// encode — a hand-built manifest never acquires a `staged_oid` in the
    /// first place and would prove nothing about this fix.
    ///
    /// Deliberately does NOT register a rebuild worker (unlike
    /// `dispatch_and_seal`): with one registered, `dispatch_video_
    /// conversions` takes the seal/video split and returns before the encode
    /// finishes, and this test needs the sealed manifest to already carry the
    /// real output's oid.
    #[tokio::test]
    async fn ship_phase_ships_a_freshly_encoded_mp4_from_cas_despite_stage_overwrite() {
        use crate::build::coordinator::test_utils;
        use crate::build::media::ffmpeg::{ffmpeg_or_skip, synthesise};
        use crate::types::content::SiteHashes;
        use crate::types::services::BackgroundContext;
        use moss_core::asset_paths;

        let Some(bin) = ffmpeg_or_skip() else { return };

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let item = "videos/clip.mov".to_string();
        std::fs::create_dir_all(vault.join(&item).parent().unwrap()).unwrap();
        synthesise(&bin, &vault.join(&item), "320x240");

        let mut svc = BuildServices::headless();
        svc.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));

        let folder = vault.display().to_string();
        assert!(
            crate::ops::watch::worker::get(&folder).is_none(),
            "precondition: no worker registered, so the seal waits for the real encode"
        );

        let ctx = BackgroundContext {
            video_items: vec![item.clone()],
            source_path: folder.clone(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(bin.clone()),
            ..BackgroundContext::for_test()
        };
        let (tx, rx) = test_utils::build_test_coordinator();
        let svc_for_dispatch = svc.clone();
        tokio::task::spawn_blocking(move || {
            dispatch_video_conversions(Some(&svc_for_dispatch), ctx, Some(tx));
        })
        .await
        .unwrap();
        let sealed = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            test_utils::drain_into_sealed(rx, SiteHashes::default()),
        )
        .await
        .expect("the real encode must finish within the timeout");

        let mp4_key = asset_paths::to_mp4(&item);
        let oid = sealed
            .staged_oid(&mp4_key)
            .expect("a freshly encoded mp4 must carry a live staged_oid")
            .to_string();

        let object_store = crate::build::cache::ObjectStore::new(
            MossPaths::from_moss_dir(moss_dir.clone()).cache_objects(),
        );
        let cas_bytes =
            std::fs::read(object_store.get_path(&oid).expect("the oid must name a live CAS blob")).unwrap();

        // A concurrent build rewrites the mutable stage copy after this
        // manifest's oid was sealed.
        std::fs::write(staging.join(&mp4_key), b"CONCURRENT-OVERWRITE").unwrap();

        let site = tmp.path().join("site");
        crate::build::ship::ship_phase(&staging, &site, &sealed, Some(&object_store), None)
            .expect("ship_phase should succeed");

        let shipped = std::fs::read(site.join(&mp4_key)).unwrap();
        assert_eq!(
            shipped, cas_bytes,
            "ship_phase must ship the CAS blob's bytes, not the concurrently \
             overwritten mutable stage copy"
        );
        assert_ne!(
            shipped,
            b"CONCURRENT-OVERWRITE".to_vec(),
            "premise: the overwrite really changed the stage bytes"
        );
    }

    /// Regression guard: if a future refactor drops the oid on `Delivery`'s
    /// way into `emit_video_outputs_via_channel`, this must fail loudly
    /// rather than quietly reverting every video entry to the pre-fix,
    /// fingerprint-only ship. Covers both the mp4 (`stage_mp4`'s
    /// `objects.link_to`) and the poster (`objects.store_file` + `link_to`),
    /// the two link_to call sites a fresh (non-cached) encode drives.
    #[tokio::test]
    async fn run_video_conversion_always_records_a_staged_oid_for_mp4_and_poster() {
        use crate::build::coordinator::test_utils;
        use crate::build::media::ffmpeg::{ffmpeg_or_skip, synthesise};
        use crate::types::content::SiteHashes;
        use crate::types::services::BackgroundContext;
        use moss_core::asset_paths;

        let Some(bin) = ffmpeg_or_skip() else { return };

        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        let item = "videos/clip.mov".to_string();
        std::fs::create_dir_all(vault.join(&item).parent().unwrap()).unwrap();
        synthesise(&bin, &vault.join(&item), "320x240");

        let mut svc = BuildServices::headless();
        svc.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));

        let folder = vault.display().to_string();
        let ctx = BackgroundContext {
            video_items: vec![item.clone()],
            source_path: folder,
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            ffmpeg_bin_path: Some(bin),
            ..BackgroundContext::for_test()
        };
        let (tx, rx) = test_utils::build_test_coordinator();
        let svc_for_dispatch = svc.clone();
        tokio::task::spawn_blocking(move || {
            dispatch_video_conversions(Some(&svc_for_dispatch), ctx, Some(tx));
        })
        .await
        .unwrap();
        let sealed = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            test_utils::drain_into_sealed(rx, SiteHashes::default()),
        )
        .await
        .expect("the real encode must finish within the timeout");

        let mp4_key = asset_paths::to_mp4(&item);
        let thumb_key = asset_paths::to_thumb(&item);
        assert!(sealed.files().contains_key(&mp4_key), "premise: mp4 registered at all");
        assert!(sealed.files().contains_key(&thumb_key), "premise: poster registered at all");

        let object_store = crate::build::cache::ObjectStore::new(
            MossPaths::from_moss_dir(moss_dir.clone()).cache_objects(),
        );
        for key in [&mp4_key, &thumb_key] {
            let oid = sealed
                .staged_oid(key)
                .unwrap_or_else(|| panic!("the main encode path must record a staged_oid for '{key}'"))
                .to_string();
            let cas_bytes =
                std::fs::read(object_store.get_path(&oid).expect("the oid must name a live CAS blob")).unwrap();
            assert_eq!(
                cas_bytes,
                std::fs::read(staging.join(key)).unwrap(),
                "the staged_oid for '{key}' must back exactly the bytes on disk"
            );
        }
    }

    /// The carry-forward skip path's other half: the fingerprint-matched
    /// `skip_paths` branch in `dispatch_video_conversions` never calls
    /// `convert_single_video`, so it has no fresh oid to offer — it must
    /// register with `oid: None` and lean on `ship_phase`'s fingerprint
    /// fallback, not fabricate or resurrect a stale oid. No real ffmpeg
    /// needed: a matched fingerprint plus present staged outputs never reach
    /// the encoder at all.
    #[tokio::test]
    async fn skip_path_carry_forward_registers_with_no_oid_not_a_stale_one() {
        let tmp = portable_tmpdir();
        let vault = tmp.path().join("vault");
        let staging = tmp.path().join("stage");
        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(&staging).unwrap();

        let mut svc = BuildServices::headless();
        svc.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));

        let item = "videos/clip.mov".to_string();
        let staged = stage_and_prime_video(&svc, &vault, &staging, &item, b"clip-bytes", false);

        let sealed = dispatch_and_seal(&svc, &vault, &staging, &moss_dir, vec![item.clone()]).await;

        assert!(!staged.is_empty(), "premise: the rig staged at least mp4 + poster");
        for key in &staged {
            assert!(
                sealed.files().contains_key(key),
                "the carry-forward key '{}' must still be registered",
                key
            );
            assert!(
                sealed.staged_oid(key).is_none(),
                "'{}' took the skip path with no fresh oid at hand — it must register \
                 with no oid rather than a stale or fabricated one",
                key
            );
        }
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;

    #[test]
    fn validation_marker_requires_at_least_this_version_and_the_size() {
        let mut entry = crate::build::cache::TransformEntry {
            oid: "blob".into(), size: 12, params: serde_json::Value::Null, validation: None,
        };
        assert!(!validation_matches(&entry, 12, VALIDATOR_VERSION));
        entry.validation = Some(crate::build::cache::BlobValidation { version: VALIDATOR_VERSION, size: 12 });
        assert!(validation_matches(&entry, 12, VALIDATOR_VERSION));
        assert!(!validation_matches(&entry, 12, VALIDATOR_VERSION + 1));
        assert!(!validation_matches(&entry, 11, VALIDATOR_VERSION));
        assert!(!validation_matches(&entry, 0, VALIDATOR_VERSION));
        // A stamp from a newer, stricter validator holds for an older build sharing the folder.
        entry.validation = Some(crate::build::cache::BlobValidation { version: VALIDATOR_VERSION + 1, size: 12 });
        assert!(validation_matches(&entry, 12, VALIDATOR_VERSION));
    }
}
