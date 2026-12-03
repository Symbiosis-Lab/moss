use super::*;

const S: Duration = Duration::from_secs(1);

#[test]
fn a_probe_answered_in_time_stays_quiet() {
    let t0 = Instant::now();
    let mut watch = StallWatch::default();
    watch.sent(1, t0);
    assert_eq!(watch.observe(t0 + 2 * S, 1, 1), Verdict::Quiet);
    watch.sent(2, t0 + 2 * S);
    assert_eq!(watch.observe(t0 + 20 * S, 2, 2), Verdict::Quiet);
}

#[test]
fn a_stall_is_reported_once_and_its_recovery_once() {
    let t0 = Instant::now();
    let mut watch = StallWatch::default();
    watch.sent(1, t0);
    assert_eq!(watch.observe(t0 + 2 * S, 0, 1), Verdict::Quiet);
    watch.sent(2, t0 + 2 * S);
    assert_eq!(watch.observe(t0 + 4 * S, 0, 2), Verdict::Quiet);
    watch.sent(3, t0 + 4 * S);
    assert_eq!(
        watch.observe(t0 + 6 * S, 0, 3),
        Verdict::Stalled { silent_for: 6 * S, main_thread_ran: true },
        "silence is dated from the oldest unanswered probe, not the newest"
    );
    watch.sent(4, t0 + 6 * S);
    assert_eq!(watch.observe(t0 + 60 * S, 0, 4), Verdict::Quiet, "one line per stall");
    watch.sent(5, t0 + 60 * S);
    assert_eq!(watch.observe(t0 + 62 * S, 5, 5), Verdict::Recovered { after: 62 * S });
    assert_eq!(watch.observe(t0 + 64 * S, 5, 5), Verdict::Quiet);
}

#[test]
fn a_probe_that_never_reached_the_main_thread_blames_the_app() {
    let t0 = Instant::now();
    let mut watch = StallWatch::default();
    watch.sent(1, t0);
    assert_eq!(
        watch.observe(t0 + 7 * S, 0, 0),
        Verdict::Stalled { silent_for: 7 * S, main_thread_ran: false }
    );
}

#[test]
fn a_partial_answer_moves_the_clock_to_the_newest_probe() {
    let t0 = Instant::now();
    let mut watch = StallWatch::default();
    watch.sent(1, t0);
    watch.sent(2, t0 + 2 * S);
    assert_eq!(watch.observe(t0 + 3 * S, 1, 2), Verdict::Quiet);
    assert_eq!(watch.observe(t0 + 7 * S, 1, 2), Verdict::Quiet, "probe 2 is 5s old, under the threshold");
    assert_eq!(
        watch.observe(t0 + 8 * S, 1, 2),
        Verdict::Stalled { silent_for: 6 * S, main_thread_ran: true }
    );
}

/// The head of a process sample: a WebKit content process stuck re-running
/// layout from resize-observer delivery, followed by another thread.
const SAMPLE: &str = r#"Analysis of sampling com.apple.WebKit.WebContent (pid 1115) every 1 millisecond

