//! Sentry error/crash tracking integration for moss.
//!
//! # Design
//!
//! Sentry is initialised **once** in [`init`], early in `lib::run()`, before
//! any other state is set up. The [`sentry::ClientInitGuard`] returned by
//! `sentry::init()` MUST live for the whole process lifetime — dropping it
//! flushes the queue and stops sending. We leak it via a `OnceCell<ClientInitGuard>`
//! rather than storing it in Tauri state (state is torn down on exit, which is
//! the wrong moment to flush). Leaking a ~40-byte guard is inconsequential.
//!
//! # Build-provenance gate
//!
//! Crash reporting is **opt-in at build time**: [`init`] returns without ever
//! calling `sentry::init` unless the binary was produced by the release
//! workflow (`release.yml` sets `MOSS_RELEASE_BUILD=1`, `build.rs` bakes it
//! in) — so dev clones, CI test jobs, and test-spawned binaries have no
//! transport threads and structurally zero crash-reporting network I/O
//! (dev builds would otherwise flood the production crash reporter). Such a
//! build can be pointed at a stand-in with `MOSS_CRASH_REPORTING=<its DSN>`;
//! a release build ignores that.
//!
//! Build provenance decides *whether the reporter exists*; the answer below
//! decides *whether it sends*.
//!
//! # The person's answer
//!
//! Nothing is sent until the person has said yes to the launcher's question
//! ([`consent_enabled`], which the support log stream reads too).
//! `before_send` drops an event made before that or after a no; a dropped
//! event is never kept for later. The SDK counts the drops, and that number
//! goes with the next report sent after a yes.
//!
//! # What a report may hold
//!
//! [`keep_named`] builds a new event from named keys, so a field nobody named
//! does not leave. Breadcrumbs are made only by the gate in
//! `log_report/gate.rs`; a panic carries its location, and its message only
//! when that is a compile-time constant. [`capture_constant`] is the one other
//! way to make a report.
//!
//! # Panic hook composition
//!
//! [`sentry_panic::PanicIntegration`] is in the list in [`integrations`]. It
//! installs its own panic hook on top of the existing chain. Because
//! `panic_hook::install()` is called BEFORE `sentry_integration::init()`, the
//! hook chain at runtime is:
//!
//! ```text
//! sentry-panic (outermost) → moss panic_hook → OS default
//! ```
//!
//! sentry-panic calls `std::panic::take_hook()` internally (same as
//! `panic_hook::install()`), then calls the previous hook — so the moss
//! `panic_hook` fires second and the OS default fires third. All three fire on
//! every panic; none is skipped.

use std::sync::atomic::{AtomicBool, Ordering};

use sentry::protocol::{Breadcrumb, Context, DeviceContext, Event, Exception, Frame, Level, OsContext, RuntimeContext, Stacktrace};

/// DSN of the self-hosted crash reporter for the moss Tauri app.
/// Public — embedded in both Rust and injected for the JS frontend.
/// Errors only; no tracing/performance.
const SENTRY_DSN: &str =
    "https://c5fbac6a40644782b51c049a34dc8a10@bugsink.mosspub.com/1";

/// The person's answer, as it holds now. `AppConfig.send_reports` is where it
/// is kept; this follows it from launch.
static CONSENT: AtomicBool = AtomicBool::new(false);

/// True when this binary was produced by the release workflow (`build.rs`
/// bakes `MOSS_RELEASE_BUILD=1` from the workflow env; every other build —
/// dev, CI test jobs — gets `"0"`).
fn is_release_build() -> bool {
    env!("MOSS_RELEASE_BUILD") == "1"
}

/// Where this build reports, or nowhere; also what the app shell is given
/// (system/window.rs).
pub fn dsn() -> Option<String> {
    dsn_from(is_release_build(), std::env::var("MOSS_CRASH_REPORTING").ok())
}

fn dsn_from(release_build: bool, stand_in: Option<String>) -> Option<String> {
    if release_build {
        return Some(SENTRY_DSN.to_string());
    }
    stand_in.filter(|dsn| dsn.parse::<sentry::types::Dsn>().is_ok())
}

