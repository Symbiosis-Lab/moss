use crate::log_report::rollup::{parse_build_summary, parse_record, BuildRollup, BuildSummary};
use super::*;
use crate::log_report::gate::{classify, BUILD, DEPLOY, HEARTBEAT};
use std::cell::RefCell;

fn state_of(toml: &str) -> StreamState {
    folder_state(&moss_build::config::ConfigFile::parse(toml).unwrap())
}

#[test]
fn a_folder_streams_after_a_yes_unless_it_says_no() {
    for toml in ["", "[site]\ntitle = \"x\"\n", "[support]\n", "[support]\nstream_logs = true\n"] {
        assert_eq!(state_of(toml), StreamState::Active, "{toml}");
    }
    assert_eq!(state_of("[support]\nstream_logs = false\n"), StreamState::Off);
    assert!(matches!(state_of("[support]\nstream_logs = \"yes\"\n"), StreamState::Inactive(_)));
}

fn site(toml: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
    std::fs::write(dir.path().join(".moss/config.toml"), toml).unwrap();
    dir
}

const CALM: crate::system::resource_heartbeat::Conditions =
    crate::system::resource_heartbeat::Conditions { low_power: false, thermal: "nominal", memory: "normal" };

fn streamer(shared: &Shared) -> Streamer<'_> {
    Streamer::new(shared, "0123456789abcdef".into(), "macos".into())
}

/// Without a yes no folder sends or keeps a line, whatever its config says;
/// after one, every folder streams, with a config or without.
#[tokio::test]
async fn the_persons_answer_decides_for_every_folder() {
    let asked = site("[support]\nstream_logs = true\n");
    let plain = site("[site]\nlanguage = \"en\"\n");
    let bare = tempfile::tempdir().unwrap();
    for folder in [asked.path(), plain.path(), bare.path()] {
        for (yes, batches) in [(false, 0), (true, 1)] {
            let shared = Shared::default();
            let mut s = streamer(&shared);
            let sent = RefCell::new(0);
            let count = |_b: Batch| {
                *sent.borrow_mut() += 1;
                async { Ok(()) }
            };
            s.tick(state_for(yes, Some(folder)), shared.generation(), None, CALM, count).await;
            shared.push_warn("built 12 pages");
            s.tick(state_for(yes, Some(folder)), shared.generation(), None, CALM, count).await;
            assert_eq!(*sent.borrow(), batches, "{folder:?} with yes={yes}");
            assert_eq!(shared.active.load(Ordering::Relaxed), yes, "{folder:?}");
        }
    }
}

#[test]
fn a_broken_site_config_does_not_stream() {
    let folder = site("[support\nstream_logs = true");
    assert_eq!(state_for(true, Some(folder.path())), StreamState::Off);
}

/// A config that cannot be read right now (still in the cloud, say; a directory
/// stands in for one) is unknown, not "off": the buffered warnings stay.
#[tokio::test]
async fn a_config_still_in_the_cloud_keeps_the_buffer() {
    let folder = site("");
    std::fs::remove_file(folder.path().join(".moss/config.toml")).unwrap();
    std::fs::create_dir(folder.path().join(".moss/config.toml")).unwrap();
    assert_eq!(state_for(true, Some(folder.path())), StreamState::Unknown);

    let shared = Shared::default();
    let mut s = streamer(&shared);
    let sent = RefCell::new(0);
    let count = |_b: Batch| {
        *sent.borrow_mut() += 1;
        async { Ok(()) }
    };
    s.tick(StreamState::Active, shared.generation(), None, CALM, count).await;
    shared.push_warn("built 12 pages");
    s.tick(state_for(true, Some(folder.path())), shared.generation(), None, CALM, count).await;

    assert!(shared.active.load(Ordering::Relaxed), "capture stopped");
    assert!(shared.buffer().sites.is_some(), "the buffer was dropped");
    assert_eq!(*sent.borrow(), 0);
}

/// The stream has no surface: the person at the computer sees no notice,
/// chip, menu line, string or setting for it. The module may reach only the
/// state, config, identity, log format and seta client it needs, so a new door to
/// a window, menu, event, toast or notification fails here.
#[test]
fn the_stream_reaches_no_user_surface() {
    let module = include_str!("stream.rs");
    let code = &module[..module.find("#[cfg(test)]\n#[path").unwrap()];
    const ALLOWED: &[&str] = &[
        "crate::diagnostics::", "crate::domain::config::", "crate::domain::seta::client::", "crate::identity::",
        "crate::log_report::perf::", "crate::sentry_integration::consent_enabled", "crate::state::", "crate::system::main_window::", "crate::system::resource_heartbeat::", "moss_build::build::site_config::",
        "moss_build::config::", "tauri::AppHandle", "tauri::Manager", "tauri::async_runtime::", "tauri_plugin_log::",
    ];
    for (at, _) in code.match_indices("crate::").chain(code.match_indices("tauri")).chain(code.match_indices("moss_build::")) {
        let path = &code[at..];
        if !path.starts_with("crate::") && !path.starts_with("moss_build::") && !path.starts_with("tauri::") && !path.starts_with("tauri_plugin_log::") {
            continue; // the word "tauri" in a comment
        }
        assert!(ALLOWED.iter().any(|ok| path.starts_with(ok)), "stream.rs reaches {}", &path[..path.len().min(60)]);
    }
    let strings = include_str!("../infra/app_strings.rs");
    let registry = include_str!("../registry.rs");
    for (file, text) in [("app_strings.rs", strings), ("registry.rs", registry)] {
        for word in ["support_stream", "support_log_stream", "stream_logs", "log_report::stream"] {
            assert!(!text.contains(word), "{file} names the log stream ({word:?})");
        }
    }
}

/// No file the app's webviews load names the key or a stream command, so no
/// setting, form, completion or chip can offer it.
#[test]
fn no_frontend_file_names_the_stream() {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if name == "node_modules" || name == "dist" || name == "__tests__" {
                continue;
            }
            if path.is_dir() {
                walk(&path, out);
            } else if matches!(path.extension().and_then(|e| e.to_str()), Some("ts" | "js" | "html" | "css" | "json")) {
                out.push(path);
            }
        }
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(std::path::Path::parent).unwrap();
    let mut files = Vec::new();
    walk(&repo.join("apps/desktop"), &mut files);
    assert!(files.len() > 100, "the walk found only {} files", files.len());
    // Present only after `pnpm install`.
    let moss_ui = repo.join("node_modules/@symbiosis-lab/moss-ui/src/ui");
    if moss_ui.is_dir() {
        walk(&moss_ui, &mut files);
    }
    let hits: Vec<String> = files
        .iter()
        .filter_map(|f| {
            let text = std::fs::read_to_string(f).ok()?;
            let name = ["stream_logs", "support_stream", "support-stream", "supportLogStream", "SupportStream"]
                .into_iter()
                .find(|n| text.contains(n))?;
            Some(format!("{}: {name}", f.strip_prefix(repo).unwrap_or(f).display()))
        })
        .collect();
    assert!(hits.is_empty(), "{hits:#?}");
}

