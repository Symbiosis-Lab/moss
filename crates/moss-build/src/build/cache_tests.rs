use crate::moss_paths::MossPaths;
use super::*;
use crate::build::stat::{mtime_is_racy, RACY_WRITE_EPSILON_SECS, ZERO_NANOS_TRUST_AGE_SECS};
use std::io::Write;

/// Helper: create a unique temp directory for each test.
fn make_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("moss_cache_tests")
        .join(name)
        .join(format!("{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create test dir");
    dir
}

/// Helper: write arbitrary content to a temp file and return its path.
fn write_temp_file(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    let path = dir.join(name);
    let mut f = fs::File::create(&path).expect("create temp file");
    f.write_all(content).expect("write temp file");
    path
}

// -----------------------------------------------------------------------
// ObjectStore tests
// -----------------------------------------------------------------------

#[test]
fn test_hash_file_known_content() {
    let dir = make_test_dir("hash_known");
    let path = write_temp_file(&dir, "hello.txt", b"hello world\n");

    let hash = ObjectStore::hash_file(&path).expect("hash_file");

    // SHA-256 of "hello world\n" (with newline).
    // $ printf 'hello world\n' | shasum -a 256
    // a948904f2f0f479b8f8197694b30184b0d2ed1c1cd2a1ec0fb85d299a192a447
    assert_eq!(
        hash,
        "a948904f2f0f479b8f8197694b30184b0d2ed1c1cd2a1ec0fb85d299a192a447"
    );
    assert_eq!(hash.len(), 64);
}

#[test]
fn hash_file_does_not_wait_for_the_cloud_on_an_ordinary_error() {
    // Only EDEADLK means "evicted, ask for it back". Every other failure —
    // here a missing file — must surface at once rather than burn the
    // 90-second materialization deadline on a file no download can produce.
    let dir = make_test_dir("hash_missing");
    let missing = dir.join("nope.bin");

    let start = std::time::Instant::now();
    let err = ObjectStore::hash_file(&missing).expect_err("missing file must fail");

    assert!(
        start.elapsed() < std::time::Duration::from_secs(2),
        "an ordinary error must not enter the materialize-and-poll wait"
    );
    assert!(err.contains("nope.bin"), "error names the file: {err}");
}

#[test]
fn test_store_file_creates_sharded_path() {
    let dir = make_test_dir("store_sharded");
    let objects_dir = dir.join("objects");
    let store = ObjectStore::new(objects_dir.clone());

    let src = write_temp_file(&dir, "data.bin", b"some content");
    let oid = store.store_file(&src).expect("store_file");

    let expected = objects_dir.join(&oid[..2]).join(&oid[2..4]).join(&oid);
    assert!(expected.exists(), "blob should exist at sharded path");
}

#[test]
fn test_store_file_idempotent() {
    let dir = make_test_dir("store_idempotent");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"idempotent content");
    let oid1 = store.store_file(&src).expect("first store");
    let oid2 = store.store_file(&src).expect("second store");

    assert_eq!(oid1, oid2, "same content should produce the same OID");
}

#[test]
fn test_get_path_missing() {
    let dir = make_test_dir("get_path_missing");
    let store = ObjectStore::new(dir.join("objects"));

    let fake_oid = "0000000000000000000000000000000000000000000000000000000000000000";
    assert!(store.get_path(fake_oid).is_none());
}

#[test]
fn test_get_path_exists() {
    let dir = make_test_dir("get_path_exists");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"get_path test");
    let oid = store.store_file(&src).expect("store_file");

    let path = store.get_path(&oid);
    assert!(path.is_some(), "get_path should return Some after store");
    assert!(path.unwrap().exists());
}

#[test]
fn test_get_path_rejects_zero_byte_blob() {
    let dir = make_test_dir("get_path_zero");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"non-empty content");
    let oid = store.store_file(&src).expect("store_file");

    // Simulate iCloud eviction: zero out the blob's content.
    // iCloud Drive can silently zero out file data to reclaim disk space.
    // When this happens, the file still exists on disk (passes exists())
    // but contains no data. get_path must reject these 0-byte blobs to
    // prevent cache hits on corrupt data.
    let blob_path = store.blob_path(&oid);
    fs::write(&blob_path, b"").expect("truncate to simulate eviction");

    assert!(
        store.get_path(&oid).is_none(),
        "get_path must return None for 0-byte blobs (iCloud eviction)"
    );
}

#[test]
#[cfg(unix)]
fn test_link_to_creates_independent_copy() {
    use std::os::unix::fs::MetadataExt;

    let dir = make_test_dir("link_independent");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"independent copy test content");
    let oid = store.store_file(&src).expect("store_file");

    let target = dir.join("output").join("linked_file");
    store.link_to(&oid, &target).expect("link_to");

    assert!(target.exists(), "target should exist after link_to");

    // Target must be an independent copy (different inode), NOT a hardlink.
    // Hardlinks share fate with iCloud eviction — when iCloud zeroes out a
    // file's data, all hardlinked copies become 0 bytes simultaneously.
    // Using fs::copy (which does COW cloning on APFS) creates an independent
    // inode that survives eviction of the source.
    let blob_ino = fs::metadata(store.blob_path(&oid))
        .expect("blob metadata")
        .ino();
    let target_ino = fs::metadata(&target).expect("target metadata").ino();

    assert_ne!(
        blob_ino, target_ino,
        "blob and target must have different inodes (independent copy, not hardlink)"
    );

    // Content should still match.
    let content = fs::read(&target).expect("read target");
    assert_eq!(content, b"independent copy test content");
}

#[test]
fn test_link_to_replaces_existing_target() {
    let dir = make_test_dir("link_replace");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"replace test content");
    let oid = store.store_file(&src).expect("store_file");

    // Create a pre-existing file at the target location.
    let target = dir.join("existing_file.txt");
    fs::write(&target, b"old content").expect("write old file");

    store.link_to(&oid, &target).expect("link_to");

    let content = fs::read(&target).expect("read target");
    assert_eq!(content, b"replace test content");
}

#[test]
fn test_link_to_creates_parent_dirs() {
    let dir = make_test_dir("link_parents");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"parent dir test");
    let oid = store.store_file(&src).expect("store_file");

    // Target is nested in directories that don't exist yet.
    let target = dir.join("a").join("b").join("c").join("output.bin");
    assert!(!target.parent().unwrap().exists());

    store.link_to(&oid, &target).expect("link_to");
    assert!(target.exists());
}

#[test]
fn test_link_to_writes_full_blob_no_tmp_leak() {
    // After a successful link_to, no `.tmp.` siblings remain in the
    // target's parent directory. The atomic temp+rename pattern must
    // clean up its own tmp file.
    let dir = make_test_dir("link_no_tmp_leak");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"hello world payload");
    let oid = store.store_file(&src).expect("store_file");

    let target = dir.join("out").join("hello.bin");
    store.link_to(&oid, &target).expect("link_to");

    assert_eq!(
        fs::read(&target).expect("read target"),
        b"hello world payload"
    );

    let stray: Vec<_> = fs::read_dir(target.parent().unwrap())
        .expect("read out dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
        .collect();
    assert!(stray.is_empty(), "leftover tmp files: {:?}", stray);
}

#[test]
fn test_link_to_overwrites_existing_zero_byte_target() {
    // The user's bug state: a 0-byte stub from a previous killed link_to.
    // The new link_to must replace it with the full blob.
    let dir = make_test_dir("link_overwrite_zero");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "data.bin", b"full content");
    let oid = store.store_file(&src).expect("store_file");

    let target = dir.join("out").join("stub.bin");
    fs::create_dir_all(target.parent().unwrap()).expect("mkdir");
    fs::File::create(&target).expect("create stub");
    assert_eq!(fs::metadata(&target).expect("stat stub").len(), 0);

    store.link_to(&oid, &target).expect("link_to");
    assert_eq!(fs::read(&target).expect("read target"), b"full content");
}

#[test]
fn test_blob_path_sharding() {
    let base = PathBuf::from("/cache/objects");
    let store = ObjectStore::new(base.clone());

    let oid = "abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890";
    let path = store.blob_path(oid);

    assert_eq!(path, base.join("ab").join("cd").join(oid));
}

// -----------------------------------------------------------------------
// ObjectStore::validate_blob tests
// -----------------------------------------------------------------------

#[test]
fn test_validate_blob_removes_zero_byte_blob() {
    let dir = make_test_dir("validate_zero");
    let store = ObjectStore::new(dir.join("objects"));
    let src = write_temp_file(&dir, "photo.jpg", b"real image data");
    let oid = store.store_file(&src).expect("store_file");
    let blob_path = store.blob_path(&oid);

    // Corrupt the blob to 0 bytes (simulating iCloud race).
    fs::write(&blob_path, b"").expect("truncate blob");
    assert_eq!(fs::metadata(&blob_path).unwrap().len(), 0);

    let result = store.validate_blob(&oid, 15);
    assert!(result.is_err(), "should reject 0-byte blob");
    assert!(!blob_path.exists(), "corrupt blob should be removed");
}

#[test]
fn test_validate_blob_accepts_healthy_blob() {
    let dir = make_test_dir("validate_healthy");
    let store = ObjectStore::new(dir.join("objects"));
    let src = write_temp_file(&dir, "photo.jpg", b"real image data");
    let oid = store.store_file(&src).expect("store_file");

    let result = store.validate_blob(&oid, 15);
    assert!(result.is_ok(), "healthy blob should validate");
    assert!(store.blob_path(&oid).exists(), "blob should still exist");
}

#[test]
fn test_validate_blob_accepts_zero_source_zero_blob() {
    let dir = make_test_dir("validate_zero_source");
    let store = ObjectStore::new(dir.join("objects"));
    let src = write_temp_file(&dir, "empty.txt", b"");
    let oid = store.store_file(&src).expect("store_file");

    // source_size=0 and blob_size=0 is valid (genuinely empty file).
    let result = store.validate_blob(&oid, 0);
    assert!(result.is_ok(), "0-byte source + 0-byte blob is valid");
}

// -----------------------------------------------------------------------
// ObjectStore::store_file self-healing tests
// -----------------------------------------------------------------------

#[test]
fn test_store_file_self_heals_zero_byte_blob() {
    let dir = make_test_dir("store_self_heal");
    let store = ObjectStore::new(dir.join("objects"));
    let src = write_temp_file(&dir, "photo.jpg", b"real image data");
    let oid = store.store_file(&src).expect("first store");
    let blob_path = store.blob_path(&oid);

    // Corrupt the blob to 0 bytes.
    fs::write(&blob_path, b"").expect("truncate");
    assert_eq!(fs::metadata(&blob_path).unwrap().len(), 0);

    // Re-storing should self-heal: detect corrupt, remove, re-copy.
    let oid2 = store.store_file(&src).expect("re-store should succeed");
    assert_eq!(oid, oid2, "OID should be the same");
    let blob_size = fs::metadata(&blob_path).unwrap().len();
    assert_eq!(blob_size, 15, "blob should be re-stored with correct size");
}

#[test]
fn test_store_file_genuinely_empty_is_fine() {
    let dir = make_test_dir("store_zero_copy");
    let store = ObjectStore::new(dir.join("objects"));
    let empty_src = write_temp_file(&dir, "empty.txt", b"");
    let result = store.store_file(&empty_src);
    assert!(result.is_ok(), "genuinely empty file should store fine");
}

// -----------------------------------------------------------------------
// ObjectStore::link_to 0-byte rejection test
// -----------------------------------------------------------------------

#[test]
fn test_link_to_rejects_zero_byte_blob() {
    let dir = make_test_dir("link_zero");
    let store = ObjectStore::new(dir.join("objects"));
    let src = write_temp_file(&dir, "photo.jpg", b"real image data");
    let oid = store.store_file(&src).expect("store_file");
    let blob_path = store.blob_path(&oid);

    // Corrupt the blob to 0 bytes.
    fs::write(&blob_path, b"").expect("truncate");

    let target = dir.join("output").join("photo.jpg");
    let result = store.link_to(&oid, &target);
    assert!(result.is_err(), "link_to should reject 0-byte blob");
    assert!(!target.exists(), "target should not be created");
}

/// Verify that link_to checks the byte count returned by fs::copy.
///
/// Background: On iCloud Drive, fs::copy can silently produce truncated
/// copies (e.g. 1 MiB instead of 99 MiB) when the source blob is being
/// downloaded. Without verification, the truncated copy persists in the
/// canonical dir and the fast-path perpetuates it across rebuilds.
/// See: fix/video-truncation-fast-path
#[test]
fn test_link_to_verifies_copy_size() {
    let dir = make_test_dir("link_verify_size");
    let store = ObjectStore::new(dir.join("objects"));
    let content = b"content that should be fully copied";
    let src = write_temp_file(&dir, "data.bin", content);
    let oid = store.store_file(&src).expect("store_file");

    let target = dir.join("output").join("data.bin");
    store
        .link_to(&oid, &target)
        .expect("link_to should succeed");

    // Verify the target has the exact same size as the blob.
    let blob_size = fs::metadata(store.blob_path(&oid)).unwrap().len();
    let target_size = fs::metadata(&target).unwrap().len();
    assert_eq!(
        blob_size, target_size,
        "link_to target must match blob size exactly"
    );
}

// -----------------------------------------------------------------------
// TransformCache tests
// -----------------------------------------------------------------------

#[test]
fn test_transform_cache_roundtrip() {
    let dir = make_test_dir("transform_roundtrip");
    let objects = ObjectStore::new(dir.join("objects"));
    let cache = TransformCache::new(dir.join("transforms"), objects);

    let mut transforms = HashMap::new();
    transforms.insert(
        "thumbnail".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: "bbbb".repeat(16),
            size: 1024,
            params: serde_json::json!({"width": 200}),
        },
    );

    let record = TransformRecord {
        source_oid: "aaaa".repeat(16),
        source_size: 5000,
        transforms,
    };

    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    let loaded = cache.get_with(&record.source_oid, crate::build::cache::RecordMode::Request);
    assert!(loaded.is_some(), "get should return the record we put");
    assert_eq!(loaded.unwrap(), record);
}

#[test]
fn test_record_path_replaces_colon() {
    // `:` is the NTFS alternate-data-stream separator and can't appear in an
    // ordinary Windows path component. Real transform keys carry it in two
    // shapes — `xxh3:<hash>` and `stat:<relative_path>:<size>:<mtime>` — so
    // exercise both.
    let cache = TransformCache::new(
        PathBuf::from("/cache/transforms"),
        ObjectStore::new(PathBuf::from("/cache/objects")),
    );

    for oid in ["xxh3:5af3d592d3825d67", "stat:隨筆.md:1234:5678"] {
        let path = cache.record_path(oid);
        assert!(
            !path.to_string_lossy().contains(':'),
            "record path for {:?} must not contain ':' (illegal on NTFS): {}",
            oid,
            path.display()
        );
    }
}

#[test]
fn test_find_cached_output_hit() {
    let dir = make_test_dir("find_hit");
    let store = ObjectStore::new(dir.join("objects"));

    // Store a file so there's a real blob for the output OID.
    let src = write_temp_file(&dir, "output.bin", b"transformed output");
    let output_oid = store.store_file(&src).expect("store output");

    // Store the source file too.
    let source_src = write_temp_file(&dir, "source.bin", b"original source");
    let source_oid = ObjectStore::hash_file(&source_src).expect("hash source");

    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );

    let params = serde_json::json!({"width": 200});
    let mut transforms = HashMap::new();
    transforms.insert(
        "thumbnail".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: output_oid.clone(),
            size: 18,
            params: params.clone(),
        },
    );

    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: 15,
        transforms,
    };
    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    let result = cache.find_cached_output(&source_oid, "thumbnail", &params, crate::build::cache::RecordMode::Request);
    assert_eq!(result, Some(output_oid));
}

#[test]
fn test_find_cached_output_params_mismatch() {
    let dir = make_test_dir("find_params_mismatch");
    let store = ObjectStore::new(dir.join("objects"));

    let src = write_temp_file(&dir, "output.bin", b"transformed output");
    let output_oid = store.store_file(&src).expect("store output");

    let source_src = write_temp_file(&dir, "source.bin", b"original source");
    let source_oid = ObjectStore::hash_file(&source_src).expect("hash source");

    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );

    let stored_params = serde_json::json!({"width": 200});
    let query_params = serde_json::json!({"width": 400});

    let mut transforms = HashMap::new();
    transforms.insert(
        "thumbnail".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: output_oid,
            size: 18,
            params: stored_params,
        },
    );

    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: 15,
        transforms,
    };
    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    let result = cache.find_cached_output(&source_oid, "thumbnail", &query_params, crate::build::cache::RecordMode::Request);
    assert!(result.is_none(), "different params should not match");
}

#[test]
fn test_find_cached_output_blob_missing() {
    let dir = make_test_dir("find_blob_missing");

    // We intentionally do NOT store a blob for the output OID.
    let fake_output_oid = "cccc".repeat(16);

    let source_src = write_temp_file(&dir, "source.bin", b"original source");
    let source_oid = ObjectStore::hash_file(&source_src).expect("hash source");

    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );

    let params = serde_json::json!({"width": 200});
    let mut transforms = HashMap::new();
    transforms.insert(
        "thumbnail".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: fake_output_oid,
            size: 0,
            params: params.clone(),
        },
    );

    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: 15,
        transforms,
    };
    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    let result = cache.find_cached_output(&source_oid, "thumbnail", &params, crate::build::cache::RecordMode::Request);
    assert!(
        result.is_none(),
        "should return None when blob is missing from object store"
    );
}

#[test]
fn test_find_cached_output_rejects_zero_byte_blob() {
    let dir = make_test_dir("find_zero_blob");
    let store = ObjectStore::new(dir.join("objects"));

    // Store a real blob, then zero it out to simulate iCloud eviction.
    let output_src = write_temp_file(&dir, "output.mp4", b"video data here");
    let output_oid = store.store_file(&output_src).expect("store output");

    let source_src = write_temp_file(&dir, "source.mov", b"source video");
    let source_oid = ObjectStore::hash_file(&source_src).expect("hash source");

    let cache = TransformCache::new(dir.join("transforms"), store);

    let params = serde_json::json!({"crf": 18});
    let mut transforms = HashMap::new();
    transforms.insert(
        "video/mp4".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: output_oid.clone(),
            size: 15,
            params: params.clone(),
        },
    );

    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: 12,
        transforms,
    };
    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    // Verify cache hit works before eviction.
    assert!(
        cache
            .find_cached_output(&source_oid, "video/mp4", &params, crate::build::cache::RecordMode::Request)
            .is_some(),
        "should find cached output before eviction"
    );

    // Simulate iCloud eviction: zero out the blob.
    let blob_path = cache.objects.blob_path(&output_oid);
    fs::write(&blob_path, b"").expect("truncate to simulate eviction");

    // After eviction, find_cached_output must return None (not a stale hit).
    let result = cache.find_cached_output(&source_oid, "video/mp4", &params, crate::build::cache::RecordMode::Request);
    assert!(
        result.is_none(),
        "find_cached_output must reject 0-byte blobs (iCloud eviction)"
    );
}

#[test]
fn test_find_cached_output_no_record() {
    let dir = make_test_dir("find_no_record");
    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );

    let fake_oid = "dddd".repeat(16);
    let params = serde_json::json!({"width": 200});

    let result = cache.find_cached_output(&fake_oid, "thumbnail", &params, crate::build::cache::RecordMode::Request);
    assert!(result.is_none(), "should return None when no record exists");
}

#[test]
fn test_transform_cache_remove() {
    let dir = make_test_dir("transform_remove");
    let store = ObjectStore::new(dir.join("objects"));

    // Store a file so there's a real blob for the output OID.
    let src = write_temp_file(&dir, "output.bin", b"remove test output");
    let output_oid = store.store_file(&src).expect("store output");

    // Hash a source file.
    let source_src = write_temp_file(&dir, "source.bin", b"remove test source");
    let source_oid = ObjectStore::hash_file(&source_src).expect("hash source");

    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );

    let params = serde_json::json!({"width": 200});
    let mut transforms = HashMap::new();
    transforms.insert(
        "thumbnail".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: output_oid.clone(),
            size: 18,
            params: params.clone(),
        },
    );

    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: 18,
        transforms,
    };
    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    // Verify the record exists before removal.
    assert!(
        cache.get_with(&source_oid, crate::build::cache::RecordMode::Request).is_some(),
        "record should exist after put"
    );

    // Remove the record.
    cache.remove(&source_oid).expect("remove");

    // Verify get() returns None after removal.
    assert!(
        cache.get_with(&source_oid, crate::build::cache::RecordMode::Request).is_none(),
        "record should be gone after remove"
    );

    // Removing a non-existent record should be a no-op (no error).
    let fake_oid = "eeee".repeat(16);
    cache
        .remove(&fake_oid)
        .expect("removing non-existent record should succeed");
}

