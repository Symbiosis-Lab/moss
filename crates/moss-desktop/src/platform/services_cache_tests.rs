//! Tests for the Services-cache reconcile.
//!
//! The two `.plist` fixtures hold a single moss entry, so multi-bundle parsing
//! is not exercised here:
//!
//! - `services-cache-healthy.plist` — v0.7.23 with `{en: {Publish: Publish}}`
//! - `services-cache-stale.plist`   — the failure: v0.7.21 with
//!   `{English:{}, en:{}, en_US:{}}`, i.e. an entry two releases behind whose
//!   label set is empty
//!
//! Both are binary plists (`bplist00`), the format the OS actually writes, so
//! the parser is exercised against the real encoding rather than XML.

use super::*;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

const INSTALLED: &str = "/Applications/moss.app";

fn facts(version: &str, label: &str) -> BundleFacts {
    BundleFacts {
        path: PathBuf::from(INSTALLED),
        version: version.to_string(),
        label: label.to_string(),
    }
}

fn cached(version: Option<&str>, labels: &[&str]) -> CachedEntry {
    CachedEntry {
        version: version.map(str::to_string),
        labels: labels.iter().map(|s| s.to_string()).collect(),
    }
}

// --- diagnose: pure decision ------------------------------------------------

#[test]
fn agreeing_version_and_label_is_healthy() {
    let entry = cached(Some("0.7.23"), &["Preview Website"]);
    assert_eq!(
        diagnose(Some(&entry), &facts("0.7.23", "Preview Website")),
        None
    );
}

#[test]
fn version_behind_the_bundle_is_drift() {
    // The exact shape observed in the field.
    let entry = cached(Some("0.7.21"), &[]);
    assert_eq!(
        diagnose(Some(&entry), &facts("0.7.23", "Publish")),
        Some(Staleness::VersionDrift {
            cached: "0.7.21".to_string(),
            ours: "0.7.23".to_string()
        })
    );
}

#[test]
fn empty_label_set_at_matching_version_is_label_missing() {
    // The zh-localization failure with no version signal to give it away:
    // the OS scanned this build but recorded no Services labels for it.
    let entry = cached(Some("0.7.23"), &[]);
    assert_eq!(
        diagnose(Some(&entry), &facts("0.7.23", "Preview Website")),
        Some(Staleness::LabelMissing {
            ours: "Preview Website".to_string()
        })
    );
}

#[test]
fn label_rename_not_yet_picked_up_is_label_missing() {
    // The motivating case: bundle renamed Publish -> Preview Website, but the
    // OS still serves the old item. Same version, so ONLY the label betrays it.
    let entry = cached(Some("0.7.24"), &["Publish"]);
    assert_eq!(
        diagnose(Some(&entry), &facts("0.7.24", "Preview Website")),
        Some(Staleness::LabelMissing {
            ours: "Preview Website".to_string()
        })
    );
}

#[test]
fn absent_entry_is_unregistered() {
    assert_eq!(
        diagnose(None, &facts("0.7.23", "Preview Website")),
        Some(Staleness::Unregistered)
    );
}

#[test]
fn entry_without_a_version_is_unregistered() {
    let entry = cached(None, &["Preview Website"]);
    assert_eq!(
        diagnose(Some(&entry), &facts("0.7.23", "Preview Website")),
        Some(Staleness::Unregistered)
    );
}

#[test]
fn version_drift_outranks_a_missing_label() {
    // Both are wrong; the version is the more informative report because it
    // explains WHY the label is wrong.
    let entry = cached(Some("0.7.21"), &["Publish"]);
    assert!(matches!(
        diagnose(Some(&entry), &facts("0.7.23", "Preview Website")),
        Some(Staleness::VersionDrift { .. })
    ));
}

// --- read_cache_entry: real binary-plist parsing ----------------------------

#[test]
fn parses_labels_and_version_from_a_real_healthy_cache() {
    let entry = read_cache_entry(
        &fixture("services-cache-healthy.plist"),
        Path::new(INSTALLED),
    )
    .expect("fixture parses")
    .expect("fixture has an entry for the installed bundle");

    assert_eq!(entry.version.as_deref(), Some("0.7.23"));
    // Union of the per-locale KEYS — the Info.plist text, not the translation.
    assert!(
        entry.labels.contains("Publish"),
        "expected the Info.plist label among {:?}",
        entry.labels
    );
}

#[test]
fn parses_the_real_stale_capture_as_versioned_but_label_less() {
    let entry = read_cache_entry(&fixture("services-cache-stale.plist"), Path::new(INSTALLED))
        .expect("fixture parses")
        .expect("fixture has an entry for the installed bundle");

    assert_eq!(entry.version.as_deref(), Some("0.7.21"));
    assert!(
        entry.labels.is_empty(),
        "the observed failure had NO labels; got {:?}",
        entry.labels
    );
}

#[test]
fn a_bundle_the_cache_never_saw_reads_as_no_entry() {
    let entry = read_cache_entry(
        &fixture("services-cache-healthy.plist"),
        Path::new("/Applications/not-moss.app"),
    )
    .expect("fixture parses");
    assert_eq!(entry, None);
}

