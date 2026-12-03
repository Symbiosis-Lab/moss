//! Two computers, each with its own facts, over one shared `.moss/cache`.

use super::*;
use crate::moss_paths::MossPaths;

/// One shared cache, opened as two computers' folders: the facts are named by
/// the folder's path, so each gets its own.
struct Shared {
    _dir: tempfile::TempDir,
    a: MossPaths,
    b: MossPaths,
}

#[cfg(unix)]
fn shared() -> Shared {
    let dir = tempfile::tempdir().unwrap();
    let a = MossPaths::new(&dir.path().join("a"));
    let b = MossPaths::new(&dir.path().join("b"));
    fs::create_dir_all(a.cache_objects()).unwrap();
    fs::create_dir_all(a.cache_transforms()).unwrap();
    fs::create_dir_all(b.root()).unwrap();
    std::os::unix::fs::symlink(a.store_dir(), b.store_dir()).unwrap();
    for mp in [&a, &b] {
        fs::create_dir_all(mp.cache_dir()).unwrap();
    }
    assert_ne!(a.facts_dir(), b.facts_dir());
    Shared { _dir: dir, a, b }
}

fn sweep(mp: &MossPaths) -> GcResult {
    gc(mp, &crate::build::lifecycle::gc_token_for_test()).expect("every mark input is readable")
}

/// `mp` encodes one picture as a build does. Returns (blob, record).
fn encode(mp: &MossPaths, source: &str, transform: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
    let cache = TransformCache::for_site(mp);
    let oid = cache.objects().store_bytes(bytes).unwrap();
    let entry = TransformEntry { kept_for: None, validation: None, oid: oid.clone(), size: 1, params: serde_json::json!({}) };
    let record = TransformRecord {
        source_oid: source.to_string(),
        source_size: 1,
        transforms: [(transform.to_string(), entry)].into_iter().collect(),
    };
    cache.put(&record, RecordMode::Request).unwrap();
    (cache.objects().blob_path(&oid), cache.record_path(source))
}

fn age(path: &Path) {
    let old = std::time::SystemTime::now() - RECORD_TTL - std::time::Duration::from_secs(24 * 60 * 60);
    fs::File::options().write(true).open(path).unwrap().set_modified(old).unwrap();
}

/// The blob arrives before its record.
#[cfg(unix)]
#[test]
fn a_blob_whose_record_has_not_synced_is_kept() {
    let s = shared();
    let (blob, record) = encode(&s.a, &"ab".repeat(32), "webp", b"a's picture");
    fs::remove_file(&record).unwrap();
    sweep(&s.b);
    assert!(blob.exists());
}

/// Two computers wrote one record, and this one was given the other's as a copy.
#[cfg(unix)]
#[test]
fn a_conflict_copy_and_the_blob_it_names_are_kept() {
    let s = shared();
    let (blob, record) = encode(&s.a, &"ab".repeat(32), "webp", b"a's picture");
    let copy = record.with_file_name(format!("{} 2.json", "ab".repeat(32)));
    fs::rename(&record, &copy).unwrap();
    sweep(&s.b);
    assert!(copy.exists() && blob.exists());
}

#[cfg(unix)]
#[test]
fn another_computers_slot_record_is_kept() {
    let s = shared();
    let (blob, record) = encode(&s.a, &"ab".repeat(32), page_sources::SLOT_PAGE_TRANSFORM, b"a's page");
    fs::write(s.b.cache_page_sources(), r#"{"index.html":"other"}"#).unwrap();
    sweep(&s.b);
    assert!(record.exists() && blob.exists());
}

#[cfg(unix)]
#[test]
fn another_computers_aged_record_is_kept() {
    let s = shared();
    let (blob, record) = encode(&s.a, &"ab".repeat(32), "webp", b"a's picture");
    age(&record);
    sweep(&s.b);
    assert!(record.exists() && blob.exists());
}

/// A blob of the same bytes as one of this computer's sources.
#[cfg(unix)]
#[test]
fn another_computers_copy_of_a_source_is_kept() {
    let s = shared();
    let (blob, _) = encode(&s.a, &"ab".repeat(32), "webp", b"a source kept as its output");
    let oid = blob.file_name().unwrap().to_str().unwrap().to_string();
    encode(&s.b, &oid, "webp", b"b's own encode of it");
    sweep(&s.b);
    assert!(blob.exists());
}

/// Nothing removes a bad synced record, so one must not end every sweep here.
#[cfg(unix)]
#[test]
fn a_bad_synced_record_is_kept_and_the_sweep_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let damage: [fn(&Path); 2] = [
        |record| fs::write(record, "{\"source").unwrap(),
        |record| fs::set_permissions(record, fs::Permissions::from_mode(0o000)).unwrap(),
    ];
    for harm in damage {
        let s = shared();
        let (blob, record) = encode(&s.a, &"ab".repeat(32), "webp", b"a's picture");
        harm(&record);
        let local = ObjectStore::new(s.b.cache_local_objects());
        let orphan = local.blob_path(&local.store_bytes(b"nothing names this").unwrap());
        sweep(&s.b);
        assert!(!orphan.exists(), "the local store is swept");
        assert!(record.exists() && blob.exists());
    }
}