// -----------------------------------------------------------------------
// ObjectStore::store_bytes tests
// -----------------------------------------------------------------------

#[test]
fn test_store_bytes_roundtrip() {
    let dir = make_test_dir("store_bytes_rt");
    let store = ObjectStore::new(dir.join("objects"));

    let data = b"hello from store_bytes";
    let oid = store.store_bytes(data).expect("store_bytes");
    assert_eq!(oid.len(), 64, "OID should be 64 hex chars");

    // Blob should exist and match content.
    let blob_path = store.get_path(&oid).expect("blob should exist");
    let on_disk = fs::read(blob_path).expect("read blob");
    assert_eq!(on_disk, data);
}

/// A pending write the filesystem refuses must say what state the shard
/// directory is in: the warning that prints this error is the only place a
/// failed store is diagnosed.
#[cfg(unix)]
#[test]
fn a_refused_pending_write_names_the_shard_directory_state() {
    use std::os::unix::fs::PermissionsExt;

    /// Gives the directory its write bit back so the temp tree can be removed.
    struct Unlock(PathBuf);
    impl Drop for Unlock {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }

    let dir = make_test_dir("refused_pending_write");
    let store = ObjectStore::new(dir.join("objects"));
    let shard = store.blob_path(&format!("{:x}", Sha256::digest(b"refused bytes"))).parent().unwrap().to_path_buf();
    fs::create_dir_all(&shard).unwrap();
    fs::set_permissions(&shard, fs::Permissions::from_mode(0o555)).unwrap();
    let _unlock = Unlock(shard);

    let from_bytes = store.store_bytes(b"refused bytes").expect_err("the write is refused");
    let source = write_temp_file(&dir, "src.bin", b"refused bytes");
    let from_file = store.store_file(&source).expect_err("the write is refused");

    for err in [from_bytes, from_file] {
        assert!(err.contains("pending"), "still says what failed: {err}");
        assert!(err.contains("shard dir exists=true"), "carries the shard state: {err}");
        assert!(err.contains("dataless=false"), "carries the shard state: {err}");
    }
}

#[test]
fn test_store_bytes_idempotent() {
    let dir = make_test_dir("store_bytes_idemp");
    let store = ObjectStore::new(dir.join("objects"));

    let data = b"same content twice";
    let oid1 = store.store_bytes(data).expect("first");
    let oid2 = store.store_bytes(data).expect("second");
    assert_eq!(oid1, oid2);
}

#[test]
fn test_store_bytes_json_blob() {
    let dir = make_test_dir("store_bytes_json");
    let store = ObjectStore::new(dir.join("objects"));

    let meta = CachedMediaMeta {
        dimensions: Some((1920, 1080)),
        dominant_color: Some("#ff5733".to_string()),
        lqip_data_uri: None,
        is_animated: false,
    };
    let json = serde_json::to_vec(&meta).expect("serialize");
    let oid = store.store_bytes(&json).expect("store");

    // Read back and deserialize.
    let blob = store.get_path(&oid).expect("blob exists");
    let raw = fs::read(blob).expect("read");
    let loaded: CachedMediaMeta = serde_json::from_slice(&raw).expect("deser");
    assert_eq!(loaded, meta);
}

// -----------------------------------------------------------------------
// HashIndex tests
// -----------------------------------------------------------------------

/// A full stat record, as `FileStat::of` builds one on unix: every field present.
fn stat(size: u64, mtime: u64) -> FileStat {
    FileStat { size, mtime, mtime_nanos: Some(250_000_000), ctime: Some(1_700_000_005), ctime_nanos: Some(500_000_000), inode: Some(77) }
}

#[test]
fn test_hash_index_new_is_empty() {
    let idx = HashIndex::new();
    assert!(idx.entries.is_empty());
}

#[test]
fn test_hash_index_update_and_lookup_hit() {
    let mut idx = HashIndex::new();
    idx.update("photo.jpg".to_string(), &stat(1024, 1700000000), "abcd1234".to_string());

    // Same stat record → cache hit.
    assert_eq!(idx.lookup("photo.jpg", &stat(1024, 1700000000)), Some("abcd1234"));
}

#[test]
fn test_hash_index_lookup_miss_not_present() {
    let idx = HashIndex::new();
    assert!(idx.lookup("nonexistent.jpg", &stat(0, 0)).is_none());
}

/// Every field of the record is part of the key: a file that differs from what was
/// hashed in ANY of them — a same-size rewrite in the same second differs in the
/// sub-second mtime alone — must miss.
#[test]
fn a_lookup_misses_when_any_one_field_of_the_stat_record_differs() {
    let recorded = stat(1024, 1700000000);
    let mut idx = HashIndex::new();
    idx.update("photo.jpg".to_string(), &recorded, "abcd1234".to_string());
    assert_eq!(idx.lookup("photo.jpg", &recorded), Some("abcd1234"), "premise: the record itself hits");

    let variants = [
        ("size", FileStat { size: 1025, ..recorded }),
        ("mtime", FileStat { mtime: 1700000001, ..recorded }),
        ("sub-second mtime", FileStat { mtime_nanos: Some(250_000_001), ..recorded }),
        ("ctime", FileStat { ctime: Some(1_700_000_006), ..recorded }),
        ("sub-second ctime", FileStat { ctime_nanos: Some(500_000_001), ..recorded }),
        ("inode", FileStat { inode: Some(78), ..recorded }),
    ];
    for (field, changed) in variants {
        assert!(
            idx.lookup("photo.jpg", &changed).is_none(),
            "a file whose {field} differs from the hashed one must not reuse its hash"
        );
    }
}

/// Missing precision fails OPEN: a fact the entry never recorded, or the file no
/// longer reports, is a miss — never a hit on what remains. ctime and inode are the
/// exception the crate already makes (`identity_disagrees`): a platform that has
/// neither, on either side, must not lose the index for good.
#[test]
fn a_missing_subsecond_mtime_never_hits_but_a_missing_ctime_or_inode_does() {
    let full = stat(1024, 1700000000);
    let mut idx = HashIndex::new();
    idx.update("photo.jpg".to_string(), &full, "abcd1234".to_string());

    // The file reports no sub-second mtime: nothing to compare, so nothing to trust.
    assert!(idx.lookup("photo.jpg", &FileStat { mtime_nanos: None, ..full }).is_none());

    // The entry has none (recorded by a caller that had only whole seconds): None on
    // both sides is not agreement.
    idx.update_whole_second("clip.mov".to_string(), 1024, 1700000000, "abcd1234".to_string());
    assert!(idx.lookup("clip.mov", &FileStat::whole_second(1024, 1700000000)).is_none());
    assert!(idx.lookup("clip.mov", &full).is_none());

    // ctime / inode: absence on either side is agreement.
    assert_eq!(idx.lookup("photo.jpg", &FileStat { ctime: None, ctime_nanos: None, inode: None, ..full }), Some("abcd1234"));

    // A ctime both sides report, without its sub-second part on one (an entry from
    // before the field existed): whole seconds cannot prove it, so a miss.
    idx.update("old.jpg".to_string(), &FileStat { ctime_nanos: None, ..full }, "abcd1234".to_string());
    assert!(idx.lookup("old.jpg", &full).is_none());
}

/// A coarse-timestamp filesystem (exFAT/FAT, older SMB/NFS, some FUSE mounts) reports
/// a sub-second mtime field but always rounds it to zero — `Some(0)`, not `None` — so
/// an entry that does not say when it was read must treat an exact-zero reading as
/// "resolution unknown" and fail open, the same as a missing one, rather than trusting
/// `0 == 0` as proof of the same instant.
#[test]
fn a_zero_subsecond_mtime_fails_open_like_a_missing_one() {
    let recorded = FileStat { mtime_nanos: Some(0), ..stat(1024, 1700000000) };
    let mut idx = HashIndex::new();
    idx.update("photo.jpg".to_string(), &recorded, "abcd1234".to_string());

    // A same-size rewrite within the same coarse tick: size, whole-second mtime, ctime
    // and inode may all still agree (or be absent), but the sub-second field on both
    // sides is exact zero — a re-hash, not a hit.
    let rewritten = FileStat { mtime_nanos: Some(0), ..recorded };
    assert!(idx.lookup("photo.jpg", &rewritten).is_none(), "exact-zero nanos on both sides must miss, not hit");
}

/// The counterpart to the zero-nanos guard: a genuine non-zero sub-second reading
/// (what APFS, ext4 and NTFS normally report) still hits exactly as before.
#[test]
fn a_nonzero_subsecond_mtime_still_hits() {
    let recorded = stat(1024, 1700000000);
    assert_ne!(recorded.mtime_nanos, Some(0), "premise: the shared fixture uses a non-zero nanos value");
    let mut idx = HashIndex::new();
    idx.update("photo.jpg".to_string(), &recorded, "abcd1234".to_string());

    assert_eq!(idx.lookup("photo.jpg", &recorded), Some("abcd1234"));
}

/// The shared rule's clock boundaries, pinned for both kinds of stamp: a real
/// sub-second mtime needs no clock; an exact-zero one is trusted only when more than
/// the skew margin older than the read, never at the boundary, never with no clock,
/// and never when dated in the future. The racy window is two-sided and inclusive.
#[test]
fn the_stat_rule_trusts_a_zero_subsecond_mtime_only_well_before_its_recording() {
    const E: u64 = RACY_WRITE_EPSILON_SECS;
    const M: u64 = ZERO_NANOS_TRUST_AGE_SECS;
    let precise = stat(1024, 10_000);
    let coarse = FileStat { mtime_nanos: Some(0), ..precise };
    let vouches = |s: FileStat, at| s.vouches_for(&s, at);

    for at in [None, Some(10_000), Some(10_000 + E), Some(10_000 - E), Some(50_000)] {
        assert!(vouches(precise, at), "a real sub-second match needs no clock ({at:?})");
    }
    assert!(!vouches(coarse, None), "no clock: the gap cannot be shown");
    assert!(!vouches(coarse, Some(10_000)), "read in the same tick");
    assert!(!vouches(coarse, Some(10_000 + E + 1)), "past the racy window, but inside a skewed server clock's reach");
    assert!(!vouches(coarse, Some(10_000 + M)), "the boundary is inclusive");
    assert!(vouches(coarse, Some(10_000 + M + 1)), "older than the read by more than the margin");
    assert!(!vouches(coarse, Some(10_000 - E - 1)), "a future stamp the clock could still reach");

    let coarse_ctime = FileStat { ctime: Some(10_000), ctime_nanos: Some(0), ..precise };
    assert!(!vouches(coarse_ctime, None), "a zero sub-second ctime with no clock");
    assert!(!vouches(coarse_ctime, Some(10_000 + M)), "a zero sub-second ctime inside the margin");
    assert!(vouches(coarse_ctime, Some(10_000 + M + 1)), "a ctime cannot be set back, so an old one is proof");

    assert!(!mtime_is_racy(1000, None), "no clock, nothing suspect");
    assert!(mtime_is_racy(1000, Some(1000 + E)), "inclusive after");
    assert!(mtime_is_racy(1000 + E, Some(1000)), "inclusive before: a write just after the read");
    assert!(!mtime_is_racy(1000, Some(1000 + E + 1)));
    assert!(!mtime_is_racy(2000, Some(1000)), "far in the future is not racy");
}

/// The case the zero-nanos guard exists for, kept: a file read within the window of
/// its own mtime, then rewritten same-size in the same coarse tick, reads identically
/// on every field — it must be re-hashed, clock or no clock.
#[test]
fn a_same_tick_rewrite_of_a_zero_subsecond_mtime_read_inside_the_window_misses() {
    let recorded = FileStat { mtime_nanos: Some(0), ..stat(1024, 1700000000) };
    let mut idx = HashIndex::new();
    idx.update_read_at("photo.jpg".to_string(), &recorded, "abcd1234".to_string(), Some(1700000001));

    let rewritten = FileStat { mtime_nanos: Some(0), ..recorded };
    assert!(idx.lookup("photo.jpg", &rewritten).is_none(), "read one second after the mtime: racy, re-hash");
}

/// A ZIP extraction or `rsync -a` leaves exact-zero sub-second mtimes on a filesystem
/// that could record real ones. An entry read long after such a stamp can never be
/// matched by a later write, so it hits — the fast path the zero-nanos guard alone
/// took away from every such file on every build.
#[test]
fn a_zero_subsecond_mtime_read_well_after_it_hits() {
    let recorded = FileStat { mtime_nanos: Some(0), ..stat(1024, 1700000000) };
    let mut idx = HashIndex::new();
    idx.update_read_at("photo.jpg".to_string(), &recorded, "abcd1234".to_string(), Some(1700000000 + ZERO_NANOS_TRUST_AGE_SECS + 1));

    assert_eq!(idx.lookup("photo.jpg", &recorded), Some("abcd1234"));
}

/// An index written before entries carried a recording time loads, keeps its fast
/// path for real sub-second stamps, and fails open on exact-zero ones — the behaviour
/// it had before the field existed, never an upgrade to trusting. An entry from before
/// the sub-second ctime existed is no proof either, so it is hashed once.
#[test]
fn an_index_without_recording_times_never_trusts_a_zero_subsecond_mtime() {
    let dir = make_test_dir("hash_idx_no_recorded_at");
    let path = dir.join("hash-index.json");
    let entry = |nanos: u32| serde_json::json!({
        "size": 1024, "mtime": 1700000000u64, "mtime_nanos": nanos, "ctime": 1_700_000_005i64, "ctime_nanos": 500_000_000u32, "inode": 77, "content_hash": "abcd1234"
    });
    let mut older = entry(250_000_000);
    older.as_object_mut().unwrap().remove("ctime_nanos");
    fs::write(&path, serde_json::json!({ "entries": { "coarse.jpg": entry(0), "precise.jpg": entry(250_000_000), "older.jpg": older } }).to_string()).unwrap();

    let idx = HashIndex::load(&path);
    assert_eq!(idx.entries["coarse.jpg"].recorded_at, None, "premise: the old format has no recording time");
    assert!(idx.lookup("coarse.jpg", &FileStat { mtime_nanos: Some(0), ..stat(1024, 1700000000) }).is_none());
    assert_eq!(idx.lookup("precise.jpg", &stat(1024, 1700000000)), Some("abcd1234"));
    assert!(idx.lookup("older.jpg", &stat(1024, 1700000000)).is_none());
}

/// `resolve` is what records the clock: a local file whose mtime carries exact-zero
/// nanoseconds and is long past is hashed once, then answered from the index.
#[test]
fn resolve_records_its_clock_so_an_old_zero_subsecond_stamp_is_hashed_once() {
    let dir = make_test_dir("hash_idx_resolve_coarse");
    let file = write_temp_file(&dir, "pic.png", b"extracted from an archive");
    let old = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() - 3 * ZERO_NANOS_TRUST_AGE_SECS;
    fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(old)).unwrap();

    let reads = std::cell::Cell::new(0);
    let hash = |p: &Path| { reads.set(reads.get() + 1); ObjectStore::hash_file(p) };
    let mut idx = HashIndex::new();
    let first = idx.resolve_with(&file, "pic.png", &hash, |_| false).unwrap();
    let second = idx.resolve_with(&file, "pic.png", &hash, |_| false).unwrap();

    assert_eq!(first, second);
    assert_eq!(reads.get(), 1, "an old exact-zero stamp read now must be trusted the second time");
}

/// The video path's rule is unchanged: size + whole-second mtime, blind to the rest,
/// and what it records carries no sub-second field for `lookup` to trust.
#[test]
fn the_whole_second_pair_keeps_its_old_rule_and_its_old_serialized_form() {
    let mut idx = HashIndex::new();
    idx.update_whole_second("clip.mov".to_string(), 4096, 1700000000, "vvvv".to_string());

    assert_eq!(idx.lookup_whole_second("clip.mov", 4096, 1700000000), Some("vvvv"));
    assert!(idx.lookup_whole_second("clip.mov", 4097, 1700000000).is_none());
    assert!(idx.lookup_whole_second("clip.mov", 4096, 1700000001).is_none());
    // A full-stat entry is still visible to it.
    idx.update("pic.png".to_string(), &stat(10, 20), "pppp".to_string());
    assert_eq!(idx.lookup_whole_second("pic.png", 10, 20), Some("pppp"));

    // Nothing but the three original keys, so an index a video was recorded in reads
    // exactly as it did before the stat record existed.
    let json = serde_json::to_value(&idx.entries["clip.mov"]).unwrap();
    assert_eq!(json, serde_json::json!({ "size": 4096, "mtime": 1700000000, "content_hash": "vvvv" }));
}

#[test]
fn test_hash_index_save_load_roundtrip() {
    let dir = make_test_dir("hash_idx_rt");
    let path = dir.join("hash-index.json");

    let mut idx = HashIndex::new();
    idx.update("a.jpg".to_string(), &stat(100, 1000), "aaaa".to_string());
    idx.update("b.mp4".to_string(), &stat(200, 2000), "bbbb".to_string());
    idx.save(&path).expect("save");

    let loaded = HashIndex::load(&path);
    assert_eq!(loaded.entries.len(), 2);
    assert_eq!(loaded.lookup("a.jpg", &stat(100, 1000)), Some("aaaa"));
    assert_eq!(loaded.lookup("b.mp4", &stat(200, 2000)), Some("bbbb"));
}

/// An index the previous version wrote — entries of `size`, `mtime` and
/// `content_hash` only — loads without error through both loaders, its entries
/// miss the full-stat lookup, and hashing the file rewrites the entry in the new
/// format. No migration, no schema version.
#[test]
fn an_index_written_before_the_stat_record_existed_loads_misses_and_is_rewritten() {
    let dir = make_test_dir("hash_idx_old_format");
    let file = write_temp_file(&dir, "pic.png", b"the bytes as they are now");
    let now = FileStat::of(&fs::metadata(&file).unwrap());

    // The old format, with an entry that the OLD lookup would have trusted: same size,
    // same whole second — and a hash that is wrong for these bytes.
    let old_index = serde_json::json!({
        "entries": { "pic.png": { "size": now.size, "mtime": now.mtime, "content_hash": "stale" } }
    });
    let path = dir.join("hash-index.json");
    fs::write(&path, old_index.to_string()).unwrap();

    let loaded = HashIndex::load(&path);
    assert_eq!(loaded.entries.len(), 1, "an old-format index must load, not be discarded as corrupt");
    let strict = HashIndex::load_strict(&path).expect("the GC's strict loader must accept it too");
    assert_eq!(strict.map(|i| i.entries.len()), Some(1));
    assert!(loaded.lookup("pic.png", &now).is_none(), "an entry with no sub-second field must miss");

    let mut idx = loaded;
    let hash = idx.resolve(&file, "pic.png").unwrap();
    assert_ne!(hash, "stale", "the stale hash must not survive");
    assert_eq!(hash, ObjectStore::hash_file(&file).unwrap());
    assert_eq!(idx.lookup("pic.png", &now), Some(hash.as_str()), "the entry is rewritten in the new format");
}

/// An index written by THIS version still loads in the previous one: it ignores the
/// fields it does not know (asserted here as "the new fields are additive JSON keys").
#[test]
fn a_full_stat_entry_only_adds_keys_to_the_old_format() {
    let mut idx = HashIndex::new();
    idx.update("pic.png".to_string(), &stat(10, 20), "pppp".to_string());
    let json = serde_json::to_value(&idx.entries["pic.png"]).unwrap();
    let object = json.as_object().unwrap();
    for original in ["size", "mtime", "content_hash"] {
        assert!(object.contains_key(original), "the original key {original} must still be written");
    }
    assert_eq!(object.len(), 7);
}

#[test]
fn test_hash_index_load_missing_file_returns_empty() {
    let idx = HashIndex::load(Path::new("/nonexistent/hash-index.json"));
    assert!(idx.entries.is_empty());
}

#[test]
fn test_hash_index_load_corrupt_file_returns_empty() {
    let dir = make_test_dir("hash_idx_corrupt");
    let path = dir.join("hash-index.json");
    fs::write(&path, "not valid json{{{").expect("write corrupt");

    let idx = HashIndex::load(&path);
    assert!(idx.entries.is_empty());
}

