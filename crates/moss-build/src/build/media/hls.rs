//! HLS ladder muxing: one ffmpeg invocation that writes every rung.
//!
//! One invocation and one decode. The source is decoded once and fanned out
//! with `split`, so a ladder's rungs cost far less than one encode each.
//!
//! # Each rung aims at a quality; its rate is a cap
//!
//! Every rung follows the progressive encode's rule
//! ([`ffmpeg::rate_control_args`]): aim at a picture quality, bounded by the
//! rung's rate. A picture that needs the rate is held to it; one that does not
//! spends what it needs. The seven rungs of a 91-second 1708x1080 screen
//! recording average 30 to 530 kbps under ceilings of 45 to 4000.
//!
//! `BANDWIDTH` in the master playlist is the promise a player switches on, and
//! a rung no longer has a rate known before it is encoded. So the figures are
//! measured: [`patch_master`] reads each rung's own segment list
//! ([`segment_rates`]) and declares its peak rate and its average. ffmpeg does the same from
//! 7.1 on; before that it declares the rate ceiling plus a tenth, which would
//! price a lean rung at its ceiling and have a player on a slow link decline
//! a rung it could carry.
//!
//! # Segment alignment across mixed frame rates
//!
//! Keyframe cadence is expressed in SECONDS, not frames, and this is
//! load-bearing. `-g 60` means 60 *frames*: two seconds at 30 fps but four at
//! 15 fps, and the bottom rung is 15 fps. Measured with a flat `-g 60`, the
//! bottom rung segmented at 8.0s/2.07s while every other rung segmented at
//! 6.0s/4.03s — boundaries that do not line up, which is what a player needs
//! to switch rungs cleanly. With `-g` set per rung to `KEYFRAME_SECONDS * fps`
//! every rung segments at 6.000s.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use moss_core::asset_paths::{
    audio_groups, hls_members, video_ladder_rungs, AudioGroup, VideoRung, HLS_MASTER_NAME,
};

use crate::build::cache::{TransformCache, TransformEntry};
use crate::build::media::ffmpeg::{
    self, spawn_ffmpeg_streaming, FFmpegManager, SourceVideo, VideoCompressionConfig,
};
use crate::types::runtime::ChildProcessRegistry;

mod master;
use master::attr;
pub use master::{patch_master, segment_rates};

/// Target segment length. Six seconds is the common VOD choice: long enough
/// that per-segment overhead is small, short enough that a player switching
/// rungs commits to only six seconds of the wrong one.
const SEGMENT_SECONDS: u32 = 6;

/// Keyframe cadence, in seconds of wall time. A segment can only start on a
/// keyframe, so this divides `SEGMENT_SECONDS` evenly.
const KEYFRAME_SECONDS: u32 = 2;

/// What the ladder asks of the encoder beyond the source itself and the MP4's
/// parameters: the part of [`cache::ladder_params`] a rendition key needs,
/// since the rungs and the probed source follow from those.
pub(crate) fn recipe_params(config: &VideoCompressionConfig) -> serde_json::Value {
    serde_json::json!({
        "hls_max_file_mb": config.hls_max_file_mb,
        "segment_seconds": SEGMENT_SECONDS,
        "keyframe_seconds": KEYFRAME_SECONDS,
        "format": cache::LADDER_FORMAT,
    })
}

/// The audio settings for a group: (kbps, channels). Read off the first rung
/// carrying it, so the ladder table stays the only statement of policy.
fn audio_settings(rungs: &[VideoRung], group: AudioGroup) -> (u32, u32) {
    rungs
        .iter()
        .find(|r| r.audio_group() == group)
        .map(|r| (r.audio_kbps, r.audio_channels))
        .unwrap_or((32, 1))
}