#[test]
fn an_unreadable_cache_is_an_error_not_a_silent_clean_bill() {
    // A parse failure must never look like "healthy" — that is how this whole
    // class of bug stays invisible.
    let err = read_cache_entry(Path::new("/nonexistent/nope.plist"), Path::new(INSTALLED));
    assert!(err.is_err(), "missing cache file must surface as Err");
}

// --- end to end over the captures --------------------------------------

#[test]
fn the_real_stale_capture_diagnoses_as_drift() {
    let entry = read_cache_entry(&fixture("services-cache-stale.plist"), Path::new(INSTALLED))
        .unwrap()
        .unwrap();
    assert_eq!(
        diagnose(Some(&entry), &facts("0.7.23", "Publish")),
        Some(Staleness::VersionDrift {
            cached: "0.7.21".to_string(),
            ours: "0.7.23".to_string()
        }),
        "the capture that shipped a broken Finder menu must read as stale"
    );
}

#[test]
fn the_real_healthy_capture_diagnoses_clean() {
    let entry = read_cache_entry(
        &fixture("services-cache-healthy.plist"),
        Path::new(INSTALLED),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        diagnose(Some(&entry), &facts("0.7.23", "Publish")),
        None,
        "a matching cache must NOT trigger a rescan on every launch"
    );
}

// --- bundle_root_of: the dev-build gate -------------------------------------

#[test]
fn finds_the_app_root_from_a_bundled_executable() {
    assert_eq!(
        bundle_root_of(Path::new("/Applications/moss.app/Contents/MacOS/moss")),
        Some(PathBuf::from("/Applications/moss.app"))
    );
}

#[test]
fn refuses_a_cargo_target_binary() {
    // Guards against dev builds triggering system-wide Services rescans.
    assert_eq!(
        bundle_root_of(Path::new("/repo/moss/target/debug/moss")),
        None
    );
}

#[test]
fn refuses_a_path_too_shallow_to_be_a_bundle() {
    assert_eq!(bundle_root_of(Path::new("/moss")), None);
}

// --- reporting ---------------------------------------------------------------

#[test]
fn drift_summary_names_both_versions() {
    let s = Staleness::VersionDrift {
        cached: "0.7.21".to_string(),
        ours: "0.7.23".to_string(),
    };
    let text = s.summary();
    assert!(
        text.contains("0.7.21") && text.contains("0.7.23"),
        "got {text:?}"
    );
}

// --- reconcile_with: the repair decision -------------------------------------

#[test]
fn a_healthy_cache_does_not_trigger_a_rescan() {
    // The defect in the code this replaces: it fired a system-wide refresh on
    // EVERY launch, healthy or not. Rescanning is a favour we ask of a shared
    // system daemon; asking when nothing is wrong is the bug.
    let mut repaired = false;
    let outcome = reconcile_with(
        &fixture("services-cache-healthy.plist"),
        &facts("0.7.23", "Publish"),
        || repaired = true,
    );
    assert!(!repaired, "healthy cache must not ask the OS to rescan");
    assert_eq!(outcome, Outcome::Healthy);
}

#[test]
fn a_stale_cache_triggers_exactly_one_rescan() {
    let mut calls = 0;
    let outcome = reconcile_with(
        &fixture("services-cache-stale.plist"),
        &facts("0.7.23", "Publish"),
        || calls += 1,
    );
    assert_eq!(calls, 1, "stale cache must ask the OS to rescan, once");
    assert!(matches!(
        outcome,
        Outcome::RescanRequested(Staleness::VersionDrift { .. })
    ));
}

#[test]
fn an_unreadable_cache_reports_rather_than_rescanning_blindly() {
    // Don't punish a shared daemon because we couldn't read a file.
    let mut repaired = false;
    let outcome = reconcile_with(
        Path::new("/nonexistent/nope.plist"),
        &facts("0.7.23", "Publish"),
        || repaired = true,
    );
    assert!(
        !repaired,
        "an unreadable cache is not evidence of staleness"
    );
    assert!(matches!(outcome, Outcome::Undetermined(_)));
}

// --- bundle facts: read from the SAME file pbs scanned ------------------------

fn info_plist(version: &str, label: &str) -> plist::Value {
    let mut menu = plist::Dictionary::new();
    menu.insert("default".into(), plist::Value::String(label.into()));
    let mut svc = plist::Dictionary::new();
    svc.insert("NSMenuItem".into(), plist::Value::Dictionary(menu));
    let mut root = plist::Dictionary::new();
    root.insert(
        "CFBundleVersion".into(),
        plist::Value::String(version.into()),
    );
    root.insert(
        "NSServices".into(),
        plist::Value::Array(vec![plist::Value::Dictionary(svc)]),
    );
    plist::Value::Dictionary(root)
}