#[test]
fn test_hash_index_stale_entries_pruned() {
    // Simulates the scan flow: only entries seen this scan survive.
    let mut old_idx = HashIndex::new();
    old_idx.update("kept.jpg".to_string(), &stat(100, 1000), "aaaa".to_string());
    old_idx.update("deleted.jpg".to_string(), &stat(200, 2000), "bbbb".to_string());

    // During a scan, we build a NEW index containing only seen files.
    let mut new_idx = HashIndex::new();
    // "kept.jpg" is seen again, carry over its entry.
    if old_idx.lookup("kept.jpg", &stat(100, 1000)).is_some() {
        new_idx.carry_forward(&old_idx, "kept.jpg");
    }
    // "deleted.jpg" is NOT seen, so it doesn't get carried over.

    assert_eq!(new_idx.entries.len(), 1);
    assert!(new_idx.lookup("kept.jpg", &stat(100, 1000)).is_some());
    assert!(new_idx.lookup("deleted.jpg", &stat(200, 2000)).is_none());
}

/// A carried-forward entry is the entry as recorded, not the hit re-stamped with the
/// file's current stat: a whole-second hit is not proof of anything finer, and
/// re-stamping it would launder it into an entry the full-stat lookup trusts.
#[test]
fn carrying_an_entry_forward_never_upgrades_it() {
    let mut old_idx = HashIndex::new();
    old_idx.update_whole_second("clip.mov".to_string(), 4096, 1700000000, "vvvv".to_string());

    let mut new_idx = HashIndex::new();
    new_idx.carry_forward(&old_idx, "clip.mov");
    new_idx.carry_forward(&old_idx, "never-recorded.mov");

    assert_eq!(new_idx.entries, old_idx.entries);
    assert!(new_idx.lookup("clip.mov", &stat(4096, 1700000000)).is_none());
}

/// `resolve` is the one place that turns a file into a hash through the index: a hit
/// is trusted without reading the file, and a rewrite that keeps the size and the
/// whole second — but not the instant inside it — is hashed, not trusted.
#[test]
fn resolve_hashes_a_same_size_rewrite_in_the_same_second_instead_of_trusting_the_index() {
    let dir = make_test_dir("hash_idx_resolve_rewrite");
    let file = write_temp_file(&dir, "pic.png", b"first version!");
    let first = ObjectStore::hash_file(&file).unwrap();

    let mut idx = HashIndex::new();
    assert_eq!(idx.resolve(&file, "pic.png").unwrap(), first);
    // Unchanged: the entry is trusted (a planted hash comes back, proving the file
    // was not read).
    idx.entries.get_mut("pic.png").unwrap().content_hash = "planted".to_string();
    assert_eq!(idx.resolve(&file, "pic.png").unwrap(), "planted");

    // Same size, different bytes, same wall-clock second, another instant in it.
    let before = fs::metadata(&file).unwrap().modified().unwrap();
    fs::write(&file, b"second version").unwrap();
    assert_eq!(fs::metadata(&file).unwrap().len(), 14, "premise: same size");
    FileStat::stamp_in_the_second_of(&file, before);

    let second = idx.resolve(&file, "pic.png").unwrap();
    assert_ne!(second, "planted", "the rewrite must not be answered from the index");
    assert_eq!(second, ObjectStore::hash_file(&file).unwrap());
}

/// Replace-via-rename — the atomic-save pattern — with size and mtime carried over
/// exactly: only the inode says the file is a different one.
#[cfg(unix)]
#[test]
fn resolve_hashes_a_file_replaced_by_rename_even_when_size_and_mtime_survive() {
    let dir = make_test_dir("hash_idx_resolve_inode");
    let file = write_temp_file(&dir, "pic.png", b"first version!");
    let at = fs::metadata(&file).unwrap().modified().unwrap();

    let mut idx = HashIndex::new();
    idx.resolve(&file, "pic.png").unwrap();
    idx.entries.get_mut("pic.png").unwrap().content_hash = "planted".to_string();

    let replacement = write_temp_file(&dir, "pic.png.new", b"second version");
    fs::File::options().write(true).open(&replacement).unwrap().set_modified(at).unwrap();
    fs::rename(&replacement, &file).unwrap();
    let after = fs::metadata(&file).unwrap();
    assert_eq!((after.len(), after.modified().unwrap()), (14, at), "premise: size and mtime survive the replacement");

    assert_ne!(idx.resolve(&file, "pic.png").unwrap(), "planted", "a different inode must not reuse the hash");
}

/// The stat is taken before the bytes are read (`HashIndex::update`): a write landing
/// during the read then leaves an entry the file no longer matches, where the other
/// order pairs the new file's stat with the old bytes' hash and vouches for it. The
/// hasher is injected so the write lands exactly between the two.
#[test]
fn resolve_with_records_the_stat_the_file_had_before_it_was_read() {
    let dir = make_test_dir("hash_idx_resolve_stat_first");
    let file = write_temp_file(&dir, "pic.png", b"first version!");
    let mut idx = HashIndex::new();

    let hash = idx
        .resolve_with(
            &file,
            "pic.png",
            |path| {
                let read = ObjectStore::hash_file(path);
                fs::write(path, b"rewritten while it was being hashed").unwrap();
                read
            },
            |_| false,
        )
        .unwrap();

    let probe = write_temp_file(&dir, "probe", b"first version!");
    assert_eq!(hash, ObjectStore::hash_file(&probe).unwrap(), "the hash is of the bytes that were read");
    let now = FileStat::of(&fs::metadata(&file).unwrap());
    assert!(idx.lookup("pic.png", &now).is_none(), "the index vouches for the rewritten file with the old bytes' hash");
}

/// A file still in the cloud is not read to learn its hash: reading a dehydrated
/// file blocks for the provider's download or fails, and a provider re-materialising
/// one changes its ctime and inode, so the strict lookup misses on exactly the files
/// the old size-and-second key answered without a read.
#[test]
fn resolve_with_never_reads_a_cloud_only_file_the_index_does_not_vouch_for() {
    let dir = make_test_dir("hash_idx_resolve_cloud_miss");
    let file = write_temp_file(&dir, "pic.png", b"in the cloud");
    let here = FileStat::of(&fs::metadata(&file).unwrap());

    // Never recorded, and recorded before the provider changed ctime and inode.
    let mut rematerialised = HashIndex::new();
    rematerialised.update("pic.png".to_string(), &FileStat { ctime: Some(1), inode: Some(1), ..here }, "old".to_string());
    for (what, mut idx) in [("never recorded", HashIndex::new()), ("ctime and inode moved", rematerialised)] {
        let mut reads = 0;
        let before = idx.entries.clone();
        let outcome = idx.resolve_with(&file, "pic.png", |_| { reads += 1; Ok("read".to_string()) }, |_| true);
        assert!(outcome.is_err(), "{what}: answered {outcome:?} for a file in the cloud");
        assert_eq!(reads, 0, "{what}: read a file that is in the cloud");
        assert_eq!(idx.entries, before, "{what}: recorded something for a hash it did not get");
    }
}

/// A hit costs no read, so it answers whether or not the file is in the cloud: the
/// guard is for the read, not for the file.
#[test]
fn resolve_with_still_answers_a_cloud_only_file_from_a_hit() {
    let dir = make_test_dir("hash_idx_resolve_cloud_hit");
    let file = write_temp_file(&dir, "pic.png", b"in the cloud");
    let mut idx = HashIndex::new();
    idx.update("pic.png".to_string(), &FileStat::of(&fs::metadata(&file).unwrap()), "recorded".to_string());

    let outcome = idx.resolve_with(&file, "pic.png", |_| panic!("read on a hit"), |_| true);

    assert_eq!(outcome.as_deref(), Ok("recorded"));
}

/// The other side of the guard: a file on disk is hashed and recorded on a miss.
#[test]
fn resolve_with_hashes_and_records_a_local_file_the_index_does_not_vouch_for() {
    let dir = make_test_dir("hash_idx_resolve_local_miss");
    let file = write_temp_file(&dir, "pic.png", b"on disk");
    let mut idx = HashIndex::new();

    let outcome = idx.resolve_with(&file, "pic.png", |_| Ok("hashed".to_string()), |_| false);

    assert_eq!(outcome.as_deref(), Ok("hashed"));
    assert_eq!(idx.lookup("pic.png", &FileStat::of(&fs::metadata(&file).unwrap())), Some("hashed"));
}

/// `resolve` is what every caller holds, and it must be wired to the real cloud
/// check: the seam above proves the guard, this proves nothing swaps it out.
#[test]
fn resolve_asks_whether_the_file_is_in_the_cloud() {
    let dir = make_test_dir("hash_idx_resolve_cloud_wired");
    let file = write_temp_file(&dir, "pic.png", b"in the cloud");
    let mut idx = HashIndex::new();

    let cloud = crate::build::icloud::pretend::evicted(&file);
    assert!(idx.resolve(&file, "pic.png").is_err(), "resolve read a file that is in the cloud");
    assert!(idx.entries.is_empty());

    drop(cloud);
    assert_eq!(idx.resolve(&file, "pic.png").unwrap(), ObjectStore::hash_file(&file).unwrap());
}

/// A scan builds a new index beside the last one. An entry the last one still vouches
/// for, at the stat the walk took, is answered without a read and carried across exactly
/// as recorded — re-stamped with today's stat it would become an entry `lookup` trusts
/// that nobody vouched for. On a miss the file is hashed and recorded in the NEW index
/// at the walk's stat, and the old one is left as it was.
#[test]
fn resolve_from_carries_a_hit_as_recorded_and_records_a_miss_in_the_new_index() {
    let dir = make_test_dir("hash_idx_resolve_from");
    let file = write_temp_file(&dir, "pic.png", b"on disk");
    let here = FileStat::of(&fs::metadata(&file).unwrap());
    // Recorded by a version that kept no ctime or inode: still a hit (an absent field
    // agrees with anything), and what a re-stamp would fill in.
    let mut previous = HashIndex::new();
    previous.update("pic.png".to_string(), &FileStat { ctime: None, inode: None, ..here }, "recorded".to_string());

    let mut new = HashIndex::new();
    assert_eq!(new.resolve_from(&previous, &here, &file, "pic.png").as_deref(), Ok("recorded"));
    assert_eq!(new.entries, previous.entries, "the hit was not carried as recorded");

    let elsewhere = FileStat { mtime: here.mtime + 1, ..here };
    let mut new = HashIndex::new();
    let hash = new.resolve_from(&previous, &elsewhere, &file, "pic.png").unwrap();
    assert_eq!(hash, ObjectStore::hash_file(&file).unwrap(), "a stat the last index does not vouch for is hashed");
    assert_eq!(new.lookup("pic.png", &elsewhere), Some(hash.as_str()), "recorded at the walk's stat, not a later one");
    assert_eq!(previous.lookup("pic.png", &here), Some("recorded"), "the last index is read, never written");
}

/// A scan's hash read is guarded the way `resolve`'s is: a file in the cloud is not
/// read to learn what an index that does not vouch for it cannot say.
#[test]
fn resolve_from_never_reads_a_cloud_only_file_the_last_index_does_not_vouch_for() {
    let dir = make_test_dir("hash_idx_resolve_from_cloud");
    let file = write_temp_file(&dir, "pic.png", b"in the cloud");
    let here = FileStat::of(&fs::metadata(&file).unwrap());
    let mut new = HashIndex::new();

    let _cloud = crate::build::icloud::pretend::evicted(&file);
    let outcome = new.resolve_from(&HashIndex::new(), &here, &file, "pic.png");

    assert!(outcome.is_err(), "answered {outcome:?} for a file in the cloud");
    assert!(new.entries.is_empty(), "recorded something for a hash it did not get");
}

/// Simulate the iCloud eviction scenario: parent directory disappears
/// between create_dir_all() and rename(). The save() method should
/// retry after re-creating the parent.
#[test]
fn test_hash_index_save_retries_on_parent_dir_eviction() {
    let dir = make_test_dir("hash_idx_eviction");
    let cache_dir = dir.join("cache");
    let path = cache_dir.join("hash-index.json");

    let mut idx = HashIndex::new();
    idx.update("a.jpg".to_string(), &stat(100, 1000), "aaaa".to_string());

    // First save should succeed and create the parent directory.
    idx.save(&path).expect("first save");
    assert!(path.exists());

    // Simulate iCloud eviction: remove the parent directory entirely.
    fs::remove_dir_all(&cache_dir).expect("remove cache dir");
    assert!(!cache_dir.exists(), "cache dir should be gone");

    // Second save should succeed via the retry path: save() calls
    // create_dir_all, writes the tmp file, rename fails with NotFound
    // (parent gone), retry re-creates parent, rename succeeds.
    idx.update("b.jpg".to_string(), &stat(200, 2000), "bbbb".to_string());
    idx.save(&path).expect("save after eviction should succeed");

    // Verify the data round-trips correctly.
    let loaded = HashIndex::load(&path);
    assert_eq!(loaded.entries.len(), 2);
    assert_eq!(loaded.lookup("a.jpg", &stat(100, 1000)), Some("aaaa"));
    assert_eq!(loaded.lookup("b.jpg", &stat(200, 2000)), Some("bbbb"));
}

// -----------------------------------------------------------------------
// Metadata cache via TransformCache tests (media/meta transform)
// -----------------------------------------------------------------------

#[test]
fn test_metadata_cache_hit_returns_stored_meta() {
    let dir = make_test_dir("meta_cache_hit");
    let store = ObjectStore::new(dir.join("objects"));

    // Store a metadata JSON blob.
    let meta = CachedMediaMeta {
        dimensions: Some((1280, 720)),
        dominant_color: Some("#00ff00".to_string()),
        lqip_data_uri: None,
        is_animated: false,
    };
    let json_bytes = serde_json::to_vec(&meta).expect("ser");
    let meta_oid = store.store_bytes(&json_bytes).expect("store blob");

    // Create a fake source OID.
    let source_src = write_temp_file(&dir, "source.bin", b"video file content");
    let source_oid = ObjectStore::hash_file(&source_src).expect("hash");

    // Write a TransformRecord with "media/meta" transform.
    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );
    let params = serde_json::json!({});
    let mut transforms = HashMap::new();
    transforms.insert(
        "media/meta".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: meta_oid.clone(),
            size: json_bytes.len() as u64,
            params: params.clone(),
        },
    );
    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: 18,
        transforms,
    };
    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    // Look up → should hit.
    let found_oid = cache.find_cached_output(&source_oid, "media/meta", &params, crate::build::cache::RecordMode::Request);
    assert_eq!(found_oid, Some(meta_oid.clone()));

    // Read the blob and deserialize.
    let blob_path = ObjectStore::new(dir.join("objects"))
        .get_path(&meta_oid)
        .expect("blob exists");
    let raw = fs::read(blob_path).expect("read");
    let loaded: CachedMediaMeta = serde_json::from_slice(&raw).expect("deser");
    assert_eq!(loaded, meta);
}

#[test]
fn test_metadata_cache_miss_triggers_extraction() {
    let dir = make_test_dir("meta_cache_miss");
    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );

    let fake_oid = "ffff".repeat(16);
    let params = serde_json::json!({});

    // No record exists → cache miss.
    let result = cache.find_cached_output(&fake_oid, "media/meta", &params, crate::build::cache::RecordMode::Request);
    assert!(result.is_none(), "should miss when no record");
}

#[test]
fn test_metadata_cache_full_roundtrip() {
    // Simulate the full flow: hash file → check meta cache → miss →
    // extract → store blob → write record → check again → hit.
    let dir = make_test_dir("meta_full_rt");
    let store = ObjectStore::new(dir.join("objects"));

    // 1. Hash the source file.
    let src = write_temp_file(&dir, "video.mp4", b"fake mp4 content");
    let source_oid = ObjectStore::hash_file(&src).expect("hash");
    let source_size = fs::metadata(&src).expect("stat").len();

    // 2. Check TransformCache → miss.
    let cache = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );
    let params = serde_json::json!({});
    assert!(cache
        .find_cached_output(&source_oid, "media/meta", &params, crate::build::cache::RecordMode::Request)
        .is_none());

    // 3. "Extract" metadata (simulate ffprobe + ffmpeg result).
    let meta = CachedMediaMeta {
        dimensions: Some((1920, 1080)),
        dominant_color: Some("#336699".to_string()),
        lqip_data_uri: None,
        is_animated: false,
    };

    // 4. Store metadata as blob in ObjectStore.
    let json_bytes = serde_json::to_vec(&meta).expect("ser");
    let meta_oid = store.store_bytes(&json_bytes).expect("store blob");

    // 5. Write TransformRecord.
    let mut transforms = HashMap::new();
    transforms.insert(
        "media/meta".to_string(),
        TransformEntry {
            kept_for: None, validation: None,
            oid: meta_oid.clone(),
            size: json_bytes.len() as u64,
            params: params.clone(),
        },
    );
    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size,
        transforms,
    };
    cache.put(&record, crate::build::cache::RecordMode::Request).expect("put");

    // 6. Check TransformCache again → hit!
    let cache2 = TransformCache::new(
        dir.join("transforms"),
        ObjectStore::new(dir.join("objects")),
    );
    let found = cache2.find_cached_output(&source_oid, "media/meta", &params, crate::build::cache::RecordMode::Request);
    assert_eq!(found, Some(meta_oid));
}

// -----------------------------------------------------------------------
// Singleflight tests
// -----------------------------------------------------------------------

#[test]
fn test_singleflight_basic() {
    let sf = Singleflight::<String>::new();
    let (result, shared) = sf.do_work("key1", || "hello".to_string());
    assert_eq!(result, Some("hello".to_string()));
    assert!(!shared, "First caller should not be shared");
}

#[test]
fn test_singleflight_sequential_same_key() {
    let sf = Singleflight::<i32>::new();

    let (r1, s1) = sf.do_work("key", || 42);
    assert_eq!(r1, Some(42));
    assert!(!s1);

    // Second call with same key should execute again (first is done)
    let (r2, s2) = sf.do_work("key", || 99);
    assert_eq!(r2, Some(99));
    assert!(!s2, "Sequential call should execute independently");
}

#[test]
fn test_singleflight_different_keys_independent() {
    use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};
    use std::sync::Arc;
    use std::thread;

    let sf = Arc::new(Singleflight::<String>::new());
    let call_count = Arc::new(AtomicU32::new(0));

    let sf2 = sf.clone();
    let cc2 = call_count.clone();
    let t1 = thread::spawn(move || {
        sf2.do_work("key_a", || {
            cc2.fetch_add(1, AtomicOrdering::SeqCst);
            "a".to_string()
        })
    });

    let sf3 = sf.clone();
    let cc3 = call_count.clone();
    let t2 = thread::spawn(move || {
        sf3.do_work("key_b", || {
            cc3.fetch_add(1, AtomicOrdering::SeqCst);
            "b".to_string()
        })
    });

    let (r1, _) = t1.join().unwrap();
    let (r2, _) = t2.join().unwrap();

    assert_eq!(r1, Some("a".to_string()));
    assert_eq!(r2, Some("b".to_string()));
    assert_eq!(
        call_count.load(AtomicOrdering::SeqCst),
        2,
        "Different keys should both execute"
    );
}

#[test]
fn test_singleflight_concurrent_same_key() {
    use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    let sf = Arc::new(Singleflight::<String>::new());
    let call_count = Arc::new(AtomicU32::new(0));

    let barrier = Arc::new(std::sync::Barrier::new(2));

    let sf1 = sf.clone();
    let cc1 = call_count.clone();
    let b1 = barrier.clone();
    let t1 = thread::spawn(move || {
        sf1.do_work("same_key", || {
            cc1.fetch_add(1, AtomicOrdering::SeqCst);
            b1.wait(); // Ensure t2 has time to call do_work too
            thread::sleep(Duration::from_millis(50));
            "result".to_string()
        })
    });

    // Give t1 time to register as in-flight
    thread::sleep(Duration::from_millis(10));

    let sf2 = sf.clone();
    let cc2 = call_count.clone();
    let t2 = thread::spawn(move || {
        barrier.wait(); // Wait until t1 is executing
        sf2.do_work("same_key", || {
            cc2.fetch_add(1, AtomicOrdering::SeqCst);
            "should_not_run".to_string()
        })
    });

    let (r1, s1) = t1.join().unwrap();
    let (r2, s2) = t2.join().unwrap();

    assert_eq!(r1, Some("result".to_string()));
    assert_eq!(
        r2,
        Some("result".to_string()),
        "Waiter should get same result"
    );
    assert!(!s1, "First caller should not be shared");
    assert!(s2, "Second caller should be shared");
    assert_eq!(
        call_count.load(AtomicOrdering::SeqCst),
        1,
        "Work should only execute once"
    );
}

#[test]
fn test_singleflight_panic_safety() {
    let sf = Singleflight::<String>::new();

    // Work function panics
    let (result, shared) = sf.do_work("panic_key", || {
        panic!("intentional panic");
    });

    assert!(result.is_none(), "Panic should return None");
    assert!(!shared);

    // Key should be removed, so a new call should work
    let (result2, _) = sf.do_work("panic_key", || "recovered".to_string());
    assert_eq!(result2, Some("recovered".to_string()));
}

