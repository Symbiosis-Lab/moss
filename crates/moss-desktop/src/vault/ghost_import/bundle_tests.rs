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
    assert_eq!((record.readers, record.directory.as_path()), (0, directory.as_path()));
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
    assert_eq!(pending_members(&data, &site).unwrap().unwrap().readers, 0);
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
    engine_keeps(&readers, &[("members.json", br#"{"moss_single_newsletter_id":"n1","members":[
        {"email":"news@example.test","newsletters":[{"id":"n1"}]},
        {"email":"left@example.test","newsletters":[]},
        {"email":" old@example.test ","subscribed":true,"newsletters":[{"id":"n1"}]},
        {"email":"off@example.test","subscribed":false},
        {"email":"plain@example.test"},
        {"email":"NEWS@example.test","newsletters":[{"id":"n1"}]},
        {"email":"not-an-address"}
    ]}"#)]);
    drop(readers);
    let record = pending_members(&data, &site).unwrap().unwrap();
    assert!(record.needs_sign_in);
    assert_eq!(record.readers, 2);
    assert!(pending_emails(&data, &site, "stale-report").is_err());
    assert!(pending_emails(&data, &site, &record.id).is_err(), "an unsigned bundle cannot assert site-wide consent");
    assert!(pending_members(&data, &site).unwrap().is_some(), "reading the list does not consume it");
}

#[cfg(unix)]
#[test]
fn a_retained_csv_skips_unusable_addresses_and_honors_withdrawals() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let bytes = b"email,subscribed_to_emails\n A@example.test ,true\n,false\n   ,false\nbad,true\nb@example.test,true\nB@example.test,false\nc@example.test,\n";
    for discard in [true, false] {
        let readers = preserve_members(&data, &site).unwrap();
        engine_keeps(&readers, &[("members.csv", bytes)]);
        drop(readers);
        let record = pending_members(&data, &site).unwrap().unwrap();
        assert_eq!(record.readers, 1);
        assert_eq!(waiting_emails(&reader_files(&record.directory)).unwrap(), (vec!["a@example.test".into()], 1));
        assert_eq!(pending_emails(&data, &site, &record.id).unwrap(), ["a@example.test"]);
        if discard {
            remove_pending_members(&data, &site, &record.id).unwrap();
        } else {
            assert!(subscribers::append_csv(&data, &site, "stale").is_err());
            assert_eq!(subscribers::append_csv(&data, &site, &record.id).unwrap(), 1);
            let rows = subscribers::local_rows(&data, &site, None).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].email, "a@example.test");
        }
        assert!(pending_members(&data, &site).unwrap().is_none());
    }
    assert!(subscribers::csv_entries(b"email,subscribed_to_emails\nmissing-column\n", "csv").is_err());
}

