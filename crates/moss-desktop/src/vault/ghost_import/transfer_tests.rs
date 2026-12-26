use super::*;

fn cap() -> ImportCapability {
    ImportCapability {
        version: 1, site_id: "press".into(), owner_email: "owner@example.test".into(),
        incarnation: "first".into(), audience: crate::email::client::ImportAudience { audience_id: "a".repeat(64), audience_revision: "b".repeat(64) }, statement: IMPORT_STATEMENT.into(), scopes: vec![String::new()],
        max_rows: 10_000, ready: true,
    }
}

fn list() -> List {
    let entries = classify(serde_json::json!({
        "moss_single_newsletter_id":"one",
        "members":[
            {"email":"a@example.test","newsletters":[{"id":"one"}]},
            {"email":"b@example.test","newsletters":[{"id":"one"}]},
            {"email":"elsewhere@example.test","newsletters":[{"id":"other"}]},
            {"email":"left@example.test","newsletters":[]},
            {"email":"missing@example.test"},
            {"email":"suppressed@example.test","subscribed":true,"email_suppression":{"suppressed":true}}
        ]
    }), "import-one").unwrap();
    let mut list = List {
        folder: PathBuf::from("press"), identity: (1,2), id: "private".into(), last_handoff: "import-one".into(),
        sources: BTreeMap::from([("https://press.example/".into(), entries)]), removed: HashSet::new(), transfer: None, migration: None, pending: BTreeMap::new(),
    };
    list.migration = Some(Migration::signed(&list, "https://press.example/", "import-one", "2026-12-21T00:00:00Z".into()).unwrap());
    list
}

fn readers(group: &Audience) -> usize {
    group.values().filter(|said| said.values().all(Option::is_none)).count()
}

fn manual(list: &mut List, kind: &str, id: &str, stated: bool) {
    let action = Action::new(list, kind, id, "2026-01-01T00:00:00Z", &list.sources[kind], stated).unwrap();
    list.pending.insert(id.into(), action);
}

#[test]
fn ghost_and_paste_keep_separate_authority_across_restart_and_later_imports() {
    let mut list = list();
    let mut entries = BTreeMap::new();
    add_entry(&mut entries, "old@example.test", Some(true), "never-approved").unwrap();
    add_entry(&mut entries, "first@example.test", Some(true), "first").unwrap();
    list.sources.insert("paste".into(), entries);
    manual(&mut list, "paste", "first", false);
    list.last_handoff = "first".into();
    let mut list: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
    let mut service = cap();
    service.ready = false;
    assert!(enroll(&mut list, HashSet::new(), &service, "destination").is_err());
    assert!(enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap());
    let plan = list.transfer.as_mut().unwrap();
    let original = serde_json::to_vec(&plan.batches).unwrap();
    let paste = &plan.batches.last().unwrap().request;
    assert_eq!(paste.rows.len(), 1);
    assert_eq!(paste.rows[0].email, "first@example.test");
    assert_eq!(serde_json::to_value(paste).unwrap()["intent"], "import_subscribers");
    assert!(serde_json::to_value(paste).unwrap().get("statement").is_none());
    assert_eq!(serde_json::to_value(&plan.batches[0].request).unwrap()["intent"], "migrate_subscribers");
    add_entry(list.sources.get_mut("paste").unwrap(), "second@example.test", Some(true), "second").unwrap();
    manual(&mut list, "paste", "second", true);
    assert!(enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap());
    assert!(!enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap());
    let mut batches = list.transfer.unwrap().batches;
    let next = batches.pop().unwrap().request;
    assert_eq!(serde_json::to_vec(&batches).unwrap(), original);
    assert_eq!(next.rows.len(), 1);
    assert_eq!(next.rows[0].email, "second@example.test");
    assert_eq!(serde_json::to_value(&next).unwrap()["statement"], IMPORT_STATEMENT);
}

#[test]
fn ghost_suppressions_go_first_only_matching_readers_enter_the_plan() {
    let mut list = list();
    let group = audience(&list, &HashSet::new()).unwrap();
    assert_eq!(readers(&group), 2);
    let mut service = cap();
    service.max_rows = 1;
    let plan = prepare(&list, group, &service, "destination".into()).unwrap();
    let rows: Vec<_> = plan.batches.iter().map(|b| &b.request.rows[0]).collect();
    assert_eq!(rows.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(),
        ["left@example.test", "suppressed@example.test", "a@example.test", "b@example.test"]);
    assert!(rows[..2].iter().all(|r| r.subscribed.is_none() && r.suppressed.is_some()));
    assert!(rows[2..].iter().all(|r| r.subscribed == Some(true) && r.suppressed.is_none()));
    list.sources.insert("other".into(), BTreeMap::new());
    let restricted = audience(&list, &HashSet::new()).unwrap();
    assert_eq!((readers(&restricted), restricted.len()), (0, 2));
}