#[test]
fn bundle_facts_come_from_cfbundleversion_not_the_short_string() {
    // Measured across 32 live bundles: the cache's `vers` tracks CFBundleVersion
    // (Mail 3864.600.51.1.1, not 16.0). Reading CFBundleShortVersionString here
    // would compare two different keys and false-stale forever the day
    // bundle.macOS.bundleVersion is set.
    let mut v = info_plist("1828.5.2", "Preview Website");
    v.as_dictionary_mut().unwrap().insert(
        "CFBundleShortVersionString".into(),
        plist::Value::String("26.4".into()),
    );

    let facts = facts_from_info_plist(&v, Path::new(INSTALLED)).expect("parses");
    assert_eq!(facts.version, "1828.5.2");
    assert_eq!(facts.label, "Preview Website");
}

#[test]
fn a_bundle_without_a_services_entry_has_nothing_to_reconcile() {
    let mut root = plist::Dictionary::new();
    root.insert("CFBundleVersion".into(), plist::Value::String("1".into()));
    let v = plist::Value::Dictionary(root);
    assert!(facts_from_info_plist(&v, Path::new(INSTALLED)).is_err());
}

// --- translocation: a path the OS can never key an entry to -------------------

#[test]
fn refuses_a_gatekeeper_translocated_bundle() {
    // The default first-run path for an app opened from Downloads or a DMG.
    // pbs will never hold an entry for this ephemeral read-only mount, so
    // reconciling would diagnose Unregistered and request a rescan on EVERY
    // launch — the exact unconditional-rescan behaviour this module deletes.
    let p = Path::new(
        "/private/var/folders/xy/T/AppTranslocation/1B2C-3D/d/moss.app/Contents/MacOS/moss",
    );
    assert_eq!(bundle_root_of(p), None);
}

#[test]
fn still_accepts_a_normal_install_under_applications() {
    assert!(bundle_root_of(Path::new("/Applications/moss.app/Contents/MacOS/moss")).is_some());
}

// --- a corrupt cache, not merely an absent one -------------------------------

#[test]
fn a_truncated_cache_is_undetermined_not_stale() {
    // The case Undetermined exists for: a half-written or garbage cache. The
    // absent-file test above does not exercise the parser at all.
    let dir = std::env::temp_dir().join("moss-services-cache-corrupt-test");
    std::fs::create_dir_all(&dir).unwrap();
    let junk = dir.join("corrupt.plist");
    std::fs::write(&junk, b"bplist00\xff\xfe not a real plist").unwrap();

    let mut repaired = false;
    let outcome = reconcile_with(&junk, &facts("0.7.23", "Publish"), || repaired = true);

    assert!(!repaired, "a corrupt cache must not trigger a rescan");
    assert!(
        matches!(outcome, Outcome::Undetermined(_)),
        "got {outcome:?}"
    );
    let _ = std::fs::remove_file(&junk);
}

// --- verify_with: asking again when a rescan request does not take -----------

/// Run `verify_with` against a fake clock. `current(elapsed, repairs)` says
/// what the cache reads at that moment. Returns the verdict, how many extra
/// rescans were requested, and the total time slept.
fn drive(current: impl Fn(Duration, usize) -> bool) -> (Verified, usize, Duration) {
    let elapsed = std::cell::Cell::new(Duration::ZERO);
    let repairs = std::cell::Cell::new(0);
    let verdict = verify_with(
        || current(elapsed.get(), repairs.get()),
        || repairs.set(repairs.get() + 1),
        |d| elapsed.set(elapsed.get() + d),
    );
    (verdict, repairs.get(), elapsed.get())
}

#[test]
fn a_rescan_that_takes_is_not_requested_again() {
    let (verdict, repairs, _) = drive(|elapsed, _| elapsed >= Duration::from_secs(2));
    assert_eq!(verdict, Verified::Refreshed { requests: 1 });
    assert_eq!(repairs, 0);
}

#[test]
fn a_rescan_the_os_ignores_is_requested_again() {
    // A new version installed over an old one asks once at launch; if pbs
    // ignores it, Finder keeps saying "Publish" until something asks again.
    let (verdict, repairs, _) = drive(|_, repairs| repairs >= 1);
    assert_eq!(verdict, Verified::Refreshed { requests: 2 });
    assert_eq!(repairs, 1);
}

#[test]
fn a_cache_that_heals_while_we_wait_is_not_asked_again() {
    let (verdict, repairs, _) = drive(|elapsed, _| elapsed > VERIFY_TIMEOUT);
    assert_eq!(verdict, Verified::Refreshed { requests: 1 });
    assert_eq!(repairs, 0, "a cache that is already current needs no request");
}

#[test]
fn a_rescan_that_never_takes_gives_up_in_bounded_time() {
    let (verdict, repairs, elapsed) = drive(|_, _| false);
    assert_eq!(repairs, RETRY_AFTER.len());
    assert_eq!(verdict, Verified::GaveUp { requests: 1 + RETRY_AFTER.len() });
    let polling = VERIFY_TIMEOUT * (1 + RETRY_AFTER.len() as u32);
    assert!(elapsed <= RETRY_AFTER.iter().sum::<Duration>() + polling, "slept {elapsed:?}");
}
