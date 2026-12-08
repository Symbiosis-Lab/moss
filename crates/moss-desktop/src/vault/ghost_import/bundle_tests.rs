use super::*;
/// What the engine does with a handoff directory: one private directory of
/// reader files per import.
#[cfg(unix)]
fn engine_keeps(readers: &Readers, files: &[(&str, &[u8])]) -> PathBuf {
    let kept = readers.directory().join(uuid::Uuid::new_v4().to_string());
    create_private_dir(&kept).unwrap();
    for (name, bytes) in files { private_write(&kept.join(name), bytes).unwrap(); }
    kept
}

#[cfg(unix)]
#[test]
fn staging_is_private_and_deleted() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let bundle = Bundle::create(&root.path().join("cache")).unwrap();
    let path = bundle.path().to_owned();
    bundle.write("export.json", b"private posts").unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(fs::metadata(path.join("export.json")).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(bundle.write("../escape", b"bad").is_err());
    bundle.remove().unwrap();
    assert!(!path.exists());
}

#[cfg(unix)]
#[test]
fn a_claim_is_the_waiting_list_once_the_engine_writes_readers_into_it() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let readers = preserve_members(&data, &site).unwrap();
    let directory = readers.directory().to_owned();
    assert!(directory.starts_with(fs::canonicalize(data.join("imports")).unwrap()));
    assert_eq!(fs::metadata(directory.join("pending.json")).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(pending_members(&data, &site).unwrap().is_none(), "no reader written yet");
    assert!(preserve_members(&data, &site).is_err(), "an import in progress holds the claim");
    let kept = engine_keeps(&readers, &[("members.json", br#"{"members":[{"email":"a@example.test"},{"email":"b@example.test"},{"email":"c@example.test"}]}"#)]);
    drop(readers);
    let record = pending_members(&data, &site).unwrap().unwrap();
    assert_eq!((record.readers, record.directory.as_path()), (3, directory.as_path()));
    assert!(preserve_members(&data, &site).is_err(), "an unconsumed list is never overwritten");
    assert_eq!(fs::read_dir(&site).unwrap().count(), 0);
    assert!(remove_pending_members(&data, &site, "stale-report").is_err());
    assert!(kept.exists());
    remove_pending_members(&data, &site, &record.id).unwrap();
    assert!(!directory.exists());
    assert!(pending_members(&data, &site).unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn a_claim_the_engine_wrote_nothing_into_is_gone_and_a_crashed_one_is_replaced() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let readers = preserve_members(&data, &site).unwrap();
    let directory = readers.directory().to_owned();
    drop(readers);
    assert!(!directory.exists());
    // A process that quit mid-import leaves its record and no readers.
    let readers = preserve_members(&data, &site).unwrap();
    std::mem::forget(readers);
    CLAIMED.lock().unwrap().retain(|claimed| claimed != &directory);
    assert!(directory.join("pending.json").exists());
    assert!(pending_members(&data, &site).unwrap().is_none());
    drop(preserve_members(&data, &site).expect("an empty record is replaced"));
    assert!(!directory.exists());
}

#[cfg(unix)]
#[test]
fn discarded_readers_are_deleted_with_whatever_the_engine_wrote() {
    let root = tempfile::tempdir().unwrap();
    let readers = discarded_readers(&root.path().join("cache")).unwrap();
    let directory = readers.directory().to_owned();
    engine_keeps(&readers, &[("members.csv", b"email\nreader@example.test\n")]);
    drop(readers);
    assert!(!directory.exists());
}

#[cfg(unix)]
#[test]
fn readers_are_counted_from_ghost_csv_when_no_json_was_kept() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let readers = preserve_members(&data, &site).unwrap();
    engine_keeps(&readers, &[("members.csv", b"email,name\na@example.test,\"Ann, B\"\nb@example.test,Bo\n"), ("email-disabled.csv", b"email\nb@example.test\n")]);
    drop(readers);
    assert_eq!(pending_members(&data, &site).unwrap().unwrap().readers, 2);
}

/// A Ghost import leaves its readers waiting; adding them reads only the
/// addresses Ghost still emails, once each, and only for the list reported.
#[cfg(unix)]
#[test]
fn the_waiting_list_adds_only_readers_ghost_still_emails() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let readers = preserve_members(&data, &site).unwrap();
    engine_keeps(&readers, &[("members.json", br#"{"members":[
        {"email":"news@example.test","newsletters":[{"id":"n1"}]},
        {"email":"left@example.test","newsletters":[]},
        {"email":" old@example.test ","subscribed":true},
        {"email":"off@example.test","subscribed":false},
        {"email":"plain@example.test"},
        {"email":"NEWS@example.test","newsletters":[{"id":"n1"}]},
        {"email":"not-an-address"}
    ]}"#)]);
    drop(readers);
    let record = pending_members(&data, &site).unwrap().unwrap();
    assert_eq!(record.readers, 3);
    assert!(pending_emails(&data, &site, "stale-report").is_err());
    assert_eq!(pending_emails(&data, &site, &record.id).unwrap(),
        ["news@example.test", "old@example.test", "plain@example.test"]);
    assert!(pending_members(&data, &site).unwrap().is_some(), "reading the list does not consume it");
}

#[cfg(unix)]
#[test]
fn a_csv_reader_ghost_stopped_emailing_is_not_waiting() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let readers = preserve_members(&data, &site).unwrap();
    engine_keeps(&readers, &[("members.csv", b"email,subscribed_to_emails\na@example.test,true\nb@example.test,false\n")]);
    drop(readers);
    let record = pending_members(&data, &site).unwrap().unwrap();
    assert_eq!(pending_emails(&data, &site, &record.id).unwrap(), ["a@example.test"]);
}

#[cfg(unix)]
#[test]
fn failures_drop_staging_and_symlink_storage_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let bundle = Bundle::create(&root.path().join("cache")).unwrap();
    let path = bundle.path().to_owned();
    drop(bundle);
    assert!(!path.exists());
    std::os::unix::fs::symlink(root.path(), root.path().join("escape")).unwrap();
    assert!(Bundle::create(&root.path().join("escape")).is_err());
}

#[cfg(unix)]
#[test]
fn private_storage_refuses_ancestor_symlinks_into_the_site_before_writing() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let linked = root.path().join("linked-parent");
    std::os::unix::fs::symlink(&site, &linked).unwrap();
    assert!(storage_outside_site(&linked.join("cache"), &site).is_err());
    assert_eq!(fs::read_dir(&site).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn pending_record_refuses_tampering_and_does_not_touch_other_folders() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let other = root.path().join("other"); fs::create_dir(&other).unwrap();
    let data = root.path().join("data");
    let readers = preserve_members(&data, &site).unwrap();
    let file = engine_keeps(&readers, &[("members.json", br#"{"members":[{}]}"#)]).join("members.json");
    drop(readers);
    let report = pending_members(&data, &site).unwrap().unwrap().report();
    assert!(pending_members(&data, &other).unwrap().is_none());
    assert!(remove_pending_members(&data, &other, &report.id).is_err());
    fs::remove_file(&file).unwrap();
    let sentinel = root.path().join("sentinel"); fs::write(&sentinel, b"keep").unwrap();
    std::os::unix::fs::symlink(&sentinel, &file).unwrap();
    assert!(pending_members(&data, &site).is_err());
    assert!(remove_pending_members(&data, &site, &report.id).is_err());
    assert_eq!(fs::read(sentinel).unwrap(), b"keep");
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_import_keeps_no_readers_even_those_the_engine_wrote() {
    for engine_wrote in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let site = root.path().join("site"); fs::create_dir(&site).unwrap();
        let data = root.path().join("data");
        let bundle = Bundle::create(&root.path().join("cache")).unwrap();
        bundle.write("export.json", br#"{"db":[{"data":{"posts":[]}}]}"#).unwrap();
        let staging = bundle.path().to_owned();
        let (result, kept): (Result<(), String>, bool) = crate::vault::ghost_import::import_export(
            crate::vault::ghost_import::Export::Bundle(bundle), None, &data, &site,
            |source, options, _| {
                let export = source.unwrap();
                assert_eq!(export, staging);
                let directory = options.private_members_dir.unwrap();
                assert!(directory.join("pending.json").exists(), "claimed BEFORE content handoff");
                if engine_wrote {
                    let kept = directory.join("engine");
                    create_private_dir(&kept).unwrap();
                    private_write(&kept.join("members.json"), br#"{"members":[{},{}]}"#).unwrap();
                }
                async { Err("import interrupted".into()) }
            },
        ).await;
        assert!(result.is_err());
        assert!(!kept, "nothing to announce");
        assert!(!staging.exists());
        assert!(pending_members(&data, &site).unwrap().is_none(), "a retry is not refused for readers of a failed import");
        assert_eq!(fs::read_dir(data.join("imports")).unwrap().count(), 0, "no reader data is left behind");
        assert_eq!(fs::read_dir(&site).unwrap().count(), 0);
    }
}

#[cfg(unix)]
fn kept_list(root: &Path, folder: &Path) -> PathBuf {
    let readers = preserve_members(&root.join("data"), folder).unwrap();
    engine_keeps(&readers, &[("members.json", br#"{"members":[{}]}"#)]);
    drop(readers);
    pending_members(&root.join("data"), folder).unwrap().unwrap().directory
}

#[cfg(unix)]
#[test]
fn the_start_sweep_deletes_the_list_of_a_folder_that_is_gone() {
    let root = tempfile::tempdir().unwrap();
    let gone = root.path().join("moved-away");
    fs::create_dir(&gone).unwrap();
    let kept = root.path().join("still-here");
    fs::create_dir(&kept).unwrap();
    let gone_list = kept_list(root.path(), &gone);
    let kept_list = kept_list(root.path(), &kept);
    fs::remove_dir(&gone).unwrap();
    sweep_handoffs(&root.path().join("data"));
    assert!(!gone_list.exists());
    assert!(kept_list.exists());
}

#[cfg(unix)]
#[test]
fn an_unclaimed_list_is_kept_for_the_retention_then_deleted() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let list = kept_list(root.path(), &site);
    let data = root.path().join("data");
    let now = std::time::SystemTime::now();
    sweep_at(&data, now + UNCLAIMED_RETENTION - std::time::Duration::from_secs(60));
    assert!(list.exists());
    sweep_at(&data, now + UNCLAIMED_RETENTION + std::time::Duration::from_secs(60));
    assert!(!list.exists());
}

#[cfg(unix)]
#[test]
fn a_list_left_without_its_record_is_swept_after_the_retention() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let orphan = data.join("imports").join("crashed-mid-write");
    fs::create_dir_all(&orphan).unwrap();
    fs::write(orphan.join("members.json"), b"private readers").unwrap();
    let now = std::time::SystemTime::now();
    sweep_at(&data, now + UNCLAIMED_RETENTION - std::time::Duration::from_secs(60));
    assert!(orphan.exists());
    sweep_at(&data, now + UNCLAIMED_RETENTION + std::time::Duration::from_secs(60));
    assert!(!orphan.exists());
}

#[cfg(unix)]
#[test]
fn the_start_sweep_deletes_a_record_its_import_never_wrote_readers_beside() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let readers = preserve_members(&data, &site).unwrap();
    let directory = readers.directory().to_owned();
    std::mem::forget(readers);
    CLAIMED.lock().unwrap().retain(|claimed| claimed != &directory);
    sweep_handoffs(&data);
    assert!(!directory.exists());
}