#[test]
fn test_singleflight_clear() {
    let sf = Singleflight::<()>::new();
    // No-op on empty
    sf.clear();
}

#[test]
fn test_singleflight_default() {
    let sf: Singleflight<i32> = Singleflight::default();
    let (r, _) = sf.do_work("key", || 42);
    assert_eq!(r, Some(42));
}

// =========================================================================
// Singleflight Design Invariant Tests
// =========================================================================

/// INVARIANT: After completion, key is cleaned up from in-flight map.
/// A subsequent call with the same key must execute fresh work, not share stale result.
/// Guards: No permanent key occupation in singleflight.
#[test]
fn test_singleflight_key_not_permanently_occupied() {
    use std::sync::atomic::{AtomicU32, Ordering};

    let sf = Singleflight::<i32>::new();
    let call_count = AtomicU32::new(0);

    let (r1, _) = sf.do_work("key", || {
        call_count.fetch_add(1, Ordering::SeqCst);
        42
    });
    assert_eq!(r1, Some(42));

    let (r2, shared) = sf.do_work("key", || {
        call_count.fetch_add(1, Ordering::SeqCst);
        99
    });
    assert_eq!(
        r2,
        Some(99),
        "New call must get new result, not stale cached"
    );
    assert!(!shared, "Sequential call must not be marked as shared");
    assert_eq!(
        call_count.load(Ordering::SeqCst),
        2,
        "INVARIANT: Work must execute twice for sequential calls"
    );
}

/// INVARIANT: Many concurrent waiters all receive the same result.
/// Work function executes exactly once.
/// Guards: Singleflight dedup with N waiters.
#[test]
fn test_singleflight_many_waiters_all_receive_result() {
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Barrier,
    };
    use std::thread;
    use std::time::Duration;

    let sf = Arc::new(Singleflight::<String>::new());
    let call_count = Arc::new(AtomicU32::new(0));
    let num_waiters = 10;
    let barrier = Arc::new(Barrier::new(num_waiters));

    let mut handles = vec![];
    for _ in 0..num_waiters {
        let sf = sf.clone();
        let cc = call_count.clone();
        let b = barrier.clone();
        handles.push(thread::spawn(move || {
            b.wait(); // All threads start simultaneously
            sf.do_work("shared_key", || {
                cc.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(50));
                "shared_result".to_string()
            })
        }));
    }

    let mut shared_count = 0;
    for h in handles {
        let (result, shared) = h.join().unwrap();
        assert_eq!(
            result,
            Some("shared_result".to_string()),
            "INVARIANT: All waiters must receive the same result"
        );
        if shared {
            shared_count += 1;
        }
    }

    assert_eq!(
        call_count.load(Ordering::SeqCst),
        1,
        "INVARIANT: Work function must execute exactly once"
    );
    assert!(
        shared_count >= 1,
        "At least one caller should be marked as shared (got {})",
        shared_count
    );
}

/// INVARIANT: Different keys execute independently and concurrently.
/// Guards: Keys don't interfere with each other.
#[test]
fn test_singleflight_different_keys_run_in_parallel() {
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Barrier,
    };
    use std::thread;

    let sf = Arc::new(Singleflight::<String>::new());
    let barrier = Arc::new(Barrier::new(2));
    let concurrent_count = Arc::new(AtomicU32::new(0));

    let sf1 = sf.clone();
    let b1 = barrier.clone();
    let cc1 = concurrent_count.clone();
    let t1 = thread::spawn(move || {
        sf1.do_work("key_x", || {
            cc1.fetch_add(1, Ordering::SeqCst);
            b1.wait(); // Both should reach this point concurrently
            "x".to_string()
        })
    });

    let sf2 = sf.clone();
    let cc2 = concurrent_count.clone();
    let t2 = thread::spawn(move || {
        sf2.do_work("key_y", || {
            cc2.fetch_add(1, Ordering::SeqCst);
            barrier.wait(); // Both should reach this point concurrently
            "y".to_string()
        })
    });

    let (rx, _) = t1.join().unwrap();
    let (ry, _) = t2.join().unwrap();
    assert_eq!(rx, Some("x".to_string()));
    assert_eq!(ry, Some("y".to_string()));
    assert_eq!(
        concurrent_count.load(Ordering::SeqCst),
        2,
        "INVARIANT: Both keys must execute their work functions independently"
    );
}

// -----------------------------------------------------------------------
// Singleflight try_start/complete/abort API tests
// -----------------------------------------------------------------------

#[tokio::test]
async fn test_try_start_returns_true_for_new_key() {
    let sf = Singleflight::<String>::new();
    let (is_first, _rx) = sf.try_start("new_key");
    assert!(is_first, "First caller should get is_first=true");
    // Clean up: complete the flight so the key is removed
    sf.complete("new_key", "done".to_string());
}

#[tokio::test]
async fn test_try_start_returns_false_for_inflight_key() {
    let sf = Singleflight::<String>::new();
    let (is_first, _rx1) = sf.try_start("key");
    assert!(is_first);

    // Second caller for the same key while first is still in-flight
    let (is_first2, _rx2) = sf.try_start("key");
    assert!(!is_first2, "Second caller should get is_first=false");

    // Clean up
    sf.complete("key", "value".to_string());
}

#[tokio::test]
async fn test_complete_wakes_waiters_with_value() {
    use std::sync::Arc;

    let sf = Arc::new(Singleflight::<String>::new());

    // First caller starts the flight
    let (is_first, _rx1) = sf.try_start("key");
    assert!(is_first);

    // Second caller gets a receiver to wait on
    let (is_first2, mut rx2) = sf.try_start("key");
    assert!(!is_first2);

    // Complete the flight from a separate task
    let sf2 = sf.clone();
    tokio::spawn(async move {
        sf2.complete("key", "hello".to_string());
    });

    // Waiter should receive the value
    rx2.changed()
        .await
        .expect("watch channel should not be closed");
    let value = rx2.borrow().clone();
    assert_eq!(value, Some("hello".to_string()));
}

#[tokio::test]
async fn test_abort_wakes_waiters_with_none() {
    use std::sync::Arc;

    let sf = Arc::new(Singleflight::<String>::new());

    // First caller starts the flight
    let (is_first, _rx1) = sf.try_start("key");
    assert!(is_first);

    // Second caller gets a receiver
    let (is_first2, mut rx2) = sf.try_start("key");
    assert!(!is_first2);

    // Abort the flight
    let sf2 = sf.clone();
    tokio::spawn(async move {
        sf2.abort("key");
    });

    // Waiter should receive None
    rx2.changed()
        .await
        .expect("watch channel should not be closed");
    let value = rx2.borrow().clone();
    assert!(value.is_none(), "Abort should send None to waiters");
}

#[tokio::test]
async fn test_independent_keys() {
    let sf = Singleflight::<String>::new();

    // Start two independent keys
    let (is_first_a, _rx_a) = sf.try_start("key_a");
    let (is_first_b, _rx_b) = sf.try_start("key_b");

    assert!(is_first_a, "key_a should be first");
    assert!(is_first_b, "key_b should be first (independent key)");

    // Complete them independently
    sf.complete("key_a", "value_a".to_string());
    sf.complete("key_b", "value_b".to_string());

    // Both keys should be cleaned up
}

/// SingleflightGuard aborts on drop when armed, cleaning up the key.
/// This prevents key leaks when a future is cancelled by tokio::time::timeout.
#[tokio::test]
async fn test_singleflight_guard_aborts_on_drop() {
    let sf = Singleflight::<String>::new();

    // Simulate: first caller starts a flight, guard aborts on drop
    {
        let (is_first, _rx) = sf.try_start("guarded_key");
        assert!(is_first);

        // Guard will abort on drop since we never call disarm()
        let _guard = SingleflightGuard::new(&sf, "guarded_key".to_string());
    }

    // After the guard drops, the key should be cleaned up.
    // A new caller should be is_first=true.
    let (is_first, _rx) = sf.try_start("guarded_key");
    assert!(
        is_first,
        "Key should be cleaned up after guard drop — \
             new caller should be is_first=true"
    );

    // Clean up
    sf.complete("guarded_key", "recovered".to_string());
}

/// SingleflightGuard does NOT abort when disarmed before drop.
#[tokio::test]
async fn test_singleflight_guard_disarmed_does_not_abort() {
    let sf = Singleflight::<String>::new();

    let (is_first, _rx) = sf.try_start("disarmed_key");
    assert!(is_first);

    {
        let mut guard = SingleflightGuard::new(&sf, "disarmed_key".to_string());
        guard.disarm();
        // Guard drops here but is disarmed — should NOT abort
    }

    // Key should still be in-flight (guard didn't abort it)
    let (is_first, _rx) = sf.try_start("disarmed_key");
    assert!(
        !is_first,
        "Disarmed guard should not abort — key should still be in-flight"
    );

    // Clean up
    sf.complete("disarmed_key", "done".to_string());
}

#[test]
fn test_do_work_still_works() {
    // Existing do_work pattern must continue to function
    let sf = Singleflight::<String>::new();
    let (result, shared) = sf.do_work("key", || "hello".to_string());
    assert_eq!(result, Some("hello".to_string()));
    assert!(!shared);

    // Sequential call should work independently
    let (result2, shared2) = sf.do_work("key", || "world".to_string());
    assert_eq!(result2, Some("world".to_string()));
    assert!(!shared2);
}

#[test]
fn test_do_work_panic_safety() {
    let sf = Singleflight::<String>::new();

    // Closure panics — should return None and clean up key
    let (result, _) = sf.do_work("panic_key", || {
        panic!("intentional test panic");
    });
    assert!(result.is_none(), "Panic should return None");

    // Key should be reusable after panic
    let (result2, _) = sf.do_work("panic_key", || "recovered".to_string());
    assert_eq!(result2, Some("recovered".to_string()));
}

// -----------------------------------------------------------------------
// Singleflight<MediaMetadata> tests (metadata singleflight feature)
// -----------------------------------------------------------------------

/// Verify Singleflight<MediaMetadata> do_work returns correct result.
#[test]
fn test_singleflight_media_metadata_basic() {
    use crate::types::content::MediaMetadata;

    let sf = Singleflight::<MediaMetadata>::new();
    let (result, shared) = sf.do_work("meta:abc123", || MediaMetadata {
        is_animated: false,
        path: "images/photo.jpg".to_string(),
        file_type: "jpg".to_string(),
        size: 1024,
        modified: Some("1700000000".to_string()),
        dimensions: Some((1920, 1080)),
        dominant_color: Some("#ff5733".to_string()),
        lqip_data_uri: None,
    });

    assert!(!shared, "First caller should not be shared");
    let meta = result.expect("should return Some");
    assert_eq!(meta.path, "images/photo.jpg");
    assert_eq!(meta.dimensions, Some((1920, 1080)));
    assert_eq!(meta.dominant_color, Some("#ff5733".to_string()));
}

/// Verify concurrent dedup: 4 threads call do_work with the same key,
/// work executes exactly once, all threads get Some(result).
#[test]
fn test_singleflight_media_metadata_concurrent_dedup() {
    use crate::types::content::MediaMetadata;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    let sf = Arc::new(Singleflight::<MediaMetadata>::new());
    let call_count = Arc::new(AtomicU32::new(0));
    let num_threads = 4;
    let barrier = Arc::new(Barrier::new(num_threads));

    let mut handles = vec![];
    for _ in 0..num_threads {
        let sf = sf.clone();
        let cc = call_count.clone();
        let b = barrier.clone();
        handles.push(thread::spawn(move || {
            b.wait(); // All threads start simultaneously
            sf.do_work("meta:same_hash", || {
                cc.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(50));
                MediaMetadata {
                    is_animated: false,
                    path: "images/shared.jpg".to_string(),
                    file_type: "jpg".to_string(),
                    size: 2048,
                    modified: None,
                    dimensions: Some((800, 600)),
                    dominant_color: Some("#00ff00".to_string()),
                    lqip_data_uri: None,
                }
            })
        }));
    }

    let mut shared_count = 0;
    for h in handles {
        let (result, shared) = h.join().unwrap();
        assert!(result.is_some(), "All threads must receive Some(result)");
        let meta = result.unwrap();
        assert_eq!(meta.path, "images/shared.jpg");
        assert_eq!(meta.dimensions, Some((800, 600)));
        if shared {
            shared_count += 1;
        }
    }

    assert_eq!(
        call_count.load(Ordering::SeqCst),
        1,
        "Work function must execute exactly once"
    );
    assert!(
        shared_count >= 1,
        "At least some callers should be marked as shared (got {})",
        shared_count
    );
}

// -----------------------------------------------------------------------
// Singleflight error-propagation invariant tests
//
// These tests lock the invariant fixed by the singleflight error-channel
// refactor: when the primary closure returns an outcome with an error, all
// concurrent waiters receive the SAME outcome with the SAME error — not a
// sentinel with no error.
//
// Singleflight<V> is generic, so these tests use a minimal local struct
// that mirrors the `error: Option<String>` convention used by both
// VideoConversionOutcome and ImageConversionOutcome.
// -----------------------------------------------------------------------

/// Minimal stand-in for media conversion outcomes — mirrors the
/// `error: Option<String>` convention used by both VideoConversionOutcome
/// and ImageConversionOutcome.
#[derive(Clone, Debug)]
struct FakeConversionOutcome {
    output_id: Option<String>,
    error: Option<String>,
}

#[test]
fn singleflight_waiter_observes_error_from_primary() {
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    let sf: Arc<Singleflight<FakeConversionOutcome>> = Arc::new(Singleflight::new());
    // Barrier of 2: primary waits for waiter to enter do_work before returning.
    let barrier = Arc::new(Barrier::new(2));

    // Primary: registers as in-flight, waits for waiter, then returns an
    // outcome with an error.
    let sf_a = sf.clone();
    let barrier_a = barrier.clone();
    let handle_a = thread::spawn(move || {
        sf_a.do_work("test-key-error", || {
            barrier_a.wait(); // Block until waiter is in the in-flight path
            thread::sleep(Duration::from_millis(50)); // Ensure waiter reaches condvar wait
            FakeConversionOutcome {
                output_id: None,
                error: Some("primary_failed_encode".to_string()),
            }
        })
    });

    // Waiter: enters do_work with same key after primary has registered.
    let sf_b = sf.clone();
    let barrier_b = barrier.clone();
    let handle_b = thread::spawn(move || {
        barrier_b.wait(); // Unblock primary; primary now sleeps 50ms
                          // Tiny sleep so we are definitely second (primary is already in the
                          // map by the time our do_work acquires the lock).
        thread::sleep(Duration::from_millis(5));
        sf_b.do_work("test-key-error", || {
            panic!("waiter closure must not execute — should share primary's result");
        })
    });

    let (outcome_a, shared_a) = handle_a.join().unwrap();
    let (outcome_b, shared_b) = handle_b.join().unwrap();

    // Primary did the work.
    assert!(
        !shared_a,
        "primary should have executed the closure (shared=false)"
    );
    let a = outcome_a.expect("primary must receive Some(outcome)");
    assert_eq!(
        a.error.as_deref(),
        Some("primary_failed_encode"),
        "primary outcome must carry the error"
    );

    // Waiter shared the result and received the same error — not a sentinel.
    assert!(
        shared_b,
        "waiter should have shared primary's result (shared=true)"
    );
    let b = outcome_b.expect("waiter must receive Some(outcome), not None sentinel");
    assert_eq!(
        b.error.as_deref(),
        Some("primary_failed_encode"),
        "waiter must receive the same error as primary, not an empty sentinel"
    );
}

#[test]
fn singleflight_waiter_observes_success_from_primary() {
    // Mirror of the error test: a successful outcome is also propagated
    // intact to the waiter. Completes the invariant coverage.
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    let sf: Arc<Singleflight<FakeConversionOutcome>> = Arc::new(Singleflight::new());
    let barrier = Arc::new(Barrier::new(2));

    let sf_a = sf.clone();
    let barrier_a = barrier.clone();
    let handle_a = thread::spawn(move || {
        sf_a.do_work("test-key-success", || {
            barrier_a.wait();
            thread::sleep(Duration::from_millis(50));
            FakeConversionOutcome {
                output_id: Some("oid_abc123".to_string()),
                error: None,
            }
        })
    });

    let sf_b = sf.clone();
    let barrier_b = barrier.clone();
    let handle_b = thread::spawn(move || {
        barrier_b.wait();
        thread::sleep(Duration::from_millis(5));
        sf_b.do_work("test-key-success", || {
            panic!("waiter closure must not execute");
        })
    });

    let (outcome_a, shared_a) = handle_a.join().unwrap();
    let (outcome_b, shared_b) = handle_b.join().unwrap();

    assert!(!shared_a, "primary should not be shared");
    let a = outcome_a.expect("primary must get Some(outcome)");
    assert!(a.error.is_none(), "primary success has no error");
    assert_eq!(a.output_id.as_deref(), Some("oid_abc123"));

    assert!(shared_b, "waiter should be shared");
    let b = outcome_b.expect("waiter must get Some(outcome)");
    assert!(
        b.error.is_none(),
        "waiter receives success outcome with no error"
    );
    assert_eq!(b.output_id.as_deref(), Some("oid_abc123"));
}

// -----------------------------------------------------------------------
// CachedMediaMeta LQIP field tests
// -----------------------------------------------------------------------

#[test]
fn test_cached_media_meta_backward_compat_no_lqip() {
    // JSON from before the lqip_data_uri field existed must still deserialize.
    let json = r##"{"dimensions":[800,600],"dominant_color":"#ff5733"}"##;
    let meta: CachedMediaMeta = serde_json::from_str(json).expect("deser");
    assert_eq!(meta.dimensions, Some((800, 600)));
    assert_eq!(meta.dominant_color.as_deref(), Some("#ff5733"));
    assert_eq!(meta.lqip_data_uri, None);
}

#[test]
fn test_cached_media_meta_backward_compat_no_is_animated() {
    // JSON from before the is_animated field existed must still deserialize,
    // defaulting to false (a bounded, self-healing gap: the
    // next content change re-sniffs and writes the real value).
    let json = r##"{"dimensions":[800,600],"dominant_color":"#ff5733"}"##;
    let meta: CachedMediaMeta = serde_json::from_str(json).expect("deser");
    assert_eq!(meta.is_animated, false);
}

#[test]
fn test_cached_media_meta_roundtrip_with_is_animated() {
    let meta = CachedMediaMeta {
        dimensions: Some((480, 270)),
        dominant_color: None,
        lqip_data_uri: None,
        is_animated: true,
    };
    let json = serde_json::to_string(&meta).expect("ser");
    let loaded: CachedMediaMeta = serde_json::from_str(&json).expect("deser");
    assert_eq!(loaded, meta);
    assert!(loaded.is_animated);
}

#[test]
fn test_cached_media_meta_roundtrip_with_lqip() {
    let meta = CachedMediaMeta {
        dimensions: Some((1920, 1080)),
        dominant_color: Some("#336699".to_string()),
        lqip_data_uri: Some("data:image/jpeg;base64,/9j/4AAQ".to_string()),
        is_animated: false,
    };
    let json = serde_json::to_string(&meta).expect("ser");
    let loaded: CachedMediaMeta = serde_json::from_str(&json).expect("deser");
    assert_eq!(loaded, meta);
    assert_eq!(
        loaded.lqip_data_uri.as_deref(),
        Some("data:image/jpeg;base64,/9j/4AAQ")
    );
}

#[test]
fn test_cached_media_meta_none_lqip_omitted_in_json() {
    // When lqip_data_uri is None, it should not appear in the serialized JSON
    // (skip_serializing_if = "Option::is_none").
    let meta = CachedMediaMeta {
        dimensions: Some((640, 480)),
        dominant_color: None,
        lqip_data_uri: None,
        is_animated: false,
    };
    let json = serde_json::to_string(&meta).expect("ser");
    assert!(
        !json.contains("lqip_data_uri"),
        "None field must be omitted"
    );
}

// -----------------------------------------------------------------------
// Garbage Collection tests
// -----------------------------------------------------------------------

/// Helper: set up a mock build directory with cache structure.
/// Returns (build_dir, objects_dir, transforms_dir).
fn make_gc_test_dir(name: &str) -> (crate::moss_paths::MossPaths, PathBuf, PathBuf) {
    let dir = make_test_dir(name);
    let mp = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    let objects_dir = mp.cache_objects();
    let transforms_dir = mp.cache_transforms();
    fs::create_dir_all(&objects_dir).expect("create objects dir");
    fs::create_dir_all(&transforms_dir).expect("create transforms dir");
    fs::create_dir_all(mp.cache_dir()).expect("create the per-machine cache dir");
    (mp, objects_dir, transforms_dir)
}