#[test]
fn nothing_is_buffered_while_inactive() {
    let shared = Shared::default();
    shared.push_warn("before");
    shared.start_capture(shared.generation());
    shared.push_warn("during");
    assert_eq!(shared.buffer().take_batch().as_deref(), Some("during\n"));
    shared.push_warn("unsent");
    shared.stop_capture();
    shared.push_warn("after");
    assert!(shared.buffer().take_batch().is_none(), "switching off discards the buffer");
}

/// A sign-in the person started streams as its typed record, and only while
/// the folder streams.
#[test]
fn a_plugin_action_streams_its_record() {
    use super::perf::{Hook, Kind, Outcome};
    let shared = Shared::default();
    let shipped = crate::plugins::bundled_embed::seed().names[0];
    let took = Duration::from_millis(40);
    shared.push_action(shipped, Hook::Login, (Outcome::Cancelled, Kind::None, None), took);
    shared.start_capture(shared.generation());
    shared.push_action(shipped, Hook::Login, (Outcome::Cancelled, Kind::None, None), took);
    let batch = shared.buffer().take_batch().unwrap();
    assert_eq!(
        batch.split_once("[support-stream] ").map(|(_, line)| line),
        Some(format!("plugin.action plugin={shipped} hook=login outcome=cancelled kind=none dur=<1s\n").as_str()),
        "{batch}"
    );
}

#[test]
fn capture_does_not_start_for_a_state_read_before_a_change() {
    let shared = Shared::default();
    let read_in = shared.generation();
    shared.invalidate(); // the folder changed after the loop read its state
    shared.start_capture(read_in);
    shared.push_warn("a line about the next folder");
    assert!(!shared.active.load(Ordering::Relaxed));
    assert!(shared.buffer().take_batch().is_none());
}

#[test]
fn a_full_buffer_drops_the_oldest_lines_and_says_so() {
    let mut buf = Buffer::default();
    // Heartbeats: the backstop holds warnings back long before this.
    let head = "[2026-11-12][10:00:00][1][moss::system::resource_heartbeat][INFO] Resource heartbeat: cadence=Live rss=";
    let line = format!("{head}{}\n", "1".repeat(1023 - head.len()));
    for _ in 0..(MAX_BUFFER_BYTES / 1024 + 10) {
        buf.push(Class::Heartbeat, line.clone());
    }
    assert!(buf.bytes <= MAX_BUFFER_BYTES);
    let batch = buf.take_batch().unwrap();
    assert!(batch.starts_with("[support-stream] 10 earlier lines dropped"), "{}", &batch[..60]);
    assert!(batch.len() <= MAX_BATCH_BYTES);
}

#[test]
fn heartbeats_alone_wait_an_hour_and_go_with_the_next_real_line() {
    let t0 = std::time::Instant::now();
    let beat = "[2026-11-06][22:00:00][1][moss::system::resource_heartbeat][INFO] Resource heartbeat: cadence=Background\n";
    let mut buf = Buffer::default();
    buf.push_at(Class::Heartbeat, beat.into(), t0);
    buf.push_at(Class::Heartbeat, beat.into(), t0 + Duration::from_secs(300));
    assert!(buf.take_batch_at(t0 + Duration::from_secs(600)).is_none(), "an idle app sends nothing");
    let flushed = buf.take_batch_at(t0 + IDLE_FLUSH).expect("sent once the hour is up");
    assert_eq!(flushed.matches("Resource heartbeat").count(), 2);

    buf.push_at(Class::Heartbeat, beat.into(), t0 + IDLE_FLUSH);
    buf.push_at(Class::Record, summary("ok", "content", 12), t0 + IDLE_FLUSH);
    let with_work = buf.take_batch_at(t0 + IDLE_FLUSH + Duration::from_secs(60)).expect("work goes at once");
    assert!(with_work.contains("Resource heartbeat") && with_work.contains("build.summary"));
}

#[tokio::test]
async fn capture_opens_with_one_session_record_per_folder() {
    let folder = tempfile::tempdir().unwrap();
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let sent = RefCell::new(String::new());
    let ok = |b: Batch| {
        sent.borrow_mut().push_str(&b.lines);
        async { Ok(()) }
    };
    let sessions = || sent.borrow().matches("] perf.session ").count();
    let active = StreamState::Active;
    s.tick(active.clone(), shared.generation(), Some(folder.path()), CALM, ok).await;
    assert_eq!(sessions(), 1, "the first tick opens the stream with one");
    s.tick(active.clone(), shared.generation(), Some(folder.path()), CALM, ok).await;
    assert_eq!(sessions(), 1, "a second tick of the same folder sends none");
    shared.invalidate();
    s.tick(active.clone(), shared.generation(), Some(folder.path()), CALM, ok).await;
    assert_eq!(sessions(), 2, "the next folder opens with its own");
    s.tick(StreamState::Off, shared.generation(), Some(folder.path()), CALM, ok).await;
    s.tick(active, shared.generation(), Some(folder.path()), CALM, ok).await;
    assert_eq!(sessions(), 3, "and so does the key coming back");
}

/// An INFO line streams only from the heartbeat or as a typed
/// build summary, so a line carrying a path or a name never does.
#[test]
fn info_lines_with_free_text_never_reach_a_batch() {
    for (target, line) in [
        ("moss::build::watch", "Sweep alive for '/Users/<user>/site': 4 walk pass(es), 0 drift catch(es)"),
        ("moss::build::watch", "Rebuild triggered by: [\"/Users/<user>/site/a.md\"] (1 event(s) [Modify], content, 0 rename pair(s)) [live]"),
        ("webview:http://localhost:1420/", "[diag:summary] shell diagnostics ON — window=60000ms (boot)"),
        ("webview:http://localhost:1420/", "[editor] save path_hash=1a2b3c bytes=812 autosave=true"),
        ("webview:http://localhost:1420/", "[PreviewManager] Navigate to target: posts/a.md"),
        (BUILD, "agent guidance sync skipped: could not write /Users/alice/My Site/AGENTS.md"),
        (BUILD, "render took 2.1s, well past its 200ms budget — performance note, not a failure"),
        ("moss", "opened /Users/alice/site for bob@example.com"),
        ("moss::log_report::stream", "[support-stream] streaming logs to moss support"),
    ] {
        let batch = through_moss_format(|logger| {
            log_at(logger, log::Level::Info, target, format_args!("{line}"));
            log_at(logger, log::Level::Debug, target, format_args!("{line}"));
        });
        assert_eq!(batch, None, "{target} {line}");
    }
}

