//! The publish gate: what it refuses, and — just as load-bearing — what it lets through.

use super::{refusal_text, refuse_publish};
use crate::build::types::{ReferenceOccurrence, PublishPreflightProjection, SourceRevision, SourceSpan};

/// The records are process-global, so every case keys on its own folder —
/// otherwise two tests running in parallel share one verdict.
fn record(folder: &str, generation: u64, missing_references: Vec<ReferenceOccurrence>) {
    crate::system::build_records::records().install_publish_preflight(
        folder,
        PublishPreflightProjection {
            build_generation: generation,
            missing_references,
            unresolved_inputs: Vec::new(),
            drafts_linked: Vec::new(),
            remote_pictures: Vec::new(), unlinked_folders: Vec::new(),
            members_files: Vec::new(),
        },
    );
}

fn missing(source: &str, reference: &str) -> ReferenceOccurrence {
    ReferenceOccurrence {
        source_path: source.into(),
        source_revision: SourceRevision::from_source("revision"),
        reference: reference.into(),
        source_span: SourceSpan { start_byte: 0, end_byte: 1, line: 1 },
    }
}

/// The refusal text is what a user reads, so it says what did not happen.
///
/// Not "publish failed" — publishing did not fail, it did not start. And no
/// mechanism vocabulary: no "unresolved reference", no "asset registry".
#[test]
fn the_refusal_names_the_outcome_not_the_mechanism() {
    let one = refusal_text(&[missing("about.md", "hero.jpg")]);
    assert!(one.starts_with("Nothing published — 1 file is missing"), "{one}");
    assert!(one.contains("broken file"), "{one}");
    assert!(one.contains("Fix these, then publish again"), "{one}");

    let many = refusal_text(&vec![missing("about.md", "hero.jpg"); 4]);
    assert!(many.contains("4 files are missing"), "{many}");

    for text in [&one, &many] {
        for jargon in ["reference", "registry", "resolve", "diagnostic", "asset", "image", "media"] {
            assert!(
                !text.to_lowercase().contains(jargon),
                "user-facing refusal leaks '{jargon}': {text}"
            );
        }
    }
}

/// A clean build publishes. An empty list is a real verdict, not a missing one.
#[test]
fn an_empty_list_does_not_block() {
    record("/empty-list", 1, Vec::new());
    assert!(refuse_publish("/empty-list").is_ok());
}

/// A folder nothing built in this process publishes too. Absent is not a
/// verdict — refusing there would block a publish over a fact nobody computed.
#[test]
fn no_build_in_this_process_does_not_block() {
    assert!(refuse_publish("/never-built").is_ok());
}

/// One broken reference is enough. This is the gate the whole change exists for.
#[test]
fn a_single_missing_file_blocks_the_publish() {
    record("/one-missing", 1, vec![missing("about.md", "hero.jpg")]);
    let err = refuse_publish("/one-missing").expect_err("a missing file must stop the publish");
    assert!(err.contains("1 file is missing"), "{err}");
}

/// A count alone sends the author hunting: each missing file is named with
/// the source file and line that asks for it, and a long list is cut.
#[test]
fn the_refusal_names_each_missing_file_with_its_source_line() {
    let mut second = missing("notes/trip.md", "map.pdf");
    second.source_span.line = 12;
    record("/named", 1, vec![missing("about.md", "hero.jpg"), second]);
    let err = refuse_publish("/named").expect_err("missing files must stop the publish");
    assert!(err.contains("  `about.md` line 1 names `hero.jpg`.\n"), "{err}");
    assert!(err.contains("  `notes/trip.md` line 12 names `map.pdf`.\n"), "{err}");

    let many: Vec<_> = (0..25).map(|i| missing("about.md", &format!("{i}.jpg"))).collect();
    let text = refusal_text(&many);
    assert!(text.contains("`19.jpg`") && !text.contains("`20.jpg`"), "{text}");
    assert!(text.contains("  and 5 more\n"), "{text}");
}

/// The gate is about authored files, not a particular HTML element: documents
/// can refer to a download or a video just as they can refer to a picture.
#[test]
fn missing_non_image_files_block_the_publish() {
    record(
        "/missing-non-images",
        1,
        vec![missing("guide.md", "handbook.pdf"), missing("about.md", "intro.mp4")],
    );
    let err = refuse_publish("/missing-non-images").expect_err("missing files must stop the publish");
    assert!(err.contains("2 files are missing"), "{err}");
    assert!(err.contains("broken file"), "{err}");
}

/// The verdict is per folder. Another site's broken files must not block this
/// one — the record outlives a folder switch.
#[test]
fn the_verdict_is_keyed_by_folder() {
    record("/keyed-other", 1, vec![missing("a.md", "x.png")]);
    record("/keyed-site", 1, Vec::new());
    assert!(refuse_publish("/keyed-site").is_ok());
    assert!(refuse_publish("/keyed-other").is_err());
}

/// Fixing the file unblocks the publish.
///
/// The single worst outcome available in this design is a stale verdict
/// blocking a publish for a file the author already fixed — there is no
/// override, so they would have no way out. The rebuild's write must replace,
/// never merge.
#[test]
fn a_rebuild_that_finds_nothing_clears_an_earlier_refusal() {
    record("/clears", 1, vec![missing("about.md", "hero.jpg")]);
    assert!(refuse_publish("/clears").is_err());

    record("/clears", 2, Vec::new());
    assert!(
        refuse_publish("/clears").is_ok(),
        "a clean rebuild must replace the previous verdict, not merge with it"
    );
}

fn draft_link(source: &str, reference: &str, draft: &str) -> crate::build::types::DraftLinkOccurrence {
    crate::build::types::DraftLinkOccurrence {
        source_path: source.into(),
        reference: reference.into(),
        draft_source: draft.into(),
        empty: false,
        line: Some(3),
    }
}

/// A draft is never published, so a published page linking to one would ship a
/// dead link. The refusal names each link and both ways out.
#[test]
fn a_published_page_linking_to_a_draft_blocks_the_publish() {
    crate::system::build_records::records().install_publish_preflight(
        "/links-a-draft",
        PublishPreflightProjection {
            build_generation: 1,
            missing_references: Vec::new(),
            unresolved_inputs: Vec::new(),
            drafts_linked: vec![draft_link("about/team.md", "/notes/wip/", "notes/wip.md")],
            remote_pictures: Vec::new(), unlinked_folders: Vec::new(),
            members_files: Vec::new(),
        },
    );
    let err = refuse_publish("/links-a-draft").expect_err("a link to a draft must stop the publish");
    assert!(err.starts_with("Nothing published — 1 link goes to a draft:"), "{err}");
    assert!(err.contains("`about/team.md` links to `/notes/wip/`, and `notes/wip.md` says `draft: true`."), "{err}");
    assert!(err.contains("Remove the link, or take `draft: true` off the page, then publish again."), "{err}");
}