#[test]
fn ghost_restart_preserves_the_original_request_and_removal_blocks_replay() {
    let mut list = list();
    list.sources.insert("paste".into(), BTreeMap::new());
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let batch = list.transfer.as_ref().unwrap().batches.last().unwrap().request.clone();
    pending_batch(&mut list, "destination", &batch).unwrap().attempted = true;
    let mut restored: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
    assert!(restored.transfer.as_ref().unwrap().in_flight("a@example.test"));
    assert!(pending_batch(&mut restored, "another-site", &batch).is_err());
    let resumed = pending_batch(&mut restored, "destination", &batch).unwrap();
    assert_eq!(serde_json::to_vec(&resumed.request).unwrap(), serde_json::to_vec(&batch).unwrap());
    check_rows(&restored, &HashSet::new(), &batch).unwrap();
    restored.transfer.as_mut().unwrap().supersede_ghost();
    assert!(check_rows(&restored, &HashSet::new(), &batch).is_err());
    restored.transfer.as_mut().unwrap().batches.last_mut().unwrap().superseded = false;
    restored.transfer.as_mut().unwrap().exclude("a@example.test");
    assert!(restored.transfer.as_ref().unwrap().in_flight("a@example.test"));
    restored.removed.insert("a@example.test".into());
    assert!(check_rows(&restored, &HashSet::new(), &batch).is_err());
}

#[test]
fn ghost_retries_only_dated_deferred_rows_once_in_original_order() {
    use crate::email::client::ImportResult;
    let mut list = list();
    list.sources.insert("paste".into(), BTreeMap::new());
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let plan = list.transfer.as_mut().unwrap();
    for batch in &mut plan.batches {
        batch.attempted = true;
        batch.receipt = Some(ImportReceipt {
            version: 1, site_id: "press".into(), incarnation: "first".into(), audience: batch.request.audience.clone(), batch_id: batch.request.batch_id.clone(),
            scope: String::new(), replayed: false, results: batch.request.rows.iter().enumerate().map(|(index,r)| ImportResult {
                index, reason: None, status: if r.suppressed.is_some() { "suppressed" } else { "deferred" }.into(),
                retry_at: (r.email == "b@example.test").then(|| "2026-01-01T00:00:00Z".into()),
            }).collect(),
        });
    }
    assert!(plan.suppressed_first("import:ghost"));
    for status in ["held", "skipped", "deferred"] {
        plan.batches[0].receipt.as_mut().unwrap().results[0].status = status.into();
        assert!(!plan.suppressed_first("import:ghost"));
    }
    plan.batches[0].receipt.as_mut().unwrap().results[0].status = "suppressed".into();
    plan.batches.last_mut().unwrap().after = 1767225600;
    assert!(deferred(&list, &HashSet::new(), 1767225601).unwrap().0.is_none());
    list.transfer.as_mut().unwrap().batches.last_mut().unwrap().after = 0;
    list.transfer.as_mut().unwrap().batches.last_mut().unwrap().depth = 12;
    assert_eq!(deferred(&list, &HashSet::new(), 1767225601).unwrap().0.unwrap().depth, 13);
    list.transfer.as_mut().unwrap().batches.last_mut().unwrap().depth = 13;
    assert!(deferred(&list, &HashSet::new(), 1767225601).unwrap().0.is_none());
    let plan = list.transfer.as_mut().unwrap();
    let last = plan.batches.last_mut().unwrap();
    let row = last.receipt.as_mut().unwrap().results.iter_mut().find(|r| r.retry_at.is_some()).unwrap();
    row.reason = Some("daily_limit".into());
    let daily = deferred(&list, &HashSet::new(), 1767225601).unwrap().0.unwrap();
    assert_eq!(daily.depth, 13);
    assert_eq!(daily.daily, 1);
    list.transfer.as_mut().unwrap().batches.last_mut().unwrap().daily = 8;
    let resumed: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
    assert_eq!(deferred(&resumed, &HashSet::new(), 1767225601).unwrap().0.unwrap().daily, 9);
    list.transfer.as_mut().unwrap().batches.last_mut().unwrap().daily = 52;
    assert!(deferred(&list, &HashSet::new(), 1767225601).unwrap().0.is_none());
    let last = list.transfer.as_mut().unwrap().batches.last_mut().unwrap();
    let row = last.receipt.as_mut().unwrap().results.iter_mut().find(|r| r.retry_at.is_some()).unwrap();
    row.reason = Some("retry_exhausted".into());
    row.retry_at = None;
    assert!(deferred(&list, &HashSet::new(), 1767225601).unwrap().0.is_none());
    let plan = list.transfer.as_mut().unwrap();
    let last = plan.batches.last_mut().unwrap();
    last.depth = 0;
    let row = last.receipt.as_mut().unwrap().results.iter_mut().find(|r| r.reason.as_deref() == Some("retry_exhausted")).unwrap();
    row.reason = Some("history_unavailable".into());
    row.retry_at = Some("2026-01-01T00:00:00Z".into());
    let parent = plan.batches.last().unwrap().request.clone();
    let due = 1767225600;
    let (child, when) = deferred(&list, &HashSet::new(), due - 1).unwrap();
    assert!(child.is_none());
    assert_eq!(when, Some(due));
    assert!(deferred(&list, &HashSet::from(["b@example.test".into()]), due + 1).unwrap().0.is_none());
    let child = deferred(&list, &HashSet::new(), due + 1).unwrap().0.unwrap();
    assert_eq!(child.request.retry_of.as_ref(), Some(&parent.batch_id));
    assert_ne!(child.request.batch_id, parent.batch_id);
    assert_eq!(serde_json::to_value(&child.request.authority).unwrap(), serde_json::to_value(&parent.authority).unwrap());
    assert_eq!(child.request.rows.len(), 1);
    assert_eq!(child.request.rows[0].email, "b@example.test");
    list.transfer.as_mut().unwrap().batches.push(child);
    assert!(deferred(&list, &HashSet::new(), due + 2).unwrap().0.is_none());
}