/// Helper: write a blob to the object store at the correct sharded path.
fn put_object(objects_dir: &Path, oid: &str, content: &[u8]) {
    let p1 = &oid[..2];
    let p2 = &oid[2..4];
    let dir = objects_dir.join(p1).join(p2);
    fs::create_dir_all(&dir).expect("create shard dir");
    fs::write(dir.join(oid), content).expect("write blob");
}

/// Helper: write a transform record at the correct sharded path.
fn put_transform(transforms_dir: &Path, record: &TransformRecord) {
    let p1 = &record.source_oid[..2];
    let p2 = &record.source_oid[2..4];
    let dir = transforms_dir.join(p1).join(p2);
    fs::create_dir_all(&dir).expect("create shard dir");
    let path = dir.join(format!("{}.json", &record.source_oid));
    let json = serde_json::to_string_pretty(record).expect("serialize");
    fs::write(path, json).expect("write transform");
}

#[test]
fn test_gc_empty_cache() {
    // GC on an empty cache should succeed with zero removals.
    let (mp, _, _) = make_gc_test_dir("gc_empty");
    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("every mark input is readable");
    assert_eq!(result.transforms_removed, 0);
    assert_eq!(result.objects_removed, 0);
    assert_eq!(result.bytes_freed, 0);
}

#[test]
fn test_gc_nonexistent_dirs() {
    // GC on a build dir with no cache subdirs should not panic.
    let dir = make_test_dir("gc_nonexistent");
    let mp = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    fs::create_dir_all(mp.root()).expect("create .moss");
    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("every mark input is readable");
    assert_eq!(result.transforms_removed, 0);
    assert_eq!(result.objects_removed, 0);
    assert_eq!(result.bytes_freed, 0);
}

#[test]
fn test_gc_removes_orphaned_transform() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_orphan_transform");

    // Source OID that IS in HashIndex (live)
    let live_oid = "aaaa".repeat(16);
    // Source OID that is NOT in HashIndex (orphaned)
    let orphan_oid = "bbbb".repeat(16);

    // Output OIDs
    let live_output = "cccc".repeat(16);
    let orphan_output = "dddd".repeat(16);

    // Write hash-index.json with only the live source
    let hash_index = HashIndex {
        entries: {
            let mut m = HashMap::new();
            m.insert(
                "source.md".to_string(),
                HashIndexEntry {
                    stat: FileStat::whole_second(100, 1000),
                    recorded_at: None,
                    content_hash: live_oid.clone(),
                },
            );
            m
        },
    };
    let hash_index_path = mp.cache_hash_index();
    hash_index.save(&hash_index_path).expect("save hash index");

    // Create transform records
    let live_record = TransformRecord {
        source_oid: live_oid.clone(),
        source_size: 100,
        transforms: {
            let mut m = HashMap::new();
            m.insert(
                "thumbnail".to_string(),
                TransformEntry {
                    kept_for: None, validation: None,
                    oid: live_output.clone(),
                    size: 50,
                    params: serde_json::json!({}),
                },
            );
            m
        },
    };
    let orphan_record = TransformRecord {
        source_oid: orphan_oid.clone(),
        source_size: 200,
        transforms: {
            let mut m = HashMap::new();
            m.insert(
                "thumbnail".to_string(),
                TransformEntry {
                    kept_for: None, validation: None,
                    oid: orphan_output.clone(),
                    size: 75,
                    params: serde_json::json!({}),
                },
            );
            m
        },
    };

    put_transform(&transforms_dir, &live_record);
    put_transform(&transforms_dir, &orphan_record);
    age_past_ttl(&transforms_dir, &orphan_record.source_oid);

    // Sources are this machine's copies; outputs are shared
    let local_dir = mp.cache_local_objects();
    put_object(&local_dir, &live_oid, b"live source");
    put_object(&objects_dir, &live_output, b"live output");
    put_object(&local_dir, &orphan_oid, b"orphan source");
    put_object(&objects_dir, &orphan_output, b"orphan output");

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("every mark input is readable");

    // Should have removed 1 transform record (the orphaned one)
    assert_eq!(
        result.transforms_removed, 1,
        "should remove 1 orphaned transform"
    );

    // Should have removed 2 objects: orphan_oid + orphan_output
    assert_eq!(
        result.objects_removed, 2,
        "should remove 2 orphaned objects"
    );
    assert!(result.bytes_freed > 0, "should have freed some bytes");

    // Verify live objects still exist
    let store = ObjectStore::new(objects_dir.clone());
    let local = ObjectStore::new(local_dir.clone());
    assert!(
        local.blob_path(&live_oid).exists(),
        "live source should still exist"
    );
    assert!(
        store.blob_path(&live_output).exists(),
        "live output should still exist"
    );

    // Verify orphaned objects are gone
    assert!(
        !local.blob_path(&orphan_oid).exists(),
        "orphan source should be removed"
    );
    assert!(
        !store.blob_path(&orphan_output).exists(),
        "orphan output should be removed"
    );

    // Verify live transform record still exists
    let live_transform_path = transforms_dir
        .join(&live_oid[..2])
        .join(&live_oid[2..4])
        .join(format!("{}.json", &live_oid));
    assert!(
        live_transform_path.exists(),
        "live transform should still exist"
    );

    // Verify orphaned transform record is gone
    let orphan_transform_path = transforms_dir
        .join(&orphan_oid[..2])
        .join(&orphan_oid[2..4])
        .join(format!("{}.json", &orphan_oid));
    assert!(
        !orphan_transform_path.exists(),
        "orphan transform should be removed"
    );
}

#[test]
fn test_gc_preserves_objects_referenced_by_site_hashes() {
    let (mp, objects_dir, _) = make_gc_test_dir("gc_site_hashes");

    // Object referenced by hashes.json but NOT by any transform or hash index
    let site_hash_oid = "eeee".repeat(16);
    // Unreferenced object
    let orphan_oid = "ffff".repeat(16);

    put_object(&objects_dir, &site_hash_oid, b"site content hash");
    put_object(&objects_dir, &orphan_oid, b"unreferenced blob");

    // Write hashes.json with the site hash
    let hashes_json = serde_json::json!({
        "files": {
            "index.html": site_hash_oid,
        },
        "sources": {},
        "video_outputs": [],
    });
    fs::write(
        mp.hashes(),
        serde_json::to_string_pretty(&hashes_json).unwrap(),
    )
    .expect("write hashes.json");
    // A build that wrote hashes.json wrote its index too.
    HashIndex::new().save(&mp.cache_hash_index()).unwrap();

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("every mark input is readable");

    // Should remove only the orphan, not the site-hashes-referenced blob
    assert_eq!(result.objects_removed, 1, "should remove 1 orphaned object");

    let store = ObjectStore::new(objects_dir);
    assert!(
        store.blob_path(&site_hash_oid).exists(),
        "site-hash-referenced object should survive"
    );
    assert!(
        !store.blob_path(&orphan_oid).exists(),
        "orphan should be removed"
    );
}

#[test]
fn gc_sweeps_local_cas_under_the_same_live_marks() {
    let (mp, _, transforms_dir) = make_gc_test_dir("gc_local_cas");
    let local = mp.cache_local_objects();
    let kept = "abcd".repeat(16);
    let orphan = "dcba".repeat(16);
    put_object(&local, &kept, b"kept bytes");
    put_object(&local, &orphan, b"orphan bytes");
    put_transform(&transforms_dir, &record_with(&"1111".repeat(16), &kept));

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable marks");
    assert_eq!(result.objects_removed, 1);
    assert!(ObjectStore::new(local.clone()).blob_path(&kept).exists());
    assert!(!ObjectStore::new(local).blob_path(&orphan).exists());
}

#[test]
fn test_gc_preserves_objects_referenced_by_transforms() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_transform_refs");

    let source_oid = "1111".repeat(16);
    let output_oid = "2222".repeat(16);
    let orphan_oid = "3333".repeat(16);

    // Make source live via hash index
    let hash_index = HashIndex {
        entries: {
            let mut m = HashMap::new();
            m.insert(
                "file.jpg".to_string(),
                HashIndexEntry {
                    stat: FileStat::whole_second(500, 2000),
                    recorded_at: None,
                    content_hash: source_oid.clone(),
                },
            );
            m
        },
    };
    let hash_index_path = mp.cache_hash_index();
    hash_index.save(&hash_index_path).expect("save");

    // Create transform that references output_oid
    let record = TransformRecord {
        source_oid: source_oid.clone(),
        source_size: 500,
        transforms: {
            let mut m = HashMap::new();
            m.insert(
                "webp".to_string(),
                TransformEntry {
                    kept_for: None, validation: None,
                    oid: output_oid.clone(),
                    size: 300,
                    params: serde_json::json!({"quality": 80}),
                },
            );
            m
        },
    };
    put_transform(&transforms_dir, &record);

    // Put all objects: the source as this machine's copy
    put_object(&mp.cache_local_objects(), &source_oid, b"source image");
    put_object(&objects_dir, &output_oid, b"converted webp");
    put_object(&objects_dir, &orphan_oid, b"orphaned blob");

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("every mark input is readable");

    assert_eq!(
        result.transforms_removed, 0,
        "no transforms should be removed"
    );
    assert_eq!(result.objects_removed, 1, "should remove 1 orphaned object");

    let store = ObjectStore::new(objects_dir);
    assert!(
        ObjectStore::new(mp.cache_local_objects()).blob_path(&source_oid).exists(),
        "source should survive"
    );
    assert!(
        store.blob_path(&output_oid).exists(),
        "transform output should survive"
    );
    assert!(
        !store.blob_path(&orphan_oid).exists(),
        "orphan should be removed"
    );
}

/// Back-date a transform record past `RECORD_TTL`, as GC finds one a machine
/// wrote a season ago.
fn age_past_ttl(transforms_dir: &Path, source_oid: &str) {
    let path = transforms_dir
        .join(&source_oid[..2])
        .join(&source_oid[2..4])
        .join(format!("{source_oid}.json"));
    let record = fs::OpenOptions::new().write(true).open(&path).expect("record exists");
    let a_day = std::time::Duration::from_secs(24 * 60 * 60);
    record
        .set_modified(std::time::SystemTime::now() - RECORD_TTL - a_day)
        .expect("set mtime");
}

fn record_with(source_oid: &str, output_oid: &str) -> TransformRecord {
    let mut transforms = HashMap::new();
    transforms.insert(
        "webp".to_string(),
        TransformEntry { kept_for: None, validation: None, oid: output_oid.to_string(), size: 300, params: serde_json::json!({}) },
    );
    TransformRecord { source_oid: source_oid.to_string(), source_size: 500, transforms }
}

/// The cache is shared between machines, and this machine's hash index only
/// names the sources IT scanned. A record for a source it never saw is another
/// machine's live work until it has aged past the TTL; its outputs stay with it.
#[test]
fn gc_keeps_another_machines_record_and_its_blobs_until_the_record_ages_out() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_shared_records");
    let fresh = record_with(&"aaaa".repeat(16), &"bbbb".repeat(16));
    let aged = record_with(&"cccc".repeat(16), &"dddd".repeat(16));
    put_transform(&transforms_dir, &fresh);
    put_transform(&transforms_dir, &aged);
    age_past_ttl(&transforms_dir, &aged.source_oid);
    // Sources are per-machine copies; outputs are shared.
    for oid in ["aaaa", "cccc"] {
        put_object(&mp.cache_local_objects(), &oid.repeat(16), oid.as_bytes());
    }
    for oid in ["bbbb", "dddd"] {
        put_object(&objects_dir, &oid.repeat(16), oid.as_bytes());
    }
    // No hash index at all: nothing is live on this machine.

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    let store = ObjectStore::new(objects_dir);
    assert_eq!(result.transforms_removed, 1, "only the aged record is condemned");
    assert!(store.blob_path(&"bbbb".repeat(16)).exists(), "the fresh record's output survives");
    assert!(ObjectStore::new(mp.cache_local_objects()).blob_path(&"aaaa".repeat(16)).exists(), "and so does its source");
    assert!(!store.blob_path(&"dddd".repeat(16)).exists(), "the aged record's output goes with it");
    assert_eq!(result.objects_removed, 2);
}

/// A sync client's conflict copy of a record (`<oid> (1).json`, `<oid> 2.json`)
/// is never read: lookup opens the exact name. GC removes it at any age, and
/// the output only it named goes with it; the record it copies stays.
#[test]
fn gc_removes_conflict_copies_of_records_and_keeps_the_record() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_record_conflict_copies");
    let record = record_with(&"aaaa".repeat(16), &"bbbb".repeat(16));
    put_transform(&transforms_dir, &record);
    let shard = transforms_dir.join("aa").join("aa");
    for (copy, output) in [("(1)", "cccc"), ("2", "dddd"), ("(conflicted copy 2026-11-20)", "eeee")] {
        let json = serde_json::to_string(&record_with(&record.source_oid, &output.repeat(16))).unwrap();
        fs::write(shard.join(format!("{} {copy}.json", record.source_oid)), json).unwrap();
    }
    for oid in ["bbbb", "cccc", "dddd", "eeee"] {
        put_object(&objects_dir, &oid.repeat(16), oid.as_bytes());
    }

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    let mut left: Vec<String> = fs::read_dir(&shard).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, [format!("{}.json", record.source_oid)], "only the record itself is left");
    assert_eq!(result.transforms_removed, 3);
    let store = ObjectStore::new(objects_dir);
    assert!(store.blob_path(&"bbbb".repeat(16)).exists(), "the record's output stays");
    for oid in ["cccc", "dddd", "eeee"] {
        assert!(!store.blob_path(&oid.repeat(16)).exists(), "an output only a conflict copy named goes");
    }
}

/// Older versions filed a stat-keyed record under its key's own path, below the
/// two shard levels. GC reaches it there: a young one keeps its blob (an older
/// moss on another machine still reads it), an aged one goes, and so does the
/// directory it leaves empty.
#[test]
fn gc_reaches_stat_records_filed_below_the_shards_and_ages_them_out() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_nested_stat");
    let legacy = TransformCache::new(transforms_dir, ObjectStore::new(objects_dir.clone()));
    let young = record_with("stat:photos/a.jpg:1:2", &"aaaa".repeat(16));
    let aged = record_with("stat:photos/old/b.jpg:3:4", &"bbbb".repeat(16));
    for record in [&young, &aged] {
        legacy.put(record, RecordMode::Request).expect("write the record as an older moss did");
    }
    let aged_path = legacy.record_path(&aged.source_oid);
    let a_day = std::time::Duration::from_secs(24 * 60 * 60);
    fs::OpenOptions::new().write(true).open(&aged_path).unwrap().set_modified(std::time::SystemTime::now() - RECORD_TTL - a_day).unwrap();
    for oid in ["aaaa", "bbbb"] {
        put_object(&objects_dir, &oid.repeat(16), oid.as_bytes());
    }

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    let store = ObjectStore::new(objects_dir);
    assert_eq!(result.transforms_removed, 1, "only the aged record is condemned");
    assert!(legacy.record_path(&young.source_oid).exists());
    assert!(store.blob_path(&"aaaa".repeat(16)).exists(), "the young record keeps its blob");
    assert!(!store.blob_path(&"bbbb".repeat(16)).exists(), "the aged record's blob goes with it");
    assert!(!aged_path.parent().unwrap().exists(), "the emptied directory is removed");
}

/// A record in this machine's store keeps the blob it names in this machine's store.
#[test]
fn gc_keeps_the_blob_a_local_record_names() {
    let (mp, _, _) = make_gc_test_dir("gc_local_record");
    let local = TransformCache::for_site(&mp).machine_local().expect("a site store has a local one");
    let oid = local.objects().store_bytes(b"dimensions").unwrap();
    local.put(&record_with(&"cccc".repeat(16), &oid), RecordMode::Request).unwrap();

    gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    assert!(local.objects().blob_path(&oid).exists(), "GC swept a blob only a local record names");
}

/// A fresh `html/slots` record with its summary and page blobs in the shared store.
fn put_slot_record(objects_dir: &Path, transforms_dir: &Path, source: &str, page: &str) {
    let entry = |oid: &str| TransformEntry { kept_for: None, validation: None, oid: oid.to_string(), size: 1, params: serde_json::json!({}) };
    let record = TransformRecord {
        source_oid: source.to_string(),
        source_size: 1,
        transforms: [("html/slots".to_string(), entry(&"e".repeat(64))), ("html/slots/page".to_string(), entry(page))].into_iter().collect(),
    };
    put_transform(transforms_dir, &record);
    put_object(objects_dir, &"e".repeat(64), b"summary");
    put_object(objects_dir, page, b"page");
}

/// A fresh slot record as this version files it: the page, its summary in the entry.
fn put_slot_page_record(objects_dir: &Path, transforms_dir: &Path, source: &str, page: &str) {
    let entry = TransformEntry { kept_for: None, validation: None, oid: page.to_string(), size: 1, params: serde_json::json!({"key": {}, "summary": {}}) };
    put_transform(transforms_dir, &TransformRecord { source_oid: source.to_string(), source_size: 1, transforms: [("html/slot-page".to_string(), entry)].into_iter().collect() });
    put_object(objects_dir, page, b"page");
}

#[test]
fn gc_condemns_a_slot_record_the_last_slot_pass_did_not_use() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_page_sources");
    let (used, moved_on) = ("a".repeat(64), "b".repeat(64));
    let (used_page, old_page) = ("c".repeat(64), "d".repeat(64));
    put_slot_record(&objects_dir, &transforms_dir, &used, &used_page);
    put_slot_page_record(&objects_dir, &transforms_dir, &moved_on, &old_page);
    fs::write(mp.cache_page_sources(), format!(r#"{{"index.html":"{used}"}}"#)).unwrap();

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    let store = ObjectStore::new(objects_dir);
    assert_eq!(result.transforms_removed, 1, "only the record the site moved on from goes");
    assert!(store.blob_path(&used_page).exists(), "the page the last pass used survives");
    assert!(!store.blob_path(&old_page).exists(), "the old page goes with its record");
}

#[test]
fn gc_without_a_page_list_keeps_slot_records_until_they_age_out() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_no_page_list");
    let (source, page) = ("a".repeat(64), "c".repeat(64));
    put_slot_record(&objects_dir, &transforms_dir, &source, &page);

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    assert_eq!(result.transforms_removed, 0, "the first build after an upgrade has no list and must not empty the store");
    assert!(ObjectStore::new(objects_dir).blob_path(&page).exists());
}

#[test]
fn gc_deletes_nothing_when_the_page_list_is_unreadable() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("gc_bad_page_list");
    let (source, page) = ("a".repeat(64), "c".repeat(64));
    put_slot_record(&objects_dir, &transforms_dir, &source, &page);
    fs::write(mp.cache_page_sources(), b"not json").unwrap();

    assert!(gc(&mp, &crate::build::lifecycle::gc_token_for_test()).is_err());

    assert!(ObjectStore::new(objects_dir).blob_path(&page).exists());
}

/// A cloud-only blob is a miss until resident and verified against its name.
#[test]
fn find_cached_output_trusts_a_cloud_blob_only_when_it_hashes_to_its_oid() {
    let (_mp, objects_dir, transforms_dir) = make_gc_test_dir("cache_cloud_blob_ladder");
    let store = ObjectStore::new(objects_dir.clone());
    let cache = TransformCache::new(transforms_dir, ObjectStore::new(objects_dir.clone()));
    let params = serde_json::json!({});

    let good = store.store_bytes(b"the bytes the oid names").expect("stored");
    cache.put(&record_with(&"1111".repeat(16), &good), crate::build::cache::RecordMode::Request).expect("record");
    let _in_cloud = crate::build::icloud::pretend::evicted_until_requested(&store.blob_path(&good));
    assert_eq!(cache.find_cached_output(&"1111".repeat(16), "webp", &params, crate::build::cache::RecordMode::Request), None);
    assert_eq!(crate::build::icloud::pretend::requests_for(&store.blob_path(&good)), 0);
    drop(_in_cloud);
    assert_eq!(cache.find_cached_output(&"1111".repeat(16), "webp", &params, crate::build::cache::RecordMode::Request).as_deref(), Some(good.as_str()));

    let forged = "ffff".repeat(16);
    put_object(&objects_dir, &forged, b"not what its name says");
    cache.put(&record_with(&"2222".repeat(16), &forged), crate::build::cache::RecordMode::Request).expect("record");
    let _also_in_cloud = crate::build::icloud::pretend::evicted_until_requested(&store.blob_path(&forged));
    assert_eq!(cache.find_cached_output(&"2222".repeat(16), "webp", &params, crate::build::cache::RecordMode::Request), None);
    assert_eq!(cache.find_cached_output(&"2222".repeat(16), "webp", &params, crate::build::cache::RecordMode::Request), None);
    drop(_also_in_cloud);
    assert_eq!(cache.find_cached_output(&"2222".repeat(16), "webp", &params, crate::build::cache::RecordMode::Request), None);
    assert!(!store.blob_path(&forged).exists(), "a blob that fails its checksum is removed");
}