/// Build the full ffmpeg argument list for an HLS ladder encode.
///
/// Pure so tests can assert the command line without spawning ffmpeg.
/// `out_dir` is the ladder's own directory, e.g. `/site/assets/clip.hls`;
/// every name inside it is constant, which is what makes a cached ladder
/// relocatable — see [`moss_core::asset_paths::to_hls_dir`].
///
/// `display` is the source's display size ([`SourceVideo::display`]). Each
/// rung's frame is that shape fitted into the rung's box with square pixels
/// ([`VideoRung::fitted_frame`]), written as explicit numbers: a source of
/// another aspect ratio keeps it, and a pixel aspect ratio it declares is
/// baked into the picture instead of carried through as anamorphic video.
pub fn build_hls_args(
    input: &str,
    out_dir: &str,
    rungs: &[VideoRung],
    display: (u32, u32),
    source_fps: f64,
    has_audio: bool,
    preset: &str,
    encode_threads: u32,
) -> Vec<String> {
    let n = rungs.len();

    // One decode, fanned out. Frame rate is only ever reduced: forcing 30 on a
    // 24 fps source would duplicate frames and spend bitrate on them.
    let mut filter = format!("[0:v]split={n}");
    for i in 0..n {
        filter.push_str(&format!("[s{i}]"));
    }
    filter.push(';');
    for (i, rung) in rungs.iter().enumerate() {
        let (w, h) = rung.fitted_frame(display);
        filter.push_str(&format!("[s{i}]scale={w}:{h},setsar=1"));
        if source_fps > rung.fps as f64 {
            filter.push_str(&format!(",fps={}", rung.fps));
        }
        filter.push_str(&format!("[v{i}];"));
    }
    filter.pop();

    let mut args: Vec<String> = vec![
        "-i".into(),
        input.into(),
        "-filter_complex".into(),
        filter,
        "-threads".into(),
        encode_threads.to_string(),
    ];

    let mut var_map: Vec<String> = Vec::new();
    for (i, rung) in rungs.iter().enumerate() {
        let gop = (KEYFRAME_SECONDS * rung.fps).to_string();
        args.extend([
            "-map".into(),
            format!("[v{i}]"),
            format!("-c:v:{i}"),
            "libx264".into(),
        ]);
        args.extend(ffmpeg::rate_control_args(&format!(":v:{i}"), rung.video_kbps));
        args.extend([
            format!("-g:v:{i}"),
            gop.clone(),
            format!("-keyint_min:v:{i}"),
            gop,
            // Without this, x264 inserts a keyframe at any hard cut, which
            // lands segment boundaries at different times on different rungs.
            format!("-sc_threshold:v:{i}"),
            "0".into(),
            format!("-pix_fmt:v:{i}"),
            "yuv420p".into(),
            format!("-profile:v:{i}"),
            "high".into(),
            format!("-preset:v:{i}"),
            preset.into(),
        ]);
        // A silent source declares no group: naming one that no
        // `#EXT-X-MEDIA` defines leaves a master playlist a player cannot
        // resolve.
        var_map.push(if has_audio {
            format!("v:{i},agroup:{},name:v{i}", rung.audio_group().as_str())
        } else {
            format!("v:{i},name:v{i}")
        });
    }

    if has_audio {
        for (j, group) in audio_groups(rungs).into_iter().enumerate() {
            let (kbps, channels) = audio_settings(rungs, group);
            args.extend([
                "-map".into(),
                "a:0".into(),
                format!("-c:a:{j}"),
                "aac".into(),
                format!("-b:a:{j}"),
                format!("{kbps}k"),
                format!("-ac:a:{j}"),
                channels.to_string(),
            ]);
            // `default:yes` on each group: a group with no default leaves the
            // player without a rendition to pick within it.
            var_map.push(format!(
                "a:{j},agroup:{},name:{},default:yes",
                group.as_str(),
                group.as_str()
            ));
        }
    }

    args.extend([
        "-var_stream_map".into(),
        var_map.join(" "),
        "-f".into(),
        "hls".into(),
        "-hls_time".into(),
        SEGMENT_SECONDS.to_string(),
        "-hls_playlist_type".into(),
        "vod".into(),
        "-hls_segment_type".into(),
        "fmp4".into(),
        // One file per rung, addressed by `#EXT-X-BYTERANGE`, with
        // `#EXT-X-MAP` byte-ranging the init segment out of the same file.
        // 6 rungs stay 6 files instead of dozens.
        "-hls_flags".into(),
        "single_file".into(),
        "-master_pl_name".into(),
        HLS_MASTER_NAME.into(),
        "-hls_segment_filename".into(),
        format!("{out_dir}/%v.m4s"),
        "-y".into(),
        format!("{out_dir}/%v.m3u8"),
    ]);
    args
}