#[test]
fn ghost_existing_subscribers_preserve_explicit_withdrawals_without_positive_rows() {
    let mut list = list();
    let csv = csv_entries(b"email,subscribed_to_emails\na@example.test,true\n A@EXAMPLE.TEST ,false\nb@example.test,\nc@example.test,unknown\n", "csv").unwrap();
    list.migration = None;
    list.sources = BTreeMap::from([("import:csv".into(), csv)]);
    assert_eq!(audience(&list, &HashSet::new()).unwrap(),
        BTreeMap::from([("a@example.test", BTreeMap::from([("import:csv", Some("unsubscribed"))]))]));
    manual(&mut list, "import:csv", "csv", false);
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let plan = list.transfer.as_ref().unwrap();
    assert_eq!(plan.batches.len(), 1);
    assert_eq!(plan.batches[0].request.source, "import:csv");
    assert!(!plan.suppressed_first("import:csv"));
    assert!(csv_entries(b"email,subscribed_to_emails,subscribed_to_emails\na@example.test,true,false\n","csv").is_err());
}

#[test]
fn ghost_mixed_sources_share_one_plan_and_negative_rows_go_first() {
    let mut list = list();
    let pasted = ["A@example.test", "paste@example.test", "left@example.test"];
    let mut entries = BTreeMap::new();
    for email in pasted { add_entry(&mut entries, email, Some(true), "paste").unwrap(); }
    list.sources.insert("paste".into(), entries);
    manual(&mut list, "paste", "paste", false);
    list.sources.insert("import:csv".into(), csv_entries(
        b"email,subscribed_to_emails\nA@example.test,false\nunknown@example.test,\n", "file").unwrap());
    manual(&mut list, "import:csv", "file", false);
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let batches = &list.transfer.as_ref().unwrap().batches;
    assert_eq!(batches.iter().map(|b| b.request.source.as_str()).collect::<Vec<_>>(),
        ["import:csv", "import:ghost", "import:ghost", "paste"]);
    assert_eq!(batches.iter().flat_map(|b| &b.request.rows).map(|r| r.email.as_str()).collect::<Vec<_>>(),
        ["a@example.test", "left@example.test", "suppressed@example.test", "b@example.test", "paste@example.test"]);
    assert!(batches[..2].iter().all(|b| b.request.rows.iter().all(|r| r.suppressed.is_some())));
    let mut wrong = batches[3].request.clone();
    wrong.source = "import:csv".into();
    assert!(check_rows(&list, &HashSet::new(), &wrong).is_err());
    let plan = list.transfer.as_mut().unwrap();
    plan.exclude("a@example.test");
    plan.exclude("b@example.test");
    assert_eq!(plan.batches.len(), 3);
    assert_eq!(plan.batches[0].request.rows[0].suppressed.as_deref(), Some("unsubscribed"));
    assert_eq!(plan.batches[2].request.rows[0].email, "paste@example.test");
}

#[test]
fn ghost_missing_newsletter_id_is_not_a_withdrawal() {
    let mut list = list();
    let entries = classify(serde_json::json!({"members":[{"email":"unknown@example.test","newsletters":[{}]}]}), "file").unwrap();
    list.migration = None;
    list.sources = BTreeMap::from([("https://press.example/".into(), entries)]);
    assert!(audience(&list, &HashSet::new()).unwrap().is_empty());
}

#[test]
fn ghost_daily_retries_keep_only_the_latest_payload_and_never_reopen_an_ancestor() {
    use crate::email::client::ImportResult;
    let mut list = list();
    let group = audience(&list, &HashSet::new()).unwrap();
    list.transfer = Some(prepare(&list, group, &cap(), "destination".into()).unwrap());
    let restart = |l: &List| serde_json::from_slice::<List>(&serde_json::to_vec(l).unwrap()).unwrap();
    let mut previous = None;
    for step in 0..=52 {
        let plan = list.transfer.as_mut().unwrap();
        let id = plan.batches.last().unwrap().request.batch_id.clone();
        assert_eq!(plan.batches.last().unwrap().request.retry_of, previous);
        for batch in plan.batches.iter_mut().filter(|b| b.receipt.is_none()) {
            batch.attempted = true;
            let request = &batch.request;
            let results = request.rows.iter().enumerate().map(|(index, row)| {
                let status = if row.suppressed.is_some() { "suppressed" }
                    else if row.email == "a@example.test" { "held" } else { "deferred" };
                ImportResult { index, status: status.into(), reason: (status == "deferred").then(|| "daily_limit".into()),
                    retry_at: (status == "deferred").then(|| format!("2026-01-01T00:00:{step:02}Z")) }
            }).collect();
            batch.receipt = Some(ImportReceipt {
                version: 1, site_id: "press".into(), incarnation: "first".into(), audience: request.audience.clone(),
                batch_id: request.batch_id.clone(), scope: String::new(), replayed: false, results,
            });
        }
        list = restart(&list);
        let (child, _) = deferred(&list, &HashSet::new(), 1767225700).unwrap();
        if step == 52 {
            assert!(child.is_none());
            break;
        }
        previous = Some(id);
        let plan = list.transfer.as_mut().unwrap();
        if step == 0 {
            // A persisted chain from before compaction retains its first parent.
            plan.batches.push(child.unwrap());
        } else {
            plan.schedule(child.unwrap()).unwrap();
        }
        list = restart(&list);
        let plan = list.transfer.as_mut().unwrap();
        assert_eq!(plan.batches.len(), 3);
        assert!(plan.suppressed_first("import:ghost"));
        let pending = plan.batches.iter_mut().find(|b| b.receipt.is_none()).unwrap();
        assert_eq!(pending.request.retry_of, previous);
        pending.attempted = true;
        let lost = restart(&list);
        assert!(lost.transfer.as_ref().unwrap().unresolved());
        assert!(deferred(&lost, &HashSet::new(), 1767225700).is_err());
    }
    assert!(serde_json::to_vec(&list).unwrap().len() < 16000);
}