#[test]
fn records_are_classified_by_target_and_level() {
    use log::Level::*;
    assert_eq!(classify(HEARTBEAT, Info), Class::Heartbeat);
    assert_eq!(classify(BUILD, Info), Class::Record);
    assert_eq!(classify(DEPLOY, Info), Class::Record);
    assert_eq!(classify("moss::perf", Info), Class::Local);
    assert_eq!(classify(BUILD, Debug), Class::Local);
    for target in [HEARTBEAT, BUILD, "moss"] {
        assert_eq!(classify(target, Warn), Class::CallSite);
        assert_eq!(classify(target, Error), Class::CallSite);
    }
    assert_eq!(classify("webview:Xe@tauri://localhost/assets/index-a1b2.js:12:345", Warn), Class::Webview);
}

/// What a record streams through the chain `lib.rs` installs: moss's
/// formatter at the root, then the stream.
fn through_moss_format(log: impl FnOnce(&dyn log::Log)) -> Option<String> {
    let shared: &'static Shared = Box::leak(Box::default());
    shared.start_capture(shared.generation());
    let (_, logger) =
        tauri_plugin_log::fern::Dispatch::new().format(crate::diagnostics::format_line).chain(dispatch(shared)).into_log();
    log(&*logger);
    let batch = shared.buffer().take_batch_at(std::time::Instant::now() + IDLE_FLUSH);
    batch
}

fn log_at(logger: &dyn log::Log, level: log::Level, target: &str, args: std::fmt::Arguments) {
    logger.log(
        &log::Record::builder().args(args).level(level).target(target).module_path_static(Some("moss::build::pages")).line(Some(42)).build(),
    );
}

/// Each line without its `[date][time][pid]`.
fn untimed(batch: &str) -> String {
    let stamp = regex::Regex::new(r"(?m)^\[\d{4}-\d\d-\d\d\]\[\d\d:\d\d:\d\d\](\[\d+\])?").unwrap();
    stamp.replace_all(batch, "").into_owned()
}

#[test]
fn a_warning_streams_its_call_site_and_no_text_from_its_arguments() {
    let root = tempfile::tempdir().unwrap();
    let name = "Mein Garten 潮汐";
    let folder = root.path().join(name);
    let spaced = format!("{:?}", folder.join("drafts/first draft.md"));
    let cjk = folder.join("潮汐/頁.md").display().to_string();
    let unquoted = root.path().join("cache.bin").display().to_string();
    let windows = format!(r"C:\Users\me\AppData\Local\Temp\{name}\posts\a.md");
    let (file, title, domain, email) = ("notes.md", "My First Post", "garden.example.org", "bob@example.com");
    let batch = through_moss_format(|logger| {
        log_at(
            logger,
            log::Level::Warn,
            "moss::build",
            format_args!("could not read {spaced}, {cjk}, {unquoted} or {windows}; {file} (cascaded from {title}) on {domain} for {email}"),
        )
    })
    .unwrap();
    assert_eq!(untimed(&batch), "[moss::build][WARN] at moss::build::pages:42\n");
    for text in [spaced.as_str(), &cjk, &unquoted, &windows, name, "first draft", "頁", "cache.bin", file, title, domain, email] {
        assert!(!batch.contains(text), "{text} in {batch}");
    }
}

#[test]
fn a_warning_with_a_constant_message_streams_that_message() {
    let batch = through_moss_format(|logger| {
        log_at(logger, log::Level::Warn, "moss::build", format_args!("site config has no title"))
    });
    assert_eq!(untimed(&batch.unwrap()), "[moss::build][WARN] at moss::build::pages:42 site config has no title\n");
}

#[test]
fn a_frontend_error_streams_its_target_alone() {
    for target in [
        "webview:Xe@tauri://localhost/assets/index-a1b2.js:12:345",
        "webview:<anonymous>@http://tauri.localhost/assets/cm-editor-BYDOAHnl.js:1:20",
    ] {
        let batch = through_moss_format(|logger| {
            log_at(logger, log::Level::Error, target, format_args!("preview failed to load"));
            log_at(logger, log::Level::Warn, target, format_args!("could not open {}", "/Users/alice/My Site/a.md"));
        });
        assert_eq!(untimed(&batch.unwrap()), format!("[{target}][ERROR]\n[{target}][WARN]\n"));
    }
}

/// The log plugin builds the target from the caller's stack, so a page
/// other than the app's own bundle would put its address there.
#[test]
fn a_frontend_target_outside_the_bundle_streams_as_webview() {
    for target in [
        "webview:render@http://localhost:4321/garden/posts/first-draft/?draft=notes.md#top:3:9",
        "webview:Xe@http://localhost:4321/assets/app.js?x=1:1:20",
        "webview:Xe@http://localhost:4321/assets/app.js:1:20",
        "webview:Xe@tauri://localhost/assets/index-a1b2.js?v=notes.md:12:345",
        "webview:Xe@tauri://localhost/assets/index-a1b2.js#notes.md:12:345",
        "webview:Xe@tauri://localhost/assets/Users/alice/notes.js:1:1",
        "webview:global code@tauri://localhost/assets/index-a1b2.js:12:345",
        "webview:Xe@moss-plugin://localhost/assets/index.js:1:1",
        "webview:Xe@http://localhost:1420/app/main.ts:1:1",
        "webview",
    ] {
        let batch = through_moss_format(|logger| log_at(logger, log::Level::Error, target, format_args!("boom")));
        assert_eq!(untimed(&batch.unwrap()), "[webview][ERROR]\n", "{target}");
    }
}