/// A GC mark input that exists but cannot be read marks less, and marking less
/// deletes more. Three inputs, one rig: the sweep must abort with nothing
/// deleted when any of them is unreadable (moss 404c: an unreadable build tree
/// is an ordinary input on a cloud-managed vault, not a corner case).
#[cfg(unix)]
#[test]
fn gc_deletes_nothing_when_a_mark_input_is_unreadable() {
    use std::os::unix::fs::PermissionsExt;

    let source_oid = "5555".repeat(16);
    let output_oid = "6666".repeat(16);
    let site_oid = "7777".repeat(16);
    let orphan_oid = "8888".repeat(16);

    let rig = |name: &str| {
        let (mp, objects_dir, transforms_dir) = make_gc_test_dir(name);
        let mut entries = HashMap::new();
        entries.insert(
            "file.jpg".to_string(),
            HashIndexEntry { stat: FileStat::whole_second(500, 2000), recorded_at: None, content_hash: source_oid.clone() },
        );
        HashIndex { entries }
            .save(&mp.cache_hash_index())
            .expect("save index");
        let mut transforms = HashMap::new();
        transforms.insert(
            "webp".to_string(),
            TransformEntry { kept_for: None, validation: None, oid: output_oid.clone(), size: 3, params: serde_json::json!({}) },
        );
        put_transform(
            &transforms_dir,
            &TransformRecord { source_oid: source_oid.clone(), source_size: 500, transforms },
        );
        fs::write(
            mp.hashes(),
            format!(r#"{{"files": {{"page/index.html": "{site_oid}"}}}}"#),
        )
        .unwrap();
        for oid in [&source_oid, &output_oid, &site_oid, &orphan_oid] {
            put_object(&objects_dir, oid, oid.as_bytes());
        }
        (mp, objects_dir, transforms_dir)
    };
    let record_of = |transforms_dir: &Path| {
        transforms_dir.join(&source_oid[..2]).join(&source_oid[2..4]).join(format!("{source_oid}.json"))
    };

    let cases: [(&str, fn(&crate::moss_paths::MossPaths, &Path) -> PathBuf); 3] = [
        ("gc_unreadable_index", |mp, _| mp.cache_hash_index()),
        ("gc_unreadable_record", |_, record| record.to_path_buf()),
        ("gc_unreadable_hashes", |mp, _| mp.hashes()),
    ];
    for (name, locked_input) in cases {
        let (mp, objects_dir, transforms_dir) = rig(name);
        let record = record_of(&transforms_dir);
        let locked = locked_input(&mp, &record);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&locked).is_ok() {
            eprintln!("skipped: this process can read a 0o000 file (running as root?)");
            return;
        }

        let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();

        let store = ObjectStore::new(objects_dir.clone());
        for oid in [&source_oid, &output_oid, &site_oid, &orphan_oid] {
            assert!(
                store.blob_path(oid).exists(),
                "{name}: blob {oid} was deleted by a sweep that could not read {}",
                locked.display()
            );
        }
        assert!(record.exists(), "{name}: the live transform record was deleted");
        assert!(result.is_err(), "{name}: an unreadable mark input must abort the sweep, got {result:?}");
    }
}

// -----------------------------------------------------------------------
// Blobs the cloud has not downloaded
// -----------------------------------------------------------------------

/// Log lines of every thread, so a test can say a path warned or did not. Keyed
/// on the unique oid a test puts in the message.
static LOG_LINES: std::sync::Mutex<Vec<(log::Level, String, String)>> = std::sync::Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        LOG_LINES.lock().unwrap_or_else(|e| e.into_inner()).push((record.level(), record.args().to_string(), record.target().to_string()));
        crate::plugins::manager::contract::forward(record);
    }
    fn flush(&self) {}
}

/// The process's one logger in this crate's tests: a second `set_logger` would
/// lose to whichever test ran first. It also feeds the plugin contract's recorders.
pub(crate) fn install_capture() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = log::set_logger(&Capture);
        log::set_max_level(log::LevelFilter::Debug);
    });
}

fn logged_at(level: log::Level, about: &str) -> bool {
    logged_count(level, about) > 0
}

/// How many lines of `level` mention `about`. The first call installs the
/// capturing logger, so a test that wants lines from a build calls this first.
pub(crate) fn logged_count(level: log::Level, about: &str) -> usize {
    install_capture();
    LOG_LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(l, m, _)| *l == level && m.contains(about)).count()
}

/// The lines of `level` that mention `about`.
pub(crate) fn logged_lines(level: log::Level, about: &str) -> Vec<String> {
    install_capture();
    LOG_LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(l, m, _)| *l == level && m.contains(about)).map(|(_, m, _)| m.clone()).collect()
}

/// Whether a line about `about` went out through `log_note!` (the `#note` target).
fn logged_as_note(about: &str) -> bool {
    LOG_LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(_, m, t)| t.ends_with("#note") && m.contains(about))
}

/// A page still in the cloud is left out of the build, and a person waiting on
/// the build needs to be told why: a `[NOTE]`, not an INFO line the command
/// line hides, and not a problem the author could fix in the folder.
#[test]
fn a_page_still_in_the_cloud_is_a_note() {
    install_capture();
    let dir = make_test_dir("cloud_page_is_a_note");
    let page = write_temp_file(&dir, "cloud-note-page-7f3a.md", b"# Hi");
    let _cloud = crate::build::icloud::pretend::evicted(&page);
    let deferred = std::sync::Mutex::new(Vec::new());
    let evidence = crate::build::cloud_ledger::InputEvidence::new(&dir);
    assert_eq!(crate::build::cloud_readiness::read_page_source(&page, &deferred, &evidence), None);
    assert!(logged_as_note("cloud-note-page-7f3a.md"), "a skipped cloud placeholder must reach the person waiting");
    assert!(!logged_at(log::Level::Info, "cloud-note-page-7f3a.md"), "and must not be only an INFO line");
}

/// A store holding one blob of `source`'s bytes, with the blob's file replaced
/// by `stand_in` so a test can tell whether it was rewritten.
fn store_with_blob(name: &str, source: &[u8], stand_in: &[u8]) -> (ObjectStore, PathBuf, String, PathBuf) {
    let dir = make_test_dir(name);
    let store = ObjectStore::new(dir.join("objects"));
    let src = write_temp_file(&dir, "source.bin", source);
    let oid = store.store_file(&src).expect("stored");
    fs::write(store.blob_path(&oid), stand_in).expect("replace the blob's bytes");
    (store, src, oid.clone(), dir)
}

#[cfg(unix)]
#[test]
fn storing_local_bytes_republishes_the_same_cloud_oid_for_every_reader() {
    let _short = ShortWaits::new();
    let (store, src, oid, dir) = store_with_blob("cloud_blob_republished", b"the original bytes", b"stand-in");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted_until_replaced(&blob);
    assert!(store.ready_blob(&oid).is_none(), "the provider never delivers the old inode");
    assert_eq!(store.store_file(&src).expect("republished"), oid);
    assert!(!crate::build::icloud::is_evicted(&blob), "a successful store supplies local bytes");
    assert_eq!(ObjectStore::hash_file(&blob).unwrap(), oid, "shared content identity is unchanged");
    let follower = ObjectStore::new(store.root().to_path_buf());
    follower.link_to(&oid, &dir.join("follower.bin")).expect("reader holds only the oid");
    assert_eq!(fs::read(dir.join("follower.bin")).unwrap(), b"the original bytes");

    let bytes_oid = store.store_bytes(b"small json").expect("stored");
    let bytes_blob = store.blob_path(&bytes_oid);
    fs::write(&bytes_blob, b"stand-in").unwrap();
    let _also_in_cloud = crate::build::icloud::pretend::evicted_until_replaced(&bytes_blob);
    assert_eq!(store.store_bytes(b"small json").expect("republished"), bytes_oid);
    assert!(!crate::build::icloud::is_evicted(&bytes_blob));
    follower.link_to(&bytes_oid, &dir.join("follower.json")).expect("bytes reader holds only the oid");
    assert_eq!(fs::read(dir.join("follower.json")).unwrap(), b"small json");
}

/// A site's shared store that holds a blob only in the cloud is not written
/// again: that would upload it again. The bytes stay in this machine's store,
/// which readers try first.
#[cfg(unix)]
#[test]
fn a_site_keeps_bytes_the_cloud_already_holds_on_this_machine() {
    let dir = make_test_dir("cloud_held_stays_local");
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    let store = ObjectStore::for_site(&paths);
    let src = write_temp_file(&dir, "source.bin", b"the original bytes");
    let oid = store.store_file(&src).expect("stored");
    let shared = store.blob_path(&oid);
    fs::write(&shared, b"stand-in").unwrap();
    let _cloud = crate::build::icloud::pretend::evicted(&shared);

    assert_eq!(store.store_file(&src).expect("stored"), oid);
    assert_eq!(fs::read(&shared).unwrap(), b"stand-in", "the shared blob is not written again");
    let local = ObjectStore::new(paths.cache_local_objects()).blob_path(&oid);
    assert_eq!(fs::read(&local).unwrap(), b"the original bytes", "the bytes stay on this machine");
    assert_eq!(store.ready_blob(&oid), Some(local), "and readers find them");

    let bytes_oid = store.store_bytes(b"small json").expect("stored");
    let bytes_shared = store.blob_path(&bytes_oid);
    fs::write(&bytes_shared, b"stand-in").unwrap();
    let _also = crate::build::icloud::pretend::evicted(&bytes_shared);
    assert_eq!(store.store_bytes(b"small json").expect("stored"), bytes_oid);
    assert_eq!(fs::read(&bytes_shared).unwrap(), b"stand-in");
    assert_eq!(fs::read(ObjectStore::new(paths.cache_local_objects()).blob_path(&bytes_oid)).unwrap(), b"small json");

    // A zero-length cloud entry holds nothing: it is written over.
    let other = write_temp_file(&dir, "other.bin", b"other bytes");
    let empty = store.blob_path(&ObjectStore::hash_file(&other).unwrap());
    fs::create_dir_all(empty.parent().unwrap()).unwrap();
    fs::write(&empty, b"").unwrap();
    let _empty_cloud = crate::build::icloud::pretend::evicted_until_replaced(&empty);
    store.store_file(&other).expect("stored");
    assert_eq!(fs::read(&empty).unwrap(), b"other bytes", "the empty entry is healed");
}

/// With a copy in both stores, the one an earlier pass verified answers: its
/// stat vouches for it, where the other copy would be read and hashed.
#[test]
fn a_blob_in_both_stores_is_answered_by_the_copy_already_verified() {
    let dir = make_test_dir("verified_copy_first");
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    let index = dir.join("verified.json");
    let bytes = b"bytes both stores hold";
    let oid = ObjectStore::new(paths.cache_objects()).store_bytes(bytes).unwrap();
    let first = ObjectStore::for_site(&paths).remembering_verified(&index);
    let shared = first.ready_blob(&oid).expect("the shared copy is ready");
    first.save_verified().unwrap();
    put_object(&paths.cache_local_objects(), &oid, bytes);

    let next = ObjectStore::for_site(&paths).remembering_verified(&index);

    assert_eq!(next.ready_blob(&oid), Some(shared));
}

#[cfg(target_os = "macos")]
#[test]
fn a_site_store_keeps_local_cas_bytes_when_the_shared_cache_refuses_writes() {
    let dir = make_test_dir("optional_shared_cas");
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    fs::create_dir_all(paths.cache_objects()).unwrap();
    let _offline = crate::build::icloud::pretend::evicted(&paths.cache_objects());
    let store = ObjectStore::for_site(&paths);
    let bytes = b"required output bytes";
    let oid = store.store_bytes(bytes).expect("local CAS supplies working bytes");
    assert!(!crate::build::io_utils::output_present(&store.blob_path(&oid)));
    let local = paths.cache_local_objects().join(&oid[..2]).join(&oid[2..4]).join(&oid);
    assert_eq!(fs::read(&local).unwrap(), bytes);
    crate::build::lifecycle::tree_migration::migrate_build_tree(&paths);
    assert_eq!(fs::read(&local).unwrap(), bytes, "startup migration must leave local working CAS in place");
    let rebuilt = ObjectStore::for_site(&paths);
    let target = dir.join("site/output.bin");
    rebuilt.link_to(&oid, &target).expect("a later build reuses the local CAS");
    assert_eq!(fs::read(&target).unwrap(), bytes);
    fs::write(&local, b"corrupt").unwrap();
    assert_eq!(rebuilt.store_bytes(bytes).unwrap(), oid);
    assert_eq!(fs::read(&local).unwrap(), bytes, "the local CAS repairs wrong bytes before reuse");
}

#[cfg(target_os = "macos")]
#[test]
fn shared_transform_record_write_is_optional_during_a_cloud_refusal() {
    let dir = make_test_dir("optional_shared_records");
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    fs::create_dir_all(paths.cache_transforms()).unwrap();
    let _offline = crate::build::icloud::pretend::evicted_until_requested(&paths.cache_transforms());
    let cache = TransformCache::for_site(&paths);
    let record = TransformRecord { source_oid: "a".repeat(64), source_size: 1, transforms: HashMap::new() };
    assert!(cache.put(&record, RecordMode::Request).is_err(), "preview skips an unavailable shared record write");
    assert_eq!(crate::build::icloud::pretend::requests_for(&paths.cache_transforms()), 0, "a record publication must never send its directory to a byte downloader");
}

#[cfg(target_os = "macos")]
#[test]
fn refused_cloud_republication_keeps_the_shared_blob_and_reports_failure() {
    let (store, src, oid, _dir) = store_with_blob("cloud_republication_refused", b"the original bytes", b"stand-in");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted_until_replaced(&blob);
    let _folder = crate::build::icloud::pretend::evicted(store.root());
    store.store_file(&src).expect_err("the shared folder refuses the fresh file");
    store.store_bytes(b"the original bytes").expect_err("the shared folder refuses the fresh bytes");
    assert_eq!(fs::read(&blob).unwrap(), b"stand-in", "no removal or truncation of the shared entry");
    assert!(crate::build::icloud::is_evicted(&blob));
}

#[cfg(unix)]
#[test]
fn a_failed_rename_does_not_claim_a_cloud_placeholder_won_the_store_race() {
    let (store, _src, oid, _dir) = store_with_blob("cloud_rename_refused", b"the original bytes", b"stand-in");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted_until_replaced(&blob);
    let pending = write_temp_file(blob.parent().unwrap(), "valid.pending", b"the original bytes");
    let _folder = crate::build::icloud::pretend::evicted(store.root());
    store.place_pending(&oid, &pending, &blob)
        .expect_err("the existing cloud entry is not a successful concurrent publication");
    assert_eq!(fs::read(&blob).unwrap(), b"stand-in");
    assert!(!pending.exists(), "only the owned pending file is cleaned up");
}

#[cfg(unix)]
#[test]
fn cloud_republication_rejects_pending_bytes_that_do_not_match_the_shared_oid() {
    let (store, _src, oid, dir) = store_with_blob("cloud_republication_checksum", b"the original bytes", b"stand-in");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted_until_replaced(&blob);
    let pending = write_temp_file(&dir, "wrong.pending", b"changed during copy");
    store.place_pending(&oid, &pending, &blob)
        .expect_err("republishing shared content requires an exact checksum match");
    assert_eq!(fs::read(&blob).unwrap(), b"stand-in");
    assert!(!pending.exists(), "only the owned pending file is cleaned up");
}

#[cfg(unix)]
#[test]
fn a_refused_rename_accepts_only_an_exact_local_store_race_winner() {
    for (name, existing, accepted) in [("race_winner", b"the original bytes".as_slice(), true), ("race_wrong_bytes", b"other bytes".as_slice(), false)] {
        let (store, _src, oid, _dir) = store_with_blob(name, b"the original bytes", existing);
        let blob = store.blob_path(&oid);
        let pending = write_temp_file(blob.parent().unwrap(), "valid.pending", b"the original bytes");
        let _folder = crate::build::icloud::pretend::evicted(store.root());
        let result = store.place_pending(&oid, &pending, &blob);
        assert_eq!(result.is_ok(), accepted, "{result:?}");
        assert_eq!(fs::read(&blob).unwrap(), existing, "the other writer's entry is not touched");
        assert!(!pending.exists());
    }
}

#[test]
fn a_downloaded_empty_blob_is_still_replaced() {
    let (store, src, oid, _dir) = store_with_blob("downloaded_empty_blob", b"the original bytes", b"");
    assert_eq!(store.store_file(&src).expect("replaced"), oid);
    assert_eq!(fs::read(store.blob_path(&oid)).unwrap(), b"the original bytes");
}

/// Shorten every cloud wait on this thread for the life of the guard.
struct ShortWaits;

impl ShortWaits {
    fn new() -> Self {
        crate::build::cloud_readiness::TEST_DEADLINE.with(|d| d.set(Some(std::time::Duration::from_millis(20))));
        Self
    }
}

impl Drop for ShortWaits {
    fn drop(&mut self) {
        crate::build::cloud_readiness::TEST_DEADLINE.with(|d| d.set(None));
    }
}

fn waits_run() -> u32 {
    crate::build::cloud_readiness::WAITS_RUN.with(|n| n.get())
}

/// A blob of `bytes` in `store`, with its file marked as in the cloud.
fn blob_in_the_cloud(store: &ObjectStore, bytes: &[u8]) -> (String, PathBuf, crate::build::icloud::pretend::Guard) {
    let oid = store.store_bytes(bytes).expect("stored");
    let blob = store.blob_path(&oid);
    let guard = crate::build::icloud::pretend::evicted(&blob);
    (oid, blob, guard)
}

#[test]
fn link_to_observes_a_cloud_blob_without_requesting_it() {
    let (store, _src, oid, dir) = store_with_blob("link_requests_blob", b"the original bytes", b"the original bytes");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted_until_requested(&blob);
    let target = dir.join("out").join("copy.bin");
    let before = waits_run();
    store.link_to(&oid, &target).expect_err("cloud-only cache is a miss for this build");
    assert_eq!(waits_run(), before);
    assert!(!target.exists());
    assert_eq!(crate::build::icloud::pretend::requests_for(&blob), 0);
    drop(_cloud);
    store.link_to(&oid, &target).expect("linked after an external arrival");
    assert_eq!(fs::read(&target).unwrap(), b"the original bytes");
    assert_eq!(crate::build::icloud::pretend::requests_for(&blob), 0, "cache lookup does not request downloads");
}

#[test]
fn a_blob_in_the_cloud_with_local_bytes_is_placed_from_them_without_waiting() {
    let (store, src, oid, dir) = store_with_blob("link_uses_local", b"the original bytes", b"stand-in");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted(&blob);
    let target = dir.join("out").join("copy.bin");
    let before = waits_run();
    store.link_to_inode(&oid, &target, Some(&src)).expect("placed from the local file");
    assert_eq!(fs::read(&target).unwrap(), b"the original bytes", "the local file's bytes");
    assert_eq!(waits_run(), before, "no wait for the cloud");
    assert_eq!(fs::read(&blob).unwrap(), b"stand-in", "the placeholder is not touched");
    assert_eq!(crate::build::icloud::pretend::requests_for(&blob), 0, "local bytes avoid a cache download");
}

#[test]
fn a_blob_that_stays_in_the_cloud_never_waits() {
    let dir = make_test_dir("blob_breaker");
    let store = ObjectStore::new(dir.join("objects"));
    let target = dir.join("out").join("copy.bin");
    let blobs: Vec<_> = (0..4u8).map(|n| blob_in_the_cloud(&store, &[n; 16])).collect();

    for (oid, blob, _) in &blobs {
        let before = waits_run();
        let err = store.link_to(oid, &target).expect_err("the blob never arrived");
        assert!(err.contains("not resident"), "{err}");
        assert_eq!(waits_run(), before);
        assert_eq!(crate::build::icloud::pretend::requests_for(blob), 0);
    }
    assert!(!target.exists(), "nothing half-written at the target");
}

#[test]
fn a_blob_that_arrives_with_the_wrong_content_is_not_linked() {
    let (store, _src, oid, dir) = store_with_blob("link_rejects_wrong_arrival", b"the original bytes", b"not what the name says");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted_until_requested(&blob);
    let target = dir.join("out").join("copy.bin");
    store.link_to(&oid, &target).expect_err("cloud-only blob is a miss");
    drop(_cloud);
    store.link_to(&oid, &target).expect_err("the arrival does not hash to its name");
    assert!(!target.exists(), "nothing linked");
}