#[test]
fn ghost_reimport_preserves_daily_paste_and_prunes_only_a_new_csv_withdrawal() {
    let mut list = list();
    let mut rows = BTreeMap::new();
    for email in ["left-now@example.test", "other@example.test"] {
        add_entry(&mut rows, email, Some(true), "paste1").unwrap();
    }
    list.sources.insert("paste".into(), rows);
    manual(&mut list, "paste", "paste1", false);
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let plan = list.transfer.as_mut().unwrap();
    let paste = plan.batches.iter_mut().find(|b| b.request.source == "paste").unwrap();
    paste.request.retry_of = Some(uuid::Uuid::new_v4().to_string());
    paste.daily = 9;
    let request = paste.request.clone();
    plan.supersede_ghost();
    list.migration = Some(Migration::signed(&list, "https://press.example/", "second", "2026-12-22T00:00:00Z".into()).unwrap());
    list.sources.insert("import:csv".into(), csv_entries(b"email,subscribed_to_emails\nleft-now@example.test,false\n","csv").unwrap());
    manual(&mut list, "import:csv", "csv", false);
    let mut list: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    assert!(prune_unsent(&mut list, &HashSet::new()).unwrap());
    let plan = list.transfer.as_ref().unwrap();
    assert!(!plan.suppressed_first("import:csv"));
    let paste = plan.batches.iter().find(|b| b.request.source == "paste").unwrap();
    assert_eq!(paste.daily, 9);
    assert_eq!(paste.request.batch_id, request.batch_id);
    assert_eq!(paste.request.retry_of, request.retry_of);
    assert_eq!(paste.request.rows.len(), 1);
    assert_eq!(paste.request.rows[0].email, "other@example.test");
    assert!(plan.batches.iter().any(|b| b.request.source == "import:csv" && b.request.rows[0].suppressed.is_some()));
    assert_eq!(plan.batches.iter().filter(|b| b.request.source == "import:ghost").count(), 2);
}

#[test]
fn ghost_missing_superseded_receipt_allows_independent_work_and_late_recovery() {
    let mut list = list();
    let mut rows = BTreeMap::new();
    add_entry(&mut rows, "other@example.test", Some(true), "paste1").unwrap();
    list.sources.insert("paste".into(), rows);
    manual(&mut list, "paste", "paste1", false);
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let plan = list.transfer.as_mut().unwrap();
    plan.batches[1].attempted = true;
    let request = plan.batches[1].request.clone();
    plan.supersede_ghost();
    for pass in 0..4 {
        list = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
        let mut checked = HashSet::new();
        assert_eq!(list.transfer.as_ref().unwrap().next(&checked).unwrap().request.batch_id, request.batch_id);
        let mut retry = None;
        assert!(pending_batch(&mut list, "destination", &request).unwrap().missing(&mut retry).unwrap().0);
        assert_eq!(retry.is_some(), pass < 3);
        checked.insert(request.batch_id.clone());
        assert_eq!(list.transfer.as_ref().unwrap().next(&checked).unwrap().request.source, "paste");
    }
    pending_batch(&mut list, "destination", &request).unwrap().receipt = Some(ImportReceipt {
        version: 1, site_id: request.site_id.clone(), incarnation: request.incarnation.clone(),
        audience: request.audience.clone(), batch_id: request.batch_id.clone(), replayed: true,
        scope: String::new(), results: Vec::new(),
    });
    assert_eq!(list.transfer.as_ref().unwrap().next(&HashSet::new()).unwrap().request.source, "paste");
}

#[test]
fn ghost_signed_snapshot_rejects_changed_evidence_without_consuming_manual_actions() {
    let mut original = list();
    for (kind, email) in [("paste", "typed@example.test"), ("import:csv", "file@example.test")] {
        let mut entries = BTreeMap::new();
        add_entry(&mut entries, email, Some(true), kind).unwrap();
        original.sources.insert(kind.into(), entries);
        manual(&mut original, kind, kind, kind == "paste");
    }
    let snapshot = serde_json::to_vec(&original).unwrap();
    for field in ["source", "intent", "digest", "timestamp", "row", "folder"] {
        let mut restored: List = serde_json::from_slice(&snapshot).unwrap();
        let migration = restored.migration.as_mut().unwrap();
        let ImportAuthority::Migration { intent, handoff_id, intent_at } = &mut migration.authority else { panic!() };
        match field {
            "source" => migration.source = "paste".into(),
            "intent" => *intent = "import_subscribers".into(),
            "digest" => *handoff_id = "0".repeat(64),
            "timestamp" => *intent_at = "2026-12-22T00:00:00Z".into(),
            "row" => { restored.sources.get_mut(&migration.source).unwrap().remove("a@example.test"); }
            "folder" => restored.identity.1 += 1,
            _ => unreachable!(),
        }
        let before = serde_json::to_vec(&restored).unwrap();
        assert!(enroll(&mut restored, HashSet::new(), &cap(), "destination").is_err(), "{field}");
        assert_eq!(serde_json::to_vec(&restored).unwrap(), before, "{field}");
    }
}