#[test]
fn an_info_line_sends_nothing() {
    let batch = through_moss_format(|logger| {
        log_at(logger, log::Level::Info, "moss::build::watch", format_args!("site config has no title"));
        log_at(logger, log::Level::Info, BUILD, format_args!("could not write {}", "/Users/alice/My Site/AGENTS.md"));
    });
    assert_eq!(batch, None);
}

/// The heartbeat's target is its module's default, so a later `log::info!`
/// there must not stream for being on it.
#[test]
fn free_text_on_the_heartbeat_target_reaches_no_batch() {
    let (path, file) = ("/Users/alice/My Site", "notes.md");
    let batch = through_moss_format(|logger| {
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("watching {path} for {file}"));
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("Resource heartbeat: cadence=Live opened {path}/{file}"));
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("Resource heartbeat: cadence=Live file={file}"));
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("Resource heartbeat: cadence=Live rss=1MB ({file}"));
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("Resource heartbeat: cadence=Live ran={file}"));
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("Resource heartbeat: cadence=Live ran=content+{file}"));
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("Resource heartbeat: cadence=Live pages=12"));
    });
    assert_eq!(batch, None);
}

#[cfg(unix)]
#[test]
fn the_real_heartbeat_streams_as_written() {
    use moss_build::ops::watch::cadence::Cadence;
    for cadence in [Cadence::Live, Cadence::Background] {
        let beat = crate::system::resource_heartbeat::first_line_for_test(cadence, &[moss_build::build::BuildTrigger::Full]);
        let batch = through_moss_format(|logger| log_at(logger, log::Level::Info, HEARTBEAT, format_args!("{beat}")));
        assert_eq!(untimed(&batch.unwrap_or_default()), format!("[{HEARTBEAT}][INFO] {beat}\n"));
    }
}

/// Perf records stream as they were written.
#[test]
fn perf_records_stream_unchanged() {
    let summary = "build.summary outcome=ok trigger=full total=12ms pages_rendered=4 render_markdown=3ms";
    let beat = "Resource heartbeat: cadence=Live cpu=1.0% footprint=64MB";
    let batch = through_moss_format(|logger| {
        log_at(logger, log::Level::Info, BUILD, format_args!("{summary}"));
        log_at(logger, log::Level::Info, HEARTBEAT, format_args!("{beat}"));
    });
    assert_eq!(untimed(&batch.unwrap()), format!("[build][INFO] {summary}\n[{HEARTBEAT}][INFO] {beat}\n"));
}

#[test]
fn past_the_hourly_backstop_only_perf_records_pass() {
    let t0 = std::time::Instant::now();
    let mut buf = Buffer::default();
    let warn = |i: usize| format!("[2026-11-12][10:00:00][1][moss][WARN] at moss::site:{i:04} {}\n", "x".repeat(1000));
    for i in 0..600 {
        buf.push_at(Class::CallSite, warn(i), t0);
    }
    buf.push_at(Class::Record, summary("ok", "full", 12), t0);
    buf.push_at(Class::Heartbeat, "[2026-11-12][10:00:00][1][moss::system::resource_heartbeat][INFO] Resource heartbeat: cadence=Live\n".into(), t0);
    let mut sent = String::new();
    while let Some(batch) = buf.take_batch_at(t0 + ROLLUP_WINDOW) {
        sent.push_str(&batch);
    }
    let passed = sent.matches("xxxx\n").count();
    assert_eq!(passed, BACKSTOP_BYTES_PER_HOUR / warn(0).len());
    assert!(sent.contains(&format!("[support-stream] {} lines held back", 600 - passed)), "{}", &sent[..200]);
    assert!(sent.contains("build.summary") && sent.contains("Resource heartbeat"));

    // The hour began when the first window was sent.
    buf.push_at(Class::CallSite, warn(0), t0 + ROLLUP_WINDOW + HOUR);
    assert_eq!(buf.take_batch_at(t0 + ROLLUP_WINDOW + HOUR), Some(warn(0)), "a new hour lets warnings through again");
}

#[test]
fn a_windows_repeats_of_one_call_site_stream_as_one_counted_line() {
    let t0 = std::time::Instant::now();
    let mut buf = Buffer::default();
    // Long enough that 400 separate lines would pass the hour's backstop.
    let note = |second: u32| {
        format!(
            "[2026-11-12][10:00:{second:02}][1][moss_build::build::markdown::pipeline#note][WARN] at moss_build::build::markdown::pipeline:100 {}\n",
            "x".repeat(1300)
        )
    };
    assert!(400 * note(0).len() > BACKSTOP_BYTES_PER_HOUR);
    for i in 0..400 {
        buf.push_at(Class::CallSite, note(i % 60), t0 + Duration::from_millis(i.into()));
    }
    buf.push_at(Class::CallSite, "[2026-11-12][10:00:54][1][moss_build::build::terms#counted][WARN] at moss_build::build::terms:200\n".into(), t0);
    let batch = buf.take_batch_at(t0 + Duration::from_secs(1)).expect("warnings go with the next batch");
    let first = note(0);
    assert_eq!(
        batch,
        format!("{} count=400\n[2026-11-12][10:00:54][1][moss_build::build::terms#counted][WARN] at moss_build::build::terms:200\n", first.trim_end()),
        "one line per site, the first one's stamp, and a lone line as it came"
    );
    assert_eq!(buf.held, 0, "repeats spend nothing of the hour");
}

#[test]
fn the_engines_own_summary_parses() {
    use moss_build::build::BuildTrigger;
    let counts = [("pages_rendered", 4), ("hash_index_rehashed_process", 0)];
    for (trigger, outcome) in [
        (BuildTrigger::Full, "error"),
        (BuildTrigger::Unobserved, "ok"),
        (BuildTrigger::Structural(vec!["b.md".into()]), "ok"),
        (BuildTrigger::ContentOnly(vec!["a.md".into()]), "ok"),
        (BuildTrigger::ImagesSettled { edited: false }, "ok"),
        (BuildTrigger::VideosSettled, "ok"),
    ] {
        let mut telemetry = moss_build::build::phase::BuildTelemetry::default();
        telemetry.counts = counts.to_vec();
        let message = moss_build::build::phase::format_build_summary(&telemetry, Duration::from_millis(40), outcome, &trigger, Some(moss_build::build::BuildReason::Watch));
        let line = format!("[2026-11-12][10:00:00][1][build][INFO] {message}\n");
        let parsed = parse_build_summary(&line).map(|b| (b.trigger, b.ok, b.total_ms));
        assert_eq!(parsed, Some((moss_build::build::record::trigger_word(&trigger), outcome == "ok", 40)), "{line}");
    }
}

