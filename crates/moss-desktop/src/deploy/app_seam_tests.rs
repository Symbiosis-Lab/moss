//! What the publish read model says once a publish has landed.
//!
//! The invariant under test: a publish landing changes one of the change set's
//! two inputs (the publish record), so it must RECOMPUTE the read model — not
//! clear it. Clearing was the defect: it left the frontend holding a question
//! the owning layer had declined to answer, and the answer it invented instead
//! was wrong in four separate ways.

use super::recompute_after_landing;
use crate::build::manifest::change_set::PublishedSnapshot;
use crate::build::manifest::{published_record, PendingManifest, SealedManifest};

use crate::build::served_path::ServedPath;
use crate::infra::folder_state::DesktopFolderState;
use crate::system::folder_session::FolderSession;
use moss_build::moss_paths::MossPaths;
use crate::build::types::SourceMetadata;
use crate::types::content::SiteHashes;

const TARGET: &str = "moss:site-1";

fn sealed(pages: &[(&str, &str, &str, &[u8])]) -> SealedManifest {
    let mut pending = PendingManifest::new(SiteHashes::default());
    for (src, out, hash, bytes) in pages {
        let sp = ServedPath::from_source(out).unwrap();
        pending.register(&sp, bytes, crate::build::manifest::HashBucket::Files);
        pending.register_source_mapping(src.to_string(), &sp);
        pending.register_page_source_hash(
            src.to_string(),
            SourceMetadata::from_stat(hash.to_string(), moss_build::build::stat::FileStat::whole_second(1, 1)),
        );
    }
    pending.seal()
}

/// A state with `folder` open and `live` advertised as the current manifest —
/// the two things `recompute_after_landing` reads besides the on-disk record.
async fn state_with(folder: &std::path::Path, live: Option<SealedManifest>) -> std::sync::Arc<FolderSession> {
    let session = FolderSession::new(folder.to_path_buf());
    *session.extension::<DesktopFolderState>().current_sealed_manifest.lock().await = live;
    session
}

/// Write the record a landed publish of `manifest` would have left behind.
fn record_publish_of(folder: &std::path::Path, manifest: &SealedManifest) {
    published_record::save(
        &MossPaths::new(folder),
        &PublishedSnapshot::from_sealed(manifest, TARGET, "2026-08-09T00:00:00Z".into()),
    )
    .unwrap();
}

#[tokio::test]
async fn a_landed_publish_recomputes_to_empty_rather_than_clearing() {
    // Publish everything, and the button must go quiet: clearing the stash and
    // emitting nothing would leave the UI to invent "nothing to publish".
    let dir = tempfile::tempdir().unwrap();
    let manifest = sealed(&[("a.md", "a/index.html", "h-a", b"A")]);
    record_publish_of(dir.path(), &manifest);

    let state = state_with(dir.path(), Some(manifest)).await;
    let emitted = recompute_after_landing(&state, dir.path(), TARGET).await;

    let cs = emitted.expect("a landed publish must emit a recomputed set, not nothing");
    assert!(cs.classified, "the record was just written, so the answer is classified");
    assert!(cs.is_empty(), "everything shipped, so nothing is left to publish: {cs:?}");
    assert_eq!(
        state.extension::<DesktopFolderState>().change_set().await,
        cs,
        "the stash must hold the same answer the event carried — a webview booting \
         right after a publish pulls it and would otherwise get nothing",
    );
}

#[tokio::test]
async fn an_edit_made_during_the_publish_survives_as_the_remainder() {
    // The case no arrival-order heuristic in the UI could get right, and the
    // reason the recompute reads the LIVE manifest rather than the published
    // one: the author saved a second page while the first was uploading, so a
    // catch-up build sealed a manifest newer than the one that shipped.
    let dir = tempfile::tempdir().unwrap();
    let published = sealed(&[("a.md", "a/index.html", "h-a", b"A")]);
    record_publish_of(dir.path(), &published);

    let live = sealed(&[
        ("a.md", "a/index.html", "h-a", b"A"),
        ("b.md", "b/index.html", "h-b", b"B"),
    ]);
    let state = state_with(dir.path(), Some(live)).await;
    let cs = recompute_after_landing(&state, dir.path(), TARGET)
        .await
        .expect("a remainder is still an answer");

    assert!(cs.classified);
    assert_eq!(cs.added, 1, "the page written during the publish is still pending: {cs:?}");
    assert!(!cs.is_empty());
}

#[tokio::test]
async fn no_advertised_manifest_says_nothing_rather_than_guessing() {
    // Nothing to diff against. The pre-publish answer describes work that is
    // now live, so it must not stand — but there is also no honest replacement,
    // and "no answer yet" is the one thing that is never false.
    let dir = tempfile::tempdir().unwrap();
    let state = state_with(dir.path(), None).await;

    assert!(recompute_after_landing(&state, dir.path(), TARGET).await.is_none());
    // The blank answer, which is what an empty stash reads as.
    assert_eq!(state.extension::<DesktopFolderState>().change_set().await, Default::default());
}