#[test]
fn ghost_signed_empty_and_withdrawal_only_snapshots_never_invent_a_positive() {
    for empty in [true, false] {
        let mut list = list();
        let source = "https://press.example/";
        list.sources.get_mut(source).unwrap().retain(|_, entry| !empty && entry.withdrawal().is_some());
        list.migration = Some(Migration::signed(&list, source, "import-one", "2026-12-21T00:00:00Z".into()).unwrap());
        let expected = serde_json::to_value(&list.migration.as_ref().unwrap().authority).unwrap();
        assert!(enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap());
        let mut restored: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
        assert!(!enroll(&mut restored, HashSet::new(), &cap(), "destination").unwrap());
        if empty {
            assert!(restored.transfer.as_ref().unwrap().batches.is_empty());
            continue;
        }
        let plan = restored.transfer.unwrap();
        assert_eq!(plan.batches.len(), 1);
        let request = &plan.batches[0].request;
        assert_eq!(request.source, "import:ghost");
        assert_eq!(serde_json::to_value(&request.authority).unwrap(), expected);
        assert_eq!(expected["intent"], "migrate_subscribers");
        assert_eq!(request.rows.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(),
            ["left@example.test", "suppressed@example.test"]);
        assert!(request.rows.iter().all(|r| r.suppressed.as_deref() == Some("unsubscribed") && r.subscribed.is_none()));
    }
}

#[cfg(unix)]
#[test]
fn ghost_signed_reimport_requires_fresh_evidence_and_preserves_older_withdrawals() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = storage_outside_site(&root.path().join("private"), &site).unwrap();
    let source = "https://press.example/";
    let save = |id: &str, authorized: bool, members: serde_json::Value| {
        let entries = classify(serde_json::json!({"moss_single_newsletter_id":"one", "members":members}), id).unwrap();
        save_source(&data, &site, folder_identity(&site).unwrap(), id, 1797811200,
            Update::Snapshot(source, authorized), entries).unwrap();
        read(&record(&data, &site).unwrap(), &site).unwrap()
    };
    let mut legacy = save("old", false, serde_json::json!([
        {"email":"old@example.test","newsletters":[{"id":"one"}]},
        {"email":"left@example.test","subscribed":false}
    ]));
    let before = serde_json::to_vec(&legacy).unwrap();
    assert!(!enroll(&mut legacy, HashSet::new(), &cap(), "destination").unwrap());
    assert_eq!(serde_json::to_vec(&legacy).unwrap(), before);

    let mut fresh = save("new", true, serde_json::json!([
        {"email":"new@example.test","newsletters":[{"id":"one"}]},
        {"email":"left@example.test","newsletters":[{"id":"one"}]}
    ]));
    assert_eq!(fresh.id, legacy.id);
    assert!(enroll(&mut fresh, HashSet::new(), &cap(), "destination").unwrap());
    let plan = fresh.transfer.unwrap();
    assert_eq!(plan.batches.len(), 2);
    let rows: Vec<_> = plan.batches.iter().flat_map(|b| &b.request.rows).collect();
    assert_eq!(rows.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(), ["left@example.test", "new@example.test"]);
    assert_eq!(rows[0].suppressed.as_deref(), Some("unsubscribed"));
    assert_eq!(rows[1].subscribed, Some(true));
}

#[test]
fn ghost_saved_request_needs_the_authority_of_the_current_sign_in() {
    let mut list = list();
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let saved = list.transfer.as_ref().unwrap().batches[0].request.clone();
    assert!(check_rows(&list, &HashSet::new(), &saved).is_ok());
    for (handoff, at) in [("e".repeat(64), "2026-12-21T00:00:00Z"), ("f".repeat(64), "2026-12-22T00:00:00Z")] {
        let mut rewritten = saved.clone();
        rewritten.authority = ImportAuthority::Migration { intent: "migrate_subscribers".into(), handoff_id: handoff, intent_at: at.into() };
        assert!(rewritten.valid_for("press"));
        assert!(check_rows(&list, &HashSet::new(), &rewritten).is_err());
    }
    list.migration = None;
    assert!(check_rows(&list, &HashSet::new(), &saved).is_err());
}

