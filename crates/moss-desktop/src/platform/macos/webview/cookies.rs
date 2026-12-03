//! macOS reliable cookie clear via `WKWebsiteDataStore`.
//!
//! The cross-platform `plugins::cookie_store` calls
//! `platform::clear_cookies_for_domains`; on macOS this is the implementation.
//!
//! Why not the per-cookie `delete_cookie` loop (the non-macOS fallback)? wry's
//! `delete_cookie` round-trips each cookie through `cookie_into_wkwebview`, which
//! DROPS `SameSite`, so Apple's `deleteCookie:` (which matches via
//! `NSHTTPCookie isEqual:` over ALL properties) cannot match server-set
//! `SameSite=None` cookies → silent no-op (server httpOnly `__access_token` /
//! `cf_clearance` survive). `WKWebsiteDataStore.removeDataOfTypes:forDataRecords:`
//! goes through `removeCookiesSinceDate:` — NO per-cookie identity matching — so
//! it removes httpOnly/Secure/SameSite cookies. `WKWebsiteDataRecord.displayName`
//! is the registrable domain (eTLD+1), so filtering records to the plugin's
//! domain set clears those (incl. `server.matters.*` subdomains) and leaves
//! other domains untouched.

use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSArray, NSSet, NSString};
use objc2_web_kit::{WKWebsiteDataRecord, WKWebsiteDataStore, WKWebsiteDataTypeCookies};
use std::ptr::NonNull;

/// Clear EVERY cookie (incl. server-set httpOnly/Secure/SameSite=None) on the
/// given registrable domains from the process-shared default `WKWebsiteDataStore`
/// (the store moss/wry use). The store is `MainThreadOnly`, so the whole call is
/// hopped onto the main thread via `app.run_on_main_thread`, and the async
/// fetch→remove completion handlers are bridged back to the caller's thread with
/// an mpsc channel + a bounded run-loop pump (mirrors wry's blocking-op pattern).
pub fn clear_cookies_for_domains(
    app: &tauri::AppHandle,
    domains: &[String],
) -> Result<(), String> {
    // Owned copy so the main-thread closure doesn't borrow `domains`.
    let domains: Vec<String> = domains.to_vec();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    app.run_on_main_thread(move || {
        // SAFETY: run_on_main_thread guarantees we're on the main thread.
        let mtm = match MainThreadMarker::new() {
            Some(m) => m,
            None => {
                let _ = done_tx.send(Err("not on main thread".to_string()));
                return;
            }
        };
        // {WKWebsiteDataTypeCookies}. The static is a `&'static NSString`.
        // SAFETY: reading the framework-provided extern static.
        let cookie_type: &NSString = unsafe { WKWebsiteDataTypeCookies };
        let types: Retained<NSSet<NSString>> = NSSet::from_slice(&[cookie_type]);

        // The process-shared default store (same one wry/moss use).
        let store = unsafe { WKWebsiteDataStore::defaultDataStore(mtm) };

        // fetch → filter → remove, bridged through an inner channel so the whole
        // operation completes before we report. Both completion handlers run on
        // the main run loop; we pump it via wait_for_completion below.
        let (fetch_tx, fetch_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let store_for_remove = store.clone();
        let types_for_remove = types.clone();
        let domains_for_filter = domains.clone();
        let fetch_handler = block2::RcBlock::new(
            move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
                // SAFETY: WebKit hands us a valid, retained NSArray.
                let records = unsafe { records.as_ref() };
                let mut targets: Vec<Retained<WKWebsiteDataRecord>> = Vec::new();
                for rec in records.iter() {
                    let display = unsafe { rec.displayName() }.to_string();
                    if domains_for_filter
                        .iter()
                        .any(|d| record_matches_domain(&display, d))
                    {
                        targets.push(rec);
                    }
                }
                if targets.is_empty() {
                    let _ = fetch_tx.send(Ok(()));
                    return;
                }
                let targets_array: Retained<NSArray<WKWebsiteDataRecord>> =
                    NSArray::from_retained_slice(&targets);
                let remove_tx = fetch_tx.clone();
                let remove_handler = block2::RcBlock::new(move || {
                    let _ = remove_tx.send(Ok(()));
                });
                unsafe {
                    store_for_remove.removeDataOfTypes_forDataRecords_completionHandler(
                        &types_for_remove,
                        &targets_array,
                        &remove_handler,
                    );
                }
            },
        );

        unsafe {
            store.fetchDataRecordsOfTypes_completionHandler(&types, &fetch_handler);
        }

        let result = wait_for_completion(fetch_rx);
        let _ = done_tx.send(result);
    })
    .map_err(|e| format!("run_on_main_thread failed: {e}"))?;

    done_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| format!("clear_cookies_for_domains timed out: {e}"))?
}

/// Pump the main run loop until the completion handler sends, bounded to ~3s.
/// The WebKit completion handlers are scheduled on the main run loop, so we must
/// keep it turning while we block waiting for them (mirrors wry's
/// `wait_for_blocking_operation`).
fn wait_for_completion(rx: std::sync::mpsc::Receiver<Result<(), String>>) -> Result<(), String> {
    use objc2_foundation::{ns_string, NSDate, NSRunLoop};
    let interval = std::time::Duration::from_millis(2);
    let interval_as_secs = interval.as_secs_f64();
    let limit = 3.0_f64;
    let mut elapsed = 0.0_f64;
    loop {
        if let Ok(response) = rx.recv_timeout(interval) {
            return response;
        }
        elapsed += interval_as_secs;
        if elapsed >= limit {
            return Err("timed out waiting for cookie clear".to_string());
        }
        let rl = NSRunLoop::mainRunLoop();
        let limit_date = NSDate::dateWithTimeIntervalSinceNow(interval_as_secs);
        let mode = ns_string!("NSDefaultRunLoopMode");
        rl.acceptInputForMode_beforeDate(mode, &limit_date);
    }
}

// WebKit names a record for the registrable domain, so asking to clear a
// subdomain clears that domain's whole record, the only granularity records
// offer. Label boundaries hold in both directions.
fn record_matches_domain(record: &str, domain: &str) -> bool {
    record == domain || record.ends_with(&format!(".{domain}")) || domain.ends_with(&format!(".{record}"))
}

#[cfg(test)]
#[path = "cookies_tests.rs"]
mod tests;