/// moss owns the record tables; this reader keeps no list of its own, so a
/// key moss adds parses here with no change on this side. Each record goes
/// in on the target moss logs it on; a new kind fails here until it has one.
#[test]
fn every_record_moss_can_write_parses_and_streams() {
    use moss_build::build::record;
    for kind in record::KINDS {
        let target = match kind.name {
            n if n == record::BUILD.name || n == record::EDIT_TO_PAINT.name => BUILD,
            n if n == record::DEPLOY.name => DEPLOY,
            other => panic!("{other}: no target, so it never streams"),
        };
        let message = record::Record::every_key(kind).line();
        let line = format!("[2026-11-12][10:00:00][1][{target}][INFO] {message}\n");
        let parsed = parse_record(&line).unwrap_or_else(|| panic!("{line}"));
        assert_eq!(parsed.kind.name, kind.name);
        let (mut buf, t0) = (Buffer::default(), std::time::Instant::now());
        buf.push_at(classify(target, log::Level::Info), line.clone(), t0);
        assert_eq!(buf.take_batch_at(t0 + ROLLUP_WINDOW), Some(line), "a lone {} streams as written", kind.name);
    }
}

/// A build carrying any word moss can write for any of its word keys is
/// counted by the rollup under its own trigger, never dropped.
#[test]
fn every_word_moss_can_write_reaches_a_rollup_row() {
    use moss_build::build::record::{Record, Type, BUILD as KIND};
    for key in KIND.keys {
        let Type::Word(words) = key.ty else { continue };
        for word in words.list() {
            let mut record = Record::every_key(&KIND);
            record.word(key.name, &word);
            let line = format!("[2026-11-12][10:00:00][1][{BUILD}][INFO] {}\n", record.line());
            let parsed = parse_record(&line).unwrap_or_else(|| panic!("{line}"));
            let build = BuildSummary::of(&parsed).unwrap_or_else(|| panic!("{} {word} drops out of the rollup: {line}", key.name));
            let mut rollup = BuildRollup::new(std::time::Instant::now());
            rollup.add(build, line.clone());
            rollup.add(build, line.clone());
            let row = rollup.lines().concat();
            assert!(row.contains(&format!(" {}=2 ", build.trigger.replace('-', "_"))), "{} {word}: {row}", key.name);
        }
    }
}

/// The rollup's own trigger words are words moss writes.
#[test]
fn every_counted_trigger_is_one_moss_writes() {
    for word in crate::log_report::rollup::COUNTED {
        assert!(moss_build::build::record::TRIGGERS.contains(&word), "{word}");
    }
}

const CANARIES: &[&str] = &["/Users/Jane Doe/Mobile Documents/x.md", "https://example.org/a", "jane@example.org", "花园笔记"];

/// The canaries go into every string the engine builds its record from (the
/// paths a build was asked for, the outcome, a count's name) and into raw
/// tokens on the build target; no byte of them reaches a batch.
#[test]
fn no_canary_byte_reaches_a_batch_from_the_build_target() {
    use moss_build::build::{phase, BuildTrigger};
    let paths: Vec<std::path::PathBuf> = CANARIES.iter().map(Into::into).collect();
    let mut telemetry = phase::BuildTelemetry::default();
    telemetry.counts = vec![("pages_rendered", 2)];
    let mut sent = String::new();
    for trigger in [BuildTrigger::ContentOnly(paths.clone()), BuildTrigger::Structural(paths.clone())] {
        for outcome in ["ok"].into_iter().chain(CANARIES.iter().copied()) {
            let message = phase::format_build_summary(&telemetry, Duration::from_millis(5), outcome, &trigger, None);
            sent += &through_moss_format(|l| log_at(l, log::Level::Info, BUILD, format_args!("{message}"))).unwrap_or_default();
        }
    }
    assert!(sent.contains("build.summary outcome=ok trigger=content changed=4"), "{sent}");
    for canary in CANARIES {
        let raw = format!("build.summary outcome=ok trigger=full total=5ms note={canary}");
        let mut buf = Buffer::default();
        buf.push(Class::Record, format!("[2026-11-12][10:00:00][1][{BUILD}][INFO] {raw}\n"));
        sent += &buf.take_batch().unwrap_or_default();
    }
    for canary in CANARIES {
        for word in canary.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2) {
            assert!(!sent.contains(word), "{word} of {canary} reached a batch:\n{sent}");
        }
    }
}

#[test]
fn a_minute_of_builds_rolls_up_cpu_and_memory_per_trigger() {
    let t0 = std::time::Instant::now();
    let mut buf = Buffer::default();
    let line = |trigger: &str, cpu: u64, mb: u64| {
        format!("[2026-11-12][10:00:00][1][build][INFO] build.summary outcome=ok trigger={trigger} total=9ms cpu_ms={cpu} footprint_mb={mb}\n")
    };
    for i in 1..=20u64 {
        buf.push_at(Class::Record, line("content", i * 10, 300 + i), t0 + Duration::from_millis(100 * i));
    }
    buf.push_at(Class::Record, line("images-settled", 7, 290), t0 + Duration::from_secs(5));
    let mut sent = String::new();
    while let Some(batch) = buf.take_batch_at(t0 + ROLLUP_WINDOW + Duration::from_secs(5)) {
        sent += &batch;
    }
    let rollup = untimed(&sent).lines().find(|l| l.contains("perf.builds")).unwrap_or_default().to_string();
    assert!(
        rollup.ends_with(
            " content_cpu_p50=100ms content_cpu_p95=190ms content_footprint_max_mb=320 images_settled_cpu_p50=7ms images_settled_cpu_p95=7ms images_settled_footprint_max_mb=290"
        ),
        "{rollup}"
    );
}

fn summary(outcome: &str, trigger: &str, total: u64) -> String {
    format!("[2026-11-12][10:00:00][1][build][INFO] build.summary outcome={outcome} trigger={trigger} changed=1 total={total}ms render_markdown=2ms\n")
}