#[test]
fn ghost_unsent_withdrawal_outlives_an_export_that_no_longer_names_the_reader() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    fs::create_dir(&site).unwrap();
    let data = storage_outside_site(&root.path().join("private"), &site).unwrap();
    let save = |id: &str, at: u64, members: serde_json::Value| {
        let entries = classify(serde_json::json!({"moss_single_newsletter_id":"one", "members":members}), id).unwrap();
        save_source(&data, &site, folder_identity(&site).unwrap(), id, at, Update::Snapshot("https://press.example/", true), entries).unwrap();
        let file = record(&data, &site).unwrap();
        let mut list = read(&file, &site).unwrap();
        assert!(enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap());
        write(&file, &list).unwrap();
        list
    };
    let stays = serde_json::json!({"email":"stays@example.test","newsletters":[{"id":"one"}]});
    save("first", 1797811200, serde_json::json!([stays, {"email":"left@example.test","newsletters":[{"id":"one"}]}]));
    save("second", 1797811300, serde_json::json!([stays, {"email":"left@example.test","subscribed":false}]));
    let list = save("third", 1797811400, serde_json::json!([stays]));
    let batches = list.transfer.unwrap().batches;
    let first = &batches[0].request;
    assert_eq!((first.rows[0].email.as_str(), first.rows[0].suppressed.as_deref()), ("left@example.test", Some("unsubscribed")));
    assert!(list.migration.unwrap().authority == first.authority);
    assert!(batches.iter().flat_map(|b| &b.request.rows).all(|r| r.email != "left@example.test" || r.subscribed.is_none()));
}

// The CSV and the pasted import, the consent statement and the withdrawals line all ask here.
#[test]
fn only_ghost_readers_join_the_transfer_and_csv_and_pasted_lists_keep_the_older_request() {
    let site = tempfile::tempdir().unwrap();
    assert!(moss_newsletter(site.path()));
    fs::create_dir(site.path().join(".moss")).unwrap();
    for (config, moss) in [("[channels.email]\n", true), ("[channels.email]\nprovider = \"sendgrid\"\n", false)] {
        fs::write(site.path().join(".moss/config.toml"), config).unwrap();
        assert_eq!(moss_newsletter(site.path()), moss, "{config}");
        assert_eq!(takes_ghost_readers(site.path()), moss, "{config}");
        // No session sends both commands down the older request, on moss's own newsletter too.
        assert!(!subscriber_statement_available(site.path().to_string_lossy().into()), "{config}");
        for webview in ["preview", "main"] {
            assert!(manual_session(webview, site.path()).unwrap().is_none(), "{webview} {config}");
        }
    }
}

#[test]
fn a_refused_retry_waits_a_day_without_stopping_later_batches() {
    use crate::email::client::ImportResult;
    let mut list = list();
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    for batch in &mut list.transfer.as_mut().unwrap().batches {
        let request = &batch.request;
        batch.attempted = true;
        batch.receipt = Some(ImportReceipt {
            version: 1, site_id: "press".into(), incarnation: "first".into(), audience: request.audience.clone(),
            batch_id: request.batch_id.clone(), scope: String::new(), replayed: false,
            results: request.rows.iter().enumerate().map(|(index, row)| {
                let late = row.suppressed.is_none();
                ImportResult { index, status: if late { "deferred" } else { "suppressed" }.into(),
                    reason: late.then(|| "daily_limit".into()), retry_at: late.then(|| "2026-01-01T00:00:00Z".into()) }
            }).collect(),
        });
    }
    let now = chrono::Utc::now().timestamp();
    let retry = deferred(&list, &HashSet::new(), now).unwrap().0.unwrap();
    list.transfer.as_mut().unwrap().schedule(retry).unwrap();
    let mut entries = BTreeMap::new();
    add_entry(&mut entries, "later@example.test", Some(true), "paste").unwrap();
    list.sources.insert("paste".into(), entries);
    manual(&mut list, "paste", "paste", true);
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();

    let plan = list.transfer.as_mut().unwrap();
    let mut checked = HashSet::new();
    let mut recheck = Some(i64::MAX);
    let refused = plan.next(&checked).unwrap().request.clone();
    assert!(refused.retry_of.is_some());
    let batch = plan.batches.iter_mut().find(|b| b.request.batch_id == refused.batch_id).unwrap();
    batch.attempted = true;
    batch.refused(&mut checked, &mut recheck);
    assert!((now + 86400..now + 86460).contains(&recheck.unwrap()));
    let later = plan.next(&checked).unwrap().request.clone();
    assert_eq!(later.source, "paste");
    let batch = plan.batches.iter_mut().find(|b| b.request.batch_id == later.batch_id).unwrap();
    batch.attempted = true;
    batch.receipt = Some(ImportReceipt {
        version: 1, site_id: "press".into(), incarnation: "first".into(), audience: later.audience.clone(),
        batch_id: later.batch_id.clone(), scope: String::new(), replayed: false,
        results: vec![ImportResult { index: 0, status: "added".into(), reason: None, retry_at: None }],
    });

    // The pass finishes, and the next one sends the same request again.
    assert!(plan.next(&checked).is_none());
    assert!(deferred(&list, &HashSet::new(), now).unwrap().0.is_none());
    let mut list: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
    let again = list.transfer.as_ref().unwrap().next(&HashSet::new()).unwrap();
    assert_eq!(serde_json::to_value(&again.request).unwrap(), serde_json::to_value(&refused).unwrap());

    // A reader leaves while it waits. An unanswered request may be stored, so it keeps its rows.
    let gone = refused.rows[0].email.clone();
    let csv = format!("email,subscribed_to_emails\n{gone},false\n");
    list.sources.insert("import:csv".into(), csv_entries(csv.as_bytes(), "csv").unwrap());
    manual(&mut list, "import:csv", "csv", false);
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let waiting = |list: &List| list.transfer.as_ref().unwrap().batches.iter()
        .find(|b| b.request.batch_id == refused.batch_id).map(|b| b.request.rows.len());
    let mut unanswered: List = serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
    unanswered.transfer.as_mut().unwrap().batches.iter_mut()
        .find(|b| b.request.batch_id == refused.batch_id).unwrap().attempted = true;
    prune_unsent(&mut unanswered, &HashSet::new()).unwrap();
    assert_eq!(waiting(&unanswered), Some(refused.rows.len()));

    // A refused one was never stored. The reader goes from it and the withdrawal is sent.
    assert!(prune_unsent(&mut list, &HashSet::new()).unwrap());
    assert_eq!(waiting(&list), (refused.rows.len() > 1).then(|| refused.rows.len() - 1));
    let next = &list.transfer.as_ref().unwrap().next(&HashSet::new()).unwrap().request;
    assert_eq!((&next.rows[0].email, next.rows[0].suppressed.is_some()), (&gone, true));
}