#[cfg(unix)]
#[test]
fn retained_csv_without_an_address_is_discardable_but_cannot_be_consumed() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site"); fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let retain = |bytes: &[u8]| {
        let readers = preserve_members(&data, &site).unwrap();
        engine_keeps(&readers, &[("members.csv", bytes)]);
        drop(readers);
        pending_members(&data, &site).unwrap().unwrap()
    };
    let bytes = b"email,subscribed_to_emails\n,false\ninvalid,true\n";
    let record = retain(bytes);
    assert_eq!(record.readers, 0);
    assert!(subscribers::append_csv(&data, &site, &record.id).is_err());
    assert_eq!(pending_members(&data, &site).unwrap().unwrap().id, record.id);
    assert_eq!(private_read(&reader_files(&record.directory)[0]).unwrap(), bytes);
    remove_pending_members(&data, &site, &record.id).unwrap();
    assert!(pending_members(&data, &site).unwrap().is_none());
    let record = retain(b"email,subscribed_to_emails\nleft@example.test,false\n");
    assert_eq!(waiting_emails(&reader_files(&record.directory)).unwrap().1, 1);
    assert_eq!(subscribers::append_csv(&data, &site, &record.id).unwrap(), 0);
    assert!(pending_members(&data, &site).unwrap().is_none());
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
    let report = MemberReport::from(pending_members(&data, &site).unwrap().unwrap());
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
        let mut bundle = Bundle::create(&root.path().join("cache")).unwrap();
        bundle.source = "https://writer.example/".into();
        bundle.write("export.json", br#"{"db":[{"data":{"posts":[]}}]}"#).unwrap();
        let staging = bundle.path().to_owned();
        let (result, kept): (Result<(), String>, bool) = crate::vault::ghost_import::import_export(
            crate::vault::ghost_import::Export::Bundle(bundle), None, &data, &site, || true,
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

#[cfg(unix)]
pub(super) fn staged(data: &Path, site: &Path, json: &[u8]) {
    staged_source(data, site, "https://example.com/", json);
}

#[cfg(unix)]
fn staged_source(data: &Path, site: &Path, source: &str, json: &[u8]) {
    let readers = preserve_signed_in(data, site, source).unwrap();
    let mut members: serde_json::Value = serde_json::from_slice(json).unwrap();
    members["moss_complete"] = true.into();
    let bytes = serde_json::to_vec(&members).unwrap();
    engine_keeps(&readers, &[("members.json", &bytes)]);
    assert!(readers.settle_signed_in(&Ok::<(), ()>(())).unwrap());
}

#[cfg(unix)]
#[test]
fn ghost_local_view_uses_the_private_list_and_only_excludes_from_csv() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let site = root.path().join("site");
    let dir = site.join(".moss/data/email");
    fs::create_dir_all(&dir).unwrap();
    let csv = dir.join("subscribers.csv");
    fs::write(&csv, "email,scope,status,subscribedAt\nbroken\n").unwrap();
    let local = || subscribers::local_rows(&data, &site, None);
    assert!(local().unwrap().is_empty());
    assert!(!data.exists());
    fs::write(&csv, "email,scope,status,subscribedAt\nfake@example.test,,queued,2026-01-01\noff@example.test,,unsubscribed,2026-01-01\n").unwrap();
    assert!(local().unwrap().is_empty());
    staged(&data, &site, br#"{"moss_single_newsletter_id":"one","members":[
        {"email":"reader@example.test","newsletters":[{"id":"one"}]},
        {"email":"off@example.test","newsletters":[{"id":"one"}]}
    ]}"#);
    queue_subscribers(&data, &site).unwrap();
    let rows = local().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].email, "reader@example.test");
    use std::os::unix::fs::PermissionsExt;
    use crate::email::{storage, OutboxOp};
    let original_site = root.path().join("saved-site");
    fs::rename(&site, &original_site).unwrap();
    fs::create_dir_all(&dir).unwrap();
    let link = dir.join("ghost-readers");
    private_write(&link, &fs::read(original_site.join(".moss/data/email/ghost-readers")).unwrap()).unwrap();
    assert!(local().is_err());
    fs::rename(&site, root.path().join("replacement")).unwrap();
    fs::rename(original_site, &site).unwrap();
    let private = data.join("ghost-subscribers");
    fs::set_permissions(&private, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(local().is_err());
    assert_eq!(fs::metadata(&private).unwrap().permissions().mode() & 0o777, 0o755);
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    let moved = data.join("saved");
    fs::rename(&private, &moved).unwrap();
    assert!(local().is_err());
    assert!(!private.exists());
    fs::rename(moved, private).unwrap();
    let outbox = dir.join("outbox.jsonl");
    storage::outbox_append(&outbox, &OutboxOp::Add {
        id: "attempt".into(), ts: 0, email: "reader@example.test".into(), scope: String::new(),
    }).unwrap();
    let original = fs::read(&outbox).unwrap();
    assert!(local().unwrap().is_empty());
    assert_eq!(fs::read(&outbox).unwrap(), original);
    fs::remove_file(outbox).unwrap();
    fs::write(dir.join("ghost-readers"), "replaced").unwrap();
    assert!(local().is_err());
    assert!(!dir.join("outbox.jsonl").exists());
}