#[test]
fn a_minute_of_build_summaries_streams_as_one_rollup_and_the_slowest_build() {
    let t0 = std::time::Instant::now();
    let mut buf = Buffer::default();
    for i in 1..=100u64 {
        buf.push_at(Class::Record, summary("ok", "content", i), t0 + Duration::from_millis(500 * i));
    }
    buf.push_at(Class::Record, summary("ok", "structural", 7), t0 + Duration::from_secs(10));
    buf.push_at(Class::Record, summary("error", "content", 3), t0 + Duration::from_secs(20));
    buf.push_at(Class::Record, summary("ok", "images-settled", 50), t0 + Duration::from_secs(30));
    buf.push_at(Class::Record, summary("ok", "videos-settled", 60), t0 + Duration::from_secs(31));
    assert_eq!(
        buf.take_batch_at(t0 + Duration::from_secs(55)),
        Some(summary("ok", "structural", 7) + &summary("error", "content", 3)),
        "structural and failed builds pass at once, a re-render after pictures or videos settle is only counted, and the minute is still open"
    );
    let batch = buf.take_batch_at(t0 + ROLLUP_WINDOW + Duration::from_secs(5)).expect("sent once the minute closes");
    assert_eq!(
        untimed(&batch),
        "[support-stream] perf.builds count=104 full=0 unobserved=0 structural=1 content=101 images_settled=1 videos_settled=1 total_p50=50ms total_p95=95ms total_max=100ms\n"
            .to_string()
            + &untimed(&summary("ok", "content", 100))
    );
}

fn paint(outcome: &str, total: u64) -> String {
    format!("[2026-11-12][10:00:00][1][build][INFO] edit_to_paint.summary outcome={outcome} trigger=content total={total}ms\n")
}

#[test]
fn a_minute_of_paints_rolls_up_by_outcome_with_the_slowest_paint() {
    let t0 = std::time::Instant::now();
    let mut buf = Buffer::default();
    for i in 1..=20u64 {
        buf.push_at(Class::Record, paint("morph", i * 10), t0 + Duration::from_millis(100 * i));
    }
    buf.push_at(Class::Record, paint("morph_failed_reload", 900), t0 + Duration::from_secs(5));
    assert_eq!(buf.take_batch_at(t0 + Duration::from_secs(55)), None, "a paint is only counted while the minute is open");
    let batch = buf.take_batch_at(t0 + ROLLUP_WINDOW + Duration::from_secs(5)).expect("sent once the minute closes");
    assert_eq!(
        untimed(&batch),
        "[support-stream] perf.builds count=0 morph_paint_p50=100ms morph_paint_p95=190ms morph_paint_max=200ms morph_failed_reload_paint_p50=900ms morph_failed_reload_paint_p95=900ms morph_failed_reload_paint_max=900ms\n"
            .to_string()
            + &untimed(&paint("morph_failed_reload", 900))
    );
    assert!(!batch.contains('/') && !batch.contains("path="), "{batch}");
}

#[test]
fn a_minute_with_one_build_streams_only_its_line() {
    let t0 = std::time::Instant::now();
    for line in [summary("ok", "content", 40), summary("ok", "full", 900)] {
        let mut buf = Buffer::default();
        buf.push_at(Class::Record, line.clone(), t0);
        let mut sent = String::new();
        while let Some(batch) = buf.take_batch_at(t0 + ROLLUP_WINDOW) {
            sent.push_str(&batch);
        }
        assert_eq!(sent, line);
    }
}

#[test]
fn only_a_typed_build_summary_parses() {
    let ok = parse_build_summary(&summary("ok", "content", 12));
    assert_eq!(ok, Some(BuildSummary { trigger: "content", ok: true, total_ms: 12, cpu_ms: None, footprint_mb: None }));
    for line in [
        "[x][build][INFO] build.summary outcome=ok trigger=content total=12ms note=/Users/a/site\n",
        "[x][build][INFO] build.summary outcome=ok trigger=content total=12ms 'my site'\n",
        "[x][build][INFO] build.summary outcome=ok total=12ms\n",
        "[x][build][INFO] opened [/Users/alice/site] build.summary outcome=ok trigger=content total=12ms\n",
        "[x][build][INFO] build.summary outcome=ok trigger=content total=12ms page=my_first_post\n",
        "[x][build][INFO] build.summary outcome=ok trigger=content total=12ms site=garden.example\n",
        "[x][build][INFO] build.summary outcome=Users.alice trigger=content total=12ms\n",
    ] {
        assert_eq!(parse_build_summary(line), None, "{line}");
    }
}

#[test]
fn a_build_summary_with_a_reason_and_overlapping_phases_still_streams() {
    for (fields, total) in [
        ("reason=setting:color_scheme unattributed=-12ms", 40),
        ("reason=open unattributed=7ms", 41),
        ("reason=site-address unattributed=0ms", 42),
    ] {
        let line = format!("[2026-11-21][10:00:00][1][build][INFO] build.summary outcome=ok trigger=full changed=1 total={total}ms {fields} render_markdown=2ms\n");
        assert_eq!(parse_build_summary(&line), Some(BuildSummary { trigger: "full", ok: true, total_ms: total, cpu_ms: None, footprint_mb: None }), "{line}");
        let mut buf = Buffer::default();
        buf.push(Class::Record, line.clone());
        assert_eq!(buf.take_batch(), Some(line));
    }
    for line in [
        "[x][build][INFO] build.summary outcome=ok trigger=full total=12ms reason=/Users/a\n",
        "[x][build][INFO] build.summary outcome=ok trigger=full total=12ms reason=setting:My_Site\n",
        "[x][build][INFO] build.summary outcome=ok trigger=full total=12ms reason=setting:theme\n",
        "[x][build][INFO] build.summary outcome=ok trigger=full total=12ms reason=elsewhere\n",
        "[x][build][INFO] build.summary outcome=ok trigger=full total=-12ms\n",
        "[x][build][INFO] build.summary outcome=ok trigger=full total=12ms unattributed=--3ms\n",
    ] {
        assert_eq!(parse_build_summary(line), None, "{line}");
    }
}

#[test]
fn an_overlong_line_is_cut_to_fit_one_batch() {
    let mut buf = Buffer::default();
    buf.push(Class::CallSite, "é".repeat(MAX_BATCH_BYTES));
    let batch = buf.take_batch().unwrap();
    assert!(batch.len() <= MAX_BATCH_BYTES);
    assert!(batch.ends_with('\n'));
}

#[tokio::test]
async fn an_active_stream_sends_batches_in_sequence() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let sent = RefCell::new(Vec::<Batch>::new());
    let ok = |b: Batch| {
        sent.borrow_mut().push(b);
        async { Ok(()) }
    };

    s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await;
    shared.push_warn("built 12 pages");
    s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await;
    shared.push_warn("built 13 pages");
    let second = s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await;
    assert_eq!(second, BATCH_INTERVAL);

    let sent = sent.into_inner();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].lines, "built 12 pages\n");
    assert_eq!((sent[0].seq, sent[1].seq), (0, 1));
}