#[tokio::test]
async fn a_record_from_another_host_is_not_a_record_of_this_one() {
    // `load_for` filters by deploy method, so an OnionPress record cannot
    // classify a moss publish. Degraded is correct here — every verb zero and
    // `classified: false` — and it must still be EMITTED, or the button is left
    // with the pre-publish counts it had before this publish landed.
    let dir = tempfile::tempdir().unwrap();
    let manifest = sealed(&[("a.md", "a/index.html", "h-a", b"A")]);
    published_record::save(
        &MossPaths::new(dir.path()),
        &PublishedSnapshot::from_sealed(
            &manifest,
            "onionpress:abc.onion",
            "2026-08-09T00:00:00Z".into(),
        ),
    )
    .unwrap();

    let state = state_with(dir.path(), Some(manifest)).await;
    let cs = recompute_after_landing(&state, dir.path(), TARGET)
        .await
        .expect("a degraded answer is still an answer, and still must be pushed");

    assert!(!cs.classified, "another host's record explains nothing about this one");
}

// ── the moss-hosting verification burst's own pure/IO pieces ───────────────
//
// `run_moss_verification_burst` itself is only exercised end-to-end against a
// live network — these test its
// verdict-producing pieces directly: the control-probe fold, pure, the
// public fetch, against a local mock listener, and the verdict construction
// itself.

use super::{
    build_moss_verdict, fetch_home_page, fetch_leads_to, fetch_status,
    fold_control_probe as control_probe_fold, page_url, verify_burst_log_line, verify_page_rows, ProbeClients,
};

const NO_WAIT: std::time::Duration = std::time::Duration::ZERO;

fn clients() -> ProbeClients {
    ProbeClients::new().unwrap()
}

use crate::system::stack_serving::verify::{ControlProbe, PublicFetch};
use moss_build::deploy::change_record::{PageChangeKind, PageChangeRecord, PageChangeSummary};
use moss_build::seta::client::SetaError;
use moss_build::types::events::{
    PublishReceiptPageKind, PublishTarget, PublishVerdictOrigin, PublishVerdictState,
};

const GEN: &str = "moss-1700000000";

#[test]
fn build_moss_verdict_targets_moss() {
    let verdict = build_moss_verdict(
        PublishVerdictState::Live,
        "/vault/a",
        GEN,
        "https://tide.mosspub.com/".to_string(),
        Some("200".to_string()),
        Vec::new(),
        PublishVerdictOrigin::Publish,
    );
    assert_eq!(verdict.target, PublishTarget::Moss);
    assert_eq!(verdict.folder, "/vault/a");
    assert_eq!(verdict.origin, PublishVerdictOrigin::Publish);
}

/// What one push tells the window, as the receipt's own tests read it: the
/// receipt, the command's answer and the live check's verdict name one publish.
#[test]
fn a_push_tells_the_window_one_generation() {
    let url = "https://tide.mosspub.com";
    let pushed = super::super::PushResult::Success { url: url.into(), files_uploaded: 2, files_removed: 0, generation_id: GEN.into() };
    let (receipt, answer) = super::super::receipt_and_answer(pushed, true).unwrap();
    let verdict = build_moss_verdict(PublishVerdictState::Live, "/vault/a", GEN, format!("{url}/"), Some("200".into()), Vec::new(), PublishVerdictOrigin::Publish);

    let told = serde_json::json!({ "receipt": receipt, "answer": answer, "verdict": verdict });
    let read: serde_json::Value = serde_json::from_str(include_str!("../../../../apps/desktop/app/workflows/deploy/__tests__/one-publish.json")).unwrap();
    assert_eq!(told, read, "write this to one-publish.json: {told:#}");
}

#[test]
fn control_probe_fold_reads_live_generation_agreement() {
    assert_eq!(control_probe_fold(&Err(SetaError::Parse("boom".into())), GEN), ControlProbe::Unreachable);
    assert_eq!(control_probe_fold(&Ok(None), GEN), ControlProbe::ServingOlderGeneration);
    assert_eq!(control_probe_fold(&Ok(Some(GEN.to_string())), GEN), ControlProbe::ServingNewGeneration);
    assert_eq!(
        control_probe_fold(&Ok(Some("moss-1699999999".to_string())), GEN),
        ControlProbe::ServingOlderGeneration,
    );
}

// The burst's one INFO line. Real generation ids are 16 hex characters, so
// these are too: the truncation tests below need an id longer than the 8
// characters the line may carry.
const COMMITTED: &str = "a1b2c3d4e5f60718";
const ELSEWHERE: &str = "0f9e8d7c6b5a4938";

fn burst_line(
    home_url: &str,
    live: &Result<Option<String>, SetaError>,
    public: PublicFetch,
    http_code: Option<&str>,
    state: PublishVerdictState,
) -> String {
    verify_burst_log_line(home_url, COMMITTED, live, public, http_code, state)
}