// The Ghost export was used by an earlier plan, or never came from a sign-in, so only the CSV list can carry the address.
#[test]
fn an_address_in_a_spent_ghost_list_goes_up_with_the_new_csv_list() {
    for signed in [true, false] {
        let mut list = list();
        if signed { enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap(); } else { list.migration = None; }
        list.transfer = None;
        list.sources.insert("import:csv".into(), csv_entries(
            b"email,subscribed_to_emails\na@example.test,true\nleft@example.test,false\nsuppressed@example.test,true\n", "csv").unwrap());
        manual(&mut list, "import:csv", "csv", false);
        assert!(enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap());
        let batches = &list.transfer.as_ref().expect("the CSV list is uploaded").batches;
        let csv = list.sources["import:csv"]["a@example.test"].handoff.as_str();
        assert_eq!(csv, "csv");
        assert!(batches.iter().all(|b| b.request.source == "import:csv"
            && serde_json::to_value(&b.request).unwrap()["intent"] == "import_subscribers"));
        assert_eq!(batches.iter().flat_map(|b| &b.request.rows).map(|r| (r.email.as_str(), r.suppressed.as_deref())).collect::<Vec<_>>(),
            [("left@example.test", Some("unsubscribed")), ("a@example.test", None)]);
        for batch in batches { check_rows(&list, &HashSet::new(), &batch.request).unwrap(); }
        assert!(!prune_unsent(&mut list, &HashSet::new()).unwrap());
    }
}

#[test]
fn a_refused_ghost_export_does_not_hold_back_a_csv_list() {
    let mut list = list();
    list.sources.insert("import:csv".into(), csv_entries(
        b"email,subscribed_to_emails\nnew@example.test,true\ngone@example.test,false\n", "csv").unwrap());
    manual(&mut list, "import:csv", "csv", false);
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let plan = list.transfer.as_mut().unwrap();
    let mut checked: HashSet<_> = plan.batches.iter().filter(|b| b.request.source == "import:ghost")
        .map(|b| b.request.batch_id.clone()).collect();
    let next = plan.next(&checked).unwrap().request.clone();
    assert_eq!(next.rows[0].email, "gone@example.test");
    checked.insert(next.batch_id.clone());
    assert!(plan.next(&checked).is_none(), "the list's own withdrawals still go first");
    let batch = plan.batches.iter_mut().find(|b| b.request.batch_id == next.batch_id).unwrap();
    batch.attempted = true;
    batch.receipt = Some(ImportReceipt {
        version: 1, site_id: "press".into(), incarnation: "first".into(), audience: next.audience.clone(),
        batch_id: next.batch_id.clone(), scope: String::new(), replayed: false,
        results: vec![crate::email::client::ImportResult { index: 0, status: "suppressed".into(), reason: None, retry_at: None }],
    });
    assert_eq!(plan.next(&checked).unwrap().request.rows[0].email, "new@example.test");
}

#[test]
fn a_batch_refused_after_a_newer_export_replaced_it_is_dropped() {
    let mut list = list();
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    let plan = list.transfer.as_mut().unwrap();
    let old = plan.batches.iter().map(|b| b.request.batch_id.clone()).collect::<HashSet<_>>();
    // The newer export is saved while the old requests are still on their way.
    for batch in &mut plan.batches { batch.attempted = true; }
    plan.supersede_ghost();
    list.migration = Some(Migration::signed(&list, "https://press.example/", "second", "2026-12-22T00:00:00Z".into()).unwrap());
    enroll(&mut list, HashSet::new(), &cap(), "destination").unwrap();
    for batch in list.transfer.as_mut().unwrap().batches.iter_mut().filter(|b| b.superseded) {
        batch.refused(&mut HashSet::new(), &mut None);
    }
    assert!(prune_unsent(&mut list, &HashSet::new()).unwrap());
    let next = list.transfer.as_ref().unwrap().next(&HashSet::new()).unwrap().request.clone();
    assert!(!old.contains(&next.batch_id));
    assert!(next.rows.iter().any(|r| r.suppressed.is_some()));
    check_rows(&list, &HashSet::new(), &next).unwrap();
}

