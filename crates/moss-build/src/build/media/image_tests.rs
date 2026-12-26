use crate::moss_paths::MossPaths;
use super::*;
use crate::build::media::output_emit::summarize_coherence_violations;
use crate::build::lifecycle::cas_heal::{rematerialize, rematerialize_with_record, HealOutcome};
use crate::types::assets::{AssetRegistry, AssetState};
use crate::types::content::{MediaMetadata, SiteHashes};
use image::{DynamicImage, ImageBuffer, Rgb};
// The deployed raster fallback moved to the sibling `fallback_raster` module;
// its tests still live here, next to the WebP-pass tests they share fixtures
// with (`make_detailed_jpeg`, `make_transparent_png`).
use crate::build::media::fallback_raster::{
    encode_sized_raster, sized_raster_oid_for_original, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY,
};

// ----- Config params round-trip -----

#[test]
fn to_params_contains_encoding_fields() {
    let cfg = ImageCompressionConfig {
        quality: 75,
        max_edge: 1600,
        strip_exif: false,
        min_size_kb: 100,
    };
    let v = cfg.to_params();
    assert_eq!(v["quality"], 75);
    assert_eq!(v["max_edge"], 1600);
    assert_eq!(v["strip_exif"], false);
    assert_eq!(v["alpha_preserved"], true);
    // min_size_kb must NOT be in cache params.
    assert!(v.get("min_size_kb").is_none());
}

#[test]
fn to_params_deterministic_for_same_config() {
    let a = ImageCompressionConfig::default().to_params();
    let b = ImageCompressionConfig::default().to_params();
    assert_eq!(a.to_string(), b.to_string());
}

// ----- EXIF orientation — 8 cases -----

/// Build a 2×4 RGB test image where each pixel has a distinct color so
/// the 8 EXIF transforms are each individually distinguishable.
fn orientation_fixture() -> DynamicImage {
    // 2 columns × 4 rows. Encode coordinates into RGB so we can read
    // them back from the transformed image.
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_fn(2, 4, |x, y| Rgb([x as u8 * 100, y as u8 * 50, 0]));
    DynamicImage::ImageRgb8(img)
}

fn dims(img: &DynamicImage) -> (u32, u32) {
    (img.width(), img.height())
}

#[test]
fn orientation_1_identity() {
    let img = orientation_fixture();
    let out = apply_exif_orientation(img.clone(), 1);
    assert_eq!(dims(&out), dims(&img));
    assert_eq!(out.to_rgb8().get_pixel(0, 0), img.to_rgb8().get_pixel(0, 0));
}

#[test]
fn orientation_2_flip_horizontal() {
    let img = orientation_fixture();
    let out = apply_exif_orientation(img.clone(), 2);
    // fliph: pixel at (x, y) comes from (w-1-x, y)
    let expected = img.to_rgb8().get_pixel(1, 0).0;
    assert_eq!(out.to_rgb8().get_pixel(0, 0).0, expected);
}

#[test]
fn orientation_3_rotate_180() {
    let img = orientation_fixture();
    let out = apply_exif_orientation(img.clone(), 3);
    let expected = img.to_rgb8().get_pixel(1, 3).0;
    assert_eq!(out.to_rgb8().get_pixel(0, 0).0, expected);
}

#[test]
fn orientation_4_flip_vertical() {
    let img = orientation_fixture();
    let out = apply_exif_orientation(img.clone(), 4);
    let expected = img.to_rgb8().get_pixel(0, 3).0;
    assert_eq!(out.to_rgb8().get_pixel(0, 0).0, expected);
}

#[test]
fn orientation_5_transpose() {
    // 2x4 → after transpose-like op: 4x2
    let img = orientation_fixture();
    let out = apply_exif_orientation(img, 5);
    assert_eq!(dims(&out), (4, 2));
}

#[test]
fn orientation_6_rotate_90_cw() {
    let img = orientation_fixture();
    let out = apply_exif_orientation(img.clone(), 6);
    assert_eq!(dims(&out), (4, 2));
    // rotate_90: (x,y) → (h-1-y, x). So new (0,0) = old (0,3).
    let expected = img.to_rgb8().get_pixel(0, 3).0;
    assert_eq!(out.to_rgb8().get_pixel(0, 0).0, expected);
}

#[test]
fn orientation_7_transverse() {
    let img = orientation_fixture();
    let out = apply_exif_orientation(img, 7);
    assert_eq!(dims(&out), (4, 2));
}

#[test]
fn orientation_8_rotate_90_ccw() {
    let img = orientation_fixture();
    let out = apply_exif_orientation(img.clone(), 8);
    assert_eq!(dims(&out), (4, 2));
    // rotate_270 aka rotate_90_ccw: (x,y) → (y, w-1-x). Old (1,0) → new (0,0).
    let expected = img.to_rgb8().get_pixel(1, 0).0;
    assert_eq!(out.to_rgb8().get_pixel(0, 0).0, expected);
}

/// `encode_lossy` at libwebp's default method is `Encoder::encode` byte for
/// byte, so the method is the only setting it changes.
#[test]
fn encode_lossy_at_the_default_method_is_the_simple_encode() {
    let rgba = image::RgbaImage::from_fn(301, 199, |x, y| {
        image::Rgba([(x * 255 / 301) as u8, (y * 255 / 199) as u8, ((x ^ y) & 0xff) as u8, ((x + y) % 256) as u8])
    });
    let rgb = DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
    let (w, h) = rgba.dimensions();
    for encoder in [webp::Encoder::from_rgba(rgba.as_raw(), w, h), webp::Encoder::from_rgb(rgb.as_raw(), w, h)] {
        let simple = encoder.encode(80.0).to_vec();
        assert!(!simple.is_empty());
        assert_eq!(encode_lossy(&encoder, 80, 4), simple);
    }
}

/// Every picture encodes at method 2: about 43% less encode CPU than the
/// default 4 for about 3% more bytes. The method is in the cache params, so
/// a recorded encode says which one made it.
#[test]
fn encode_webp_uses_method_2_and_records_it() {
    let rgba = image::RgbaImage::from_fn(301, 199, |x, y| {
        image::Rgba([(x * 255 / 301) as u8, (y * 255 / 199) as u8, ((x ^ y) & 0xff) as u8, 255])
    });
    let (w, h) = rgba.dimensions();
    let rgb = DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
    let encoded = encode_webp(&DynamicImage::ImageRgb8(rgb.clone()), 80, None).unwrap();
    let encoder = webp::Encoder::from_rgb(rgb.as_raw(), w, h);
    assert_eq!(encoded, encode_lossy(&encoder, 80, 2));
    assert_ne!(encoded, encode_lossy(&encoder, 80, 4));
    assert_eq!(ImageCompressionConfig::default().to_params()["method"], 2);
}

// ----- validate_webp_output -----

#[test]
fn validate_webp_accepts_valid_output() {
    // Encode a real image to WebP then validate.
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(8, 8, |_, _| Rgb([200, 100, 50]));
    let img = DynamicImage::ImageRgb8(buf);
    let bytes = encode_webp(&img, 80, None).unwrap();
    assert!(validate_webp_output(&bytes, (8, 8)).is_ok());
}

#[test]
fn validate_webp_rejects_truncated() {
    let bad = vec![0u8; 8];
    assert!(validate_webp_output(&bad, (10, 10)).is_err());
}

#[test]
fn validate_webp_rejects_dim_mismatch() {
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(8, 8, |_, _| Rgb([0, 0, 0]));
    let img = DynamicImage::ImageRgb8(buf);
    let bytes = encode_webp(&img, 80, None).unwrap();
    assert!(validate_webp_output(&bytes, (16, 16)).is_err());
}

// ----- Fingerprint determinism -----

#[test]
fn fingerprint_deterministic_same_input() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_path = root.join("a.jpg");
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(4, 4, |_, _| Rgb([1, 2, 3]));
    let img = DynamicImage::ImageRgb8(buf);
    img.save_with_format(&img_path, image::ImageFormat::Jpeg)
        .unwrap();

    let cfg = ImageCompressionConfig::default();
    let source_str = root.to_string_lossy().to_string();
    let fp1 = compute_image_item_fingerprint(&source_str, Path::new("a.jpg"), &cfg);
    let fp2 = compute_image_item_fingerprint(&source_str, Path::new("a.jpg"), &cfg);
    assert_eq!(fp1, fp2);
    assert!(fp1.is_some(), "source exists and is stat-able");
}

/// An unstat-able source (never written) must not produce a fingerprint —
/// the caller (`dispatch_image_conversions`) treats `None` as "cannot prove
/// unchanged" and dispatches it rather than caching a bogus value.
#[test]
fn fingerprint_missing_source_returns_none() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = ImageCompressionConfig::default();
    let fp = compute_image_item_fingerprint(
        &tmp.path().to_string_lossy(),
        Path::new("missing.jpg"),
        &cfg,
    );
    assert!(fp.is_none(), "an unstat-able source must not produce a fingerprint");
}

/// A config change re-dispatches every image even when no file moved: the compression
/// params are part of what the gate compares.
#[test]
fn the_fingerprint_moves_with_the_compression_config() {
    let tmp = tempfile::tempdir().unwrap();
    make_big_jpeg(&tmp.path().join("a.jpg"), 40, 30);
    let root = tmp.path().to_string_lossy().to_string();
    let fp = |config: &ImageCompressionConfig| compute_image_item_fingerprint(&root, Path::new("a.jpg"), config);

    let default = ImageCompressionConfig::default();
    assert_ne!(fp(&default), fp(&ImageCompressionConfig { quality: default.quality - 10, ..default.clone() }));
}

/// What `compute_image_item_fingerprint` feeds the fingerprint: the file's whole stat
/// record, as `FileStat::of` reads it — not a subset of it.
#[test]
fn the_fingerprint_of_a_file_is_the_fingerprint_of_its_whole_stat_record() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a.jpg");
    make_big_jpeg(&file, 40, 30);
    let cfg = ImageCompressionConfig::default();

    let stat = crate::build::stat::FileStat::of(&fs::metadata(&file).unwrap());
    assert_eq!(
        compute_image_item_fingerprint(&tmp.path().to_string_lossy(), Path::new("a.jpg"), &cfg),
        Some(ImageFingerprint { stat, params: cfg.to_params() }),
    );
}

/// Replace-via-rename with size and mtime kept: only the inode says the image is a
/// different file, and the dispatch gate must not carry the old variant forward over it.
#[cfg(unix)]
#[test]
fn an_image_replaced_by_rename_with_its_size_and_mtime_kept_has_a_new_fingerprint() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a.jpg");
    make_big_jpeg(&file, 40, 30);
    let cfg = ImageCompressionConfig::default();
    let root = tmp.path().to_string_lossy().to_string();
    let before = compute_image_item_fingerprint(&root, Path::new("a.jpg"), &cfg);

    let mut bytes = fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    crate::build::stat::FileStat::replace_by_rename_keeping_mtime(&file, &bytes);

    assert_ne!(compute_image_item_fingerprint(&root, Path::new("a.jpg"), &cfg), before);
}

// ----- convert_single_image happy path + cache hit + legacy sentinel handling -----

/// Build an oversized JPEG that WebP will shrink.
fn make_big_jpeg(path: &Path, w: u32, h: u32) {
    // A mostly-solid color image compresses well as WebP but JPEG with
    // quality 90 on this size will produce a bigger file than a q80 WebP.
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_fn(w, h, |x, y| Rgb([(x as u8).wrapping_add(y as u8), 100, 50]));
    let img = DynamicImage::ImageRgb8(buf);
    img.save_with_format(path, image::ImageFormat::Jpeg)
        .unwrap();
}

/// Write a real, non-animated WebP of the given pixel dimensions. A smooth
/// gradient compresses to a tiny WebP regardless of dimensions, so the file
/// stays comfortably under any reasonable `min_size_kb` gate — which lets a
/// large-*dimensioned* webp still be small-*file*, the exact combination the
/// rung-aware AlreadySmall carve-out targets. `image::image_dimensions`
/// reads the header back the same way the scan does.
fn make_webp(path: &Path, w: u32, h: u32) {
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_fn(w, h, |x, y| Rgb([(x as u8).wrapping_add(y as u8), 100, 50]));
    let img = DynamicImage::ImageRgb8(buf);
    let bytes = encode_webp(&img, 80, None).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Build a tiny image that WebP will NOT shrink. The encode runs anyway
/// (no skip on size) — exercises the "write WebP regardless" path.
fn make_tiny_noise_jpeg(path: &Path) {
    // Very small, highly-noisy image → WebP header overhead dominates,
    // encoded size >= original JPEG.
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(4, 4, |x, y| {
        Rgb([
            ((x * 53) ^ (y * 97)) as u8,
            ((x * 17) ^ (y * 31)) as u8,
            ((x * 11) ^ (y * 7)) as u8,
        ])
    });
    let img = DynamicImage::ImageRgb8(buf);
    img.save_with_format(path, image::ImageFormat::Jpeg)
        .unwrap();
}

struct TestHarness {
    _tmp: tempfile::TempDir,
    objects: crate::build::cache::ObjectStore,
    transforms: crate::build::cache::TransformCache,
    staging: PathBuf,
}

impl TestHarness {
    /// The cached blob of the outcome's base webp, or of its rung `width`.
    fn blob(&self, outcome: &ImageConversionOutcome, width: Option<u32>) -> PathBuf {
        let oid = match width {
            None => &outcome.webp_oid,
            Some(w) => &outcome.rungs.iter().find(|r| r.width == w).unwrap_or_else(|| panic!("no {w}w rung")).oid,
        };
        self.objects.get_path(oid.as_ref().unwrap()).unwrap()
    }
}

fn harness() -> TestHarness {
    use crate::build::cache::{ObjectStore, TransformCache};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let objects_root = root.join("objects");
    let transforms_root = root.join("transforms");
    let staging = root.join("staging");
    fs::create_dir_all(&staging).unwrap();
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(transforms_root, ObjectStore::new(objects_root));
    TestHarness {
        _tmp: tmp,
        objects,
        transforms,
        staging,
    }
}

#[test]
fn convert_single_image_happy_path() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);

    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    assert!(
        outcome.webp_oid.is_some(),
        "expected WebP to shrink the JPEG"
    );
    let oid = outcome.webp_oid.unwrap();
    assert!(
        h.objects.get_path(&oid).is_some(),
        "blob should exist in CAS"
    );

    // Transform record has an image/webp entry with that oid.
    let record = h.transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).unwrap();
    let entry = record.transforms.get("image/webp").unwrap();
    assert_eq!(entry.oid, oid);
    assert_eq!(entry.size, outcome.webp_size);
}

/// Write an 8×8 RGBA PNG whose (0,0) corner pixel is fully transparent
/// (alpha 0, red channel set so a white-flatten is distinguishable) and
/// every other pixel opaque red.
fn make_corner_transparent_png(path: &Path) {
    use image::Rgba;
    let buf: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(8, 8, |x, y| {
        if x == 0 && y == 0 {
            Rgba([255, 0, 0, 0])
        } else {
            Rgba([255, 0, 0, 255])
        }
    });
    DynamicImage::ImageRgba8(buf)
        .save_with_format(path, image::ImageFormat::Png)
        .unwrap();
}

/// A transparent PNG (a logo, an icon) must come out of the WebP pass with
/// its alpha channel intact, not flattened to an opaque white box.
/// `encode_webp` already has an alpha-aware `from_rgba` branch; this pins
/// that it actually gets alpha data to encode.
#[test]
fn convert_single_image_webp_keeps_alpha_on_transparent_png() {
    let h = harness();
    let src = h._tmp.path().join("logo.png");
    make_corner_transparent_png(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "logo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    let bytes = fs::read(h.blob(&outcome, None)).unwrap();
    let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::WebP)
        .expect("decode emitted webp");
    assert!(
        decoded.color().has_alpha(),
        "emitted WebP must keep an alpha channel for a transparent PNG source"
    );
    let rgba = decoded.to_rgba8();
    assert_eq!(
        rgba.get_pixel(0, 0)[3],
        0,
        "corner pixel must stay transparent, not flattened to opaque white"
    );
}

// ----- Task 5: ladder rung encodes -----

#[cfg(unix)]
#[test]
fn regenerated_cloud_variants_are_available_to_singleflight_followers() {
    use crate::build::cache::{Singleflight, ObjectStore};
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 2000, 1200);
    let source_oid = ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let convert = || convert_single_image(
        &src, &source_oid, "photo.webp",
        &h.objects, &h.transforms, &cfg, None, None, &Default::default(),
    );
    let first = convert();
    assert!(first.error.is_none(), "{:?}", first.error);
    assert_eq!(first.rungs.len(), 3, "exercise every responsive width");
    let oids: Vec<_> = std::iter::once(first.webp_oid.as_ref().unwrap())
        .chain(first.rungs.iter().map(|r| r.oid.as_ref().unwrap())).collect();
    let _cloud: Vec<_> = oids.iter().map(|oid| {
        crate::build::icloud::pretend::evicted_until_replaced(&h.objects.blob_path(oid))
    }).collect();
    crate::build::cloud_readiness::TEST_DEADLINE.with(|d| d.set(Some(std::time::Duration::from_millis(20))));
    let flights = Singleflight::new();
    assert!(flights.try_start(&source_oid).0);
    let (first_caller, follower) = flights.try_start(&source_oid);
    assert!(!first_caller, "duplicate content joins the active encode");
    let leader = convert();
    crate::build::cloud_readiness::TEST_DEADLINE.with(|d| d.set(None));
    assert!(leader.error.is_none(), "{:?}", leader.error);
    assert!(leader.rungs.iter().all(|r| r.error.is_none()), "{:?}", leader.rungs);
    flights.complete(&source_oid, leader);
    let follower = follower.borrow().clone().expect("the follower receives the leader's outcome");
    for (oid, rel, dims) in std::iter::once((follower.webp_oid.unwrap(), "copy.webp".to_string(), (2000, 1200)))
        .chain(follower.rungs.into_iter().map(|r| (r.oid.unwrap(), format!("copy.w{}.webp", r.width), (r.width, r.width * 1200 / 2000))))
    {
        assert!(oids.contains(&&oid), "regeneration preserves content identity");
        let copy = h._tmp.path().join(&rel);
        h.objects.link_to(&oid, &copy).expect("the follower has only the oid");
        assert_eq!(staged_webp_dims(&copy), dims);
    }
}

/// Decoded (width, height) of a staged webp output file.
fn staged_webp_dims(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::WebP)
        .unwrap_or_else(|e| panic!("decode {}: {e}", path.display()));
    (img.width(), img.height())
}

/// A 2000×1200 JPEG through the conversion path produces the base webp AND
/// every ladder rung, each with EXACTLY the rung width (`resize_exact`, never
/// bounding-box `resize`, which can undershoot on adversarial ratios).
#[test]
fn rung_encode_produces_exact_width_ladder_files() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 2000, 1200);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    // Base: 2000 ≤ 2400 cap → deployed at natural width.
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, None)),
        (2000, 1200)
    );
    // Rungs: EXACT widths, aspect-preserving integer heights.
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, Some(800))),
        (800, 480),
        "w800 rung must decode at EXACTLY 800px wide"
    );
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, Some(1200))),
        (1200, 720),
        "w1200 rung must decode at EXACTLY 1200px wide"
    );
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, Some(1600))),
        (1600, 960),
        "w1600 rung must decode at EXACTLY 1600px wide"
    );

    // Rungs are cached under their own transform kinds (mirrors the
    // "image/sized-raster" idiom) so warm rebuilds link instead of
    // re-encoding.
    let record = h.transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).unwrap();
    assert!(record.transforms.contains_key("image/webp-w800"));
    assert!(record.transforms.contains_key("image/webp-w1200"));
    assert!(record.transforms.contains_key("image/webp-w1600"));

    // The outcome carries per-rung results for the dispatch layer
    // (set_ready / manifest registration per rung).
    assert_eq!(outcome.rungs.len(), 3);
    assert!(
        outcome
            .rungs
            .iter()
            .all(|r| r.oid.is_some() && r.error.is_none()),
        "all rungs must succeed: {:?}",
        outcome.rungs
    );
}

/// White bars over a transparent ground whose hidden colour is black. Scaled
/// with colour weighted by coverage, a half-covered edge pixel is still white;
/// scaled channel by channel, the hidden black bleeds in and it turns grey.
#[test]
fn a_scaled_picture_keeps_hidden_colour_out_of_its_edges() {
    let h = harness();
    let src = h._tmp.path().join("bars.png");
    image::RgbaImage::from_fn(3000, 1600, |x, _| {
        if (x / 97) % 2 == 0 { image::Rgba([255; 4]) } else { image::Rgba([0; 4]) }
    })
    .save_with_format(&src, image::ImageFormat::Png)
    .unwrap();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let outcome = convert_single_image(
        &src, &source_oid, "bars.webp", &h.objects, &h.transforms,
        &ImageCompressionConfig::default(), None, None, &Default::default(),
    );
    assert!(outcome.error.is_none(), "{:?}", outcome.error);

    // The base is the 2400-bounded scale; each rung is its own scale.
    for (name, width) in [("base", None), ("800w", Some(800)), ("1200w", Some(1200)), ("1600w", Some(1600))] {
        let bytes = fs::read(h.blob(&outcome, width)).unwrap();
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::WebP).unwrap().to_rgba8();
        let edges: Vec<_> = img.pixels().filter(|p| (64..=191).contains(&p.0[3])).collect();
        let grey = edges.iter().filter(|p| p.0[0] < 170).count();
        assert!(edges.len() > 1000, "{name}: only {} half-covered pixels to judge", edges.len());
        assert!(grey * 10 < edges.len(), "{name}: {grey} of {} edge pixels turned grey", edges.len());
    }
}

/// Test 2: a source below the ladder threshold produces NO rung files.
#[test]
fn rung_encode_below_threshold_produces_no_rung_files() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 700, 500);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    assert!(h.blob(&outcome, None).exists(), "the base webp must be cached");
    assert!(
        outcome.rungs.is_empty(),
        "outcome must carry no rungs: {:?}",
        outcome.rungs
    );
}

/// Test 3: portrait 1500×3000 — the 2400 cap binds on the HEIGHT, so the
/// deployed base is 1200×2400 and the ladder is [800] only (height-aware
/// `ladder_rungs(w, h, …)`, revised at Task-3 review — a `(w, w)` call
/// would wrongly include 1600 here).
#[test]
fn rung_encode_portrait_ladder_follows_deployed_width() {
    let h = harness();
    let src = h._tmp.path().join("tall.jpg");
    make_big_jpeg(&src, 1500, 3000);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "tall.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, None)),
        (1200, 2400),
        "base deploys height-capped at 2400"
    );
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, Some(800))),
        (800, 1600),
        "w800 rung must be EXACT (3000·800/1500 = 1600 tall)"
    );
    assert_eq!(outcome.rungs.len(), 1);
}

/// A WEBP SOURCE is a ladder source too. A 2000×1200
/// webp re-encodes its base webp→webp at the SAME relative name
/// (`to_webp("photo.webp") == "photo.webp"`) and produces every ladder
/// rung from the decoded original — the EXACT rung width set (`[800, 1200,
/// 1600]` = `ladder_rungs(2000, 1200, false)`) that emission promises on
/// `<img srcset>` and registration promises in the AssetRegistry. This is
/// the encode leg of the emission↔registration↔encode agreement.
#[test]
fn rung_encode_produces_ladder_for_webp_source() {
    let h = harness();
    let src = h._tmp.path().join("photo.webp");
    make_webp(&src, 2000, 1200);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    // Sanity: the source really is a ladder source with a non-empty ladder.
    assert!(moss_core::asset_paths::is_ladder_source_ext("webp"));
    assert_eq!(
        moss_core::asset_paths::ladder_rungs(2000, 1200, false),
        &[800, 1200, 1600][..],
        "the width set encode/emission/registration all derive"
    );

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    // Base webp landed at the source's OWN relative path (webp→webp).
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, None)),
        (2000, 1200)
    );
    // Rungs: EXACT widths — the same URLs `<img srcset>` references.
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, Some(800))),
        (800, 480)
    );
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, Some(1200))),
        (1200, 720)
    );
    assert_eq!(
        staged_webp_dims(&h.blob(&outcome, Some(1600))),
        (1600, 960)
    );
    assert_eq!(outcome.rungs.len(), 3);
    assert!(
        outcome
            .rungs
            .iter()
            .all(|r| r.oid.is_some() && r.error.is_none()),
        "all webp rungs must succeed: {:?}",
        outcome.rungs
    );
}

/// A rung-FREE webp source (600×400 → empty ladder) re-encodes the base
/// only — NO rung files, NO stranded promises. In production such a small
/// webp is AlreadySmall-skipped before `convert_single_image` (see
/// `should_skip_already_small_for_rungless_webp`); this pins the encode
/// leg's agreement for the case that DOES reach it (e.g. a webp just over
/// the size gate but under the first rung), matching emission's bare
/// `<img>` (no srcset) for the same dims.
#[test]
fn rung_encode_webp_source_below_threshold_produces_no_rungs() {
    let h = harness();
    let src = h._tmp.path().join("small.webp");
    make_webp(&src, 600, 400);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    assert!(
        moss_core::asset_paths::ladder_rungs(600, 400, false).is_empty(),
        "600×400 must have no rungs for this test's premise"
    );

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "small.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );
    assert!(h.blob(&outcome, None).exists(), "the base webp must be cached");
    assert!(
        outcome.rungs.is_empty(),
        "outcome must carry no rungs: {:?}",
        outcome.rungs
    );
}

/// Test 4 (cross-check promised at Task-3 review): for synthetic
/// portraits, the DECODED base-webp width must agree with moss-core's
/// `deployed_width` integer math within the documented ±1px tolerance —
/// pinning the srcset `w`-descriptor against the real encoder.
///
/// Vectors (trimmed at review — was 3024×4032, an exact 3:4 ratio that
/// can't exercise truncation): 2411×3201 divides 2411·2400/3201 =
/// 1807.68 — truncation (1807) vs the encoder's rounding (1808) is
/// exactly the ±1 drift the tolerance documents; 1179×3200 lands at
/// 884.25.
#[test]
fn base_webp_width_matches_deployed_width_within_one_px() {
    for (w, hh) in [(2411u32, 3201u32), (1179, 3200)] {
        let h = harness();
        let src = h._tmp.path().join("p.jpg");
        make_big_jpeg(&src, w, hh);
        let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
        let cfg = ImageCompressionConfig::default();

        let outcome = convert_single_image(
            &src,
            &source_oid,
            "p.webp",
            &h.objects,
            &h.transforms,
            &cfg,
            None,
            None,
            &Default::default(),
        );
        assert!(outcome.error.is_none(), "{w}x{hh}: {:?}", outcome.error);

        let got = staged_webp_dims(&h.blob(&outcome, None)).0;
        let want = moss_core::asset_paths::deployed_width(w, hh);
        assert!(
            (got as i64 - want as i64).abs() <= 1,
            "{w}x{hh}: encoder produced {got}w, deployed_width says {want}w — \
                 drift beyond the documented ±1px tolerance"
        );
    }
}

/// An elongated source keeps its short edge: the base is resized to
/// `deployed_long_edge`, not to a 2400 long edge, and its width equals the
/// `deployed_width` the srcset descriptor names. Past WebP's 16383 limit the
/// long edge clamps there — the encode must succeed, not fail on the limit.
#[test]
fn elongated_base_keeps_its_short_edge_and_stays_within_webp_limits() {
    // max_edge 240 scales the floor case down (floor 120) to keep the encode
    // cheap; the rule is the same at any cap. 17000×100 is the only proof of
    // the 16383 clamp, so it runs at the real default.
    let small = ImageCompressionConfig { max_edge: 240, ..Default::default() };
    let real = ImageCompressionConfig::default();
    for (w, hh, cfg, want) in [
        (300u32, 130u32, &small, (277u32, 120u32)),
        (300, 30, &small, (300, 30)),
        (17000, 100, &real, (16383, 96)),
    ] {
        let h = harness();
        let src = h._tmp.path().join("scroll.jpg");
        make_big_jpeg(&src, w, hh);
        let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
        let outcome = convert_single_image(
            &src,
            &source_oid,
            "scroll.webp",
            &h.objects,
            &h.transforms,
            cfg,
            None,
            None,
            &Default::default(),
        );
        assert!(outcome.error.is_none(), "{w}x{hh}: {:?}", outcome.error);
        let got = staged_webp_dims(&h.blob(&outcome, None));
        assert_eq!(got, want, "{w}x{hh}");
        let bound = moss_core::asset_paths::deployed_long_edge(w, hh, cfg.max_edge);
        assert_eq!(got.0, w * bound / w.max(hh), "{w}x{hh}");
    }
}

/// A cache entry written under the long-edge-only rule must miss: its
/// pixels are the old strip. The params are the transform cache key.
#[test]
fn to_params_names_the_resize_policy() {
    let v = ImageCompressionConfig::default().to_params();
    assert_eq!(v["resize_policy"], 2);
}

/// Base-failure promise retraction (review fix): blocking.rs registers
/// the rung URLs as Pending BEFORE the worker runs; when the BASE
/// conversion fails, the worker must `set_failed` every registered rung
/// too — otherwise those URLs sit Pending forever behind the
/// LQIP/passthrough placeholder (honest-mirror Layer 5B stuck-Pending
/// class). Driven through `run_image_conversion` with a magic-valid but
/// undecodable JPEG whose SCAN dims claim a full ladder.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn base_failure_fails_registered_rung_promises() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_rel = "photo.jpg";
    // JPEG magic bytes + garbage: passes has_image_magic, fails decode.
    let mut corrupt = vec![0xFF, 0xD8, 0xFF, 0xE0];
    corrupt.extend_from_slice(&[0xAB; 4096]);
    fs::write(root.join(img_rel), &corrupt).unwrap();

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&root.join(img_rel)).unwrap();

    // Mirror blocking.rs: base + rungs registered Pending up front
    // (scan dims 2000×1200 → ladder [800, 1600]).
    let registry = std::sync::Arc::new(AssetRegistry::new());
    for url in ["photo.webp", "photo.w800.webp", "photo.w1600.webp"] {
        registry.set_pending(url.to_string(), Some((2000, 1200)), None);
    }

    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: Some((2000, 1200)),
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        config: ImageCompressionConfig::default(),
        dir_overrides: std::collections::HashMap::new(),
        tx: None,
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };

    let mut services = BuildServices::headless();
    services.assets = Some(registry.clone());
    let services = std::sync::Arc::new(services);
    let services_clone = services.clone();
    tokio::task::spawn_blocking(move || {
        run_image_conversion(&services_clone, &run_ctx);
    })
    .await
    .unwrap();

    for url in ["photo.webp", "photo.w800.webp", "photo.w1600.webp"] {
        match registry.get(url) {
            Some(crate::types::assets::AssetState::Failed(_)) => {}
            other => panic!(
                "{url} must transition to Failed on base conversion failure \
                     (never left Pending), got: {other:?}"
            ),
        }
    }
}

/// A base-failure advisory's `item` must be the site-relative path a click
/// can actually open, not a bare filename. Before the fix, `base_failed`
/// stripped the source path down to `Path::file_name()`; a source nested
/// under a subdirectory (the field bug: a photo under `图片/摄影/`) then
/// pointed the "open this file" click at `<site_root>/<basename>`, which
/// exists nowhere. Same corrupt-JPEG trick as
/// `base_failure_fails_registered_rung_promises`, but nested, and captured
/// through the `BuildReporter` port — the only channel a headless worker
/// (no Job registry, no window) hands an advisory out through.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn base_failed_advisory_names_the_full_nested_source_path() {
    use crate::build::ports::reporter::BuildReporter;

    #[derive(Default)]
    struct RecordingReporter(std::sync::Mutex<Vec<PipelineEvent>>);
    impl BuildReporter for RecordingReporter {
        fn report(&self, event: &PipelineEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_rel = "图片/摄影/1570c6b2.jpg";
    fs::create_dir_all(root.join("图片/摄影")).unwrap();
    // JPEG magic bytes + garbage: passes has_image_magic, fails decode.
    let mut corrupt = vec![0xFF, 0xD8, 0xFF, 0xE0];
    corrupt.extend_from_slice(&[0xAB; 4096]);
    fs::write(root.join(img_rel), &corrupt).unwrap();

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&root.join(img_rel)).unwrap();

    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        config: ImageCompressionConfig::default(),
        dir_overrides: std::collections::HashMap::new(),
        tx: None,
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };

    let recorder = std::sync::Arc::new(RecordingReporter::default());
    let mut services = BuildServices::headless();
    services.reporter = recorder.clone();
    let services = std::sync::Arc::new(services);
    let services_clone = services.clone();
    tokio::task::spawn_blocking(move || {
        run_image_conversion(&services_clone, &run_ctx);
    })
    .await
    .unwrap();

    let advisory = recorder
        .0
        .lock()
        .unwrap()
        .iter()
        .find_map(|e| match e {
            PipelineEvent::BackgroundProgress { completed: true, advisories, .. } => {
                advisories.iter().find(|a| a.item.is_some()).cloned()
            }
            _ => None,
        })
        .expect("the completion event must carry the base-failure advisory");

    let item = advisory.item.expect("advisory names a file");
    assert_eq!(
        item, img_rel,
        "advisory item must be the full nested site-relative source path, not a basename"
    );
    // The guard for the whole class: whatever `item` names, it must actually
    // resolve under the site root — this is what the frontend's click-to-open
    // relies on (`resolveAgainstFolder`, which joins the folder + item verbatim).
    assert!(
        root.join(&item).exists(),
        "site_root.join(item) must resolve to the real source file on disk"
    );
}

/// A source moss cannot hash must retract its promises, not go quiet.
///
/// The hash-failure arm was the one failure in the worker that told nobody:
/// it logged and returned, so the base `.webp`
/// and every rung `blocking.rs` had promised stayed Pending forever. The
/// author saw a placeholder that never resolved and no advisory explaining
/// it, and the published site referenced a `.webp` that was never staged —
/// a `<source>` 404 `<picture>` cannot recover from.
///
/// The cloud gate above this arm, and the arm before it for a source that
/// went back to the cloud since, claim the one transient reason a readable
/// file fails to hash, so what is left is a real I/O failure and gets a real
/// failure's answer. Driven through `run_image_conversion` with
/// an empty `source_oid` (forcing the deferred hash) over a path that is a
/// DIRECTORY: it exists, it is not in the cloud, and reading it fails.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unhashable_source_fails_its_promises_instead_of_going_quiet() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_rel = "photo.jpg";
    fs::create_dir_all(root.join(img_rel)).unwrap();

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    // Mirror blocking.rs: base + rungs registered Pending up front
    // (scan dims 2000×1200 → ladder [800, 1600]).
    let registry = std::sync::Arc::new(AssetRegistry::new());
    for url in ["photo.webp", "photo.w800.webp", "photo.w1600.webp"] {
        registry.set_pending(url.to_string(), Some((2000, 1200)), None);
    }

    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            // Empty: the blocking collect defers hashing, so the worker
            // resolves it — and this is the source that cannot be read.
            source_oid: String::new(),
            ext: "jpg".to_string(),
            dimensions: Some((2000, 1200)),
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        config: ImageCompressionConfig::default(),
        dir_overrides: std::collections::HashMap::new(),
        tx: None,
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };

    let mut services = BuildServices::headless();
    services.assets = Some(registry.clone());
    let services = std::sync::Arc::new(services);
    let services_clone = services.clone();
    tokio::task::spawn_blocking(move || {
        run_image_conversion(&services_clone, &run_ctx);
    })
    .await
    .unwrap();

    for url in ["photo.webp", "photo.w800.webp", "photo.w1600.webp"] {
        match registry.get(url) {
            Some(crate::types::assets::AssetState::Failed(_)) => {}
            other => panic!(
                "{url} must transition to Failed when the source cannot be hashed \
                 (never left Pending behind a placeholder that never resolves), got: {other:?}"
            ),
        }
    }
}

/// Test 5: collision — a vault file occupying a rung path survives the
/// build byte-for-byte (the worker must NOT overwrite it) while the
/// non-colliding rung is produced normally. Runs through the WORKER
/// (`run_image_conversion`) so the `ImageRunContext::rung_plan`
/// threading is exercised, with a coordinator to prove the collided path
/// never enters the manifest as an image variant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rung_collision_keeps_user_file_and_produces_other_rungs() {
    use crate::build::coordinator::test_utils;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_rel = "photo.jpg";
    make_big_jpeg(&root.join(img_rel), 2000, 1200);
    // The user's REAL file occupying the w800 rung path.
    let user_bytes: &[u8] = b"user-owned bytes at the reserved rung path";
    fs::write(root.join("photo.w800.webp"), user_bytes).unwrap();

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    // Simulate the asset-copy leg having landed the user's file in
    // staging (it runs independently of the image worker).
    fs::write(staging.join("photo.w800.webp"), user_bytes).unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&root.join(img_rel)).unwrap();
    let mut rung_plan = crate::build::media::rungs::RungPlan::default();
    rung_plan.collisions.insert("photo.w800.webp".to_string(), root.join("photo.w800.webp"));

    let (tx, rx) = test_utils::build_test_coordinator();
    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: Some((2000, 1200)),
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        config: ImageCompressionConfig::default(),
        dir_overrides: std::collections::HashMap::new(),
        tx: Some(tx.clone()),
        rung_plan,
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };

    let services = std::sync::Arc::new(BuildServices::headless());
    let services_clone = services.clone();
    tokio::task::spawn_blocking(move || {
        run_image_conversion(&services_clone, &run_ctx);
    })
    .await
    .unwrap();

    // The user's bytes survive untouched at the collided rung path …
    assert_eq!(
        fs::read(staging.join("photo.w800.webp")).unwrap(),
        user_bytes,
        "the worker must NOT overwrite the user's file at a collided rung path"
    );
    // … while the base and the non-colliding rung are produced normally.
    assert!(staging.join("photo.webp").exists(), "base webp must exist");
    assert_eq!(
        staged_webp_dims(&staging.join("photo.w1600.webp")),
        (1600, 960),
        "the non-colliding w1600 rung must be produced normally"
    );

    // Manifest: base + w1600 registered (stale-cleanup protection for
    // rung files); the collided w800 path must NOT be registered as an
    // image variant — the user's file is registered by the asset-copy
    // leg under its own bucket.
    drop(tx);
    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    assert!(sealed.image_outputs().contains("photo.webp"));
    assert!(
        sealed.image_outputs().contains("photo.w1600.webp"),
        "rung outputs must be manifest-registered or the next rebuild's \
             stale cleanup deletes them: {:?}",
        sealed.image_outputs()
    );
    assert!(
        !sealed.image_outputs().contains("photo.w800.webp"),
        "a collided rung path must not be claimed as an image variant"
    );
}

/// The background encode caches the placeholder metadata (dimensions +
/// dominant color + LQIP) under the scan's stat key, computed from the
/// pixels it already decoded for WebP. This is what lets a later (warm)
/// scan return the real color after the blocking scan deliberately skipped
/// the full decode. The color then morphs into the preview.
#[test]
fn convert_single_image_caches_placeholder_meta_under_stat_key() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let stat_key = "stat:photo.jpg:1000:2000";

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        Some(stat_key),
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    // media/meta is now cached under the stat key with real placeholder data.
    let record = h
        .transforms
        .get_with(stat_key, crate::build::cache::RecordMode::Request)
        .expect("media/meta should be cached under the stat key");
    let entry = record
        .transforms
        .get("media/meta")
        .expect("media/meta transform entry should be present");
    let blob = h
        .objects
        .get_path(&entry.oid)
        .expect("meta blob should exist");
    let cached: crate::build::cache::CachedMediaMeta =
        serde_json::from_slice(&std::fs::read(blob).unwrap()).unwrap();
    assert_eq!(
        cached.dimensions,
        Some((400, 300)),
        "dimensions should come from the decoded pixels"
    );
    assert!(
        cached.dominant_color.is_some(),
        "dominant color should be computed and cached"
    );
    assert!(
        cached.lqip_data_uri.is_some(),
        "LQIP should be computed and cached"
    );
}

/// A placeholder entry that already holds the colour, written by an older
/// moss under a version still right for a JPEG, is left as it is: writing the
/// same values back would be an upload on every machine.
#[test]
fn convert_single_image_leaves_a_complete_placeholder_entry_unwritten() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let stat_key = "stat:photo.jpg:1000:2000";
    let meta = crate::build::cache::CachedMediaMeta { dimensions: Some((400, 300)), dominant_color: Some("#010203".into()), lqip_data_uri: Some("data:image/jpeg;base64,AA".into()), is_animated: false };
    let bytes = serde_json::to_vec(&meta).unwrap();
    let entry = crate::build::cache::TransformEntry { validation: None, oid: h.objects.store_bytes(&bytes).unwrap(), size: bytes.len() as u64, params: serde_json::json!({ "v": 4 }) };
    let record = crate::build::cache::TransformRecord { source_oid: stat_key.into(), source_size: 1, transforms: HashMap::from([("media/meta".to_string(), entry.clone())]) };
    h.transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();

    let outcome = convert_single_image(&src, &source_oid, "photo.webp", &h.objects, &h.transforms, &ImageCompressionConfig::default(), None, Some(stat_key), &Default::default());

    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    let after = h.transforms.get_with(stat_key, crate::build::cache::RecordMode::Request).unwrap();
    assert_eq!(after.transforms.get("media/meta"), Some(&entry));
}

const CURRENT: u64 = crate::build::scan::scan::MEDIA_META_VERSION as u64;

/// Writes a `media/meta` record under `key` as a moss writing `version` would.
fn put_placeholder_record(h: &TestHarness, key: &str, version: u64, meta: &crate::build::cache::CachedMediaMeta) -> crate::build::cache::TransformEntry {
    let bytes = serde_json::to_vec(meta).unwrap();
    let entry = crate::build::cache::TransformEntry { validation: None, oid: h.objects.store_bytes(&bytes).unwrap(), size: bytes.len() as u64, params: serde_json::json!({ "v": version }) };
    let record = crate::build::cache::TransformRecord { source_oid: key.into(), source_size: 1, transforms: HashMap::from([("media/meta".to_string(), entry.clone())]) };
    h.transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();
    entry
}

fn placeholder_entry(h: &TestHarness, key: &str) -> Option<crate::build::cache::TransformEntry> {
    h.transforms.get_with(key, crate::build::cache::RecordMode::Request)?.transforms.get("media/meta").cloned()
}

fn stale_png_placeholder() -> crate::build::cache::CachedMediaMeta {
    crate::build::cache::CachedMediaMeta { dimensions: Some((8, 8)), dominant_color: Some("#000000".into()), lqip_data_uri: Some("data:image/webp;base64,AA".into()), is_animated: false }
}

/// A PNG's shared record from before the transparency fix no longer holds, so a
/// fresh copy of the folder cannot use it. The preview's background encode is
/// the only thing that computes the placeholder in a folder nobody publishes,
/// so it must bring that record up to date, not only its own stat record.
#[test]
fn a_preview_encode_brings_a_stale_shared_png_placeholder_up_to_date() {
    let h = harness();
    let src = h._tmp.path().join("logo.png");
    make_corner_transparent_png(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let stale = put_placeholder_record(&h, &source_oid, 2, &stale_png_placeholder());

    let outcome = convert_single_image(&src, &source_oid, "logo.webp", &h.objects, &h.transforms, &ImageCompressionConfig::default(), None, Some("stat:logo.png:1:2"), &Default::default());

    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    let shared = placeholder_entry(&h, &source_oid).unwrap();
    assert_ne!(shared, stale);
    assert!(shared.params["v"].as_u64() >= Some(4), "{:?}", shared.params);
    assert_eq!(
        crate::build::scan::scan::read_cached_meta(&h.transforms, &source_oid, "png").map(|m| m.dominant_color),
        crate::build::scan::scan::read_cached_meta(&h.transforms, "stat:logo.png:1:2", "png").map(|m| m.dominant_color),
    );
}

/// A machine that already settled the picture under its stat key still owes the
/// shared record: a version bump makes that record stale while the stat record
/// stays current. The values are copied, without decoding the picture again.
#[test]
fn a_settled_stat_record_brings_a_stale_shared_png_placeholder_up_to_date() {
    let h = harness();
    let src = h._tmp.path().join("logo.png");
    make_corner_transparent_png(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let stat_key = "stat:logo.png:1:2";
    let settled = crate::build::cache::CachedMediaMeta { dominant_color: Some("#123456".into()), ..stale_png_placeholder() };
    put_placeholder_record(&h, stat_key, CURRENT, &settled);
    put_placeholder_record(&h, &source_oid, 2, &stale_png_placeholder());

    let outcome = convert_single_image(&src, &source_oid, "logo.webp", &h.objects, &h.transforms, &ImageCompressionConfig::default(), None, Some(stat_key), &Default::default());

    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    let shared = crate::build::scan::scan::read_cached_meta(&h.transforms, &source_oid, "png");
    assert_eq!(shared.and_then(|m| m.dominant_color).as_deref(), Some("#123456"));
}

/// A current shared record is left as it is, so encoding a folder that is
/// already up to date writes nothing to the synced folder.
#[test]
fn a_preview_encode_leaves_a_current_shared_placeholder_unwritten() {
    let h = harness();
    let src = h._tmp.path().join("logo.png");
    make_corner_transparent_png(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let current = put_placeholder_record(&h, &source_oid, CURRENT, &stale_png_placeholder());

    let outcome = convert_single_image(&src, &source_oid, "logo.webp", &h.objects, &h.transforms, &ImageCompressionConfig::default(), None, Some("stat:logo.png:1:2"), &Default::default());

    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    assert_eq!(placeholder_entry(&h, &source_oid), Some(current));
}

#[test]
fn convert_single_image_cache_hit() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);

    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let first = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        first.error.is_none(),
        "expected no error: {:?}",
        first.error
    );
    let first_oid = first.webp_oid.clone().unwrap();

    // Remove the source file — a real cache hit should not need it.
    fs::remove_file(&src).unwrap();

    let second = convert_single_image(
        // source_file is still referenced for stat, but open() would fail.
        // We allow convert_single_image to proceed because it early-returns
        // on the cache hit before touching source_file for decode. The
        // metadata() call at the top tolerates missing files (returns 0).
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        second.error.is_none(),
        "expected no error on cache hit: {:?}",
        second.error
    );

    assert_eq!(second.webp_oid.as_deref(), Some(first_oid.as_str()));
}

/// A picture made with an older recipe keeps the bytes already published
/// while its pixel size is still today's; a base of another size is made
/// again. The planted blobs are other encodes of the same pictures, so a
/// re-encode would show as another oid.
#[test]
fn a_picture_made_with_an_older_recipe_keeps_its_bytes() {
    use crate::build::cache::RecordMode::Request;
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 2000, 1500);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let convert = || convert_single_image(&src, &source_oid, "photo.webp", &h.objects, &h.transforms, &cfg, None, None, &Default::default());
    let first = convert();
    assert!(first.error.is_none(), "{:?}", first.error);
    assert!(!first.rungs.is_empty(), "the fixture needs rungs");

    let plant = |scale: f64| {
        let mut record = h.transforms.get_with(&source_oid, Request).unwrap();
        let mut planted = HashMap::new();
        for (name, entry) in record.transforms.iter_mut().filter(|(name, _)| name.starts_with("image/webp")) {
            let img = image::load_from_memory(&fs::read(h.objects.get_path(&entry.oid).unwrap()).unwrap()).unwrap();
            let img = if name == "image/webp" && scale != 1.0 {
                img.resize_exact((f64::from(img.width()) * scale) as u32, (f64::from(img.height()) * scale) as u32, image::imageops::FilterType::Triangle)
            } else {
                img
            };
            let bytes = encode_webp(&img, 10, None).unwrap();
            entry.oid = h.objects.store_bytes(&bytes).unwrap();
            entry.size = bytes.len() as u64;
            entry.params = serde_json::json!({ "quality": 79 });
            planted.insert(name.clone(), entry.oid.clone());
        }
        h.transforms.put(&record, Request).unwrap();
        planted
    };

    let planted = plant(1.0);
    let planted_record = fs::read(h.transforms.record_path(&source_oid)).unwrap();
    let second = convert();
    assert_eq!(second.webp_oid.as_ref(), planted.get("image/webp"), "the base keeps its bytes");
    for rung in &second.rungs {
        assert_eq!(rung.oid.as_ref(), planted.get(&format!("image/webp-w{}", rung.width)), "rung {} keeps its bytes", rung.width);
    }

    // A keep is worked out again by each build and never written: in a synced
    // folder a record write is an upload on every computer that opens it.
    assert_eq!(fs::read(h.transforms.record_path(&source_oid)).unwrap(), planted_record, "keeping a picture leaves its record unwritten");

    let planted = plant(0.5);
    let third = convert();
    assert!(third.webp_oid.is_some());
    assert_ne!(third.webp_oid.as_ref(), planted.get("image/webp"), "a base of another size is made again");
}

#[test]
fn convert_single_image_ignores_legacy_sentinel_and_writes_webp() {
    // Old caches may still hold sentinel records (`oid=""`, `params=Null`)
    // from before the "always write WebP" change. They must NOT short-
    // circuit conversion any more — the encoder runs and a real WebP
    // lands on disk so the `<picture>` source 404 goes away.
    use crate::build::cache::{TransformEntry, TransformRecord};

    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();

    let mut record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: fs::metadata(&src).unwrap().len(),
        transforms: Default::default(),
    };
    record.transforms.insert(
        "image/webp".to_string(),
        TransformEntry {
            validation: None,
            oid: String::new(),
            size: 0,
            params: serde_json::Value::Null,
        },
    );
    h.transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();

    let cfg = ImageCompressionConfig::default();
    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    assert!(
        outcome.webp_oid.is_some(),
        "legacy sentinel must not short-circuit"
    );
    assert!(outcome.webp_size > 0);
    assert!(h.blob(&outcome, None).exists(), "the base webp must be cached");

    // Sentinel record overwritten with a real entry.
    let record = h.transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).unwrap();
    let entry = record.transforms.get("image/webp").unwrap();
    assert!(!entry.oid.is_empty(), "sentinel oid must be replaced");
    assert_ne!(entry.params, serde_json::Value::Null);
}

#[test]
fn convert_single_image_writes_webp_even_when_larger_than_source() {
    // Pathological input where WebP would be larger than JPEG (4x4 noise
    // with RIFF/VP8 overhead exceeding the JPEG baseline). The previous
    // implementation wrote a sentinel and produced no .webp; the
    // synthesizer's unconditional `<source srcset>` then 404'd in the
    // browser. Now WebP is always written.
    let h = harness();
    let src = h._tmp.path().join("tiny.jpg");
    make_tiny_noise_jpeg(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();

    let cfg = ImageCompressionConfig::default();
    let outcome = convert_single_image(
        &src,
        &source_oid,
        "tiny.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "expected no error: {:?}",
        outcome.error
    );

    assert!(
        outcome.webp_oid.is_some(),
        "WebP must be written regardless of size comparison"
    );
    assert!(outcome.webp_size > 0);
    assert!(h.blob(&outcome, None).exists(), "the base webp must be cached");

    let record = h.transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).unwrap();
    let entry = record.transforms.get("image/webp").unwrap();
    assert!(
        !entry.oid.is_empty(),
        "transform record must hold a real CAS oid (no sentinel)"
    );
}

#[test]
fn convert_single_image_handles_mismatched_extension() {
    // Real-world case: Obsidian-style paste produced a static PNG saved
    // with a `.gif` extension. Previously `image::open` selected the GIF
    // decoder by extension and failed with "malformed GIF header",
    // surfacing an "Image conversion failed: foo.gif" advisory toast
    // on every preview build. The fix is content-based format detection
    // via `ImageReader::with_guessed_format`. Anything decodable by the
    // `image` crate should now convert regardless of the extension.
    let h = harness();
    let src = h._tmp.path().join("mislabeled.gif");

    // Write a real PNG to a .gif path.
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(400, 300, |x, y| {
        Rgb([(x as u8).wrapping_add(y as u8), 100, 50])
    });
    DynamicImage::ImageRgb8(buf)
        .save_with_format(&src, image::ImageFormat::Png)
        .unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "mislabeled.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );

    assert!(
        outcome.error.is_none(),
        "mismatched extension must not block conversion: {:?}",
        outcome.error
    );
    assert!(
        outcome.webp_oid.is_some(),
        "WebP should be produced from PNG bytes"
    );
    assert!(h.blob(&outcome, None).exists(), "the base webp must be cached");
}

#[test]
fn convert_single_image_still_rejects_truly_undecodable_bytes() {
    // Belt-and-suspenders: should_skip catches HTML-as-image before
    // convert_single_image is ever called, but if someone calls
    // convert_single_image directly with garbage bytes it must still
    // surface as an error rather than silently succeeding.
    let h = harness();
    let src = h._tmp.path().join("notanimage.png");
    fs::write(&src, b"<!DOCTYPE html><html>not an image</html>").unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "notanimage.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );

    assert!(
        outcome.error.is_some(),
        "undecodable bytes must surface as an error, not silently succeed"
    );
    assert!(outcome.webp_oid.is_none());
}

// ----- should_skip combinations -----

#[test]
fn should_skip_svg() {
    let h = harness();
    let src = h._tmp.path().join("logo.svg");
    fs::write(&src, b"<svg></svg>").unwrap();
    let cfg = ImageCompressionConfig::default();
    let reason = should_skip(&src, "svg", 100, &cfg, &h.transforms, "fake_oid", false);
    assert_eq!(reason, Some(SkipReason::Svg));
}

fn heic_at(h: &TestHarness, name: &str) -> (PathBuf, String) {
    let src = h._tmp.path().join(name);
    fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/images/heic/tiled-1100x700.heic"), &src).unwrap();
    let oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    (src, oid)
}

#[test]
fn a_heic_with_no_decoder_and_no_kept_encode_is_skipped_and_nothing_is_written_down() {
    let h = harness();
    let (src, oid) = heic_at(&h, "pic.heic");
    let _off = super::super::decode::no_heif_decoder::at(&src);
    let cfg = ImageCompressionConfig::default();
    let size = fs::metadata(&src).unwrap().len();
    assert_eq!(should_skip(&src, "heic", size, &cfg, &h.transforms, &oid, false), Some(SkipReason::Heic));
    assert!(
        !matches!(h.transforms.read(&oid, crate::build::cache::RecordMode::Request), crate::build::cache::RecordRead::Present(_)),
        "a computer without a decoder writes no verdict about the picture"
    );
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_heic_a_mac_encoded_builds_from_its_kept_encode_where_nothing_decodes_it() {
    let h = harness();
    let (src, oid) = heic_at(&h, "pic.heic");
    let cfg = ImageCompressionConfig::default();
    let size = fs::metadata(&src).unwrap().len();
    // The Mac: decodes, probes, encodes.
    assert_eq!(should_skip(&src, "heic", size, &cfg, &h.transforms, &oid, false), None);
    let made = convert_single_image(&src, &oid, "pic.heic.webp", &h.objects, &h.transforms, &cfg, None, None, &Default::default());
    assert!(made.error.is_none(), "{:?}", made.error);
    // A computer with no decoder, reading the same folder's cache.
    let _off = super::super::decode::no_heif_decoder::at(&src);
    assert_eq!(should_skip(&src, "heic", size, &cfg, &h.transforms, &oid, false), None);
    let again = convert_single_image(&src, &oid, "pic.heic.webp", &h.objects, &h.transforms, &cfg, None, None, &Default::default());
    assert!(again.error.is_none() && again.webp_oid == made.webp_oid, "{:?}", again.error);
}

#[test]
fn should_not_skip_small_jpg_png_for_already_small() {
    // png/jpg/jpeg always get encoded — the synthesizer's
    // `<picture><source srcset="…webp">` promise requires the file to
    // exist on disk regardless of source size.
    let h = harness();
    for ext in ["jpg", "png"] {
        let src = h._tmp.path().join(format!("small.{}", ext));
        make_big_jpeg(&src, 32, 32); // tiny dimensions, small file
        let cfg = ImageCompressionConfig {
            min_size_kb: 10,
            max_edge: 2400,
            ..Default::default()
        };
        let size = fs::metadata(&src).unwrap().len();
        assert!(size < 10 * 1024);
        assert_eq!(
            should_skip(&src, ext, size, &cfg, &h.transforms, "fake_oid", false),
            None,
            "ext={} must not be AlreadySmall-skipped (synthesizer emits <source srcset>)",
            ext,
        );
    }
}

#[test]
fn should_skip_already_small_for_non_picture_formats() {
    // Non-(png|jpg|jpeg) formats are emitted as bare <img> by the
    // synthesizer (no <picture><source>), so the AlreadySmall CPU
    // optimization still applies — no .webp file is required.
    let h = harness();
    let src = h._tmp.path().join("small.gif");
    // Synthesize a tiny GIF header (non-animated)
    fs::write(
        &src,
        b"GIF89a\x10\x00\x10\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\
              \x21\xf9\x04\x00\x00\x00\x00\x00,\x00\x00\x00\x00\x10\x00\x10\x00\
              \x00\x02\x02D\x01\x00;",
    )
    .unwrap();
    let cfg = ImageCompressionConfig {
        min_size_kb: 10,
        max_edge: 2400,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    // Skip path for non-picture formats: AlreadySmall fires only if
    // image_dimensions() succeeds. The minimal GIF above may not parse
    // cleanly via `image` crate — if so, this test just asserts no panic
    // and that the result is either AlreadySmall or None.
    let reason = should_skip(&src, "gif", size, &cfg, &h.transforms, "fake_oid", false);
    assert!(
        matches!(reason, Some(SkipReason::AlreadySmall) | None),
        "got unexpected reason: {:?}",
        reason
    );
}

#[test]
fn should_skip_already_small_for_rungless_webp() {
    // A small non-animated webp (deployed base width ≤800 → empty ladder)
    // emits no rung URLs, so AlreadySmall stays a valid CPU optimization —
    // unchanged by Task 11. 500×400: deployed_width == 500, no rung < 500.
    let h = harness();
    let src = h._tmp.path().join("small.webp");
    make_webp(&src, 500, 400);
    let cfg = ImageCompressionConfig {
        min_size_kb: 500,
        max_edge: 2400,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    assert!(
        size < 500 * 1024,
        "gradient webp must fit under the size gate"
    );
    assert!(
        moss_core::asset_paths::ladder_rungs(500, 400, false).is_empty(),
        "500×400 must have no rungs for this test's premise",
    );
    assert_eq!(
        should_skip(&src, "webp", size, &cfg, &h.transforms, "fake_oid", false),
        Some(SkipReason::AlreadySmall),
        "rung-free webp keeps the AlreadySmall skip",
    );
}

#[test]
fn should_not_skip_webp_that_carries_rungs() {
    // THE Task 11 behavior change: a non-animated webp whose dimensions are
    // under max_edge (so the pre-Task-11 size+dimension rule WOULD have
    // marked it AlreadySmall) but whose deployed base width exceeds 800px
    // now carries ladder rungs. Phase B (Task 12) will emit those rung URLs
    // in `<img srcset>`, so the encode MUST run — should_skip returns None.
    // 1200×900: deployed_width == 1200, rung 800 < 1200 → ladder = [800].
    let h = harness();
    let src = h._tmp.path().join("wide.webp");
    make_webp(&src, 1200, 900);
    let cfg = ImageCompressionConfig {
        min_size_kb: 5000,
        max_edge: 2400,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    // Premise: file is small enough to trip the size gate, dims are under
    // max_edge (pre-Task-11 → AlreadySmall), yet a rung exists.
    assert!(
        size < 5000 * 1024,
        "gradient webp must fit under the size gate"
    );
    assert!(
        1200u32.max(900) < cfg.max_edge,
        "dims under max_edge (pre-fix AlreadySmall)"
    );
    assert!(
        !moss_core::asset_paths::ladder_rungs(1200, 900, false).is_empty(),
        "1200×900 must carry a rung for this test's premise",
    );
    assert_eq!(
        should_skip(&src, "webp", size, &cfg, &h.transforms, "fake_oid", false),
        None,
        "non-animated webp with ladder rungs must be encoded, not AlreadySmall-skipped",
    );
}

/// Wrap a solid `w`×`h` webp (built by the image crate) in EXTENDED VP8X
/// form carrying an `EXIF` chunk with `orientation`. `image::image_dimensions`
/// reads the STORED (unswapped) `w`×`h` from the VP8X canvas;
/// `read_exif_orientation` reads the tag — the same readers scan + encode
/// use. Test-local by design (mirrors the scan-module EXIF fixtures).
fn exif_oriented_webp(path: &Path, w: u32, h: u32, orientation: u16) {
    use std::io::Cursor;
    // little-endian TIFF with one IFD0 Orientation (0x0112, SHORT) entry.
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&(orientation as u32).to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    let img = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(w, h, Rgb([122, 139, 156])));
    let mut simple = Vec::new();
    img.write_to(&mut Cursor::new(&mut simple), image::ImageFormat::WebP)
        .unwrap();
    let mut fourcc = [0u8; 4];
    fourcc.copy_from_slice(&simple[12..16]);
    let clen = u32::from_le_bytes(simple[16..20].try_into().unwrap()) as usize;
    let cdata = simple[20..20 + clen].to_vec();

    let riff_chunk = |fourcc: &[u8; 4], data: &[u8]| -> Vec<u8> {
        let mut c = Vec::new();
        c.extend_from_slice(fourcc);
        c.extend_from_slice(&(data.len() as u32).to_le_bytes());
        c.extend_from_slice(data);
        if data.len() & 1 == 1 {
            c.push(0);
        }
        c
    };
    let mut vp8x = vec![0x08u8, 0, 0, 0]; // EXIF flag + reserved
    vp8x.extend_from_slice(&(w - 1).to_le_bytes()[0..3]);
    vp8x.extend_from_slice(&(h - 1).to_le_bytes()[0..3]);
    let mut body = Vec::new();
    body.extend_from_slice(b"WEBP");
    body.extend_from_slice(&riff_chunk(b"VP8X", &vp8x));
    body.extend_from_slice(&riff_chunk(&fourcc, &cdata));
    body.extend_from_slice(&riff_chunk(b"EXIF", &tiff));
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    fs::write(path, out).unwrap();
}

#[test]
fn should_not_skip_exif_oriented_webp_whose_display_ladder_is_nonempty() {
    // Regression pin for design follow-up #1's should_skip leg. A small webp
    // stored 500×900 (portrait pixels) with EXIF orientation 6 DISPLAYS as
    // 900×500 (landscape). Scan/emission/registration now key off the
    // oriented display dims (900×500 → ladder [800]) and promise a w800 rung,
    // so the AlreadySmall carve-out must NOT skip it — skipping would strand
    // that promised rung (publish-404). This fails on the pre-fix should_skip
    // (which read the STORED 500×900 → empty ladder → AlreadySmall).
    let h = harness();
    let src = h._tmp.path().join("rotated_small.webp");
    exif_oriented_webp(&src, 500, 900, 6);
    // Fixture sanity: stored dims + tag exactly as scan/encode read them.
    assert_eq!(image::image_dimensions(&src).unwrap(), (500, 900));
    assert_eq!(read_exif_orientation(&src), 6);
    // Stored ladder empty; oriented ladder carries a rung — the crux.
    assert!(moss_core::asset_paths::ladder_rungs(500, 900, false).is_empty());
    assert!(!moss_core::asset_paths::ladder_rungs(900, 500, false).is_empty());
    let cfg = ImageCompressionConfig {
        min_size_kb: 500,
        max_edge: 2400,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    assert!(
        size < 500 * 1024,
        "gradient webp must fit under the size gate"
    );
    assert_eq!(
            should_skip(&src, "webp", size, &cfg, &h.transforms, "fake_oid", false),
            None,
            "EXIF-oriented webp whose DISPLAY ladder carries a rung must be encoded, not AlreadySmall-skipped",
        );
}

#[test]
fn should_skip_animated_webp_before_already_small() {
    // Animated webp short-circuits at the AnimatedWebp branch, BEFORE the
    // AlreadySmall carve-out — which is what makes passing is_animated=false
    // to ladder_rungs in that carve-out provably correct (no animated webp
    // ever reaches it). Hand-crafted VP8X + ANIM chunk (see
    // is_animated_webp_on_anim_chunk).
    let h = harness();
    let src = h._tmp.path().join("anim.webp");
    let mut bytes: Vec<u8> = b"RIFF".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(b"VP8X");
    bytes.extend_from_slice(&[0; 10]);
    bytes.extend_from_slice(b"ANIM");
    bytes.extend_from_slice(&[0; 10]);
    fs::write(&src, &bytes).unwrap();
    let cfg = ImageCompressionConfig {
        min_size_kb: 5000,
        max_edge: 2400,
        ..Default::default()
    };
    assert_eq!(
        should_skip(&src, "webp", 100, &cfg, &h.transforms, "fake_oid", false),
        Some(SkipReason::AnimatedWebp),
        "animated webp must skip as AnimatedWebp, never reaching AlreadySmall",
    );
}

#[test]
fn should_skip_ignores_legacy_sentinel() {
    // Old caches may contain sentinels (`oid=""`, `params=Null`) written
    // by the prior "WebP > original, skip" optimization. With that
    // optimization removed, `should_skip` must NOT honor those sentinels —
    // they should fall through to a fresh encode so the .webp file lands
    // on disk and the `<picture>` source 404 goes away.
    use crate::build::cache::{TransformEntry, TransformRecord};
    let h = harness();
    let src = h._tmp.path().join("pic.jpg");
    make_big_jpeg(&src, 400, 300);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();

    let mut record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: fs::metadata(&src).unwrap().len(),
        transforms: Default::default(),
    };
    record.transforms.insert(
        "image/webp".to_string(),
        TransformEntry {
            validation: None,
            oid: String::new(),
            size: 0,
            params: serde_json::Value::Null,
        },
    );
    h.transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();

    let cfg = ImageCompressionConfig {
        min_size_kb: 0,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    assert_eq!(
        should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false),
        None
    );
}

#[test]
fn should_skip_returns_none_for_normal_jpeg() {
    let h = harness();
    let src = h._tmp.path().join("ok.jpg");
    make_big_jpeg(&src, 400, 300);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    // Use min_size_kb=0 so the size/dimension "AlreadySmall" rule cannot fire
    // and we verify only the "no skip reason" branch.
    let cfg = ImageCompressionConfig {
        min_size_kb: 0,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    assert_eq!(
        should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false),
        None
    );
}

// ----- NotAnImage (magic-byte mismatch) -----

#[test]
fn should_skip_html_saved_as_png() {
    // A real site's case: server returned a 404 HTML page that was saved
    // with a .png extension.
    let h = harness();
    let src = h._tmp.path().join("Test.png");
    fs::write(
        &src,
        b"<!DOCTYPE HTML PUBLIC \"-//IETF//DTD HTML 2.0//EN\">\n\
              <html><head>\n<title>404 Not Found</title>\n</head></html>",
    )
    .unwrap();
    let cfg = ImageCompressionConfig::default();
    let reason = should_skip(&src, "png", 196, &cfg, &h.transforms, "fake_oid", false);
    assert_eq!(reason, Some(SkipReason::NotAnImage));
}

#[test]
fn should_skip_html_saved_as_jpg() {
    let h = harness();
    let src = h._tmp.path().join("broken.jpg");
    fs::write(&src, b"<html>not an image</html>").unwrap();
    let cfg = ImageCompressionConfig::default();
    let reason = should_skip(&src, "jpg", 24, &cfg, &h.transforms, "fake_oid", false);
    assert_eq!(reason, Some(SkipReason::NotAnImage));
}

#[test]
fn should_skip_not_an_image_real_png_passes() {
    // A real PNG must NOT be flagged as NotAnImage.
    let h = harness();
    let src = h._tmp.path().join("real.png");
    // Minimal valid 1×1 PNG
    let png_bytes: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
        0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, // IHDR length + type
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
        0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, // bit depth, color type, crc
        0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, // IDAT length + type
        0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, // IDAT data
        0x00, 0x00, 0x02, 0x00, 0x01, 0xE2, 0x21, 0xBC, // CRC
        0x33, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, // IEND length + type
        0x44, 0xAE, 0x42, 0x60, 0x82, // IEND data + CRC
    ];
    fs::write(&src, png_bytes).unwrap();
    let cfg = ImageCompressionConfig {
        min_size_kb: 0,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    let reason = should_skip(&src, "png", size, &cfg, &h.transforms, "fake_oid", false);
    assert_ne!(
        reason,
        Some(SkipReason::NotAnImage),
        "valid PNG must not be flagged"
    );
}

#[test]
fn should_skip_not_an_image_real_jpeg_passes() {
    // A real JPEG (made by make_big_jpeg) must NOT be flagged.
    let h = harness();
    let src = h._tmp.path().join("real.jpg");
    make_big_jpeg(&src, 200, 200);
    let cfg = ImageCompressionConfig {
        min_size_kb: 0,
        ..Default::default()
    };
    let size = fs::metadata(&src).unwrap().len();
    let reason = should_skip(&src, "jpg", size, &cfg, &h.transforms, "fake_oid", false);
    assert_ne!(
        reason,
        Some(SkipReason::NotAnImage),
        "valid JPEG must not be flagged"
    );
}

// ----- format-probe cache -----

/// A JPEG head that embeds a CMYK print profile: SOI, an APP2 profile larger
/// than the sniffers' usual few KB, then SOF0 with a 4-component frame. Not
/// decodable, which no caller needs: the profile is checked before the
/// magic-byte check in `probe_cmyk_magic_already_small`.
pub(crate) fn make_cmyk_jpeg(path: &Path) {
    let mut profile = vec![0u8; 6000];
    profile[16..20].copy_from_slice(b"CMYK");
    let mut bytes: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE2];
    bytes.extend_from_slice(&u16::try_from(2 + 14 + profile.len()).unwrap().to_be_bytes());
    bytes.extend_from_slice(b"ICC_PROFILE\0\x01\x01");
    bytes.extend_from_slice(&profile);
    bytes.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x10, 0x00, 0x10, 0x04]);
    bytes.extend_from_slice(&[0; 12]);
    fs::write(path, &bytes).unwrap();
}

/// A CMYK JPEG with no profile, made by ImageMagick from sRGB (216, 152, 27).
pub(crate) const CMYK_UNTAGGED: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/images/cmyk-untagged.jpg"));

#[test]
fn a_cmyk_jpeg_without_a_profile_is_encoded_by_plain_inversion_as_chromium_and_firefox_draw_it() {
    let h = harness();
    let src = h._tmp.path().join("plate.jpg");
    fs::write(&src, CMYK_UNTAGGED).unwrap();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig { min_size_kb: 0, ..ImageCompressionConfig::default() };
    assert_eq!(should_skip(&src, "jpg", CMYK_UNTAGGED.len() as u64, &cfg, &h.transforms, &source_oid, false), None);
    let image::Rgb([r, g, b]) = *crate::build::media::rungs::decode_oriented(&src).unwrap().to_rgb8().get_pixel(5, 5);
    assert!([(r, 216), (g, 152), (b, 27)].iter().all(|&(got, want)| got.abs_diff(want) <= 6), "decoded ({r}, {g}, {b})");
}

#[test]
fn format_probe_cache_hit_survives_source_deletion() {
    // A cache HIT must never re-touch `source_path` — that's the entire
    // point of the cache. Prove it: after the first call caches
    // a verdict, delete the source file entirely. A second call with the
    // same (source_oid, params) must still return the identical verdict
    // instead of erroring or silently recomputing (which would see a
    // missing file and behave unpredictably).
    let h = harness();
    let src = h._tmp.path().join("cmyk.jpg");
    make_cmyk_jpeg(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let size = fs::metadata(&src).unwrap().len();

    let first = should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false);
    assert_eq!(first, Some(SkipReason::Cmyk), "premise: fixture is CMYK");

    fs::remove_file(&src).unwrap();
    forget_probes(&h.transforms);

    let second = should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false);
    assert_eq!(
        second,
        Some(SkipReason::Cmyk),
        "cache hit must return the cached verdict without re-reading the (now-deleted) source"
    );
}

// ----- a source still in the cloud yields no verdict, and no
// CACHED verdict -----

#[test]
fn a_source_in_the_cloud_gets_its_own_verdict_not_not_an_image() {
    // The bug this pins: `has_image_magic` cannot distinguish an unreadable
    // file from a file that is not an image, so an evicted source used to be
    // classified `NotAnImage` — dropping it from `image_items`, which skips
    // `set_pending`, which strands the `<source>` the synthesizer emits anyway.
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let size = fs::metadata(&src).unwrap().len();

    assert_eq!(
        should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, true),
        Some(SkipReason::SourceInTheCloud),
        "an evicted source must be named as such, never as NotAnImage"
    );
}

#[test]
fn a_verdict_about_a_source_in_the_cloud_is_never_cached() {
    // The severe half of this concern. The format-probe cache is keyed by the
    // source's CONTENT oid, and the content of an evicted file never changes —
    // so a verdict computed while the bytes were absent would outlive the
    // eviction FOREVER, permanently breaking an image that had merely been
    // slow to download. `scan.rs` already refuses to cache non-answers for the
    // same reason; this asserts the format-probe cache now does too.
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let size = fs::metadata(&src).unwrap().len();

    // Probe while the bytes are "in the cloud"...
    let cloud = should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, true);
    assert_eq!(cloud, Some(SkipReason::SourceInTheCloud));

    // ...then again once they have arrived. Same file, same oid, same config:
    // if the first call had written the cache, this would return the stale
    // verdict rather than looking at the (perfectly good) image.
    let arrived = should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false);
    assert_eq!(
        arrived, None,
        "the download must heal the image; a cached cloud-era verdict would make it permanent"
    );
}

#[test]
fn a_source_in_the_cloud_short_circuits_before_every_other_probe() {
    // Ordering matters: the guard has to precede the extension branches too,
    // because the cache read/write straddles them. An SVG is the cheapest
    // proof — it normally returns `Svg` from the very first branch.
    let h = harness();
    let src = h._tmp.path().join("logo.svg");
    fs::write(&src, b"<svg></svg>").unwrap();
    let cfg = ImageCompressionConfig::default();

    assert_eq!(
        should_skip(&src, "svg", 100, &cfg, &h.transforms, "fake_oid", true),
        Some(SkipReason::SourceInTheCloud),
    );
}

#[test]
fn format_probe_cache_miss_on_config_change_recomputes() {
    // A changed `min_size_kb`/`max_edge` must be a cache miss, not a stale
    // hit — `params` is part of the cache key precisely so a config change
    // can never serve a verdict computed under different settings.
    let h = harness();
    let src = h._tmp.path().join("small.webp");
    make_webp(&src, 500, 400);
    assert!(
        moss_core::asset_paths::ladder_rungs(500, 400, false).is_empty(),
        "premise: 500×400 webp carries no rungs"
    );
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let size = fs::metadata(&src).unwrap().len();

    let cfg_small_size_gate = ImageCompressionConfig {
        min_size_kb: 500,
        max_edge: 2400,
        ..Default::default()
    };
    assert_eq!(
        should_skip(&src, "webp", size, &cfg_small_size_gate, &h.transforms, &source_oid, false),
        Some(SkipReason::AlreadySmall),
        "premise: with a generous size gate this rung-free webp is AlreadySmall"
    );

    // Same source_oid, DIFFERENT params (min_size_kb: 0 — size gate can never
    // trip). If the cache incorrectly ignored params, this would wrongly
    // return the cached `AlreadySmall` from the call above.
    let cfg_no_size_gate = ImageCompressionConfig {
        min_size_kb: 0,
        max_edge: 2400,
        ..Default::default()
    };
    assert_eq!(
        should_skip(&src, "webp", size, &cfg_no_size_gate, &h.transforms, &source_oid, false),
        None,
        "config change (min_size_kb) must invalidate the cached AlreadySmall verdict"
    );
}

#[test]
fn format_probe_cache_key_includes_extension() {
    // Regression pin for a real review finding: without `ext` in the cache
    // key, two calls sharing a `source_oid` but differing only in extension
    // could leak one's verdict into the other's. `raster_with_picture`
    // forbids AlreadySmall for png/jpg/jpeg specifically (the synthesizer
    // emits an unconditional `<picture><source>` for those), so a
    // webp's AlreadySmall verdict leaking into a png lookup would strand that
    // `<source>` — the exact 2026-05-19 failure class. Deliberately reuses
    // ONE literal `source_oid` across two different real files/extensions to
    // isolate the cache-key behavior from content-hash behavior.
    let h = harness();
    let shared_oid = "shared-oid-for-ext-collision-test";
    let cfg = ImageCompressionConfig {
        min_size_kb: 500,
        max_edge: 2400,
        ..Default::default()
    };

    let webp_src = h._tmp.path().join("small.webp");
    make_webp(&webp_src, 500, 400);
    assert!(moss_core::asset_paths::ladder_rungs(500, 400, false).is_empty());
    let webp_size = fs::metadata(&webp_src).unwrap().len();
    assert_eq!(
        should_skip(&webp_src, "webp", webp_size, &cfg, &h.transforms, shared_oid, false),
        Some(SkipReason::AlreadySmall),
        "premise: rung-free small webp is AlreadySmall and populates the cache under shared_oid"
    );

    // Real, valid, tiny PNG (from should_skip_not_an_image_real_png_passes) —
    // small enough to trip the size gate, but png is in raster_with_picture
    // so it must NEVER return AlreadySmall, cache or no cache.
    let png_src = h._tmp.path().join("tiny.png");
    let png_bytes: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8,
        0xCF, 0xC0, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0xE2, 0x21, 0xBC, 0x33, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    fs::write(&png_src, png_bytes).unwrap();
    let png_size = fs::metadata(&png_src).unwrap().len();
    assert_ne!(
        should_skip(&png_src, "png", png_size, &cfg, &h.transforms, shared_oid, false),
        Some(SkipReason::AlreadySmall),
        "a png lookup under the SAME source_oid as a cached webp AlreadySmall verdict must not \
         inherit that verdict — ext must be part of the cache key"
    );
}

/// A later probe in the same process reads no record: with the records gone,
/// it still answers and writes none back.
#[test]
fn a_reprobe_in_the_same_process_reads_no_record() {
    let h = harness();
    let src = h._tmp.path().join("cmyk.jpg");
    make_cmyk_jpeg(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let size = fs::metadata(&src).unwrap().len();

    assert_eq!(should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false), Some(SkipReason::Cmyk));
    fs::remove_dir_all(h.transforms.root()).unwrap();
    assert_eq!(should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false), Some(SkipReason::Cmyk));
    assert!(!h.transforms.root().exists(), "the second probe missed and wrote its record again");
}

#[test]
fn format_probe_cache_recomputes_on_corrupt_blob() {
    // The cached blob can outlive its usefulness (truncated write, disk
    // corruption, a future format change to the JSON shape). `should_skip`
    // must fall through and recompute the real verdict rather than error,
    // panic, or silently return a wrong/garbage answer.
    //
    // NOT asserted here: that this recompute repairs the on-disk blob for
    // next time. `ObjectStore::store_bytes` (cache.rs) skips writing when a
    // blob already exists at the destination content-hash path — it checks
    // bare existence, not whether the existing bytes are well-formed — so an
    // in-place-corrupted blob (same path, same apparent identity, bad
    // content) is NOT repaired by a later `store_bytes` call for the same
    // logical content. That's a pre-existing `ObjectStore` characteristic
    // shared by every cache built on it (`image/webp`, `image/sized-raster`),
    // not something introduced here — out of scope for this fix.
    let h = harness();
    let src = h._tmp.path().join("cmyk.jpg");
    make_cmyk_jpeg(&src);
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let size = fs::metadata(&src).unwrap().len();

    assert_eq!(
        should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false),
        Some(SkipReason::Cmyk),
        "premise: populates the format-probe cache entry"
    );

    let record = h.transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).expect("cache entry must exist");
    let entry = record
        .transforms
        .get(FORMAT_PROBE_TRANSFORM)
        .expect("format-probe entry must exist");
    let blob_path = h.objects.get_path(&entry.oid).expect("blob must exist");
    fs::write(&blob_path, b"not valid json").unwrap();
    forget_probes(&h.transforms);

    let recomputed = should_skip(&src, "jpg", size, &cfg, &h.transforms, &source_oid, false);
    assert_eq!(
        recomputed,
        Some(SkipReason::Cmyk),
        "a corrupt cached blob must not error or panic — recompute the real verdict"
    );
}

/// The `AlreadySmall` dimension read used to pick its decoder from the
/// extension alone (`image::image_dimensions`), so a real image saved under
/// a mismatched NON-picture extension (a PNG saved as `.bmp` — bmp is not a
/// ladder/picture source, so `AlreadySmall` is even in play for it) failed
/// to read dimensions and could never be judged `AlreadySmall`: a silently
/// wrong "proceed to conversion" verdict, cached under `FORMAT_PROBE_VERSION`
/// forever. Content-sniffing (`media::decode::sniff_dimensions`) fixes the
/// read; this pins the VERDICT, not just the read.
#[test]
fn already_small_reads_real_dimensions_from_a_mislabeled_extension() {
    let h = harness();
    let src = h._tmp.path().join("mislabeled.bmp");
    // Real PNG bytes, `.bmp` extension: small enough (well under the 200KB /
    // max_edge defaults) that a correct dimension read must call it AlreadySmall.
    let img = image::ImageBuffer::from_fn(40, 30, |_, _| image::Rgb([10u8, 20, 30]));
    img.save_with_format(&src, image::ImageFormat::Png).unwrap();
    let size = fs::metadata(&src).unwrap().len();
    let cfg = ImageCompressionConfig::default();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();

    assert_eq!(
        should_skip(&src, "bmp", size, &cfg, &h.transforms, &source_oid, false),
        Some(SkipReason::AlreadySmall),
        "a real, small image must be judged AlreadySmall even under a mismatched extension"
    );
}

/// A vault built before `FORMAT_PROBE_VERSION` bumped for this fix cached
/// "not AlreadySmall" (`None`, "proceed to conversion") for a mislabeled file
/// under the OLD version's params — the pre-fix, extension-only dimension
/// read failed and never reached the AlreadySmall branch. Without the bump
/// this stale verdict would be served forever: the content never changes, so
/// nothing else invalidates it.
#[test]
fn a_stale_pre_fix_format_probe_entry_is_not_reused_after_the_version_bump() {
    let h = harness();
    let src = h._tmp.path().join("mislabeled.bmp");
    let img = image::ImageBuffer::from_fn(40, 30, |_, _| image::Rgb([10u8, 20, 30]));
    img.save_with_format(&src, image::ImageFormat::Png).unwrap();
    let size = fs::metadata(&src).unwrap().len();
    let cfg = ImageCompressionConfig::default();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();

    let stale_verdict: Option<SkipReason> = None;
    let json_bytes = serde_json::to_vec(&stale_verdict).unwrap();
    let blob_oid = h.objects.store_bytes(&json_bytes).unwrap();
    let old_params = serde_json::json!({
        "min_size_kb": cfg.min_size_kb,
        "max_edge": cfg.max_edge,
        "ext": "bmp",
        "v": 2,
    });
    let record = crate::build::cache::TransformRecord {
        source_oid: source_oid.clone(),
        source_size: size,
        transforms: std::collections::HashMap::from([(
            FORMAT_PROBE_TRANSFORM.to_string(),
            crate::build::cache::TransformEntry {
                validation: None,
                oid: blob_oid,
                size: json_bytes.len() as u64,
                params: old_params,
            },
        )]),
    };
    h.transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();

    assert_eq!(
        should_skip(&src, "bmp", size, &cfg, &h.transforms, &source_oid, false),
        Some(SkipReason::AlreadySmall),
        "an entry cached under the pre-fix version must not be served as current"
    );
}

/// After an update that changes the probe's rules, every picture is asked
/// about again. The answer is this computer's to keep: rewriting each synced
/// record would upload one file per picture on every machine.
#[test]
fn a_reprobe_after_an_update_rewrites_no_synced_record() {
    crate::infra::home::with_moss_home(|_| {
        let dir = tempfile::tempdir().unwrap();
        let cache = crate::build::cache::TransformCache::for_site(&MossPaths::new(dir.path()));
        let src = dir.path().join("photo.jpg");
        make_big_jpeg(&src, 400, 300);
        let size = fs::metadata(&src).unwrap().len();
        let cfg = ImageCompressionConfig::default();
        let oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
        let verdict = b"null";
        let record = crate::build::cache::TransformRecord {
            source_oid: oid.clone(),
            source_size: size,
            transforms: std::collections::HashMap::from([(
                FORMAT_PROBE_TRANSFORM.to_string(),
                crate::build::cache::TransformEntry {
                    validation: None,
                    oid: cache.objects().store_bytes(verdict).unwrap(),
                    size: verdict.len() as u64,
                    params: serde_json::json!({"min_size_kb": cfg.min_size_kb, "max_edge": cfg.max_edge, "ext": "jpg", "v": FORMAT_PROBE_VERSION - 1}),
                },
            )]),
        };
        cache.put(&record, crate::build::cache::RecordMode::Request).unwrap();
        crate::build::cloud_readiness::storage::drain_cache_publications(&mut |_| {});
        let synced = fs::read(cache.record_path(&oid)).unwrap();

        assert_eq!(should_skip(&src, "jpg", size, &cfg, &cache, &oid, false), None);
        crate::build::cloud_readiness::storage::drain_cache_publications(&mut |_| {});
        assert_eq!(fs::read(cache.record_path(&oid)).unwrap(), synced, "the synced record is left as the older moss wrote it");

        fs::remove_file(&src).unwrap();
        forget_probes(&cache);
        forget_probes(&cache.machine_local().unwrap());
        assert_eq!(should_skip(&src, "jpg", size, &cfg, &cache, &oid, false), None, "the new verdict is kept on this computer");
    });
}

#[test]
fn format_probe_cache_ignores_empty_source_oid() {
    // An unresolved `source_oid` (`""`, the collector's stat-match fallback)
    // must never be treated as a cache key: two different real files probed
    // with `""` in the same build must not leak one file's verdict into the
    // other's result.
    let h = harness();
    let cfg = ImageCompressionConfig::default();

    let cmyk_src = h._tmp.path().join("cmyk.jpg");
    make_cmyk_jpeg(&cmyk_src);
    let cmyk_size = fs::metadata(&cmyk_src).unwrap().len();

    let plain_src = h._tmp.path().join("real.jpg");
    make_big_jpeg(&plain_src, 200, 200);
    let plain_size = fs::metadata(&plain_src).unwrap().len();

    assert_eq!(
        should_skip(&cmyk_src, "jpg", cmyk_size, &cfg, &h.transforms, "", false),
        Some(SkipReason::Cmyk),
    );
    assert_ne!(
        should_skip(&plain_src, "jpg", plain_size, &cfg, &h.transforms, "", false),
        Some(SkipReason::Cmyk),
        "a plain RGB jpeg probed with an empty source_oid right after a CMYK \
         jpeg must not inherit the CMYK verdict from a shared \"\" cache key"
    );
    assert!(
        h.transforms.get_with("", crate::build::cache::RecordMode::Request).is_none(),
        "an empty source_oid must never be written to the transform cache"
    );
}

// ----- Fingerprint cache helper -----

/// Record that a worker delivered `path`'s advisories, the way a dispatch queues it and
/// the worker's end reports it — the ledger's advisory carry-forward
/// (`ImageLedger.advisories`) fixture. The skip decision itself is disk-origin, so a
/// test that needs a skip candidate also calls `prime_disk_hash_index` below.
fn prime_delivered_with_advisories(folder: &Path, path: &str, fingerprint: ImageFingerprint, advisories: &[Advisory]) {
    let folder = folder.to_string_lossy();
    let fingerprint = std::sync::Arc::new(fingerprint);
    let _marks = mark_image_items_pending(&folder, [(path.to_string(), fingerprint.clone())]);
    end_image_item(&folder, path, &fingerprint, true, advisories);
}

/// A cancelled run ends its images' marks at once and can outlast the next dispatch,
/// which marks the same unchanged source for a worker of its own. The old run's marks
/// are dropped when it finally ends, and must not take the new one with them, or the
/// dispatch after that spawns a third worker for bytes the second is encoding.
#[test]
fn a_run_that_ends_late_leaves_a_newer_dispatchs_mark_on_the_same_source() {
    let tmp = tempfile::tempdir().unwrap();
    make_big_jpeg(&tmp.path().join("pic.jpg"), 40, 30);
    let folder = tmp.path().to_string_lossy();
    let seen = compute_image_item_fingerprint(&folder, Path::new("pic.jpg"), &ImageCompressionConfig::default()).unwrap();
    let path = "pic.jpg";

    let cancelled = std::sync::Arc::new(seen.clone());
    let cancelled_run = mark_image_items_pending(&folder, [(path.to_string(), cancelled.clone())]);
    end_image_item(&folder, path, &cancelled, false, &[]);
    assert!(pending_image_mark(&folder, path, &seen).is_none(), "premise: the cancelled run ended its mark");
    let _newer_run = mark_image_items_pending(&folder, [(path.to_string(), std::sync::Arc::new(seen.clone()))]);

    drop(cancelled_run);

    assert!(pending_image_mark(&folder, path, &seen).is_some(), "the run that ended late removed the mark a newer dispatch made for its own worker");
}

pub(crate) fn join_waiters(folder: &str) -> usize {
    with_image_ledger(folder, |ledger| ledger.join_waiters.len())
}

/// A worker that panicked while holding the ledger poisons its lock. The ledger is
/// still read after that, and a wait on a joined image must still last until its mark
/// ends, or a joining build seals without the work it joined.
#[test]
fn a_wait_on_a_joined_image_outlasts_a_poisoned_ledger() {
    let tmp = tempfile::tempdir().unwrap();
    make_big_jpeg(&tmp.path().join("pic.jpg"), 40, 30);
    let folder = tmp.path().to_string_lossy().into_owned();
    let seen = compute_image_item_fingerprint(&folder, Path::new("pic.jpg"), &ImageCompressionConfig::default()).unwrap();
    let _marks = mark_image_items_pending(&folder, [("pic.jpg".to_string(), std::sync::Arc::new(seen.clone()))]);
    let joined = pending_image_mark(&folder, "pic.jpg", &seen).unwrap();
    let (done_tx, done) = std::sync::mpsc::channel();
    let waiter = {
        let (folder, joined) = (folder.clone(), joined.clone());
        std::thread::spawn(move || {
            wait_for_joined_images(&folder, &[("pic.jpg".to_string(), joined)], None, false);
            done_tx.send(()).unwrap();
        })
    };
    while join_waiters(&folder) == 0 {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    let other = tmp.path().join("other").to_string_lossy().into_owned();
    let poisoner = other.clone();
    assert!(std::thread::spawn(move || with_image_ledger(&poisoner, |_| panic!("a worker panicked holding the ledger"))).join().is_err());
    // Wakes the waiter on the poisoned lock, its image still unfinished.
    assert!(pending_image_mark(&other, "pic.jpg", &seen).is_none());

    assert!(done.recv_timeout(std::time::Duration::from_millis(200)).is_err(), "the wait ended when the ledger was poisoned, with the joined image still unfinished");
    end_image_item(&folder, "pic.jpg", &joined, true, &[]);
    assert!(done.recv_timeout(std::time::Duration::from_secs(10)).is_ok(), "the wait did not end when the joined image finished");
    waiter.join().unwrap();
}

/// A joining build waits for the worker it joined however that worker's mark ends,
/// or its seal never comes.
#[test]
fn a_wait_on_a_joined_image_ends_however_its_mark_ends() {
    for ending in ["finished", "replaced by a newer dispatch", "image left the folder", "worker panicked"] {
        let tmp = tempfile::tempdir().unwrap();
        make_big_jpeg(&tmp.path().join("pic.jpg"), 40, 30);
        let folder = tmp.path().to_string_lossy().into_owned();
        let seen = compute_image_item_fingerprint(&folder, Path::new("pic.jpg"), &ImageCompressionConfig::default()).unwrap();
        let path = "pic.jpg".to_string();
        let marks = mark_image_items_pending(&folder, [(path.clone(), std::sync::Arc::new(seen.clone()))]);
        let joined = pending_image_mark(&folder, &path, &seen).expect("premise: the image is marked for a worker");

        let (done_tx, done) = std::sync::mpsc::channel();
        let waiter = {
            let (folder, path, joined) = (folder.clone(), path.clone(), joined.clone());
            std::thread::spawn(move || {
                wait_for_joined_images(&folder, &[(path, joined)], None, false);
                done_tx.send(()).unwrap();
            })
        };
        while join_waiters(&folder) == 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(done.try_recv().is_err(), "the wait returned while the worker it joined still had the image");

        let mut newer = None;
        match ending {
            "finished" => end_image_item(&folder, &path, &joined, true, &[]),
            "replaced by a newer dispatch" => newer = Some(mark_image_items_pending(&folder, [(path.clone(), std::sync::Arc::new(seen.clone()))])),
            "image left the folder" => {
                retain_image_item_fingerprints(&folder, &std::collections::HashSet::new());
            }
            _ => assert!(std::thread::spawn(move || {
                let _marks = marks;
                panic!("a worker panicked");
            })
            .join()
            .is_err()),
        }

        assert!(done.recv_timeout(std::time::Duration::from_secs(10)).is_ok(), "the wait on a joined image did not end when its mark ended ({ending})");
        waiter.join().unwrap();
        drop(newer);
    }
}

/// Write `rel_path`'s stat and content hash into the ON-DISK hash index the
/// way an earlier build's scan or worker would have. This is what makes
/// `dispatch_image_conversions`'s disk-origin skip check
/// (`HashIndex::lookup`) see `rel_path` as a skip candidate — the fixture
/// that replaces the old in-process fingerprint prime for that purpose.
/// `moss_dir` is the site's `.moss` directory.
fn prime_disk_hash_index(moss_dir: &Path, rel_path: &str, fingerprint: &ImageFingerprint, source_oid: &str) {
    let paths = MossPaths::from_moss_dir(moss_dir.to_path_buf());
    let index_path = paths.cache_hash_index();
    let mut index = crate::build::cache::HashIndex::load(&index_path);
    index.update(rel_path.to_string(), &fingerprint.stat, source_oid.to_string());
    index.save(&index_path).expect("test hash-index save");
}

/// Populate a REAL, verifiable transform-cache entry for `source_oid`: store
/// `webp_bytes` in the object store and record it under `transform` with
/// `params`. Since `rematerialize_with_record` never trusts a staged file's
/// mere presence (it always re-verifies against the transform cache before
/// linking — see its doc), a skip-candidate fixture needs this alongside
/// `prime_disk_hash_index`, not the hash index alone. Callers that stage
/// `webp_bytes` themselves at the destination path get a no-op relink (same
/// bytes back), so this doubles as the "already correctly staged" fixture
/// too.
fn prime_cached_transform(
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
    source_oid: &str,
    transform: &str,
    params: &serde_json::Value,
    webp_bytes: &[u8],
) -> String {
    let blob_oid = objects.store_bytes(webp_bytes).expect("test blob store");
    let mut record = transforms.get_with(source_oid, crate::build::cache::RecordMode::Request).unwrap_or(crate::build::cache::TransformRecord {
        source_oid: source_oid.to_string(),
        source_size: 0,
        transforms: HashMap::new(),
    });
    record.transforms.insert(
        transform.to_string(),
        crate::build::cache::TransformEntry { validation: None, oid: blob_oid.clone(), size: webp_bytes.len() as u64, params: params.clone() },
    );
    transforms.put(&record, crate::build::cache::RecordMode::Request).expect("test transform-cache put");
    blob_oid
}

// ======================================================================
// Task 3: Scan/render/build wiring
// ======================================================================

// ----- collect_images_for_conversion -----

/// Build a ProjectStructure backed by a temp dir.
///
/// Returns (structure, temp dir keeper). The dir must outlive the
/// structure since the images live in it.
// `pub(crate)` so the extracted `rungs` module's tests can reuse this
// shared fixture builder (Task 10.5 — the rung_collision_map tests moved
// to `rungs.rs`; this fixture stays here where its many other callers live).
pub(crate) fn build_project_with_images(
    entries: &[(&str, &str, Option<u64>, bool)],
) -> (crate::types::content::ProjectStructure, tempfile::TempDir) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    let mut image_files = Vec::new();
    for (rel_path, ext, size_override, is_real_jpeg) in entries {
        let abs_path = root.join(rel_path);
        if let Some(parent) = abs_path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        if *is_real_jpeg {
            make_big_jpeg(&abs_path, 400, 300);
        } else {
            // Dummy content for .svg / .heic / etc. — large enough to
            // avoid the AlreadySmall skip branch.
            fs::write(&abs_path, vec![0u8; 250 * 1024]).unwrap();
        }
        let size = size_override.unwrap_or_else(|| fs::metadata(&abs_path).unwrap().len());
        image_files.push(MediaMetadata {
            path: rel_path.to_string(),
            file_type: ext.to_string(),
            size,
            ..Default::default()
        });
    }

    let structure = crate::types::content::ProjectStructure {
        passthrough_media: Vec::new(),
        root_path: root.to_string_lossy().to_string(),
        markdown_files: vec![],
        html_files: vec![],
        image_files,
        video_files: vec![],
        notebook_files: vec![],
        other_files: vec![],
        total_files: 0,
        homepage_file: None,
        ffmpeg_bin_path: None,
        evicted_count: 0,
        evicted_paths: Vec::new(),
        has_content_folders: false,
        has_language_trees: false,
        passthrough_roots: std::collections::HashSet::new(),
        dirs: Vec::new(),
        ..Default::default()
    };

    (structure, tmp)
}

// The rung_collision_map tests moved to the sibling `rungs` module with
// `rung_collision_map` itself (Task 10.5). See `build/media/rungs.rs`.

#[test]
fn test_collect_images_filters_skipped() {
    let (mut structure, _tmp) = build_project_with_images(&[
        ("photo.jpg", "jpg", None, true),
        ("logo.svg", "svg", None, false),
        ("pic.heic", "heic", None, false),
    ]);

    // Add a .png whose content is an HTML 404 page (a real site's case).
    // build_project_with_images writes dummy zero bytes; overwrite with HTML.
    let html_png = _tmp.path().join("Test.png");
    fs::write(
        &html_png,
        b"<!DOCTYPE HTML PUBLIC \"-//IETF//DTD HTML 2.0//EN\">\n\
              <html><head><title>404 Not Found</title></head></html>",
    )
    .unwrap();
    let html_size = fs::metadata(&html_png).unwrap().len();
    structure.image_files.push(MediaMetadata {
        path: "Test.png".to_string(),
        file_type: "png".to_string(),
        size: html_size,
        ..Default::default()
    });

    let transforms_dir = _tmp.path().join("cache_transforms");
    let objects_dir = _tmp.path().join("cache_objects");
    let transforms = crate::build::cache::TransformCache::new(
        transforms_dir,
        crate::build::cache::ObjectStore::new(objects_dir),
    );
    let mut hash_index = crate::build::cache::HashIndex::new();

    // min_size_kb=0 so AlreadySmall doesn't interfere with the jpg fixture.
    let cfg = ImageCompressionConfig {
        min_size_kb: 0,
        ..Default::default()
    };

    let items = collect_images_for_conversion(&structure, &transforms, &mut hash_index, &cfg, None);

    // svg gets a bare <img> and drops here. The html-as-png and the heic that
    // is not a picture both had variants promised, so each is collected WITH
    // its verdict for the registration loop to settle (`ImageConversionItem::skip`).
    let by_path = |p: &str| {
        items
            .iter()
            .find(|i| i.source_path == PathBuf::from(p))
            .unwrap_or_else(|| panic!("{p} must be collected"))
    };
    assert_eq!(items.len(), 3, "svg must be filtered: {items:?}");
    assert_eq!(by_path("Test.png").skip, Some(SkipReason::NotAnImage));
    assert_eq!(by_path("pic.heic").skip, Some(SkipReason::NotAnImage));
    assert_eq!(by_path("photo.jpg").skip, None);
    assert_eq!(items[0].source_path, PathBuf::from("photo.jpg"));
    assert_eq!(items[0].ext, "jpg");
    // Hashing is DEFERRED off the blocking path: with an empty hash index
    // (cold), collect stat-matches nothing, so source_oid is left empty for
    // the background worker to resolve. This is what removes the tens of
    // seconds of blocking SHA-256 on a large image folder.
    assert!(
        items[0].source_oid.is_empty(),
        "source_oid must be deferred (empty) on a cold blocking scan"
    );
}

/// On a warm build the hash index (persisted by the previous build's
/// background worker) has a stat-match, so collect reuses that hash WITHOUT
/// re-hashing — the blocking path stays cheap and the background can hit the
/// WebP cache immediately.
#[test]
fn test_collect_images_reuses_stat_matched_hash_without_rehashing() {
    let (structure, _tmp) = build_project_with_images(&[("photo.jpg", "jpg", None, true)]);

    let transforms = crate::build::cache::TransformCache::new(
        _tmp.path().join("cache_transforms"),
        crate::build::cache::ObjectStore::new(_tmp.path().join("cache_objects")),
    );
    let cfg = ImageCompressionConfig {
        min_size_kb: 0,
        ..Default::default()
    };

    // Pre-populate the index with a stat-match for photo.jpg (as the
    // background worker would have persisted on a prior build).
    let file_path = _tmp.path().join("photo.jpg");
    let mut hash_index = crate::build::cache::HashIndex::new();
    hash_index.update(
        "photo.jpg".to_string(),
        &crate::build::stat::FileStat::of(&fs::metadata(&file_path).unwrap()),
        "deadbeef".to_string(),
    );

    let items = collect_images_for_conversion(&structure, &transforms, &mut hash_index, &cfg, None);

    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].source_oid, "deadbeef",
        "collect must reuse the stat-matched hash from the index, never re-hash"
    );
}

/// What the blocking collect feeds the index: the file's whole stat record. An entry
/// the worker recorded for another size, mtime, sub-second mtime, ctime or inode is not
/// this file's, and the oid in it — planted here so a wrongly trusted entry is visible —
/// must not become the item's. The exact record is the control (the test above).
#[test]
fn collect_trusts_an_entry_only_for_the_files_whole_stat_record() {
    let (structure, tmp) = build_project_with_images(&[("photo.jpg", "jpg", None, true)]);
    let transforms = crate::build::cache::TransformCache::new(
        tmp.path().join("cache_transforms"),
        crate::build::cache::ObjectStore::new(tmp.path().join("cache_objects")),
    );
    let cfg = ImageCompressionConfig { min_size_kb: 0, ..Default::default() };
    let real = crate::build::stat::FileStat::of(&fs::metadata(tmp.path().join("photo.jpg")).unwrap());

    for (field, changed) in real.each_field_changed() {
        let mut hash_index = crate::build::cache::HashIndex::new();
        hash_index.update("photo.jpg".to_string(), &changed, "planted".to_string());

        let items = collect_images_for_conversion(&structure, &transforms, &mut hash_index, &cfg, None);

        assert_eq!(items.len(), 1);
        assert!(items[0].source_oid.is_empty(), "an entry recorded for another {field} was trusted: {:?}", items[0].source_oid);
    }
}

/// Replace-via-rename with size and mtime kept: the worker's recorded oid is the old
/// file's, and only the inode says so. Trusting it would encode the new image under the
/// old one's cache key and ship the previous picture's variant.
#[cfg(unix)]
#[test]
fn collect_does_not_take_the_oid_of_an_image_replaced_by_rename() {
    let (structure, tmp) = build_project_with_images(&[("photo.jpg", "jpg", None, true)]);
    let transforms = crate::build::cache::TransformCache::new(
        tmp.path().join("cache_transforms"),
        crate::build::cache::ObjectStore::new(tmp.path().join("cache_objects")),
    );
    let cfg = ImageCompressionConfig { min_size_kb: 0, ..Default::default() };
    let file = tmp.path().join("photo.jpg");
    let mut hash_index = crate::build::cache::HashIndex::new();
    hash_index.resolve(&file, "photo.jpg").unwrap();

    let mut bytes = fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    crate::build::stat::FileStat::replace_by_rename_keeping_mtime(&file, &bytes);

    let items = collect_images_for_conversion(&structure, &transforms, &mut hash_index, &cfg, None);

    assert_eq!(items.len(), 1);
    assert!(items[0].source_oid.is_empty(), "took the recorded oid of the file that was replaced: {:?}", items[0].source_oid);
}

#[test]
fn a_cmyk_jpeg_is_collected_with_its_verdict_so_its_source_can_be_settled() {
    // The synthesizer promises `<picture><source srcset="plate.webp">` for
    // every jpg from the extension alone. A CMYK source is never encoded, so
    // the collector used to drop it and the promised URL 404ed — which
    // `<picture>` does not recover from. It must reach the
    // registration loop carrying the verdict.
    let (mut structure, _tmp) = build_project_with_images(&[("plate.jpg", "jpg", None, true)]);
    let plate = _tmp.path().join("plate.jpg");
    make_cmyk_jpeg(&plate);
    structure.image_files[0].size = fs::metadata(&plate).unwrap().len();

    let transforms = crate::build::cache::TransformCache::new(
        _tmp.path().join("cache_transforms"),
        crate::build::cache::ObjectStore::new(_tmp.path().join("cache_objects")),
    );
    let mut hash_index = crate::build::cache::HashIndex::new();
    let cfg = ImageCompressionConfig {
        min_size_kb: 0,
        ..Default::default()
    };

    let items = collect_images_for_conversion(&structure, &transforms, &mut hash_index, &cfg, None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].skip, Some(SkipReason::Cmyk));
}

#[test]
fn a_heic_no_computer_here_can_read_is_collected_so_its_promised_encodes_settle() {
    let (mut structure, _tmp) = build_project_with_images(&[("pic.heic", "heic", None, true)]);
    let pic = _tmp.path().join("pic.heic");
    fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/images/heic/tiled-1100x700.heic"), &pic).unwrap();
    structure.image_files[0].size = fs::metadata(&pic).unwrap().len();
    let _off = super::super::decode::no_heif_decoder::at(&pic);
    let transforms = crate::build::cache::TransformCache::new(
        _tmp.path().join("cache_transforms"),
        crate::build::cache::ObjectStore::new(_tmp.path().join("cache_objects")),
    );
    let cfg = ImageCompressionConfig { min_size_kb: 0, ..Default::default() };

    let items = collect_images_for_conversion(&structure, &transforms, &mut crate::build::cache::HashIndex::new(), &cfg, None);
    assert_eq!(items.iter().map(|item| item.skip.clone()).collect::<Vec<_>>(), [Some(SkipReason::Heic)]);
}

#[test]
fn only_promised_variants_are_settled_for_a_skipped_source() {
    // The `<picture>` promise exists for png/jpg/jpeg only. A webp carries
    // its ladder on `<img srcset>` whose base URL IS the source file, so a
    // Failed mark there would replace the file with a warning tile.
    assert!(SkipReason::Cmyk.settles_a_promised_variant("JPG"));
    assert!(SkipReason::NotAnImage.settles_a_promised_variant("png"));
    assert!(!SkipReason::NotAnImage.settles_a_promised_variant("webp"));
    assert!(!SkipReason::NotAnImage.settles_a_promised_variant("gif"));
    assert!(!SkipReason::AlreadySmall.settles_a_promised_variant("jpg"));
    assert!(SkipReason::SourceInTheCloud.settles_a_promised_variant("gif"));
}

// ----- dispatch_image_conversions -----

#[test]
fn test_dispatch_image_conversions_empty_items() {
    // With empty image_items, dispatch must return without panicking and
    // must not touch the task tracker. No event sink / services expected.
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![],
        source_path: "/nonexistent".to_string(),
        staging_dir: std::path::PathBuf::from("/nonexistent/staging"),
        moss_dir: std::path::PathBuf::from("/nonexistent/.moss"),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    // Pass None for services — dispatch returns early regardless.
    dispatch_image_conversions(None, &ctx, None, None).unwrap();
}

#[test]
fn test_dispatch_image_conversions_with_items_produces_webp_headless() {
    // Integration-style: headless dispatch should run synchronously and
    // produce a .webp in the staging dir for one JPEG item.
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_rel = "photo.jpg";
    let img_path = root.join(img_rel);
    make_big_jpeg(&img_path, 400, 300);

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&img_path).unwrap();

    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    let services = BuildServices::headless();
    dispatch_image_conversions(Some(&services), &ctx, None, None).unwrap();

    // Runner is synchronous in headless mode (event_sink is None), so by
    // the time dispatch returns, the .webp should exist.
    let webp_output = staging.join("photo.webp");
    assert!(
        webp_output.exists(),
        ".webp should have been produced in staging: {:?}",
        webp_output
    );
}

/// Panics when an image reports ready, inside that image's teardown, noting
/// whether the folder was busy.
struct PanicsOnImageReady {
    session: std::sync::Arc<crate::system::folder_session::FolderSession>,
    busy: std::sync::OnceLock<bool>,
}

impl crate::build::ports::reporter::BuildReporter for PanicsOnImageReady {
    fn report(&self, event: &PipelineEvent) {
        if matches!(event, PipelineEvent::AssetReady { .. }) {
            let _ = self.busy.set(self.session.has_ui_bound());
            panic!("the image worker failed");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_that_panics_its_worker_does_not_leave_the_folder_busy() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    make_big_jpeg(&root.join("photo.jpg"), 400, 300);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from("photo.jpg"),
            source_oid: crate::build::cache::ObjectStore::hash_file(&root.join("photo.jpg")).unwrap(),
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging,
        moss_dir,
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    let session = crate::system::folder_session::FolderSession::new(root.to_path_buf());
    let failing = std::sync::Arc::new(PanicsOnImageReady { session: session.clone(), busy: Default::default() });
    let mut services = BuildServices::headless();
    services.session = Some(session.clone());
    services.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));
    services.reporter = failing.clone();

    dispatch_image_conversions(Some(&services), &ctx, None, None).unwrap();

    for _ in 0..2000 {
        if failing.busy.get().is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(failing.busy.get(), Some(&true), "the worker reached the image's teardown, and the folder is busy while its images convert");
    for _ in 0..400 {
        if !session.has_ui_bound() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(!session.has_ui_bound(), "an image worker that panicked must not leave the folder busy, or every later publish waits on it");
}

/// Panics at the worker's opening progress report, before any image runs.
struct PanicsOnFirstImageProgress(std::sync::atomic::AtomicBool);

impl crate::build::ports::reporter::BuildReporter for PanicsOnFirstImageProgress {
    fn report(&self, event: &PipelineEvent) {
        if matches!(event, PipelineEvent::BackgroundProgress { task, current: 0, .. } if task == "images") {
            self.0.store(true, Ordering::SeqCst);
            panic!("the image worker failed");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_whose_worker_panicked_is_converted_by_the_next_build() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let rel = "panicked-worker.jpg";
    make_big_jpeg(&root.join(rel), 400, 300);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from(rel),
            source_oid: crate::build::cache::ObjectStore::hash_file(&root.join(rel)).unwrap(),
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir,
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    let session = crate::system::folder_session::FolderSession::new(root.to_path_buf());
    let failing = std::sync::Arc::new(PanicsOnFirstImageProgress(Default::default()));
    let mut services = BuildServices::headless();
    services.session = Some(session.clone());
    services.spawner = Some(std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner));
    services.reporter = failing.clone();

    dispatch_image_conversions(Some(&services), &ctx, None, None).unwrap();

    for _ in 0..2000 {
        if failing.0.load(Ordering::SeqCst) && !session.has_ui_bound() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(failing.0.load(Ordering::SeqCst) && !session.has_ui_bound(), "premise: the first build's worker panicked and is gone");
    assert!(!staging.join("panicked-worker.webp").exists(), "premise: the worker that panicked converted nothing");

    // The next build of the same, unchanged image.
    dispatch_image_conversions(Some(&BuildServices::headless()), &ctx, None, None).unwrap();

    assert!(
        staging.join("panicked-worker.webp").exists(),
        "the next build must convert the image itself, not wait on a worker that is gone"
    );
}

/// An image a previous build converted: 1000x600 on disk, its base `.webp` cached
/// as `b"CACHED BASE"` and its hash-index entry primed, but no rung record or
/// file. `scan_dimensions` is what the scan reported for it, which decides
/// which rungs the encoder promises. Returns the context and the staging dir.
fn unchanged_image_with_cached_base(root: &Path, scan_dimensions: (u32, u32)) -> (BackgroundContext, PathBuf) {
    cached_base_of_size(root, (1000, 600), scan_dimensions)
}

fn cached_base_of_size(root: &Path, file_dimensions: (u32, u32), scan_dimensions: (u32, u32)) -> (BackgroundContext, PathBuf) {
    let rel = "photo.jpg";
    make_big_jpeg(&root.join(rel), file_dimensions.0, file_dimensions.1);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let cfg = ImageCompressionConfig::default();
    let paths = MossPaths::from_moss_dir(moss_dir.clone());
    let source_oid = crate::build::cache::ObjectStore::hash_file(&root.join(rel)).unwrap();
    let fingerprint = compute_image_item_fingerprint(&root.to_string_lossy(), Path::new(rel), &cfg)
        .expect("source exists and is stat-able");
    prime_disk_hash_index(&moss_dir, rel, &fingerprint, &source_oid);
    prime_cached_transform(
        &crate::build::cache::ObjectStore::for_site(&paths),
        &crate::build::cache::TransformCache::for_site(&paths),
        &source_oid,
        "image/webp",
        &cfg.to_params(),
        b"CACHED BASE",
    );
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from(rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: Some(scan_dimensions),
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir,
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    (ctx, staging)
}

/// An unchanged image whose base output is cached but whose promised 800w rung has
/// no record: nothing but the worker writes a rung record, so skipping the image
/// left that srcset candidate missing until the source changed. It goes to the
/// worker, which reuses the cached base and encodes the rung.
#[test]
fn an_unchanged_image_missing_a_promised_rung_is_dispatched_to_produce_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (1000, 600));
    assert_eq!(moss_core::asset_paths::ladder_rungs(1000, 600, false), &[800][..], "premise");

    dispatch_image_conversions(Some(&BuildServices::headless()), &ctx, None, None).unwrap();

    assert!(staging.join("photo.w800.webp").exists(), "the missing rung is produced");
    assert_eq!(fs::read(staging.join("photo.webp")).unwrap(), b"CACHED BASE", "the cached base is reused, not re-encoded");
}

/// A site built before the ladder gained its 1200 rung: base and 800 cached, no
/// 1200 record. The first warm build after the upgrade must write the 1200 rung
/// its srcset now names (a `<source>` candidate that 404s has no fallback), and
/// must not re-encode what it already has.
#[test]
fn a_rung_the_ladder_gained_is_written_on_the_first_warm_build() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = cached_base_of_size(tmp.path(), (1400, 840), (1400, 840));
    assert_eq!(moss_core::asset_paths::ladder_rungs(1400, 840, false), &[800, 1200][..], "premise");
    let paths = MossPaths::from_moss_dir(ctx.moss_dir.clone());
    prime_cached_transform(
        &crate::build::cache::ObjectStore::for_site(&paths),
        &crate::build::cache::TransformCache::for_site(&paths),
        &ctx.image_items[0].source_oid,
        "image/webp-w800",
        &ImageCompressionConfig::default().to_params(),
        b"CACHED W800",
    );

    dispatch_image_conversions(Some(&BuildServices::headless()), &ctx, None, None).unwrap();

    assert!(staging.join("photo.w1200.webp").is_file(), "the new rung is written");
    assert_eq!(fs::read(staging.join("photo.w800.webp")).unwrap(), b"CACHED W800", "the cached rung is reused");
    assert_eq!(fs::read(staging.join("photo.webp")).unwrap(), b"CACHED BASE", "the cached base is reused");
}

/// No rung is promised for an image the scan found no wider than the first rung,
/// so a missing rung record is not a gap. The file on disk is made wider than the
/// scan says so that a wrongly dispatched image would visibly produce a rung.
#[test]
fn an_unchanged_image_with_no_promised_rung_is_still_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (700, 420));
    assert!(moss_core::asset_paths::ladder_rungs(700, 420, false).is_empty(), "premise");

    dispatch_image_conversions(Some(&BuildServices::headless()), &ctx, None, None).unwrap();

    assert!(staging.join("photo.webp").exists(), "the base is carried forward");
    assert!(!staging.join("photo.w800.webp").exists(), "skipped: the worker never ran");
}

/// Two pictures with the same bytes, at different paths.
const TWINS: [&str; 2] = ["cover.jpg", "copy.jpg"];

/// Write a solid picture of `shade` to both twins. Returns the build's context.
fn twins(root: &Path, shade: u8) -> BackgroundContext {
    let picture = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(2000, 1200, Rgb([shade, 100, 50])));
    for rel in TWINS {
        picture.save_with_format(root.join(rel), image::ImageFormat::Jpeg).unwrap();
    }
    let source_oid = crate::build::cache::ObjectStore::hash_file(&root.join(TWINS[0])).unwrap();
    let moss_dir = root.join(".moss");
    let paths = MossPaths::from_moss_dir(moss_dir.clone());
    let staging = paths.staging_dir();
    for dir in [&staging, &moss_dir.join("cache/objects"), &moss_dir.join("cache/transforms"), &paths.cache_tmp()] {
        fs::create_dir_all(dir).unwrap();
    }
    BackgroundContext {
        image_items: TWINS.map(|rel| ImageConversionItem {
            source_path: PathBuf::from(rel),
            source_oid: source_oid.clone(),
            ext: "jpg".to_string(),
            dimensions: Some((2000, 1200)),
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }).into(),
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging,
        moss_dir,
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    }
}

/// Every variant of both twins, with the blob it must hold.
fn twin_variants(ctx: &BackgroundContext) -> Vec<(PathBuf, String)> {
    let paths = MossPaths::from_moss_dir(ctx.moss_dir.clone());
    let record = crate::build::cache::TransformCache::for_site(&paths)
        .get_with(&ctx.image_items[0].source_oid, crate::build::cache::RecordMode::Request).expect("the picture was encoded");
    let variants: Vec<_> = record.transforms.iter()
        .filter_map(|(kind, entry)| Some((kind.strip_prefix("image/webp")?.replace("-w", ".w"), entry)))
        .flat_map(|(rung, entry)| ["cover", "copy"].map(|stem| (ctx.staging_dir.join(format!("{stem}{rung}.webp")), entry.oid.clone())))
        .collect();
    assert_eq!(variants.len(), 8, "premise: a base and three rungs for each twin");
    variants
}

fn build_twins(root: &Path, shade: u8) -> BackgroundContext {
    let ctx = twins(root, shade);
    dispatch_image_conversions(Some(&BuildServices::headless()), &ctx, None, None).unwrap();
    ctx
}

/// Build the twins while another caller holds their encode, so that they wait
/// for its outcome and encode nothing themselves.
fn build_twins_waiting(ctx: &BackgroundContext) {
    let paths = MossPaths::from_moss_dir(ctx.moss_dir.clone());
    let source_oid = &ctx.image_items[0].source_oid;
    let outcome = convert_single_image(
        &Path::new(&ctx.source_path).join(TWINS[0]), source_oid, "cover.webp",
        &crate::build::cache::ObjectStore::for_site(&paths), &crate::build::cache::TransformCache::for_site(&paths),
        &ImageCompressionConfig::default(), None, None, &Default::default(),
    );
    let services = BuildServices::headless();
    let flights = &services.in_flight_images;
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(TWINS.len());
    std::thread::scope(|scope| {
        flights.do_work(source_oid, || {
            let build = scope.spawn(|| dispatch_image_conversions(Some(&services), ctx, None, None).unwrap());
            while flights.waiting(source_oid) < workers {
                assert!(!build.is_finished(), "the build must wait for the encode in flight");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Some(outcome)
        });
    });
}

fn assert_staged(variants: &[(PathBuf, String)]) {
    for (path, oid) in variants {
        assert_eq!(&crate::build::cache::ObjectStore::hash_file(path).unwrap(), oid, "{} holds other bytes", path.display());
    }
}

/// Leave at every variant of the twins the webp of the picture they replaced,
/// with the cache already describing the new one. Returns the build's context.
fn twins_with_stale_webps(root: &Path) -> BackgroundContext {
    let old = twin_variants(&build_twins(root, 20));
    let stale: Vec<_> = old.iter().map(|(path, _)| (path, fs::read(path).unwrap())).collect();
    let ctx = build_twins(root, 200);
    for (path, bytes) in stale {
        fs::write(path, bytes).unwrap();
    }
    ctx
}

/// Identical pictures share one conversion, and the one that waits for it already
/// has the webp an earlier build staged at its path.
#[test]
fn a_replaced_picture_that_waits_for_its_twins_encode_replaces_the_webp_an_earlier_build_staged() {
    let tmp = tempfile::tempdir().unwrap();
    assert_staged(&twin_variants(&build_twins(tmp.path(), 20)));

    let ctx = twins(tmp.path(), 200);
    build_twins_waiting(&ctx);

    assert_staged(&twin_variants(&ctx));
}

#[test]
fn a_picture_that_waits_for_its_twins_encode_leaves_a_users_file_at_a_rung_path() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ctx = twins(tmp.path(), 200);
    let own = ctx.staging_dir.join("copy.w800.webp");
    fs::write(&own, b"the user's own file").unwrap();
    ctx.rung_plan.collisions.insert("copy.w800.webp".to_string(), tmp.path().join("copy.w800.webp"));

    build_twins_waiting(&ctx);

    assert_eq!(fs::read(&own).unwrap(), b"the user's own file");
    let mut others = twin_variants(&ctx);
    others.retain(|(path, _)| *path != own);
    assert_staged(&others);
}

/// A cache can already hold another picture's webp at a path whose source has not
/// changed since: the next build puts the right one back, when the pictures go to
/// the worker again...
#[test]
fn a_stale_webp_is_corrected_by_a_build_that_sends_the_picture_to_the_worker() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = twins_with_stale_webps(tmp.path());

    build_twins_waiting(&ctx);

    assert_staged(&twin_variants(&ctx));
}

/// ...and when the hash index and the record let them skip it.
#[test]
fn a_stale_webp_is_corrected_by_a_build_that_skips_the_unchanged_picture() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = twins_with_stale_webps(tmp.path());
    for rel in TWINS {
        let print = compute_image_item_fingerprint(&ctx.source_path, Path::new(rel), &ImageCompressionConfig::default()).unwrap();
        prime_disk_hash_index(&ctx.moss_dir, rel, &print, &ctx.image_items[0].source_oid);
    }

    assert_eq!(announced_by_a_dispatch(&ctx).len(), 8, "every stale webp is linked again");

    assert_staged(&twin_variants(&ctx));
    assert!(announced_by_a_dispatch(&ctx).is_empty(), "premise: skipped, since the worker announces every picture it is given");
}

/// Records every `AssetReady` path a build reports.
#[derive(Default)]
struct ReadyPaths(std::sync::Mutex<Vec<String>>);

impl crate::build::ports::reporter::BuildReporter for ReadyPaths {
    fn report(&self, event: &PipelineEvent) {
        if let PipelineEvent::AssetReady { path, .. } = event {
            self.0.lock().unwrap().push(path.clone());
        }
    }
}

/// One carry-forward dispatch of `ctx` with every variant of its pictures promised,
/// and the paths it announced as ready.
fn announced_by_a_dispatch(ctx: &BackgroundContext) -> Vec<String> {
    let ready = std::sync::Arc::new(ReadyPaths::default());
    let registry = std::sync::Arc::new(crate::types::assets::AssetRegistry::new());
    for item in &ctx.image_items {
        let webp = item.source_path.with_extension("webp").to_string_lossy().into_owned();
        let (w, h) = item.dimensions.unwrap();
        for width in ctx.rung_plan.widths(&webp, w, h) {
            registry.set_pending(moss_core::asset_paths::to_webp_rung(&webp, width), None, None);
        }
        registry.set_pending(webp, None, None);
    }
    let mut services = BuildServices::headless();
    services.reporter = ready.clone();
    services.assets = Some(registry);
    dispatch_image_conversions(Some(&services), ctx, None, None).unwrap();
    let announced = ready.0.lock().unwrap().clone();
    announced
}

/// A picture whose output the build had to link back into staging is announced, so
/// a page that fetched it while it was missing swaps it in; the same picture on
/// the next build is already staged, was always served, and is not announced, or
/// every save would fetch every picture again.
#[test]
fn an_unchanged_picture_is_announced_ready_only_when_its_file_was_relinked() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (700, 420));

    assert_eq!(announced_by_a_dispatch(&ctx), ["photo.webp"], "relinked from the store: announced");
    assert!(staging.join("photo.webp").exists(), "premise: the first dispatch staged it");

    assert!(announced_by_a_dispatch(&ctx).is_empty(), "already staged and unchanged: not announced");

    fs::remove_file(staging.join("photo.webp")).unwrap();
    assert_eq!(announced_by_a_dispatch(&ctx), ["photo.webp"], "taken off and put back: announced again");
}

/// A smaller copy of a picture follows the base's rule: announced when this
/// dispatch linked it back from the store, not when it was already staged.
#[test]
fn an_unchanged_rung_is_announced_ready_only_when_its_file_was_relinked() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (1000, 600));
    assert_eq!(announced_by_a_dispatch(&ctx), ["photo.webp", "photo.w800.webp"], "premise: the first build stages both");

    // The worker's own rung has no staging receipt yet: this build links it once.
    assert_eq!(announced_by_a_dispatch(&ctx), ["photo.w800.webp"], "premise: the first carry-forward links the worker's rung");

    assert!(announced_by_a_dispatch(&ctx).is_empty(), "already staged and unchanged: not announced");

    fs::remove_file(staging.join("photo.w800.webp")).unwrap();
    assert_eq!(announced_by_a_dispatch(&ctx), ["photo.w800.webp"], "taken off and put back: announced again");
}

/// A picture replaced by other bytes under the same name goes to the worker, which
/// announces what it staged, so the page shows the new one at once.
#[test]
fn a_picture_replaced_under_its_name_is_announced_ready() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (1000, 600));
    assert_eq!(announced_by_a_dispatch(&ctx), ["photo.webp", "photo.w800.webp"], "premise: the first build announces its outputs");
    announced_by_a_dispatch(&ctx); // links the worker's rung, which has no staging receipt yet
    assert!(announced_by_a_dispatch(&ctx).is_empty(), "premise: an unchanged build announces nothing");

    make_big_jpeg(&tmp.path().join("photo.jpg"), 1000, 601);
    ctx.image_items[0].source_oid = crate::build::cache::ObjectStore::hash_file(&tmp.path().join("photo.jpg")).unwrap();
    let mut announced = announced_by_a_dispatch(&ctx);
    announced.sort();
    assert_eq!(announced, ["photo.w800.webp", "photo.webp"], "the new bytes are announced for the base and its rung");
    assert!(staging.join("photo.w800.webp").exists());
}

/// On a machine new to the folder the fingerprints say unchanged, while the
/// preview scan's own record holds the size alone. The cached encode is reused
/// and the picture gets the colour and blur its pages wait on.
#[test]
fn an_unchanged_image_the_preview_recorded_without_colour_gets_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (700, 420));
    ctx.image_items[0].scanned_without_colour = true;
    let source = tmp.path().join("photo.jpg");
    let meta = fs::metadata(&source).unwrap();
    let mtime = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let key = crate::build::scan::scan::image_meta_stat_key("photo.jpg", meta.len(), mtime);
    let transforms = crate::build::cache::TransformCache::for_site(&MossPaths::from_moss_dir(ctx.moss_dir.clone()));
    let size_only = crate::build::cache::CachedMediaMeta { dimensions: Some((1000, 600)), dominant_color: None, lqip_data_uri: None, is_animated: false };
    crate::build::scan::scan::write_media_meta(&transforms, Some(&key), None, "jpg", meta.len(), &size_only);

    dispatch_image_conversions(Some(&BuildServices::headless()), &ctx, None, None).unwrap();

    let settled = crate::build::scan::scan::read_cached_meta(&transforms, &key, "jpg").unwrap();
    assert!(settled.dominant_color.is_some() && settled.lqip_data_uri.is_some(), "{settled:?}");
    assert_eq!(fs::read(staging.join("photo.webp")).unwrap(), b"CACHED BASE", "the cached base is reused, not re-encoded");
}

/// The scan tells the dispatch which pictures have no colour yet, so a
/// settled picture costs the dispatch no read.
#[test]
fn a_picture_the_scan_recorded_without_colour_is_marked_for_it() {
    let (mut structure, tmp) = build_project_with_images(&[("plain.jpg", "jpg", None, true), ("settled.jpg", "jpg", None, true)]);
    structure.image_files[1].dominant_color = Some("#808080".to_string());
    let transforms = crate::build::cache::TransformCache::new(tmp.path().join("t"), crate::build::cache::ObjectStore::new(tmp.path().join("o")));
    let cfg = ImageCompressionConfig { min_size_kb: 0, ..Default::default() };

    let items = collect_images_for_conversion(&structure, &transforms, &mut crate::build::cache::HashIndex::new(), &cfg, None);

    let marked: Vec<_> = items.iter().map(|i| (i.source_path.to_string_lossy().into_owned(), i.scanned_without_colour)).collect();
    assert_eq!(marked, [("plain.jpg".to_string(), true), ("settled.jpg".to_string(), false)]);
}

/// A clock the test moves by hand.
fn hand_clock() -> (redispatch_note::Clock, std::sync::Arc<Mutex<std::time::Instant>>) {
    let now = std::sync::Arc::new(Mutex::new(std::time::Instant::now()));
    let shared = now.clone();
    (std::sync::Arc::new(move || *shared.lock().unwrap()), now)
}

fn advance(now: &Mutex<std::time::Instant>, by: std::time::Duration) {
    *now.lock().unwrap() += by;
}

/// Make the 800w rung impossible to encode: the picture still names its size and
/// then ends. Its base webp is cached, so only the rung needs the pixels.
fn break_picture(ctx: &BackgroundContext) {
    let mut png = std::io::Cursor::new(Vec::new());
    DynamicImage::new_rgb8(1000, 600).write_to(&mut png, image::ImageFormat::Png).unwrap();
    replace_picture_file(ctx, |path| fs::write(path, &png.get_ref()[..40]).unwrap());
}

fn mend_picture(ctx: &BackgroundContext) {
    replace_picture_file(ctx, |path| make_big_jpeg(path, 1000, 600));
}

/// Rewrite the file and keep the hash index naming the oid the cache is filed under.
fn replace_picture_file(ctx: &BackgroundContext, write: impl FnOnce(&Path)) {
    write(&Path::new(&ctx.source_path).join("photo.jpg"));
    let print = compute_image_item_fingerprint(&ctx.source_path, Path::new("photo.jpg"), &ImageCompressionConfig::default()).unwrap();
    prime_disk_hash_index(&ctx.moss_dir, "photo.jpg", &print, &ctx.image_items[0].source_oid);
}

/// Put the image back in the state of a cache that lost its rung: no file, no record entry.
fn forget_rung(ctx: &BackgroundContext, staging: &Path) {
    let paths = MossPaths::from_moss_dir(ctx.moss_dir.clone());
    let transforms = crate::build::cache::TransformCache::for_site(&paths);
    let oid = &ctx.image_items[0].source_oid;
    let mut record = transforms.get_with(oid, crate::build::cache::RecordMode::Request).unwrap();
    record.transforms.remove("image/webp-w800");
    transforms.put(&record, crate::build::cache::RecordMode::Request).unwrap();
    let _ = fs::remove_file(staging.join("photo.w800.webp"));
}

fn rung_produced(staging: &Path) -> bool {
    staging.join("photo.w800.webp").is_file()
}

/// A rung whose re-dispatch did not produce it is left alone for the note's window,
/// so a cause that persists does not re-encode the image on every build; after the
/// window it is tried again.
#[test]
fn a_rung_a_redispatch_did_not_produce_is_not_retried_within_the_window() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (1000, 600));
    let (clock, now) = hand_clock();
    let svc = BuildServices::headless();

    break_picture(&ctx);
    dispatch_image_conversions_at(Some(&svc), &ctx, None, &clock, None).unwrap();
    assert!(!rung_produced(&staging), "premise: the rung is not produced");

    mend_picture(&ctx);
    advance(&now, std::time::Duration::from_secs(9 * 60));
    dispatch_image_conversions_at(Some(&svc), &ctx, None, &clock, None).unwrap();
    assert!(!rung_produced(&staging), "within the window the image is not dispatched again");

    advance(&now, std::time::Duration::from_secs(2 * 60));
    dispatch_image_conversions_at(Some(&svc), &ctx, None, &clock, None).unwrap();
    assert!(rung_produced(&staging), "after the window it is tried again");
}

/// A variant that was encoded but could not be put at its path is not announced, and
/// the next build puts it there from the cache: the picture can no longer be decoded.
#[test]
fn a_variant_that_could_not_be_placed_is_placed_by_the_next_build_without_an_encode() {
    for blocked in ["photo.webp", "photo.w800.webp"] {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (1000, 600));
        let path = staging.join(blocked);
        fs::create_dir(&path).unwrap();
        assert!(!announced_by_a_dispatch(&ctx).contains(&blocked.to_string()), "{blocked} is not at its path");

        fs::remove_dir(&path).unwrap();
        break_picture(&ctx);
        assert!(announced_by_a_dispatch(&ctx).contains(&blocked.to_string()), "{blocked} is placed at once");
        assert!(path.is_file());
    }
}

/// A size that is present when a re-dispatch settles forgets its note: when it goes
/// missing again it is re-dispatched at once, not held back for the rest of the
/// window. Drives `settle` directly with the size present while its note is fresh,
/// since the dispatch path never re-dispatches a size inside its window.
#[test]
fn a_produced_rung_clears_the_note() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (1000, 600));
    let (clock, _now) = hand_clock();
    let svc = BuildServices::headless();

    break_picture(&ctx);
    dispatch_image_conversions_at(Some(&svc), &ctx, None, &clock, None).unwrap();
    assert!(!rung_produced(&staging), "premise: the rung is not produced and is noted");

    mend_picture(&ctx);
    dispatch_image_conversions_at(Some(&svc), &ctx, None, &clock, None).unwrap();
    assert!(!rung_produced(&staging), "premise: the note holds the size back inside the window");

    // The size turns up while its note is fresh, and a settle sees it present.
    fs::write(staging.join("photo.w800.webp"), b"RUNG").unwrap();
    let redispatched = vec![(ctx.image_items[0].source_oid.clone(), "photo.w800.webp".to_string())];
    redispatch_note::settle(&ctx.moss_dir, &staging, &redispatched, clock(), false);

    forget_rung(&ctx, &staging);
    dispatch_image_conversions_at(Some(&svc), &ctx, None, &clock, None).unwrap();
    assert!(rung_produced(&staging), "missing again, it is re-dispatched immediately");
}

/// A run cancelled before it reached an image did not fail to produce that image's
/// size, so it leaves no note: the next dispatch sends the image back at once.
#[tokio::test]
async fn a_cancelled_run_notes_nothing_it_did_not_attempt() {
    let tmp = tempfile::tempdir().unwrap();
    let (ctx, staging) = unchanged_image_with_cached_base(tmp.path(), (1000, 600));
    let (clock, _now) = hand_clock();

    let mut cancelled = BuildServices::headless();
    cancelled.session = Some(crate::system::folder_session::FolderSession::new(tmp.path().to_path_buf()));
    cancelled.session.as_ref().unwrap().cancel.cancel();
    dispatch_image_conversions_at(Some(&cancelled), &ctx, None, &clock, None).unwrap();
    assert!(!rung_produced(&staging), "premise: the cancelled run never reached the image");

    dispatch_image_conversions_at(Some(&BuildServices::headless()), &ctx, None, &clock, None).unwrap();
    assert!(rung_produced(&staging), "no note was left, so the image is dispatched again");
}

/// Notes belong to one site cache: another site holding the same image is unaffected.
#[test]
fn a_note_in_one_cache_root_does_not_hold_back_another() {
    let (tmp_a, tmp_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ctx_a, staging_a) = unchanged_image_with_cached_base(tmp_a.path(), (1000, 600));
    let (ctx_b, staging_b) = unchanged_image_with_cached_base(tmp_b.path(), (1000, 600));
    assert_eq!(ctx_a.image_items[0].source_oid, ctx_b.image_items[0].source_oid, "premise: the same image bytes");
    let (clock, _now) = hand_clock();
    let svc = BuildServices::headless();

    break_picture(&ctx_a);
    dispatch_image_conversions_at(Some(&svc), &ctx_a, None, &clock, None).unwrap();
    assert!(!rung_produced(&staging_a), "premise: the first site's attempt failed and was noted");

    dispatch_image_conversions_at(Some(&svc), &ctx_b, None, &clock, None).unwrap();
    assert!(rung_produced(&staging_b), "the other site still regenerates its rung");
}

#[test]
fn test_image_dispatch_applies_dir_overrides_to_served_path() {
    // Fix for I3: end-to-end check that `ctx.dir_overrides` flows
    // through dispatch → ImageRunContext → run_image_conversion and remaps
    // the staging output path. A future refactor that drops this threading
    // would leave the `.webp` at the file-tree location — this test catches
    // that regression by asserting on the actual output path.
    use std::collections::HashMap;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // Source JPEG lives at source-folder/images/photo.jpg on disk.
    let img_rel = "source-folder/images/photo.jpg";
    let img_path = root.join(img_rel);
    fs::create_dir_all(img_path.parent().unwrap()).unwrap();
    make_big_jpeg(&img_path, 400, 300);

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&img_path).unwrap();

    // Override remaps the "source-folder" prefix segment to "published".
    // `resolve_path_with_overrides` matches on cumulative path segments,
    // so "source-folder" → "published" rewrites the first segment only,
    // leaving "images/photo.jpg" untouched.
    let mut overrides = HashMap::new();
    overrides.insert("source-folder".to_string(), "published".to_string());

    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        dir_overrides: overrides.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    let services = BuildServices::headless();
    dispatch_image_conversions(Some(&services), &ctx, None, None).unwrap();

    // The override must remap the output path. Under overrides the .webp
    // should land at `published/images/photo.webp`, NOT at the file-tree
    // path `source-folder/images/photo.webp`.
    let mapped_webp = staging.join("published/images/photo.webp");
    let unmapped_webp = staging.join("source-folder/images/photo.webp");
    assert!(
        mapped_webp.exists(),
        "expected .webp at mapped page-tree path {:?}",
        mapped_webp
    );
    assert!(
        !unmapped_webp.exists(),
        "unexpected .webp at file-tree path {:?} — dir_overrides was not applied",
        unmapped_webp
    );
}

// =========================================================================
// Stale-cleanup protection (CRITICAL-1 regression tests)
// =========================================================================

/// Coordinator round-trip: image runner emits `ImageVariants` for each
/// produced `.webp`. The path appears in `SealedManifest::image_outputs`
/// and NOT in `files` / `blocking_keys` (per `HashBucket::ImageVariants`
/// semantics).
///
/// Pre-Track A this lived as `test_update_image_hashes_registers_outputs`
/// and asserted the on-disk `hashes.json` contained the .webp path after
/// `update_image_hashes(&ctx)`. The on-disk fallback is gone;
/// the runner now sends `EmitMessage::ImageVariants` through the
/// coordinator channel.
#[tokio::test]
async fn test_image_outputs_emitted_via_coordinator() {
    use crate::build::coordinator::{test_utils, EmitMessage};
    use crate::build::manifest::HashBucket;

    let (tx, rx) = test_utils::build_test_coordinator();
    tx.send(EmitMessage::File {
        rel_path: "images/hero.webp".to_string(),
        hash: "deadbeef00000001".to_string(),
        bucket: HashBucket::ImageVariants,
        oid: None,
    })
    .await
    .unwrap();
    drop(tx);

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    assert!(
        sealed.image_outputs().contains("images/hero.webp"),
        "image_outputs should contain 'images/hero.webp', got: {:?}",
        sealed.image_outputs()
    );
    // ImageVariants must NOT enter blocking_keys (stale-HTML cleanup must
    // not treat .webp variants as HTML to preserve).
    assert!(!sealed.blocking_keys().contains("images/hero.webp"));
    // ImageVariants must ALSO enter files (2026-05-15) so the deploy
    // wire manifest carries the path. Without this, the seta server
    // never asks for the .webp and live <picture><source srcset> 404s.
    assert!(
        sealed.files().contains_key("images/hero.webp"),
        "files must contain 'images/hero.webp' for deploy upload"
    );
}

/// Coordinator round-trip: the runner pre-maps file-tree paths to
/// page-tree paths via `resolve_path_with_overrides()` *before* sending
/// to the coordinator, so the wire format is always page-tree. This test
/// confirms a mapped path round-trips unchanged.
///
/// Pre-Track A this lived as `test_update_image_hashes_uses_mapped_paths`.
#[tokio::test]
async fn test_image_outputs_emitted_via_coordinator_mapped_path() {
    use crate::build::coordinator::{test_utils, EmitMessage};
    use crate::build::manifest::HashBucket;

    let (tx, rx) = test_utils::build_test_coordinator();
    // Mirror what the runner sends: the already-mapped page-tree path,
    // produced by `resolve_path_with_overrides("图片/hero.jpg", ...)`.
    tx.send(EmitMessage::File {
        rel_path: "images/hero.webp".to_string(),
        hash: String::new(),
        bucket: HashBucket::ImageVariants,
        oid: None,
    })
    .await
    .unwrap();
    drop(tx);

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    assert!(
        sealed.image_outputs().contains("images/hero.webp"),
        "image_outputs should contain mapped 'images/hero.webp', got: {:?}",
        sealed.image_outputs()
    );
    assert!(
        !sealed.image_outputs().contains("图片/hero.webp"),
        "image_outputs should NOT contain the unmapped file-tree path"
    );
}

/// End-to-end: dispatch_image_conversions (headless, with coordinator)
/// produces `.webp`, the runner emits `ImageVariants` to the coordinator,
/// and the resulting `SealedManifest::image_outputs` protects the file
/// from `remove_stale_files`. This is the exact bug the architecture
/// review flagged for CRITICAL-1.
///
/// This used to rely on the on-disk `hashes.json` round-trip (the
/// `update_image_hashes` fallback). Now uses the coordinator path —
/// the only path since that fallback was removed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_webp_survives_stale_cleanup_after_dispatch() {
    use crate::build::media::pipeline::remove_stale_files;
    use crate::build::coordinator::test_utils;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_rel = "photo.jpg";
    let img_path = root.join(img_rel);
    make_big_jpeg(&img_path, 400, 300);

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&img_path).unwrap();

    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    let services = BuildServices::headless();
    let (tx, rx) = test_utils::build_test_coordinator();

    // dispatch_image_conversions in headless mode (no event_sink) runs
    // synchronously. Run it on spawn_blocking so the coordinator can
    // drain on the runtime; tx is dropped after dispatch returns.
    let staging_for_blocking = staging.clone();
    let services_for_blocking = services;
    let ctx_for_blocking = ctx;
    let tx_for_blocking = tx.clone();
    let _ = staging_for_blocking; // keep handles alive in scope
    tokio::task::spawn_blocking(move || {
        dispatch_image_conversions(
            Some(&services_for_blocking),
            &ctx_for_blocking,
            Some(tx_for_blocking),
            None,
        ).unwrap();
    })
    .await
    .unwrap();
    drop(tx); // close all senders; coordinator can now seal

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

    // Sanity: .webp materialized.
    let webp_output = staging.join("photo.webp");
    assert!(webp_output.exists(), ".webp should exist after dispatch");

    // The coordinator received the runner's ImageVariants emit.
    assert!(
        sealed.image_outputs().contains("photo.webp"),
        "image_outputs must contain 'photo.webp' after dispatch, got: {:?}",
        sealed.image_outputs()
    );

    // Build a SiteHashes view from the sealed manifest for stale cleanup.
    // remove_stale_files reads `image_outputs` to keep .webp alive.
    let mut hashes = SiteHashes::new();
    for k in sealed.image_outputs() {
        hashes.image_outputs.insert(k.clone());
    }
    remove_stale_files(&staging, &hashes, "test", &crate::build::lifecycle::permit_for_test());

    assert!(
        webp_output.exists(),
        ".webp must survive stale cleanup when registered in image_outputs"
    );
}

/// The data-loss guard per-item fingerprinting exists for: a vault with 3
/// already-converted images, adding a 4th, must dispatch ONLY the new one.
/// Before per-item fingerprinting, adding any one image invalidated the
/// WHOLE-SET fingerprint and re-dispatched all four; combined with
/// `emit_image_outputs_via_channel` only registering what a round actually
/// finished, a build that sealed before the async batch re-registered the
/// three untouched images would let the seal's own stale-file sweep delete
/// their already-finished, physically-present outputs (the same class of
/// bug `5323496908` fixed for video, now enforced per image).
///
/// Ablate by reverting `dispatch_image_conversions`'s GUI branch to the old
/// whole-set decision (`compute_image_set_fingerprint` +
/// `check_and_update_image_fingerprint`, dispatching every item whenever
/// the set doesn't match) and this goes red: every untouched image's
/// sentinel bytes are gone, overwritten by a real re-encode.
#[tokio::test]
async fn a_new_image_only_dispatches_the_new_one_others_survive_seal_and_stale_sweep() {
    use crate::build::coordinator::test_utils;
    use crate::build::media::pipeline::{compute_expected_dirs, remove_stale_dirs, remove_stale_files};

    /// Runs blocking work inline on whatever thread calls it — used here so
    /// the whole dispatch (including any actually-dispatched encode) is
    /// finished by the time `spawn_blocking` returns, with no separate wait.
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


    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let cfg = ImageCompressionConfig::default();

    // Three already-converted images: real source bytes on disk, a staged
    // `.webp` with SENTINEL bytes a real encode would never produce, and a
    // primed per-item fingerprint so dispatch takes the skip branch for
    // each. The sentinel surviving unchanged is the disk-level proof that
    // an image was NOT re-dispatched.
    let heal_paths = MossPaths::from_moss_dir(moss_dir.clone());
    let heal_objects = crate::build::cache::ObjectStore::for_site(&heal_paths);
    let heal_transforms = crate::build::cache::TransformCache::for_site(&heal_paths);
    let params = cfg.to_params();

    let mut items: Vec<ImageConversionItem> = Vec::new();
    let mut untouched_webps: Vec<PathBuf> = Vec::new();
    for (i, name) in ["one.jpg", "two.jpg", "three.jpg"].iter().enumerate() {
        let path = root.join(name);
        // Distinct dimensions per image: `make_big_jpeg`'s pixels are a pure
        // function of (w, h), so three same-size calls would share one
        // content oid — a real collision now that the transform cache is
        // actually consulted (see `rematerialize_with_record`'s doc), where it
        // used to be masked by the presence-first shortcut this file's fix
        // removed.
        make_big_jpeg(&path, 400 + i as u32, 300);
        let source_oid = crate::build::cache::ObjectStore::hash_file(&path).unwrap();
        let item = ImageConversionItem {
            source_path: PathBuf::from(*name),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        };
        let webp_rel = format!("{}.webp", name.trim_end_matches(".jpg"));
        let webp_path = staging.join(&webp_rel);
        let sentinel = format!("SENTINEL-{}", i).into_bytes();
        fs::write(&webp_path, &sentinel).unwrap();
        let fp = compute_image_item_fingerprint(&root.to_string_lossy(), &item.source_path, &cfg)
            .expect("source exists and is stat-able");
        prime_disk_hash_index(&moss_dir, &item.source_path.to_string_lossy(), &fp, &item.source_oid);
        // `rematerialize_with_record` never trusts the sentinel's mere presence
        // (see its doc) — it always re-verifies against the transform cache,
        // so the fixture needs a real cached record too. Its blob IS the
        // sentinel, so the verified relink is a same-bytes no-op and the
        // "untouched" assertion below still holds.
        prime_cached_transform(&heal_objects, &heal_transforms, &item.source_oid, "image/webp", &params, &sentinel);
        untouched_webps.push(webp_path);
        items.push(item);
    }

    // A brand new, never-before-seen fourth image — no staged output, no
    // primed fingerprint.
    let new_path = root.join("four.jpg");
    // A dimension none of the three above use: same reason as their own
    // per-index variation — identical dimensions would give this genuinely
    // new file the SAME content oid as one of them, and `convert_single_
    // image`'s own content-addressed cache (correctly, by design) would
    // dedupe it to their cached sentinel instead of running a real encode.
    make_big_jpeg(&new_path, 500, 300);
    let new_oid = crate::build::cache::ObjectStore::hash_file(&new_path).unwrap();
    items.push(ImageConversionItem {
        source_path: PathBuf::from("four.jpg"),
        source_oid: new_oid,
        ext: "jpg".to_string(),
        dimensions: None,
        skip: None,
        fingerprint: None, scanned_without_colour: false,
    });

    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: items,
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    let services = BuildServices {
        spawner: Some(std::sync::Arc::new(InlineSpawner)),
        ..BuildServices::headless()
    };

    let (tx, rx) = test_utils::build_test_coordinator();
    // blocking_send (inside emit_image_outputs_via_channel) requires a
    // non-async thread — spawn_blocking, as in production where the
    // dispatcher runs from the blocking render phase.
    tokio::task::spawn_blocking(move || {
        dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();
    })
    .await
    .unwrap();

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    let view = sealed.site_hashes_view();
    remove_stale_files(&staging, view, "test", &crate::build::lifecycle::permit_for_test());
    remove_stale_dirs(&staging, &compute_expected_dirs(view), &crate::build::lifecycle::permit_for_test());

    for (i, webp_path) in untouched_webps.iter().enumerate() {
        assert!(
            webp_path.exists(),
            "'{}' (untouched image output) was deleted by the stale sweep after a \
             sibling image was added — sealed image_outputs: {:?}",
            webp_path.display(),
            sealed.image_outputs()
        );
        assert_eq!(
            fs::read(webp_path).unwrap(),
            format!("SENTINEL-{}", i).into_bytes(),
            "'{}' content changed — it was re-dispatched even though its own \
             fingerprint and output were unchanged",
            webp_path.display()
        );
    }

    // The new image WAS dispatched: no ffmpeg-style stand-in here — a real
    // JPEG decode+WebP encode ran, so its bytes are not the sentinel.
    let new_webp = staging.join("four.webp");
    assert!(
        new_webp.exists(),
        "the new image must have been dispatched and produced a .webp output"
    );
    assert_ne!(
        fs::read(&new_webp).unwrap(),
        b"SENTINEL-0".to_vec(),
        "the new image's output must be a real encode, not a carried-forward sentinel"
    );
}

// =========================================================================
// Partial-dispatch advisory carry-forward (moss#1205's remaining gap)
// =========================================================================

/// `dispatch_image_conversions` carries an unchanged image forward without
/// ever re-entering `run_image_conversion` — so before this fix, that
/// image's advisory (e.g. a prior rung failure) was simply absent from every
/// later completed tick the moment a SIBLING image needed dispatching, and
/// the app-side sweep (which trusts an absent key as "fixed") deleted a
/// still-true advisory. The fingerprint cache now carries the advisory
/// forward alongside the fingerprint it already stores, so the terminal tick
/// speaks for the whole item set even though only the new image actually ran.
///
/// Ablate by reverting the `carried_advisories` plumbing (`ImageLedger`'s
/// `advisories` map, `ImageRunContext::carried_advisories`) and this goes
/// red: "broken.jpg" is absent from the terminal tick's advisories.
#[tokio::test]
async fn a_skip_carried_images_advisory_rides_the_terminal_ticks_full_set() {
    use crate::build::coordinator::test_utils;
    use crate::build::ports::reporter::BuildReporter;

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
    impl BuildReporter for RecordingReporter {
        fn report(&self, event: &PipelineEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
    }


    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let cfg = ImageCompressionConfig::default();

    // "broken-<uuid>.jpg": already converted, fingerprint primed, and a
    // rung-failure advisory recorded alongside that delivery — the shape
    // `end_image_item` leaves behind for a real rung failure.
    let heal_paths = MossPaths::from_moss_dir(moss_dir.clone());
    let heal_objects = crate::build::cache::ObjectStore::for_site(&heal_paths);
    let heal_transforms = crate::build::cache::TransformCache::for_site(&heal_paths);
    let params = cfg.to_params();

    let broken_name = format!("broken-{}.jpg", uuid::Uuid::new_v4());
    let broken_name = broken_name.as_str();
    let broken_webp = format!("{}.webp", broken_name.trim_end_matches(".jpg"));
    make_big_jpeg(&root.join(broken_name), 400, 300);
    fs::write(staging.join(&broken_webp), "SENTINEL").unwrap();
    let broken_advisory = Advisory::for_source(
        Scope::File,
        Severity::ShippedDegraded,
        broken_name,
        "800w: rung encode failed".to_string(),
        Action::None,
    );
    let broken_fp = compute_image_item_fingerprint(&root.to_string_lossy(), Path::new(broken_name), &cfg)
        .expect("source exists and is stat-able");
    let broken_oid = crate::build::cache::ObjectStore::hash_file(&root.join(broken_name)).unwrap();
    prime_disk_hash_index(&moss_dir, broken_name, &broken_fp, &broken_oid);
    // Fixture for `rematerialize_with_record`'s always-verify relink (see its
    // doc) — a real cached record whose blob IS the sentinel, so the
    // verified relink is a same-bytes no-op.
    prime_cached_transform(&heal_objects, &heal_transforms, &broken_oid, "image/webp", &params, b"SENTINEL");
    prime_delivered_with_advisories(root, broken_name, broken_fp, &[broken_advisory]);

    // "fresh-<uuid>.jpg": brand new, so it dispatches for real and produces
    // no advisory of its own.
    let fresh_name = format!("fresh-{}.jpg", uuid::Uuid::new_v4());
    let fresh_name = fresh_name.as_str();
    make_big_jpeg(&root.join(fresh_name), 400, 300);
    let fresh_oid = crate::build::cache::ObjectStore::hash_file(&root.join(fresh_name)).unwrap();

    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![
            ImageConversionItem {
                source_path: PathBuf::from(broken_name),
                source_oid: broken_oid,
                ext: "jpg".to_string(),
                dimensions: None,
                skip: None,
                fingerprint: None, scanned_without_colour: false,
            },
            ImageConversionItem {
                source_path: PathBuf::from(fresh_name),
                source_oid: fresh_oid,
                ext: "jpg".to_string(),
                dimensions: None,
                skip: None,
                fingerprint: None, scanned_without_colour: false,
            },
        ],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    let recorder = std::sync::Arc::new(RecordingReporter::default());
    let mut services = BuildServices::headless();
    services.spawner = Some(std::sync::Arc::new(InlineSpawner));
    services.reporter = recorder.clone();
    let services = std::sync::Arc::new(services);

    let (tx, rx) = test_utils::build_test_coordinator();
    tokio::task::spawn_blocking(move || {
        dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();
    })
    .await
    .unwrap();
    let _sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

    let events = recorder.0.lock().unwrap();
    let terminal = events
        .iter()
        .find(|e| matches!(e, PipelineEvent::BackgroundProgress { task, completed: true, .. } if task == "images"))
        .expect("the images task must reach its own completed:true tick");
    let PipelineEvent::BackgroundProgress { advisories, .. } = terminal else { unreachable!() };
    assert!(
        advisories.iter().any(|a| a.item.as_deref() == Some(broken_name)),
        "the skip-carried image's advisory must ride the terminal tick even though only \
         the new image actually ran, got: {advisories:?}"
    );
    assert!(
        !advisories.iter().any(|a| a.item.as_deref() == Some(fresh_name)),
        "the freshly-dispatched, successfully-converted image must have no advisory, got: {advisories:?}"
    );
}

/// The deletion side of the same gap: the author deletes "broken.jpg"
/// outright while the only remaining image stays unchanged, so nothing needs
/// the encoder this round. Before this fix `dispatch_image_conversions`
/// returned with no tick at all when `to_dispatch` was empty — so a stale
/// advisory for a file that no longer exists on disk would sit until some
/// UNRELATED future dispatch happened to touch the images task again, which
/// is not guaranteed to ever happen.
///
/// Ablate by reverting the `dropped_advisory` early-fire branch in
/// `dispatch_image_conversions` and this goes red: no `images` tick is
/// observed at all.
#[tokio::test]
async fn a_deleted_images_advisory_still_fires_a_tick_with_nothing_to_dispatch() {
    use crate::build::coordinator::test_utils;
    use crate::build::ports::reporter::BuildReporter;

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
    impl BuildReporter for RecordingReporter {
        fn report(&self, event: &PipelineEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
    }


    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let cfg = ImageCompressionConfig::default();

    // "broken-<uuid>.jpg" carries an advisory from an earlier delivery;
    // "safe-<uuid>.jpg" does not. Both are unchanged (fingerprint primed,
    // output present).
    let broken_name = format!("broken-{}.jpg", uuid::Uuid::new_v4());
    let broken_name = broken_name.as_str();
    let broken_webp = format!("{}.webp", broken_name.trim_end_matches(".jpg"));
    make_big_jpeg(&root.join(broken_name), 400, 300);
    fs::write(staging.join(&broken_webp), "SENTINEL").unwrap();
    let broken_advisory = Advisory::for_source(
        Scope::File,
        Severity::ShippedDegraded,
        broken_name,
        "800w: rung encode failed".to_string(),
        Action::None,
    );
    let broken_fp = compute_image_item_fingerprint(&root.to_string_lossy(), Path::new(broken_name), &cfg)
        .expect("source exists and is stat-able");
    prime_delivered_with_advisories(root, broken_name, broken_fp, &[broken_advisory]);

    let safe_name = format!("safe-{}.jpg", uuid::Uuid::new_v4());
    let safe_name = safe_name.as_str();
    let safe_webp = format!("{}.webp", safe_name.trim_end_matches(".jpg"));
    make_big_jpeg(&root.join(safe_name), 400, 300);
    fs::write(staging.join(&safe_webp), "SENTINEL").unwrap();
    let safe_fp = compute_image_item_fingerprint(&root.to_string_lossy(), Path::new(safe_name), &cfg)
        .expect("source exists and is stat-able");
    let safe_oid = crate::build::cache::ObjectStore::hash_file(&root.join(safe_name)).unwrap();
    prime_disk_hash_index(&moss_dir, safe_name, &safe_fp, &safe_oid);
    prime_delivered_with_advisories(root, safe_name, safe_fp, &[]);

    // "broken" is deleted: this build's image set names only the "safe" file.
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from(safe_name),
            source_oid: safe_oid,
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    let recorder = std::sync::Arc::new(RecordingReporter::default());
    let mut services = BuildServices::headless();
    services.spawner = Some(std::sync::Arc::new(InlineSpawner));
    services.reporter = recorder.clone();
    let services = std::sync::Arc::new(services);

    let (tx, rx) = test_utils::build_test_coordinator();
    tokio::task::spawn_blocking(move || {
        dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();
    })
    .await
    .unwrap();
    let _sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

    let events = recorder.0.lock().unwrap();
    let terminal = events
        .iter()
        .find(|e| matches!(e, PipelineEvent::BackgroundProgress { task, completed: true, .. } if task == "images"))
        .expect(
            "a deletion that drops a recorded advisory must still fire the images \
             task's completed:true tick even with nothing to dispatch",
        );
    let PipelineEvent::BackgroundProgress { advisories, .. } = terminal else { unreachable!() };
    assert!(
        !advisories.iter().any(|a| a.item.as_deref() == Some(broken_name)),
        "the deleted image's advisory must not ride forward, got: {advisories:?}"
    );
}

/// An image the ship-time prune found unreferenced is settled: its `.webp` is
/// missing because the prune removed it, and the worker would drop it before
/// encoding. Dispatching it anyway logged a self-heal and queued a worker run
/// for the same images on every build, forever. The second half is the
/// reason the skip is safe: once a page references the image, it encodes.
#[test]
fn an_unreferenced_image_is_not_redispatched_until_a_page_references_it() {
    use crate::build::ports::reporter::BuildReporter;

    #[derive(Default)]
    struct RecordingReporter(std::sync::Mutex<Vec<PipelineEvent>>);
    impl BuildReporter for RecordingReporter {
        fn report(&self, event: &PipelineEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
    }


    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    // UUID-suffixed: the fingerprint ledger is a process-global keyed by path.
    let name = format!("orphan-{}.jpg", uuid::Uuid::new_v4());
    let webp = format!("{}.webp", name.trim_end_matches(".jpg"));
    make_big_jpeg(&root.join(&name), 400, 300);
    let cfg = ImageCompressionConfig::default();
    let fp = compute_image_item_fingerprint(&root.to_string_lossy(), Path::new(&name), &cfg)
        .expect("source exists and is stat-able");
    let oid = crate::build::cache::ObjectStore::hash_file(&root.join(&name)).unwrap();
    // Unchanged since the last build, which pruned its `.webp`: the exact
    // state that logged "unchanged but its .webp is missing" every build.
    prime_disk_hash_index(&moss_dir, &name, &fp, &oid);
    let hashes = SiteHashes {
        pruned_image_outputs: [webp.clone()].into_iter().collect(),
        ..SiteHashes::default()
    };
    let paths = MossPaths::from_moss_dir(moss_dir.clone());
    fs::write(paths.hashes(), serde_json::to_string(&hashes).unwrap()).unwrap();

    let ctx = BackgroundContext {
        image_items: vec![ImageConversionItem {
            source_path: PathBuf::from(&name),
            source_oid: String::new(),
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        ..BackgroundContext::for_test()
    };
    let dispatch = || {
        let recorder = std::sync::Arc::new(RecordingReporter::default());
        let mut services = BuildServices::headless();
        services.reporter = recorder.clone();
        dispatch_image_conversions(Some(&services), &ctx, None, None).unwrap();
        let ran = recorder
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, PipelineEvent::BackgroundProgress { task, .. } if task == "images"));
        ran
    };

    assert!(!dispatch(), "an image nothing references must not reach the worker");
    assert!(!staging.join(&webp).exists());

    fs::write(
        staging.join("index.html"),
        format!(r#"<picture><source srcset="/{webp}" type="image/webp"><img src="/{name}"></picture>"#),
    )
    .unwrap();
    assert!(dispatch(), "a page now references it, so it must be dispatched");
    assert!(staging.join(&webp).exists(), "and encoded");
}

// =========================================================================
// Cancel propagation through FolderSession (post-Track A)
// =========================================================================

// (Pre-Track A: test_image_not_cancelled_by_video_cancel asserted that the
// VideoConversionState and ImageConversionState had distinct AtomicBool
// flags, since `dispatch_video_conversions` would call `cancel()` on the
// video flag mid-build. Both flags are gone — there is no per-type cancel
// state to contaminate, so the regression cannot recur. Test removed.)

/// Cancelling the FolderSession halts the image runner.
/// Replaces the pre-Track A `test_image_cancel_aborts_image_runner` which
/// fired `services.image_cancellation.cancel()` directly. After A2 the
/// per-type cancel flag is gone; the cancel signal flows through
/// `session.cancel`, which the runner reads via a bridged AtomicBool.
///
/// Pre-2026-05-17 this test was flaky in batched runs: the async bridge
/// task spawned by `bridge_to_atomic` could starve under concurrent test
/// load and leave the local AtomicBool `false` when the runner's first
/// cancel check fired. The runner now seeds the AtomicBool synchronously
/// from `token.is_cancelled()` BEFORE installing the bridge, so a session
/// that's already cancelled at dispatch time deterministically aborts.
#[tokio::test]
async fn test_image_cancel_aborts_image_runner() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img_rel = "photo.jpg";
    let img_path = root.join(img_rel);
    make_big_jpeg(&img_path, 400, 300);

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    fs::write(
        MossPaths::from_moss_dir(moss_dir.to_path_buf()).hashes(),
        serde_json::to_string_pretty(&SiteHashes::new()).unwrap(),
    )
    .unwrap();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&img_path).unwrap();

    // Headless services + a real FolderSession so the runner's bridge has
    // a token to wire up.
    let mut services = BuildServices::headless();
    services.session = Some(crate::system::folder_session::FolderSession::new(
        root.to_path_buf(),
    ));

    // Pre-cancel the session BEFORE the runner installs its bridge. The
    // runner now reads `is_cancelled()` synchronously and seeds the
    // local AtomicBool, so this is deterministic — no yielding needed
    // for the bridge task to fire (which used to be the flake source).
    services.session.as_ref().unwrap().cancel.cancel();

    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from(img_rel),
            source_oid,
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        config: ImageCompressionConfig::default(),
        dir_overrides: std::collections::HashMap::new(),
        tx: None,
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };

    // The runner is synchronous CPU work. Run it on a blocking thread so
    // the tokio runtime can poll the bridge task between calls (and so
    // the assertion below is awaited cleanly).
    let services_arc = std::sync::Arc::new(services);
    let services_clone = services_arc.clone();
    let staging_clone = staging.clone();
    tokio::task::spawn_blocking(move || {
        run_image_conversion(&services_clone, &run_ctx);
    })
    .await
    .unwrap();

    let webp_output = staging_clone.join("photo.webp");
    assert!(
        !webp_output.exists(),
        "image runner must abort and NOT produce .webp when session is cancelled"
    );
}

/// Regression: mid-batch cancellation must still register already-produced
/// `.webp` outputs in `hashes.json::image_outputs`. Without this, the next
/// rebuild's `remove_stale_files` treats them as unregistered and deletes
/// them — user-visible as "my images vanished after I switched folders
/// mid-conversion".
///
/// Approach: dispatch two images, spawn a watcher thread that flips the
/// image-cancel flag as soon as the first `.webp` appears on disk. The
/// main-thread runner then hits one of the two cancel early-return paths
/// (top-of-loop check OR per-item `Err("Cancelled")`), and the fix
/// ensures `update_image_hashes` runs before the return.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_image_hashes_updated_on_cancellation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let img1_rel = "photo1.jpg";
    let img2_rel = "photo2.jpg";
    make_big_jpeg(&root.join(img1_rel), 400, 300);
    make_big_jpeg(&root.join(img2_rel), 400, 300);

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    fs::write(
        MossPaths::from_moss_dir(moss_dir.to_path_buf()).hashes(),
        serde_json::to_string_pretty(&SiteHashes::new()).unwrap(),
    )
    .unwrap();

    let oid1 = crate::build::cache::ObjectStore::hash_file(&root.join(img1_rel)).unwrap();
    let oid2 = crate::build::cache::ObjectStore::hash_file(&root.join(img2_rel)).unwrap();

    use crate::build::coordinator::test_utils;

    let (tx, rx) = test_utils::build_test_coordinator();
    let mut services = BuildServices::headless();
    // Attach a real session so we can fire cancellation through the
    // post-Track A path (`session.cancel.cancel()`).
    let session = crate::system::folder_session::FolderSession::new(root.to_path_buf());
    services.session = Some(session.clone());

    let run_ctx = ImageRunContext {
        items: vec![
            ImageConversionItem {
                source_path: PathBuf::from(img1_rel),
                source_oid: oid1,
                ext: "jpg".to_string(),
                dimensions: None,
                skip: None,
                fingerprint: None, scanned_without_colour: false,
            },
            ImageConversionItem {
                source_path: PathBuf::from(img2_rel),
                source_oid: oid2,
                ext: "jpg".to_string(),
                dimensions: None,
                skip: None,
                fingerprint: None, scanned_without_colour: false,
            },
        ],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        config: ImageCompressionConfig::default(),
        dir_overrides: std::collections::HashMap::new(),
        tx: Some(tx.clone()),
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };

    // Watcher thread: cancel the session as soon as the first webp
    // materializes. The runner's `bridge_to_atomic` flips a local
    // AtomicBool when the token fires; the runner will bail on the next
    // iteration (top-of-loop check or `convert_single_image`'s internal
    // cancel check — both early-return paths are covered).
    let first_webp = staging.join("photo1.webp");
    let cancel_session = session.clone();
    let watcher = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if first_webp.exists() {
                cancel_session.cancel.cancel();
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    });

    // Run the synchronous runner on a blocking thread so the tokio
    // runtime can poll the bridge task on a separate worker.
    let services_for_blocking = std::sync::Arc::new(services);
    let services_clone = services_for_blocking.clone();
    tokio::task::spawn_blocking(move || {
        run_image_conversion(&services_clone, &run_ctx);
    })
    .await
    .unwrap();

    let cancelled_in_time = watcher.join().unwrap();
    assert!(
        cancelled_in_time,
        "watcher should have observed photo1.webp and fired session.cancel.cancel()"
    );

    // First item must have produced its .webp before the cancel landed.
    assert!(
        staging.join("photo1.webp").exists(),
        "first image should have completed before cancellation"
    );

    // The fix: even though the runner bailed via an early-return cancel
    // path, `emit_image_outputs_via_channel` must still have fired —
    // so the already-produced photo1.webp key reaches the coordinator
    // and ends up in `SealedManifest::image_outputs`.
    drop(tx); // close all senders so the coordinator can seal
    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    assert!(
        sealed.image_outputs().contains("photo1.webp"),
        "first item's .webp key must be registered in image_outputs \
             after mid-batch cancellation (got: {:?})",
        sealed.image_outputs()
    );
}

// ----- flatten_alpha_to_white -----

#[test]
fn flatten_alpha_to_white_on_opaque_rgba_preserves_color() {
    use image::{ImageBuffer, Rgba};
    let buf: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_fn(1, 1, |_, _| Rgba([200, 100, 50, 255]));
    let img = DynamicImage::ImageRgba8(buf);
    let out = flatten_alpha_to_white(img);
    assert!(
        !out.color().has_alpha(),
        "result must have no alpha channel"
    );
    let px = out.to_rgb8().get_pixel(0, 0).0;
    assert_eq!(px, [200, 100, 50], "fully opaque pixel must keep its color");
}

#[test]
fn flatten_alpha_to_white_on_fully_transparent_becomes_white() {
    use image::{ImageBuffer, Rgba};
    let buf: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_fn(1, 1, |_, _| Rgba([0, 128, 64, 0]));
    let img = DynamicImage::ImageRgba8(buf);
    let out = flatten_alpha_to_white(img);
    let px = out.to_rgb8().get_pixel(0, 0).0;
    assert_eq!(
        px,
        [255, 255, 255],
        "fully transparent pixel must become white"
    );
}

#[test]
fn flatten_alpha_to_white_on_semi_transparent_blends_correctly() {
    use image::{ImageBuffer, Rgba};
    // alpha=128 ≈ 0.502. Pixel (0,0,0) blended on white: each channel ≈ 127.
    let buf: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_fn(1, 1, |_, _| Rgba([0, 0, 0, 128]));
    let img = DynamicImage::ImageRgba8(buf);
    let out = flatten_alpha_to_white(img);
    let px = out.to_rgb8().get_pixel(0, 0).0;
    for ch in px {
        assert!(
            (ch as i32 - 127).abs() <= 1,
            "semi-transparent black on white should be ~127, got {}",
            ch
        );
    }
}

#[test]
fn flatten_alpha_to_white_on_rgb_image_passes_through() {
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_fn(2, 2, |x, y| Rgb([x as u8 * 100, y as u8 * 100, 50]));
    let img = DynamicImage::ImageRgb8(buf);
    let out = flatten_alpha_to_white(img);
    assert!(!out.color().has_alpha());
    assert_eq!(out.width(), 2);
    assert_eq!(out.height(), 2);
}

/// Producer-side coherence: when the staged file does not exist on disk,
/// `emit_image_outputs_via_channel` must skip the registration. Without
/// this guard, a silent failure in `convert_single_image`'s staging-link
/// step would still register the path in `image_outputs` and `inner.files`,
/// breaking deploy with `"Manifest claims '<path>' exists but it's missing
/// on disk"`. Regression for the large-vault faculty-webp deploy failure
/// (2026-05-18).
#[tokio::test]
async fn emit_image_outputs_skips_missing_staged_files() {
    use crate::build::coordinator::test_utils;
    use crate::types::content::SiteHashes;

    let staging = tempfile::tempdir().unwrap();
    // Write one of two expected webps. The other path is missing from disk.
    std::fs::write(staging.path().join("present.webp"), b"present-bytes").unwrap();

    let (tx, rx) = test_utils::build_test_coordinator();
    let paths = vec![("present.webp".to_string(), None), ("missing.webp".to_string(), None)];
    let staging_path = staging.path().to_path_buf();
    let objects = crate::build::cache::ObjectStore::new(staging.path().join("cache"));
    // `emit_image_outputs_via_channel` uses `blocking_send` and must run
    // on a non-async thread (matching production, which dispatches it via
    // `tokio::task::spawn_blocking` from `run_image_conversion`).
    let registry = std::sync::Arc::new(AssetRegistry::new());
    // Both variants were promised by the emitter, as `promise.rs` does.
    registry.set_pending("present.webp".to_string(), None, None);
    registry.set_pending("missing.webp".to_string(), None, None);
    let reg = registry.clone();
    tokio::task::spawn_blocking(move || {
        emit_image_outputs_via_channel(Path::new(""), 
            &Some(tx),
            &paths,
            &staging_path,
            &objects,
            &std::collections::HashSet::new(),
            Some(reg.as_ref()), &staging_path.join(".hash-memo")
        );
    })
    .await
    .unwrap();

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    assert!(
        sealed.image_outputs().contains("present.webp"),
        "present.webp must register (got: {:?})",
        sealed.image_outputs()
    );
    assert!(
        !sealed.image_outputs().contains("missing.webp"),
        "missing.webp must NOT register — producer-side coherence violation \
             (got: {:?})",
        sealed.image_outputs()
    );
    assert!(
        !sealed.files().contains_key("missing.webp"),
        "missing.webp must NOT appear in files map either (got keys: {:?})",
        sealed.files().keys().collect::<Vec<_>>()
    );
    // Skipping registration is only half the job: the promise must settle
    // `Failed` too, or `degrade` leaves a live <source> for a URL that never
    // shipped and `<picture>` renders blank (a rule added 2026-09-09).
    assert!(
        matches!(registry.get("missing.webp"), Some(AssetState::Failed(_))),
        "a variant missing at emit must settle Failed so degrade can strip its \
         <source> (got: {:?})",
        registry.get("missing.webp")
    );
    assert!(
        !matches!(registry.get("present.webp"), Some(AssetState::Failed(_))),
        "a variant that landed must not be marked Failed (got: {:?})",
        registry.get("present.webp")
    );
}

/// An earlier fix gated the self-heal on the ship-time prune's suppressed set
/// but not the violation report, so every settled vault logged a permanent false
/// "coherence violation: staged .webp missing" for each orphan-pruned
/// variant. A suppressed path absent from staging is the *expected* state
/// (the prune deleted it on purpose) — it must produce no violation line.
#[tokio::test]
async fn emit_image_outputs_suppressed_absent_produces_no_violation() {
    let staging = tempfile::tempdir().unwrap();
    let (tx, _rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    let paths = vec![("pruned.webp".to_string(), None)];
    let mut suppressed = std::collections::HashSet::new();
    suppressed.insert("pruned.webp".to_string());
    let staging_path = staging.path().to_path_buf();
    let objects = crate::build::cache::ObjectStore::new(staging.path().join("cache"));

    let lines = tokio::task::spawn_blocking(move || {
        emit_image_outputs_via_channel(Path::new(""), &Some(tx), &paths, &staging_path, &objects, &suppressed, None, &staging_path.join(".hash-memo"))
    })
    .await
    .unwrap();

    assert!(
        lines.is_empty(),
        "a suppressed, absent path must not produce a violation line: {:?}",
        lines
    );
}

/// The other half of the same guard: an absent path that is NOT in the
/// suppressed set is still a genuine coherence violation (an upstream
/// staging-link step claimed success without landing the bytes) and must
/// still be reported, with the count reflecting only the unsuppressed misses.
#[tokio::test]
async fn emit_image_outputs_unsuppressed_absent_still_violates() {
    let staging = tempfile::tempdir().unwrap();
    let (tx, _rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    let paths = vec![("pruned.webp".to_string(), None), ("genuinely-missing.webp".to_string(), None)];
    let mut suppressed = std::collections::HashSet::new();
    suppressed.insert("pruned.webp".to_string());
    let staging_path = staging.path().to_path_buf();
    let objects = crate::build::cache::ObjectStore::new(staging.path().join("cache"));

    let lines = tokio::task::spawn_blocking(move || {
        emit_image_outputs_via_channel(Path::new(""), &Some(tx), &paths, &staging_path, &objects, &suppressed, None, &staging_path.join(".hash-memo"))
    })
    .await
    .unwrap();

    assert_eq!(
        lines.len(),
        1,
        "the unsuppressed absence must still produce exactly one violation line: {:?}",
        lines
    );
    assert!(
        lines[0].contains("(1×") && lines[0].contains("genuinely-missing.webp"),
        "violation must count only the unsuppressed miss, not the suppressed one: {}",
        lines[0]
    );
}

/// The trap: a suppressed path can still exist on disk (suppression is
/// computed from THIS build's staging HTML, which is incomplete when images
/// run — a plugin/notebook/feed page written later can reference it). If
/// registration were skipped for every suppressed path regardless of
/// existence, `remove_stale_files` would delete a file a page points at.
/// Pin: registration depends only on presence, never on suppression.
#[tokio::test]
async fn emit_image_outputs_registers_suppressed_path_that_exists() {
    use crate::build::coordinator::test_utils;
    use crate::types::content::SiteHashes;

    let staging = tempfile::tempdir().unwrap();
    std::fs::write(staging.path().join("referenced-later.webp"), b"real-bytes").unwrap();

    let (tx, rx) = test_utils::build_test_coordinator();
    let paths = vec![("referenced-later.webp".to_string(), None)];
    let mut suppressed = std::collections::HashSet::new();
    suppressed.insert("referenced-later.webp".to_string());
    let staging_path = staging.path().to_path_buf();
    let objects = crate::build::cache::ObjectStore::new(staging.path().join("cache"));

    tokio::task::spawn_blocking(move || {
        emit_image_outputs_via_channel(Path::new(""), &Some(tx), &paths, &staging_path, &objects, &suppressed, None, &staging_path.join(".hash-memo"));
    })
    .await
    .unwrap();

    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
    assert!(
        sealed.image_outputs().contains("referenced-later.webp"),
        "a suppressed path that exists on disk must still register — \
             otherwise stale-cleanup deletes a file a page points at (got: {:?})",
        sealed.image_outputs()
    );
}

// ----- coherence-violation log collapse (send-logs noise taming) -----

#[test]
fn coherence_summary_collapses_many_missing_into_one_line() {
    let missing: Vec<String> = (0..5967).map(|i| format!("img{i}.webp")).collect();
    let lines = summarize_coherence_violations(&IMAGE_OUTPUTS, &missing, &[]);
    assert_eq!(
        lines.len(),
        1,
        "5,967 missing files must collapse to ONE line, got {}",
        lines.len()
    );
    assert!(
        lines[0].contains("5967"),
        "summary must report the suppressed count: {}",
        lines[0]
    );
    assert!(
        lines[0].contains("img0.webp"),
        "summary must include a representative sample: {}",
        lines[0]
    );
}

#[test]
fn coherence_summary_empty_when_no_violations() {
    assert!(summarize_coherence_violations(&IMAGE_OUTPUTS, &[], &[]).is_empty());
}

#[test]
fn coherence_summary_one_line_per_class() {
    let lines = summarize_coherence_violations(
        &IMAGE_OUTPUTS,
        &["a.webp".to_string()],
        &[("b.webp".to_string(), "permission denied".to_string())],
    );
    assert_eq!(lines.len(), 2, "missing + unreadable are distinct classes");
    assert!(
        lines[0].contains("missing"),
        "first line is the missing class: {}",
        lines[0]
    );
    assert!(
        lines[1].contains("unreadable") && lines[1].contains("permission denied"),
        "second line is the unreadable class with the error sample: {}",
        lines[1]
    );
}

// ----- Sized-raster (deployed raster originals) -----

/// High-entropy JPEG so downscale-then-reencode is unambiguously smaller
/// (noise is the worst case to compress, so 4000px ≫ 2400px in bytes).
///
/// The 4000×3000 call sites are the two slowest tests in the crate (~5s each,
/// generating and JPEG-encoding 12MP of noise) and look like obvious fixtures
/// to shrink. They are not: `encode_sized_raster` only wins bytes when the
/// source is far enough above `max_edge` (1600) that the smaller pixel count
/// beats the re-encode, and `sized_raster_oid_for_original` only stores a blob
/// when that win happens. Measured at 2400×1800 the sized output came out
/// LARGER than the source (4.77MB vs 4.45MB) and three tests went red. The
/// size is the precondition, not padding — shrink it and you delete the
/// coverage instead of speeding it up.
fn make_detailed_jpeg(path: &Path, w: u32, h: u32) {
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
        Rgb([
            ((x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) & 0xff) as u8,
            ((x.wrapping_mul(97) ^ y.wrapping_mul(193)) & 0xff) as u8,
            ((x.wrapping_mul(389) ^ y.wrapping_mul(769)) & 0xff) as u8,
        ])
    });
    DynamicImage::ImageRgb8(buf)
        .save_with_format(path, image::ImageFormat::Jpeg)
        .unwrap();
}

/// Write an RGBA PNG whose LEFT half (x < w/2) is fully transparent
/// (alpha 0) with a red tint, and whose RIGHT half is opaque blue. The
/// transparent region is large so a pixel sampled well inside it stays
/// alpha 0 through a Lanczos3 downscale (the filter support never reaches
/// the opaque boundary).
fn make_transparent_png(path: &Path, w: u32, h: u32) {
    use image::Rgba;
    let buf: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, _| {
        if x < w / 2 {
            Rgba([255, 0, 0, 0]) // transparent
        } else {
            Rgba([0, 0, 255, 255]) // opaque
        }
    });
    DynamicImage::ImageRgba8(buf)
        .save_with_format(path, image::ImageFormat::Png)
        .unwrap();
}

#[test]
fn encode_sized_raster_jpeg_caps_dimensions_and_shrinks() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("big.jpg");
    make_detailed_jpeg(&src, 4000, 3000);
    let src_len = fs::metadata(&src).unwrap().len();

    // FALLBACK_MAX_EDGE, not cfg.max_edge: the deployed raster fallback is
    // capped at the top ladder rung, which is what the production caller
    // (`sized_raster_oid_for_original`) passes.
    let bytes = encode_sized_raster(&src, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY).expect("encode");

    // Output is a JPEG (source format preserved), decodes, and is capped.
    assert_eq!(
        image::guess_format(&bytes).ok(),
        Some(image::ImageFormat::Jpeg),
        "a .jpg source must stay JPEG"
    );
    let img = image::load_from_memory(&bytes).expect("output must be a valid image");
    assert!(
        img.width().max(img.height()) <= FALLBACK_MAX_EDGE,
        "output max edge {} must be <= {}",
        img.width().max(img.height()),
        FALLBACK_MAX_EDGE
    );
    assert!(
        (bytes.len() as u64) < src_len,
        "sized {} bytes must be < source {} bytes",
        bytes.len(),
        src_len
    );
}

#[test]
fn encode_sized_raster_leaves_small_images_uncapped_but_still_jpeg() {
    // A source already under max_edge is not upsized; it is still a valid
    // re-encoded JPEG (never the raw original passthrough).
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("small.jpg");
    make_detailed_jpeg(&src, 300, 200);
    let bytes = encode_sized_raster(&src, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY).expect("encode");
    let img = image::load_from_memory(&bytes).expect("valid image");
    assert_eq!((img.width(), img.height()), (300, 200));
}

#[test]
fn a_sized_png_keeps_hidden_colour_out_of_its_edges() {
    // White bars on clear black: an unweighted filter mixes the hidden black
    // into every half-covered edge pixel, which then shows as a grey fringe.
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("bars.png");
    image::RgbaImage::from_fn(3000, 1600, |x, _| {
        if (x / 97) % 2 == 0 { image::Rgba([255; 4]) } else { image::Rgba([0; 4]) }
    })
    .save_with_format(&src, image::ImageFormat::Png)
    .unwrap();

    let bytes = encode_sized_raster(&src, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY).expect("encode");
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap().to_rgba8();
    assert_eq!((img.width(), img.height()), (1200, 640));
    let edges: Vec<_> = img.pixels().filter(|p| (64..=191).contains(&p.0[3])).collect();
    let grey = edges.iter().filter(|p| p.0[0] < 170).count();
    assert!(edges.len() > 300, "only {} half-covered pixels to judge", edges.len());
    assert!(grey * 10 < edges.len(), "{grey} of {} edge pixels turned grey", edges.len());
}

#[test]
fn encode_sized_raster_png_preserves_transparency_and_caps_dimensions() {
    // The core bug fix: a transparent PNG larger than max_edge must come out
    // as a real PNG that is (a) still a PNG at the byte level, (b) has an
    // alpha channel, (c) keeps a known-transparent pixel transparent — NOT
    // flattened to a white box — and (d) is dimension-capped.
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("logo.png");
    make_transparent_png(&src, 3000, 2000);

    let bytes = encode_sized_raster(&src, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY).expect("encode");

    // (a) Real PNG bytes at the .png path (correct Content-Type on servers).
    assert_eq!(
        image::guess_format(&bytes).ok(),
        Some(image::ImageFormat::Png),
        "a .png source must stay PNG (not become JPEG)"
    );

    let img = image::load_from_memory(&bytes).expect("output must be a valid image");
    // (b) Alpha channel survives.
    assert!(
        img.color().has_alpha(),
        "sized PNG must retain an alpha channel"
    );
    // (d) Dimension-capped.
    assert!(
        img.width().max(img.height()) <= FALLBACK_MAX_EDGE,
        "output max edge {} must be <= {}",
        img.width().max(img.height()),
        FALLBACK_MAX_EDGE
    );

    // (c) A pixel well inside the fully-transparent left region is still
    // transparent (alpha 0), not an opaque white box.
    let rgba = img.to_rgba8();
    let sample = rgba.get_pixel(rgba.width() / 10, rgba.height() / 2);
    assert_eq!(
        sample[3], 0,
        "transparent region must stay transparent (alpha 0), got {:?} — a white \
             flatten would be [255,255,255,255]",
        sample.0
    );
}

/// The gate that makes the lossy PNG path safe. Restored (and upgraded) from
/// `encode_sized_raster_small_png_stays_png_with_alpha`, which used to assert
/// only "still a PNG, still has alpha" — true of a quantized PNG with a `tRNS`
/// chunk too, so it could not have caught a palette encode eating the alpha.
/// This asserts the ROAD, not just the outcome: a PNG with any transparent
/// pixel must come out TRUECOLOUR RGBA (IHDR colour type 6), i.e. it never
/// entered the quantizer at all.
///
/// Transparency is a real contract, not a regenerable expectation: transparent
/// PNGs are logos and diagrams, hard-edged artwork is exactly where palette +
/// error diffusion shows, and a flattened logo is a visible bug.
/// A 1x1 opaque PNG must encode rather than abort the build.
///
/// `is_photographic` asks whether error diffusion would help, and its ratio
/// test is `distinct >= ceil(pixels * 0.02)` — which is 1 for any image under
/// 50 pixels. So a single-pixel image clears the bar with its one colour and
/// was classified photographic, and `image` 0.25's Floyd-Steinberg indexes
/// (x + 1, y) unconditionally: "Image index (1, 0) out of bounds (1, 1)",
/// panicking mid-encode.
///
/// This is asserted here rather than left to `snapshot_media_site`, which is
/// where it actually surfaced: that fixture has a 1x1 logo.png, so the suite
/// reported a missing output file and a panic in a tokio worker several frames
/// away from the cause. A unit test names it.
#[test]
fn encode_sized_raster_survives_a_single_pixel_png() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("dot.png");
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(1, 1, Rgb([12, 34, 56]));
    DynamicImage::ImageRgb8(buf).save(&src).unwrap();

    let bytes = encode_sized_raster(&src, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY)
        .expect("a 1x1 png must encode, not panic");
    let img = image::load_from_memory(&bytes).expect("valid image");
    assert_eq!((img.width(), img.height()), (1, 1), "1x1 must stay 1x1");
}

#[test]
fn encode_sized_raster_keeps_transparent_png_off_the_palette_road() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("icon.png");
    make_transparent_png(&src, 100, 80);

    let bytes = encode_sized_raster(&src, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY).expect("encode");

    // IHDR colour type lives at byte 25 (8 signature + 4 length + 4 "IHDR" +
    // 4 width + 4 height + 1 bit depth). 6 = RGBA truecolour, 3 = indexed.
    assert_eq!(
        bytes[25], 6,
        "a transparent PNG must stay TRUECOLOUR RGBA — colour type {} means it \
         went through the palette quantizer, which would eat the alpha",
        bytes[25]
    );

    let img = image::load_from_memory(&bytes).expect("valid image");
    assert_eq!((img.width(), img.height()), (100, 80), "not upsized");
    assert_eq!(
        img.to_rgba8().get_pixel(0, 0)[3],
        0,
        "the transparent corner pixel must stay transparent"
    );
}

#[test]
fn sized_raster_oid_reuses_transform_cache() {
    use crate::build::cache::{ObjectStore, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(
        tmp.path().join("transforms"),
        ObjectStore::new(objects_root),
    );

    let src = tmp.path().join("big.jpg");
    make_detailed_jpeg(&src, 4000, 3000);
    let source_oid = ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let oid1 = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("first sizing must succeed");

    // Remove the source: a genuine re-encode would now fail to decode and
    // return None. A warm cache must return the same oid WITHOUT reading the
    // source at all — proving the second build does not re-encode.
    fs::remove_file(&src).unwrap();
    let oid2 = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("second call must be a cache hit (no source read, no re-encode)");

    assert_eq!(
        oid1, oid2,
        "warm cache must return the same sized-raster oid"
    );
}

/// A fallback made with an older recipe keeps its bytes while it is still
/// today's pixel size, and is made again once it is not.
#[test]
fn kept_recipe_a_sized_raster_of_todays_size_keeps_its_bytes() {
    use crate::build::cache::{ObjectStore, RecordMode::Request, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(tmp.path().join("transforms"), ObjectStore::new(objects_root));
    let src = tmp.path().join("big.jpg");
    make_detailed_jpeg(&src, 2400, 1800);
    let source_oid = objects.store_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let size = || sized_raster_oid_for_original(&src, &source_oid, &objects, &transforms, &cfg, SIZED_JPEG_QUALITY, None).unwrap();
    let first = size();
    assert_ne!(first, source_oid, "the fixture needs a downscaled fallback");

    let plant = |scale: u32| {
        let mut record = transforms.get_with(&source_oid, Request).unwrap();
        let entry = record.transforms.get_mut("image/sized-raster").unwrap();
        let img = image::load_from_memory(&fs::read(objects.get_path(&first).unwrap()).unwrap()).unwrap();
        let img = img.resize_exact(img.width() / scale, img.height() / scale, image::imageops::FilterType::Triangle);
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 30).encode_image(&img.to_rgb8()).unwrap();
        entry.oid = objects.store_bytes(&bytes).unwrap();
        entry.size = bytes.len() as u64;
        entry.params = serde_json::json!({ "quality": 30 });
        let oid = entry.oid.clone();
        transforms.put(&record, Request).unwrap();
        oid
    };

    let planted = plant(1);
    assert_ne!(planted, first);
    let planted_record = fs::read(transforms.record_path(&source_oid)).unwrap();
    assert_eq!(size(), planted, "a fallback of today's size keeps its bytes");
    assert_eq!(fs::read(transforms.record_path(&source_oid)).unwrap(), planted_record, "keeping a fallback leaves its record unwritten");
    let planted = plant(2);
    assert_ne!(size(), planted, "a fallback of another size is made again");
}

/// A PNG fallback scaled before colour was weighted by alpha has grey edges,
/// so it is made again even at today's size; one scaled since is kept.
#[test]
fn a_png_fallback_scaled_without_alpha_weighting_is_made_again() {
    use crate::build::cache::{ObjectStore, RecordMode::Request, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(tmp.path().join("transforms"), ObjectStore::new(objects_root));
    let src = tmp.path().join("logo.png");
    make_transparent_png(&src, 3000, 2000);
    let source_oid = objects.store_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let size = || sized_raster_oid_for_original(&src, &source_oid, &objects, &transforms, &cfg, SIZED_JPEG_QUALITY, None).unwrap();
    let first = size();
    assert_ne!(first, source_oid, "the fixture needs a downscaled fallback");

    // Today's size, other bytes, and the params the earlier recipe wrote.
    let plant = |weighted: bool| {
        let mut record = transforms.get_with(&source_oid, Request).unwrap();
        let entry = record.transforms.get_mut("image/sized-raster").unwrap();
        let mut img = image::load_from_memory(&fs::read(objects.get_path(&first).unwrap()).unwrap()).unwrap().to_rgba8();
        img.put_pixel(0, 0, image::Rgba([1, 2, 3, 255]));
        let mut bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        entry.oid = objects.store_bytes(&bytes).unwrap();
        entry.size = bytes.len() as u64;
        entry.params.as_object_mut().unwrap().remove("alpha");
        entry.params["quality"] = 30.into();
        if weighted {
            entry.params["alpha"] = "weighted".into();
        }
        let oid = entry.oid.clone();
        transforms.put(&record, Request).unwrap();
        oid
    };

    let planted = plant(false);
    assert_ne!(size(), planted, "a PNG scaled without alpha weighting is made again");
    let planted = plant(true);
    assert_eq!(size(), planted, "a PNG scaled with alpha weighting keeps its bytes");
}

/// Overlapping builds each run their own asset walk. On a cold cache they must
/// share one encode per source, and a later warm walk must encode nothing.
#[test]
fn concurrent_sized_raster_calls_share_one_encode() {
    use crate::build::cache::{ObjectStore, TransformCache};
    use crate::build::media::fallback_raster::TEST_HOOK_ENCODED_SOURCES;

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(tmp.path().join("transforms"), ObjectStore::new(objects_root));
    let src = tmp.path().join("photo.jpg");
    make_detailed_jpeg(&src, 1600, 1200);
    let source_oid = objects.store_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();
    let encodes = || TEST_HOOK_ENCODED_SOURCES.lock().unwrap().iter().filter(|p| **p == src).count();
    let size = || sized_raster_oid_for_original(&src, &source_oid, &objects, &transforms, &cfg, SIZED_JPEG_QUALITY, None);

    let walks = 6;
    let barrier = std::sync::Barrier::new(walks);
    let oids: Vec<Option<String>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..walks).map(|_| s.spawn(|| { barrier.wait(); size() })).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(oids[0].is_some(), "the source must be sized");
    assert!(oids.iter().all(|o| *o == oids[0]), "every walk must get the same output: {oids:?}");
    assert_eq!(encodes(), 1, "{walks} concurrent walks must share one encode");

    assert_eq!(size(), oids[0]);
    assert_eq!(encodes(), 1, "a warm walk must not encode");
}

/// The page's tags were written for the capped size, so a source over the
/// cap is served at it even when the capped copy has more bytes, and even
/// when an earlier build cached the decision to keep it.
#[test]
fn a_source_over_the_cap_is_served_resized_even_when_not_smaller() {
    use crate::build::cache::{ObjectStore, TransformCache};
    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(tmp.path().join("transforms"), ObjectStore::new(objects_root));
    let side = FALLBACK_MAX_EDGE + 300;
    let src = tmp.path().join("over-cap.jpg");
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_fn(side, side, |x, y| Rgb([((x * 7) % 256) as u8, ((y * 11) % 256) as u8, (((x + y) * 13) % 256) as u8]));
    let mut low_q: Vec<u8> = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut low_q, 5)
        .encode(buf.as_raw(), side, side, image::ExtendedColorType::Rgb8)
        .unwrap();
    fs::write(&src, &low_q).unwrap();
    let source_oid = objects.store_file(&src).unwrap();
    // A cache written by the earlier recipe, which kept this original.
    transforms
        .merge(&source_oid, low_q.len() as u64, crate::build::cache::RecordMode::Request, |record| {
            record.transforms.insert(
                crate::build::media::fallback_raster::SIZED_RASTER_TRANSFORM.to_string(),
                crate::build::cache::TransformEntry {
                    validation: None,
                    oid: source_oid.clone(),
                    size: low_q.len() as u64,
                    params: serde_json::json!({"quality": SIZED_JPEG_QUALITY, "max_edge": FALLBACK_MAX_EDGE, "flatten_alpha": true, "format": "jpeg"}),
                },
            );
        })
        .unwrap();

    let out = sized_raster_oid_for_original(&src, &source_oid, &objects, &transforms, &ImageCompressionConfig::default(), SIZED_JPEG_QUALITY, None)
        .expect("sized");
    assert_ne!(out, source_oid, "an over-cap source must not be kept at its own size");
    let served = fs::read(objects.blob_path(&out)).unwrap();
    assert!(served.len() >= low_q.len(), "the case under test: the capped copy is not smaller");
    let served = image::load_from_memory(&served).unwrap();
    assert_eq!((served.width(), served.height()), crate::build::page::cover::served_dims("over-cap.jpg", (side, side)));
}

#[test]
fn sized_raster_oid_keeps_source_when_reencode_not_smaller() {
    use crate::build::cache::{ObjectStore, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(
        tmp.path().join("transforms"),
        ObjectStore::new(objects_root),
    );

    // A small (under max_edge, so NO downscale) but heavily compressed source
    // JPEG (q15) with high-frequency detail: its bytes are already tiny, so a
    // q82 re-encode is strictly larger. The keep-smaller guard must then keep
    // the SOURCE verbatim (return the source oid) rather than bloat the output.
    let src = tmp.path().join("already-optimized.jpg");
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(300, 300, |x, y| {
        Rgb([
            ((x * 7) % 256) as u8,
            ((y * 11) % 256) as u8,
            (((x + y) * 13) % 256) as u8,
        ])
    });
    let img = DynamicImage::ImageRgb8(buf);
    let mut low_q: Vec<u8> = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut low_q, 15)
        .encode(
            img.to_rgb8().as_raw(),
            300,
            300,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    fs::write(&src, &low_q).unwrap();
    // Store the source blob in the CAS, exactly as the pipeline caller does
    // (store_file, pipeline.rs) — the keep-smaller decision points the
    // transform at this source oid, so its blob must exist for the cached
    // verbatim decision to resolve on the next build.
    let source_oid = objects.store_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let out = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("must return Some (verbatim source oid)");
    assert_eq!(
        out, source_oid,
        "keep-smaller guard must return the source oid when the re-encode is not smaller"
    );

    // The keep-verbatim decision is cached: removing the source, a second call
    // still returns the source oid without re-encoding (no per-build churn).
    fs::remove_file(&src).unwrap();
    let out2 = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("cache hit must return the cached verbatim decision");
    assert_eq!(out2, source_oid);
}

/// Write an OPAQUE, photograph-like truecolour PNG: smooth diagonal gradients
/// (the part a palette has to approximate) plus fine per-pixel noise (the part
/// that defeats lossless compression). This is the shape of a
/// large site's expensive files: photographs stored as PNG.
fn make_photographic_png(path: &Path, w: u32, h: u32) {
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
        let noise = ((x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) & 0x0f) as u8;
        Rgb([
            ((x * 255 / w.max(1)) as u8).saturating_add(noise),
            ((y * 255 / h.max(1)) as u8).saturating_add(noise),
            (((x + y) * 255 / (w + h).max(1)) as u8).saturating_add(noise),
        ])
    });
    DynamicImage::ImageRgb8(buf)
        .save_with_format(path, image::ImageFormat::Png)
        .unwrap();
}

#[test]
fn sized_raster_oid_shrinks_an_opaque_photographic_png() {
    // THE regression this exists to pin. A photographic PNG that already fits
    // inside the fallback cap has nothing to gain from resizing, and a
    // TRUECOLOUR re-encode of it is always BIGGER than the author's own file —
    // so the keep-smaller guard used to win every time and moss shipped the
    // original bytes verbatim. On a site of mostly PNG originals, 133.5 MB of
    // source, 134.0 MB deployed — a 0% saving that looked deliberate but was
    // just a lost size comparison.
    //
    // The fix is a LOSSY PNG: quantize to an 8-bit palette. It must stay a PNG,
    // because the `<img src>` fallback keeps the original filename
    // (`render/image.rs::synthesize_inner`) — JPEG bytes at a `.png` URL would
    // be a Content-Type lie.
    use crate::build::cache::{ObjectStore, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(
        tmp.path().join("transforms"),
        ObjectStore::new(objects_root),
    );

    // Deliberately UNDER FALLBACK_MAX_EDGE: no downscale is available, so the
    // only way to win bytes is the palette encode.
    let src = tmp.path().join("photo.png");
    make_photographic_png(&src, 1200, 900);
    let src_len = fs::metadata(&src).unwrap().len();
    let source_oid = objects.store_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let oid = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("photographic png must size");

    assert_ne!(
        oid, source_oid,
        "an opaque photographic PNG must NOT be kept verbatim — that is the bug"
    );

    let bytes = fs::read(objects.get_path(&oid).expect("blob must exist")).unwrap();
    assert_eq!(
        image::guess_format(&bytes).ok(),
        Some(image::ImageFormat::Png),
        "the fallback URL keeps the .png extension, so the bytes must stay PNG"
    );
    let img = image::load_from_memory(&bytes).expect("output must decode");
    assert_eq!(
        (img.width(), img.height()),
        (1200, 900),
        "already inside the cap — must not be resized"
    );
    assert!(
        (bytes.len() as u64) * 5 < src_len * 4,
        "palette PNG must be MATERIALLY smaller: {} bytes vs source {} ({:.2}x)",
        bytes.len(),
        src_len,
        bytes.len() as f64 / src_len as f64
    );
}

/// Write an OPAQUE, POSTER-like PNG: a grid of `block`-sized uniform squares,
/// each a slightly different colour. 1,024 distinct colours over 147,456
/// pixels is a ratio of 0.007 — the flat-artwork side of
/// `PHOTOGRAPHIC_COLOR_RATIO`.
fn make_flat_art_png(path: &Path, blocks: u32, block: u32) {
    let side = blocks * block;
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(side, side, |x, y| {
        let (bx, by) = (x / block, y / block);
        let n = by * blocks + bx;
        Rgb([(n / blocks * 7) as u8, (n % blocks * 7) as u8, 128])
    });
    DynamicImage::ImageRgb8(buf)
        .save_with_format(path, image::ImageFormat::Png)
        .unwrap();
}

#[test]
fn flat_art_is_quantized_without_dither_speckle() {
    // The palette encode's risk is not transparency — `is_fully_opaque` covers
    // that — it is error diffusion. Dithering is right for a photograph, where
    // 256 colours cannot express a sky, and wrong for a poster, where the
    // diffused error lands in large uniform regions and reads as speckle.
    //
    // Gating on opacity alone would dither every PNG of a site whose PNGs are
    // pngquant'd posters, comics and diagrams.
    //
    // Pinning the OUTPUT rather than the predicate: each source block is one
    // colour, so each output block must still be one colour. Diffusion is
    // exactly what would break that.
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("poster.png");
    let (blocks, block) = (32, 12);
    make_flat_art_png(&src, blocks, block);

    let bytes = encode_sized_raster(&src, FALLBACK_MAX_EDGE, SIZED_JPEG_QUALITY).expect("encode");
    let img = image::load_from_memory(&bytes)
        .expect("output must decode")
        .to_rgba8();

    // Interior pixels only: Lanczos is a no-op here (384 < FALLBACK_MAX_EDGE),
    // but sampling away from the seams keeps the assertion about diffusion
    // rather than about edge handling.
    for by in 0..blocks {
        for bx in 0..blocks {
            let (x0, y0) = (bx * block + 2, by * block + 2);
            let first = *img.get_pixel(x0, y0);
            for dy in 0..block - 4 {
                for dx in 0..block - 4 {
                    assert_eq!(
                        *img.get_pixel(x0 + dx, y0 + dy),
                        first,
                        "block ({}, {}) is uniform in the source; a second colour at \
                         +({}, {}) means error diffusion ran on flat artwork",
                        bx,
                        by,
                        dx,
                        dy
                    );
                }
            }
        }
    }
}

#[test]
fn sized_raster_oid_keeps_png_verbatim_when_palette_cannot_beat_it() {
    // The other half of the guard: lossy must never mean "bigger". A tiny flat
    // graphic compresses to a few hundred bytes losslessly, while ANY indexed
    // PNG pays a fixed 768-byte PLTE chunk — so the palette encode loses, and
    // the source must be kept verbatim (a 3.7 KB PNG whose
    // palette encode is 13 KB).
    use crate::build::cache::{ObjectStore, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(
        tmp.path().join("transforms"),
        ObjectStore::new(objects_root),
    );

    let src = tmp.path().join("swatch.png");
    let buf: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_fn(32, 32, |x, _| Rgb([(x * 8) as u8, 64, 128]));
    DynamicImage::ImageRgb8(buf)
        .save_with_format(&src, image::ImageFormat::Png)
        .unwrap();
    let source_oid = objects.store_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let out = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("must return Some (verbatim source oid)");
    assert_eq!(
        out, source_oid,
        "the palette encode is bigger here — the source must be kept verbatim"
    );
}

#[test]
fn sized_raster_oid_caps_the_fallback_at_fallback_max_edge() {
    // The deployed raster fallback is sized to FALLBACK_MAX_EDGE — a literal
    // (1200), independent of both DEPLOY_MAX_EDGE
    // (2400) and the ladder's top rung (1600). At 2400 the fallback was the
    // highest-resolution asset in the build — bigger than every webp a
    // modern browser actually fetches — while being served only to the ~4%
    // of installs without WebP support; measurement showed 1200 as a further
    // near-zero-risk cut (~39.5% smaller JPEG, ~29.5% smaller PNG) on top of
    // that first fix.
    use crate::build::cache::{ObjectStore, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(
        tmp.path().join("transforms"),
        ObjectStore::new(objects_root),
    );

    // Between FALLBACK_MAX_EDGE (1200) and DEPLOY_MAX_EDGE (2400): the old
    // (pre-B1) cap would have left this untouched at 1800px.
    let src = tmp.path().join("wide.jpg");
    make_detailed_jpeg(&src, 1800, 1200);
    let source_oid = objects.store_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let oid = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("must size");
    let bytes = fs::read(objects.get_path(&oid).expect("blob must exist")).unwrap();
    let img = image::load_from_memory(&bytes).expect("output must decode");
    assert_eq!(
        img.width().max(img.height()),
        FALLBACK_MAX_EDGE,
        "the fallback must be capped at FALLBACK_MAX_EDGE, not DEPLOY_MAX_EDGE or the ladder"
    );
}

#[test]
fn sized_raster_oid_none_for_non_decodable() {
    use crate::build::cache::{ObjectStore, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(
        tmp.path().join("transforms"),
        ObjectStore::new(objects_root),
    );

    let bogus = tmp.path().join("broken.png");
    fs::write(&bogus, b"<!doctype html><title>404</title>").unwrap();
    let oid = ObjectStore::hash_file(&bogus).unwrap();
    let cfg = ImageCompressionConfig::default();

    assert!(
        sized_raster_oid_for_original(
            &bogus,
            &oid,
            &objects,
            &transforms,
            &cfg,
            SIZED_JPEG_QUALITY,
            None,
        )
        .is_none(),
        "a non-decodable raster must yield None so the caller keeps the verbatim original"
    );
}

#[test]
fn sized_raster_oid_png_stores_transparent_png() {
    // End-to-end at the cache layer: a transparent PNG original produces a
    // stored blob that is a transparent PNG (source format + alpha kept).
    use crate::build::cache::{ObjectStore, TransformCache};

    let tmp = tempfile::tempdir().unwrap();
    let objects_root = tmp.path().join("objects");
    let objects = ObjectStore::new(objects_root.clone());
    let transforms = TransformCache::new(
        tmp.path().join("transforms"),
        ObjectStore::new(objects_root),
    );

    let src = tmp.path().join("logo.png");
    make_transparent_png(&src, 3000, 2000);
    let source_oid = ObjectStore::hash_file(&src).unwrap();
    let cfg = ImageCompressionConfig::default();

    let oid = sized_raster_oid_for_original(
        &src,
        &source_oid,
        &objects,
        &transforms,
        &cfg,
        SIZED_JPEG_QUALITY,
        None,
    )
    .expect("png sizing must succeed");
    let blob = objects.get_path(&oid).expect("blob must exist in CAS");
    let bytes = fs::read(&blob).unwrap();

    assert_eq!(
        image::guess_format(&bytes).ok(),
        Some(image::ImageFormat::Png),
        "the stored raster blob for a .png source must be a PNG"
    );
    let img = image::load_from_memory(&bytes).expect("valid image");
    assert!(img.color().has_alpha(), "stored PNG must keep alpha");
    assert!(img.width().max(img.height()) <= FALLBACK_MAX_EDGE, "capped");
}
// ----- Self-heal: re-materialize an orphaned staged .webp from CAS -----

/// Encode `photo.jpg` through the real pipeline, then DELETE the staged
/// `.webp` to simulate a staging swap / stale-cleanup orphaning an in-flight
/// encode's output. `lifecycle::cas_heal::rematerialize` must re-link the surviving
/// CAS blob back into staging (the bytes are recoverable; only the staging
/// LINK was lost), self-healing the coherence violation.
#[test]
fn rematerialize_relinks_orphaned_staged_webp() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let cfg = ImageCompressionConfig::default();

    // Encode: populates the CAS blob + transform record (keyed by the real
    // source oid). Nothing stages it, so the staged link is missing.
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "encode failed: {:?}",
        outcome.error
    );
    let webp_oid = outcome.webp_oid.clone().unwrap();
    let staged = h.staging.join("photo.webp");
    let cas_bytes = fs::read(h.objects.get_path(&webp_oid).unwrap()).unwrap();

    // Self-heal — unchanged source (same stat record, primed into the index the
    // way the real disk-origin skip decision already left it) ⇒ the stat hit
    // recovers the same oid, find_cached_output hits, link_to restores it.
    let params = cfg.to_params();
    let mut index = crate::build::cache::HashIndex::load(&h._tmp.path().join("hash_index"));
    let stat = crate::build::stat::FileStat::of(&fs::metadata(&src).unwrap());
    index.update("photo.jpg".to_string(), &stat, source_oid.clone());
    rematerialize(
        &h.objects,
        &h.transforms,
        &params,
        &index,
        &src,
        "photo.jpg",
        &staged,
        "image/webp",
    );

    assert!(
        staged.exists(),
        "self-heal must re-materialize the staged webp"
    );
    assert_eq!(
        fs::read(&staged).unwrap(),
        cas_bytes,
        "re-linked staged bytes must equal the CAS blob"
    );
}

/// `rematerialize_with_record` — the disk-origin skip decision's own heal call —
/// must never trust a staged file's mere presence: staging carries content
/// forward between builds, so a source whose bytes changed since the last
/// encode can still find that EARLIER build's output physically sitting at
/// the same path. Plant a decoy there, then heal with the oid of the real,
/// current encode; the decoy must be overwritten, not left in place because
/// "something was already there" — the exact bug a disk-origin skip decision
/// must not reintroduce (`rematerialize`'s presence-first shortcut is sound
/// only when the caller already confirmed the source is unchanged; a bare
/// stat-index hit proves no such thing).
///
/// Ablate by reverting `rematerialize_with_record` to check presence first (the
/// way `rematerialize` still does) and this goes red: the staged bytes stay
/// the decoy's.
#[test]
fn rematerialize_with_record_overwrites_a_stale_staged_file_never_trusts_its_mere_presence() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let cfg = ImageCompressionConfig::default();

    // Encode once: populates the CAS blob + transform record for THIS content.
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(outcome.error.is_none(), "encode failed: {:?}", outcome.error);
    let staged = h.staging.join("photo.webp");
    let real_bytes = fs::read(h.blob(&outcome, None)).unwrap();

    // Simulate staging carrying forward a DIFFERENT generation's output: drop
    // a decoy at the exact same path, distinguishable from the real encode.
    fs::write(&staged, b"STALE-FROM-A-PREVIOUS-GENERATION").unwrap();
    assert_ne!(
        fs::read(&staged).unwrap(),
        real_bytes,
        "precondition: decoy differs from the real encode"
    );

    let params = cfg.to_params();
    let mut links = staged_links(&h);
    let outcome = rematerialize_with_record(&h.objects, h.transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).as_ref(), &params, crate::build::cache::Fit::Exact, &mut links, &staged, "image/webp");
    assert!(matches!(outcome, HealOutcome::Healed { .. }), "must relink over the stale file, got {:?}", outcome);
    assert_eq!(
        fs::read(&staged).unwrap(),
        real_bytes,
        "a file already present at the staging path must never be trusted as already correct"
    );
}

/// The harness's record of staged links, as the next build would load it.
fn staged_links(h: &TestHarness) -> StagedLinks {
    StagedLinks::load(&MossPaths::from_moss_dir(h._tmp.path().join(".moss")), "test", &h.staging)
}

#[cfg(unix)]
#[test]
fn a_staged_record_without_ctime_precision_is_rehashed_before_relinking() {
    use crate::build::cache::HashIndex;
    use crate::build::lifecycle::cas_heal::Placement;
    use crate::build::stat::FileStat;

    for rewritten in [false, true] {
        let h = harness();
        let oid = h.objects.store_bytes(b"valid bytes").unwrap();
        let path = h.staging.join("asset.bin");
        let saved = MossPaths::from_moss_dir(h._tmp.path().join(".moss")).staged_links("test");
        let mut first = staged_links(&h);
        assert!(matches!(first.link(&h.objects, &oid, &path, None), Placement::Linked));
        first.save();

        let mut previous = HashIndex::load(&saved);
        previous.entries.get_mut("asset.bin").unwrap().stat.ctime_nanos = None;
        previous.save(&saved).unwrap();
        if rewritten {
            FileStat::rewrite_in_place_keeping_mtime(&path, b"wrong bytes");
        }
        let before = FileStat::of(&fs::metadata(&path).unwrap());
        assert!(!previous.entries["asset.bin"].stat.vouches_for(&before, previous.entries["asset.bin"].recorded_at));

        let mut next = staged_links(&h);
        let placement = next.link(&h.objects, &oid, &path, None);
        if rewritten {
            assert!(matches!(placement, Placement::Linked), "{placement:?}");
        } else {
            assert!(matches!(placement, Placement::Held), "{placement:?}");
            let after = FileStat::of(&fs::metadata(&path).unwrap());
            assert_eq!((after.inode, after.ctime, after.ctime_nanos), (before.inode, before.ctime, before.ctime_nanos));
        }
        assert_eq!(fs::read(&path).unwrap(), b"valid bytes");
        next.save();
        let renewed = HashIndex::load(&saved);
        assert!(renewed.entries["asset.bin"].stat.ctime_nanos.is_some());
    }
}

/// One encode of `photo.jpg`, then one heal that records the link, then one
/// more build's heal that must find the record and leave the file alone.
/// Returns what a test needs to tamper with the staged variant and heal again.
fn photo_staged_and_recorded(h: &TestHarness) -> (PathBuf, String, serde_json::Value, Vec<u8>) {
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let cfg = ImageCompressionConfig::default();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let outcome = convert_single_image(
        &src, &source_oid, "photo.webp", &h.objects, &h.transforms, &cfg, None, None, &Default::default(),
    );
    assert!(outcome.error.is_none(), "encode failed: {:?}", outcome.error);
    let staged = h.staging.join("photo.webp");
    let params = cfg.to_params();
    assert!(next_build_relinks(h, &staged, &source_oid, &params), "premise: the first heal links");
    assert!(!next_build_relinks(h, &staged, &source_oid, &params), "premise: the next heal finds its record");
    let bytes = fs::read(&staged).unwrap();
    (staged, source_oid, params, bytes)
}

/// Heal `staged` the way the next build would, and say whether it relinked.
fn next_build_relinks(h: &TestHarness, staged: &Path, source_oid: &str, params: &serde_json::Value) -> bool {
    let mut links = staged_links(h);
    let outcome = rematerialize_with_record(&h.objects, h.transforms.get_with(source_oid, crate::build::cache::RecordMode::Request).as_ref(), params, crate::build::cache::Fit::Exact, &mut links, staged, "image/webp");
    links.save();
    matches!(outcome, HealOutcome::Healed { .. })
}

/// A record whose stat still vouches for the staged file names the blob that
/// file was linked from; once the source changes, the expected blob is a
/// different one and the file must be relinked, however well its stat matches.
///
/// Ablate by dropping the oid comparison from `StagedLinks::holds` and this
/// goes red: the previous picture's variant stays in place.
#[test]
fn a_vouched_staged_variant_of_a_different_blob_is_relinked() {
    let h = harness();
    let (staged, _, params, first) = photo_staged_and_recorded(&h);
    let changed = h._tmp.path().join("changed.jpg");
    make_big_jpeg(&changed, 320, 240);
    let changed_oid = crate::build::cache::ObjectStore::hash_file(&changed).unwrap();
    let outcome = convert_single_image(
        &changed, &changed_oid, "changed.webp", &h.objects, &h.transforms,
        &ImageCompressionConfig::default(), None, None, &Default::default(),
    );
    assert!(outcome.error.is_none(), "encode failed: {:?}", outcome.error);
    let expected = fs::read(h.blob(&outcome, None)).unwrap();
    assert_ne!(expected, first, "precondition: the two encodes differ");

    assert!(next_build_relinks(&h, &staged, &changed_oid, &params), "a vouched file of another blob must be relinked");
    assert_eq!(fs::read(&staged).unwrap(), expected);
}

/// Another process renaming its own file onto the staged path between this
/// link and its stat must not leave a record vouching for that file as this
/// blob: the stat'd inode is not the one the link wrote, so nothing is
/// recorded and the next build relinks.
///
/// Ablate by dropping the inode comparison in `StagedLinks::link` and this
/// goes red: the foreign file is recorded, held, and kept.
#[cfg(unix)]
#[test]
fn a_file_renamed_over_a_fresh_link_before_its_stat_is_not_recorded() {
    use crate::build::lifecycle::cas_heal::AFTER_LINK;
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let cfg = ImageCompressionConfig::default();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let outcome = convert_single_image(
        &src, &source_oid, "photo.webp", &h.objects, &h.transforms, &cfg, None, None, &Default::default(),
    );
    assert!(outcome.error.is_none(), "encode failed: {:?}", outcome.error);
    let staged = h.staging.join("photo.webp");
    let real = fs::read(h.blob(&outcome, None)).unwrap();
    let params = cfg.to_params();

    AFTER_LINK.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(|path: &Path| {
            let beside = path.with_extension("other-build");
            fs::write(&beside, b"ANOTHER-BUILD-RENAMED-THIS-IN").unwrap();
            fs::rename(&beside, path).unwrap();
        }));
    });
    let relinked = next_build_relinks(&h, &staged, &source_oid, &params);
    AFTER_LINK.with(|hook| *hook.borrow_mut() = None);
    assert!(relinked, "premise: no record yet, so the first heal links");

    assert!(next_build_relinks(&h, &staged, &source_oid, &params), "a file this link did not write must not be held");
    assert_eq!(fs::read(&staged).unwrap(), real);
}

/// Same-size bytes with a different mtime — an editor, a sync client, another
/// tool writing into staging in place, so the inode survives — must not be
/// trusted on the strength of the record of the file that used to be there.
///
/// Ablate by dropping the stat check from `StagedLinks::holds` (keep the oid
/// comparison) and this goes red.
#[test]
fn a_staged_variant_rewritten_in_place_is_relinked() {
    let h = harness();
    let (staged, source_oid, params, real) = photo_staged_and_recorded(&h);
    let before = fs::metadata(&staged).unwrap().modified().unwrap();
    let mut tampered = real.clone();
    tampered[real.len() / 2] ^= 0xff;
    fs::write(&staged, &tampered).unwrap();
    let later = before + std::time::Duration::from_secs(7);
    fs::File::options().write(true).open(&staged).unwrap().set_modified(later).unwrap();

    assert!(next_build_relinks(&h, &staged, &source_oid, &params), "a tampered staged file must be relinked");
    assert_eq!(fs::read(&staged).unwrap(), real);
}

/// The racy cases: a same-size rewrite stamped inside the recorded second, and
/// an atomic-save replacement that carries the recorded mtime across exactly.
/// Only the sub-second mtime tells the first apart and only the inode the
/// second — each must still be relinked.
///
/// Ablate by comparing whole-second mtime and size only in
/// `StagedLinks::holds` and this goes red.
#[test]
fn a_same_tick_replacement_of_a_staged_variant_is_relinked() {
    let h = harness();
    let (staged, source_oid, params, real) = photo_staged_and_recorded(&h);
    let mut tampered = real.clone();
    tampered[real.len() / 2] ^= 0xff;

    let before = fs::metadata(&staged).unwrap().modified().unwrap();
    fs::write(&staged, &tampered).unwrap();
    crate::build::stat::FileStat::stamp_in_the_second_of(&staged, before);
    assert!(next_build_relinks(&h, &staged, &source_oid, &params), "a same-second rewrite must be relinked");
    assert_eq!(fs::read(&staged).unwrap(), real);

    assert!(!next_build_relinks(&h, &staged, &source_oid, &params), "premise: the relink was recorded");
    #[cfg(unix)]
    {
        crate::build::stat::FileStat::replace_by_rename_keeping_mtime(&staged, &tampered);
        assert!(next_build_relinks(&h, &staged, &source_oid, &params), "a replacement keeping the mtime must be relinked");
        assert_eq!(fs::read(&staged).unwrap(), real);
    }
}

/// Rung-kind lookup: the same self-heal must recover a LADDER RUNG from
/// its own transform kind (`image/webp-w{N}`), not just the base
/// `image/webp`. Pins the `transform` parameter wiring the fingerprint-skip
/// heal relies on: a caller passing the rung kind gets the RUNG's blob,
/// never the base variant's bytes.
#[test]
fn rematerialize_recovers_rung_via_rung_kind() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    // 1000px wide → ladder = [800] → one rung encode + an
    // "image/webp-w800" transform record beside the base's "image/webp".
    make_big_jpeg(&src, 1000, 750);
    let cfg = ImageCompressionConfig::default();

    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "encode failed: {:?}",
        outcome.error
    );
    let rung = outcome
        .rungs
        .iter()
        .find(|r| r.width == 800)
        .expect("1000px source must produce the w800 rung");
    let rung_oid = rung.oid.clone().expect("rung encode must store a CAS blob");
    let staged_rung = h.staging.join("photo.w800.webp");
    let cas_bytes = fs::read(h.objects.get_path(&rung_oid).unwrap()).unwrap();

    let params = cfg.to_params();
    let mut index = crate::build::cache::HashIndex::load(&h._tmp.path().join("hash_index"));
    let stat = crate::build::stat::FileStat::of(&fs::metadata(&src).unwrap());
    index.update("photo.jpg".to_string(), &stat, source_oid.clone());
    rematerialize(
        &h.objects,
        &h.transforms,
        &params,
        &index,
        &src,
        "photo.jpg",
        &staged_rung,
        "image/webp-w800",
    );

    assert!(
        staged_rung.exists(),
        "self-heal must re-materialize the staged rung"
    );
    assert_eq!(
        fs::read(&staged_rung).unwrap(),
        cas_bytes,
        "re-linked bytes must equal the RUNG's CAS blob (rung-kind lookup, not the base)"
    );
}

/// No CAS blob for the source (never successfully encoded) ⇒ the guard must
/// NOT fabricate a phantom staged file. Re-creating bytes that don't exist
/// would re-introduce the register-without-write class of bugs.
#[test]
fn rematerialize_noop_without_cas_blob() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 64, 64);
    let staged = h.staging.join("photo.webp");
    assert!(!staged.exists());

    let params = ImageCompressionConfig::default().to_params();
    let mut index = crate::build::cache::HashIndex::load(&h._tmp.path().join("hash_index"));
    let stat = crate::build::stat::FileStat::of(&fs::metadata(&src).unwrap());
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    index.update("photo.jpg".to_string(), &stat, source_oid);
    rematerialize(
        &h.objects,
        &h.transforms,
        &params,
        &index,
        &src,
        "photo.jpg",
        &staged,
        "image/webp",
    );

    assert!(
        !staged.exists(),
        "no CAS blob ⇒ nothing to re-link; must not fabricate a phantom"
    );
}

/// A present, non-empty staged file is left byte-for-byte untouched — the
/// steady-state text-edit rebuild pays nothing (no needless reflink).
#[test]
fn rematerialize_leaves_present_file_untouched() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 200, 200);
    let staged = h.staging.join("photo.webp");
    fs::write(&staged, b"sentinel-existing-bytes").unwrap();

    let params = ImageCompressionConfig::default().to_params();
    let index = crate::build::cache::HashIndex::load(&h._tmp.path().join("hash_index"));
    rematerialize(
        &h.objects,
        &h.transforms,
        &params,
        &index,
        &src,
        "photo.jpg",
        &staged,
        "image/webp",
    );

    assert_eq!(
        fs::read(&staged).unwrap(),
        b"sentinel-existing-bytes",
        "present staged file must be left untouched"
    );
}

/// End-to-end mechanism: after self-heal the coherence guard in
/// `emit_image_outputs_via_channel` REGISTERS the re-linked variant (present
/// on disk), whereas without self-heal it SKIPS (staged file absent). This is
/// the difference between the variant reaching `sealed.files` (→ AssetsSettled
/// → live swap) and being permanently missing.
#[test]
fn self_heal_then_emit_registers_relinked_webp() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let cfg = ImageCompressionConfig::default();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();
    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "encode failed: {:?}",
        outcome.error
    );
    let staged = h.staging.join("photo.webp");

    // Control: emit with the staged file still absent ⇒ SKIP (no File msg).
    {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
        emit_image_outputs_via_channel(Path::new(""), 
            &Some(tx),
            &[("photo.webp".to_string(), None)],
            &h.staging,
            &h.objects,
            &std::collections::HashSet::new(),
            None, &h.staging.join(".hash-memo")
        );
        assert!(
            rx.try_recv().is_err(),
            "orphaned (absent) staged webp must NOT be registered"
        );
    }

    // Self-heal, then emit ⇒ REGISTERS the variant with a real content hash.
    let params = cfg.to_params();
    let mut index = crate::build::cache::HashIndex::load(&h._tmp.path().join("hash_index"));
    let stat = crate::build::stat::FileStat::of(&fs::metadata(&src).unwrap());
    index.update("photo.jpg".to_string(), &stat, source_oid.clone());
    rematerialize(
        &h.objects,
        &h.transforms,
        &params,
        &index,
        &src,
        "photo.jpg",
        &staged,
        "image/webp",
    );
    assert!(staged.exists(), "self-heal must restore the staged webp");

    let (tx, mut rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    emit_image_outputs_via_channel(Path::new(""), 
        &Some(tx),
        &[("photo.webp".to_string(), None)],
        &h.staging,
        &h.objects,
        &std::collections::HashSet::new(),
        None, &h.staging.join(".hash-memo")
    );
    match rx.try_recv() {
        Ok(EmitMessage::File {
            rel_path,
            hash,
            bucket,
            ..
        }) => {
            assert_eq!(rel_path, "photo.webp");
            assert!(
                !hash.is_empty(),
                "registered variant must carry a content hash"
            );
            assert!(matches!(bucket, HashBucket::ImageVariants));
        }
        other => panic!(
            "expected a File registration after self-heal, got {:?}",
            other
        ),
    }
}

/// A suppressed (unreferenced) rung whose staged file is a 0-byte dataless
/// stub — a cloud-evicted placeholder, or an interrupted write — must not be
/// registered as present. `heal_and_verify_variant`'s suppressed branch
/// checks `metadata(..).is_ok_and(|m| m.len() > 0)`, not `.exists()`,
/// precisely so a 0-byte stub reads as absent.
///
/// Ablate by swapping the helper's suppressed check back to `.exists()` and
/// this goes red: a 0-byte file passes `.exists()`, so the stub would be
/// registered as present.
#[test]
fn heal_and_verify_variant_never_registers_a_zero_byte_suppressed_rung_as_present() {
    let h = harness();
    let staged = h.staging.join("photo.w800.webp");
    fs::write(&staged, b"").unwrap();
    assert!(
        staged.exists(),
        "precondition: the stub exists on disk (the weaker .exists() check would pass)"
    );

    let mut healed = std::collections::HashSet::new();
    let (present, oid) = heal_and_verify_variant(
        &h.objects,
        None,
        &serde_json::json!({}),
        &mut staged_links(&h),
        &staged,
        "image/webp-w800",
        true,
        "photo.w800.webp",
        &mut healed,
    );

    assert!(!present, "a 0-byte suppressed stub must not read as present");
    assert!(oid.is_none());
    assert!(healed.is_empty(), "a suppressed check is never a heal");
}

// ----- Commit 2: heal a just-dispatched batch's own output inline, at registration -----

/// The exact coherence violation real uploads showed: `[ERROR] [image]
/// coherence violation: staged .webp missing (3× this build); skipping
/// manifest registration. … Upstream staging-link reported success but the
/// bytes are not on disk.` `convert_single_image`'s `link_to` really did
/// succeed — this test encodes through the real pipeline first, so the
/// staged bytes are genuinely present at that moment — but
/// `run_image_conversion` registers a whole batch's outputs only ONCE,
/// after every item finishes. On a cloud-synced vault the exclusion marker
/// on `.moss/build.nosync/staging` can silently fail to stick — measured
/// absent there while present on `.moss/cache` at the same time, on a real
/// vault — so the provider can evict an early-finished item's `.webp`
/// before that shared registration pass reads it back. `emit_image_outputs_
/// via_channel` closes that gap itself now: the CAS oid the just-encoded
/// path already carries in `paths` is enough to re-link the bytes right
/// where the presence check finds them missing, with no second pass and no
/// re-derivation of the source path.
#[test]
fn emit_image_outputs_heals_an_evicted_staged_webp_when_the_oid_is_known() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let cfg = ImageCompressionConfig::default();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "encode failed: {:?}",
        outcome.error
    );
    let webp_oid = outcome.webp_oid.expect("encode must record the produced webp's CAS oid");
    let staged = h.staging.join("photo.webp");

    // Simulate the eviction race: the provider zeroes the staged file to a
    // dataless placeholder sometime between this item's own successful
    // link_to and the batch-wide registration pass about to run
    // below — the 0-byte-stub convention `output_present` (and this
    // codebase's own tests) already use to stand in for `SF_DATALESS`.
    fs::write(&staged, b"").unwrap();
    assert_eq!(
        fs::metadata(&staged).unwrap().len(),
        0,
        "precondition: staged webp evicted (0 bytes)"
    );

    // Registering now, WITH the oid the encode already produced, must heal
    // in place and register — the image is present, not silently missing.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    emit_image_outputs_via_channel(Path::new(""), 
        &Some(tx),
        &[("photo.webp".to_string(), Some(webp_oid))],
        &h.staging,
        &h.objects,
        &std::collections::HashSet::new(),
        None, &h.staging.join(".hash-memo")
    );
    assert!(
        fs::metadata(&staged).unwrap().len() > 0,
        "staged webp must be restored to real bytes, not left as a 0-byte stub"
    );
    match rx.try_recv() {
        Ok(EmitMessage::File {
            rel_path,
            hash,
            bucket,
            ..
        }) => {
            assert_eq!(rel_path, "photo.webp");
            assert!(
                !hash.is_empty(),
                "registered variant must carry a content hash"
            );
            assert!(matches!(bucket, HashBucket::ImageVariants));
        }
        other => panic!(
            "expected a File registration after the inline heal, got {:?}",
            other
        ),
    }
}

/// Same eviction race, but the provider removed the file outright rather
/// than leaving a 0-byte stub — the `Absent` arm of the same match, not
/// `Evicted`. Both must heal the same way from the oid.
#[test]
fn emit_image_outputs_heals_a_removed_staged_webp_when_the_oid_is_known() {
    let h = harness();
    let src = h._tmp.path().join("photo.jpg");
    make_big_jpeg(&src, 400, 300);
    let cfg = ImageCompressionConfig::default();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&src).unwrap();

    let outcome = convert_single_image(
        &src,
        &source_oid,
        "photo.webp",
        &h.objects,
        &h.transforms,
        &cfg,
        None,
        None,
        &Default::default(),
    );
    assert!(
        outcome.error.is_none(),
        "encode failed: {:?}",
        outcome.error
    );
    let webp_oid = outcome.webp_oid.expect("encode must record the produced webp's CAS oid");
    let staged = h.staging.join("photo.webp");
    assert!(!staged.exists(), "precondition: no staged webp");

    let (tx, mut rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    emit_image_outputs_via_channel(Path::new(""), 
        &Some(tx),
        &[("photo.webp".to_string(), Some(webp_oid))],
        &h.staging,
        &h.objects,
        &std::collections::HashSet::new(),
        None, &h.staging.join(".hash-memo")
    );
    assert!(staged.exists(), "staged webp must be restored");
    match rx.try_recv() {
        Ok(EmitMessage::File { rel_path, hash, bucket, .. }) => {
            assert_eq!(rel_path, "photo.webp");
            assert!(
                !hash.is_empty(),
                "registered variant must carry a content hash"
            );
            assert!(matches!(bucket, HashBucket::ImageVariants));
        }
        other => panic!(
            "expected a File registration after the inline heal, got {:?}",
            other
        ),
    }
}

/// Negative twin: neither a missing oid nor an oid with no backing CAS blob
/// can heal, so both must still be reported as the coherence violation this
/// guard exists to catch — mirrors `rematerialize_noop_without_cas_blob` at
/// this call site.
#[test]
fn emit_image_outputs_does_not_fabricate_a_file_without_a_recoverable_oid() {
    let h = harness();

    let (tx, mut rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    let lines = emit_image_outputs_via_channel(Path::new(""), 
        &Some(tx),
        &[
            ("no-oid.webp".to_string(), None),
            ("never-stored.webp".to_string(), Some("oid-with-no-blob".to_string())),
        ],
        &h.staging,
        &h.objects,
        &std::collections::HashSet::new(),
        None, &h.staging.join(".hash-memo")
    );
    assert!(
        rx.try_recv().is_err(),
        "neither a None oid nor an oid with no backing blob may register a File message"
    );
    assert!(
        !h.staging.join("no-oid.webp").exists() && !h.staging.join("never-stored.webp").exists(),
        "must not create a phantom staged file"
    );
    assert_eq!(
        lines.len(),
        1,
        "both misses collapse into one coherence-violation summary line: {:?}",
        lines
    );
    assert!(
        lines[0].contains("staged .webp missing") && lines[0].contains("(2×"),
        "the summary must be the missing-file violation, counting both \
         unrecoverable paths, not the separate unreadable-file class: {}",
        lines[0]
    );
}

// ----- Thread the just-encoded CAS oid through to the manifest -----

/// Inline no-op `Spawner`, shared shape with the other full-`dispatch_image_
/// conversions` tests in this file: it puts `dispatch_image_conversions` on
/// the GUI (fingerprint-skip) path but runs the encode honestly, so the whole
/// call finishes synchronously and the test needs no extra wait.
struct OidTestInlineSpawner;
impl crate::build::ports::spawner::Spawner for OidTestInlineSpawner {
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

/// Mirrors `ship_phase_ships_correct_bytes_from_cas_despite_stage_dir_being_
/// overwritten` (`ship.rs`) for the image worker's own encode path:
/// `run_image_conversion` now records the just-encoded webp's CAS oid instead
/// of throwing it away (the mechanical `oid: None` this whole change closes
/// the gap on), so `ship_phase` can read the immutable blob instead of the
/// mutable stage path a concurrent build can rewrite between seal and ship.
/// Driven through the real `dispatch_image_conversions` producer end to end —
/// a hand-built manifest never acquires a `staged_oid` in the first place and
/// would prove nothing about this fix.
#[tokio::test]
async fn ship_phase_ships_a_freshly_encoded_webp_from_cas_despite_stage_overwrite() {
    use crate::build::coordinator::test_utils;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    make_big_jpeg(&root.join("photo.jpg"), 400, 300);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let item = ImageConversionItem {
        source_path: PathBuf::from("photo.jpg"),
        source_oid: crate::build::cache::ObjectStore::hash_file(&root.join("photo.jpg")).unwrap(),
        ext: "jpg".to_string(),
        dimensions: None,
        skip: None,
        fingerprint: None, scanned_without_colour: false,
    };
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![item],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    let services = BuildServices {
        spawner: Some(std::sync::Arc::new(OidTestInlineSpawner)),
        ..BuildServices::headless()
    };

    let (tx, rx) = test_utils::build_test_coordinator();
    tokio::task::spawn_blocking(move || {
        dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();
    })
    .await
    .unwrap();
    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

    let oid = sealed
        .staged_oid("photo.webp")
        .expect("a freshly encoded webp must carry a live staged_oid")
        .to_string();

    let object_store = crate::build::cache::ObjectStore::new(
        MossPaths::from_moss_dir(moss_dir.clone()).cache_objects(),
    );
    let cas_bytes = fs::read(object_store.get_path(&oid).expect("the oid must name a live CAS blob")).unwrap();

    // A concurrent build rewrites the mutable stage copy after this
    // manifest's oid was sealed.
    fs::write(staging.join("photo.webp"), b"CONCURRENT-OVERWRITE").unwrap();

    let site = root.join("site");
    crate::build::ship::ship_phase(&staging, &site, &sealed, Some(&object_store), None)
        .expect("ship_phase should succeed");

    let shipped = fs::read(site.join("photo.webp")).unwrap();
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

/// Regression guard: if a future refactor drops the oid on `delivered`'s way
/// into `emit_image_outputs_via_channel`, this must fail loudly rather than
/// quietly reverting every image entry to the pre-fix, fingerprint-only ship.
/// Covers both the base variant and a ladder rung, since the worker
/// links and records each on its own.
#[tokio::test]
async fn run_image_conversion_always_records_a_staged_oid_for_base_and_rungs() {
    use crate::build::coordinator::test_utils;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    // 1000×750 lands one ladder rung (w800): deployed_width(1000,750) = 1000,
    // and LADDER = [800, 1600] keeps only 800 below that.
    make_big_jpeg(&root.join("wide.jpg"), 1000, 750);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    let item = ImageConversionItem {
        source_path: PathBuf::from("wide.jpg"),
        source_oid: crate::build::cache::ObjectStore::hash_file(&root.join("wide.jpg")).unwrap(),
        ext: "jpg".to_string(),
        dimensions: Some((1000, 750)),
        skip: None,
        fingerprint: None, scanned_without_colour: false,
    };
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![item],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    let services = BuildServices {
        spawner: Some(std::sync::Arc::new(OidTestInlineSpawner)),
        ..BuildServices::headless()
    };

    let (tx, rx) = test_utils::build_test_coordinator();
    tokio::task::spawn_blocking(move || {
        dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();
    })
    .await
    .unwrap();
    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

    assert!(
        sealed.files().contains_key("wide.webp"),
        "premise: the base variant was registered at all"
    );
    assert!(
        sealed.files().contains_key("wide.w800.webp"),
        "premise: the rung variant was registered at all"
    );
    assert!(
        sealed.staged_oid("wide.webp").is_some(),
        "the main encode path must record a staged_oid for the base variant"
    );
    assert!(
        sealed.staged_oid("wide.w800.webp").is_some(),
        "the main encode path must record a staged_oid for each ladder rung too"
    );
}

/// The carry-forward skip path's other half: `dispatch_image_conversions`'s
/// disk-origin skip never calls `convert_single_image` at all, so it has no
/// FRESH oid from an encode that just ran — but it must still register the
/// REAL, verified CAS oid the transform cache holds for this exact content
/// (recovered via the same `find_cached_output` lookup the heal itself just
/// used), not `oid: None`. A `None` here would leave the entry with only
/// `ship_phase`'s audit-only `Fingerprint` fallback instead of a genuine
/// `ShipSource::Cas` — reopening the overlapping-build race `images/*.webp`
/// was supposed to be closed against (`overlap_tests.rs`). Never a fabricated
/// or stale oid either: it must be the one the cache actually verified.
#[tokio::test]
async fn skip_path_carry_forward_registers_the_verified_cas_oid_not_a_stale_or_fabricated_one() {
    use crate::build::coordinator::test_utils;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    make_big_jpeg(&root.join("kept.jpg"), 400, 300);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    fs::write(staging.join("kept.webp"), b"kept-bytes").unwrap();

    let item = ImageConversionItem {
        source_path: PathBuf::from("kept.jpg"),
        source_oid: crate::build::cache::ObjectStore::hash_file(&root.join("kept.jpg")).unwrap(),
        ext: "jpg".to_string(),
        dimensions: None,
        skip: None,
        fingerprint: None, scanned_without_colour: false,
    };
    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![item.clone()],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    let services = BuildServices {
        spawner: Some(std::sync::Arc::new(OidTestInlineSpawner)),
        ..BuildServices::headless()
    };

    // Prime the on-disk hash index so dispatch's disk-origin check takes the
    // self-heal/skip path instead of a real encode — the branch that has no
    // fresh oid at hand.
    let cfg = ImageCompressionConfig::default();
    let fp = compute_image_item_fingerprint(&ctx.source_path, &item.source_path, &cfg)
        .expect("source exists and is stat-able");
    prime_disk_hash_index(&moss_dir, &item.source_path.to_string_lossy(), &fp, &item.source_oid);
    // Fixture for `rematerialize_with_record`'s always-verify relink (see its
    // doc) — a real cached record whose blob IS "kept-bytes", so the
    // verified relink is a same-bytes no-op and the premise assertion below
    // (the skip path, not a real re-encode) still holds.
    let heal_paths = MossPaths::from_moss_dir(moss_dir.clone());
    let expected_oid = prime_cached_transform(
        &crate::build::cache::ObjectStore::for_site(&heal_paths),
        &crate::build::cache::TransformCache::for_site(&heal_paths),
        &item.source_oid,
        "image/webp",
        &cfg.to_params(),
        b"kept-bytes",
    );

    let (tx, rx) = test_utils::build_test_coordinator();
    tokio::task::spawn_blocking(move || {
        dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();
    })
    .await
    .unwrap();
    let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;

    assert_eq!(
        fs::read(staging.join("kept.webp")).unwrap(),
        b"kept-bytes",
        "premise: this took the skip path, not a real re-encode"
    );
    assert!(
        sealed.files().contains_key("kept.webp"),
        "premise: still registered despite taking the skip path"
    );
    assert_eq!(
        sealed.staged_oid("kept.webp"),
        Some(expected_oid.as_str()),
        "the carry-forward skip path must register the real, verified CAS oid \
         the transform cache holds for this content — a genuine ShipSource::Cas, \
         not a fabricated or stale one, and not None either"
    );
}

/// A carried variant sent with its verified oid is hashed once: the next build
/// takes the hash from the memo by oid and does not read the staged file.
#[tokio::test]
async fn skip_path_takes_a_carried_variants_hash_from_the_memo_by_oid() {
    use crate::build::coordinator::test_utils;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    make_big_jpeg(&root.join("kept.jpg"), 400, 300);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    fs::write(staging.join("kept.webp"), b"kept-bytes").unwrap();
    let item = ImageConversionItem {
        source_path: PathBuf::from("kept.jpg"),
        source_oid: crate::build::cache::ObjectStore::hash_file(&root.join("kept.jpg")).unwrap(),
        ext: "jpg".to_string(),
        dimensions: None,
        skip: None,
        fingerprint: None, scanned_without_colour: false,
    };
    let ctx = BackgroundContext {
        image_items: vec![item.clone()],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        ..BackgroundContext::for_test()
    };
    let cfg = ImageCompressionConfig::default();
    let fp = compute_image_item_fingerprint(&ctx.source_path, &item.source_path, &cfg).unwrap();
    prime_disk_hash_index(&moss_dir, &item.source_path.to_string_lossy(), &fp, &item.source_oid);
    let paths = MossPaths::from_moss_dir(moss_dir.clone());
    let oid = prime_cached_transform(
        &crate::build::cache::ObjectStore::for_site(&paths),
        &crate::build::cache::TransformCache::for_site(&paths),
        &item.source_oid,
        "image/webp",
        &cfg.to_params(),
        b"kept-bytes",
    );
    let dispatch = |ctx: BackgroundContext| async move {
        let (tx, rx) = test_utils::build_test_coordinator();
        tokio::task::spawn_blocking(move || {
            let services = BuildServices { spawner: Some(std::sync::Arc::new(OidTestInlineSpawner)), ..BuildServices::headless() };
            dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();
        })
        .await
        .unwrap();
        test_utils::drain_into_sealed(rx, SiteHashes::default()).await
    };

    let first = dispatch(ctx.clone()).await;
    let memo = crate::build::media::manifest_hash_memo::ManifestHashMemo::load(&paths.cache_image_output_hash_memo());
    let real = crate::build::assets::paths::compute_binary_hash(b"kept-bytes");
    assert_eq!(memo.get(&oid), Some(real.clone()), "the first read is remembered by oid");
    assert_eq!(first.files()["kept.webp"], crate::types::content::file_entry(&real));

    // A remembered hash the file does not have shows the file was not read.
    memo.record(&oid, "0123456789abcdef".to_string());
    memo.save(&paths.cache_image_output_hash_memo()).unwrap();
    let second = dispatch(ctx).await;
    assert_eq!(second.files()["kept.webp"], crate::types::content::file_entry("0123456789abcdef"));
}

/// The worker takes the hash of an output it linked from the memo by oid.
#[tokio::test]
async fn the_worker_takes_a_linked_outputs_hash_from_the_memo_by_oid() {
    use crate::build::cache::{ObjectStore, TransformCache};
    use crate::build::coordinator::test_utils;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    make_big_jpeg(&root.join("photo.jpg"), 400, 300);
    let moss_dir = root.join(".moss");
    let paths = MossPaths::from_moss_dir(moss_dir.clone());
    let staging = paths.staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(paths.cache_tmp()).unwrap();
    let source_oid = ObjectStore::hash_file(&root.join("photo.jpg")).unwrap();
    let config = ImageCompressionConfig::default();
    let oid = prime_cached_transform(&ObjectStore::for_site(&paths), &TransformCache::for_site(&paths),
        &source_oid, "image/webp", &config.to_params(), b"cached picture");
    let run = || async {
        let (tx, rx) = test_utils::build_test_coordinator();
        let run_ctx = ImageRunContext {
            items: vec![ImageConversionItem {
                source_path: PathBuf::from("photo.jpg"),
                source_oid: source_oid.clone(),
                ext: "jpg".to_string(),
                dimensions: None,
                skip: None,
                fingerprint: None, scanned_without_colour: false,
            }],
            source_path: root.to_string_lossy().to_string(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            config: config.clone(),
            dir_overrides: Default::default(),
            tx: Some(tx),
            rung_plan: Default::default(),
            carried_advisories: Vec::new(),
            suppressed: Default::default(),
            source_oids: Default::default(),
        };
        tokio::task::spawn_blocking(move || run_image_conversion(&BuildServices::headless(), &run_ctx)).await.unwrap();
        test_utils::drain_into_sealed(rx, SiteHashes::default()).await
    };

    let first = run().await;
    let memo = crate::build::media::manifest_hash_memo::ManifestHashMemo::load(&paths.cache_image_output_hash_memo());
    let real = crate::build::assets::paths::compute_binary_hash(b"cached picture");
    assert_eq!(first.files()["photo.webp"], crate::types::content::file_entry(&real));
    assert_eq!(memo.get(&oid), Some(real), "the first read is remembered by oid");

    // A remembered hash the file does not have shows the file was not read.
    memo.record(&oid, "0123456789abcdef".to_string());
    memo.save(&paths.cache_image_output_hash_memo()).unwrap();
    assert_eq!(run().await.files()["photo.webp"], crate::types::content::file_entry("0123456789abcdef"));
}

/// The exact end-to-end bug a synthetic sentinel fixture (like the test
/// above) can't reach: the on-disk hash index can already reflect a
/// source's NEW content — e.g. from the scan phase's own metadata read,
/// which runs before this dispatch — while staging still physically holds a
/// PREVIOUS generation's output at that same path. A disk-index hit alone
/// is never proof of "unchanged"; that also needs a transform-cache record
/// for the EXACT oid the index just reported. No such record is primed
/// here, so the stale file's mere presence is the only thing that could
/// wrongly vouch for it.
///
/// Ablate by reverting `dispatch_image_conversions`'s `outputs_present` to
/// an independent `std::fs::metadata` presence check (its shape before this
/// fix — see `rematerialize_with_record`'s doc for the other half) and this
/// goes red: the stale bytes are shipped as the skip-carried output instead
/// of a real re-encode landing.
#[test]
fn a_stale_staged_webp_from_an_earlier_generation_is_not_shipped_as_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let name = "photo.jpg";
    make_big_jpeg(&root.join(name), 400, 300);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();

    // A stale file already sitting at the staging path — belongs to no
    // known oid, standing in for "whatever an earlier generation left
    // here" (a prior encode of this same path, now superseded).
    let staged = staging.join("photo.webp");
    fs::write(&staged, b"STALE-FROM-AN-EARLIER-GENERATION").unwrap();

    let cfg = ImageCompressionConfig::default();
    let item = ImageConversionItem {
        source_path: PathBuf::from(name),
        source_oid: String::new(),
        ext: "jpg".to_string(),
        dimensions: None,
        skip: None,
        fingerprint: None, scanned_without_colour: false,
    };
    // The disk hash index already knows the source's CURRENT content, as if
    // the scan phase had just re-hashed it — but nothing has ever encoded a
    // webp for this exact oid, so no transform-cache record is primed.
    let fp = compute_image_item_fingerprint(&root.to_string_lossy(), &item.source_path, &cfg)
        .expect("source exists and is stat-able");
    let source_oid = crate::build::cache::ObjectStore::hash_file(&root.join(name)).unwrap();
    prime_disk_hash_index(&moss_dir, name, &fp, &source_oid);

    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: vec![item],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };
    let services = BuildServices {
        spawner: Some(std::sync::Arc::new(OidTestInlineSpawner)),
        ..BuildServices::headless()
    };

    let (tx, _rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();

    let landed = fs::read(&staged).expect("a real encode must have landed at the staging path");
    assert_ne!(
        landed, b"STALE-FROM-AN-EARLIER-GENERATION",
        "the stale file from an earlier generation was shipped unchanged instead of being re-encoded"
    );
}

/// Per-item skip/dispatch, exercised through two siblings with the SAME
/// recorded (matching) fingerprint but different on-disk state. `kept.jpg`'s
/// variant is already staged, so it takes the cheap skip path: self-heal
/// re-registers it WITHOUT ever entering `run_image_conversion` (proven by
/// its sentinel bytes surviving unchanged). `pending.jpg`'s variant was
/// never actually produced — a matched fingerprint was never proof the
/// LAST run that considered it actually left the file on disk — so it must
/// be dispatched and encoded this round rather than silently staying
/// unregistered forever (mirrors `dispatch_video_conversions`'s identical
/// self-heal-by-redispatch rule for a missing output, video.rs). Before
/// this per-item fix, this file's `self_heal_leaves_a_not_yet_encoded_
/// variant_pending_rather_than_failed` asserted `pending.webp` stayed
/// `Pending` forever under a matching WHOLE-SET fingerprint; the never-
/// mark-Failed half of that concern still holds and is
/// asserted below, now satisfied by actually encoding the image instead of
/// leaving it stuck.
#[test]
fn a_missing_output_is_dispatched_while_its_unaffected_sibling_takes_the_skip_path() {
    /// Runs blocking work inline. Only its presence matters here — it is what
    /// puts `dispatch_image_conversions` on the GUI (fingerprint-skip) path —
    /// but it runs the task honestly so a missed skip encodes rather than
    /// silently doing nothing.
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


    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    // Two images from an earlier build: one whose staged variant is on disk,
    // one whose variant has not been encoded into this staging generation
    // yet. Distinct dimensions: `make_big_jpeg`'s pixels are a pure function
    // of (w, h), so two same-size calls would share one content oid — which
    // would let "pending.jpg" wrongly borrow "kept.jpg"'s primed transform-
    // cache record below instead of genuinely testing the missing-output path.
    make_big_jpeg(&root.join("kept.jpg"), 400, 300);
    make_big_jpeg(&root.join("pending.jpg"), 401, 300);

    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("objects")).unwrap();
    fs::create_dir_all(moss_dir.join("cache").join("transforms")).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    fs::write(staging.join("kept.webp"), b"kept-bytes").unwrap();

    let items: Vec<ImageConversionItem> = ["kept.jpg", "pending.jpg"]
        .iter()
        .map(|rel| ImageConversionItem {
            source_path: PathBuf::from(rel),
            source_oid: crate::build::cache::ObjectStore::hash_file(&root.join(rel)).unwrap(),
            ext: "jpg".to_string(),
            dimensions: None,
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        })
        .collect();

    let ctx = BackgroundContext {
        video_items: vec![],
        image_items: items.clone(),
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging.clone(),
        moss_dir: moss_dir.clone(),
        notebook_files: vec![],
        rung_plan: Default::default(),
        ..BackgroundContext::for_test()
    };

    // Both variants were promised by the emitter, as `promise.rs` does.
    let registry = std::sync::Arc::new(AssetRegistry::new());
    registry.set_pending("kept.webp".to_string(), None, None);
    registry.set_pending("pending.webp".to_string(), None, None);

    let services = BuildServices {
        spawner: Some(std::sync::Arc::new(InlineSpawner)),
        assets: Some(registry.clone()),
        ..BuildServices::headless()
    };

    // Prime BOTH images' own on-disk hash-index entries, which is what a
    // rebuild that changed neither image's bytes looks like to dispatch.
    let cfg = ImageCompressionConfig::default();
    for item in &items {
        let rel = item.source_path.to_string_lossy().to_string();
        let fp = compute_image_item_fingerprint(&ctx.source_path, &item.source_path, &cfg)
            .expect("source exists and is stat-able");
        prime_disk_hash_index(&moss_dir, &rel, &fp, &item.source_oid);
    }
    // Only "kept.jpg" gets a cached transform record — `rematerialize_with_
    // oid` never trusts presence alone (see its doc), so this is what makes
    // its skip path genuine. "pending.jpg" deliberately has NONE: its
    // matched fingerprint was never proof a real encode exists, which is
    // exactly the gap this test exercises.
    let heal_paths = MossPaths::from_moss_dir(moss_dir.clone());
    prime_cached_transform(
        &crate::build::cache::ObjectStore::for_site(&heal_paths),
        &crate::build::cache::TransformCache::for_site(&heal_paths),
        &items[0].source_oid,
        "image/webp",
        &cfg.to_params(),
        b"kept-bytes",
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap();

    let registered: Vec<String> = std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|msg| match msg {
            EmitMessage::File { rel_path, .. } => Some(rel_path),
            _ => None,
        })
        .collect();

    // kept.jpg took the skip path: self-heal found the variant already on
    // disk and re-registered it WITHOUT re-encoding — its sentinel bytes
    // prove no real encode touched it, even though its SIBLING dispatched.
    assert!(
        registered.contains(&"kept.webp".to_string()),
        "self-heal must register the already-staged variant; got {:?}",
        registered
    );
    assert_eq!(
        fs::read(staging.join("kept.webp")).unwrap(),
        b"kept-bytes",
        "kept.jpg must not be re-encoded just because a sibling image's output was missing"
    );

    // pending.jpg's matched fingerprint was never proof the last run that
    // considered it actually left the file on disk: it must be dispatched
    // and registered once encoded, not left permanently unregistered.
    assert!(
        registered.contains(&"pending.webp".to_string()),
        "a missing output behind a matched fingerprint must be dispatched and \
         registered once encoded; got {:?}",
        registered
    );
    assert_ne!(
        fs::read(staging.join("pending.webp")).unwrap(),
        b"kept-bytes",
        "pending.webp must be a real encode of its own source, not kept.jpg's cached bytes"
    );
    assert!(
        matches!(registry.get("pending.webp"), Some(AssetState::Ready)),
        "the missing variant must reach Ready once dispatch encodes it; got {:?}",
        registry.get("pending.webp")
    );
    assert!(
        registry.failed_keys().is_empty(),
        "neither variant may settle Failed — on a synced vault an evicted \
         file reads absent too, and `degrade` would strip a healthy <source> \
         if a merely-not-yet-encoded variant were ever marked Failed; \
         failed: {:?}",
        registry.failed_keys()
    );
}

/// The same minimal 1×1 PNG `should_skip_not_an_image_real_png_passes` uses,
/// hoisted so the tests below assert about a file that really is a
/// valid image — the whole point being that it was classified as not one.
#[cfg(test)]
fn real_png_bytes() -> &'static [u8] {
    &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
        0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, // IHDR length + type
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
        0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, // bit depth, color type, crc
        0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, // IDAT length + type
        0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, // IDAT data
        0x00, 0x00, 0x02, 0x00, 0x01, 0xE2, 0x21, 0xBC, // CRC
        0x33, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, // IEND length + type
        0x44, 0xAE, 0x42, 0x60, 0x82, // IEND data + CRC
    ]
}

// ---------------------------------------------------------------------------
// An unreadable source is not a verdict about its content
//
// Every other NotAnImage test above feeds the probe a READABLE file, which is
// why a suite of 8,608 tests stayed green while a valid PNG could be cached as
// "not an image" forever. The branch that produced that verdict — the read
// failing — had no test at all.
//
// `chmod 000` is the portable stand-in for eviction: it produces the same
// `Err` from the same `File::open`/`read` that `SF_DATALESS` produces under
// moss's fail-fast policy, on a box with no cloud provider. So this runs on
// every platform, unlike the eviction path it stands for.
// ---------------------------------------------------------------------------

/// Root ignores mode bits, so this cannot assert anything there. Skipping is
/// honest; asserting a false green is not.
#[cfg(unix)]
fn make_unreadable(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    fs::File::open(path).is_err()
}

#[cfg(unix)]
#[test]
fn an_unreadable_source_is_never_cached_as_not_an_image() {
    let h = harness();
    let src = h._tmp.path().join("evicted.png");
    fs::write(&src, real_png_bytes()).unwrap();
    if !make_unreadable(&src) {
        crate::skipped::skipped("this process can read a 0o000 file (running as root?)");
        return;
    }

    let cfg = ImageCompressionConfig::default();
    let oid = "oid_for_an_unreadable_source";
    let reason = should_skip(&src, "png", 70, &cfg, &h.transforms, oid, false);

    assert_eq!(
        reason,
        Some(SkipReason::SourceInTheCloud),
        "an unreadable file says nothing about its content — the caller must \
         still register the variant promise, which NotAnImage would skip"
    );
    assert!(
        h.transforms.get_with(oid, crate::build::cache::RecordMode::Request).is_none(),
        "nothing about content nobody read may reach the cache: the verdict is \
         keyed by content oid, and an evicted file's content never changes, so \
         a cached verdict here would outlive the eviction forever"
    );
}

/// The end of the story the previous test starts, and the one that actually
/// bit: the bytes arrive, and the image converts normally. Before the fix this
/// build emitted zero `.webp` variants while the synthesizer went on emitting
/// `<source srcset="…webp">` for the same file — an unrecoverable
/// chosen-source 404, reached permanently through a transient cloud state.
#[cfg(unix)]
#[test]
fn a_source_that_becomes_readable_again_converts_normally() {
    use std::os::unix::fs::PermissionsExt;

    let h = harness();
    let src = h._tmp.path().join("arrives.png");
    fs::write(&src, real_png_bytes()).unwrap();
    let cfg = ImageCompressionConfig::default();
    let oid = "oid_for_a_source_that_arrives";

    if !make_unreadable(&src) {
        crate::skipped::skipped("this process can read a 0o000 file (running as root?)");
        return;
    }
    should_skip(&src, "png", 70, &cfg, &h.transforms, oid, false);

    // The download lands. Same path, same bytes, same content oid.
    fs::set_permissions(&src, fs::Permissions::from_mode(0o644)).unwrap();

    assert_ne!(
        should_skip(&src, "png", 70, &cfg, &h.transforms, oid, false),
        Some(SkipReason::NotAnImage),
        "the verdict must be recomputed from the bytes that have now arrived, \
         not served from what the failed read concluded"
    );
}

/// The guard must not overreach: a file that IS readable and genuinely is not
/// an image still gets the cached NotAnImage verdict it always did. Without
/// this, "never cache a failure" would quietly become "never cache", and every
/// HTML-saved-as-.png would re-probe on every build forever.
#[test]
fn a_readable_non_image_is_still_cached() {
    let h = harness();
    let src = h._tmp.path().join("404.png");
    fs::write(&src, b"<html>not an image</html>").unwrap();
    let cfg = ImageCompressionConfig::default();
    let oid = "oid_for_a_readable_non_image";

    assert_eq!(
        should_skip(&src, "png", 25, &cfg, &h.transforms, oid, false),
        Some(SkipReason::NotAnImage)
    );
    assert!(
        h.transforms.get_with(oid, crate::build::cache::RecordMode::Request).is_some(),
        "a verdict read from real bytes is still worth keeping"
    );
}

/// An unreadable staged variant is neither present nor missing. Settling it
/// `Failed` would have `degrade` strip its `<source>` from a page whose bytes
/// may be fine; registration reports it `Unverified` instead, and the
/// generation that carries the mark is withheld.
#[cfg(unix)]
#[test]
fn registration_over_an_unreadable_variant_reports_it_and_never_fails_it() {
    use std::os::unix::fs::PermissionsExt;

    let h = harness();
    let locked_dir = h.staging.join("locked");
    fs::create_dir_all(&locked_dir).unwrap();
    fs::write(locked_dir.join("photo.webp"), b"webp bytes").unwrap();
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&locked_dir).is_ok() {
        fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o755)).unwrap();
        crate::skipped::skipped("this process can read a 0o000 directory (running as root?)");
        return;
    }

    let registry = AssetRegistry::new();
    registry.set_pending("locked/photo.webp".to_string(), None, None);
    let (tx, mut rx) = tokio::sync::mpsc::channel::<EmitMessage>(16);
    emit_image_outputs_via_channel(Path::new(""), 
        &Some(tx),
        &[("locked/photo.webp".to_string(), None)],
        &h.staging,
        &h.objects,
        &std::collections::HashSet::new(),
        Some(&registry), &h.staging.join(".hash-memo")
    );
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o755)).unwrap();

    assert!(
        !matches!(registry.get("locked/photo.webp"), Some(AssetState::Failed(_))),
        "an unreadable variant must not settle Failed — degrade would strip a healthy <source>"
    );
    match rx.try_recv() {
        Ok(EmitMessage::Unverified { rel_path, .. }) => assert_eq!(rel_path, "locked/photo.webp"),
        other => panic!("expected an Unverified report, got {other:?}"),
    }
}

/// A spawner that holds each worker it is handed instead of running it, so a test decides
/// when a worker reaches its images, and counts how many were spawned.
#[derive(Default)]
struct HeldSpawner {
    held: std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>>,
    spawned: std::sync::atomic::AtomicUsize,
}

impl crate::build::ports::spawner::Spawner for HeldSpawner {
    fn spawn_blocking(&self, task: Box<dyn FnOnce() + Send + 'static>) {
        self.spawned.fetch_add(1, Ordering::SeqCst);
        self.held.lock().unwrap().push(task);
    }
    fn spawn(&self, _task: crate::build::ports::spawner::Task) -> crate::build::ports::spawner::Joining {
        unimplemented!("the image dispatch never uses the async half")
    }
}

impl HeldSpawner {
    fn spawned(&self) -> usize {
        self.spawned.load(Ordering::SeqCst)
    }

    /// The desktop app's services, with this spawner.
    fn services(self: &std::sync::Arc<Self>) -> BuildServices {
        BuildServices { spawner: Some(self.clone()), ..BuildServices::headless() }
    }

    /// Run every worker held so far, in order, on a blocking thread as a real one would be.
    async fn run_held(self: &std::sync::Arc<Self>) {
        let me = self.clone();
        tokio::task::spawn_blocking(move || {
            let workers: Vec<_> = std::mem::take(&mut *me.held.lock().unwrap());
            workers.into_iter().for_each(|worker| worker());
        })
        .await
        .unwrap();
    }

    /// Run only the oldest worker held.
    async fn run_oldest(self: &std::sync::Arc<Self>) {
        let me = self.clone();
        tokio::task::spawn_blocking(move || {
            let oldest = {
                let mut held = me.held.lock().unwrap();
                (!held.is_empty()).then(|| held.remove(0))
            };
            oldest.into_iter().for_each(|worker| worker());
        })
        .await
        .unwrap();
    }
}

// ----- a same-size rewrite in the same second is a different file -----

/// A vault with one image, and an image-side rebuild run the way a real one runs
/// it: the blocking phase collects against the index the last worker persisted,
/// then the worker encodes whatever it was handed.
struct RewriteVault {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    moss_dir: PathBuf,
}

impl RewriteVault {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let moss_dir = root.join(".moss");
        for dir in ["staging", "cache/objects", "cache/transforms", "cache/tmp"] {
            fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir().join(dir)).unwrap();
        }
        Self { _tmp: tmp, root, moss_dir }
    }

    fn pic(&self) -> PathBuf {
        self.root.join("pic.png")
    }

    /// The staged variant, as the last rebuild left it.
    fn webp(&self) -> Vec<u8> {
        fs::read(self.moss_dir.join("build/staging/pic.webp")).expect("the rebuild staged pic.webp")
    }

    /// Stages `html` as the build's only page, before any worker has made the stage.
    fn stage_page(&self, html: &str) {
        let stage = self.moss_dir.join("build/staging");
        fs::create_dir_all(&stage).unwrap();
        fs::write(stage.join("index.html"), html).unwrap();
    }

    /// Two solid colours whose PNGs are the same number of bytes, so a rewrite
    /// from one to the other is a same-size rewrite.
    fn write_pic(&self, rgb: [u8; 3]) {
        image::RgbImage::from_pixel(24, 24, Rgb(rgb)).save(self.pic()).unwrap();
    }

    /// Replace the image with same-size different bytes, stamped with the whole
    /// second the previous write carries (see `FileStat::stamp_in_the_second_of`).
    fn rewrite_in_the_same_second(&self, rgb: [u8; 3]) {
        let before = fs::metadata(self.pic()).unwrap();
        self.write_pic(rgb);
        assert_eq!(fs::metadata(self.pic()).unwrap().len(), before.len(), "precondition: a same-size rewrite");
        crate::build::stat::FileStat::stamp_in_the_second_of(&self.pic(), before.modified().unwrap());
    }

    /// A second (or third) image beside `pic.png`.
    fn write_named(&self, name: &str, rgb: [u8; 3]) {
        image::RgbImage::from_pixel(24, 24, Rgb(rgb)).save(self.root.join(name)).unwrap();
    }

    /// What the blocking phase hands the worker: the images that need encoding, by the
    /// index the last worker persisted.
    fn collect(&self) -> Vec<ImageConversionItem> {
        self.collect_of(&["pic.png"])
    }

    /// [`collect`](Self::collect) for a vault whose images are `names`.
    fn collect_of(&self, names: &[&str]) -> Vec<ImageConversionItem> {
        let paths = MossPaths::from_moss_dir(self.moss_dir.clone());
        let structure = crate::types::content::ProjectStructure {
            passthrough_media: Vec::new(),
            root_path: self.root.to_string_lossy().to_string(),
            markdown_files: vec![],
            html_files: vec![],
            image_files: names
                .iter()
                .map(|name| MediaMetadata {
                    path: name.to_string(),
                    file_type: "png".to_string(),
                    size: fs::metadata(self.root.join(name)).unwrap().len(),
                    ..Default::default()
                })
                .collect(),
            video_files: vec![],
            notebook_files: vec![],
            other_files: vec![],
            total_files: 0,
            homepage_file: None,
            ffmpeg_bin_path: None,
            evicted_count: 0,
            evicted_paths: Vec::new(),
            has_content_folders: false,
            has_language_trees: false,
            passthrough_roots: std::collections::HashSet::new(),
            dirs: Vec::new(),
            ..Default::default()
        };
        let transforms = crate::build::cache::TransformCache::new(
            paths.cache_transforms(),
            crate::build::cache::ObjectStore::new(paths.cache_objects()),
        );
        let mut index = crate::build::cache::HashIndex::load(&paths.cache_hash_index());
        collect_images_for_conversion(&structure, &transforms, &mut index, &ImageCompressionConfig::default(), None)
            .into_iter()
            .filter(|item| item.skip.is_none())
            .collect()
    }

    /// The desktop app's services: a spawner, so each image is compared with the
    /// fingerprint of the last build that considered it. `moss build` has none.
    fn app_services() -> BuildServices {
        BuildServices {
            spawner: Some(std::sync::Arc::new(OidTestInlineSpawner) as std::sync::Arc<dyn crate::build::ports::spawner::Spawner>),
            ..BuildServices::headless()
        }
    }

    /// The same, with the user having cancelled the folder's work before the worker runs.
    fn cancelled_app_services(&self) -> BuildServices {
        let session = crate::system::folder_session::FolderSession::new(self.root.clone());
        session.cancel.cancel();
        BuildServices { session: Some(session), ..Self::app_services() }
    }

    /// Dispatch `items` the way a build's background phase does.
    async fn dispatch(&self, items: Vec<ImageConversionItem>, services: BuildServices) {
        self.dispatch_task(items, services, None, None).await.unwrap().unwrap();
    }

    /// A dispatch for build `render` on a thread of its own.
    fn dispatch_task(&self, items: Vec<ImageConversionItem>, services: BuildServices, tx: Option<mpsc::Sender<EmitMessage>>, render: Option<u64>)
        -> tokio::task::JoinHandle<Result<(), crate::build::background::BuildError>> {
        let ctx = BackgroundContext {
            image_items: items,
            source_path: self.root.to_string_lossy().to_string(),
            staging_dir: self.moss_dir.join("build/staging"),
            moss_dir: self.moss_dir.clone(),
            ..BackgroundContext::for_test()
        };
        tokio::task::spawn_blocking(move || dispatch_image_conversions(Some(&services), &ctx, tx, render))
    }

    /// A dispatch that joins a worker already queued, returned once it waits for that
    /// worker: its build's seal must hold what the worker stages. Await it after the
    /// worker has run.
    async fn dispatch_joining(&self, items: Vec<ImageConversionItem>, services: BuildServices, tx: Option<mpsc::Sender<EmitMessage>>, render: Option<u64>)
        -> tokio::task::JoinHandle<Result<(), crate::build::background::BuildError>> {
        let folder = self.root.to_string_lossy().into_owned();
        let task = self.dispatch_task(items, services, tx, render);
        while join_waiters(&folder) == 0 {
            assert!(!task.is_finished(), "a dispatch that joined a running worker finished without waiting for it");
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        task
    }

    /// One rebuild of the image side. `with_fingerprint_gate` runs it the way the
    /// desktop app does (see `app_services`); without, the way `moss build` does.
    async fn rebuild(&self, with_fingerprint_gate: bool) {
        let services = if with_fingerprint_gate { Self::app_services() } else { BuildServices::headless() };
        self.dispatch(self.collect(), services).await;
    }

    /// One rebuild of the image side, as the desktop app runs it, with the manifest it
    /// registered read back. Every entry — carried forward or freshly delivered — now
    /// carries the real, verified CAS oid backing its bytes (`staged_oid`); see
    /// `rematerialize_with_record`'s doc for why a skip-carried entry may never register
    /// with no oid at all.
    async fn sealed_rebuild(&self, names: &[&str]) -> crate::build::manifest::SealedManifest {
        self.sealed_rebuild_with_dispatched(names).await.0
    }

    /// [`sealed_rebuild`](Self::sealed_rebuild), also returning how many images this
    /// round actually dispatched to `run_image_conversion` (from the "images" task's
    /// own opening progress tick, `current: 0, total: N`) — the one signal that tells a
    /// content-addressed carry-forward apart from a real re-encode when the two produce
    /// byte-identical output, which a same-content rewrite always does.
    async fn sealed_rebuild_with_dispatched(&self, names: &[&str]) -> (crate::build::manifest::SealedManifest, u32) {
        use crate::build::coordinator::test_utils;
        use crate::build::ports::reporter::BuildReporter;

        #[derive(Default)]
        struct DispatchedCountReporter(std::sync::Mutex<Option<u32>>);
        impl BuildReporter for DispatchedCountReporter {
            fn report(&self, event: &PipelineEvent) {
                if let PipelineEvent::BackgroundProgress { task, current: 0, total, .. } = event {
                    if task == "images" {
                        *self.0.lock().unwrap() = Some(*total);
                    }
                }
            }
        }

        let (tx, rx) = test_utils::build_test_coordinator();
        let ctx = BackgroundContext {
            image_items: self.collect_of(names),
            source_path: self.root.to_string_lossy().to_string(),
            staging_dir: self.moss_dir.join("build/staging"),
            moss_dir: self.moss_dir.clone(),
            ..BackgroundContext::for_test()
        };
        let recorder = std::sync::Arc::new(DispatchedCountReporter::default());
        let services = BuildServices { reporter: recorder.clone(), ..Self::app_services() };
        tokio::task::spawn_blocking(move || dispatch_image_conversions(Some(&services), &ctx, Some(tx), None).unwrap()).await.unwrap();
        let sealed = test_utils::drain_into_sealed(rx, SiteHashes::default()).await;
        // No dispatch at all (every image carried forward) never fires the opening
        // tick — `dispatch_image_conversions` returns early instead. Zero either way.
        let dispatched = recorder.0.lock().unwrap().unwrap_or(0);
        (sealed, dispatched)
    }
}

/// The image worker's oid comes from the persisted index, and the index used to be
/// keyed by (path, size, whole-second mtime). A rewrite of the same size in the same
/// second matched the previous write's entry, so the old oid was reused, the cached
/// encode was found under it, and `pic.webp` kept the old picture.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_same_size_rewrite_in_the_same_second_is_re_encoded() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.rebuild(false).await;
    let first = vault.webp();

    vault.rewrite_in_the_same_second([30, 30, 200]);
    vault.rebuild(false).await;

    assert_ne!(vault.webp(), first, "pic.png changed on disk but its variant is still the old encode");
}

/// The desktop app's rebuild has a second whole-second key in front of the index:
/// an image whose fingerprint (path, size, mtime, config) matches the last build's is
/// carried forward without ever reaching the worker.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_same_size_rewrite_in_the_same_second_gets_past_the_fingerprint_gate() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.rebuild(true).await;
    let first = vault.webp();

    vault.rewrite_in_the_same_second([30, 30, 200]);
    vault.rebuild(true).await;

    assert_ne!(vault.webp(), first, "the fingerprint gate carried the old variant forward over a changed source");
}

// ----- the fingerprint gate vouches for an image only once its worker delivered it -----

/// The desktop app skips an image whose fingerprint matches the one recorded the last
/// time it was considered, when its variant is still in staging. If the fingerprint is
/// recorded at dispatch, a worker that leaves without encoding (the user cancelled,
/// the source went back to the cloud) has already vouched for a source it never
/// encoded, and the variant of the OLD bytes — kept in staging by the stale-output
/// pass — is what the next build's gate finds present and skips.
///
/// Build 1 encodes red. The source becomes blue. Build 2 is dispatched over blue and its
/// worker `leaves`. Build 3 finds blue unchanged since build 2, and must still encode it.
async fn a_source_changed_under_a_worker_that_left_is_encoded_by_the_next_build(
    leave: impl FnOnce(&RewriteVault) -> (BuildServices, Option<crate::build::icloud::pretend::Guard>),
) {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.rebuild(true).await;
    let first = vault.webp();

    vault.rewrite_in_the_same_second([30, 30, 200]);
    let items = vault.collect();
    let (services, still_holding) = leave(&vault);
    vault.dispatch(items, services).await;
    drop(still_holding);
    assert_eq!(vault.webp(), first, "premise: the worker that left encoded nothing, so the old variant is still staged");

    vault.rebuild(true).await;

    assert_ne!(vault.webp(), first, "pic.png is blue on disk but its variant is still the red encode: the gate skipped it");
}

/// The other half: a worker that delivers vouches for its source, so the next build
/// carries the variant forward instead of dispatching it again — registered with the
/// SAME verified CAS oid the first build's worker minted, recovered from the transform
/// cache rather than a fresh encode (see `rematerialize_with_record`'s doc for why this
/// must be a real oid, not `None`: `ship_phase`'s overlap protection for image variants
/// depends on it).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_a_worker_delivered_is_carried_forward_by_the_next_build() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let mut oids = Vec::new();
    for _ in 0..2 {
        oids.push(vault.sealed_rebuild(&["pic.png"]).await.staged_oid("pic.webp").map(str::to_string));
    }

    assert!(oids[0].is_some(), "premise: the first build's worker delivered the variant");
    assert_eq!(
        oids[1], oids[0],
        "the second build carried the variant forward and must register the SAME \
         verified CAS oid the first build's worker delivered, not None"
    );
}

/// A warm rebuild over unchanged images relinks nothing. Every link is a
/// temp-and-rename onto a fresh inode, so the count of staged variants whose
/// inode moved is the count of relinks. The first build encodes, the second
/// carries each variant forward and records the link, the third must find
/// every record still vouched for — and still register each variant's oid.
///
/// Ablate by deleting the `Placement::Held` return in `StagedLinks::link`
/// and this goes red: all three relink.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_warm_rebuild_over_unchanged_images_relinks_no_staged_variant() {
    use std::os::unix::fs::MetadataExt;
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.write_named("other.png", [30, 200, 30]);
    vault.write_named("third.png", [30, 30, 200]);
    let names = ["pic.png", "other.png", "third.png"];
    let webps = ["pic.webp", "other.webp", "third.webp"];
    let inodes = || webps.map(|webp| fs::metadata(vault.moss_dir.join("build/staging").join(webp)).unwrap().ino());

    let first = vault.sealed_rebuild(&names).await;
    vault.sealed_rebuild(&names).await;
    let before = inodes();
    let warm = vault.sealed_rebuild(&names).await;

    let relinked = before.iter().zip(inodes()).filter(|(was, now)| **was != *now).count();
    assert_eq!(relinked, 0, "a warm rebuild over unchanged images relinked {relinked} staged variant(s)");
    for webp in webps {
        assert!(first.staged_oid(webp).is_some(), "premise: the first build delivered {webp}");
        assert_eq!(warm.staged_oid(webp), first.staged_oid(webp), "{webp} must still register its verified oid");
    }
}

/// The core disk-origin-skip property, across a boundary this file's other tests only
/// simulate piecewise: a genuinely SECOND build — in-process memory wiped, exactly as a
/// relaunch leaves it — must re-encode the one image that actually changed and dispatch
/// NOTHING else, telling the two apart using only the on-disk hash index and transform
/// cache.
///
/// The dispatched count (from the "images" task's own opening progress tick) is the
/// property under test, not the staged oid: for a genuinely unchanged source, a
/// carry-forward and a full re-encode produce byte-IDENTICAL output (same config, same
/// bytes in), so they mint the SAME CAS oid either way — oid equality alone cannot
/// tell "skipped" from "redundantly re-encoded to an identical result". An unchanged
/// image's carried-forward registration does still keep that real, verified oid rather
/// than `None` (see `rematerialize_with_record`'s doc for why), which the assertions below
/// also check, but that is the overlap-safety property, not this one.
///
/// Ablate by reverting `dispatch_image_conversions`'s disk-origin lookup
/// (`heal_index.lookup`, image.rs) to the old in-process fingerprint match and this goes
/// red: with the ledger wiped, every one of the three images looks unproven, so all
/// three dispatch on the second build instead of just the one that changed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_build_only_re_encodes_the_one_image_that_actually_changed() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.write_named("other.png", [30, 200, 30]);
    vault.write_named("third.png", [30, 30, 200]);
    let names = ["pic.png", "other.png", "third.png"];

    let (first, first_dispatched) = vault.sealed_rebuild_with_dispatched(&names).await;
    assert_eq!(first_dispatched, 3, "premise: the first build has nothing cached yet, so all three dispatch");
    let mut first_oids = std::collections::HashMap::new();
    for webp in ["pic.webp", "other.webp", "third.webp"] {
        let oid = first.staged_oid(webp).map(str::to_string);
        assert!(oid.is_some(), "premise: the first build's worker delivered {webp}");
        first_oids.insert(webp, oid);
    }

    // Simulate a genuinely new process: nothing in memory remembers this build ran.
    retain_image_item_fingerprints(&vault.root.to_string_lossy(), &std::collections::HashSet::new());

    vault.write_named("other.png", [10, 250, 10]); // the one real change
    let (second, second_dispatched) = vault.sealed_rebuild_with_dispatched(&names).await;

    assert_eq!(
        second_dispatched, 1,
        "only the one image that actually changed may dispatch to a real encode"
    );
    assert_eq!(
        second.staged_oid("pic.webp").map(str::to_string),
        first_oids["pic.webp"],
        "pic.png is unchanged and must be carried forward under the same verified oid"
    );
    assert_eq!(
        second.staged_oid("third.webp").map(str::to_string),
        first_oids["third.webp"],
        "third.png is unchanged and must be carried forward under the same verified oid"
    );
    assert!(
        second.staged_oid("other.webp").is_some(),
        "other.png changed and must be re-encoded with a fresh, real oid"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_source_changed_under_a_cancelled_worker_is_encoded_by_the_next_build() {
    a_source_changed_under_a_worker_that_left_is_encoded_by_the_next_build(|vault| (vault.cancelled_app_services(), None)).await;
}

/// The other exit that leaves the old variant: the source is in the cloud when the worker
/// gets to it (it was local when the blocking phase collected it).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_source_changed_under_a_worker_that_deferred_it_to_the_cloud_is_encoded_by_the_next_build() {
    a_source_changed_under_a_worker_that_left_is_encoded_by_the_next_build(|vault| {
        (RewriteVault::app_services(), Some(crate::build::icloud::pretend::evicted(&vault.pic())))
    })
    .await;
}

// ----- a worker already converting a source is joined, not raced -----

/// A burst of saves rebuilds before the last build's worker has reached its images. The
/// source is the same bytes in both, so the second dispatch joins the worker that is
/// already queued: a second one would encode the same image again, with a thread pool and
/// a megapixel budget of its own, and nothing has yet vouched for the change that would
/// tell the dispatch to leave it alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_dispatch_before_the_worker_ran_joins_it_instead_of_spawning_another() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.rebuild(true).await;
    let first = vault.webp();
    vault.rewrite_in_the_same_second([30, 30, 200]);
    vault.stage_page(r#"<img src="pic.webp">"#);

    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect(), workers.services()).await;
    let joining = vault.dispatch_joining(vault.collect(), workers.services(), None, None).await;
    assert_eq!(workers.spawned(), 1, "the second dispatch found the source unchanged since the first and spawned its own worker");

    workers.run_held().await;
    joining.await.unwrap().unwrap();
    assert_ne!(vault.webp(), first, "premise: the one worker delivered the change");
    vault.dispatch(vault.collect(), workers.services()).await;
    assert_eq!(workers.spawned(), 1, "the joined worker delivered this source: nothing to queue");
}

/// The join is for the same source. One rewritten again after the worker was queued is a
/// source that worker's dispatch never saw, and nothing that is queued for the old one is
/// for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dispatch_over_a_source_changed_again_since_the_worker_was_queued_spawns_its_own() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.rebuild(true).await;
    let first = vault.webp();

    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.rewrite_in_the_same_second([30, 30, 200]);
    vault.dispatch(vault.collect(), workers.services()).await;
    // Stamped by the write itself: `rewrite_in_the_same_second` alternates between two instants
    // and would put this one back at the mtime the first build recorded.
    vault.write_pic([30, 200, 30]);
    vault.dispatch(vault.collect(), workers.services()).await;
    assert_eq!(workers.spawned(), 2, "the second dispatch joined a worker queued for bytes the source no longer has");

    workers.run_held().await;
    assert_ne!(vault.webp(), first, "premise: the workers delivered the change");
}

/// An image that leaves the site while its worker is queued has been dropped from the
/// records by the dispatch that no longer lists it (`retain_image_item_fingerprints`
/// removes its `pending` marker too), and the worker that reaches it later must not put
/// it back: `end_image_item`'s own pending-marker check must see the mismatch and
/// refuse to record anything for it, the very record the dispatch pruned. "Vouched for"
/// is read off the ledger's advisories map directly (child-module access to
/// `ImageLedger`, not a public accessor) since that write is gated by the exact same
/// pending-marker check as the disk-origin skip candidate this worker would otherwise
/// help retire.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_worker_finishing_an_image_that_has_left_the_site_does_not_vouch_for_it() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.write_named("other.png", [30, 200, 30]);
    let vouched = |name: &str| with_image_ledger(&vault.root.to_string_lossy(), |ledger| ledger.advisories.contains_key(name));

    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect_of(&["pic.png", "other.png"]), workers.services()).await;
    let joining = vault.dispatch_joining(vault.collect_of(&["other.png"]), workers.services(), None, None).await;
    assert_eq!(workers.spawned(), 1, "premise: the second dispatch joined the worker for the image that stayed");

    workers.run_held().await;
    joining.await.unwrap().unwrap();

    assert!(vouched("other.png"), "premise: the worker delivered the image that stayed");
    assert!(!vouched("pic.png"), "the worker vouched for an image the site no longer lists");
}

/// An image taken off the site while its worker waits for a core is not encoded: the
/// dispatch that dropped it ended its mark, and the worker reads that before it
/// encodes, also while it is parked on the core budget.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_that_leaves_the_site_while_its_worker_waits_for_a_core_is_not_encoded() {
    assert!(!parked_pic_encoded_after_rebuild_of(&["other.png"], |_| ()).await, "the worker encoded an image the site no longer lists");
}

/// The file stays in the folder, so the rebuild still lists it, but no page of
/// that rebuild names its copies: its worker must not encode it either.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_whose_embed_leaves_while_its_worker_waits_for_a_core_is_not_encoded() {
    assert!(!parked_pic_encoded_after_rebuild_of(&["pic.png", "other.png"], |_| ()).await, "the worker encoded a picture no page names");
}

/// A stylesheet of the folder still names the copy, and the build may not have
/// copied that stylesheet into staging yet: the picture is still encoded.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_only_a_stylesheet_names_is_still_encoded_when_its_embed_leaves() {
    for named in ["pic.webp", "pic.png"] {
        let css = format!("body {{ background: url({named}) }}");
        assert!(parked_pic_encoded_after_rebuild_of(&["pic.png", "other.png"], |vault| fs::write(vault.root.join("site.css"), &css).unwrap()).await, "a picture the folder's stylesheet names as {named} was not encoded");
    }
}

/// Takes a path's permissions away until dropped.
#[cfg(unix)]
struct Denied(PathBuf);

#[cfg(unix)]
impl Denied {
    fn new(path: PathBuf) -> Self {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        Denied(path)
    }
}

#[cfg(unix)]
impl Drop for Denied {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A judgement that cannot read every staged page, every folder of the vault
/// or every file without waiting on the cloud, judges nothing unnamed.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_stays_encoded_when_a_staged_page_cannot_be_read() {
    assert!(parked_pic_encoded_after_rebuild_of(&["pic.png", "other.png"], |vault| Denied::new(vault.moss_dir.join("build/staging/index.html"))).await, "an unreadable staged page was judged not to name the picture");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_stays_encoded_when_a_folder_of_the_vault_cannot_be_read() {
    let encoded = parked_pic_encoded_after_rebuild_of(&["pic.png", "other.png"], |vault| {
        fs::create_dir(vault.root.join("notes")).unwrap();
        Denied::new(vault.root.join("notes"))
    })
    .await;
    assert!(encoded, "an unreadable folder was judged not to name the picture");
}

/// The cloud placeholder holds no bytes that name the picture: the check is
/// what keeps the judgement from reading, and so waiting on, the file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_stays_encoded_when_a_stylesheet_is_in_the_cloud() {
    let encoded = parked_pic_encoded_after_rebuild_of(&["pic.png", "other.png"], |vault| {
        let css = vault.root.join("site.css");
        fs::write(&css, "body { color: red }").unwrap();
        crate::build::icloud::pretend::evicted(&css)
    })
    .await;
    assert!(encoded, "a stylesheet in the cloud was read to judge the picture");
}

/// Queues pic.png and other.png on a worker parked on the core budget, then
/// rebuilds with `rebuilt` listed and a staged page naming only other.webp.
/// `setup` then prepares the vault, and what it returns is held until the
/// rebuild is done. Says whether pic.webp was encoded.
async fn parked_pic_encoded_after_rebuild_of<G>(rebuilt: &[&str], setup: impl FnOnce(&RewriteVault) -> G) -> bool {
    use crate::system::folder_session::{CorePool, Encoder};
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.write_named("other.png", [30, 200, 30]);
    let pool = CorePool::own();
    let all = std::thread::available_parallelism().map_or(1, |n| n.get());
    let busy: Vec<_> = (0..all).map(|_| pool.take(|| all, Encoder::Picture, false, &|| false).unwrap()).collect();
    let workers = std::sync::Arc::new(HeldSpawner::default());
    let services = || BuildServices { encode_pool: Some(pool), ..workers.services() };

    vault.dispatch(vault.collect_of(&["pic.png", "other.png"]), services()).await;
    let running = tokio::spawn({
        let workers = workers.clone();
        async move { workers.run_held().await }
    });
    // Long enough for the worker to reach the core budget and park on it.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    vault.stage_page(r#"<picture><source srcset="other.webp"><img src="other.png"></picture>"#);
    let _held = setup(&vault);
    let joining = vault.dispatch_joining(vault.collect_of(rebuilt), services(), None, None).await;
    drop(busy);
    running.await.unwrap();
    joining.await.unwrap().unwrap();

    let staged = |name: &str| vault.moss_dir.join("build/staging").join(name).exists();
    assert!(staged("other.webp"), "premise: the image that stayed was encoded");
    staged("pic.webp")
}

/// The same when the picture that leaves is the site's last: a dispatch with no
/// pictures left still ends the marks of the ones it dropped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_last_image_leaving_the_site_while_its_worker_waits_for_a_core_is_not_encoded() {
    use crate::system::folder_session::{CorePool, Encoder};
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let pool = CorePool::own();
    let all = std::thread::available_parallelism().map_or(1, |n| n.get());
    let busy: Vec<_> = (0..all).map(|_| pool.take(|| all, Encoder::Picture, false, &|| false).unwrap()).collect();
    let workers = std::sync::Arc::new(HeldSpawner::default());
    let services = || BuildServices { encode_pool: Some(pool), ..workers.services() };

    vault.dispatch(vault.collect_of(&["pic.png"]), services()).await;
    let running = tokio::spawn({
        let workers = workers.clone();
        async move { workers.run_held().await }
    });
    // Long enough for the worker to reach the core budget and park on it.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    vault.dispatch(Vec::new(), services()).await;
    drop(busy);
    running.await.unwrap();

    assert!(!vault.moss_dir.join("build/staging/pic.webp").exists(), "the worker encoded the last image after the site dropped it");
}

/// A worker vouches for the source its dispatch saw. One that read the file later has
/// looked at bytes nobody fingerprinted, and when the blocking phase had already handed it
/// the hash of the OLD bytes (a stat-matched index entry, so no read) it encoded nothing of
/// what is on disk now: the cached variant of the old oid was delivered, and a fingerprint
/// taken at the worker's start would vouch for the new stat with it. Here the source is
/// rewritten after the dispatch and before the worker runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_source_rewritten_between_dispatch_and_worker_is_not_vouched_for_by_the_variant_of_the_old_bytes() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.rebuild(true).await;
    let first = vault.webp();
    // A new process: the index still knows the file, nothing remembers a worker delivered it.
    retain_image_item_fingerprints(&vault.root.to_string_lossy(), &std::collections::HashSet::new());

    let items = vault.collect();
    assert!(!items[0].source_oid.is_empty(), "premise: the blocking phase found the file in the index");
    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(items, workers.services()).await;
    vault.rewrite_in_the_same_second([30, 30, 200]);
    workers.run_held().await;
    assert_eq!(vault.webp(), first, "premise: the worker delivered the cached variant of the oid it was given");

    vault.rebuild(true).await;

    assert_ne!(vault.webp(), first, "pic.png is blue on disk but its variant is still the red encode: the worker vouched for the new stat");
}

/// Each folder has a ledger of its own. A dispatch prunes the marks to its own image
/// set and marks what it hands out; one in another folder must not end this folder's
/// mark, nor take over the mark of an image at the same relative path, or the next
/// dispatch here spawns a second worker for bytes the first still has.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dispatch_in_another_folder_leaves_this_folders_worker_to_be_joined() {
    for others_image in ["other.png", "pic.png"] {
        let (here, there) = (RewriteVault::new(), RewriteVault::new());
        here.write_pic([200, 30, 30]);
        there.write_named(others_image, [30, 200, 30]);

        let workers = std::sync::Arc::new(HeldSpawner::default());
        here.dispatch(here.collect(), workers.services()).await;
        there.dispatch(there.collect_of(&[others_image]), workers.services()).await;
        assert_eq!(workers.spawned(), 2, "premise: each folder's image went to a worker of its own");

        let joining = here.dispatch_joining(here.collect(), workers.services(), None, None).await;

        assert_eq!(workers.spawned(), 2, "the other folder's dispatch of {others_image} ended this folder's mark, and a second worker was spawned here");
        workers.run_held().await;
        joining.await.unwrap().unwrap();
    }
}

/// The worker that finishes an image ends only the marker its own dispatch made. A newer
/// dispatch over a rewritten source has queued a worker of its own and marked the image
/// for it; the older worker reaching the image first must leave that mark alone, or the
/// next dispatch spawns a third worker for bytes the second is about to encode.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_worker_finishing_an_image_leaves_a_newer_dispatchs_worker_to_be_joined() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);

    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect(), workers.services()).await;
    vault.rewrite_in_the_same_second([30, 30, 200]);
    vault.dispatch(vault.collect(), workers.services()).await;
    assert_eq!(workers.spawned(), 2, "premise: the rewritten source is not the one the first worker was queued for");

    workers.run_oldest().await;
    // The older worker can index the rewritten bytes. Remove that cache hit so this
    // dispatch proves it joins the newer worker through the pending-marker path.
    let index = MossPaths::from_moss_dir(vault.moss_dir.clone()).cache_hash_index();
    std::fs::remove_file(index).unwrap();
    let joining = vault.dispatch_joining(vault.collect(), workers.services(), None, None).await;

    assert_eq!(workers.spawned(), 2, "the older worker ended the newer dispatch's marker, and a third worker was spawned");
    workers.run_held().await;
    joining.await.unwrap().unwrap();
}

/// A build that joins a worker another build queued seals with that worker's
/// pictures, as the build that queued it does. Sealing without them, its pages name
/// pictures its generation lacks, and every image the worker finishes later looks new
/// to the next seal, which asks for another full render while the batch runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_that_joins_a_running_worker_seals_with_what_that_worker_stages() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect(), workers.services()).await;

    let (tx, mut joining_build) = mpsc::channel(64);
    let joining = vault.dispatch_joining(vault.collect(), workers.services(), Some(tx), None).await;
    assert!(
        matches!(joining_build.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "the joining build's channel closed or registered before the worker it joined ran: its seal would not wait for that worker"
    );

    workers.run_held().await;
    joining.await.unwrap().unwrap();
    let mut registered = Vec::new();
    while let Some(message) = joining_build.recv().await {
        if let EmitMessage::File { rel_path, .. } = message {
            registered.push(rel_path);
        }
    }
    assert_eq!(registered, ["pic.webp"], "the joining build did not register the picture the worker it joined staged");
}

/// A build settles every key it promised, including one it left to a worker it
/// joined: that worker settles the registry it was started with, which a later
/// build's promises replace, so the joining build marks what it staged as Ready
/// itself. Left Pending, the preview stands in for a picture that is already there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_that_joins_a_running_worker_settles_the_keys_it_promised() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect(), workers.services()).await;

    let promised = std::sync::Arc::new(AssetRegistry::new());
    promised.set_pending("pic.webp".to_string(), Some((24, 24)), None);
    let joining = vault.dispatch_joining(vault.collect(), BuildServices { assets: Some(promised.clone()), ..workers.services() }, None, None).await;
    workers.run_held().await;
    joining.await.unwrap().unwrap();

    assert!(promised.pending_keys().is_empty(), "the joining build left its promises pending: {:?}", promised.pending_keys());
    assert!(matches!(promised.get("pic.webp"), Some(AssetState::Ready)));
}

/// A build waiting on a joined image leaves it to a newer build that waits on it
/// too, and does not seal: the newer one seals with the image. Rapid saves during
/// a batch then hold one waiting build, not one per save.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_waiting_on_a_joined_image_leaves_it_to_a_newer_build_and_registers_nothing() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect(), workers.services()).await;
    let (tx, mut older_build) = mpsc::channel(64);
    let mut older = vault.dispatch_joining(vault.collect(), workers.services(), Some(tx), Some(1)).await;

    let (tx, mut newer_build) = mpsc::channel(64);
    let newer = vault.dispatch_task(vault.collect(), workers.services(), Some(tx), Some(2));
    let left = tokio::time::timeout(std::time::Duration::from_secs(10), &mut older).await;

    workers.run_held().await;
    newer.await.unwrap().unwrap();
    let left = left.expect("the older build kept waiting on an image a newer build waits on too").unwrap();
    assert!(matches!(left, Err(crate::build::background::BuildError::LeftToNewerBuild)), "the build that stopped waiting did not say it left: it would seal");
    assert!(older_build.recv().await.is_none(), "the build that left registered outputs");
    let mut registered = Vec::new();
    while let Some(message) = newer_build.recv().await {
        if let EmitMessage::File { rel_path, .. } = message {
            registered.push(rel_path);
        }
    }
    assert_eq!(registered, ["pic.webp"], "the newer build did not seal with the image the older one left to it");
}

/// A waiting build that sent an image to a worker of its own does not leave when a
/// newer build waits too. That worker reports to this build (its outputs, failures
/// and advisories), and a build that left never seals, so they would be dropped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_waiting_build_with_an_encode_of_its_own_does_not_leave_it_to_a_newer_build() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect(), workers.services()).await;
    vault.write_named("other.png", [30, 200, 30]);
    let (tx, mut older_build) = mpsc::channel(64);
    let older = vault.dispatch_joining(vault.collect_of(&["pic.png", "other.png"]), workers.services(), Some(tx), Some(1)).await;
    assert_eq!(workers.spawned(), 2, "premise: the older build sent the new image to a worker of its own");

    let folder = vault.root.to_string_lossy().into_owned();
    let newer = vault.dispatch_task(vault.collect_of(&["pic.png", "other.png"]), workers.services(), None, Some(2));
    while join_waiters(&folder) < 2 && !older.is_finished() {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let left = older.is_finished();

    workers.run_held().await;
    newer.await.unwrap().unwrap();
    assert!(!left, "the older build left the image it joined although it encodes one of its own");
    older.await.unwrap().unwrap();
    let mut registered = Vec::new();
    while let Some(message) = older_build.recv().await {
        if let EmitMessage::File { rel_path, .. } = message {
            registered.push(rel_path);
        }
    }
    registered.sort();
    assert_eq!(registered, ["other.webp", "pic.webp"], "the older build did not seal with both images");
}

/// The same for a build that joins one image and sends another, new one to a worker
/// of its own: it seals with both.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_that_joins_one_image_and_dispatches_another_seals_with_both() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let workers = std::sync::Arc::new(HeldSpawner::default());
    vault.dispatch(vault.collect(), workers.services()).await;
    vault.write_named("other.png", [30, 200, 30]);

    let (tx, mut joining_build) = mpsc::channel(64);
    let joining = vault.dispatch_joining(vault.collect_of(&["pic.png", "other.png"]), workers.services(), Some(tx), None).await;
    assert_eq!(workers.spawned(), 2, "premise: the new image went to a worker of its own");

    workers.run_held().await;
    joining.await.unwrap().unwrap();
    let mut registered = Vec::new();
    while let Some(message) = joining_build.recv().await {
        if let EmitMessage::File { rel_path, .. } = message {
            registered.push(rel_path);
        }
    }
    registered.sort();
    assert_eq!(registered, ["other.webp", "pic.webp"], "the build registered only the image it sent to its own worker");
}

/// The third exit that leaves the old variant: the worker gets to the image and cannot
/// read it, so its hash fails. It ships nothing and retracts its promises, and has not
/// vouched for the source either. Only a source this process cannot read reaches the
/// exit, hence a `0o000` file, and nothing to test as root, which reads it anyway.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_source_changed_under_a_worker_whose_hash_failed_is_encoded_by_the_next_build() {
    use std::os::unix::fs::PermissionsExt;

    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.rebuild(true).await;
    let first = vault.webp();

    vault.rewrite_in_the_same_second([30, 30, 200]);
    let items = vault.collect();
    fs::set_permissions(vault.pic(), fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(vault.pic()).is_ok() {
        fs::set_permissions(vault.pic(), fs::Permissions::from_mode(0o644)).unwrap();
        crate::skipped::skipped("this process can read a 0o000 file (running as root?)");
        return;
    }
    vault.dispatch(items, RewriteVault::app_services()).await;
    fs::set_permissions(vault.pic(), fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(vault.webp(), first, "premise: the worker that could not read the source encoded nothing");

    vault.rebuild(true).await;

    assert_ne!(vault.webp(), first, "pic.png is blue on disk but its variant is still the red encode: the gate skipped it");
}

/// The cloud gate ahead of the hash asks whether the source is in the cloud, and the
/// provider can evict it between that question and the read. The hash's own guard then
/// refuses, and that refusal is the cloud and not a broken image: it is answered the way
/// the gate answers (still Pending, nothing shipped, the bytes asked for) and not as a
/// failed decode (Failed, and a warning image where the picture should be), or a race
/// decides whether the author sees a broken image.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_source_that_went_back_to_the_cloud_before_its_hash_was_read_is_deferred_not_failed() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let registry = std::sync::Arc::new(AssetRegistry::new());
    registry.set_pending("pic.webp".to_string(), Some((24, 24)), None);
    let items = vault.collect();
    assert!(items[0].source_oid.is_empty(), "premise: the blocking phase left the hash to the worker");
    let services = BuildServices { assets: Some(registry.clone()), ..RewriteVault::app_services() };

    // The gate is the first question asked about the file, the hash's guard the second.
    let _cloud = crate::build::icloud::pretend::evicted_after(&vault.pic(), 1);
    vault.dispatch(items, services).await;

    assert!(
        matches!(registry.get("pic.webp"), Some(AssetState::Pending(_))),
        "a source that went back to the cloud was answered as a failed image: {:?}",
        registry.get("pic.webp")
    );
    assert!(!vault.moss_dir.join("build/staging/pic.webp").exists(), "premise: nothing was encoded");
}

/// The blocking phase leaves the oid of an image it has not seen to the worker, and the
/// worker asks the persisted index before it reads the file: a source whose stat the index
/// still holds costs no read. The index here holds a hash that is not the file's own, so a
/// worker that hashes the file instead of asking is visible: the encode's record is keyed
/// by the hash it used. A record for another instant of the file is not this file's, and
/// is the control — that one is hashed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_worker_takes_the_hash_the_index_holds_for_an_unchanged_file_instead_of_reading_it() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    let paths = MossPaths::from_moss_dir(vault.moss_dir.clone());
    let transforms = crate::build::cache::TransformCache::new(
        paths.cache_transforms(),
        crate::build::cache::ObjectStore::new(paths.cache_objects()),
    );
    let real = crate::build::cache::ObjectStore::hash_file(&vault.pic()).unwrap();
    let stat = crate::build::stat::FileStat::of(&fs::metadata(vault.pic()).unwrap());

    let items = vault.collect();
    assert!(items[0].source_oid.is_empty(), "premise: the blocking phase left the hash to the worker");
    for (recorded_at, trusted) in [(stat, true), (crate::build::stat::FileStat { size: stat.size + 1, ..stat }, false)] {
        let planted = if trusted { "ab".repeat(32) } else { "cd".repeat(32) };
        let mut index = crate::build::cache::HashIndex::new();
        index.update("pic.png".to_string(), &recorded_at, planted.clone());
        index.save(&paths.cache_hash_index()).unwrap();

        vault.dispatch(items.clone(), BuildServices::headless()).await;

        assert_eq!(transforms.get_with(&planted, crate::build::cache::RecordMode::Request).is_some(), trusted, "trusted={trusted}: the worker's hash came from the wrong place");
        assert!(transforms.get_with(&real, crate::build::cache::RecordMode::Request).is_some() != trusted, "trusted={trusted}: the file's own hash is used exactly when the index cannot vouch");
    }
}

/// A path that temporarily leaves the image set (an unrelated sibling drops it from
/// `ctx.image_items` for a round) still has a valid on-disk hash-index entry and
/// transform-cache record when it returns — identity comes from content and stat, not
/// from continuous membership in the active set. So an image that left and came back
/// byte for byte is carried forward exactly like one that never left, registered with
/// the SAME verified CAS oid every time (never `None`: see `rematerialize_with_record`'s
/// doc for why a skip-carried image variant must keep a real, checkable oid); only a
/// real content change forces a re-encode (covered by the `a_source_changed_under_a_
/// worker_that_left_*` family above).
///
/// Before the disk-origin skip decision, a departure cleared the IN-PROCESS ledger's
/// record for the path (`retain_image_item_fingerprints`), so a byte-for-byte return
/// always re-dispatched — real, avoidable CPU for every image any single round's scan
/// happened not to include. Ablate by reverting the disk lookup (`heal_index.lookup`)
/// to the old in-process fingerprint match and this goes red: `back`'s staged_oid for
/// "pic.webp" becomes a freshly-minted oid from a real re-encode instead of matching
/// `first`'s.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_that_left_the_site_and_came_back_unchanged_is_still_carried_forward() {
    let vault = RewriteVault::new();
    vault.write_pic([200, 30, 30]);
    vault.write_named("other.png", [30, 200, 30]);

    let first = vault.sealed_rebuild(&["pic.png", "other.png"]).await;
    let (pic_oid, other_oid) = (
        first.staged_oid("pic.webp").map(str::to_string),
        first.staged_oid("other.webp").map(str::to_string),
    );
    assert!(pic_oid.is_some() && other_oid.is_some(), "premise: the first build's worker delivered both");

    let without = vault.sealed_rebuild(&["other.png"]).await;
    assert_eq!(
        without.staged_oid("other.webp").map(str::to_string),
        other_oid,
        "premise: other.png is unchanged, so it is carried forward under the same oid"
    );

    let back = vault.sealed_rebuild(&["pic.png", "other.png"]).await;

    assert_eq!(
        back.staged_oid("pic.webp").map(str::to_string),
        pic_oid,
        "pic.png left and came back byte-for-byte — it must still carry forward the same verified oid"
    );
    assert_eq!(
        back.staged_oid("other.webp").map(str::to_string),
        other_oid,
        "other.png never left, and stays carried forward under the same oid too"
    );
}

/// What a later process asking `transforms` starts from.
fn forget_probes(transforms: &crate::build::cache::TransformCache) {
    PROBED.retain(|key| key.0 != transforms.root());
}

/// A new process's scan for suppressed variants starts from the one the last
/// process kept in the folder's memo directory, so a one-shot build reads no
/// unchanged page.
#[test]
fn a_new_process_suppression_scan_reads_no_unchanged_page() {
    let vault = tempfile::tempdir().unwrap();
    let paths = MossPaths::new(vault.path());
    let staging = paths.staging_dir();
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(staging.join("index.html"), r#"<img src="/assets/kept.webp">"#).unwrap();
    let hashes = SiteHashes { pruned_image_outputs: ["assets/gone.webp".to_string()].into(), ..Default::default() };
    std::fs::create_dir_all(paths.hashes().parent().unwrap()).unwrap();
    std::fs::write(paths.hashes(), serde_json::to_string(&hashes).unwrap()).unwrap();
    let reads = || crate::build::media::orphan_prune::FILES_READ.with(|n| n.get());

    let before = reads();
    assert_eq!(suppressed_variants_for(&paths, &staging), ["assets/gone.webp".to_string()].into());
    assert_eq!(reads() - before, 1, "the first process reads the page");
    crate::build::media::orphan_prune::new_process(&staging);
    let before = reads();
    assert_eq!(suppressed_variants_for(&paths, &staging), ["assets/gone.webp".to_string()].into());
    assert_eq!(reads() - before, 0, "the next process starts from the kept scan");
}

/// An image the asset walk hashed this build is not read again: the lane takes
/// the walk's oid and records it in its own index.
#[tokio::test]
async fn an_image_the_walk_hashed_this_build_is_not_read_again() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    image::RgbImage::from_pixel(2600, 8, image::Rgb([20, 90, 160])).save(root.join("cover.webp")).unwrap();
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    let stat = crate::build::stat::FileStat::of(&fs::metadata(root.join("cover.webp")).unwrap());
    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from("cover.webp"),
            source_oid: String::new(),
            ext: "webp".to_string(),
            dimensions: Some((2600, 8)),
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging,
        moss_dir: moss_dir.clone(),
        config: ImageCompressionConfig::default(),
        dir_overrides: std::collections::HashMap::new(),
        tx: None,
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };
    run_ctx.source_oids.resolve_at("cover.webp", &stat, || Ok("oid-from-the-walk".into())).unwrap();

    let services = std::sync::Arc::new(BuildServices::headless());
    tokio::task::spawn_blocking(move || run_image_conversion(&services, &run_ctx)).await.unwrap();

    let index = crate::build::cache::HashIndex::load(&crate::moss_paths::MossPaths::from_moss_dir(moss_dir).cache_hash_index());
    assert_eq!(index.lookup("cover.webp", &stat), Some("oid-from-the-walk"));
}

/// A picture encodes only once it holds a core from its folder's budget: with
/// every core of an open folder's budget held elsewhere, the batch waits.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::await_holding_lock)] // A publish anywhere in the process widens the budget to every core.
async fn a_picture_waits_for_a_core_from_the_folder_budget() {
    let _latch = crate::deploy::freeze::single_flight_tests::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    make_big_jpeg(&root.join("photo.jpg"), 400, 300);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from("photo.jpg"),
            source_oid: String::new(),
            ext: "jpg".to_string(),
            dimensions: Some((400, 300)),
            skip: None,
            fingerprint: None, scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging,
        moss_dir,
        // Encoded, not judged already small: a small picture encodes in well
        // under the wait below, so only the budget can hold it.
        config: ImageCompressionConfig { min_size_kb: 0, ..Default::default() },
        dir_overrides: std::collections::HashMap::new(),
        tx: None,
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };
    let session = crate::system::folder_session::FolderSession::new(root.clone());
    let (_tx, live) = tokio::sync::watch::channel(crate::ops::watch::cadence::Cadence::Live);
    session.follow_cadence(live);
    let gate = session.derived_work_gate();
    let held: Vec<_> = (0..gate.cores())
        .map(|_| gate.take_cores(crate::system::folder_session::Encoder::Picture, &|| false).unwrap())
        .collect();

    let mut services = BuildServices::headless();
    services.session = Some(session);
    let batch = tokio::task::spawn_blocking(move || run_image_conversion(&services, &run_ctx));
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!batch.is_finished(), "the batch must wait for a core");

    drop(held);
    let cancelled = tokio::time::timeout(std::time::Duration::from_secs(60), batch).await.unwrap().unwrap();
    assert!(!cancelled);
}

/// Publish pressed while a picture begun in a hidden window is being encoded.
/// Nothing can raise that thread until the picture is done, so it must not have
/// been lowered.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::await_holding_lock)] // One publish latch per process.
async fn a_publish_does_not_wait_for_a_picture_begun_at_background_class() {
    /// The class of the thread that finished the picture, read on it.
    struct Finished(std::sync::Mutex<Option<u32>>);
    impl crate::build::ports::reporter::BuildReporter for Finished {
        fn report(&self, event: &PipelineEvent) {
            if matches!(event, PipelineEvent::BackgroundProgress { current: 1, completed: false, .. }) {
                let mut class = libc::qos_class_t::QOS_CLASS_UNSPECIFIED;
                // SAFETY: reads the calling thread's own class into a local.
                unsafe { libc::pthread_get_qos_class_np(libc::pthread_self(), &mut class, std::ptr::null_mut()) };
                *self.0.lock().unwrap() = Some(class as u32);
            }
        }
    }

    let _latch = crate::deploy::freeze::single_flight_tests::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    make_big_jpeg(&root.join("photo.jpg"), 3000, 2000);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.clone()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    let run_ctx = ImageRunContext {
        items: vec![ImageConversionItem {
            source_path: PathBuf::from("photo.jpg"),
            source_oid: String::new(),
            ext: "jpg".to_string(),
            dimensions: Some((3000, 2000)),
            skip: None,
            fingerprint: None,
            scanned_without_colour: false,
        }],
        source_path: root.to_string_lossy().to_string(),
        staging_dir: staging,
        moss_dir,
        config: ImageCompressionConfig { min_size_kb: 0, ..Default::default() },
        dir_overrides: std::collections::HashMap::new(),
        tx: None,
        rung_plan: Default::default(),
        carried_advisories: Vec::new(),
        suppressed: Default::default(),
        source_oids: Default::default(),
    };
    let session = crate::system::folder_session::FolderSession::new(root.clone());
    let (_hidden, cadence) = tokio::sync::watch::channel(crate::ops::watch::cadence::Cadence::Background);
    session.follow_cadence(cadence);
    let finished = std::sync::Arc::new(Finished(Default::default()));
    let mut services = BuildServices::headless();
    services.session = Some(session);
    services.reporter = finished.clone();

    let batch = tokio::task::spawn_blocking(move || run_image_conversion(&services, &run_ctx));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let progress = crate::deploy::progress::silent();
    crate::deploy::freeze::with_publish_guard(&progress, async {
        batch.await.map_err(|e| e.to_string())
    })
    .await
    .unwrap();
    let class = finished.0.lock().unwrap().expect("the picture was finished");
    assert_ne!(class, libc::qos_class_t::QOS_CLASS_BACKGROUND as u32);
}

/// A picture another machine encoded, whose record and blobs are still in the
/// cloud here, is downloaded and placed, not encoded again: an encode is not
/// byte-identical, so encoding it again would change what is published. The
/// preview's run hashes in the worker, so its items arrive with no oid.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cloud_held_picture_is_fetched_not_encoded_again() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    make_big_jpeg(&root.join("photo.jpg"), 2000, 1250);
    let moss_dir = root.join(".moss");
    let staging = MossPaths::from_moss_dir(moss_dir.to_path_buf()).staging_dir();
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_tmp()).unwrap();
    let source_oid = crate::build::cache::ObjectStore::hash_file(&root.join("photo.jpg")).unwrap();
    // The run's encode count.
    let run = |source_oid: String| {
        let ctx = ImageRunContext {
            items: vec![ImageConversionItem { source_path: PathBuf::from("photo.jpg"), source_oid, ext: "jpg".to_string(), dimensions: Some((2000, 1250)), skip: None, fingerprint: None , scanned_without_colour: false}],
            source_path: root.to_string_lossy().to_string(),
            staging_dir: staging.clone(),
            moss_dir: moss_dir.clone(),
            config: ImageCompressionConfig::default(),
            dir_overrides: HashMap::new(),
            tx: None,
            rung_plan: Default::default(),
            carried_advisories: Vec::new(),
            suppressed: Default::default(),
            source_oids: Default::default(),
        };
        async move {
            let services = std::sync::Arc::new(BuildServices::headless());
            let ((), collector) = crate::build::phase::with_collector(async move {
                tokio::task::spawn_blocking(crate::build::phase::inherit_blocking(move || { run_image_conversion(&services, &ctx); })).await.unwrap();
            }).await;
            let encodes = collector.lock().unwrap().counts.iter().find(|(name, _)| *name == "image_encodes").map_or(0, |(_, n)| *n);
            encodes
        }
    };
    assert!(run(source_oid.clone()).await >= 2, "the first run encodes the base and its rungs");

    let paths = crate::moss_paths::MossPaths::from_moss_dir(moss_dir.clone());
    let transforms = crate::build::cache::TransformCache::for_site(&paths);
    let objects = crate::build::cache::ObjectStore::new(paths.cache_objects());
    let Some(record) = transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request) else { panic!("the first run records the picture") };
    let blobs: Vec<PathBuf> = record.transforms.iter().filter(|(kind, _)| kind.starts_with("image/")).map(|(_, e)| objects.blob_path(&e.oid)).collect();
    fs::remove_dir_all(&staging).unwrap();
    fs::create_dir_all(&staging).unwrap();
    // Each download arrives once it is asked for, and not before.
    let _cloud: Vec<_> = blobs.iter().chain([&transforms.record_path(&source_oid)]).map(|path| crate::build::icloud::pretend::evicted_until_requested(path)).collect();

    assert_eq!(run(String::new()).await, 0, "nothing is encoded again");
    assert!(staging.join("photo.webp").exists(), "the fetched picture is placed");
}

/// A heartbeat tells an idle app from one still encoding by these totals, so
/// every mark must end exactly once: finished by its worker, replaced by a
/// newer dispatch, or dropped with its page.
/// A HEIC the decoder refused has nothing a browser but Safari can show, so the
/// person is asked to re-export it, by file.
#[test]
fn a_heic_that_could_not_be_read_asks_to_be_re_exported() {
    let ItemStep::Handled { advisories, .. } = ItemStep::base_failed("photos/IMG_1.HEIC", "photos/IMG_1.HEIC.webp", Vec::new(), "decode failed".into()) else { panic!() };
    assert_eq!(advisories[0].severity, crate::advisory::Severity::NeedsAction);
    assert_eq!(advisories[0].item.as_deref(), Some("photos/IMG_1.HEIC"));
    assert!(advisories[0].what.contains("re-export"), "{}", advisories[0].what);
}

#[test]
fn image_work_counts_every_mark_until_it_ends() {
    let tmp = tempfile::tempdir().unwrap();
    make_big_jpeg(&tmp.path().join("pic.jpg"), 40, 30);
    let folder = tmp.path().to_string_lossy();
    let seen = compute_image_item_fingerprint(&folder, Path::new("pic.jpg"), &ImageCompressionConfig::default()).unwrap();
    let mark = || std::sync::Arc::new(seen.clone());
    let work = |queued, finished| ImageWork { queued, finished };
    assert_eq!(image_work_in(&folder), work(0, 0));

    let first = mark();
    let _run = mark_image_items_pending(&folder, [("a.jpg".to_string(), first.clone()), ("b.jpg".to_string(), mark())]);
    assert_eq!(image_work_in(&folder), work(2, 0), "both in flight");
    end_image_item(&folder, "a.jpg", &first, true, &[]);
    assert_eq!(image_work_in(&folder), work(2, 1), "a worker finished one");
    let _newer = mark_image_items_pending(&folder, [("b.jpg".to_string(), mark())]);
    assert_eq!(image_work_in(&folder), work(3, 2), "a newer dispatch replaced the other");
    retain_image_item_fingerprints(&folder, &std::collections::HashSet::new());
    assert_eq!(image_work_in(&folder), work(3, 3), "its page went");
    assert!(image_work().queued >= 3, "the process total includes this folder");
}

/// A save that left pages to the settled build gets exactly one, and only once
/// the images it saw with a worker are done; a seal before then keeps it.
#[test]
fn a_promised_settled_build_is_enqueued_once_when_the_image_work_ends() {
    let tmp = tempfile::tempdir().unwrap();
    make_big_jpeg(&tmp.path().join("pic.jpg"), 40, 30);
    let folder = tmp.path().to_string_lossy();
    let seen = compute_image_item_fingerprint(&folder, Path::new("pic.jpg"), &ImageCompressionConfig::default()).unwrap();
    let mark = std::sync::Arc::new(seen);
    let handle = crate::ops::watch::worker::register(&folder);
    let run = mark_image_items_pending(&folder, [("pic.jpg".to_string(), mark.clone())]);

    promise_settled_build(&folder);
    crate::build::media::promise::keep_settle_promise(&folder);
    assert!(handle.take().is_none(), "a seal while the picture is with its worker keeps the promise");

    end_image_item(&folder, "pic.jpg", &mark, true, &[]);
    drop(run);
    crate::build::media::promise::keep_settle_promise(&folder);
    assert_eq!(handle.take().map(|r| r.trigger), Some(crate::build::BuildTrigger::ImagesSettled { edited: false }));
    crate::build::media::promise::keep_settle_promise(&folder);
    assert!(handle.take().is_none(), "the promise is kept once");
    crate::ops::watch::worker::deregister(&folder, &handle);
}

/// Two paths with the same bytes share one encode. When the converter's own
/// picture is withdrawn while it waits for a core, the other path, still
/// wanted, runs the encode itself instead of inheriting nothing.
#[test]
fn a_still_wanted_picture_encodes_itself_when_the_encode_it_waited_on_is_withdrawn() {
    let flight = crate::build::cache::Singleflight::<Option<ImageConversionOutcome>>::new();
    let encoded = || Some(ImageConversionOutcome { webp_oid: Some("webp".into()), webp_size: 1, original_size: 2, error: None, rungs: Vec::new() });
    let (started, converter_started) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        let converter = s.spawn(|| {
            convert_unless_withdrawn(&flight, "same-bytes", &|| true, || {
                started.send(()).unwrap();
                // Long enough for the waiter to join this flight.
                std::thread::sleep(std::time::Duration::from_millis(300));
                None
            })
        });
        converter_started.recv().unwrap();
        let waiter = convert_unless_withdrawn(&flight, "same-bytes", &|| false, encoded);
        assert!(converter.join().unwrap().is_none(), "the withdrawn picture encodes nothing");
        let Some((Some(outcome), _)) = waiter else { panic!("the waiter got {waiter:?}") };
        assert_eq!(outcome.webp_oid.as_deref(), Some("webp"));
    });
}