/// The whole format, pinned: what an uploaded log holds for a healthy publish.
#[test]
fn verify_burst_log_line_carries_every_field() {
    let line = burst_line(
        "https://her-blog.mosspub.com/",
        &Ok(Some(COMMITTED.to_string())),
        PublicFetch::Reachable,
        Some("200"),
        PublishVerdictState::Live,
    );
    assert_eq!(
        line,
        "verify_burst: host=her-blog.mosspub.com committed=a1b2c3d4 live=some(a1b2c3d4) \
         public=reachable http=200 verdict=Live"
    );
}

/// A generation id is a content hash of the site; the log gets 8 characters
/// of it, for both the id this publish committed and the one seta reports.
#[test]
fn verify_burst_log_line_truncates_generation_ids_to_eight_characters() {
    let line = burst_line(
        "https://her-blog.mosspub.com/",
        &Ok(Some(ELSEWHERE.to_string())),
        PublicFetch::Reachable,
        Some("200"),
        PublishVerdictState::Incomplete,
    );
    assert!(line.contains("committed=a1b2c3d4 "), "{line}");
    assert!(line.contains("live=some(0f9e8d7c)"), "{line}");
    for full in [COMMITTED, ELSEWHERE, "a1b2c3d4e", "0f9e8d7c6"] {
        assert!(!line.contains(full), "{full} must not reach the log: {line}");
    }
}

/// `none` (seta answered without naming a generation), `some(..)` and `err(..)`
/// are three different facts about the live-generation check, and a
/// diagnosis turns on which of them happened.
#[test]
fn verify_burst_log_line_tells_none_from_some_from_an_error() {
    let line_for = |live: Result<Option<String>, SetaError>| {
        burst_line(
            "https://her-blog.mosspub.com/",
            &live,
            PublicFetch::Reachable,
            Some("200"),
            PublishVerdictState::Incomplete,
        )
    };
    let none = line_for(Ok(None));
    let some = line_for(Ok(Some(ELSEWHERE.to_string())));
    let err = line_for(Err(SetaError::Parse("x".into())));

    assert!(none.contains(" live=none "), "{none}");
    assert!(!none.contains("live=some") && !none.contains("live=err"), "{none}");
    assert!(some.contains(" live=some(0f9e8d7c) "), "{some}");
    assert!(err.contains(" live=err(parse) "), "{err}");
    assert!(none != some && none != err && some != err);
}

/// A failed live-generation check logs the variant and nothing it carries.
/// Every payload here is something that must never be uploaded: a bearer
/// token, an email, a response body, a signed URL — and `Http`'s own message
/// is the failing request's full URL.
#[tokio::test]
async fn verify_burst_log_line_reports_only_the_kind_of_a_failed_live_check() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let transport_error = crate::system::proxy_reqwest::client()
        .get(format!("http://{addr}/api/sites/secret-site/generation?sig=SECRET"))
        .send()
        .await
        .unwrap_err();

    let payload = "Bearer sk-live-SECRET for a@b.example: <html>refused</html>";
    let cases = [
        (SetaError::Http(transport_error), "http"),
        (SetaError::Identity(payload.into()), "identity"),
        (SetaError::Api { status: 502, message: payload.into() }, "api"),
        (SetaError::Parse(payload.into()), "parse"),
        (SetaError::Io(payload.into()), "io"),
        (SetaError::Challenge { status: 403 }, "challenge"),
        (SetaError::SiteLimitReached { limit: 3, contact: Some("a@b.example".into()) }, "site_limit_reached"),
        (SetaError::NotSignedIn { site: "secret-site.apply.example".into() }, "not_signed_in"),
        (SetaError::KeyHasOtherSite { site: "secret-site.apply.example".into() }, "key_has_other_site"),
        (SetaError::TooSoon { retry_after: std::time::Duration::from_secs(5), message: payload.into() }, "too_soon"),
        (SetaError::StorageCapExceeded { cap_bytes: 1 << 30, site_bytes: Some(2 << 30), message: payload.into() }, "storage_cap_exceeded"),
        (SetaError::DeploySuperseded { message: payload.into() }, "deploy_superseded"),
        (SetaError::MassRemoval { files: 3, live_files: 400, removed: 397 }, "mass_removal"),
        (SetaError::UpdateRequired { min_version: Some("9.9.9".into()), message: payload.into() }, "update_required"),
        (SetaError::GatedNotEnforceable { message: payload.into() }, "gated_not_enforceable"),
        (SetaError::StaleCopy { deployed_at: 1_795_000_000 }, "stale_copy"),
    ];
    for (error, kind) in cases {
        let line = burst_line(
            "https://her-blog.mosspub.com/",
            &Err(error),
            PublicFetch::Unreachable,
            None,
            PublishVerdictState::Offline,
        );
        assert!(line.contains(&format!(" live=err({kind}) ")), "{line}");
        for leaked in ["SECRET", "sk-live", "a@b.example", "<html>", "refused", "502", "127.0.0.1", "secret-site", "apply.example"] {
            assert!(!line.contains(leaked), "{leaked} leaked into: {line}");
        }
    }
}