#[test]
fn a_blob_in_the_cloud_is_held_without_being_requested() {
    let dir = make_test_dir("holds_cloud_blob");
    let store = ObjectStore::new(dir.join("objects"));
    let (oid, blob, _cloud) = blob_in_the_cloud(&store, b"kept version bytes");
    assert!(store.holds(&oid));
    assert_eq!(crate::build::icloud::pretend::requests_for(&blob), 0);
    assert!(!store.holds(&"0".repeat(64)), "an absent blob is not held");
}

#[test]
fn a_cheap_lookup_of_a_blob_in_the_cloud_is_observational() {
    let (store, _src, oid, _dir) = store_with_blob("cheap_lookup_requests", b"rendered page bytes", b"rendered page bytes");
    let blob = store.blob_path(&oid);
    let _cloud = crate::build::icloud::pretend::evicted(&blob);
    assert_eq!(store.get_path(&oid), None, "recomputed this build");
    assert_eq!(crate::build::icloud::pretend::requests_for(&blob), 0, "optional cache lookup does not hydrate history");
    assert!(!logged_at(log::Level::Warn, &oid), "in the cloud is the normal state of a second machine");

    let (store, _src, empty, _dir) = store_with_blob("cheap_lookup_empty", b"other bytes", b"");
    assert_eq!(store.get_path(&empty), None);
    assert!(logged_at(log::Level::Info, &empty), "a downloaded blob that is unusable is noted");
    assert!(!logged_at(log::Level::Warn, &empty), "a damaged cache is not something the author can fix in the folder");
}


#[test]
fn repeated_resident_blob_hits_hash_once_and_revalidate_changed_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let store = ObjectStore::new(dir.path().join("objects"));
    let oid = store.store_bytes(b"valid bytes").unwrap();
    let path = store.blob_path(&oid);
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_times(std::fs::FileTimes::new().set_modified(
        std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 123_456_789),
    )).unwrap();
    super::blob_residency::HASH_READS.with(|count| count.set(0));
    for _ in 0..10 {
        assert_eq!(store.clone().ready_blob(&oid), Some(path.clone()));
        assert_eq!(store.get_path(&oid), Some(path.clone()));
    }
    assert_eq!(super::blob_residency::HASH_READS.with(|count| count.get()), 1);

    std::fs::write(&path, b"wrong bytes").unwrap();
    assert!(store.ready_blob(&oid).is_none());
    assert!(!path.exists());
    assert_eq!(super::blob_residency::HASH_READS.with(|count| count.get()), 2);
}

#[test]
fn malformed_blob_oid_cannot_read_or_remove_a_file_outside_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let store = ObjectStore::new(dir.path().join("objects"));
    let outside = dir.path().join("source.txt");
    std::fs::write(&outside, b"keep source").unwrap();
    super::blob_residency::HASH_READS.with(|count| count.set(0));
    assert!(store.get_path(outside.to_str().unwrap()).is_none());
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep source");
    assert_eq!(super::blob_residency::HASH_READS.with(|count| count.get()), 0);
}

#[test]
fn a_cloud_record_miss_does_not_request_optional_history() {
    let dir = tempfile::tempdir().unwrap();
    let cache = TransformCache::new(dir.path().join("transforms"), ObjectStore::new(dir.path().join("objects")));
    let source = "abcd".repeat(16);
    let path = cache.record_path(&source);
    let _cloud = crate::build::icloud::pretend::evicted(&path);
    crate::build::io_utils::fault::fail_reads(&path, libc::EDEADLK, 1);
    assert!(matches!(cache.read(&source, RecordMode::Request), super::records::RecordRead::Offline));
    assert_eq!(crate::build::icloud::pretend::requests_for(&path), 0);
}

/// In a managed folder a record still in the cloud will be read whole by the
/// publication that merges this build's work into it, so the build asks the
/// system to download it at the miss rather than leaving the fetch to that read.
#[test]
fn a_cloud_record_miss_in_a_managed_folder_requests_its_download() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let source = "abcd".repeat(16);
        let path = cache.record_path(&source);
        let _managed = TestFault::install(cache.root(), &path, StorageOperation::CacheWrite, 0, std::time::Duration::from_millis(20));
        let _cloud = crate::build::icloud::pretend::evicted(&path);
        crate::build::io_utils::fault::fail_reads(&path, libc::EDEADLK, 1);
        assert!(matches!(cache.read(&source, RecordMode::Request), super::records::RecordRead::Offline));
        assert_eq!(crate::build::icloud::pretend::requests_for(&path), 1);
    });
}

#[test]
fn generation_original_receipts_keep_this_machines_copy_and_sweep_a_shared_one() {
    let (mp, objects, _) = make_gc_test_dir("generation_original_gc");
    let generation = "1234567890abcdef";
    fs::create_dir_all(mp.generation_dir(generation)).unwrap();
    let oid = "eeee".repeat(16);
    let orphan = "ffff".repeat(16);
    for base in [&objects, &mp.cache_local_objects()] {
        put_object(base, &oid, b"old original");
        put_object(base, &orphan, b"unreferenced");
    }
    let receipt = crate::build::manifest::preview_originals::Originals {
        generation: generation.into(),
        images: [("cover.webp".into(), crate::build::manifest::preview_originals::Original {
            source: "cover.jpg".into(), oid: oid.clone(), size: 12,
        })].into_iter().collect(),
    };
    let lock = crate::build::store_gc::GenerationWriteLock::acquire(&mp.generations_dir(), generation).unwrap();
    receipt.bind(&mp.generations_dir()).unwrap();
    lock.finish();
    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).unwrap();
    assert_eq!(result.objects_removed, 3, "both orphans, and the original's copy in the shared store");
    assert!(ObjectStore::new(mp.cache_local_objects()).blob_path(&oid).exists(), "the receipt keeps this machine's copy");
    assert!(!ObjectStore::new(objects.clone()).blob_path(&oid).exists(), "an original is a source file, which syncs itself");
    for base in [objects, mp.cache_local_objects()] {
        assert!(!ObjectStore::new(base).blob_path(&orphan).exists());
    }
}

#[test]
fn gc_sweeps_a_source_copy_from_the_shared_store_and_keeps_this_machines() {
    let (mp, objects_dir, _) = make_gc_test_dir("gc_source_copy_shared");
    let source = "abab".repeat(16);
    let hash_index = HashIndex {
        entries: [("report.pdf".to_string(), HashIndexEntry {
            stat: FileStat::whole_second(7, 1000), recorded_at: None, content_hash: source.clone(),
        })].into_iter().collect(),
    };
    hash_index.save(&mp.cache_hash_index()).expect("save hash index");
    put_object(&objects_dir, &source, b"a copy a build stored before");
    put_object(&mp.cache_local_objects(), &source, b"a copy a build stored before");

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    assert_eq!(result.objects_removed, 1);
    assert!(!ObjectStore::new(objects_dir).blob_path(&source).exists(), "the synced store keeps no copy of a source file");
    assert!(ObjectStore::new(mp.cache_local_objects()).blob_path(&source).exists(), "this machine's copy is live");
}

#[test]
fn availability_cache_replays_the_actual_atomic_publication_after_each_cloud_refusal() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        use sha2::{Digest, Sha256};
        for stage in [StorageOperation::CacheMkdir, StorageOperation::CacheWrite, StorageOperation::CachePublish] {
            let dir = tempfile::tempdir().unwrap();
            let paths = crate::moss_paths::MossPaths::new(dir.path());
            let store = ObjectStore::for_site(&paths);
            let bytes = b"required complete working output";
            let oid = format!("{:x}", Sha256::digest(bytes));
            let shared = store.blob_path(&oid);
            let _fault = TestFault::install(store.root(), &shared, stage, 1, std::time::Duration::from_millis(20));
            assert_eq!(store.store_bytes(bytes).unwrap(), oid);
            let local = paths.cache_local_objects().join(&oid[..2]).join(&oid[2..4]).join(&oid);
            assert_eq!(fs::read(&local).unwrap(), bytes, "optional shared Pending must preserve complete working bytes");
            let start = std::time::Instant::now();
            while !shared.is_file() && start.elapsed() < std::time::Duration::from_secs(30) { std::thread::sleep(std::time::Duration::from_millis(1)); }
            assert_eq!(fs::read(&shared).expect("actual shared publication must recover without another build or directory-byte hint"), bytes);
        }
    });
}

#[test]
fn availability_owned_file_replica_survives_caller_source_lifetime_and_blocks_gc() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let store = ObjectStore::for_site(&paths);
        let source = dir.path().join("temporary-render.bin");
        let bytes = vec![7u8; 128 * 1024];
        fs::write(&source, &bytes).unwrap();
        let oid = ObjectStore::hash_file(&source).unwrap();
        let shared = store.blob_path(&oid);
        let fault = TestFault::install(store.root(), &shared, StorageOperation::CachePublish, 1000, std::time::Duration::from_millis(20));
        assert_eq!(store.store_file(&source).unwrap(), oid);
        fs::remove_file(&source).unwrap();
        assert!(crate::build::lifecycle::try_begin_cache_gc(&paths).is_err(), "detached owned replica holds its own GC lease");
        assert!(crate::build::lifecycle::park_for_rebuild(&paths, false, Default::default()).is_some(), "an optional shared replica must not prevent staging cleanup or independent rebuilds");
        drop(fault);
        let started = std::time::Instant::now();
        while !shared.is_file() && started.elapsed() < std::time::Duration::from_secs(30) { std::thread::sleep(std::time::Duration::from_millis(1)); }
        assert_eq!(fs::read(&shared).unwrap(), bytes, "replication owns the validated local blob, not the expired borrowed source");
        let started = std::time::Instant::now();
        loop {
            if let Ok(token) = crate::build::lifecycle::try_begin_cache_gc(&paths) { drop(token); break; }
            assert!(started.elapsed() < std::time::Duration::from_secs(30), "lease must release at terminal completion");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    });
}

#[test]
fn availability_owned_record_changes_recover_without_erasing_newer_merges() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        for stage in [StorageOperation::CacheMkdir, StorageOperation::CacheWrite, StorageOperation::CachePublish] {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let oid = "b".repeat(64);
        let path = cache.record_path(&oid);
        let fault = TestFault::install(cache.root(), &path, stage, 1000, std::time::Duration::from_millis(20));
        let entry = |hash: &str| TransformEntry { kept_for: None, validation: None, oid: hash.into(), size: 1, params: serde_json::json!({}) };
        let _ = cache.merge(&oid, 1, RecordMode::Request, |record| { record.transforms.insert("first".into(), entry("old")); });
        let _ = cache.merge(&oid, 1, RecordMode::Request, |record| {
            record.transforms.insert("first".into(), entry("new"));
            record.transforms.insert("second".into(), entry("other"));
        });
        let _ = cache.merge(&oid, 1, RecordMode::Request, |record| { record.transforms.insert("third".into(), entry("disjoint")); });
        assert!(crate::build::lifecycle::try_begin_cache_gc(&paths).is_err());
        assert!(crate::build::lifecycle::park_for_rebuild(&paths, false, Default::default()).is_some(), "optional records retain cache objects but do not own staging");
        drop(fault);
        // A publication that started before the later merges may land first;
        // the one that follows it carries them. Judge the record it settles on.
        let started = std::time::Instant::now();
        let record = loop {
            let landed = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<TransformRecord>(&bytes).ok());
            match landed {
                Some(record) if record.transforms.contains_key("second") && record.transforms.contains_key("third") => break record,
                _ if started.elapsed() > std::time::Duration::from_secs(30) => panic!("owned record publication must retry the actual atomic write until it holds every merge"),
                _ => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        };
        assert_eq!(record.source_size, 1, "owned edits preserve source metadata");
        assert_eq!(record.transforms["first"].oid, "new", "older same-entry change cannot overwrite a newer merge");
        assert_eq!(record.transforms["second"].oid, "other");
        assert_eq!(record.transforms["third"].oid, "disjoint", "disjoint owned changes must survive publication ordering");
        }
    });
}

#[test]
fn availability_owned_merge_preserves_unreadable_record_without_invoking_borrowed_edit() {
    crate::infra::home::with_moss_home(|_| {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let oid = "c".repeat(64);
        let path = cache.record_path(&oid);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"{\"source_oid\":").unwrap();
        let _fault = crate::build::cloud_readiness::storage::TestFault::install(cache.root(), &path, crate::build::cloud_readiness::StorageOperation::CacheWrite, 1, std::time::Duration::from_millis(20));
        assert_eq!(cache.merge(&oid, 1, RecordMode::Request, |_| panic!("unreadable baseline cannot be replaced by an empty record")), Ok(Merged::Kept));
        assert_eq!(fs::read(&path).unwrap(), b"{\"source_oid\":");
        assert!(crate::build::lifecycle::try_begin_cache_gc(&paths).is_ok(), "a nonadmitted unreadable record must not retain a publication lease");
    });
}

/// A record still in the cloud fails the build thread's fail-fast read. The
/// work just done is published through the owner, whose read can wait for the
/// provider, and merged into the full record rather than dropped: dropped, a
/// folder whose provider keeps records as placeholders re-encodes the same
/// images on every build.
#[test]
fn availability_owned_merge_publishes_over_a_record_still_in_the_cloud() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let oid = "e".repeat(64);
        let path = cache.record_path(&oid);
        let entry = |hash: &str| TransformEntry { kept_for: None, validation: None, oid: hash.into(), size: 1, params: serde_json::Value::Null };
        let _managed = TestFault::install(cache.root(), &path, StorageOperation::CacheWrite, 0, std::time::Duration::from_millis(20));
        let seed = TransformRecord { source_oid: oid.clone(), source_size: 1, transforms: [("image/webp-w800".into(), entry("other machine"))].into_iter().collect() };
        write_record_file_for_test(&path, &seed);

        crate::build::io_utils::fault::fail_reads(&path, libc::EDEADLK, 1);
        // Only macOS reads EDEADLK as a file in the cloud; the mark says so everywhere.
        let _in_cloud = crate::build::icloud::pretend::evicted_until_requested(&path);
        let _ = cache.merge(&oid, 1, RecordMode::Request, |record| { record.transforms.insert("image/webp".into(), entry("encoded here")); });

        let started = std::time::Instant::now();
        let record = loop {
            let record: TransformRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            if record.transforms.contains_key("image/webp") || started.elapsed() > std::time::Duration::from_secs(10) { break record; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(record.transforms.get("image/webp").map(|e| e.oid.as_str()), Some("encoded here"), "the work is recorded");
        assert_eq!(record.transforms["image/webp-w800"].oid, "other machine", "and merged into the record the cloud held");
        assert!(cache.get_with(&oid, RecordMode::Request).is_some_and(|r| r.transforms.contains_key("image/webp")), "so the next build heals instead of encoding again");
    });
}

/// Another machine already recorded the same work: publishing it again would
/// leave the record unchanged, and rewriting it anyway is an upload of the
/// file on every machine sharing the folder.
#[cfg(unix)]
#[test]
fn availability_owned_merge_leaves_a_record_that_already_holds_it_unwritten() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let oid = "f".repeat(64);
        let path = cache.record_path(&oid);
        let entry = || TransformEntry { kept_for: None, validation: None, oid: "same bytes".into(), size: 1, params: serde_json::Value::Null };
        let _managed = TestFault::install(cache.root(), &path, StorageOperation::CacheWrite, 0, std::time::Duration::from_millis(20));
        let seed = TransformRecord { source_oid: oid.clone(), source_size: 1, transforms: [("format-probe".into(), entry())].into_iter().collect() };
        write_record_file_for_test(&path, &seed);
        let inode = fs::metadata(&path).unwrap().ino();

        crate::build::io_utils::fault::fail_reads(&path, libc::EDEADLK, 1);
        let _in_cloud = crate::build::icloud::pretend::evicted_until_requested(&path);
        let merged = cache.merge(&oid, 1, RecordMode::Request, |record| { record.transforms.insert("format-probe".into(), entry()); });

        assert!(merged.is_ok());
        crate::build::cloud_readiness::storage::drain_cache_publications(&mut |_| {});
        assert_eq!(fs::metadata(&path).unwrap().ino(), inode, "the record the cloud held is not replaced");
    });
}

/// A record in a managed folder whose next `reads` reads find it in the cloud,
/// holding only a `format-probe` entry. Returns the guards and its inode.
#[cfg(unix)]
pub(crate) fn cloud_held_owned_record(cache: &TransformCache, oid: &str, reads: u32) -> (impl Drop, impl Drop, u64) {
    use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
    use std::os::unix::fs::MetadataExt;
    let path = cache.record_path(oid);
    let managed = TestFault::install(cache.root(), &path, StorageOperation::CacheWrite, 0, std::time::Duration::from_millis(20));
    let entry = TransformEntry { kept_for: None, validation: None, oid: "probe".into(), size: 1, params: serde_json::Value::Null };
    let seed = TransformRecord { source_oid: oid.to_string(), source_size: 1, transforms: [("format-probe".into(), entry)].into_iter().collect() };
    write_record_file_for_test(&path, &seed);
    let inode = fs::metadata(&path).unwrap().ino();
    crate::build::io_utils::fault::fail_reads(&path, libc::EDEADLK, reads);
    (managed, crate::build::icloud::pretend::evicted_until_requested(&path), inode)
}

/// Media metadata is worked out again from the source: adding it to a record
/// the cloud holds would be an upload on every machine that opens the folder.
#[cfg(unix)]
#[test]
fn media_meta_leaves_a_record_the_cloud_holds_unwritten() {
    crate::infra::home::with_moss_home(|_| {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let cache = TransformCache::for_site(&crate::moss_paths::MossPaths::new(dir.path()));
        let oid = "e".repeat(64);
        let (_managed, _in_cloud, inode) = cloud_held_owned_record(&cache, &oid, 1);
        let meta = crate::build::cache::CachedMediaMeta { dimensions: Some((4, 3)), dominant_color: None, lqip_data_uri: None, is_animated: false };

        crate::build::scan::scan::write_media_meta(&cache, Some(&oid), None, "", 1, &meta);

        crate::build::cloud_readiness::storage::drain_cache_publications(&mut |_| {});
        assert_eq!(fs::metadata(cache.record_path(&oid)).unwrap().ino(), inode, "the record the cloud held is not replaced");
    });
}

/// A build that could not decode the picture left its content record without
/// a colour; the first machine that finds one brings that record up to date.
#[test]
fn media_meta_fills_in_a_colour_a_content_record_lacked() {
    crate::infra::home::with_moss_home(|_| {
        let dir = tempfile::tempdir().unwrap();
        let cache = TransformCache::for_site(&crate::moss_paths::MossPaths::new(dir.path()));
        let oid = "f".repeat(64);
        let meta = |color: Option<&str>| crate::build::cache::CachedMediaMeta { dimensions: Some((4, 3)), dominant_color: color.map(str::to_string), lqip_data_uri: None, is_animated: false };
        let write = |m| crate::build::scan::scan::write_media_meta(&cache, None, Some(&oid), "heic", 1, &m);
        let read = || crate::build::scan::scan::read_cached_meta(&cache, &oid, "heic").and_then(|m| m.dominant_color);

        write(meta(None));
        write(meta(Some("#808080")));
        assert_eq!(read().as_deref(), Some("#808080"));
        write(meta(None));
        assert_eq!(read().as_deref(), Some("#808080"), "a colourless record never replaces a coloured one");
    });
}

fn write_record_file_for_test(path: &std::path::Path, record: &TransformRecord) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_vec(record).unwrap()).unwrap();
}

#[test]
fn availability_owned_record_replace_removes_omitted_entries_and_keeps_later_merge() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let oid = "d".repeat(64);
        let path = cache.record_path(&oid);
        let entry = |name: &str| TransformEntry { kept_for: None, validation: None, oid: name.into(), size: 1, params: serde_json::Value::Null };
        let mut record = TransformRecord { source_oid: oid.clone(), source_size: 1, transforms: [("removed".into(), entry("old")), ("kept".into(), entry("kept"))].into_iter().collect() };
        cache.put(&record, RecordMode::Request).unwrap();
        let fault = TestFault::install(cache.root(), &path, StorageOperation::CacheWrite, 1000, std::time::Duration::from_millis(20));
        record.transforms.remove("removed");
        let _ = cache.put(&record, RecordMode::Request);
        let _ = cache.merge(&oid, 1, RecordMode::Request, |record| { record.transforms.insert("later".into(), entry("newer")); });
        drop(fault);
        let started = std::time::Instant::now();
        let observed = loop {
            let record: TransformRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            if record.transforms.contains_key("later") || started.elapsed() > std::time::Duration::from_secs(30) { break record; }
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert!(!observed.transforms.contains_key("removed"), "put is an owned replacement intent, so omitted entries must disappear");
        assert_eq!(observed.transforms["kept"].oid, "kept");
        assert_eq!(observed.transforms["later"].oid, "newer", "a later merge survives the older replacement's deferred publication");
    });
}