/// The files that count as `ladder_dir`'s HLS ladder — read from its own
/// `master.m3u8`, not assumed from a table and not trusted from whatever
/// else happens to sit in the directory.
///
/// `master.m3u8` is the one file every ladder-producing path (a fresh
/// encode, a cache hit, a legacy-migrated re-encode, a staging heal) writes
/// LAST and atomically — `link_members`'s own gate-last ordering exists so
/// that its mere presence already means everything it references landed
/// first. By the time it exists, its own references are ground truth for
/// what the ladder actually is, independent of how it got there and
/// independent of what an earlier, bigger (or differently-shaped) ladder in
/// the same directory might still be sitting beside it — a shrunk ladder's
/// dropped rung is never one of these references, so a reader that asks
/// THIS function instead of the directory never learns about it.
///
/// Parsing the real file, rather than reconstructing a member list from a
/// guessed rung count via [`moss_core::asset_paths::hls_members`], is what
/// keeps this right for a ladder that table did not produce: an older
/// site's cache can hold a ladder encoded under a table this build no
/// longer carries, and a future release may carry one this build has never
/// seen. `hls_members` still owns the ENCODER's naming — what a fresh
/// encode writes; this function owns reading back whatever is actually on
/// disk, whichever table wrote it.
///
/// Every reference is paired with its `.m4s` sibling by a plain extension
/// swap, not by re-deriving a rung table: `-hls_flags single_file` names a
/// stream's segment file with the SAME `%v` identifier as its playlist
/// (`build_hls_args`'s own `-hls_segment_filename {out_dir}/%v.m4s` beside
/// the `{out_dir}/%v.m3u8` output), so the pairing holds for a video rung or
/// an audio rendition alike, and for a silent source's ladder (no audio
/// rendition referenced at all) exactly as for one with audio.
///
/// `None` only when the gate is POSITIVELY absent
/// ([`crate::build::icloud::is_definitely_absent`]) — the caller's own
/// gate-presence check already means this should be rare, but it is what a
/// genuinely half-written ladder (mid first encode) looks like, and it must
/// read as "nothing to advertise yet," same as before this function
/// existed. Any OTHER read failure — a permission error, a still-syncing
/// iCloud placeholder, `master.m3u8` displaced by a directory — is not
/// evidence of absence (`io_utils::Presence`'s whole distinction; see its
/// own doc), so it falls back to [`directory_listing`] instead: presence-
/// based and conservative, it may include a surplus a smaller ladder left
/// behind, but unlike `None` it can never drop a real member. Reading the
/// whole ladder as gone on a transient error is worse than the bug this
/// function exists to fix — the manifest would drop every member this
/// build, and a later permitted sweep could then delete a perfectly good
/// ladder that nothing ever re-registers.
pub(crate) fn ladder_members_from_master(ladder_dir: &Path) -> Option<Vec<String>> {
    let master_path = ladder_dir.join(HLS_MASTER_NAME);
    let master = match std::fs::read_to_string(&master_path) {
        Ok(content) => content,
        Err(e) if crate::build::icloud::is_definitely_absent(&master_path, &e) => return None,
        Err(e) => {
            log::info!(
                "HLS ladder: {} unreadable ({e}) — not evidence it's gone, \
                 falling back to a directory listing so a real member is never dropped",
                master_path.display()
            );
            return Some(directory_listing(ladder_dir));
        }
    };
    Some(members_named_by(&master))
}

/// The ladder files a master playlist's text names, the master included.
pub(crate) fn members_named_by(master: &str) -> Vec<String> {
    let mut members = vec![HLS_MASTER_NAME.to_string()];
    let mut after_stream_inf = false;
    for raw in master.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(uri) = line.starts_with("#EXT-X-MEDIA").then(|| attr(line, "URI")).flatten() {
            push_member_pair(&mut members, uri);
        }
        if line.starts_with('#') {
            after_stream_inf = line.starts_with("#EXT-X-STREAM-INF");
            continue;
        }
        // The only bare (non-comment) line a VOD multivariant playlist has
        // is a variant's playlist URI, immediately after its own
        // #EXT-X-STREAM-INF.
        if after_stream_inf {
            push_member_pair(&mut members, line);
        }
        after_stream_inf = false;
    }
    members
}