/// The Sentry `environment` for events from this binary.
fn environment_from(release_build: bool) -> &'static str {
    if release_build {
        "production"
    } else {
        "development"
    }
}

/// Initialise crash reporting.
///
/// Call once, **early** in `lib::run()` — before panic hook and Tauri builder.
/// The returned guard is leaked intentionally: dropping it would flush and
/// close the Sentry client, which must not happen until process exit.
pub fn init() {
    use std::sync::OnceLock;
    static GUARD: OnceLock<sentry::ClientInitGuard> = OnceLock::new();

    let Some(dsn) = dsn() else { return };
    let guard = sentry::init((dsn, options()));

    // Leak the guard so it lives until process exit.
    let _ = GUARD.set(guard);

    sentry::configure_scope(tag_build);
}

/// Group events by exact commit and build type; the same source as Send
/// Logs' `is_official_build`.
fn tag_build(scope: &mut sentry::Scope) {
    let sha = env!("GIT_SHA");
    scope.set_tag("git_sha", sha.get(..8).unwrap_or(sha));
    scope.set_tag("official_build", is_release_build().to_string());
}

fn options() -> sentry::ClientOptions {
    sentry::ClientOptions {
        release: sentry::release_name!(),
        // Splits prod from escape-hatch traffic in the crash reporter; "development"
        // is only reachable with a stand-in's DSN.
        environment: Some(environment_from(is_release_build()).into()),
        integrations: integrations(),
        default_integrations: false,
        before_send: Some(std::sync::Arc::new(|event| {
            if !consent_enabled() {
                return None;
            }
            keep_named(event)
        })),
        // Errors and panics only: the Cargo features carry no tracing or sessions.
        ..Default::default()
    }
}

/// The SDK's default integrations with moss's own panic extractor. They are
/// listed because `apply_defaults` puts its own `PanicIntegration` first, and
/// the first one found is used.
fn integrations() -> Vec<std::sync::Arc<dyn sentry::Integration>> {
    use sentry::integrations::{backtrace, contexts, panic};
    vec![
        std::sync::Arc::new(contexts::ContextIntegration::default()),
        std::sync::Arc::new(panic::PanicIntegration::default().add_extractor(panic_event)),
        std::sync::Arc::new(backtrace::ProcessStacktraceIntegration),
    ]
}

/// The exception types moss makes; [`keep_named`] drops a report with any other.
const PANIC: &str = "panic";
const REPORT: &str = "report";

fn panic_event(info: &std::panic::PanicHookInfo<'_>) -> Option<Event<'static>> {
    let at = info.location().map_or_else(
        || "at <other>".to_string(),
        |l| format!("at {}:{}:{}", source_file(l.file()), l.line(), l.column()),
    );
    // `panic!` with arguments carries a `String`; only a literal is `&'static str`.
    let value = match info.payload().downcast_ref::<&'static str>() {
        Some(message) => format!("{at} {message}"),
        None => at,
    };
    Some(event_of(PANIC, value, Level::Fatal, sentry::integrations::backtrace::current_stacktrace()))
}

/// Report `message`, which is compile-time text: a report holds nothing else.
pub fn capture_constant(message: &'static str) {
    sentry::capture_event(event_of(REPORT, message.to_string(), Level::Error, None));
}

fn event_of(ty: &str, value: String, level: Level, stacktrace: Option<Stacktrace>) -> Event<'static> {
    Event {
        exception: vec![Exception { ty: ty.into(), value: Some(value), stacktrace, ..Default::default() }].into(),
        level,
        ..Default::default()
    }
}

/// A source path from its last `src` folder on, led by the crate's
/// `name-version` in the registry. What comes before is a build machine's
/// folder.
fn source_file(path: &str) -> String {
    static SOURCE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let source = SOURCE.get_or_init(|| {
        regex::Regex::new(r"^(?:[A-Za-z0-9_-]+-[0-9]+\.[0-9]+[A-Za-z0-9.+-]*/)?src/[A-Za-z0-9_./-]+\.rs$").expect("a valid pattern")
    });
    let path = moss_core::slug::normalize_separators(path);
    let parts: Vec<&str> = path.split('/').collect();
    let src = parts.iter().rposition(|part| *part == "src");
    let from = |at: Option<usize>| parts.get(at?..).map(|tail| tail.join("/")).filter(|tail| source.is_match(tail));
    from(src.and_then(|at| at.checked_sub(1))).or_else(|| from(src)).unwrap_or_else(|| "<other>".to_string())
}