/// The site is named by its host and nothing else on the URL, and a fetch that
/// never got an answer says so rather than printing a status of its own.
#[test]
fn verify_burst_log_line_keeps_only_the_host_and_says_so_when_nothing_answered() {
    let line = burst_line(
        "https://user:pw@shop.example.org:8443/private/path?token=SECRET#frag",
        &Ok(None),
        PublicFetch::Unreachable,
        None,
        PublishVerdictState::Incomplete,
    );
    assert!(line.contains("host=shop.example.org "), "{line}");
    assert!(line.contains(" public=unreachable http=none verdict=Incomplete"), "{line}");
    for leaked in ["user", "pw", "8443", "private", "token", "SECRET", "frag"] {
        assert!(!line.contains(leaked), "{leaked} leaked into: {line}");
    }

    let unparsable = burst_line("not a url", &Ok(None), PublicFetch::Unreachable, None, PublishVerdictState::Offline);
    assert!(unparsable.contains("host=? "), "{unparsable}");
}

/// The bug that deleted the byte comparison, pinned as a test.
/// The first body is a moss page as a CDN hands it back: the shell moss
/// rendered plus an injected challenge-platform script the origin never
/// wrote. Hashing that could never match the sealed manifest, so a fully
/// live site was told its previous version was still showing. Recognition
/// is what the fetch can honestly answer, and the other two bodies are the
/// cases it must still refuse — a 2xx from something that is not this site,
/// and a moss page served under an error status.
#[tokio::test]
async fn fetch_home_page_reaches_a_moss_page_a_cdn_rewrote_and_nothing_else() {
    let moss_page = b"<!DOCTYPE html>\n<html data-moss-html-version=\"1\" lang=\"en\">\
<head><title>Home</title></head><body><p>Hello</p>\
<script>window.__CF$cv$params={r:'x',t:'y'};\
var a=document.createElement('script');\
a.src='/cdn-cgi/challenge-platform/scripts/jsd/main.js';\
document.getElementsByTagName('head')[0].appendChild(a);</script></body></html>";
    let not_our_site: &[u8] = b"<html><body>This domain is parked.</body></html>";

    let addr = serve_sequence(vec![
        http_response("HTTP/1.1 200 OK", moss_page),
        http_response("HTTP/1.1 200 OK", not_our_site),
        http_response("HTTP/1.1 503 Service Unavailable", moss_page),
    ])
    .await;

    let (rewritten, code) = fetch_home_page(&clients(), &format!("http://{addr}/")).await;
    assert_eq!(rewritten, PublicFetch::Reachable, "a CDN's injected script is still our page");
    assert_eq!(code.as_deref(), Some("200"));

    let (stranger, _) = fetch_home_page(&clients(), &format!("http://{addr}/")).await;
    assert_eq!(stranger, PublicFetch::Unreachable, "a 200 from someone else is not this site");

    let (errored, code) = fetch_home_page(&clients(), &format!("http://{addr}/")).await;
    assert_eq!(errored, PublicFetch::Unreachable, "a non-2xx answer reaches nothing");
    assert_eq!(code.as_deref(), Some("503"));
}

#[tokio::test]
async fn fetch_home_page_is_unreachable_on_connection_refused() {
    // Bind to get a free local port, then drop the listener before connecting
    // — the port is guaranteed to still be refusing at that address.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let (outcome, http_code) = fetch_home_page(&clients(), &format!("http://{addr}/")).await;

    assert_eq!(outcome, PublicFetch::Unreachable);
    assert_eq!(http_code, None);
}

// ── the per-page-row verification burst ────────────────────────────────────

#[test]
fn page_url_joins_base_and_path_tolerating_either_slash_style() {
    assert_eq!(page_url("https://a.mosspub.com", "about/team"), "https://a.mosspub.com/about/team");
    assert_eq!(page_url("https://a.mosspub.com/", "/about/team"), "https://a.mosspub.com/about/team");
}

