use super::*;
use crate::system::nested_site_guard::{wire, GuardDecision};
use moss_build::nested_roots::{NestedRootInfo, NestedRootsReport, RootClass};

fn report(nested: &[&str]) -> NestedRootsReport {
    NestedRootsReport {
        root: "/scan".to_string(),
        root_class: RootClass::Normal,
        nested: nested
            .iter()
            .map(|rel| NestedRootInfo {
                rel_path: rel.to_string(),
                abs_path: format!("/scan/{rel}"),
                name: rel.rsplit('/').next().unwrap().to_string(),
                published: Some(false),
                site_id: None,
                data_in: None,
            })
            .collect(),
        truncated: false,
        dirs_visited: 7,
        moss_copies: Vec::new(),
        root_listing_complete: true,
    }
}

fn open_nested(abs: &str) -> wire::GuardDecision {
    wire::GuardDecision::OpenNested { abs_path: abs.to_string() }
}

// ---- unowned: the backend re-checks the policy ----

#[test]
fn unowned_open_nested_passes_for_a_reported_site() {
    let r = report(&["a/blog", "b/notes"]);
    assert_eq!(
        map_unowned_decision(open_nested("/scan/b/notes"), &r),
        GuardDecision::OpenNested { path: "/scan/b/notes".to_string(), unasked: false },
    );
}

#[test]
fn unowned_open_nested_with_a_path_the_report_never_named_is_cancel() {
    let r = report(&["a/blog"]);
    assert_eq!(
        map_unowned_decision(open_nested("/elsewhere/site"), &r),
        GuardDecision::Cancel,
    );
}

#[test]
fn unowned_open_here_is_never_granted() {
    let r = report(&["a/blog"]);
    assert_eq!(map_unowned_decision(wire::GuardDecision::OpenHere, &r), GuardDecision::Cancel);
}

#[test]
fn unowned_cancel_is_cancel() {
    let r = report(&["a/blog"]);
    assert_eq!(
        map_unowned_decision(wire::GuardDecision::Cancel, &r),
        GuardDecision::Cancel,
    );
}

// ---- owned: which side wins decides which side is un-vaulted ----

#[test]
fn owned_open_nested_names_the_winning_site() {
    let r = report(&["a/blog", "b/notes"]);
    assert_eq!(
        map_owned_decision(open_nested("/scan/a/blog"), &r),
        OwnedResolution::OpenNested("/scan/a/blog".to_string()),
    );
}

#[test]
fn owned_open_here_keeps_the_outer_root() {
    let r = report(&["a/blog"]);
    assert_eq!(
        map_owned_decision(wire::GuardDecision::OpenHere, &r),
        OwnedResolution::KeepOuter,
    );
}

#[test]
fn owned_unknown_path_cannot_aim_the_unvault() {
    let r = report(&["a/blog"]);
    assert_eq!(
        map_owned_decision(open_nested("/scan/a/blog-evil-twin"), &r),
        OwnedResolution::Cancel,
    );
}

#[test]
fn owned_cancel_is_cancel() {
    let r = report(&["a/blog"]);
    assert_eq!(
        map_owned_decision(wire::GuardDecision::Cancel, &r),
        OwnedResolution::Cancel,
    );
}
