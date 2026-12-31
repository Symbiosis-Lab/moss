//! Reconcile the OS's cached snapshot of our Services registration.
//!
//! macOS does not read `Info.plist` when it draws the Finder Services menu. It
//! reads a cache — `~/Library/Caches/com.apple.nsservicescache.plist` — that
//! `pbs` populates by scanning bundles. When that cache goes stale, a perfectly
//! correct `.app` on disk is invisible: the OS keeps serving the snapshot it
//! took of an older build.
//!
//! The failure is *silent* — nothing errors, the menu simply shows the wrong
//! words forever (a stale `vers` and an empty `loc_to_menu_strings` in the
//! cache, while the bundle on disk is correct).
//!
//! # Why this module is not under `platform/macos/`
//!
//! CI runs Rust tests on Linux. Code under `platform/macos/` is `cfg`-selected
//! away there and gets ZERO coverage. Everything here is pure and
//! cross-platform: reading a binary plist and comparing strings. The single
//! macOS call (`NSUpdateDynamicServices`) lives behind the platform seam as
//! `super::refresh_services_registration`.
//!
//! # What this check does NOT cover
//!
//! `loc_to_menu_strings` maps locale -> {info_plist_key: localized_text}. We
//! compare against the KEY set, which is what makes the check locale-independent
//! — but it is therefore blind to "key present, translation missing". On a
//! Chinese system the key would sit under `zh-Hans` and this check passes
//! whether the value is 发布 or the un-localized `Publish`. Catching a wrong
//! TRANSLATION would mean comparing against our shipped `ServicesMenu.strings`
//! per locale; the source-side agreement is already pinned by
//! `macos_localization_config_test`.
//!
//! # Extension point
//!
//! There is exactly ONE staleness check today, so by the abstraction
//! gate (≥2 real callers before an abstraction) there is deliberately no
//! `Check` trait or registry here. When a second install-health check earns its
//! place — a dangling `/usr/local/bin/moss` symlink, a cache entry whose bundle
//! path no longer exists — THAT is when the registration-table pattern gets
//! extracted, with a totality test beside it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The per-user Services cache, relative to the home directory.
pub const CACHE_REL_PATH: &str = "Library/Caches/com.apple.nsservicescache.plist";

/// What our running bundle declares about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleFacts {
    /// Absolute path to the `.app` root — the key the OS caches us under.
    /// Canonicalized, because `pbs` stores fully-resolved paths and the lookup
    /// is a literal string match. `std::env::current_exe()` is explicitly NOT
    /// canonical on macOS (`_NSGetExecutablePath` "returns a path, not a real
    /// path"), so a symlinked install would otherwise never be found.
    pub path: PathBuf,
    /// `CFBundleVersion` — NOT `CFBundleShortVersionString`.
    ///
    /// In a live Services cache, `vers` tracks `CFBundleVersion`, which
    /// differs from the short version string for system apps. The two coincide in moss today only because
    /// `bundle.macOS.bundleVersion` is unset and Tauri falls back to the short
    /// string. Comparing against the short string would false-stale on every
    /// launch, forever, the day anyone sets a build number.
    pub version: String,
    /// `NSServices[0].NSMenuItem.default` — the Services item text, which is
    /// also the KEY that `ServicesMenu.strings` localizes.
    pub label: String,
}

/// What the OS has cached about a bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CachedEntry {
    /// The bundle version the OS last scanned. `None` when the key is absent.
    pub version: Option<String>,
    /// Every Services label the OS knows for us, unioned across locales.
    ///
    /// `loc_to_menu_strings` maps locale -> {info_plist_key: localized_text}.
    /// The KEYS are the `Info.plist` text (locale-independent), so comparing
    /// against [`BundleFacts::label`] is correct in any system language.
    pub labels: BTreeSet<String>,
}

/// Why the OS's snapshot disagrees with the bundle on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Staleness {
    /// The OS has no entry for our bundle path at all.
    Unregistered,
    /// The cached bundle version is not ours — every label the OS serves is
    /// from that older build, so this subsumes any label difference.
    VersionDrift { cached: String, ours: String },
    /// Version agrees but our Services label is absent from the cache. This is
    /// the shape of the 0.7.21 bug: the entry existed and the labels were empty.
    LabelMissing { ours: String },
}

