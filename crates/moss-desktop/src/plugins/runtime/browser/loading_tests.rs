use super::{Park, PanelLoad};

#[test]
fn open_without_url_waits_from_absent() {
    let mut s = PanelLoad::Absent;
    s.open_without_url();
    assert_eq!(s, PanelLoad::Loading { navigation: None });
    assert_eq!(s.navigation(), None);
}

#[test]
fn open_without_url_returns_a_shown_panel_to_waiting() {
    let mut s = PanelLoad::Shown { finished: true };
    s.open_without_url();
    assert_eq!(s, PanelLoad::Loading { navigation: None });
}

#[test]
fn begin_navigation_awaits_that_navigation() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    assert_eq!(s, PanelLoad::Loading { navigation: Some(1) });
    assert_eq!(s.navigation(), Some(1));
}

#[test]
fn finished_for_the_awaited_navigation_shows() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    assert!(s.reveal(1, true));
    assert_eq!(s, PanelLoad::Shown { finished: true });
}

#[test]
fn finished_for_a_stale_navigation_does_not_show() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    s.begin_navigation(2);
    assert!(!s.reveal(1, true));
    assert_eq!(s, PanelLoad::Loading { navigation: Some(2) });
}

#[test]
fn finished_without_an_awaited_navigation_does_not_show() {
    let mut s = PanelLoad::Absent;
    s.open_without_url();
    assert!(!s.reveal(1, true));
    assert_eq!(s, PanelLoad::Loading { navigation: None });
}

#[test]
fn finished_when_already_shown_does_not_show_again() {
    let mut s = PanelLoad::Shown { finished: true };
    assert!(!s.reveal(1, true));
    assert_eq!(s, PanelLoad::Shown { finished: true });
}

#[test]
fn deadline_for_the_awaited_navigation_shows() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    assert!(s.reveal(1, false));
    assert_eq!(s, PanelLoad::Shown { finished: false });
}

#[test]
fn deadline_for_a_superseded_navigation_does_not_show() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    s.begin_navigation(2);
    assert!(!s.reveal(1, false));
    assert_eq!(s, PanelLoad::Loading { navigation: Some(2) });
}

#[test]
fn deadline_without_a_url_does_not_show() {
    let mut s = PanelLoad::Absent;
    s.open_without_url();
    assert!(!s.reveal(1, false));
    assert_eq!(s, PanelLoad::Loading { navigation: None });
}

#[test]
fn deadline_after_finished_does_not_show_again() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    assert!(s.reveal(1, true));
    assert!(!s.reveal(1, false));
    assert_eq!(s, PanelLoad::Shown { finished: true });
}

#[test]
fn failed_hides_a_loading_panel() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    assert!(s.fail(false));
    assert_eq!(s, PanelLoad::Failed);
}

#[test]
fn failed_with_no_panel_changes_nothing() {
    let mut s = PanelLoad::Absent;
    assert!(!s.fail(false));
    assert_eq!(s, PanelLoad::Absent);
}

#[test]
fn finished_while_failed_does_not_show() {
    let mut s = PanelLoad::Failed;
    assert!(!s.reveal(1, true));
    assert_eq!(s, PanelLoad::Failed);
}

#[test]
fn deadline_while_failed_does_not_show() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    s.fail(false);
    assert!(!s.reveal(1, false));
    assert_eq!(s, PanelLoad::Failed);
}

#[test]
fn retry_then_finished_shows() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    s.fail(false);
    s.begin_navigation(2);
    assert_eq!(s, PanelLoad::Loading { navigation: Some(2) });
    assert!(s.reveal(2, true));
    assert_eq!(s, PanelLoad::Shown { finished: true });
}

#[test]
fn closed_returns_to_absent_from_any_state() {
    for mut s in [
        PanelLoad::Absent,
        PanelLoad::Loading { navigation: None },
        PanelLoad::Loading { navigation: Some(3) },
        PanelLoad::Shown { finished: true },
        PanelLoad::Shown { finished: false },
        PanelLoad::Failed,
    ] {
        s.closed();
        assert_eq!(s, PanelLoad::Absent);
    }
}

#[test]
fn failed_while_finished_is_ignored() {
    let mut s = PanelLoad::Shown { finished: true };
    assert!(!s.fail(false));
    assert_eq!(s, PanelLoad::Shown { finished: true });
}

#[test]
fn deadline_then_failed_fails_the_page() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    assert!(s.reveal(1, false));
    assert!(s.fail(false));
    assert_eq!(s, PanelLoad::Failed);
}

#[test]
fn failed_blank_while_finished_fails_the_page() {
    let mut s = PanelLoad::Shown { finished: true };
    assert!(s.fail(true));
    assert_eq!(s, PanelLoad::Failed);
}

#[test]
fn failed_blank_without_a_shown_page_matches_failed() {
    let mut s = PanelLoad::Absent;
    assert!(!s.fail(true));
    assert_eq!(s, PanelLoad::Absent);
    let mut s = PanelLoad::Loading { navigation: Some(4) };
    assert!(s.fail(true));
    assert_eq!(s, PanelLoad::Failed);
}

#[test]
fn a_held_page_ignores_finished_the_deadline_and_failure() {
    let mut s = PanelLoad::Absent;
    s.begin_navigation(1);
    assert!(s.hold());
    assert!(!s.reveal(1, true));
    assert!(!s.reveal(1, false));
    assert!(!s.fail(false));
    assert!(!s.fail(true));
    assert_eq!(s, PanelLoad::Held);
}

