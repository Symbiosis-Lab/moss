//! Source test: what every publish path owes once it has landed — the record
//! written AFTER the landing and never before.
//!
//! moss publishes two ways: `moss_build::deploy::push::push_site_inner_impl`
//! (moss hosting) and
//! `moss_build::deploy::plugin_push::run_plugin_deploy_inner` (a deploy plugin
//! — how an OnionPress publish reaches the network). Both bodies live in
//! moss-build; what is scanned here is the app's side of each — the publish
//! guard and that the app enters the shared driver instead
//! of keeping a copy. Each path has its own "it landed" moment, and each must
//! record only after its own. The plugin path also has to hold the same
//! publish guard, or a save mid-publish rebuilds underneath the upload.
//!
//! ## The invariant
//!
//! A target's record under `.moss/deploy/records/` is the only thing the next
//! publish to it can diff against to say "3 edited, 1 added" instead of a flat
//! file count. It must describe a publish that actually landed.
//!
//! Write it before `commit_sync` — or on a path where the commit failed — and
//! the record claims work is live that never shipped. The next change set then
//! classifies those pages as already-published and reports **nothing to
//! publish** while real changes sit unshipped. That is the one direction of
//! wrongness the author cannot correct from the UI: an over-report invites a
//! harmless re-publish, an under-report invites doing nothing.
//!
//! ## Why a source scan and not a behavioural test
//!
//! Nothing exercises `push_site_inner_impl` end to end. Reaching the commit
//! needs a seta server that answers `sync_manifest` and `commit_sync`, plus a
//! signing identity and a materialized generation on disk; `deploy_tests.rs`
//! has no commit test for exactly that reason, and building a mock server for
//! one ordering constraint is not proportionate.
//!
//! Meanwhile `published_record::save` has its own unit tests that stay green no
//! matter where in the function it is called from — the ordering is invisible
//! to every test that exists. Same shape, and same reasoning, as
//! `deploy_announce_invariant_test.rs`.
//!
//! Retire this if a real commit-path harness ever appears.

use std::path::Path;

/// Extract the body of `fn <name>` from Rust source by brace matching.
fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
    let sig = format!("fn {name}(");
    let start = src.find(&sig).unwrap_or_else(|| {
        panic!("`fn {name}` not found — was it renamed? Update this invariant.")
    });
    let open = src[start..].find('{').unwrap_or_else(|| panic!("no body brace for `fn {name}`"))
        + start;
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    for i in open..bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &src[open..=i];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces in `fn {name}`");
}

// `last_published_record_is_saved_after_the_commit` and
// `the_plugin_path_records_after_the_plugin_reported_success` moved verbatim
// to crates/moss-build/tests/it/publish_record_ordering_test.rs — each read
// wholly this crate's own source (push.rs, plugin_push.rs).

/// The app enters the shared driver and keeps no copy of it.
///
/// A second copy here could drift in the directory it enumerates or in a domain
/// call behind `DeployPorts`'s back, and no other test would see it; the absence of `execute_deploy` in this
/// function is what says there is only one.
#[test]
fn the_app_publishes_through_the_shared_plugin_driver() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/preview/commands.rs");
    let src =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let body = fn_body(&src, "deploy_site_body");

    assert!(
        body.contains("run_plugin_deploy_inner("),
        "`deploy_site_body` must publish through `plugin_push::run_plugin_deploy_inner`. What is \
         left in this function is the preamble only a long-lived process has — the detached \
         scope, the Tor pre-flight, the in-flight drain, `rebuild_if_stale`, and the seal read \
         out of `AppState`."
    );
    assert!(
        !body.contains("execute_deploy("),
        "`deploy_site_body` calls `execute_deploy` again, so the app has grown a second copy of \
         the plugin publish. The first one drifted from the shared body in two places before \
         anyone noticed; add to the shared driver instead."
    );
}

/// `deploy/landed.rs` itself is checked by
/// crates/moss-build/tests/it/publish_record_ordering_test.rs; this guards the
/// recompute side: `AppState` all the
/// way down, reached by both publish paths through `DeployPorts::after_landing`.
#[test]
fn the_app_seam_drops_the_change_set_after_landing() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(std::path::Path::parent).unwrap();
    let app_half = std::fs::read_to_string(root.join("crates/moss-desktop/src/deploy/app_seam.rs")).unwrap();

    assert!(
        app_half.contains("clear_change_set"),
        "`deploy::app_seam::recompute_after_landing` must also drop the pre-publish change \
         set, or the button keeps offering work that is already live."
    );
}

/// The frontend recognises the guard's refusal by its text, because a refusal
/// arrives as an ordinary `Err` and looks exactly like a failed deploy
/// otherwise. If the two strings drift, a second publish click repaints the
/// RUNNING publish as failed while it is still uploading.
///
/// Reads the constant through moss-build's compiled API rather than grepping
/// `freeze.rs`'s source text — `PUBLISH_IN_PROGRESS_MSG` is already `pub`, so
/// this needs no source-text extraction, and stays correct across a rename
/// that the compiler would catch anyway.
#[test]
fn deploy_site_message_matches_the_frontend() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(std::path::Path::parent).unwrap();
    let msg = moss_build::deploy::freeze::PUBLISH_IN_PROGRESS_MSG;
    let ts =
        std::fs::read_to_string(root.join("apps/desktop/app/workflows/deploy/deploy-handler.ts"))
            .unwrap();

    assert!(
        ts.contains(msg),
        "deploy-handler.ts must carry the guard's refusal text verbatim so it can tell a refusal \
         apart from a failure. Rust says {msg:?}; update the copy in deploy-handler.ts to match."
    );
}

/// A plugin publish freezes the build like any other publish.
///
/// Source-scanned for the same reason as the record ordering: reaching
/// `deploy_site` end to end needs a plugin engine, a built generation and a
/// live `AppHandle`. The guard's own behaviour is covered by
/// `deploy::freeze`'s `single_flight_tests`; what no test there can see is
/// whether this path takes it.
#[test]
fn the_plugin_path_publishes_under_the_publish_guard() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/preview/commands.rs");
    let src =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let body = fn_body(&src, "deploy_site");

    assert!(
        body.contains("with_publish_guard"),
        "`deploy_site` must run its body inside `freeze::with_publish_guard`. Without it a file \
         saved mid-publish triggers a rebuild that races the plugin reading the generation, and two \
         concurrent plugin deploys are not single-flighted — the exact pair of faults \
         fixed for moss hosting."
    );
}
