//! The one gate for what leaves the computer without the person sending it:
//! the support stream and crash-report breadcrumbs both send only what
//! [`admit`] returns. Free text leaves only through Send Logs.
use std::sync::OnceLock;

/// The resource heartbeat's target, which is also its module's default
/// target, so a record there streams only when it parses as a heartbeat. It
/// says only that moss is running, so the stream holds heartbeats for company.
pub(super) const HEARTBEAT: &str = crate::system::resource_heartbeat::TARGET;
/// moss-build's targets for its typed records (`build.summary`,
/// `deploy.summary`). Other INFO lines share them, so a line there streams
/// only when it parses whole as one of moss's records.
pub(super) const BUILD: &str = "build";
pub(super) const DEPLOY: &str = "deploy";

/// How a log record may leave, by its target and level, never its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// A typed record: a `build.summary` is folded into a rollup or streamed
    /// as written, a `deploy.summary` streams as written.
    Record,
    /// A line on the heartbeat's target: streamed as written when it parses
    /// as a heartbeat, but alone it waits for company.
    Heartbeat,
    /// A warning or error: streamed as its module and line, plus its message
    /// only when that is a compile-time constant, once per batch with
    /// ` count=N` for N repeats. The batch's version names the source a
    /// reader maps `module:line` back to its format string with.
    CallSite,
    /// A frontend warning or error: streamed as its target alone when that
    /// is a position in the app's bundle, otherwise as `webview`.
    Webview,
    /// Stays in the local log.
    Local,
}

pub(super) fn classify(target: &str, level: log::Level) -> Class {
    match level {
        log::Level::Error | log::Level::Warn if crate::diagnostics::target_label(target) == "webview" => Class::Webview,
        log::Level::Error | log::Level::Warn => Class::CallSite,
        log::Level::Info if target == HEARTBEAT => Class::Heartbeat,
        log::Level::Info if target == BUILD || target == DEPLOY => Class::Record,
        _ => Class::Local,
    }
}

/// Whether `message` is a heartbeat: `Resource heartbeat: `
/// followed only by a known state for `cadence`, `thermal` and `memory`,
/// known words for `ran`, quantities for the heartbeat's own keys, and the
/// `(N% of Ns)` aside.
fn is_heartbeat(message: &str) -> bool {
    use crate::system::resource_heartbeat::{is_ran_word, QUANTITY_KEYS};
    let Some(fields) = message.strip_prefix("Resource heartbeat: ") else { return false };
    fields.split(' ').all(|token| match token.split_once('=') {
        Some(("cadence", v)) => matches!(v, "Live" | "Background"),
        Some(("thermal", v)) => matches!(v, "nominal" | "fair" | "serious" | "critical" | "unknown"),
        Some(("memory", v)) => matches!(v, "normal" | "warn" | "critical" | "unknown"),
        Some(("ran", v)) => v == "none" || v.split('+').all(is_ran_word),
        Some((key, v)) => QUANTITY_KEYS.contains(&key) && is_quantity(v),
        None => token == "of" || token.strip_prefix('(').or(token.strip_suffix(')')).is_some_and(is_quantity),
    })
}

/// A decimal number with an optional `MB`, `s` or `%`.
fn is_quantity(v: &str) -> bool {
    let n = ["MB", "s", "%"].into_iter().find_map(|unit| v.strip_suffix(unit)).unwrap_or(v);
    n.splitn(2, '.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// `target` when it is `webview:<function>@<script>:<line>:<column>` and the
/// script is a file in the app's own `assets/`, served from its own origin
/// (`tauri://localhost` on macOS, `http(s)://tauri.localhost` elsewhere);
/// otherwise `webview`. The log plugin builds the target from the caller's
/// stack, so any page that can call it puts its own address there.
fn bundle_position(target: &str) -> &str {
    static SCRIPT: OnceLock<regex::Regex> = OnceLock::new();
    let script_shape = SCRIPT.get_or_init(|| {
        regex::Regex::new(
            r"^(?:tauri://localhost|https?://tauri\.localhost)/assets/[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*\.js:[0-9]+:[0-9]+$",
        )
        .expect("a valid pattern")
    });
    let in_bundle = target.strip_prefix("webview:").and_then(|at| at.split_once('@')).is_some_and(|(function, script)| {
        function.bytes().all(|b| b.is_ascii_alphanumeric() || b"_$.<>".contains(&b)) && script_shape.is_match(script)
    });
    if in_bundle { target } else { crate::diagnostics::target_label(target) }
}

/// A log record as it may leave: nothing a format argument filled, except
/// the fields of a record moss's own parser accepted whole.
pub(crate) struct Admitted<'a> {
    pub class: Class,
    /// As printed; a frontend target keeps only a position in the app's bundle.
    pub target: &'a str,
    pub text: String,
}

/// What of `record` may leave, or `None`. `message` is its line without
/// moss's prefix; `constant` is [`crate::diagnostics::constant_message`].
pub(crate) fn admit<'a>(record: &'a log::Record, message: &str, constant: Option<&'static str>) -> Option<Admitted<'a>> {
    let class = classify(record.target(), record.level());
    let target = crate::diagnostics::target_label(record.target());
    let (target, text) = match class {
        Class::Local => return None,
        Class::Webview => (bundle_position(record.target()), String::new()),
        Class::CallSite => {
            let site = format!("at {}:{}", record.module_path().unwrap_or("?"), record.line().unwrap_or(0));
            (target, constant.map_or(site.clone(), |text| format!("{site} {text}")))
        }
        Class::Record => {
            moss_build::build::record::parse(message)?;
            (target, message.to_string())
        }
        Class::Heartbeat if is_heartbeat(message) => (target, message.to_string()),
        Class::Heartbeat => return None,
    };
    Some(Admitted { class, target, text })
}
