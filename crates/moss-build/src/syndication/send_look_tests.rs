//! A network that cannot be asked but gives its draft's load, as LinkedIn declares
//! itself: the final ask and the hints read the load in a page out of sight.

use super::hint_tests::{started_at, started_looking, DRAFT_STANDS};
use super::press_tests::Site;
use super::watch_tests::{as_linkedin, finding};
use super::*;
use crate::syndication::copy_run::Hinted;
use crate::syndication::signals::Seen;

const DRAFT_AT: &str = "https://www.linkedin.com/article/edit/7000000000000000001/";

/// What LinkedIn's draft load answers for the article, as recorded in its plugin.
fn load(which: &str) -> Vec<Seen> {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/plugins/linkedin-signals.json")).unwrap();
    serde_json::from_value(fixture["recordings"][which].clone()).unwrap()
}

/// LinkedIn's page filled and left open, then closed, a press hinted first if `press`; `seen` is what its load says.
async fn closed(seen: Vec<Seen>, press: Option<Hinted>) -> (Site, Vec<Sent>) {
    let site = finding(DRAFT_STANDS);
    as_linkedin(&site, DRAFT_AT);
    let run = started_looking(&site, Some(seen)).await;
    if let Some(how) = press {
        run.manager.hinted("social", how);
    }
    run.manager.cancel_copy("social");
    let sent = run.ends().await;
    (site, sent)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_seen_and_a_load_that_says_published_posts_the_copy_with_its_address() {
    let (site, sent) = closed(load("published_load"), Some(Hinted::Request)).await;
    let record = site.record();
    assert_eq!((record.state, record.remote.map(|r| r.url)), (State::Posted, Some("https://www.linkedin.com/pulse/an-article-abcde/".into())), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_closed_with_no_press_and_a_load_that_says_draft_is_due_again() {
    let (site, sent) = closed(load("draft_load"), None).await;
    assert_eq!((site.record().state, site.record().handoff), (State::Due, None), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_press_seen_and_a_load_that_still_says_draft_is_unconfirmed_never_due() {
    let (site, sent) = closed(load("draft_load"), Some(Hinted::Request)).await;
    assert_eq!(site.record().state, State::Unconfirmed, "{sent:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_load_that_names_no_draft_is_unconfirmed_with_or_without_a_press() {
    for press in [None, Some(Hinted::Request)] {
        let (site, sent) = closed(Vec::new(), press).await;
        assert_eq!(site.record().state, State::Unconfirmed, "{press:?}: {sent:?}");
    }
}

/// A look that never answers, counting how many opened and how many were dropped (a dropped look closes its page).
fn unanswering(opened: std::sync::Arc<std::sync::atomic::AtomicUsize>, closed: std::sync::Arc<std::sync::atomic::AtomicUsize>) -> super::hint_tests::Looks {
    struct Page(std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl Drop for Page {
        fn drop(&mut self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    std::sync::Arc::new(move |_, _| {
        opened.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let page = Page(closed.clone());
        Box::pin(async move {
            let _page = page;
            std::future::pending::<Vec<Seen>>().await
        })
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_look_is_dropped_when_its_ask_ends_by_the_time_limit_a_skip_or_a_cancel() {
    use std::sync::{atomic::{AtomicUsize, Ordering::SeqCst}, Arc};
    for end in ["time", "skip", "cancel"] {
        let (opened, closed) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let site = finding(DRAFT_STANDS);
        as_linkedin(&site, DRAFT_AT);
        let run = started_at(&site, Some(unanswering(opened.clone(), closed.clone())), "fill social").await;
        match end {
            "time" => run.manager.cancel_copy("social"),
            _ => {
                run.manager.hinted("social", Hinted::Request);
                let began = async { while opened.load(SeqCst) == 0 { tokio::time::sleep(std::time::Duration::from_millis(10)).await; } };
                tokio::time::timeout(std::time::Duration::from_secs(5), began).await.expect("a look opens");
                if end == "skip" { run.manager.skip_copy("social") } else { run.manager.cancel_copy("social") }
            }
        }
        run.ends().await;
        assert!(opened.load(SeqCst) > 0, "{end}: a look opened");
        assert_eq!(closed.load(SeqCst), opened.load(SeqCst), "{end}: every look is dropped with its ask");
    }
}