#[cfg(unix)]
#[test]
fn a_bad_record_of_this_computers_own_still_stops_the_sweep() {
    let s = shared();
    let record = s.b.cache_local_transforms().join("ab").join("ab").join(format!("{}.json", "ab".repeat(32)));
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, "{\"source").unwrap();
    let local = ObjectStore::new(s.b.cache_local_objects());
    let orphan = local.blob_path(&local.store_bytes(b"nothing names this").unwrap());
    assert!(gc(&s.b, &crate::build::lifecycle::gc_token_for_test()).is_err());
    assert!(orphan.exists() && record.exists());
}

/// Publish history is a store of its own: nothing the cache marks keeps it,
/// and the sweep never reaches it.
#[cfg(unix)]
#[test]
fn the_sweep_never_reaches_publish_history() {
    let s = shared();
    let history = ObjectStore::new(s.b.root().join("history").join("objects"));
    let kept = history.blob_path(&history.store_bytes(b"a published page").unwrap());
    let orphan = encode(&s.b, &"ab".repeat(32), "webp", b"a picture").1;
    fs::remove_file(orphan).unwrap();
    sweep(&s.b);
    assert!(kept.exists());
}

/// A history blob may be the only copy of what was published, so bytes that do
/// not match their name are left for the person, not removed by a read.
#[test]
fn a_damaged_history_blob_is_not_removed_by_a_read() {
    let dir = tempfile::tempdir().unwrap();
    let history = ObjectStore::new(dir.path().join("history").join("objects"));
    let path = history.blob_path(&history.store_bytes(b"a published page").unwrap());
    let oid = path.file_name().unwrap().to_str().unwrap().to_string();
    fs::write(&path, b"a published pa").unwrap();
    let fresh = ObjectStore::new(dir.path().join("history").join("objects"));
    assert!(fresh.ready_blob(&oid).is_none());
    assert!(path.exists());
}

/// A sync client that writes a file in place under its own name shows a build
/// the first part of it.
#[test]
fn a_read_of_a_blob_still_arriving_keeps_it_and_the_whole_of_it_is_used() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("objects");
    let path = ObjectStore::new(base.clone()).blob_path(&ObjectStore::oid_of(b"a picture, whole"));
    let oid = path.file_name().unwrap().to_str().unwrap().to_string();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"a pict").unwrap();
    let reader = ObjectStore::new(base);

    assert!(reader.get_path(&oid).is_none());
    assert!(path.exists(), "the file being written was removed under its writer");

    let mut rest = fs::File::options().append(true).open(&path).unwrap();
    std::io::Write::write_all(&mut rest, b"ure, whole").unwrap();
    assert_eq!(reader.get_path(&oid), Some(path));
}

/// What a read no longer removes must not be a miss for ever.
#[cfg(unix)]
#[test]
fn a_damaged_blob_is_encoded_again_once_and_then_hit() {
    let s = shared();
    let source = "ab".repeat(32);
    let (blob, _) = encode(&s.a, &source, "webp", b"a picture");
    fs::write(&blob, b"a pict").unwrap();
    let lookup = || TransformCache::for_site(&s.b).find_cached_output(&source, "webp", &serde_json::json!({}), RecordMode::Request);

    assert_eq!(lookup(), None);
    encode(&s.b, &source, "webp", b"a picture");

    assert!(lookup().is_some());
    assert_eq!(fs::read(&blob).unwrap(), b"a picture");
}

/// A sync client may be about to fill it.
#[cfg(unix)]
#[test]
fn an_empty_shard_of_the_synced_store_is_kept() {
    let s = shared();
    let shards = [s.a.cache_objects().join("ab").join("cd"), s.a.cache_transforms().join("ab").join("cd")];
    for shard in &shards {
        fs::create_dir_all(shard).unwrap();
    }
    sweep(&s.b);
    assert!(shards.iter().all(|shard| shard.is_dir()));
}

