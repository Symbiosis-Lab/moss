//! A folder change retires the editor panel through `retire_folder_panels`,
//! which writes `DividerState`; the preview's visibility is derived from it by
//! `apply_preview_placement`: a full-width panel hides the `preview` webview,
//! which is the whole shell (titlebar included). Writing the divider without
//! re-placing, or mounting a preview while a document's full-width flag is
//! still set, leaves an empty window with only the traffic lights.
//!
//! Source-level, like `folder_session_replace_wiring_invariant_test.rs`: the
//! arms need a live `AppHandle`, which this repo deliberately does not mock.

use std::fs;
use std::path::PathBuf;

fn read_open_rs() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/system/utils/open.rs");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The source of one `MountPlan` arm, up to the next arm (or end of match).
fn arm<'a>(src: &'a str, name: &str, next: Option<&str>) -> &'a str {
    let start = src
        .find(&format!("crate::system::MountPlan::{name} =>"))
        .unwrap_or_else(|| panic!("open.rs has no `{name}` arm"));
    let rest = &src[start..];
    let end = next
        .map(|n| rest.find(&format!("crate::system::MountPlan::{n} =>")).expect("next arm"))
        .unwrap_or(rest.len());
    &rest[..end]
}

/// The body of `retire_folder_panels`, up to the next item.
fn retire_helper(src: &str) -> &str {
    let start = src
        .find("async fn retire_folder_panels(")
        .expect("open.rs has no `retire_folder_panels`");
    let rest = &src[start..];
    &rest[..rest.find("\n}\n").expect("end of retire_folder_panels")]
}

/// Ablate by deleting the `apply_preview_placement(app)` call in
/// `retire_folder_panels`.
#[test]
fn retiring_the_panel_re_places_the_preview() {
    let src = read_open_rs();
    let body = retire_helper(&src);
    let reset = body
        .find("set_full_width_and_visible(false, false)")
        .expect("retiring the panel resets the divider");
    assert!(
        body[reset..].contains("apply_preview_placement("),
        "retire_folder_panels resets DividerState but never re-places the preview: \
         a preview hidden by a full-width panel stays hidden"
    );
}

/// Ablate by deleting the `retire_folder_panels` call in either arm.
#[test]
fn every_folder_change_retires_the_panel() {
    let src = read_open_rs();
    let reuse = arm(&src, "ReuseLivePreview", Some("MountFreshPreview"));
    let switch = reuse.find("if !same_folder").expect("ReuseLivePreview handles a folder switch");
    assert!(
        reuse[switch..].contains("retire_folder_panels(app)"),
        "a folder switch keeps the old folder's editor panel"
    );
    let fresh = arm(&src, "MountFreshPreview", None);
    let mount = fresh.find("mount_preview(").expect("MountFreshPreview mounts a preview");
    let before_mount = &fresh[..mount];
    let guard = before_mount
        .find("MainWindowState::Document")
        .expect("MountFreshPreview must handle a document window before mounting");
    assert!(
        before_mount[guard..].contains("retire_folder_panels(app)"),
        "a site opened from document mode keeps the document's editor, rooted at \
         the document's folder, and its full-width flag hides the new preview"
    );
}

/// Ablate by deleting the `preview_page::on_load` call: the reloaded page
/// shows "Starting moss" for good.
#[test]
fn every_preview_load_reaches_the_owner_of_its_folder() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/system/utils/geometry.rs");
    let src = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let start = src.find("fn preview_page_load_layout(").expect("the preview's on_page_load");
    let body = &src[start..][..src[start..].find("\n}\n").expect("end of handler")];
    let before_finished = &body[..body.find("if payload.event()").expect("Finished branch")];
    assert!(
        before_finished.contains("preview_page::on_load("),
        "a preview document that loads is never given its folder"
    );
}