/// The pre-census fallback for a `master.m3u8` that exists but could not be
/// read as a file: every name directly inside `ladder_dir`, exactly what
/// `register_existing_ladders` trusted before this module could ask the
/// gate instead. Deliberately unfiltered by membership — a name that turns
/// out to be a surplus rung costs far less than a real member silently
/// dropped from the manifest over a permission error or a mid-sync file.
fn directory_listing(ladder_dir: &Path) -> Vec<String> {
    std::fs::read_dir(ladder_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect()
}

/// `playlist` (a `.m3u8` reference read out of a master playlist) plus its
/// same-stem `.m4s` segment file — see [`ladder_members_from_master`]'s own
/// doc for why the pairing is exact rather than assumed.
///
/// `playlist` must be a plain file name. Both callers only ever
/// `ladder_dir.join(name)` with no further check of their own, so an
/// absolute path, a path carrying a separator, or a bare `..` — anything a
/// crafted or corrupt `master.m3u8` could use to name a file outside
/// `ladder_dir` — is ignored rather than trusted.
fn push_member_pair(members: &mut Vec<String>, playlist: &str) {
    if playlist.is_empty() || playlist == ".." || playlist.contains('/') || playlist.contains('\\') {
        return;
    }
    if let Some(stem) = playlist.strip_suffix(".m3u8") {
        members.push(format!("{stem}.m4s"));
    }
    members.push(playlist.to_string());
}

/// The bare filenames a real encode of `rungs` actually writes for a source
/// whose audio stream is (or isn't) present — [`hls_members`]'s table-only
/// census narrowed to match `has_audio`.
///
/// `hls_members` cannot know this: it takes only `rungs`, so it always lists
/// every rung's audio group. `build_hls_args` already stops mapping `a:0` and
/// naming an audio group in `-var_stream_map` once `has_audio` is false (a
/// silent source declares no group a player could resolve), so a real encode
/// never writes `alo.*`/`ahi.*` for one. Every caller that reads those bytes
/// back — storing them in the object store, relying on a cached record's own
/// file count, building the delivery census — needs the narrowed list, or it
/// tries to read files ffmpeg was correctly never asked to write.
fn ladder_members(rungs: &[VideoRung], has_audio: bool) -> Vec<String> {
    let members = hls_members(rungs);
    if has_audio {
        return members;
    }
    let audio_names: Vec<String> = audio_groups(rungs)
        .into_iter()
        .flat_map(|g| [format!("{}.m3u8", g.as_str()), format!("{}.m4s", g.as_str())])
        .collect();
    members.into_iter().filter(|m| !audio_names.contains(m)).collect()
}

/// Encode the HLS ladder for a source, beside its progressive MP4.
///
/// Encodes the rungs it is given and returns the files it wrote. It does not
/// decide whether a ladder is warranted — [`produce_ladder`] owns that, so the
/// rule lives in one place instead of being checked here and there.
///
/// The master playlist is rewritten on the way out: each variant declares
/// what its segments measure plus the audio it plays, and the playlist carries
/// `EXT-X-INDEPENDENT-SEGMENTS`, which ffmpeg will not emit for this shape.
#[allow(clippy::too_many_arguments)]
pub fn encode_ladder(
    ffmpeg_bin: &Path,
    source: &Path,
    out_dir: &Path,
    rungs: &[VideoRung],
    probe: &SourceVideo,
    config: &VideoCompressionConfig,
    progress: Option<&dyn Fn(f64)>,
    registry: Option<&ChildProcessRegistry>,
    cancel_flag: Option<&AtomicBool>,
) -> Result<Vec<String>, String> {
    if cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
        return Err("Cancelled".to_string());
    }

    let dir_str = out_dir.to_str().ok_or("Invalid output directory")?;
    crate::build::io_utils::create_output_dir_all(out_dir)
        .map_err(|e| format!("Failed to create output directory: {}", e))?;

    let args = build_hls_args(
        source.to_str().ok_or("Invalid input path")?,
        dir_str,
        rungs,
        probe.display(),
        probe.fps,
        probe.has_audio,
        &config.preset,
        config.encode_threads,
    );
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();

    let noop = |_: f64| {};
    let on_progress: &dyn Fn(f64) = progress.unwrap_or(&noop);

    let out = spawn_ffmpeg_streaming(
        ffmpeg_bin,
        &arg_refs,
        probe.duration_secs,
        on_progress,
        registry,
        cancel_flag,
    )?;
    if !out.status.success() {
        return Err(format!(
            "HLS ladder encode failed for {}: {}",
            source.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    let master_path = out_dir.join(HLS_MASTER_NAME);
    let master = std::fs::read_to_string(&master_path)
        .map_err(|e| format!("Failed to read master playlist: {}", e))?;
    let patched = patch_master(&master, rungs, |playlist| {
        segment_rates(&std::fs::read_to_string(out_dir.join(playlist)).ok()?)
    });
    if patched != master {
        // The encode that just finished wrote this file into its own scratch
        // directory; the object store copies it out afterwards. Never a vault
        // path, so never evictable.
        // allow:raw_write ffmpeg scratch directory, not .moss/build.nosync/
        std::fs::write(&master_path, patched)
            .map_err(|e| format!("Failed to write master playlist: {}", e))?;
    }

    // Every name inside the directory is constant, so the census is the same
    // list wherever the ladder lands — that is what lets a cached ladder be
    // relinked under a renamed video without rewriting a playlist. Narrowed
    // by `probe.has_audio`: a silent source's encode above never wrote an
    // audio group, so this must not claim one either.
    Ok(ladder_members(rungs, probe.has_audio))
}

#[cfg(test)]
#[path = "hls_tests.rs"]
mod hls_tests;

/// Produce the ladder for one video: cache lookup, encode on a miss, link
/// every file into staging, and hand back the transform entries.
///
/// The worker calls only this. Splitting it the other way — the worker
/// orchestrating a ladder's files while `hls.rs` owns only the command line —
/// would put the naming scheme in two places, and the master playlist's
/// references are exactly what a naming disagreement breaks.
///
/// `Ok(None)` means no ladder was produced and none is owed: the source fills
/// fewer than two rungs — too small for a second rung, so long that even its
/// bottom rung's file only clears `config.hls_max_file_mb` by shipping alone,
/// or long enough that the budget drops the rungs that would reach the
/// progressive file's size (`video_ladder_rungs_within` then leaves only the
/// bottom rung, because a ladder smaller than that file would replace it with
/// a smaller picture).
/// That is the honest resolution of "`EncodePlan::KeepOriginal` cannot survive HLS" —
/// segmenting is mandatory, so shipping the source bytes as a ladder is not
/// available, but *not building one* is: a ladder is a choice between rungs,
/// and one rung is three extra files offering a player nothing to switch to.
/// The progressive MP4 already serves it.
///
/// An `Err` means the ladder failed but the video did
/// not — the progressive MP4 is still the page's video, so the caller logs and
/// carries on rather than failing the conversion.
///
/// Caching is per file rather than per ladder. Each output is content-addressed
/// under its own transform name (`video/hls/v0.m3u8`), which needs no new cache
/// machinery, and a partial ladder is treated as a miss: a ladder's files that
/// reference each other are only valid all together.
///
/// `ladder_dir` is the video's own `<stem>.hls` directory in staging. Every
/// name inside it is a constant, so the bytes never mention the video's name
/// and a cache hit can be relinked under a renamed source unchanged.
#[allow(clippy::too_many_arguments)]
pub(crate) fn produce_ladder(
    ffmpeg: &FFmpegManager,
    source_file: &Path,
    source_oid: &str,
    served_mp4_bytes: u64,
    ladder_dir: &Path,
    temp_dir: &Path,
    transforms: &TransformCache,
    config: &VideoCompressionConfig,
    progress: Option<&dyn Fn(f64)>,
    registry: Option<&ChildProcessRegistry>,
    cancel_flag: Option<&AtomicBool>,
) -> Result<Option<Vec<(String, TransformEntry)>>, String> {
    let objects = transforms.objects();

    // A clip too small to be worth a ladder gets none, and a ladder an earlier
    // build made for it is not offered either. Asked first, of the bytes the
    // page serves, so a cache hit cannot bring one back.
    if !moss_core::asset_paths::video_ladder_owed(served_mp4_bytes) {
        return Ok(None);
    }

    // The cache is consulted before the source is touched. A cached ladder is
    // a ladder's finished files and nothing about them needs re-reading the
    // source — and on an evicted cloud vault, probing first would turn a build
    // that has everything it needs into a download.
    let (members, oids, params) = if let Some(hit) = cached_ladder(transforms, source_oid, config) {
        hit
    } else {
        if no_ladder_recorded(transforms, source_oid, config, served_mp4_bytes) {
            return Ok(None);
        }
        let probe = ffmpeg.probe_source(source_file)?;
        let width_rungs = video_ladder_rungs(probe.display());
        let rungs = effective_rungs(&probe, config);
        if rungs.len() < width_rungs.len() {
            // The reader who needs this line is the one wondering why a
            // long video's top quality, or its whole ladder, is missing.
            log::info!(
                "HLS ladder for {}: kept {} of {} size-eligible rungs (the {} MiB per-file \
                 budget dropped the larger ones; one rung means no ladder)",
                source_file.display(),
                rungs.len(),
                width_rungs.len(),
                config.hls_max_file_mb,
            );
        }
        if rungs.len() < 2 {
            return Ok(None);
        }
        // `hls_members` is the one owner of the naming scheme: the scratch
        // names, the staging names and the cache keys are all this same
        // list, narrowed by `ladder_members` to drop the audio group a
        // silent source's encode never writes. The scratch directory can
        // be named anything, because nothing inside the ladder refers to
        // the directory it sits in.
        let scratch = temp_dir.join(format!("hls-{}", uuid::Uuid::new_v4()));
        let result = encode_ladder(
            Path::new(ffmpeg.bin_path()),
            source_file,
            &scratch,
            &rungs,
            &probe,
            config,
            progress,
            registry,
            cancel_flag,
        );
        // Only now are the rungs' real sizes known. Rungs larger than the file
        // the page already serves are dropped, and what is left is cached, so
        // the next build neither re-encodes nor offers them.
        let kept = result.and_then(|_written| keep_rungs_within(&scratch, &rungs, probe.has_audio, served_mp4_bytes));
        let stored: Result<Option<(Vec<String>, Vec<String>, serde_json::Value)>, String> = kept.and_then(|n| {
            if n < 2 {
                return Ok(None);
            }
            let rungs = &rungs[..n];
            let members = ladder_members(rungs, probe.has_audio);
            let oids = members
                .iter()
                .map(|name| objects.store_file(&scratch.join(name)))
                .collect::<Result<Vec<String>, String>>()?;
            Ok(Some((members, oids, ladder_params(config, rungs, &probe))))
        });
        // allow:unlink ladder scratch this call created under cache/tmp
        let _ = crate::build::io_utils::remove_output_dir_all(&scratch);
        match stored? {
            Some(ladder) => ladder,
            None => {
                log::info!(
                    "HLS ladder for {}: fewer than two rungs are smaller than the {} byte file the page serves; none written",
                    source_file.display(),
                    served_mp4_bytes,
                );
                return Ok(None);
            }
        }
    };
    Ok(Some(link_members(objects, ladder_dir, &members, oids, &params)?))
}

/// How many of `rungs`, from the lowest, a just-encoded ladder in `dir` keeps:
/// those whose video and audio bytes together do not exceed `served_mp4_bytes`,
/// stopping at the first that does (a rung above it only grows). The master
/// playlist is rewritten to name only the kept rungs, so the files of the
/// others are never stored or linked.
fn keep_rungs_within(dir: &Path, rungs: &[VideoRung], has_audio: bool, served_mp4_bytes: u64) -> Result<usize, String> {
    let len = |name: String| std::fs::metadata(dir.join(name)).map(|m| m.len()).map_err(|e| e.to_string());
    let mut kept = 0;
    for (i, rung) in rungs.iter().enumerate() {
        let audio = if has_audio { len(format!("{}.m4s", rung.audio_group().as_str()))? } else { 0 };
        if len(format!("v{i}.m4s"))? + audio > served_mp4_bytes {
            break;
        }
        kept = i + 1;
    }
    if kept >= 2 && kept < rungs.len() {
        let path = dir.join(HLS_MASTER_NAME);
        let master = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        // allow:raw_write ffmpeg scratch directory, not .moss/build.nosync/
        std::fs::write(&path, master::keep_first_rungs(&master, kept)).map_err(|e| e.to_string())?;
    }
    Ok(kept)
}

/// Link every member of a resolved ladder (cache hit or fresh encode alike)
/// into `ladder_dir`, building the `TransformEntry` each file owns.
///
/// The one home for this loop: `produce_ladder`'s tail and the staging
/// self-heal (`heal_cached_ladder` below, called from `VideoStore::stage` in
/// video.rs) both relink a resolved `(members, oids)` pair the same way, so
/// the naming/linking scheme has one copy rather than two that could drift.
fn link_members(
    objects: &crate::build::cache::ObjectStore,
    ladder_dir: &Path,
    members: &[String],
    oids: Vec<String>,
    params: &serde_json::Value,
) -> Result<Vec<(String, TransformEntry)>, String> {
    let mut entries = Vec::with_capacity(oids.len());
    let pairs: Vec<(&String, String)> = members.iter().zip(oids).collect();
    // Link every member EXCEPT the gate first, and the gate (`master.m3u8`)
    // last. `heal_ladder` (video.rs) and `register_existing_ladders` both
    // read the gate's mere presence as "this ladder is complete" — `hls_
    // members`' own documented order puts the gate FIRST, so linking in
    // that order would leave it down, advertising a complete ladder, the
    // moment a link partway through the rest fails (an evicted/vacuumed
    // blob, disk full, any I/O error) — and neither reader would ever
    // notice the hole or retry it: a permanent 404 on whatever segment
    // never arrived. `hls_members`' own order is untouched; only the LINK
    // order differs from it, here.
    let ordered = pairs
        .iter()
        .filter(|(name, _)| name.as_str() != HLS_MASTER_NAME)
        .chain(pairs.iter().filter(|(name, _)| name.as_str() == HLS_MASTER_NAME));
    for (name, oid) in ordered {
        let target = ladder_dir.join(name.as_str());
        objects
            .link_to(oid, &target)
            .map_err(|e| format!("Failed to link {}: {}", target.display(), e))?;
        let size = objects
            .get_path(oid)
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        entries.push((
            transform_name(name),
            TransformEntry {
                validation: None,
                oid: oid.clone(),
                size,
                params: params.clone(),
            },
        ));
    }
    Ok(entries)
}

/// What the staging self-heal should do about one video's HLS ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LadderHeal {
    /// The gate is there, or there is no cached ladder at all for this
    /// source (no `video/hls/` keys in its record) — nothing to heal, and
    /// nothing wrong: a source with no ladder is an everyday outcome, owned
    /// by the normal conversion path, not a defect this heal reports on.
    Nothing,
    /// A complete cached ladder was found and relinked.
    Healed,
    /// The record holds `video/hls/` keys, but this no-probe path can't
    /// vouch for them — a record keyed before the current ladder format, or
    /// any other reason `cached_ladder` misses while ladder keys are still
    /// there. The caller must NOT read the item as fine: it needs a real
    /// dispatch, where `produce_ladder` probes the source and re-encodes it.
    NeedsDispatch,
}

/// Relink an already-cached ladder into staging without touching ffmpeg or a
/// temp directory — the staging self-heal's counterpart to `produce_ladder`'s
/// cache-hit branch, for the one output `cas_heal::rematerialize` cannot cover
/// because a ladder is several cross-referencing files, not one.
pub(crate) fn heal_cached_ladder(
    transforms: &TransformCache,
    source_oid: &str,
    ladder_dir: &Path,
    config: &VideoCompressionConfig,
) -> Result<LadderHeal, String> {
    let Some((members, oids, params)) = cached_ladder(transforms, source_oid, config) else {
        let has_ladder_keys = transforms
            .get_with(source_oid, crate::build::cache::RecordMode::Request)
            .is_some_and(|record| record.transforms.keys().any(|k| k.starts_with(HLS_TRANSFORM_PREFIX)));
        return Ok(if has_ladder_keys { LadderHeal::NeedsDispatch } else { LadderHeal::Nothing });
    };
    link_members(transforms.objects(), ladder_dir, &members, oids, &params)?;
    Ok(LadderHeal::Healed)
}

/// The one owner of the transform-cache key prefix every HLS ladder file's
/// entry is stored under — the ladder-record writers and cache-key
/// filters use this rather than repeating the literal, so there is one place
/// where "is this key part of some video's ladder?" is answered.
pub(crate) const HLS_TRANSFORM_PREFIX: &str = "video/hls/";

/// The cache key for one file of a ladder. The name is a constant, so the key
/// says nothing about which video it belongs to beyond the record it sits in.
/// Not `pub`: the child module `cache` reaches it via `super::transform_name`
/// (Rust privacy already grants a submodule access to its parent's private
/// items), so `cached_ladder` builds the same keys this
/// module's own `link_members` does — one naming scheme, not two.
fn transform_name(member: &str) -> String {
    format!("{HLS_TRANSFORM_PREFIX}{member}")
}

/// `produce_ladder`, then the cache record brought in line with its answer:
/// a ladder is recorded as a set (`record_ladder`), no ladder clears what an
/// earlier build recorded. Returns `(bare member filename, CAS oid)` for every
/// file linked, named as `asset_paths::hls_members` names them; empty when no
/// ladder is owed.
pub(crate) fn produce_and_record_ladder(
    ffmpeg: &FFmpegManager,
    source_file: &Path,
    source_oid: &str,
    served_mp4_bytes: u64,
    ladder_dir: &Path,
    temp_dir: &Path,
    transforms: &TransformCache,
    config: &VideoCompressionConfig,
    progress: Option<&dyn Fn(f64)>,
    registry: Option<&ChildProcessRegistry>,
    cancel_flag: Option<&AtomicBool>,
) -> Result<Vec<(String, String)>, String> {
    let Some(entries) = produce_ladder(
        ffmpeg,
        source_file,
        source_oid,
        served_mp4_bytes,
        ladder_dir,
        temp_dir,
        transforms,
        config,
        progress,
        registry,
        cancel_flag,
    )?
    else {
        clear_stale_ladder(transforms, source_oid, source_file);
        record_no_ladder(transforms, source_oid, source_file, config, served_mp4_bytes);
        return Ok(Vec::new());
    };
    let bare = entries
        .iter()
        .filter_map(|(name, entry)| name.strip_prefix(HLS_TRANSFORM_PREFIX).map(|b| (b.to_string(), entry.oid.clone())))
        .collect();
    record_ladder(transforms, source_oid, source_file, entries);
    Ok(bare)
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
    transforms: &TransformCache,
    source_oid: &str,
    source_file: &Path,
    entries: impl IntoIterator<Item = (String, TransformEntry)>,
) {
    crate::build::media::video::mutate_transform_record(transforms, source_oid, source_file, |record| {
        record.transforms.retain(|k, _| !k.starts_with(HLS_TRANSFORM_PREFIX) && k != NO_LADDER_KEY);
        record.transforms.extend(entries);
    });
}

/// The record key holding the answer "no ladder", so a clip whose ladder keeps
/// fewer than two rungs is not encoded again by every new run. It sits outside
/// `video/hls/`, so [`clear_stale_ladder`] leaves it and the rung census
/// ([`cache::record_rung_count`]) never counts it.
const NO_LADDER_KEY: &str = "video/no-ladder";

/// What the "no ladder" answer depends on: the ladder's recipe and table, the
/// per-file budget, and the size of the MP4 the page serves.
fn no_ladder_params(config: &VideoCompressionConfig, served_mp4_bytes: u64) -> serde_json::Value {
    serde_json::json!({
        "preset": config.preset,
        "format": cache::LADDER_FORMAT,
        "ladder": moss_core::asset_paths::video_ladder_fingerprint(),
        "max_file_mb": config.hls_max_file_mb,
        "served_bytes": served_mp4_bytes,
    })
}

fn no_ladder_recorded(transforms: &TransformCache, source_oid: &str, config: &VideoCompressionConfig, served_mp4_bytes: u64) -> bool {
    transforms
        .get_with(source_oid, crate::build::cache::RecordMode::Request)
        .and_then(|record| record.transforms.get(NO_LADDER_KEY).map(|e| e.params == no_ladder_params(config, served_mp4_bytes)))
        .unwrap_or(false)
}

/// Remember that this source, at this served size, has no ladder. A clip under
/// the byte limit is not recorded: asking is free.
fn record_no_ladder(transforms: &TransformCache, source_oid: &str, source_file: &Path, config: &VideoCompressionConfig, served_mp4_bytes: u64) {
    if !moss_core::asset_paths::video_ladder_owed(served_mp4_bytes) || no_ladder_recorded(transforms, source_oid, config, served_mp4_bytes) {
        return;
    }
    let params = no_ladder_params(config, served_mp4_bytes);
    // The record's entries each name a blob, so the answer is stored as one.
    let Ok(oid) = transforms.objects().store_bytes(params.to_string().as_bytes()) else { return };
    let size = params.to_string().len() as u64;
    crate::build::media::video::mutate_transform_record(transforms, source_oid, source_file, |record| {
        record.transforms.insert(NO_LADDER_KEY.to_string(), TransformEntry { validation: None, oid, size, params });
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
pub(crate) fn clear_stale_ladder(
    transforms: &TransformCache,
    source_oid: &str,
    source_file: &Path,
) {
    let Some(record) = transforms.get_with(source_oid, crate::build::cache::RecordMode::Request) else {
        return;
    };
    if !record.transforms.keys().any(|k| k.starts_with(HLS_TRANSFORM_PREFIX)) {
        return;
    }
    crate::build::media::video::mutate_transform_record(transforms, source_oid, source_file, |record| {
        record.transforms.retain(|k, _| !k.starts_with(HLS_TRANSFORM_PREFIX));
    });
}

mod cache;
pub(crate) use cache::{effective_rungs, ladder_params};
use cache::cached_ladder;
// Test-only: video.rs's own staging-heal test needs the same real legacy
// shapes hls_tests.rs's migration tests do — see `cache::legacy_form_params`.
#[cfg(test)]
pub(crate) use cache::{legacy_form_params, master_naming, LegacyShape};

/// Register every ladder already present in `staging`, returning how many.
///
/// A ladder is registered during video conversion, which runs *after* the HTML
/// is rendered, so the render that follows the encode has to learn of it some
/// other way. The app shares one `AssetRegistry` across rebuilds, but `moss
/// build` gets a fresh registry per process, so without this it would emit
/// ladder markup on *no* render, ever: seventeen files per video, encoded and
/// uploaded and referenced by nothing. This is how the second pass of a
/// one-shot build (`build::media::promise`) and every warm build find the
/// ladders already on disk.
///
/// Read off disk rather than out of the transform cache, and the trade is one
/// build of latency for never being wrong. The cache knows a ladder exists
/// sooner — it is what causes this build to link the files into staging — so a
/// cache-sourced answer would emit markup one build earlier on a fresh checkout
/// with a warm cache. But what makes an emitted URL true is a file at that URL,
/// and only disk answers that question. The `master.m3u8` is the
/// gate: `hls_master_stem` is what marks a stem as laddered, and a directory
/// without one is a half-written ladder that must not be advertised.
///
/// The gate is also, now, the CENSUS: what gets registered is exactly
/// [`ladder_members_from_master`]'s reading of the gate's own references,
/// filtered to what is actually present, never a raw directory listing. A
/// bigger, earlier ladder can leave a now-dropped rung's files sitting right
/// beside a smaller one's — nothing physically removes them, since deleting
/// out from under a background encode that might still be mid-`link_members`
/// on the very same directory is its own hazard — so the directory itself is
/// not a trustworthy membership list; the master playlist that gates it is.
///
/// `set_pending` here has no paired `set_source_passthrough`, which every other
/// caller does have. That pairing exists so a variant requested before it is
/// encoded serves the original bytes; here the file is already on disk, so the
/// passthrough branch is unreachable by construction.
pub fn register_existing_ladders(
    staging: &Path,
    registry: &crate::types::assets::AssetRegistry,
) -> usize {
    let mut found = 0;
    for entry in walkdir::WalkDir::new(staging)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_dir())
    {
        let dir = entry.path();
        if dir.extension().and_then(|e| e.to_str()) != Some("hls") {
            continue;
        }
        let Some(members) = ladder_members_from_master(dir) else {
            continue;
        };
        let Ok(rel_dir) = dir.strip_prefix(staging) else {
            continue;
        };
        // A ladder left from before the clip was under the limit is not
        // registered, so nothing names it.
        if std::fs::metadata(dir.with_extension("mp4")).is_ok_and(|m| !moss_core::asset_paths::video_ladder_owed(m.len())) {
            continue;
        }
        for name in members {
            // Present-on-disk, same standard `present_video_output_keys`
            // (video.rs) holds its own reading of this same census to: the
            // gate vouches for what SHOULD be there, not for a read that
            // raced a write and lost.
            if !dir.join(&name).is_file() {
                continue;
            }
            // Bare, like every other registry writer. The key space no longer
            // has to be guessed — `variant_key` normalizes both forms — so this
            // takes the form the rest of the tree uses.
            let url = format!("{}/{}", moss_core::slug::slashed(rel_dir), name);
            registry.set_pending(url.clone(), None, None);
            registry.set_ready(url);
        }
        found += 1;
    }
    found
}
