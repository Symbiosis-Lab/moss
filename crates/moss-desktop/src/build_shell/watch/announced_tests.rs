use super::*;
use crate::types::events::FileChangeEvent;

fn pair(old: &str, new: &str) -> (String, String) {
    (old.to_string(), new.to_string())
}

/// What the engine sends when it shows a render that used `used`.
fn shown(used: Option<Vec<(String, String)>>) -> PipelineEvent {
    let mut event = FileChangeEvent::new();
    event.source_renames = used;
    PipelineEvent::FileChanged(event)
}

#[test]
fn a_held_pair_survives_a_build_that_did_not_use_it_and_leaves_after_the_one_that_did() {
    let tmp = tempfile::tempdir().unwrap();
    announce_renames(tmp.path(), vec![pair("a.md", "b.md"), pair("c.md", "d.md")]);
    let sink = forgetting(tmp.path(), crate::build::null_sink());

    // The first build scanned before the rename: the engine dropped the pair.
    assert_eq!(with_held(tmp.path(), &[]), vec![pair("a.md", "b.md"), pair("c.md", "d.md")]);
    sink.report(&shown(None));
    assert_eq!(with_held(tmp.path(), &[]).len(), 2, "a pair the engine did not use stays");

    // The next build showed b.md and named the pair.
    sink.report(&shown(Some(vec![pair("a.md", "b.md")])));
    assert_eq!(with_held(tmp.path(), &[]), vec![pair("c.md", "d.md")]);
}

#[test]
fn a_pair_the_request_carries_is_not_repeated_and_peeking_keeps_the_record() {
    let tmp = tempfile::tempdir().unwrap();
    announce_renames(tmp.path(), vec![pair("a.md", "b.md"), pair("c.md", "d.md")]);
    let merged = with_held(tmp.path(), &[pair("a.md", "b.md")]);
    assert_eq!(merged, vec![pair("a.md", "b.md"), pair("c.md", "d.md")]);
    assert_eq!(with_held(tmp.path(), &[]).len(), 2);
}

#[test]
fn a_withdrawn_pair_is_gone_and_a_forgotten_folder_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    announce_renames(tmp.path(), vec![pair("a.md", "b.md"), pair("c.md", "d.md")]);
    forget_renames(tmp.path(), &[pair("a.md", "b.md")]);
    assert_eq!(with_held(tmp.path(), &[]), vec![pair("c.md", "d.md")]);

    announce_renames(tmp.path(), vec![pair("e.md", "f.md")]);
    forget_folder(tmp.path());
    assert!(with_held(tmp.path(), &[]).is_empty());
}

#[test]
fn the_record_is_bounded_and_drops_the_oldest() {
    let tmp = tempfile::tempdir().unwrap();
    let pairs: Vec<_> = (0..MAX_PAIRS_PER_FOLDER + 5)
        .map(|i| pair(&format!("o{i}.md"), &format!("n{i}.md")))
        .collect();
    announce_renames(tmp.path(), pairs);
    let kept = with_held(tmp.path(), &[]);
    assert_eq!(kept.len(), MAX_PAIRS_PER_FOLDER);
    assert_eq!(kept[0], pair("o5.md", "n5.md"));
}