#[test]
fn a_held_page_stays_in_view_while_the_next_one_loads() {
    let mut s = PanelLoad::Shown { finished: true };
    assert!(s.hides_for_navigation(), "an ordinary navigation shows the loading state");
    s.hold();
    assert!(!s.hides_for_navigation(), "the page under the drop stays until the next one paints");
    s.begin_navigation(2);
    assert!(s.hides_for_navigation());
    assert!(s.reveal(2, true));
}

#[test]
fn an_absent_panel_cannot_be_held() {
    let mut s = PanelLoad::Absent;
    assert!(!s.hold());
    assert_eq!(s, PanelLoad::Absent);
}

#[test]
fn closing_a_held_panel_leaves_it_absent() {
    let mut s = PanelLoad::Shown { finished: true };
    s.hold();
    s.closed();
    assert_eq!(s, PanelLoad::Absent);
}

// --- reveal after the fill ---------------------------------------------------

fn parked_after_load() -> PanelLoad {
    let mut s = PanelLoad::Absent;
    s.begin_parked_navigation(1);
    assert!(!s.reveal(1, true), "a page that waits for its fill stays out of sight when it loads");
    s
}

#[test]
fn a_parked_navigation_is_awaited_like_any_other() {
    let mut s = PanelLoad::Absent;
    s.begin_parked_navigation(4);
    assert_eq!(s, PanelLoad::Parked { token: 4, phase: Park::Loading });
    assert_eq!(s.navigation(), Some(4));
}

#[test]
fn a_parked_page_that_loads_waits_for_its_fill() {
    assert_eq!(parked_after_load(), PanelLoad::Parked { token: 1, phase: Park::Waiting });
}

#[test]
fn the_load_deadline_leaves_a_parked_page_alone() {
    let mut s = PanelLoad::Absent;
    s.begin_parked_navigation(1);
    assert!(!s.reveal(1, false));
    assert_eq!(s, PanelLoad::Parked { token: 1, phase: Park::Loading });
}

#[test]
fn the_fill_ending_reveals_the_page() {
    let mut s = parked_after_load();
    s.fill_started();
    assert_eq!(s, PanelLoad::Parked { token: 1, phase: Park::Filling });
    assert!(s.fill_ended(None));
    assert_eq!(s, PanelLoad::Shown { finished: true });
}

#[test]
fn a_fill_that_runs_before_the_page_reports_finished_still_reveals_when_it_ends() {
    let mut s = PanelLoad::Absent;
    s.begin_parked_navigation(1);
    s.fill_started();
    assert_eq!(s, PanelLoad::Parked { token: 1, phase: Park::Filling });
    assert!(s.fill_ended(None));
}

#[test]
fn a_fill_followed_by_another_keeps_the_page_parked_under_a_new_deadline() {
    let mut s = parked_after_load();
    s.fill_started();
    assert!(!s.fill_ended(Some(7)));
    assert_eq!(s, PanelLoad::Parked { token: 7, phase: Park::Waiting });
    assert!(!s.park_deadline(1), "the first deadline no longer applies");
    assert!(s.park_deadline(7));
    assert_eq!(s, PanelLoad::Shown { finished: true });
}

#[test]
fn the_park_deadline_reveals_a_page_whose_fill_never_started() {
    let mut s = parked_after_load();
    assert!(s.park_deadline(1));
    assert_eq!(s, PanelLoad::Shown { finished: true });
    let mut loading = PanelLoad::Absent;
    loading.begin_parked_navigation(2);
    assert!(loading.park_deadline(2), "a page that never loads is revealed too");
}

#[test]
fn the_park_deadline_waits_for_a_running_fill() {
    let mut s = parked_after_load();
    s.fill_started();
    assert!(!s.park_deadline(1), "a running fill ends by its own deadline");
}

#[test]
fn a_sign_in_reveals_at_once() {
    let mut s = parked_after_load();
    assert!(s.sign_in_seen());
    assert_eq!(s, PanelLoad::Shown { finished: true });
    let mut loading = PanelLoad::Absent;
    loading.begin_parked_navigation(2);
    assert!(loading.sign_in_seen());
    assert!(!loading.sign_in_seen(), "a shown page has nothing to reveal");
}

#[test]
fn fill_steps_leave_a_panel_that_is_not_parked_alone() {
    for start in [PanelLoad::Absent, PanelLoad::Shown { finished: true }, PanelLoad::Held, PanelLoad::Failed, PanelLoad::Loading { navigation: Some(1) }] {
        let mut s = start;
        s.fill_started();
        assert!(!s.fill_ended(None));
        assert!(!s.park_deadline(1));
        assert!(!s.sign_in_seen());
        assert_eq!(s, start);
    }
}

#[test]
fn a_parked_page_that_fails_is_hidden_under_the_failure_view() {
    let mut s = parked_after_load();
    assert!(s.fail(false));
    assert_eq!(s, PanelLoad::Failed);
    let mut loading = PanelLoad::Absent;
    loading.begin_parked_navigation(2);
    assert!(loading.fail(false));
}

#[test]
fn only_a_parked_panel_is_parked() {
    assert!(parked_after_load().is_parked());
    let mut loading = PanelLoad::Absent;
    loading.begin_parked_navigation(2);
    assert!(loading.is_parked());
    assert!(!PanelLoad::Loading { navigation: Some(1) }.is_parked());
    assert!(!PanelLoad::Shown { finished: true }.is_parked());
}