impl Staleness {
    /// One-line log summary. Written for a `Send Logs` report read by a human
    /// who is asking "why does my Finder menu show the wrong thing".
    pub fn summary(&self) -> String {
        match self {
            Staleness::Unregistered => "no Services entry for this bundle".to_string(),
            Staleness::VersionDrift { cached, ours } => {
                format!("OS cached v{cached}, bundle is v{ours}")
            }
            Staleness::LabelMissing { ours } => {
                format!("OS has no Services label {ours:?} for this bundle")
            }
        }
    }
}

/// Decide whether the OS's snapshot is stale. PURE — no I/O, no side effects.
///
/// Checked in severity order; the first hit wins, because each subsumes the
/// next: an absent entry has no version, and a wrong version means every
/// cached label came from the wrong build.
pub fn diagnose(cached: Option<&CachedEntry>, ours: &BundleFacts) -> Option<Staleness> {
    let Some(cached) = cached else {
        return Some(Staleness::Unregistered);
    };

    match &cached.version {
        None => return Some(Staleness::Unregistered),
        Some(v) if v != &ours.version => {
            return Some(Staleness::VersionDrift {
                cached: v.clone(),
                ours: ours.version.clone(),
            })
        }
        Some(_) => {}
    }

    if !cached.labels.contains(&ours.label) {
        return Some(Staleness::LabelMissing {
            ours: ours.label.clone(),
        });
    }

    None
}

/// Read the OS's cache entry for `bundle_path`.
///
/// `Ok(None)` means the cache parsed but holds no entry for us (or has no
/// `ServicesCache` dict at all) — a legitimate state, not an error. `Err` means
/// we could not look at all: the file is missing, unreadable, or not a valid
/// plist. Callers must treat `Err` as "unknown", never as "stale" — failing to
/// look is not evidence.
pub fn read_cache_entry(
    cache_path: &Path,
    bundle_path: &Path,
) -> Result<Option<CachedEntry>, String> {
    let root = plist::Value::from_file(cache_path)
        .map_err(|e| format!("read {}: {e}", cache_path.display()))?;

    let Some(services) = root.as_dictionary().and_then(|d| d.get("ServicesCache")) else {
        return Ok(None);
    };
    let Some(entry) = services
        .as_dictionary()
        .and_then(|d| d.get(&bundle_path.to_string_lossy()))
        .and_then(|v| v.as_dictionary())
    else {
        return Ok(None);
    };

    let version = entry
        .get("vers")
        .and_then(|v| v.as_string())
        .map(str::to_string);

    // locale -> {info_plist_key: localized_text}; we want the union of keys.
    let labels = entry
        .get("loc_to_menu_strings")
        .and_then(|v| v.as_dictionary())
        .map(|per_locale| {
            per_locale
                .values()
                .filter_map(|v| v.as_dictionary())
                .flat_map(|d| d.keys().cloned())
                .collect()
        })
        .unwrap_or_default();

    Ok(Some(CachedEntry { version, labels }))
}

/// The `.app` root containing `exe`, or `None` when there is nothing the OS
/// could hold a stable Services entry for.
///
/// Rejects two classes, both of which would otherwise diagnose as
/// `Unregistered` and request a rescan on **every launch, forever** — the very
/// behaviour this module exists to delete:
///
/// - **Development builds.** `cargo run` would trigger a system-wide rescan on
///   every rebuild and register build-output paths that outlive the build.
/// - **Gatekeeper-translocated bundles.** An app opened from `~/Downloads` or a
///   mounted DMG runs from an ephemeral read-only
///   `…/AppTranslocation/<UUID>/d/…` mount — the normal FIRST-RUN path for a
///   downloaded app. `pbs` will never key a lasting entry to it.
pub fn bundle_root_of(exe: &Path) -> Option<PathBuf> {
    let macos_dir = exe.parent()?;
    let contents = macos_dir.parent()?;
    let bundle = contents.parent()?;

    let shaped = macos_dir.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";

    if !shaped || is_translocated(bundle) {
        return None;
    }
    Some(bundle.to_path_buf())
}

/// Is this bundle, or a path inside it, on Gatekeeper's app-translocation mount?
pub(crate) fn is_translocated(path: &Path) -> bool {
    path
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
}

