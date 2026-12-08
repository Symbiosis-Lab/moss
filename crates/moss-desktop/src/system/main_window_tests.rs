use super::*;
#[test]
fn classify_table() {
    assert_eq!(classify(false, false, false), MainWindowState::Absent);
    assert_eq!(classify(false, true, false), MainWindowState::Absent);
    assert_eq!(classify(false, false, true), MainWindowState::Absent);
    assert_eq!(classify(true, true, false), MainWindowState::Interactive);
    assert_eq!(classify(true, false, false), MainWindowState::Dormant);
}

#[test]
fn a_live_preview_outranks_the_panel() {
    // The panel is pre-warmed beside a live preview in an ordinary split
    // session, so its presence there means "split view", not "document".
    assert_eq!(classify(true, true, true), MainWindowState::Interactive);
}

#[test]
fn panel_without_preview_is_a_document_not_a_dormant_shell() {
    // The document state. Without it, a document window classifies as
    // Dormant, which `plan_open` maps to MountFreshPreview — so the next
    // folder open would have torn the document window down and rebuilt it
    // as a site window.
    assert_eq!(classify(true, false, true), MainWindowState::Document);
}

#[test]
fn dormant_shell_has_no_panel() {
    // Tripwire for the invariant the Document/Dormant split rests on: the
    // WorkspaceClose teardown closes `preview` AND `action-panel` together
    // (shutdown.rs). If it ever stops closing the panel, a post-close shell
    // would classify as Document and the tray would surface a dead editor
    // instead of the launcher.
    let post_close = classify(true, false, false);
    assert_eq!(post_close, MainWindowState::Dormant);
    assert!(!post_close.has_content());
}

#[test]
fn has_content_is_true_for_both_content_states() {
    assert!(MainWindowState::Interactive.has_content());
    assert!(MainWindowState::Document.has_content());
    assert!(!MainWindowState::Dormant.has_content());
    assert!(!MainWindowState::Absent.has_content());
}

#[test]
fn only_an_empty_shell_opens_its_window_first() {
    assert!(MainWindowState::Absent.opens_window_first());
    assert!(MainWindowState::Dormant.opens_window_first());
    assert!(!MainWindowState::Interactive.opens_window_first());
    assert!(!MainWindowState::Document.opens_window_first());
}