#[test]
fn availability_owned_record_delete_cannot_be_resurrected_by_older_pending_publication() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let oid = "e".repeat(64);
        let path = cache.record_path(&oid);
        let fault = TestFault::install(cache.root(), &path, StorageOperation::CacheWrite, 1000, std::time::Duration::from_millis(20));
        let _ = cache.merge(&oid, 1, RecordMode::Request, |record| {
            record.transforms.insert("invalid".into(), TransformEntry { kept_for: None, validation: None, oid: "invalid-old-output".into(), size: 1, params: serde_json::Value::Null });
        });
        let _ = cache.remove(&oid);
        drop(fault);
        let started = std::time::Instant::now();
        loop {
            if let Ok(token) = crate::build::lifecycle::try_begin_cache_gc(&paths) { drop(token); break; }
            assert!(started.elapsed() < std::time::Duration::from_secs(30));
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!path.exists(), "an owned delete shares the same revisioned key as the older pending writer");
    });
}

#[test]
fn availability_owned_record_delete_retries_its_actual_refused_operation() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::new(dir.path());
        let cache = TransformCache::for_site(&paths);
        let oid = "f".repeat(64);
        let path = cache.record_path(&oid);
        let record = TransformRecord { source_oid: oid.clone(), source_size: 1, transforms: HashMap::new() };
        cache.put(&record, RecordMode::Request).unwrap();
        let fault = TestFault::install(cache.root(), &path, StorageOperation::CacheRemove, 1000, std::time::Duration::from_millis(20));
        assert!(cache.remove(&oid).is_err(), "a refused deletion cannot be accepted before the actual operation completes");
        assert!(path.is_file());
        assert!(crate::build::lifecycle::try_begin_cache_gc(&paths).is_err());
        assert!(crate::build::lifecycle::park_for_rebuild(&paths, false, Default::default()).is_some());
        drop(fault);
        let started = std::time::Instant::now();
        while path.exists() && started.elapsed() < std::time::Duration::from_secs(30) { std::thread::sleep(std::time::Duration::from_millis(1)); }
        assert!(!path.exists(), "owned cache eviction recovers without another build");
    });
}

#[test]
fn availability_new_merge_after_owned_full_intent_survives_unreadable_old_record() {
    crate::infra::home::with_moss_home(|_| {
        use crate::build::cloud_readiness::{StorageOperation, storage::TestFault};
        for delete in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let paths = crate::moss_paths::MossPaths::new(dir.path());
            let cache = TransformCache::for_site(&paths);
            let oid = "1".repeat(64);
            let path = cache.record_path(&oid);
            let record = TransformRecord { source_oid: oid.clone(), source_size: 1, transforms: HashMap::new() };
            cache.put(&record, RecordMode::Request).unwrap();
            let stage = if delete { StorageOperation::CacheRemove } else { StorageOperation::CacheWrite };
            let blocked = TestFault::install(cache.root(), &path, stage, 1000, std::time::Duration::from_millis(20));
            if delete { let _ = cache.remove(&oid); } else { let _ = cache.put(&record, RecordMode::Request); }
            let read = TestFault::install(cache.root(), &path, StorageOperation::CacheRead, 1000, std::time::Duration::from_millis(20));
            let mut edited = false;
            let _ = cache.merge_via(&oid, 1, RecordMode::Request, &|_, _| Err(std::io::Error::from_raw_os_error(libc::EDEADLK)), |r| {
                edited = true;
                r.transforms.insert("reencoded".into(), TransformEntry { kept_for: None, validation: None, oid: "fresh".into(), size: 1, params: serde_json::Value::Null });
            });
            assert!(edited, "an owned replacement or accepted deletion supplies a complete baseline for the next edit");
            drop(read);
            drop(blocked);
            let started = std::time::Instant::now();
            loop {
                let observed = fs::read(&path).ok().and_then(|b| serde_json::from_slice::<TransformRecord>(&b).ok());
                if observed.is_some_and(|r| r.transforms.contains_key("reencoded")) { break; }
                assert!(started.elapsed() < std::time::Duration::from_secs(30));
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    });
}

#[test]
fn a_source_copy_is_stored_on_this_machine_only() {
    let (mp, objects_dir, _) = make_gc_test_dir("source_copy_local");
    let source = mp.cache_dir().join("report.pdf");
    fs::write(&source, b"%PDF a site's own file").unwrap();

    let oid = ObjectStore::for_site(&mp).store_source_file(&source).unwrap();

    assert!(ObjectStore::new(mp.cache_local_objects()).blob_path(&oid).exists(), "the copy is this machine's");
    assert!(!ObjectStore::new(objects_dir).blob_path(&oid).exists(), "the synced store gets none");
}

#[test]
fn gc_moves_a_source_copy_only_the_synced_store_holds_to_this_machine() {
    let (mp, objects_dir, _) = make_gc_test_dir("source_copy_moves");
    let bytes = b"%PDF stored by an older build";
    let oid = format!("{:x}", Sha256::digest(bytes));
    HashIndex {
        entries: [("report.pdf".to_string(), HashIndexEntry {
            stat: FileStat::whole_second(7, 1000), recorded_at: None, content_hash: oid.clone(),
        })].into_iter().collect(),
    }.save(&mp.cache_hash_index()).expect("save hash index");
    put_object(&objects_dir, &oid, bytes);

    let result = gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    assert_eq!(result.objects_removed, 0, "moved, not removed");
    assert_eq!(fs::read(ObjectStore::new(mp.cache_local_objects()).blob_path(&oid)).unwrap(), bytes);
    assert!(!ObjectStore::new(objects_dir).blob_path(&oid).exists());
}

#[test]
fn gc_drops_a_shared_copy_of_an_original_kept_as_its_own_output() {
    let (mp, objects_dir, transforms_dir) = make_gc_test_dir("kept_original_moves");
    let oid = "abcd".repeat(16);
    put_transform(&transforms_dir, &TransformRecord {
        source_oid: oid.clone(),
        source_size: 9,
        transforms: [("video/mp4".to_string(), TransformEntry { kept_for: None, validation: None, oid: oid.clone(), size: 9, params: serde_json::json!({}) })]
            .into_iter().collect(),
    });
    put_object(&objects_dir, &oid, b"web-ready");
    put_object(&mp.cache_local_objects(), &oid, b"web-ready");

    gc(&mp, &crate::build::lifecycle::gc_token_for_test()).expect("readable");

    assert!(ObjectStore::new(mp.cache_local_objects()).blob_path(&oid).exists(), "the record keeps it, on this machine");
    assert!(!ObjectStore::new(objects_dir).blob_path(&oid).exists(), "a source copy, though also an output, is not shared");
}

#[test]
fn a_saved_verified_index_spares_the_next_process_the_hash_and_still_catches_a_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("verified-blobs.json");
    let first = ObjectStore::new(dir.path().join("objects")).remembering_verified(&saved);
    let oid = first.store_bytes(b"valid bytes").unwrap();
    let other = first.store_bytes(b"other bytes").unwrap();
    let path = first.blob_path(&oid);
    for blob in [&path, &first.blob_path(&other)] {
        std::fs::OpenOptions::new().write(true).open(blob).unwrap().set_times(std::fs::FileTimes::new().set_modified(
            std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 123_456_789),
        )).unwrap();
    }
    super::blob_residency::HASH_READS.with(|count| count.set(0));
    assert_eq!(first.ready_blob(&oid), Some(path.clone()));
    assert_eq!(first.ready_blob(&other), Some(first.blob_path(&other)));
    first.save_verified().unwrap();
    assert_eq!(super::blob_residency::HASH_READS.with(|count| count.get()), 2);

    // A new process: a fresh store reading what the first one saved.
    let second = ObjectStore::new(dir.path().join("objects")).remembering_verified(&saved);
    assert_eq!(second.ready_blob(&oid), Some(path.clone()));
    assert_eq!(super::blob_residency::HASH_READS.with(|count| count.get()), 2, "verified at this stat by the last process");
    second.save_verified().unwrap();
    assert_eq!(HashIndex::load(&saved).entries.len(), 1, "a blob nobody asked about drops out of the saved index");

    // Rewritten in place at the same size: the stat moves, so it is hashed and refused.
    std::fs::write(&path, b"wrong bytes").unwrap();
    let third = ObjectStore::new(dir.path().join("objects")).remembering_verified(&saved);
    assert!(third.ready_blob(&oid).is_none());
    assert_eq!(super::blob_residency::HASH_READS.with(|count| count.get()), 3);
}

#[test]
fn a_store_for_one_pass_saves_every_blob_it_verified() {
    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("verified-blobs.json");
    let store = ObjectStore::new(dir.path().join("objects")).remembering_verified(&saved);
    let blobs = super::blob_residency::MAX_VERIFIED_BLOBS + 1;
    for n in 0..blobs {
        let oid = store.store_bytes(format!("blob {n}").as_bytes()).unwrap();
        assert!(store.ready_blob(&oid).is_some());
    }
    store.save_verified().unwrap();
    assert_eq!(HashIndex::load(&saved).entries.len(), blobs, "past the process-wide bound, nothing is cleared");
}

// The rewrite lands in the recorded ctime second whenever it follows the record
// within that second, which is when whole-second ctime cannot see it. It waits
// out one scheduler tick, since a kernel with tick-granular ctime gives a
// change within the tick the same ctime; a run that crosses a second boundary
// proves nothing, so it is tried again.
#[cfg(unix)]
#[test]
fn a_rewrite_that_restores_its_mtime_in_the_recorded_ctime_second_is_not_vouched_for() {
    for _ in 0..50 {
        let dir = tempfile::tempdir().unwrap();
        let saved = dir.path().join("verified-blobs.json");
        let first = ObjectStore::new(dir.path().join("objects")).remembering_verified(&saved);
        let oid = first.store_bytes(b"valid bytes").unwrap();
        let path = first.blob_path(&oid);
        std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_times(std::fs::FileTimes::new().set_modified(
            std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 123_456_789),
        )).unwrap();
        assert_eq!(first.ready_blob(&oid), Some(path.clone()));
        first.save_verified().unwrap();
        let recorded = FileStat::of(&std::fs::metadata(&path).unwrap());
        assert_ne!(recorded.mtime_nanos, Some(0), "premise: mtime has sub-second precision");

        std::thread::sleep(std::time::Duration::from_millis(20));
        FileStat::rewrite_in_place_keeping_mtime(&path, b"wrong bytes");
        let rewritten = FileStat::of(&std::fs::metadata(&path).unwrap());
        if rewritten.ctime != recorded.ctime || rewritten.ctime_nanos == recorded.ctime_nanos {
            continue;
        }
        assert_eq!(
            (rewritten.size, rewritten.mtime, rewritten.mtime_nanos, rewritten.inode),
            (recorded.size, recorded.mtime, recorded.mtime_nanos, recorded.inode),
        );

        let next = ObjectStore::new(dir.path().join("objects")).remembering_verified(&saved);
        super::blob_residency::HASH_READS.with(|count| count.set(0));
        assert!(next.ready_blob(&oid).is_none(), "the last build's index vouched for rewritten bytes");
        assert_eq!(super::blob_residency::HASH_READS.with(|count| count.get()), 1);
        assert!(!recorded.vouches_for(&rewritten, crate::build::stat::recording_clock()));
        return;
    }
    panic!("no rewrite landed in the recorded ctime second in 50 tries");
}

/// A cache whose one picture record names one stored blob.
fn cached_picture(name: &str) -> (TransformCache, String, PathBuf) {
    let dir = make_test_dir(name);
    let cache = TransformCache::new(dir.join("transforms"), ObjectStore::new(dir.join("objects")));
    let blob_oid = cache.objects.store_bytes(b"encoded picture").unwrap();
    let source_oid = "e".repeat(64);
    let entry = TransformEntry { kept_for: None, validation: None, oid: blob_oid.clone(), size: 15, params: serde_json::json!({}) };
    let record = TransformRecord { source_oid: source_oid.clone(), source_size: 1, transforms: HashMap::from([("image/webp".to_string(), entry)]) };
    cache.put(&record, RecordMode::Request).unwrap();
    let blob = cache.objects.blob_path(&blob_oid);
    (cache, source_oid, blob)
}

/// A cloud-only record is fetched, then the cloud-only blob it names: the
/// picture another machine encoded is downloaded, not encoded again.
#[test]
fn a_cloud_held_record_and_its_blob_are_fetched() {
    let (cache, source_oid, blob) = cached_picture("fetch_record_then_blob");
    let record = cache.record_path(&source_oid);
    let _record_cloud = crate::build::icloud::pretend::evicted_until_requested(&record);
    let _blob_cloud = crate::build::icloud::pretend::evicted_until_requested(&blob);
    assert_eq!(cache.request_cloud_held(&source_oid, "image/"), vec![record.clone()], "the blob is unknown until the record arrives");
    assert!(cache.fetch_cloud_held(&[source_oid.as_str()], "image/", &|| false));
    assert!(crate::build::icloud::pretend::requests_for(&record) >= 1);
    assert_eq!(crate::build::icloud::pretend::requests_for(&blob), 1);
    assert!(cache.find_cached_output(&source_oid, "image/webp", &serde_json::json!({}), RecordMode::Request).is_some(), "a hit, with no encode");
}

/// A download that never arrives ends when the caller gives up.
#[test]
fn a_fetch_that_never_arrives_ends_when_given_up() {
    let _short = ShortWaits::new();
    let (cache, source_oid, blob) = cached_picture("fetch_never_arrives");
    let _cloud = crate::build::icloud::pretend::evicted(&blob);
    let asked = std::cell::Cell::new(0);
    assert!(!cache.fetch_cloud_held(&[source_oid.as_str()], "image/", &|| { asked.set(asked.get() + 1); asked.get() > 2 }));
    assert_eq!(cache.request_cloud_held(&source_oid, "other/"), Vec::<PathBuf>::new(), "only the asked-for kind is fetched");
}

/// Every held picture's blob is asked for before any is waited on: one that
/// never arrives does not keep the provider from fetching the rest.
#[test]
fn every_held_picture_is_asked_for_before_any_is_waited_on() {
    let _short = ShortWaits::new();
    let (cache, [(stuck_oid, _), (other_oid, other_blob)], _cloud) = two_cloud_held_pictures("fetch_all_at_once");
    let asked = std::cell::Cell::new(0);
    assert!(!cache.fetch_cloud_held(&[stuck_oid.as_str(), other_oid.as_str()], "image/", &|| { asked.set(asked.get() + 1); asked.get() > 2 }));
    assert_eq!(crate::build::icloud::pretend::requests_for(&other_blob), 1, "asked for while the first picture was still on its way");
}

/// Two cached pictures whose records are in the cloud until asked for; the
/// first one's blob never arrives, the second's arrives once asked for.
fn two_cloud_held_pictures(name: &str) -> (TransformCache, [(String, PathBuf); 2], Vec<crate::build::icloud::pretend::Guard>) {
    let (cache, stuck_oid, stuck_blob) = cached_picture(name);
    let blob_oid = cache.objects.store_bytes(b"another encoded picture").unwrap();
    let other_oid = "f".repeat(64);
    let entry = TransformEntry { kept_for: None, validation: None, oid: blob_oid.clone(), size: 23, params: serde_json::json!({}) };
    cache.put(&TransformRecord { source_oid: other_oid.clone(), source_size: 1, transforms: HashMap::from([("image/webp".to_string(), entry)]) }, RecordMode::Request).unwrap();
    let other_blob = cache.objects.blob_path(&blob_oid);
    let mut cloud: Vec<_> = [&stuck_oid, &other_oid].iter().map(|oid| crate::build::icloud::pretend::evicted_until_requested(&cache.record_path(oid))).collect();
    cloud.push(crate::build::icloud::pretend::evicted(&stuck_blob));
    cloud.push(crate::build::icloud::pretend::evicted_until_requested(&other_blob));
    (cache, [(stuck_oid, stuck_blob), (other_oid, other_blob)], cloud)
}

/// The second pass's first wait fetches every deferred item's work: one
/// download that never arrives keeps no other worker's item waiting its turn.
#[test]
fn the_second_pass_fetches_every_deferred_item_together() {
    let _short = ShortWaits::new();
    let (cache, [(stuck_oid, _), (other_oid, other_blob)], _cloud) = two_cloud_held_pictures("second_pass_together");
    let work = super::LocalFirst::new(2);
    for oid in [&stuck_oid, &other_oid] {
        assert!(work.take().unwrap().defer_if_cloud_held(&cache, oid, "image/"));
    }
    let stuck = work.take().unwrap();
    assert_eq!((stuck.index, stuck.deferred), (0, true));
    let asked = std::cell::Cell::new(0);
    stuck.fetch(&cache, &stuck_oid, "image/", &|| { asked.set(asked.get() + 1); asked.get() > 2 });
    assert_eq!(crate::build::icloud::pretend::requests_for(&other_blob), 1, "the other item's work was asked for by the first wait");
}

/// A site's record found in the cloud is asked for in any folder, so the wait
/// for it, or the next read, finds it local.
#[test]
fn an_offline_record_is_asked_for_outside_a_managed_folder() {
    let dir = make_test_dir("offline_record_requested");
    let cache = TransformCache::for_site(&crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss")));
    let source_oid = "e".repeat(64);
    let record = cache.record_path(&source_oid);
    let _cloud = crate::build::icloud::pretend::evicted(&record);
    let read = cache.read_via(&source_oid, RecordMode::Request, &|_, _| Err(std::io::Error::from_raw_os_error(libc::EDEADLK)));
    assert!(matches!(read, super::records::RecordRead::Offline));
    assert_eq!(crate::build::icloud::pretend::requests_for(&record), 1);
}

/// Deferred items are handed out after every first-pass item, so a download
/// that never arrives delays none of the local ones.
#[test]
fn deferred_items_come_after_every_local_one() {
    let work = super::LocalFirst::new(3);
    let first = work.take().unwrap();
    first.defer();
    drop(first);
    let order: Vec<(usize, bool)> = std::iter::from_fn(|| work.take().map(|t| (t.index, t.deferred))).collect();
    assert_eq!(order, vec![(1, false), (2, false), (0, true)]);
}

/// The second pass waits for first-pass items still running, which may yet be
/// deferred, and an item that panics still ends its first pass.
#[test]
fn the_second_pass_waits_for_the_first_to_end() {
    let work = super::LocalFirst::new(2);
    let running = work.take().unwrap();
    let panicking = work.take().unwrap();
    std::thread::scope(|scope| {
        let second = scope.spawn(|| work.take().map(|t| (t.index, t.deferred)));
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || { let _ticket = panicking; panic!("encode failed") }));
        running.defer();
        drop(running);
        assert_eq!(second.join().unwrap(), Some((0, true)));
    });
    assert!(work.take().is_none());
}

/// The hash index lives in this computer's store, which the system may purge
/// while the build it marks stays in the folder. A sweep then would condemn
/// what that build still uses, in the synced store too: it must not run.
#[test]
fn a_sweep_stops_when_the_index_is_gone_but_its_build_is_not() {
    let (mp, objects_dir, _) = make_gc_test_dir("gc_index_purged");
    let oid = "ab".repeat(32);
    let blob = objects_dir.join(&oid[..2]).join(&oid[2..4]).join(&oid);
    fs::create_dir_all(blob.parent().unwrap()).unwrap();
    fs::write(&blob, b"still served").unwrap();
    fs::create_dir_all(mp.build_dir()).unwrap();
    fs::write(mp.hashes(), "{}").unwrap();
    let _ = fs::remove_file(mp.cache_hash_index());

    let refused = gc(&mp, &crate::build::lifecycle::gc_token_for_test());
    assert!(refused.is_err(), "swept with no index: {refused:?}");
    assert!(blob.exists());
}

#[test]
fn a_source_copy_moves_across_volumes_by_copy_then_remove() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("synced-blob");
    let to = tmp.path().join("local").join("blob");
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::write(&from, b"bytes").unwrap();
    let cross_device = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));

    assert!(crate::build::io_utils::move_across_volumes(&from, &to, cross_device));
    assert_eq!(fs::read(&to).unwrap(), b"bytes");
    assert!(!from.exists());
    assert_eq!(fs::read_dir(to.parent().unwrap()).unwrap().count(), 1, "no copy left pending");

    fs::write(&from, b"bytes").unwrap();
    let refused = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    assert!(!crate::build::io_utils::move_across_volumes(&from, &tmp.path().join("local").join("other"), refused));
    assert!(from.exists(), "any other failure keeps the original");
}