/// A folder published to moss as `press`, with the languages and address given.
fn live(languages: &[&str], domain: Option<&str>) -> (tempfile::TempDir, PublishVerdict) {
    let tmp = tempfile::tempdir().unwrap();
    crate::identity::Identity::generate().unwrap().save(tmp.path()).unwrap();
    publish(tmp.path(), languages, domain, "first");
    let verdict = verdict(tmp.path(), domain, "first");
    (tmp, verdict)
}

pub(super) fn publish(folder: &Path, languages: &[&str], domain: Option<&str>, generation: &str) {
    let path = folder.to_str().unwrap();
    crate::domain::config::save_domain_config(path, &crate::domain::types::DomainDeploymentConfig {
        deploy_method: Some("moss".into()), site_id: Some("press".into()),
        last_deployed_generation_id: Some(generation.into()), ..Default::default()
    }).unwrap();
    moss_build::vault::deployment_state::record_site_id(path, "press").unwrap();
    let config = folder.join(".moss/config.toml");
    if !config.exists() { fs::write(&config, "").unwrap(); }
    if let Some(domain) = domain {
        moss_build::vault::config::save_site_str(path, "domain", domain).unwrap();
        moss_build::vault::deployment_state::update_domain_observation(path, |mut o| {
            o.dns_configured = true;
            Some(o)
        }).unwrap();
    }
    let list: Vec<_> = languages.iter().map(|scope| serde_json::json!({"scope": scope, "lang": "en"})).collect();
    let file = moss_build::moss_paths::MossPaths::new(folder).site_languages();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, serde_json::to_vec(&list).unwrap()).unwrap();
}

pub(super) fn verdict(folder: &Path, domain: Option<&str>, generation: &str) -> PublishVerdict {
    PublishVerdict {
        target: PublishTarget::Moss, folder: folder.to_str().unwrap().into(), state: PublishVerdictState::Live,
        origin: moss_build::types::events::PublishVerdictOrigin::Publish, generation: generation.into(),
        url: format!("{}/", domain.map_or_else(|| HostingEnvironment::Production.assumed_site_url("press"), |d| format!("https://{d}"))),
        http_code: Some("200".into()), bootstrap_pct: None, pages: Vec::new(),
    }
}

#[test]
fn a_first_publish_takes_the_waiting_list_without_a_declared_newsletter() {
    let (folder, verdict) = live(&[""], None);
    let site = published(folder.path(), &verdict, &HostingEnvironment::Production).unwrap();
    let mut list = list();
    assert!(enroll(&mut list, HashSet::new(), &cap(), &destination(&site.site, &cap()).unwrap()).unwrap());
    assert!(list.transfer.unwrap().batches.iter().any(|b| b.request.rows.iter().any(|r| r.email == "a@example.test")));
}

#[test]
fn a_site_with_several_languages_takes_the_waiting_list_for_its_root() {
    let (folder, verdict) = live(&["", "en"], None);
    fs::write(folder.path().join(".moss/config.toml"), "[channels.email]\n").unwrap();
    assert!(published(folder.path(), &verdict, &HostingEnvironment::Production).is_ok());
    publish(folder.path(), &["en"], None, "first");
    assert!(published(folder.path(), &verdict, &HostingEnvironment::Production).is_err());
}

#[test]
fn a_later_import_reaches_a_site_that_has_moved_to_its_own_domain() {
    let env = HostingEnvironment::Production;
    let (folder, before) = live(&[""], None);
    fs::write(folder.path().join(".moss/config.toml"), "[channels.email]\n").unwrap();
    let first = published(folder.path(), &before, &env).unwrap();
    let mut list = list();
    enroll(&mut list, HashSet::new(), &cap(), &destination(&first.site, &cap()).unwrap()).unwrap();

    publish(folder.path(), &[""], Some("press.example"), "second");
    let after = published(folder.path(), &verdict(folder.path(), Some("press.example"), "second"), &env).unwrap();
    assert_ne!(first.key, after.key);
    list.sources.insert("paste".into(), BTreeMap::new());
    add_entry(list.sources.get_mut("paste").unwrap(), "later@example.test", Some(true), "later").unwrap();
    manual(&mut list, "paste", "later", false);
    assert!(enroll(&mut list, HashSet::new(), &cap(), &destination(&after.site, &cap()).unwrap()).unwrap());
    assert_eq!(list.transfer.unwrap().batches.last().unwrap().request.rows[0].email, "later@example.test");
}

#[test]
fn a_site_that_is_offline_elsewhere_or_on_another_newsletter_service_takes_no_list() {
    let env = HostingEnvironment::Production;
    let (folder, live) = live(&[""], None);
    let config = folder.path().join(".moss/config.toml");
    fs::write(&config, "[channels.email]\n").unwrap();
    assert!(published(folder.path(), &live, &env).is_ok());
    for change in [
        |v: &mut PublishVerdict| v.state = PublishVerdictState::Unreachable,
        |v: &mut PublishVerdict| v.generation = "older".into(),
        |v: &mut PublishVerdict| v.url = "https://elsewhere.example/".into(),
    ] {
        let mut other = live.clone();
        change(&mut other);
        assert!(published(folder.path(), &other, &env).is_err());
    }
    fs::write(&config, "[channels.email]\nprovider = \"sendgrid\"\n").unwrap();
    assert!(published(folder.path(), &live, &env).is_err());
}
