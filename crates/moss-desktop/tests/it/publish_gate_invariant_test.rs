//! Sync test: every publish path asks the gates that refuse a publish.
//!
//! ## Why this exists
//!
//! `moss_build::deploy::refuse_publish` is what makes "a published site cannot
//! contain a broken image" true for callers that never ran the frontend's
//! check — the CLI, a plugin deploy, a call site added later. The frontend gate
//! running first in practice would hide a publish path that forgot to call it.
//!
//! No cheaper layer can see a MISSING call. The refusal itself is unit-tested
//! (`deploy`'s preflight gate tests), and a test that drives either publish command
//! end to end needs a Tauri app, a built site and a live plugin. So this is the
//! `output_write_invariant_test` shape: read the sources, and fail if a publish
//! entry point stops asking.
//!
//! ## What this does NOT catch
//!
//! Where a gate sits relative to the drain and the pre-publish rebuild — that
//! is a statement about one function's body, not about which calls a file
//! makes. The one ordering checked here is the pair on the plugin deploy path
//! (`must_precede`), where both gates live in the same file.
//!
//! Nor can it see the app's ordering: the missing-media gate is one call at the
//! top of `run_plugin_deploy_inner`, which both plugin routes enter, so the
//! app's preamble does not contain it and no single-file scan can place it
//! against the app's rebuild.

use std::path::Path;

/// Paths are relative to `crates/moss-desktop/`. The moss-hosted headless publish and
/// the plugin `must_precede` pair are checked by
/// crates/moss-build/tests/it/publish_gate_invariant_test.rs.
///
/// Each publish entry point, the call it must contain, what breaks without it,
/// and — where two gates share a file — the call it must come before.
struct Gate {
    path: &'static str,
    call: &'static str,
    consequence: &'static str,
    must_precede: Option<&'static str>,
}

const MISSING_MEDIA: &str = "deploy::refuse_publish(";
const PUBLISH_SETUP: &str = "publish_setup::refuse_publish(";
const BROKEN_IMAGE: &str = "a site with a broken image can be published from it. Restore the \
     call AFTER the in-flight drain and the pre-publish rebuild — earlier reads \
     a half-encoded site as a broken one";
const SETUP_MISSING: &str = "a publish with no credential stored now reaches the plugin, which \
     fails inside its own upload with the remote service's words instead of moss's. \
     Restore the call BEFORE the build — what the target declared is knowable at t=0";

/// One row per gate: the two are not the same check and do not sit at the same
/// moment, but "a publish path stopped asking" is one failure.
const GATES: &[Gate] = &[
    // moss-hosted publish (push_site → push_site_command_body).
    Gate {
        path: "src/deploy.rs",
        call: MISSING_MEDIA,
        consequence: BROKEN_IMAGE,
        must_precede: None,
    },
    // The setup gate's app path. It stays a call site of its own — unlike
    // missing media, it must precede the build, and the app builds in its
    // preamble. moss's own hosting has no deploy plugin, so it has no declared
    // credentials to be missing, which is why only the plugin routes ask this.
    // No `must_precede`: the call it would be ordered against lives in
    // another crate, and this scanner reads one file at a time.
    Gate {
        path: "src/preview/commands.rs",
        call: PUBLISH_SETUP,
        consequence: SETUP_MISSING,
        must_precede: None,
    },
];

#[test]
fn every_publish_path_asks_its_gates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for gate in GATES {
        let src = std::fs::read_to_string(root.join(gate.path))
            .unwrap_or_else(|e| panic!("publish path {} must be readable: {e}", gate.path));
        let at = src.find(gate.call).unwrap_or_else(|| {
            panic!(
                "{} is a publish entry point and no longer calls {} — {}. If this file \
                 stopped being a publish path, drop its row from GATES.",
                gate.path, gate.call, gate.consequence
            )
        });
        if let Some(later) = gate.must_precede {
            let later_at = src
                .find(later)
                .unwrap_or_else(|| panic!("{} no longer calls {later}", gate.path));
            assert!(
                at < later_at,
                "{} now asks {} after {later}, so a publish that was refusable at t=0 \
                 waits out the drain and the rebuild first",
                gate.path,
                gate.call
            );
        }
    }
}

/// The gate, driven for real — no Tauri app, no plugin, no live site.
///
/// A missing-media verdict held on `AppState` races the gate: the
/// headless arm of `HostStore::stash_missing` is an empty body, a `moss build`
/// computes the list and throws it away, and `refuse_publish` then answers "no
/// build of this folder" for every CLI and plugin publish — the gate this file
/// exists to protect was unreachable on those paths, not merely unasked, and
/// no source scan can see that because the *call* was there.
///
/// One process-global `BuildRecords` deleted the second arm, which is what
/// makes this test writable at all: `build_sync` runs the same pipeline with
/// `host_ports(None, …)`, and the verdict lands where the gate reads it.
/// Restore the app-only stash and the first assertion fails while the source
/// scan above still passes.
///
/// The distinction the first assertion turns on is the one `AppState`'s own
/// doc drew and nothing could test: `None` is "nothing built this folder",
/// `Some([])` is "built, nothing missing". Only the second is a verdict.
#[test]
fn a_headless_build_leaves_the_verdict_the_gate_reads() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/publish_gate");
    std::fs::create_dir_all(&base).expect("create temp base");
    let tmp = tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create vault dir");
    let vault = tmp.path();
    let folder = vault.to_string_lossy().to_string();

    std::fs::write(vault.join("index.md"), "---\ntitle: Home\n---\n\nHello.\n")
        .expect("write index.md");

    let records = moss_build::system::build_records::records();
    assert!(
        records.publish_preflight(&folder).is_none(),
        "nothing has built this folder yet, so there is no verdict to read"
    );

    moss::build_sync(&folder, false).expect("headless build");

    assert!(
        records.publish_preflight(&folder).is_some(),
        "a headless build must leave a verdict; None means the build's answer was \
         dropped, which is what the app-only stash did to every CLI publish"
    );
    assert!(
        moss_build::deploy::refuse_publish(&folder).is_ok(),
        "this site references nothing that is missing, so the gate must let it through"
    );

    // And the refusing half, over the same store the build just wrote to: a
    // non-empty verdict stops a publish with no app in the process.
    records.install_publish_preflight(
        &folder,
        moss_build::build::types::PublishPreflightProjection {
            build_generation: u64::MAX,
            unresolved_inputs: vec![],
            missing_references: vec![moss_build::build::types::ReferenceOccurrence {
                source_path: "post.md".into(),
                source_revision: moss_build::build::types::SourceRevision::from_source("![missing](nowhere.png)"),
                reference: "nowhere.png".into(),
                source_span: moss_build::build::types::SourceSpan {
                    start_byte: 11,
                    end_byte: 22,
                    line: 1,
                },
            }],
            drafts_linked: vec![],
            remote_pictures: vec![], unlinked_folders: Vec::new(),
            members_files: Vec::new(),
        },
    );
    assert!(
        moss_build::deploy::refuse_publish(&folder).is_err(),
        "a recorded missing reference must refuse a headless publish"
    );
}