/// What an older moss copied of a source whose file has since left the folder.
#[cfg(unix)]
#[test]
fn the_last_copy_of_a_source_no_longer_in_the_folder_is_kept() {
    let s = shared();
    let oid = ObjectStore::new(s.a.cache_objects()).store_bytes(b"a photograph").unwrap();
    let copy = ObjectStore::new(s.a.cache_objects()).blob_path(&oid);
    sweep(&s.b);
    assert!(copy.exists());
}

/// A picture whose entry gives the wrong size. `original` is the file it is encoded from.
#[cfg(unix)]
fn convert_over_a_wrong_size(s: &Shared, original: &Path) -> (PathBuf, TransformRecord) {
    use crate::build::media::image::{convert_single_image, ImageCompressionConfig};
    let config = ImageCompressionConfig::default();
    let source = ObjectStore::hash_file(original).unwrap();
    let cache = TransformCache::for_site(&s.b);
    let oid = cache.objects().store_bytes(b"a's encode").unwrap();
    let entry = |params, size| TransformEntry { kept_for: None, validation: None, oid: oid.clone(), size, params };
    let record = TransformRecord {
        source_oid: source.clone(),
        source_size: 1,
        transforms: [
            ("image/webp".to_string(), entry(config.to_params(), 9999)),
            ("another computer's".to_string(), entry(serde_json::json!({}), 10)),
        ].into_iter().collect(),
    };
    cache.put(&record, RecordMode::Request).unwrap();
    let (staging, temp) = (s.b.project_root().join("staging"), s.b.project_root().join("temp"));
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&temp).unwrap();
    convert_single_image(original, &source, "photo.webp", &temp, &staging, cache.objects(), &cache, &config, None, None, &Default::default());
    let path = cache.record_path(&source);
    let after = serde_json::from_slice(&fs::read(&path).expect("the record is kept")).unwrap();
    (path, after)
}

#[cfg(unix)]
#[test]
fn an_entry_of_the_wrong_size_is_replaced_and_the_others_stay() {
    let s = shared();
    let original = s.a.project_root().join("photo.png");
    image::RgbImage::from_fn(64, 64, |x, y| image::Rgb([x as u8, y as u8, 7])).save(&original).unwrap();
    let (_, record) = convert_over_a_wrong_size(&s, &original);
    assert!(record.transforms.contains_key("another computer's"));
    let encoded = &record.transforms["image/webp"];
    assert_eq!(fs::metadata(TransformCache::for_site(&s.b).objects().blob_path(&encoded.oid)).unwrap().len(), encoded.size);
}

#[cfg(unix)]
#[test]
fn an_entry_of_the_wrong_size_stays_when_the_encode_fails() {
    let s = shared();
    let original = s.a.project_root().join("photo.png");
    fs::write(&original, b"not a picture").unwrap();
    let (path, record) = convert_over_a_wrong_size(&s, &original);
    assert!(path.is_file() && record.transforms.len() == 2);
}

fn names_under(dir: &Path) -> std::collections::BTreeSet<PathBuf> {
    walkdir::WalkDir::new(dir).follow_links(true).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| e.into_path()).collect()
}

/// A builds, B builds, sweeps and builds: nothing that was in the folder leaves it.
#[cfg(unix)]
#[test]
fn the_names_in_the_folder_never_shrink() {
    let s = shared();
    let history = ObjectStore::new(s.b.root().join("history").join("objects"));
    let kept = history.store_bytes(b"a published page").unwrap();
    fs::write(history.blob_path(&kept), b"a published pa").unwrap();
    let original = s.a.project_root().join("photo.png");
    fs::write(&original, b"not a picture").unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut check = |step: &str| {
        let now: std::collections::BTreeSet<PathBuf> = names_under(&s.b.store_dir()).union(&names_under(&s.b.root().join("history"))).cloned().collect();
        let gone: Vec<_> = seen.difference(&now).cloned().collect();
        assert!(gone.is_empty(), "{step} removed {gone:?}");
        seen = now;
    };
    let (_, unsynced) = encode(&s.a, &"ab".repeat(32), "webp", b"a's picture");
    encode(&s.a, &"cd".repeat(32), page_sources::SLOT_PAGE_TRANSFORM, b"a's page");
    fs::remove_file(unsynced).unwrap();
    check("A's build");
    convert_over_a_wrong_size(&s, &original);
    check("B's build");
    fs::write(s.b.cache_page_sources(), r#"{"index.html":"other"}"#).unwrap();
    sweep(&s.b);
    check("B's sweep");
    convert_over_a_wrong_size(&s, &original);
    assert!(history.ready_blob(&kept).is_none());
    check("B's second build");
}