/// A failed batch waits out a growing back-off, but the loop still wakes every
/// minute, so a removed key or a closed folder is seen within one.
#[tokio::test(start_paused = true)]
async fn a_failed_batch_is_retried_first_with_growing_backoff() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let sent = RefCell::new(Vec::<(Batch, tokio::time::Instant)>::new());
    let fail = |b: Batch| {
        sent.borrow_mut().push((b, tokio::time::Instant::now()));
        async { Err(SendFailure::Retry("offline".to_string())) }
    };

    s.tick(StreamState::Active, shared.generation(), None, CALM, fail).await; // switches on; nothing buffered yet
    shared.push_warn("line 0");
    while sent.borrow().len() < 6 {
        let sleep = s.tick(StreamState::Active, shared.generation(), None, CALM, fail).await;
        shared.push_warn("a later line");
        assert!(sleep <= BATCH_INTERVAL, "slept {sleep:?}");
        tokio::time::advance(sleep).await;
    }
    let sent = sent.into_inner();
    let gaps: Vec<u64> = sent.windows(2).map(|w| (w[1].1 - w[0].1).as_secs()).collect();
    assert_eq!(gaps, [120, 240, 480, 900, 900]);
    assert!(sent.iter().all(|(b, _)| b.seq == 0 && b.lines == "line 0\n"), "the first batch is retried");

    tokio::time::advance(MAX_BACKOFF).await;
    let ok = |_b: Batch| async { Ok(()) };
    assert_eq!(s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await, BATCH_INTERVAL);
    assert!(s.retry.is_none(), "success clears the retry and its backoff");
}

#[tokio::test]
async fn removing_the_key_stops_sending_and_discards_what_was_not_sent() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let fail = |_b: Batch| async { Err(SendFailure::Retry("offline".to_string())) };
    s.tick(StreamState::Active, shared.generation(), None, CALM, fail).await;
    shared.push_warn("failed to send");
    s.tick(StreamState::Active, shared.generation(), None, CALM, fail).await;
    shared.push_warn("not yet sent");

    let sent = RefCell::new(0);
    let count = |_b: Batch| {
        *sent.borrow_mut() += 1;
        async { Ok(()) }
    };
    s.tick(StreamState::Off, shared.generation(), None, CALM, count).await;
    assert!(!shared.active.load(Ordering::Relaxed));

    // Re-enabled later: neither the failed batch nor the buffered line goes out.
    s.tick(StreamState::Active, shared.generation(), None, CALM, count).await;
    assert_eq!(*sent.borrow(), 0);
}

#[tokio::test]
async fn a_site_seta_refuses_stops_sending_until_its_state_changes() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let sent = RefCell::new(0);
    let refuse = |_b: Batch| {
        *sent.borrow_mut() += 1;
        async { Err(SendFailure::Refused("API error: 403".to_string())) }
    };
    s.tick(StreamState::Active, shared.generation(), None, CALM, refuse).await;
    shared.push_warn("first");
    s.tick(StreamState::Active, shared.generation(), None, CALM, refuse).await;
    assert_eq!(*sent.borrow(), 1);
    shared.push_warn("ignored while refused");
    for _ in 0..3 {
        s.tick(StreamState::Active, shared.generation(), None, CALM, refuse).await;
    }
    assert_eq!(*sent.borrow(), 1, "no request after a refusal");
    assert!(!shared.active.load(Ordering::Relaxed), "and nothing is captured");

    // A folder change clears it.
    shared.invalidate();
    s.tick(StreamState::Active, shared.generation(), None, CALM, refuse).await;
    shared.push_warn("after a change");
    s.tick(StreamState::Active, shared.generation(), None, CALM, refuse).await;
    assert_eq!(*sent.borrow(), 2);
}

#[tokio::test]
async fn a_failed_batch_never_crosses_to_the_next_folder() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let fail = |_b: Batch| async { Err(SendFailure::Retry("offline".to_string())) };
    s.tick(StreamState::Active, shared.generation(), None, CALM, fail).await;
    shared.push_warn("from folder A");
    s.tick(StreamState::Active, shared.generation(), None, CALM, fail).await;

    shared.invalidate(); // folder B opens; it streams too
    let sent = RefCell::new(Vec::<Batch>::new());
    let ok = |b: Batch| {
        sent.borrow_mut().push(b);
        async { Ok(()) }
    };
    s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await;
    shared.push_warn("from folder B");
    s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await;
    let sent = sent.into_inner();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].lines, "from folder B\n");
}

#[tokio::test]
async fn a_batch_read_before_a_change_is_dropped_not_retried() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let ok = |_b: Batch| async { Ok(()) };
    s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await;
    shared.push_warn("read before the stop");
    let stale = |_b: Batch| async { Err(SendFailure::Stale) };
    assert_eq!(s.tick(StreamState::Active, shared.generation(), None, CALM, stale).await, BATCH_INTERVAL, "no backoff");
    let sent = RefCell::new(0);
    let count = |_b: Batch| {
        *sent.borrow_mut() += 1;
        async { Ok(()) }
    };
    s.tick(StreamState::Active, shared.generation(), None, CALM, count).await;
    assert_eq!(*sent.borrow(), 0, "the stale batch is gone");
}

#[tokio::test]
async fn a_backlog_is_sent_without_waiting() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let ok = |_b: Batch| async { Ok(()) };
    s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await;
    for i in 0..(2 * MAX_BATCH_BYTES / 1024) {
        shared.push_warn(&format!("{i:04}{}", "x".repeat(1019)));
    }
    assert_eq!(s.tick(StreamState::Active, shared.generation(), None, CALM, ok).await, Duration::ZERO);
}

#[test]
fn a_folder_change_stops_capture_at_once_and_drops_what_was_buffered() {
    let shared = Shared::default();
    shared.start_capture(shared.generation());
    shared.push_warn("not yet sent");
    shared.invalidate();
    assert!(!shared.active.load(Ordering::Relaxed));
    assert!(shared.buffer().take_batch().is_none());
}