/// Read `CFBundleVersion` and the Services label out of a parsed `Info.plist`.
///
/// PURE. Both values come from the SAME file `pbs` scanned, so they cannot
/// drift from each other the way a build-config version and a Rust string
/// constant can.
///
/// `Err` when the bundle declares no `NSServices` item — then there is no
/// Services registration to reconcile and the caller should do nothing.
pub fn facts_from_info_plist(info: &plist::Value, bundle: &Path) -> Result<BundleFacts, String> {
    let dict = info
        .as_dictionary()
        .ok_or("Info.plist is not a dictionary")?;

    let version = dict
        .get("CFBundleVersion")
        .and_then(|v| v.as_string())
        .ok_or("Info.plist has no CFBundleVersion")?
        .to_string();

    let label = dict
        .get("NSServices")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_dictionary())
        .and_then(|d| d.get("NSMenuItem"))
        .and_then(|v| v.as_dictionary())
        .and_then(|d| d.get("default"))
        .and_then(|v| v.as_string())
        .ok_or("Info.plist declares no NSServices NSMenuItem")?
        .to_string();

    Ok(BundleFacts {
        path: bundle.to_path_buf(),
        version,
        label,
    })
}

/// What [`reconcile_with`] did, so a caller (and a log reader) can tell the
/// difference between "checked, fine" and "couldn't tell".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The OS's snapshot matches the bundle. Nothing asked of the system.
    Healthy,
    /// Stale; a rescan was requested of the OS. Named for what we DID (asked),
    /// not an outcome we cannot yet know — `spawn_verify` decides that.
    RescanRequested(Staleness),
    /// The cache could not be read. NOT treated as stale.
    Undetermined(String),
}

/// Check the OS's snapshot and request a rescan only if it is actually stale.
///
/// `repair` is injected so the decision is testable without touching AppKit —
/// and because *not* calling it is the behaviour that matters most. The code
/// this replaces asked the OS to rescan on every single launch regardless of
/// need; a rescan is a favour asked of `pbs`, a daemon shared by every app on
/// the machine.
pub fn reconcile_with(cache_path: &Path, ours: &BundleFacts, repair: impl FnOnce()) -> Outcome {
    let entry = match read_cache_entry(cache_path, &ours.path) {
        Ok(entry) => entry,
        // Deliberately NOT stale: we failed to look, which is not evidence.
        Err(e) => return Outcome::Undetermined(e),
    };

    match diagnose(entry.as_ref(), ours) {
        None => Outcome::Healthy,
        Some(staleness) => {
            repair();
            Outcome::RescanRequested(staleness)
        }
    }
}

/// Verify poll: after each rescan request, re-read every second for up to
/// this long before counting that request as ignored.
///
/// `pbs` rescans out-of-process — `NSUpdateDynamicServices()` returns in ~0.5 ms
/// having only *asked* — so an immediate re-read still shows the old snapshot.
/// Typically about a second, but that latency is not ours to
/// control (cold boot, loaded machine, large /Applications), and a single-shot
/// check that fired early would count a repair that was merely slow as ignored.
/// Poll instead: costs nothing extra when it lands fast.
const VERIFY_TIMEOUT: Duration = Duration::from_secs(15);
const VERIFY_INTERVAL: Duration = Duration::from_secs(1);

/// When a rescan request has not taken, wait this long and ask again.
///
/// The OS can ignore one request and honour the next: `pbs` has dropped the
/// launch-time request, leaving Finder's menu stale for a whole session, while
/// the identical request hours later took within a second. Why the first is
/// dropped is not known. The schedule ends
/// because each request is work asked of a daemon every app on the machine
/// shares.
const RETRY_AFTER: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(60 * 60),
];

/// How [`verify_with`] ended. `requests` counts the first request too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verified {
    Refreshed { requests: usize },
    GaveUp { requests: usize },
}

/// Wait for the OS to act on the rescan already requested, and ask again
/// after each [`RETRY_AFTER`] delay while it has not.
///
/// The clock and both effects are injected, so the schedule is tested without
/// waiting and without AppKit.
pub fn verify_with(
    mut is_current: impl FnMut() -> bool,
    mut repair: impl FnMut(),
    mut sleep: impl FnMut(Duration),
) -> Verified {
    let mut requests = 1;
    let mut retries = RETRY_AFTER.iter();
    loop {
        let mut waited = Duration::ZERO;
        while waited < VERIFY_TIMEOUT {
            sleep(VERIFY_INTERVAL);
            waited += VERIFY_INTERVAL;
            if is_current() {
                return Verified::Refreshed { requests };
            }
        }
        let Some(&delay) = retries.next() else {
            return Verified::GaveUp { requests };
        };
        log::warn!(
            "Services rescan did not take within {}s - asking again in {}s",
            VERIFY_TIMEOUT.as_secs(),
            delay.as_secs()
        );
        sleep(delay);
        // It may have caught up on its own while we waited; then there is
        // nothing to ask for.
        if is_current() {
            return Verified::Refreshed { requests };
        }
        repair();
        requests += 1;
    }
}