/// One raw HTTP/1.1 response, `Connection: close` so `serve_sequence`'s
/// listener always sees exactly one request per accepted connection —
/// same contract `moss_build::deploy::push::tests::mock_seta_sequence`
/// enforces, adapted here for plain (non-JSON-envelope) GET responses a
/// page-row probe expects.
fn http_response(status_line: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("{status_line}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len())
        .into_bytes();
    out.extend_from_slice(body);
    out
}

/// One empty-bodied redirect — the answer a host gives when it turned a
/// rename into a server-side redirect instead of serving moss's own stub.
fn redirect_response(status_line: &str, location: &str) -> Vec<u8> {
    format!("{status_line}\r\nConnection: close\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n")
        .into_bytes()
}

/// Answers `responses.len()` sequential GET requests, one per connection, in
/// order — `verify_page_rows`'s own loop awaits its probes one at a time, so
/// a blind canned-response-per-connection listener is enough; there is no
/// request body to drain, since a GET carries none. Owned `Vec<u8>`
/// responses (not `mock_seta_sequence`'s `&'static [u8]`) because a Moved
/// row's expected body is generated at test-run time, not a literal.
async fn serve_sequence(responses: Vec<Vec<u8>>) -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        for resp in responses {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf).await; // discard the request line/headers
            let _ = stream.write_all(&resp).await;
            let _ = stream.shutdown().await;
        }
    });
    addr
}

fn added_record(path: &str) -> PageChangeRecord {
    PageChangeRecord { kind: PageChangeKind::Added, path: path.to_string(), title: "New post".to_string(), old_path: None }
}
fn moved_record(new_path: &str, old_path: &str) -> PageChangeRecord {
    PageChangeRecord {
        kind: PageChangeKind::Moved,
        path: new_path.to_string(),
        title: "About".to_string(),
        old_path: Some(old_path.to_string()),
    }
}
fn removed_record(path: &str) -> PageChangeRecord {
    PageChangeRecord { kind: PageChangeKind::Removed, path: path.to_string(), title: "Gone".to_string(), old_path: None }
}

/// The row's own test: `verify_page_rows` probes exactly the three kinds
/// against a mock server sequence (extends `mock_seta_sequence`'s pattern —
/// `serve_sequence` above), judging each by what its own kind promises
/// (reachability, never bytes). The added row's body is deliberately not a moss page: an
/// added row's promise is that its URL answers, and what the origin serves
/// there is the control probe's business. The removed page's mock
/// deliberately answers 200, not 404 — "the old page is still served" is
/// real, observable non-ok — which is what the ablation below targets.
///
/// Ablation: replace this function's per-kind `match` with an unconditional
/// `true` and rerun — the removed-page assertion (`!removed.ok`) goes red
/// while added/moved still report `ok: true`, since the mock genuinely never
/// answers 404 for it.
#[tokio::test]
async fn verify_page_rows_judges_each_kind_by_its_own_promise() {
    let removed_body: &[u8] = b"<html>Still here</html>"; // NOT a 404 — the removed row must read this as not-ok

    let addr = serve_sequence(vec![
        http_response("HTTP/1.1 200 OK", b"anything at all"),
        redirect_response("HTTP/1.1 301 Moved Permanently", "/about/team/"),
        http_response("HTTP/1.1 200 OK", removed_body),
    ])
    .await;
    let base = format!("http://{addr}");

    let summary = PageChangeSummary {
        pages_added: 1,
        pages_moved: 1,
        pages_removed: 1,
        pages_updated: 0,
        records: vec![
            added_record("new-post"),
            moved_record("about/team", "team"),
            removed_record("call-for-papers"),
        ],
        removed_addresses: vec![],
    };

    let verdicts = verify_page_rows(&clients(), &base, &summary, NO_WAIT).await;

    assert_eq!(verdicts.len(), 3);
    let added = verdicts.iter().find(|v| v.kind == PublishReceiptPageKind::Added).unwrap();
    let moved = verdicts.iter().find(|v| v.kind == PublishReceiptPageKind::Moved).unwrap();
    let removed = verdicts.iter().find(|v| v.kind == PublishReceiptPageKind::Removed).unwrap();
    assert!(added.ok, "the new url answered");
    assert_eq!(added.path, "new-post");
    assert!(moved.ok, "old url redirects to the new path");
    assert_eq!(moved.path, "about/team", "the row's own path is the NEW url, not the one fetched");
    assert!(!removed.ok, "old url still answers 200, not 404 — not yet actually gone");
    assert_eq!(removed.path, "call-for-papers");
}

/// Removed addresses are probed like a removed page (only a 404 confirms) and
/// share the page rows' cap: with two page rows there is room for one address.
///
/// Ablation: drop the `take(room)` and the third address is probed too, so
/// `verdicts.len()` is 4 and the mock answers the wrong request.
#[tokio::test]
async fn removed_addresses_are_probed_for_a_404_within_the_shared_cap() {
    let addr = serve_sequence(vec![
        http_response("HTTP/1.1 200 OK", b"home"),
        http_response("HTTP/1.1 200 OK", b"home"),
        http_response("HTTP/1.1 404 Not Found", b"nope"),
    ])
    .await;
    let base = format!("http://{addr}");
    let address = |path: &str| moss_build::deploy::change_record::RemovedAddressRecord {
        path: path.to_string(),
        reason: moss_build::build::manifest::change_set::RemovalReason::Unexplained,
        moved_to: None,
    };
    let summary = PageChangeSummary {
        pages_added: 2,
        records: vec![added_record("a"), added_record("b")],
        removed_addresses: vec![address("/feed.xml"), address("/atom.xml")],
        ..PageChangeSummary::default()
    };

    let verdicts = verify_page_rows(&clients(), &base, &summary, NO_WAIT).await;

    assert_eq!(verdicts.len(), 3, "two page rows leave room for one address");
    assert_eq!(verdicts[2].kind, PublishReceiptPageKind::Removed);
    assert_eq!(verdicts[2].path, "/feed.xml");
    assert!(verdicts[2].ok, "a 404 confirms the address is gone");
}