#[cfg(unix)]
#[test]
fn ghost_subscribers_stay_private_across_restart_and_local_removal() {
    use crate::email::{storage, SubscriberStatus};
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let members = br#"{"moss_single_newsletter_id":"n","members":[
        {"email":"yes@example.test","newsletters":[{"id":"n"}],"email_suppression":{"suppressed":false}},
        {"email":"YES@example.test","newsletters":[{"id":"n"}]},
        {"email":"other@example.test","newsletters":[{"id":"different"}]},
        {"email":"disabled@example.test","newsletters":[{"id":"n"}],"email_suppression":{"suppressed":true}},
        {"email":"left@example.test","newsletters":[],"subscribed":true},
        {"email":"off@example.test","newsletters":[{"id":"n"}]},
        {"email":"OFF@example.test","subscribed":false},
        {"email":"unknown@example.test"},
        {"email":"bad","newsletters":[{"id":"n"}]}
    ]}"#;
    staged(&data, &site, members);
    assert_eq!(queue_subscribers(&data, &site).unwrap(), 2);
    let dir = site.join(".moss/data/email");
    let link = dir.join("ghost-readers");
    assert_eq!(fs::metadata(&link).unwrap().permissions().mode() & 0o777, 0o600);
    let id = fs::read_to_string(&link).unwrap();
    assert!(uuid::Uuid::parse_str(&id).is_ok());
    assert!(pending_members(&data, &site).unwrap().is_none());
    sweep_at(&data, std::time::SystemTime::now() + UNCLAIMED_RETENTION);
    let mut rows = vec![];
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert_eq!(rows.len(), 2);
    rows.sort_by(|a, b| b.email.cmp(&a.email));
    assert_eq!(rows[0].email, "yes@example.test");
    assert_eq!(rows[0].status, SubscriberStatus::Queued);
    assert_eq!(rows[1].status, SubscriberStatus::Uncertain);
    assert!(subscribers::remove_local(&data, &site, "YES@example.test", true).unwrap());
    staged(&data, &site, members);
    assert_eq!(queue_subscribers(&data, &site).unwrap(), 1);
    assert_eq!(fs::read_to_string(&link).unwrap(), id);
    assert!(storage::outbox_read(&dir.join("outbox.jsonl")).unwrap().is_empty());
    assert!(!dir.join("subscribers.csv").exists());
    fs::write(&link, "forged").unwrap();
    assert!(subscribers::append_local(&data, &site, &mut vec![]).is_err());
    let copy = root.path().join("copy");
    fs::create_dir_all(copy.join(".moss/data/email")).unwrap();
    private_write(&copy.join(".moss/data/email/ghost-readers"), id.as_bytes()).unwrap();
    assert!(subscribers::append_local(&data, &copy, &mut vec![]).is_err());
}

#[cfg(unix)]
#[test]
fn ghost_ambiguous_consent_never_reaches_manual_add_or_overwrites_an_existing_address() {
    use crate::email::{storage, SubscriberStatus};
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let mut members: Vec<_> = (0..101).map(|n| serde_json::json!({
        "email":format!("reader{n}@example.test"), "newsletters":[{"id":"one"}]
    })).collect();
    members.push(serde_json::json!({"email":"other@example.test","subscribed":false}));
    let input = serde_json::to_vec(&serde_json::json!({"members":members})).unwrap();
    staged(&data, &site, &input);
    let handoff = handoff_header(&member_directory(&data, &site).unwrap()).unwrap().unwrap();
    assert!(pending_members(&data, &site).unwrap().is_none());
    assert!(pending_emails(&data, &site, &handoff.id).is_err());
    assert_eq!(queue_subscribers(&data, &site).unwrap(), 101);
    let mut rows = vec![];
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert_eq!(rows.len(), 101);
    assert!(rows.iter().all(|row| row.status == SubscriberStatus::Uncertain));
    rows.truncate(2);
    rows[0].status = SubscriberStatus::Confirmed;
    rows[1].status = SubscriberStatus::Unsubscribed;
    storage::subscribers_write(&site.join(".moss/data/email/subscribers.csv"), &rows).unwrap();
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert_eq!(rows.len(), 101);
    assert_eq!(rows[0].status, SubscriberStatus::Confirmed);
    assert_eq!(rows[1].status, SubscriberStatus::Unsubscribed);
    assert!(!subscribers::remove_local(&data, &site, "reader0@example.test", false).unwrap());
}

