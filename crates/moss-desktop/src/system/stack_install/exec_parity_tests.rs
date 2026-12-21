use super::*;
use moss_build::plugins::contributions::stack::StackSource;
use std::sync::Mutex;
use tempfile::TempDir;

/// `LOCAL_DMG_ENV` is a process-wide env var and cargo runs tests in this
/// binary on parallel threads. Only one test here sets it, but every test
/// that calls `obtain_stack_artifact` must serialize against that one, or a
/// concurrent run can see the other's environment and take the wrong arm.
static LOCAL_DMG_ENV_LOCK: Mutex<()> = Mutex::new(());

fn download_stack(sha256: Option<&str>) -> StackContribution {
    StackContribution {
        id: "onionpress".to_string(),
        display_name: None,
        version: "v1".to_string(),
        sources: vec![StackSource::Download {
            platform: None,
            url: "https://example.invalid/onionpress.dmg".to_string(),
            sha256: sha256.map(str::to_string),
            archive_format: "dmg".to_string(),
            executable: None,
        }],
        start: vec![],
        stop: vec![],
        uninstall: vec![],
        recover: vec![],
        self_heal_grace_secs: None,
        preserve_on_uninstall: vec![],
        hooks: Default::default(),
    }
}

/// `MOSS_STACKS_ROOT` is a process-wide env var, guarded the same way
/// `LOCAL_DMG_ENV_LOCK` guards `LOCAL_DMG_ENV` below.
static STACKS_ROOT_ENV_LOCK: Mutex<()> = Mutex::new(());

/// A genuine local-override install: `LOCAL_DMG_ENV` short-circuits before
/// `obtain_stack_artifact` ever reaches the executor (`obtain.rs:68-81`),
/// so this proves the override path's own receipt fields — it is not, and
/// was wrongly labeled as, the parity test against the executor (see
/// `a_cached_install_records_the_same_receipt_fields` below).
#[test]
fn a_local_install_records_the_same_receipt_fields() {
    let _guard = LOCAL_DMG_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().expect("tempdir");
    let dmg_path = tmp.path().join("local.dmg");
    std::fs::write(&dmg_path, b"not a real dmg, just bytes for the override path")
        .expect("write fake local dmg");
    std::env::set_var(LOCAL_DMG_ENV, &dmg_path);
    let registry = DetachedRegistry::new();
    let scope = stack_task_scope(&registry, "exec-parity-test");
    let stack_dir = tmp.path().join("stack-dir");
    let result = obtain_stack_artifact(&scope, &stack_dir, None);
    std::env::remove_var(LOCAL_DMG_ENV);

    let (_source, stamp) = result.expect("a local override must obtain without a declaration");
    assert_eq!(stamp.version, "local");
    assert_eq!(stamp.sha256, "", "the local override is exempt from the pin comparison");
    assert_eq!(stamp.origin, Some(Origin::Local));
}

/// Parity test for the `Cached` arm of the executor.
/// `obtain_stack_artifact` actually
/// reaches `stack_exec::obtain` on this path (the `LOCAL_DMG_ENV` arm above
/// never does), so this is the one that proves the executor's `Cached`
/// adoption produces the same receipt fields `install_onionpress_locked`
/// records. No network is reached: pre-seeding the cache with bytes that
/// already match the declared sha256 makes `adopt_or_refuse_cached` return
/// true before `fetch_verified` is ever called — the same pattern
/// `stack_exec::artifact_tests` uses at its own `Cached` arm
/// (`crates/moss-build/src/system/stack_exec/artifact_tests.rs:47`).
#[test]
fn a_cached_install_records_the_same_receipt_fields() {
    let _local_guard = LOCAL_DMG_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = STACKS_ROOT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().expect("tempdir");
    std::env::set_var("MOSS_STACKS_ROOT", tmp.path());

    // `stacks_root()/.cache/{id}-{version}.{format}` — the exact name
    // `stack_exec::artifact::obtain` derives from the declaration below.
    let cache_dir = tmp.path().join(".cache");
    std::fs::create_dir_all(&cache_dir).expect("create cache dir");
    let cached_path = cache_dir.join("onionpress-v1.dmg");
    std::fs::write(&cached_path, b"not a real dmg, just bytes the cache already has")
        .expect("pre-seed the cache");
    let sha256 = moss_build::system::large_download::file_sha256(&cached_path)
        .expect("hash the seeded file");

    let stack = download_stack(Some(&sha256));
    let registry = DetachedRegistry::new();
    let scope = stack_task_scope(&registry, "exec-parity-test");
    let stack_dir = tmp.path().join("stack-dir");

    let result = obtain_stack_artifact(&scope, &stack_dir, Some(&stack));
    std::env::remove_var("MOSS_STACKS_ROOT");

    let (source, stamp) = result.expect("a cached artifact matching the pin must be adopted");
    assert_eq!(source.path(), cached_path.as_path(), "the pre-seeded file must be adopted as-is");
    assert_eq!(stamp.version, "v1");
    assert_eq!(stamp.sha256, sha256);
    assert_eq!(stamp.origin, Some(Origin::Pinned));
}

/// Both hash refusals fire before any bytes move, and
/// neither reaches the network. A missing `sha256` is `pin::download_source`'s
/// own refusal; a placeholder `sha256` passes that check and is caught by
/// `obtain_stack_artifact` itself, one line above the executor's `obtain` call.
#[test]
fn a_missing_or_placeholder_hash_refuses_before_any_bytes_move() {
    let _guard = LOCAL_DMG_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let missing = download_stack(None);
    let err = pin::download_source(&missing)
        .expect_err("a download source with no sha256 must be refused");
    assert!(err.contains("sha256"), "{err}");

    let placeholder = download_stack(Some("<PLACEHOLDER: pin not released yet>"));
    let registry = DetachedRegistry::new();
    let scope = stack_task_scope(&registry, "exec-parity-test");
    let tmp = TempDir::new().expect("tempdir");
    let stack_dir = tmp.path().join("stack-dir");
    // `DmgSource` (the `Ok` side) has no `Debug` impl, so `expect_err` can't
    // be used here; match instead of deriving it just for this test.
    match obtain_stack_artifact(&scope, &stack_dir, Some(&placeholder)) {
        Err(err) => assert!(err.contains("placeholder"), "{err}"),
        Ok(_) => panic!("a placeholder sha256 must be refused before any download attempt"),
    }
}