#[tokio::test]
async fn a_tick_whose_conditions_changed_streams_one_pressure_record() {
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let sent = RefCell::new(Vec::<Batch>::new());
    let ok = |b: Batch| {
        sent.borrow_mut().push(b);
        async { Ok(()) }
    };
    let hot = crate::system::resource_heartbeat::Conditions { thermal: "serious", ..CALM };
    for conditions in [CALM, CALM, hot, hot] {
        s.tick(StreamState::Active, shared.generation(), None, conditions, ok).await;
    }
    let sent = sent.into_inner();
    assert_eq!(sent.len(), 1, "unchanged ticks send nothing");
    assert_eq!(untimed(&sent[0].lines), "[support-stream] perf.pressure changed=thermal thermal=serious lpm=false memory=normal\n");
}

/// So a reader can order them against build and heartbeat lines.
#[tokio::test]
async fn perf_records_carry_the_log_lines_date_and_time() {
    let folder = tempfile::tempdir().unwrap();
    let shared = Shared::default();
    let mut s = streamer(&shared);
    let sent = RefCell::new(String::new());
    let ok = |b: Batch| {
        sent.borrow_mut().push_str(&b.lines);
        async { Ok(()) }
    };
    let hot = crate::system::resource_heartbeat::Conditions { thermal: "serious", ..CALM };
    s.tick(StreamState::Active, shared.generation(), Some(folder.path()), CALM, ok).await;
    s.tick(StreamState::Active, shared.generation(), Some(folder.path()), hot, ok).await;
    let mut rollup = BuildRollup::new(std::time::Instant::now());
    for i in [3, 40] {
        rollup.add(parse_build_summary(&summary("ok", "content", i)).unwrap(), summary("ok", "content", i));
    }
    let lines = sent.into_inner() + &rollup.lines()[0];
    let stamped =
        regex::Regex::new(r"^\[\d{4}-\d\d-\d\d\]\[\d\d:\d\d:\d\d\]\[support-stream\] perf\.(session|pressure|builds) ").unwrap();
    assert_eq!(lines.lines().count(), 3, "{lines}");
    for line in lines.lines() {
        assert!(stamped.is_match(line), "{line}");
        let digit_run = line.split(|c: char| !c.is_ascii_digit()).map(str::len).max().unwrap_or(0);
        assert!(digit_run < 13, "{line}");
    }
}

#[test]
fn a_batch_names_the_build_its_call_sites_point_into() {
    assert_eq!(stream_version("0.15.29", true, "0123456789abcdef", true), "0.15.29", "a release is its tag");
    assert_eq!(stream_version("0.15.29", false, "0123456789abcdef", false), "0.15.29+0123456789");
    assert_eq!(stream_version("0.15.29", false, "0123456789abcdef", true), "0.15.29+0123456789.dirty");
}

#[tokio::test]
async fn a_test_builds_batches_are_never_read_as_a_release() {
    let shared = Shared::default();
    let folder = site("[support]\nstream_logs = true\n");
    let mut s = streamer(&shared);
    let version = RefCell::new(String::new());
    let send = |b: Batch| {
        *version.borrow_mut() = b.version;
        async { Ok(()) }
    };
    s.tick(StreamState::Active, shared.generation(), Some(folder.path()), CALM, send).await;
    let version = version.into_inner();
    assert!(version.starts_with(&format!("{}+", env!("CARGO_PKG_VERSION"))), "{version}");
}

/// The gate in front of both readers: text a log argument filled reaches
/// neither a crash report's breadcrumbs nor the stream.
#[test]
fn a_planted_title_reaches_neither_a_crash_report_nor_the_stream() {
    const TITLE: &str = "Leaving the harbour";
    const FAILED_DEPLOY: &str = "deploy.summary outcome=error target=plugin total=12ms";
    let shared: &'static Shared = Box::leak(Box::default());
    shared.start_capture(shared.generation());
    let ring = std::sync::Arc::new(crate::diagnostics::DiagRing::new(100));
    let (_, logger) = tauri_plugin_log::fern::Dispatch::new()
        .format(crate::diagnostics::format_line)
        .chain(crate::diagnostics::diag_dispatch(ring.clone()))
        .chain(dispatch(shared))
        .into_log();
    let sent = crate::sentry_integration::tests::envelopes(|| {
        use log::Level::*;
        log_at(&*logger, Warn, "moss", format_args!("could not read {}.md", std::hint::black_box(TITLE)));
        log_at(&*logger, Warn, "moss", format_args!("site config has no title"));
        log_at(&*logger, Info, "moss", format_args!("Document opened: ~/Site/{}.md", std::hint::black_box(TITLE)));
        log_at(&*logger, Info, DEPLOY, format_args!("push_site ok: url=https://mira.example/{}", std::hint::black_box(TITLE)));
        log_at(&*logger, Info, DEPLOY, format_args!("{FAILED_DEPLOY} error={}", std::hint::black_box(TITLE)));
        log_at(&*logger, Info, DEPLOY, format_args!("{FAILED_DEPLOY} refusal_kind=mira.example"));
        log_at(&*logger, Info, DEPLOY, format_args!("{FAILED_DEPLOY}"));
        log_at(&*logger, Info, BUILD, format_args!("build.summary outcome=ok trigger=full total=12ms"));
        log_at(&*logger, Info, "plugin", format_args!("[plugin console] {}", std::hint::black_box(TITLE)));
        for line in ["write POST", "read GET", "not-read", "closed published"] {
            log_at(&*logger, Info, "copy", format_args!("substack {line}"));
        }
        log_at(&*logger, Error, "plugin", format_args!("[plugin console] {}", std::hint::black_box(TITLE)));
        log_at(&*logger, Error, "webview:x@http://localhost:4321/Leaving the harbour/:1:1", format_args!("{}", std::hint::black_box(TITLE)));
        crate::sentry_integration::capture_constant("the test's report");
    });
    let batch = shared.buffer().take_batch_at(std::time::Instant::now() + IDLE_FLUSH).unwrap();
    assert!(ring.snapshot().iter().any(|e| e.msg.contains(TITLE)), "Send Logs keeps the text");
    assert_eq!(sent.len(), 1);
    for (reader, text) in [("crash report", &sent[0]), ("stream", &batch)] {
        assert!(!text.contains(TITLE) && !text.contains("mira.example"), "{reader}: {text}");
        assert!(!text.contains("substack"), "a send's lines stay in the local log: {reader}: {text}");
        assert!(text.contains("at moss::build::pages:42 site config has no title"), "{reader}: {text}");
        assert!(text.contains("build.summary outcome=ok"), "{reader}: {text}");
        assert!(text.contains(FAILED_DEPLOY), "{reader}: {text}");
    }
}