/// A listener that answers each accepted connection with the next canned
/// response (the last one repeats) and counts the requests it served.
async fn serve_counting(responses: Vec<Vec<u8>>) -> (std::net::SocketAddr, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let count = std::sync::Arc::new(AtomicUsize::new(0));
    let served = count.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            let n = served.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf).await;
            let _ = stream.write_all(&responses[n.min(responses.len() - 1)]).await;
            let _ = stream.shutdown().await;
        }
    });
    (addr, count)
}

fn one_removed(path: &str) -> PageChangeSummary {
    PageChangeSummary {
        pages_removed: 1,
        records: vec![removed_record(path)],
        ..PageChangeSummary::default()
    }
}

/// A removed row that still answers right after the publish is probed once
/// more before it settles: the host purges its cache a moment late.
///
/// Ablation: delete the retry block in `verify_page_rows` and the first
/// test goes red (the row ends not ok after a 200 then 404).
#[tokio::test]
async fn a_removed_row_still_served_once_is_rechecked_and_ends_confirmed() {
    let (addr, count) = serve_counting(vec![
        http_response("HTTP/1.1 200 OK", b"cached"),
        http_response("HTTP/1.1 404 Not Found", b"gone"),
    ])
    .await;
    let verdicts = verify_page_rows(&clients(), &format!("http://{addr}"), &one_removed("old"), NO_WAIT).await;
    assert!(verdicts[0].ok);
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_removed_row_still_served_twice_ends_attention() {
    let (addr, count) = serve_counting(vec![http_response("HTTP/1.1 200 OK", b"still here")]).await;
    let verdicts = verify_page_rows(&clients(), &format!("http://{addr}"), &one_removed("old"), NO_WAIT).await;
    assert!(!verdicts[0].ok);
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_removed_row_that_is_gone_at_once_is_not_probed_again() {
    let (addr, count) = serve_counting(vec![http_response("HTTP/1.1 404 Not Found", b"gone")]).await;
    let verdicts = verify_page_rows(&clients(), &format!("http://{addr}"), &one_removed("old"), NO_WAIT).await;
    assert!(verdicts[0].ok);
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// The same rule for a removed address.
#[tokio::test]
async fn a_removed_address_is_rechecked_like_a_removed_page() {
    let (addr, count) = serve_counting(vec![
        http_response("HTTP/1.1 200 OK", b"cached"),
        http_response("HTTP/1.1 404 Not Found", b"gone"),
    ])
    .await;
    let summary = PageChangeSummary {
        removed_addresses: vec![moss_build::deploy::change_record::RemovedAddressRecord {
            path: "/feed.xml".to_string(),
            reason: moss_build::build::manifest::change_set::RemovalReason::Unexplained,
            moved_to: None,
        }],
        ..PageChangeSummary::default()
    };
    let verdicts = verify_page_rows(&clients(), &format!("http://{addr}"), &summary, NO_WAIT).await;
    assert!(verdicts[0].ok);
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
}

/// The directions the burst test above can only show once each. A Moved row
/// accepts either shape of "the old url still leads somewhere" — moss's own
/// stub served at 200, or a real redirect — and must refuse a redirect that
/// points somewhere else, which is what a host's catch-all rule looks like.
/// A Removed row is confirmed only by an actual 404.
#[tokio::test]
async fn a_moved_row_accepts_stub_or_redirect_and_a_removed_row_needs_a_404() {
    let addr = serve_sequence(vec![
        http_response("HTTP/1.1 200 OK", b"<meta http-equiv=\"refresh\" content=\"0; url=/about/team\">"),
        redirect_response("HTTP/1.1 302 Found", "https://example.test/somewhere-else"),
        http_response("HTTP/1.1 404 Not Found", b""),
    ])
    .await;
    let url = format!("http://{addr}/team");

    assert!(fetch_leads_to(&clients(), &url, "about/team").await, "moss's own stub, served at 200");
    assert!(!fetch_leads_to(&clients(), &url, "about/team").await, "a redirect to some other page is not this move");
    assert_eq!(
        fetch_status(&clients(), &url).await,
        Some(reqwest::StatusCode::NOT_FOUND),
        "a removed row's own promise: the old url is gone",
    );
}

// ── folder-open resume (the "a hosted verdict cannot survive a folder
// reopen" defect) ───────────────────────────────────────────────────────
//
// `resume_moss_verification` itself needs a live `tauri::AppHandle` and a
// live network the same way `run_moss_verification_burst` does, so it stays
// untestable directly per this module's own rule above. `moss_resume_inputs`
// is the decision behind it, carved out the same way `fold_control_probe`
// was — and it is the part that was simply ABSENT before this fix:
// `resume_publish_verification` had no branch that ever looked at a
// moss-hosted folder at all, so reopening one always left the receipt with
// nothing to say, no matter how many times moss had published there.

use super::moss_resume_inputs;
use crate::domain::types::DomainDeploymentConfig;

fn moss_config(site_id: Option<&str>, generation_id: Option<&str>) -> DomainDeploymentConfig {
    DomainDeploymentConfig {
        deploy_method: Some("moss".to_string()),
        site_id: site_id.map(str::to_string),
        last_deployed_generation_id: generation_id.map(str::to_string),
        ..Default::default()
    }
}

/// The resume decision fires only for a moss-hosted folder that has actually
/// published at least once: reopen a folder whose last publish
/// succeeded, and the app should be able to say so again.
///
/// Ablation: change the `deploy_method` guard's `Some("moss")` to
/// `Some("literally-anything")` (or delete the guard) and rerun — the
/// "not moss hosting" and "no deploy method configured yet" cases below both
/// go red, because before this fix nothing ever gated on the deploy method
/// at all: `resume_publish_verification` had no moss branch, so a moss
/// folder's reopen silently verified nothing, forever.
#[test]
fn moss_resume_inputs_fires_only_for_a_published_moss_site() {
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(
        moss_resume_inputs(folder.path(), &DomainDeploymentConfig::default()),
        None,
        "no deploy method configured yet — nothing to resume"
    );

    let onionpress = DomainDeploymentConfig {
        deploy_method: Some("onionpress".to_string()),
        site_id: Some("her-blog".to_string()),
        last_deployed_generation_id: Some("gen1".to_string()),
        ..Default::default()
    };
    assert_eq!(moss_resume_inputs(folder.path(), &onionpress), None, "not moss hosting — OnionPress has its own resume path");

    assert_eq!(
        moss_resume_inputs(folder.path(), &moss_config(None, Some("gen1"))),
        None,
        "moss hosting chosen but no site registered yet — nothing to ask the origin about"
    );

    assert_eq!(
        moss_resume_inputs(folder.path(), &moss_config(Some("her-blog"), None)),
        None,
        "registered but never published — there is no generation to verify"
    );

    assert_eq!(
        moss_resume_inputs(folder.path(), &moss_config(Some("her-blog"), Some("gen1"))),
        Some(("her-blog".to_string(), "gen1".to_string())),
        "a moss-hosted, previously-published folder is exactly the reopen case this fixes"
    );
}

/// Beside a draft the server's id for a publish is not the sealed build's, and
/// asking about the build reports a live site as serving an older one.
#[test]
fn a_reopened_folder_asks_the_server_by_the_id_the_server_gave() {
    let folder = tempfile::tempdir().unwrap();
    let record = PublishedSnapshot {
        generation_id: "sealed-with-draft".into(),
        server_generation_id: Some("as-sent".into()),
        target: "moss:her-blog".into(),
        published_at: "2026-11-01T00:00:00Z".into(),
        ..Default::default()
    };
    moss_build::build::manifest::published_record::save(&moss_build::moss_paths::MossPaths::new(folder.path()), &record).unwrap();

    assert_eq!(
        moss_resume_inputs(folder.path(), &moss_config(Some("her-blog"), Some("sealed-with-draft"))),
        Some(("her-blog".to_string(), "as-sent".to_string())),
    );
}

thread_local! {
    static STAGES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The upload loop reports its stage once per file; the stream gets one line
/// each time the stage changes, and the window still gets every event.
#[test]
fn a_publish_streams_each_stage_once() {
    use moss_build::deploy::progress::{DeployProgress, DeploySink, DeployStage};
    struct Counted(std::sync::atomic::AtomicUsize);
    impl DeploySink for Counted {
        fn deploy_progress(&self, _: DeployProgress) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let sink = super::StagedSink::new(Counted(Default::default()), |line| STAGES.with(|s| s.borrow_mut().push(line.as_str().to_string())));
    sink.stage(DeployStage::Preparing, 0, 0, "Preparing to publish...");
    for file in 1..=3 {
        sink.stage(DeployStage::Uploading, file, 3, "posts/tide.md");
    }
    sink.stage(DeployStage::Complete, 0, 0, "");
    assert_eq!(sink.inner.0.load(std::sync::atomic::Ordering::Relaxed), 5);
    assert_eq!(
        STAGES.with(|s| s.take()),
        ["publish.stage stage=preparing total=0", "publish.stage stage=uploading total=3", "publish.stage stage=complete total=0"]
    );
}

#[tokio::test]
async fn an_edit_after_a_publish_marks_the_empty_set_stale_without_new_counts() {
    let folder = tempfile::tempdir().unwrap();
    let live = sealed(&[("a.md", "a.html", "h1", b"one")]);
    let edited = sealed(&[("a.md", "a.html", "h2", b"two")]);
    let state = state_with(folder.path(), Some(live)).await;
    let empty = crate::build::manifest::change_set::ChangeSet { classified: true, ..Default::default() };
    state.extension::<DesktopFolderState>().apply_change_set(Some(empty)).await;
    assert!(state.extension::<DesktopFolderState>().change_set().await.is_empty(), "premise: nothing to publish");

    let pushed = state.extension::<DesktopFolderState>().mark_change_set_pending(edited.generation_id()).await.expect("a differing seal is pushed");

    assert!(pushed.pending);
    assert!(!state.extension::<DesktopFolderState>().change_set().await.is_empty());
    assert_eq!(state.extension::<DesktopFolderState>().change_set().await.edited, 0, "no counts are written at seal");
    let landed = crate::build::manifest::change_set::ChangeSet { classified: true, edited: 1, ..Default::default() };
    state.extension::<DesktopFolderState>().apply_change_set(Some(landed)).await;
    assert!(!state.extension::<DesktopFolderState>().change_set().await.pending, "the tail's set replaces the mark");
}

#[tokio::test]
async fn a_seal_of_the_adopted_generation_leaves_the_empty_set_standing() {
    let folder = tempfile::tempdir().unwrap();
    let live = sealed(&[("a.md", "a.html", "h1", b"one")]);
    let same = live.generation_id().to_string();
    let state = state_with(folder.path(), Some(live)).await;
    let empty = crate::build::manifest::change_set::ChangeSet { classified: true, ..Default::default() };
    state.extension::<DesktopFolderState>().apply_change_set(Some(empty)).await;

    assert!(state.extension::<DesktopFolderState>().mark_change_set_pending(&same).await.is_none());
    assert!(state.extension::<DesktopFolderState>().change_set().await.is_empty());
}

// ── Changed pages are current on the public address ─────────────────────

/// A folder whose last publish to `moss:site-1` served `about` at `/about/`.
fn folder_that_published(about: &[u8]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let output = "about/index.html".to_string();
    let hash = moss_build::build::assets::paths::compute_binary_hash(about);
    let record = PublishedSnapshot {
        target: "moss:site-1".into(),
        files: [(output.clone(), format!("100644:{hash}"))].into(),
        unconfirmed_pages: [output].into(),
        ..Default::default()
    };
    published_record::save(&MossPaths::new(tmp.path()), &record).unwrap();
    tmp
}

/// The verdict when the home page is current and `/about/` gets `answers`.
async fn verdict_when_the_edge_answers(published: &[u8], mut answers: Vec<Vec<u8>>) -> PublishVerdictState {
    let folder = folder_that_published(published);
    let owed = moss_build::deploy::public_pages::unconfirmed_pages(folder.path(), "site-1");
    assert_eq!(owed.iter().map(|p| p.address.as_str()).collect::<Vec<_>>(), ["/about/"]);
    answers.insert(0, http_response("HTTP/1.1 200 OK", b"<html data-moss-html-version=\"1\">Home</html>"));
    let home = format!("http://{}/", serve_sequence(answers).await);
    super::look_at_public_site(&home, ControlProbe::ServingNewGeneration, &PageChangeSummary::default(), &owed, NO_WAIT).await.state
}

/// The reported case: `/about/` was edited and published, the server holds
/// the new version and the home page answers, and the edge still hands out
/// the old `/about/`.
#[tokio::test]
async fn an_edited_page_the_edge_still_serves_old_is_not_live() {
    let (old, new) = (b"<html>About, before</html>".as_slice(), b"<html>About, edited</html>".as_slice());
    let ok = |body| http_response("HTTP/1.1 200 OK", body);

    assert_eq!(verdict_when_the_edge_answers(new, vec![ok(old), ok(old)]).await, PublishVerdictState::Outdated);
    assert_eq!(verdict_when_the_edge_answers(new, vec![ok(new)]).await, PublishVerdictState::Live);
    assert_eq!(
        verdict_when_the_edge_answers(new, vec![ok(old), ok(new)]).await,
        PublishVerdictState::Live,
        "a copy replaced by the second look is current"
    );
    assert_eq!(
        verdict_when_the_edge_answers(new, vec![http_response("HTTP/1.1 404 Not Found", old); 2]).await,
        PublishVerdictState::Outdated,
        "a cached 404 is not the new version either"
    );
    assert_eq!(
        verdict_when_the_edge_answers(new, vec![http_response("HTTP/1.1 503 Service Unavailable", old); 2]).await,
        PublishVerdictState::UnreachableHere,
        "a server error says nothing about the version"
    );
}