Call graph:
    1420 Thread_75023474   DispatchQueue_1: com.apple.main-thread  (serial)
    + 1420 start  (in dyld) + 6688
    +   1420 WebKit::XPCServiceMain(int, char const**)  (in WebKit) + 48
    +     1420 xpc_main  (in libxpc.dylib) + 64
    +       1420 _xpc_main  (in libxpc.dylib) + 40
    +         1420 _xpc_objc_main  (in libxpc.dylib) + 780
    +           1420 -[NSRunLoop(NSRunLoop) run]  (in Foundation) + 64
    +             1420 -[NSRunLoop(NSRunLoop) runMode:beforeDate:]  (in Foundation) + 212
    +               1420 _CFRunLoopRunSpecificWithOptions  (in CoreFoundation) + 536
    +                 1420 __CFRunLoopRun  (in CoreFoundation) + 1852
    +                   1420 __CFRunLoopDoTimers  (in CoreFoundation) + 280
    +                     1420 __CFRunLoopDoTimer  (in CoreFoundation) + 1084
    +                       1420 __CFRUNLOOP_IS_CALLING_OUT_TO_A_TIMER_CALLBACK_FUNCTION__  (in CoreFoundation) + 32
    +                         1420 WebCore::timerFired(__CFRunLoopTimer*, void*)  (in WebCore) + 76
    +                           1420 WTF::Detail::CallableWrapper<WebCore::ThreadTimers::setSharedTimer(WebCore::SharedTimer*)::$_0, void>::call()  (in WebCore) + 436
    +                             1420 WTF::Detail::CallableWrapper<WebCore::Timer::Timer<WebKit::RemoteLayerTreeDrawingArea, WebKit::RemoteLayerTreeDrawingArea>(WebKit::RemoteLayerTreeDrawingArea&, void (WebKit::RemoteLayerTreeDrawingArea::*)())::'lambda'(), void>::call()  (in WebKit) + 68
    +                               1420 WebKit::RemoteLayerTreeDrawingArea::updateRendering()  (in WebKit) + 168
    +                                 1420 WebKit::WebPage::updateRendering()  (in WebKit) + 44
    +                                   1420 WebCore::Page::updateRendering()  (in WebCore) + 1884
    +                                     1420 WebCore::Page::forEachRenderableDocument(WTF::Function<void (WebCore::Document&)> const&) const  (in WebCore) + 348
    +                                       1370 WebCore::Document::updateResizeObservations(WebCore::Page&)  (in WebCore) + 160
    +                                       ! 1369 WebCore::Page::layoutIfNeeded(WTF::OptionSet<WebCore::LayoutOptions, (WTF::ConcurrencyTag)0>)  (in WebCore) + 156
    +                                       ! : 1366 WebCore::LocalFrameView::updateLayoutAndStyleIfNeededRecursive(WTF::OptionSet<WebCore::LayoutOptions, (WTF::ConcurrencyTag)0>)  (in WebCore) + 392
    +                                       ! : | 779 WebCore::Document::updateLayout(WTF::OptionSet<WebCore::LayoutOptions, (WTF::ConcurrencyTag)0>, WebCore::Element const*)  (in WebCore) + 3160
    +                                       ! : | + 776 WebCore::LocalFrameViewLayoutContext::layout(bool)  (in WebCore) + 64
    +                                       ! : | + ! 547 WebCore::LocalFrameViewLayoutContext::performLayout(bool)  (in WebCore) + 2052
    +                                       ! : | + ! : 543 WebCore::RenderView::layout()  (in WebCore) + 436
    +                                       ! : | + ! : | 542 WebCore::RenderBlock::layout()  (in WebCore) + 212
    +                                       ! : | + ! : | + 508 WebCore::RenderBlockFlow::layoutBlock(WebCore::RelayoutChildren, WebCore::LayoutUnit)  (in WebCore) + 4340
    +                                       ! : | + ! : | + ! 507 WebCore::RenderBlockFlow::layoutBlockChildren(WebCore::RelayoutChildren, WebCore::LayoutUnit&)  (in WebCore) + 1188
    +                                       ! : | + ! : | + ! : 500 WebCore::RenderBlockFlow::layoutBlockChild(WebCore::RenderBox&, WebCore::RenderBlockFlow::MarginInfo&, WebCore::LayoutUnit&, WebCore::LayoutUnit&)  (in WebCore) + 3288
    1420 Thread_75023478: JavaScriptCore libpas scavenger
    + 1420 thread_start  (in libsystem_pthread.dylib) + 8
"#;

#[test]
fn the_hot_path_is_the_main_threads_majority_chain() {
    let path = hot_path(SAMPLE);
    assert_eq!(path.len(), 12, "the twelve deepest frames: {path:?}");
    assert_eq!(path.last().map(String::as_str), Some("WebCore::LocalFrameViewLayoutContext::layout"));
    assert!(path.contains(&"WebCore::Document::updateResizeObservations".to_string()), "{path:?}");
    assert!(
        !path.iter().any(|f| f.contains("performLayout") || f.contains("thread_start")),
        "frames on under half the main thread's samples, and other threads, stay out: {path:?}"
    );
}

#[test]
fn a_capture_without_a_main_thread_has_no_hot_path() {
    assert!(hot_path("Call graph:\n    10 Thread_1\n    + 10 thread_start  (in libsystem_pthread.dylib) + 8\n").is_empty());
    assert!(hot_path("sample: no such process").is_empty());
}

#[test]
fn recent_navigations_keep_the_newest_six_newest_first() {
    for i in 0..8 {
        note_navigation(&format!("http://localhost:8080/page-{i}/"));
    }
    let line = recent_navigations(Instant::now());
    assert!(line.starts_with("http://localhost:8080/page-7/ ("), "{line}");
    assert!(line.contains("page-2/") && !line.contains("page-1/"), "{line}");
}