#[cfg(unix)]
#[test]
fn ghost_only_completed_signed_in_handoffs_recover_and_masked_rows_survive() {
    use crate::email::{storage, OutboxOp};
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let members = br#"{"moss_single_newsletter_id":"n","members":[{"email":"one@example.test","newsletters":[{"id":"n"}]}]}"#;
    let readers = preserve_members(&data, &site).unwrap();
    engine_keeps(&readers, &[("members.json", members)]);
    assert_eq!(recover_subscribers(&data, &site).unwrap(), None);
    assert!(readers.settle(&Ok::<(), ()>(())));
    assert_eq!(recover_subscribers(&data, &site).unwrap(), None);
    let legacy = pending_members(&data, &site).unwrap().unwrap();
    remove_pending_members(&data, &site, &legacy.id).unwrap();
    staged(&data, &site, members);
    let outbox = site.join(".moss/data/email/outbox.jsonl");
    storage::outbox_append(&outbox, &OutboxOp::Add {
        id:"attempt".into(), ts: 0, email: "one@example.test".into(), scope: String::new(),
    }).unwrap();
    assert_eq!(recover_subscribers(&data, &site).unwrap(), Some(0));
    assert!(pending_members(&data, &site).unwrap().is_none());
    storage::outbox_remove(&outbox, &["attempt".into()]).unwrap();
    assert!(subscribers::local_only(&data, &site, "one@example.test").unwrap());
    staged_source(&data, &site, "https://another.example/", br#"{"members":[{"email":"two@example.test","subscribed":true}]}"#);
    assert_eq!(recover_subscribers(&data, &site).unwrap(), Some(2));
    assert_eq!(recover_subscribers(&data, &site).unwrap(), None);
    let mut rows = vec![];
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert_eq!(rows.len(), 2);
    let link = site.join(".moss/data/email/ghost-readers");
    fs::remove_file(&link).unwrap();
    staged(&data, &site, members);
    assert!(queue_subscribers(&data, &site).is_err());
    assert!(handoff_header(&member_directory(&data, &site).unwrap()).unwrap().is_some());
    assert!(pending_members(&data, &site).unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn ghost_local_changes_account_for_overlapping_outbox_additions() {
    use crate::email::{storage, OutboxOp, ImportMode, ImportRow};
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    staged(&data, &site, br#"{"members":[
        {"email":"one@example.test","subscribed":true},
        {"email":"two@example.test","subscribed":true},
        {"email":"three@example.test","subscribed":true}
    ]}"#);
    assert_eq!(queue_subscribers(&data, &site).unwrap(), 3);
    let outbox = site.join(".moss/data/email/outbox.jsonl");
    storage::outbox_append(&outbox, &OutboxOp::Add {
        id:"add".into(), ts: 0, email:" ONE@example.test ".into(), scope:String::new(),
    }).unwrap();
    storage::outbox_append(&outbox, &OutboxOp::Import {
        id:"import".into(), ts: 1, mode:ImportMode::Trusted,
        rows:vec![ImportRow { email:"two@example.test".into(), scope:String::new() }],
    }).unwrap();
    for email in ["one@example.test", " TWO@example.test "] {
        assert!(!subscribers::local_only(&data, &site, email).unwrap());
        assert!(!subscribers::remove_local(&data, &site, email, false).unwrap());
    }
    storage::outbox_append(&outbox, &OutboxOp::SetScope {
        id:"scope".into(), ts: 2, email:"three@example.test".into(), scope:"en".into(),
    }).unwrap();
    assert!(subscribers::local_only(&data, &site, " THREE@example.test ").unwrap());
    assert!(subscribers::remove_local(&data, &site, " three@example.test ", true).unwrap());
    storage::outbox_remove(&outbox, &["add".into(), "import".into(), "scope".into()]).unwrap();
    let mut rows = vec![];
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert!(rows.is_empty());
}

#[cfg(unix)]
#[test]
fn ghost_reimport_reconciles_only_the_same_complete_source() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    staged(&data, &site, br#"{"members":[{"email":"one@example.test","subscribed":true,"name":"UNNEEDED_PROFILE"}]}"#);
    assert_eq!(queue_subscribers(&data, &site).unwrap(), 1);
    staged_source(&data, &site, "https://other.example/", br#"{"members":[{"email":"other@example.test","subscribed":true}]}"#);
    assert_eq!(queue_subscribers(&data, &site).unwrap(), 2);
    staged(&data, &site, br#"{"members":[]}"#);
    assert_eq!(queue_subscribers(&data, &site).unwrap(), 1);
    let mut rows = vec![];
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].email, "other@example.test");
    let archive = fs::read_dir(data.join("ghost-subscribers")).unwrap().next().unwrap().unwrap().path();
    let private = fs::read_to_string(archive).unwrap();
    assert!(private.contains("one@example.test"));
    assert!(!private.contains("UNNEEDED_PROFILE"));
}

#[cfg(unix)]
#[test]
fn ghost_recovery_requires_the_original_directory_even_before_the_first_enqueue() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    let retained = root.path().join("original");
    let data = root.path().join("data");
    fs::create_dir(&site).unwrap();
    staged(&data, &site, br#"{"moss_single_newsletter_id":"n","members":[{"email":"one@example.test","newsletters":[{"id":"n"}]}]}"#);
    fs::rename(&site, &retained).unwrap();
    fs::create_dir(&site).unwrap();
    assert!(recover_subscribers(&data, &site).is_err());
    assert!(!site.join(".moss/data/email/ghost-readers").exists());
    let mut rows = vec![];
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert!(rows.is_empty());
    fs::rename(&site, root.path().join("replacement")).unwrap();
    fs::rename(&retained, &site).unwrap();
    assert_eq!(recover_subscribers(&data, &site).unwrap(), Some(1));
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].email, "one@example.test");
}