/// Reconcile the running bundle against the OS's snapshot, then verify.
///
/// Call once at startup, on the main thread, and only after the Services
/// handler installed successfully. Costs one 14 KB plist read (~0.2 ms measured)
/// when healthy, which is the overwhelmingly common case; nothing is asked of
/// the system unless something is actually wrong.
pub fn reconcile() {
    let Some(bundle) = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(bundle_root_of)
    else {
        return; // dev build, or a translocated / non-bundled binary
    };
    // pbs keys the cache by fully-resolved path and our lookup is a literal
    // string match, so a symlinked install must be resolved or we would never
    // find our own entry and would ask for a rescan on every launch.
    let bundle = std::fs::canonicalize(&bundle).unwrap_or(bundle);

    let ours = match read_bundle_facts(&bundle) {
        Ok(facts) => facts,
        // No NSServices declared, or an unreadable Info.plist: nothing to
        // reconcile. Never a reason to poke the daemon.
        Err(e) => {
            log::debug!("Services reconcile skipped: {e}");
            return;
        }
    };

    let Some(cache_path) = dirs::home_dir().map(|h| h.join(CACHE_REL_PATH)) else {
        return;
    };
    // Absent on non-macOS, and on a Mac that has never populated it. Either way
    // there is no snapshot to disagree with.
    if !cache_path.exists() {
        return;
    }

    match reconcile_with(&cache_path, &ours, super::refresh_services_registration) {
        Outcome::Healthy => log::debug!("Services registration is current"),
        Outcome::Undetermined(e) => {
            log::warn!("Could not read the Services cache ({e}); left the OS alone")
        }
        Outcome::RescanRequested(staleness) => {
            log::warn!(
                "Services registration stale ({}) - asked the OS to rescan",
                staleness.summary()
            );
            spawn_verify(cache_path, ours);
        }
    }
}

/// Read the running bundle's own `Info.plist`.
fn read_bundle_facts(bundle: &Path) -> Result<BundleFacts, String> {
    let info = bundle.join("Contents/Info.plist");
    let parsed =
        plist::Value::from_file(&info).map_err(|e| format!("read {}: {e}", info.display()))?;
    facts_from_info_plist(&parsed, bundle)
}

/// Poll until the OS's snapshot agrees, asking again when it does not, and
/// give up loudly.
///
/// This is the point of the module. A fix can silently not take: source
/// correct while the bundle is wrong, or bundle correct while the cache is wrong. A repair that cannot report on
/// itself would be the third. The ERROR below is what turns a silently wrong
/// Finder menu into something a `Send Logs` report will show.
///
/// Retries call `refresh_services_registration` from this thread, not the
/// main one. Apple documents no thread requirement either way, so this rests
/// on two observations: objc2 binds `NSUpdateDynamicServices` without the
/// `MainThreadMarker` it gives every main-actor AppKit API, and a call from a
/// detached thread was measured to take within a second. If that
/// stops holding, the "refreshed after N requests" and ERROR lines show it.
fn spawn_verify(cache_path: PathBuf, ours: BundleFacts) {
    std::thread::spawn(move || {
        // No-op repair: this check only looks.
        let is_current =
            || matches!(reconcile_with(&cache_path, &ours, || {}), Outcome::Healthy);
        match verify_with(is_current, super::refresh_services_registration, std::thread::sleep) {
            Verified::Refreshed { requests: 1 } => {
                log::info!("Services registration refreshed successfully")
            }
            Verified::Refreshed { requests } => {
                log::info!("Services registration refreshed after {requests} rescan requests")
            }
            Verified::GaveUp { requests } => log::error!(
                "Services rescan did not take after {requests} requests - Finder will keep \
                 showing the previous build's item until moss next starts."
            ),
        }
    });
}

#[cfg(test)]
#[path = "services_cache_tests.rs"]
mod tests;