/// `event` rebuilt from the keys a report may hold, or `None`, which drops it,
/// when an exception is not one moss made. Runs inside the panic hook, where a
/// second panic aborts the app, so nothing here can panic.
fn keep_named(event: Event<'static>) -> Option<Event<'static>> {
    let exceptions = event.exception.values.into_iter().map(|e| {
        matches!(e.ty.as_str(), PANIC | REPORT).then(|| Exception {
            ty: e.ty,
            value: e.value,
            stacktrace: e.stacktrace.map(|st| Stacktrace { frames: st.frames.into_iter().map(keep_frame).collect(), ..Default::default() }),
            ..Default::default()
        })
    });
    let exceptions: Vec<_> = exceptions.collect::<Option<_>>()?;
    if exceptions.is_empty() {
        return None;
    }
    let tags = event.tags.into_iter().filter(|(k, _)| matches!(k.as_str(), "git_sha" | "official_build")).collect();
    let contexts = event.contexts.into_iter().filter_map(|(key, context)| {
        let context = keep_context(&key, context)?;
        Some((key, context))
    }).collect();
    let breadcrumbs: Vec<_> = event.breadcrumbs.values.into_iter().map(|b| Breadcrumb { data: Default::default(), ..b }).collect();
    Some(Event {
        event_id: event.event_id,
        level: event.level,
        timestamp: event.timestamp,
        platform: event.platform,
        release: event.release,
        environment: event.environment,
        sdk: event.sdk,
        exception: exceptions.into(),
        breadcrumbs: breadcrumbs.into(),
        tags,
        contexts,
        ..Default::default()
    })
}

fn keep_frame(frame: Frame) -> Frame {
    Frame {
        function: frame.function,
        filename: frame.abs_path.or(frame.filename).map(|f| source_file(&f)),
        lineno: frame.lineno,
        in_app: frame.in_app,
        ..Default::default()
    }
}

fn keep_context(key: &str, context: Context) -> Option<Context> {
    match (key, context) {
        ("os", Context::Os(os)) => {
            Some(OsContext { name: os.name, version: os.version, build: os.build, kernel_version: os.kernel_version, ..Default::default() }.into())
        }
        ("device", Context::Device(d)) => Some(DeviceContext { family: d.family, model: d.model, arch: d.arch, ..Default::default() }.into()),
        ("rust", Context::Runtime(r)) => Some(RuntimeContext { name: r.name, version: r.version, ..Default::default() }.into()),
        _ => None,
    }
}

/// Follow a new answer; the next event reads it.
pub fn update_consent(yes: bool) {
    CONSENT.store(yes, Ordering::Relaxed);
}

/// Whether the person has said yes to sending crash reports and the log stream.
pub fn consent_enabled() -> bool {
    CONSENT.load(Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Held by whoever reads or sets the process-wide flag.
    static FLAG: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn test_builds_are_not_release_builds() {
        // cargo test never sets MOSS_RELEASE_BUILD, so build.rs bakes "0" —
        // the reporter must not exist in any dev/CI/test binary.
        assert!(
            !is_release_build(),
            "MOSS_RELEASE_BUILD must be baked as 0 outside the release workflow"
        );
    }

    #[test]
    fn only_a_release_reports_to_production() {
        let stand_in = "http://key@127.0.0.1:9/1".to_string();
        assert_eq!(dsn_from(true, None).as_deref(), Some(SENTRY_DSN));
        assert_eq!(dsn_from(true, Some(stand_in.clone())).as_deref(), Some(SENTRY_DSN));
        assert_eq!(dsn_from(false, Some(stand_in.clone())), Some(stand_in));
        assert_eq!(dsn_from(false, None), None);
        assert_eq!(dsn_from(false, Some("force".into())), None);
    }

    #[test]
    fn environment_follows_build_provenance() {
        assert_eq!(environment_from(true), "production");
        assert_eq!(environment_from(false), "development");
    }

    #[test]
    fn init_binds_no_client_when_gate_is_closed() {
        // A real sentry::init() would bind a client to the current Hub.
        init();
        assert!(
            sentry::Hub::current().client().is_none(),
            "init() must not call sentry::init() when the build-provenance gate is closed"
        );
    }

    #[test]
    fn nothing_is_sent_without_a_yes_and_a_yes_releases_nothing_older() {
        {
            let _flag = FLAG.lock().unwrap_or_else(|e| e.into_inner());
            assert!(!consent_enabled(), "moss starts with no yes");
        }
        let sent = envelopes(|| {
            update_consent(false);
            capture_constant("without a yes");
            update_consent(true);
            capture_constant("after a yes");
        });
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("after a yes") && !sent[0].contains("without a yes"), "{}", sent[0]);
    }

    /// Run `f` with the process-wide answer at `yes`, and put it back.
    pub(crate) fn with_consent<T>(yes: bool, f: impl FnOnce() -> T) -> T {
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) { update_consent(self.0) }
        }
        let _flag = FLAG.lock().unwrap_or_else(|e| e.into_inner());
        let _restore = Restore(consent_enabled());
        update_consent(yes);
        f()
    }

    /// Every envelope the SDK sends while `f` runs, as the JSON that would
    /// leave, from the options `init` uses. The answer is yes at the start.
    pub(crate) fn envelopes(f: impl FnOnce()) -> Vec<String> {
        use std::sync::{Arc, Mutex};
        #[derive(Default)]
        struct Kept(Mutex<Vec<String>>);
        impl sentry::Transport for Kept {
            fn send_envelope(&self, envelope: sentry::Envelope) {
                let mut out = Vec::new();
                envelope.to_writer(&mut out).unwrap();
                self.0.lock().unwrap().push(String::from_utf8(out).unwrap());
            }
        }
        let kept = Arc::new(Kept::default());
        let opts = sentry::apply_defaults(sentry::ClientOptions {
            dsn: Some("https://key@crash.example.com/1".parse().unwrap()),
            transport: Some(Arc::new(kept.clone())),
            server_name: Some("mira-laptop".into()),
            ..options()
        });
        let client = Arc::new(sentry::Client::with_options(opts));
        let hub = Arc::new(sentry::Hub::new(Some(client), Arc::default()));
        hub.configure_scope(tag_build);
        with_consent(true, || sentry::Hub::run(hub, f));
        let sent = std::mem::take(&mut *kept.0.lock().unwrap());
        sent
    }

    const TITLE: &str = "Leaving the harbour";

    #[test]
    fn a_panic_reports_where_it_was_and_only_a_constant_message() {
        let formatted = envelopes(|| {
            let _ = std::panic::catch_unwind(|| panic!("cannot open {}", std::hint::black_box(TITLE)));
        });
        assert_eq!(formatted.len(), 1);
        let here = r#""value":"at src/sentry_integration.rs:"#;
        assert!(formatted[0].contains(here), "{}", formatted[0]);
        assert!(!formatted[0].contains(TITLE), "{}", formatted[0]);

        let constant = envelopes(|| {
            let _ = std::panic::catch_unwind(|| panic!("the preview is gone"));
        });
        assert!(constant[0].contains(here) && constant[0].contains(" the preview is gone\""), "{}", constant[0]);
    }

    #[test]
    fn only_named_keys_leave() {
        let sent = envelopes(|| {
            sentry::configure_scope(|scope| {
                scope.set_tag("title", TITLE);
                scope.set_extra("page", TITLE.into());
                scope.set_user(Some(sentry::User { username: Some(TITLE.into()), ..Default::default() }));
                scope.set_transaction(Some(TITLE));
                scope.set_fingerprint(Some(&[TITLE]));
                let other = || [(TITLE.to_string(), TITLE.into())].into_iter().collect::<sentry::protocol::Map<_, _>>();
                scope.set_context("os", OsContext { name: Some("macOS".into()), other: other(), ..Default::default() });
                scope.set_context("device", DeviceContext { name: Some(TITLE.into()), arch: Some("arm64".into()), other: other(), ..Default::default() });
                scope.set_context("rust", RuntimeContext { name: Some("rustc".into()), other: other(), ..Default::default() });
                scope.set_context("page", Context::Other(other()));
                scope.set_context("second-os", OsContext { name: Some(TITLE.into()), ..Default::default() });
            });
            sentry::add_breadcrumb(Breadcrumb { message: Some("kept".into()), data: [("page".to_string(), TITLE.into())].into_iter().collect(), ..Default::default() });
            let frame = Frame {
                function: Some("open".into()),
                abs_path: Some("/Users/mira/repos/moss/src/open.rs".into()),
                filename: Some(TITLE.into()),
                package: Some(TITLE.into()),
                context_line: Some(TITLE.into()),
                pre_context: vec![TITLE.into()],
                vars: [("page".to_string(), TITLE.into())].into_iter().collect(),
                lineno: Some(7),
                ..Default::default()
            };
            let mut event = event_of(REPORT, "boom".into(), Level::Error, Some(Stacktrace { frames: vec![frame], ..Default::default() }));
            let exc = event.exception.values.first_mut().unwrap();
            exc.module = Some(TITLE.into());
            exc.mechanism = Some(sentry::protocol::Mechanism {
                ty: TITLE.into(),
                data: [("page".to_string(), TITLE.into())].into_iter().collect(),
                ..Default::default()
            });
            event.message = Some(TITLE.into());
            event.logger = Some(TITLE.into());
            event.culprit = Some(TITLE.into());
            event.request = Some(sentry::protocol::Request { query_string: Some(TITLE.into()), ..Default::default() });
            event.threads = vec![sentry::protocol::Thread { name: Some(TITLE.into()), ..Default::default() }].into();
            event.modules = [(TITLE.to_string(), TITLE.to_string())].into_iter().collect();
            sentry::capture_event(event);
        });
        assert_eq!(sent.len(), 1);
        for leak in [TITLE, "mira"] {
            assert!(!sent[0].contains(leak), "{leak}: {}", sent[0]);
        }
        for kept in ["boom", "kept", "macOS", "arm64", "rustc", "src/open.rs", "\"lineno\":7", "git_sha", "official_build"] {
            assert!(sent[0].contains(kept), "{kept}: {}", sent[0]);
        }
    }

    #[test]
    fn a_report_moss_did_not_make_is_dropped() {
        let sent = envelopes(|| {
            sentry::capture_message(TITLE, Level::Error);
            sentry::capture_error(&std::io::Error::other(TITLE));
        });
        assert!(sent.is_empty(), "{sent:?}");
    }

    #[test]
    fn a_source_path_starts_at_its_last_src_folder() {
        for (path, want) in [
            ("src/open.rs", "src/open.rs"),
            ("crates/moss-desktop/src/startup/open.rs", "src/startup/open.rs"),
            ("/Users/mira/repos/moss/src-tauri/src/open.rs", "src/open.rs"),
            ("/Users/mira/src/open.rs", "src/open.rs"),
            ("/Users/mira/src/moss/crates/build/src/a/b.rs", "src/a/b.rs"),
            ("/Users/mira/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/ureq-3.0.1/src/agent.rs", "ureq-3.0.1/src/agent.rs"),
            (r"C:\Users\mira\moss\src\open.rs", "src/open.rs"),
            ("/Users/mira/Leaving the harbour.rs", "<other>"),
        ] {
            assert_eq!(source_file(path), want);
        }
    }

    /// A report made anywhere else could carry text past [`keep_named`].
    #[test]
    fn reports_and_breadcrumbs_are_made_in_one_place_each() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found: Vec<String> = walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
            .filter(|e| {
                let text = std::fs::read_to_string(e.path()).unwrap_or_default();
                text.contains("sentry::") && (text.contains("capture_message") || text.contains("capture_error") || text.contains("capture_event") || text.contains("add_breadcrumb"))
            })
            .map(|e| e.path().strip_prefix(&root).unwrap().display().to_string())
            .collect();
        found.sort();
        assert_eq!(found, ["diagnostics.rs", "sentry_integration.rs"]);
    }
}