#[cfg(unix)]
#[test]
fn ghost_losing_a_displayed_private_row_never_redirects_the_edit_to_the_network() {
    use crate::email::{storage, SubscriberStatus};
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    staged(&data, &site, br#"{"members":[{"email":"local@example.test","subscribed":true}]}"#);
    queue_subscribers(&data, &site).unwrap();
    let mut rows = vec![];
    subscribers::append_local(&data, &site, &mut rows).unwrap();
    let email = &rows[0].email;
    let dir = site.join(".moss/data/email");
    let link = dir.join("ghost-readers");
    fs::remove_file(&link).unwrap();
    for part in ["missing", "replacement", "unreadable"] {
        if part == "replacement" { private_write(&link, b"other").unwrap(); }
        if part == "unreadable" {
            fs::remove_file(&link).unwrap();
            fs::create_dir(&link).unwrap();
        }
        assert!(subscribers::remove_local(&data, &site, email, true).is_err());
        assert!(subscribers::remove_local(&data, &site, email, false).is_err());
        assert!(subscribers::local_only(&data, &site, email).is_err());
        assert!(!dir.join("outbox.jsonl").exists());
    }
    fs::remove_dir(&link).unwrap();
    let mut remote = rows[0].clone();
    remote.status = SubscriberStatus::Confirmed;
    storage::subscribers_write(&dir.join("subscribers.csv"), &[remote]).unwrap();
    assert!(subscribers::remove_local(&data, &site, email, true).is_err());
    assert!(!subscribers::remove_local(&data, &site, email, false).unwrap());
    assert!(!subscribers::local_only(&data, &site, email).unwrap());
}

#[cfg(unix)]
#[test]
fn ghost_default_imports_append_but_only_complete_snapshots_retire_missing_readers() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let paste = |email: &str, scope: &str| subscribers::append_paste(&data, &site,
        &[crate::email::ImportRow { email: email.into(), scope: scope.into() }], false);
    assert!(paste("other@example.test", "de").is_err());
    assert!(paste("bad", "").is_err());
    paste("first@example.test", "").unwrap();
    paste("second@example.test", "").unwrap();
    let readers = preserve_members(&data, &site).unwrap();
    engine_keeps(&readers, &[("members.csv", b"email,subscribed_to_emails\nthird@example.test,true\nFIRST@example.test,false\nmissing@example.test,\n")]);
    drop(readers);
    let record = pending_members(&data, &site).unwrap().unwrap();
    assert_eq!(subscribers::append_csv(&data, &site, &record.id).unwrap(), 1);
    assert!(pending_members(&data, &site).unwrap().is_none());
    staged(&data, &site, br#"{"moss_single_newsletter_id":"one","members":[{"email":"fourth@example.test","newsletters":[{"id":"one"}]}]}"#);
    queue_subscribers(&data, &site).unwrap();
    let visible = || subscribers::local_rows(&data, &site, None).unwrap().into_iter().map(|r| r.email).collect::<Vec<_>>();
    assert_eq!(visible(), ["fourth@example.test","second@example.test","third@example.test"]);
    staged(&data, &site, br#"{"moss_single_newsletter_id":"one","members":[]}"#);
    queue_subscribers(&data, &site).unwrap();
    assert_eq!(visible(), ["second@example.test","third@example.test"]);
    assert!(!site.join(".moss/data/email/outbox.jsonl").exists());
    assert!(!site.join(".moss/data/email/subscribers.csv").exists());
}

#[cfg(unix)]
#[test]
fn ghost_recovery_never_invents_migration_intent_for_an_older_or_disabled_import() {
    for enabled in [None, Some(false), Some(true)] {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("private");
        let site = root.path().join("site");
        fs::create_dir(&site).unwrap();
        staged(&data, &site, br#"{"moss_single_newsletter_id":"one","members":[{"email":"read@example.test","newsletters":[{"id":"one"}]}]}"#);
        let path = member_directory(&data, &site).unwrap().join("pending.json");
        let mut header: serde_json::Value = serde_json::from_slice(&private_read(&path).unwrap()).unwrap();
        assert_eq!(header["migrate"], subscribers::transfer::TRANSFER_ENABLED);
        if let Some(value) = enabled { header["migrate"] = value.into(); } else { header.as_object_mut().unwrap().remove("migrate"); }
        fs::write(path, serde_json::to_vec(&header).unwrap()).unwrap();
        assert_eq!(recover_subscribers(&data, &site).unwrap(), Some(1));
        let path = data.join("ghost-subscribers").join(folder_key(&site).unwrap());
        let list: serde_json::Value = serde_json::from_slice(&private_read(&path).unwrap()).unwrap();
        assert_eq!(list["migration"].is_object(), enabled == Some(true));
    }
}

#[test]
fn ghost_waiting_csv_counts_only_explicit_withdrawals() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("members.csv");
    private_write(&path, b"email,subscribed_to_emails\nleft@example.test,false\nunclear@example.test,\n").unwrap();
    assert_eq!(waiting_emails(&[path]).unwrap(), (vec![], 1));
}
