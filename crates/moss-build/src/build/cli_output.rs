//! What a `moss build` says on the terminal, and how many problems it said.
//!
//! A `println!` replacement that cannot kill the process when its output pipe
//! closes, the panic hook that ends a command quietly when a plain print does,
//! and the per-build count of problems that `--strict` turns into an exit code.
//! The count lives here because it is only correct if every problem line goes
//! through the macro that bumps it.

use std::sync::atomic::{AtomicUsize, Ordering};

/// Write one status/progress line, **swallowing any write error**.
///
/// This is for the CLI's *own* human-readable output (`start_cli_build`
/// messages, the `crate::build::stdout_sink()` progress stream) — the direct
/// `eprintln!` calls, distinct from the `tauri-plugin-log` sink that
/// [`crate::diagnostics::stdout_target`] wraps. Same hazard, same fix: an
/// `eprintln!` that hits a closed stderr pipe (`moss build | head`, a
/// disconnected harness) panics, which ends the build or, on a thread nothing
/// catches on, the whole process. Routing through `writeln!` and discarding
/// the `Result` makes a closed pipe a no-op.
///
/// Split from [`eprint_status_line`] so the swallow is unit-testable against
/// a writer that always fails.
pub(crate) fn write_status_line(mut w: impl std::io::Write, args: std::fmt::Arguments<'_>) {
    let _ = writeln!(w, "{args}");
}

/// The exit status of a command whose output was closed under it: what a shell
/// reports for a process ended by SIGPIPE (128 + 13).
pub const CLOSED_OUTPUT_STATUS: i32 = 141;

/// End the process quietly, with [`CLOSED_OUTPUT_STATUS`], when a `println!` or
/// `eprintln!` finds its output closed (`moss guide | head`), instead of
/// panicking and reporting a crash.
///
/// A panic hook rather than the default SIGPIPE action, because moss writes to
/// child processes' stdin and that action would kill moss whenever a child
/// exits without reading. Install it after any reporting hook, so it runs
/// first. Command-line entry points only: a window must not quit because the
/// terminal that launched it closed.
pub fn exit_quietly_on_closed_output() {
    // Only a closed pipe: any other failed print (a full disk under `> out.json`)
    // keeps its panic, so the truncated output is not passed off as a clean stop.
    #[cfg(unix)]
    const CLOSED_PIPE_ERRORS: &[i32] = &[libc::EPIPE];
    #[cfg(windows)]
    const CLOSED_PIPE_ERRORS: &[i32] = &[109, 232]; // ERROR_BROKEN_PIPE, ERROR_NO_DATA
    #[cfg(not(any(unix, windows)))]
    const CLOSED_PIPE_ERRORS: &[i32] = &[];
    let closed_pipe: Vec<String> =
        CLOSED_PIPE_ERRORS.iter().map(|&code| std::io::Error::from_raw_os_error(code).to_string()).collect();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("");
        // std's own message for a failed `print!`/`eprint!`: "failed printing to <stream>: <error>".
        let failed_print = message.starts_with("failed printing to stdout: ") || message.starts_with("failed printing to stderr: ");
        if failed_print && closed_pipe.iter().any(|error| message.ends_with(error.as_str())) {
            std::process::exit(CLOSED_OUTPUT_STATUS);
        }
        previous(info);
    }));
}

/// Broken-pipe-safe replacement for `eprintln!` in the CLI build path.
/// Prefer the [`cli_eprintln!`] macro at call sites.
pub fn eprint_status_line(args: std::fmt::Arguments<'_>) {
    // A problem is `note_cli_problem()` followed by its line on the same thread,
    // so this is the one place the problem's text is at hand.
    if PENDING_PROBLEM.with(|p| p.take()) {
        let line = args.to_string();
        if !LOGGING_RECORDED.with(std::cell::Cell::get) {
            RECORDING.with(|r| r.borrow_mut().as_mut().map(|(_, problems)| problems.push(Problem::Printed(line.clone()))));
        }
        let first_time = with_printed(|p| {
            let since_take = p.total - p.taken;
            since_take > p.lines.len() || !p.lines.iter().skip(p.lines.len() - since_take).any(|l| *l == line)
        });
        if quiet_now() {
            // Held problem, not yet counted: a repeat of one already shown is dropped,
            // a new one is shown and counted.
            if !first_time {
                return;
            }
            count_problem();
        }
        if quiet_now() || !LOGGING_RECORDED.with(std::cell::Cell::get) {
            in_build(|b| b.lines.push(line.clone()));
        }
        with_printed(|p| {
            p.total += 1;
            if p.lines.len() == PRINTED_KEPT {
                p.lines.pop_front();
            }
            p.lines.push_back(line);
        });
    } else if quiet_now() {
        return;
    }
    write_status_line(std::io::stderr(), args);
}

thread_local! {
    /// A problem was noted on this thread and its line has not been printed yet.
    static PENDING_PROBLEM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Inside [`recorded_problems`]: how many problems were noted on this
    /// thread, and each one as it was reported.
    static RECORDING: std::cell::RefCell<Option<(usize, Vec<Problem>)>> = const { std::cell::RefCell::new(None) };
    /// A [`log_warn_problem!`] record is being logged; it is already recorded,
    /// so the line the CLI logger prints for it is not recorded again.
    static LOGGING_RECORDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// One build problem as it was reported, so it can be reported again the same way.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Problem {
    /// A [`cli_warn!`] line.
    Printed(String),
    /// A [`log_warn_problem!`] record, which a host's own logger may take.
    Logged { target: String, text: String },
}

impl Problem {
    pub(crate) fn report(&self) {
        match self {
            Problem::Printed(line) => cli_warn!("{line}"),
            Problem::Logged { target, text } => record_logged_problem(target, text, || log::warn!(target: target.as_str(), "{text}")),
        }
    }
}

/// [`log_warn_problem!`]: count the problem with the line the CLI logger prints
/// for it, so a host's own logger taking the record loses nothing, then `log` it.
pub(crate) fn record_logged_problem(target: &str, text: &str, log: impl FnOnce()) {
    note_cli_problem();
    // Under `quiet` the line is kept when it is printed, if it is new.
    if !quiet_now() {
        in_build(|b| b.lines.push(format!("[WARN] {}: {text}", target.trim_end_matches("#counted"))));
    }
    RECORDING.with(|r| r.borrow_mut().as_mut().map(|(_, problems)| problems.push(Problem::Logged { target: target.to_owned(), text: text.to_owned() })));
    LOGGING_RECORDED.with(|l| l.set(true));
    log();
    LOGGING_RECORDED.with(|l| l.set(false));
}

/// Run `f`, returning with its value the problems it reported on this thread,
/// each of which [`Problem::report`] reports again. `None` when a problem was
/// noted here without being reported here, so the list would under-report.
pub(crate) fn recorded_problems<R>(f: impl FnOnce() -> R) -> (R, Option<Vec<Problem>>) {
    struct Restore(Option<(usize, Vec<Problem>)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            RECORDING.with(|r| *r.borrow_mut() = self.0.take());
        }
    }
    let outer = Restore(RECORDING.with(|r| r.replace(Some((0, Vec::new())))));
    let value = f();
    let (noted, lines) = RECORDING.with(|r| r.replace(None)).unwrap_or_default();
    drop(outer);
    (value, (noted == lines.len()).then_some(lines))
}

#[cfg(not(test))]
static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// Per thread under test, for the reason `CLI_PROBLEMS` is.
#[cfg(test)]
thread_local! {
    static QUIET: std::sync::atomic::AtomicBool = const { std::sync::atomic::AtomicBool::new(false) };
}

fn set_quiet(on: bool) {
    #[cfg(not(test))]
    QUIET.store(on, Ordering::Relaxed);
    #[cfg(test)]
    QUIET.with(|q| q.store(on, Ordering::Relaxed));
}

fn quiet_now() -> bool {
    #[cfg(not(test))]
    return QUIET.load(Ordering::Relaxed);
    #[cfg(test)]
    QUIET.with(|q| q.load(Ordering::Relaxed))
}

/// Holds the CLI's status lines and problem count silent until dropped, then
/// restores what it replaced, so an inner guard leaves an outer one in force.
pub struct Quiet {
    was: bool,
}

impl Drop for Quiet {
    fn drop(&mut self) {
        set_quiet(self.was);
    }
}

/// Silence the status lines `cli_eprintln!` prints, and every problem line that
/// repeats one already printed, for a pass that re-renders what an earlier pass
/// already reported. A problem whose text is new is still printed and counted.
///
/// The text is compared as printed, so two problems that differ only by a
/// timestamp or a counter would both show. A problem that is noted and then
/// never printed (its log level filtered out) is not counted under `quiet`.
pub fn quiet() -> Quiet {
    PENDING_PROBLEM.with(|p| p.set(false));
    let was = quiet_now();
    set_quiet(true);
    Quiet { was }
}

/// Drop-in for `eprintln!` in CLI status/progress output that must not abort
/// the app on a closed stderr pipe. Same formatting syntax as `eprintln!`.
#[macro_export]
macro_rules! cli_eprintln {
    ($($arg:tt)*) => {
        $crate::build::cli_output::eprint_status_line(std::format_args!($($arg)*))
    };
}
pub use crate::cli_eprintln;

/// Per-build count of problems printed via [`cli_warn!`]. A "problem" here is
/// a warning printed straight to stderr through `cli_eprintln!` — those lines
/// never pass through `log`/`crate::diagnostics::diag_ring`, so this counter is
/// the only thing that can tell [`print_cli_build_result`] whether the build it
/// is about to summarize as "complete" actually had any. `Relaxed` is enough:
/// this is a plain counter, not a synchronization point with other memory.
///
/// Two counts: every problem this process has counted, which only grows, and
/// that count when the last closing line took it. A build's seal judges its
/// own problems from the first, whatever closing lines print meanwhile.
#[cfg(not(test))]
static CLI_PROBLEMS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

// Unit tests count per thread instead. The test harness runs every test on its
// own fresh thread, all in one process, and dozens of tests drive code that
// logs an intended problem, so a process-wide count let one test's warning land
// inside another test's assertion. Each counting test calls the code it checks
// on its own thread, so its thread's count is exactly its own. The one blind
// spot: a problem logged from a worker thread the test spawned (rayon,
// `spawn_blocking`) is not seen by that test.
#[cfg(test)]
thread_local! {
    static CLI_PROBLEMS: [AtomicUsize; 2] = const { [AtomicUsize::new(0), AtomicUsize::new(0)] };
}

#[cfg(not(test))]
fn with_problem_count<R>(f: impl FnOnce(&[AtomicUsize; 2]) -> R) -> R {
    f(&CLI_PROBLEMS)
}

#[cfg(test)]
fn with_problem_count<R>(f: impl FnOnce(&[AtomicUsize; 2]) -> R) -> R {
    CLI_PROBLEMS.with(f)
}

// The last build's page, partial and note counts for the closing line, held the
// same way as the problem count (a process atomic, a per-thread one under test)
// so a second build in one process never reads the first one's. Pages are
// stored plus one so zero means "no build recorded".
#[cfg(not(test))]
static CLI_BUILT: [AtomicUsize; 3] = [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)];
#[cfg(test)]
thread_local! {
    static CLI_BUILT: [AtomicUsize; 3] = const { [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)] };
}

#[cfg(not(test))]
fn with_built<R>(f: impl FnOnce(&[AtomicUsize; 3]) -> R) -> R {
    f(&CLI_BUILT)
}
#[cfg(test)]
fn with_built<R>(f: impl FnOnce(&[AtomicUsize; 3]) -> R) -> R {
    CLI_BUILT.with(f)
}

/// Record how many pages the build rendered and how many partials (pages that
/// only fill a slot, so have no URL) it skipped.
pub fn note_built(pages: usize, partials: usize) {
    with_built(|b| {
        b[0].store(pages + 1, Ordering::Relaxed);
        b[1].store(partials, Ordering::Relaxed);
    });
}

/// Record that one advisory note was printed. A note is advice the author may
/// act on but that is never a failure: it is printed as `[NOTE]`, counted here
/// for the closing line, and left out of the problem count `--strict` reads.
pub fn note_cli_note() {
    with_built(|b| b[2].fetch_add(1, Ordering::Relaxed));
}

fn take_built() -> Option<(usize, usize, usize)> {
    with_built(|b| {
        let pages = b[0].swap(0, Ordering::Relaxed);
        let partials = b[1].swap(0, Ordering::Relaxed);
        let notes = b[2].swap(0, Ordering::Relaxed);
        pages.checked_sub(1).map(|p| (p, partials, notes))
    })
}

/// Record that one CLI-visible problem line was printed. Called by
/// [`cli_warn!`] and [`log_warn_problem!`] — never call this directly and
/// print separately, or the count can drift from what was actually shown.
pub fn note_cli_problem() {
    PENDING_PROBLEM.with(|p| p.set(true));
    RECORDING.with(|r| r.borrow_mut().as_mut().map(|(noted, _)| *noted += 1));
    // Under `quiet`, counting waits for the line: a problem the first pass
    // already printed is dropped, a new one is counted when it is printed.
    if quiet_now() {
        return;
    }
    count_problem();
}

/// Count one problem for the process, and for the build it was reported in;
/// one reported outside any build's scope is counted as unattributed instead.
fn count_problem() {
    with_problem_count(|n| n[0].fetch_add(1, Ordering::Relaxed));
    // Not in unit tests: their parallel tests' unscoped problems are never their own.
    if in_build(|b| b.counted += 1).is_none() && !cfg!(test) {
        UNATTRIBUTED.fetch_add(1, Ordering::Relaxed);
    }
}

/// One build's problems: how many it counted, and the line of each it printed.
#[derive(Debug, Default)]
pub(crate) struct BuildProblems {
    counted: usize,
    lines: Vec<String>,
}

/// Problems counted where no build's scope reached (a worker thread no build
/// handed its scope to). Any build running meanwhile may have reported them.
static UNATTRIBUTED: AtomicUsize = AtomicUsize::new(0);

fn in_build<R>(f: impl FnOnce(&mut BuildProblems) -> R) -> Option<R> {
    let collector = crate::build::phase::current_collector()?;
    let mut telemetry = collector.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    Some(f(&mut telemetry.problems))
}

/// The problem lines this process has printed: how many, how many when the
/// count was last taken, and the last [`PRINTED_KEPT`] of them. Under
/// `quiet` a line already printed since the take is dropped; a build that
/// ends at its entry prints its seal's again. Process-wide, because the
/// passes of a build print their problems on different threads; per thread
/// under test, for the reason `CLI_PROBLEMS` is.
struct Printed {
    total: usize,
    taken: usize,
    lines: std::collections::VecDeque<String>,
}
const PRINTED_KEPT: usize = 1000;
const NONE_PRINTED: Printed = Printed { total: 0, taken: 0, lines: std::collections::VecDeque::new() };

#[cfg(not(test))]
static PRINTED: std::sync::Mutex<Printed> = std::sync::Mutex::new(NONE_PRINTED);

#[cfg(test)]
thread_local! {
    static PRINTED: std::cell::RefCell<Printed> = const { std::cell::RefCell::new(NONE_PRINTED) };
}

fn with_printed<R>(f: impl FnOnce(&mut Printed) -> R) -> R {
    #[cfg(not(test))]
    return f(&mut PRINTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    #[cfg(test)]
    PRINTED.with(|p| f(&mut p.borrow_mut()))
}

/// The build a seal belongs to, and where its problems and the unattributed
/// count stood when it began; empty outside any build's scope. It holds the
/// build itself because the seal may run after the build's scope has ended.
#[derive(Clone, Debug, Default)]
pub(crate) struct ProblemMark(Option<(crate::build::phase::PhaseCollector, usize, usize, usize)>);

pub(crate) fn problem_mark() -> ProblemMark {
    let collector = crate::build::phase::current_collector();
    ProblemMark(collector.and_then(|c| {
        let (counted, printed) = in_build(|b| (b.counted, b.lines.len()))?;
        Some((c, counted, printed, UNATTRIBUTED.load(Ordering::Relaxed)))
    }))
}

/// The problem lines the marked build printed since its mark; `None` when they
/// may not be all of its problems: a problem went unattributed meanwhile, or
/// there is no build to read.
pub(crate) fn problems_since(mark: &ProblemMark) -> Option<Vec<String>> {
    let (collector, counted, printed, unattributed) = mark.0.as_ref()?;
    let b = &collector.lock().unwrap_or_else(std::sync::PoisonError::into_inner).problems;
    let clean = b.counted - counted == b.lines.len() - printed && UNATTRIBUTED.load(Ordering::Relaxed) == *unattributed;
    clean.then(|| b.lines[*printed..].to_vec())
}

/// The problem lines printed since the last take, oldest first: what `build
/// --json` lists. At most the last [`PRINTED_KEPT`].
pub(crate) fn printed_since_take() -> Vec<String> {
    with_printed(|p| {
        let since = (p.total - p.taken).min(p.lines.len());
        p.lines.iter().skip(p.lines.len() - since).cloned().collect()
    })
}

/// The problems counted since the last take, which moves the mark: each build
/// (and each `--watch` rebuild) reports only its own.
pub fn take_cli_problems() -> usize {
    with_printed(|p| p.taken = p.total);
    with_problem_count(|n| {
        let now = n[0].load(Ordering::Relaxed);
        now.saturating_sub(n[1].fetch_max(now, Ordering::Relaxed))
    })
}

/// Drop-in for `cli_eprintln!` at call sites that report a build *problem*
/// (a warning the user or an agent should notice) rather than routine status.
/// Bumps [`CLI_PROBLEMS`] and then prints exactly the same way
/// `cli_eprintln!` would — the count and the line are the same event by
/// construction, so they cannot disagree.
///
/// This macro alone never passes through `log` (see [`log_warn_problem!`]'s
/// doc), which is why the double-print bug happened: a call site that also
/// wanted the `log` stream hand-wrote a `log::warn!` beside it and printed
/// the same warning twice. A NEW problem call site almost always wants
/// `log_warn_problem!` instead — reach for this one only when the log stream
/// is genuinely not wanted for this warning.
macro_rules! cli_warn {
    ($($arg:tt)*) => {{
        $crate::build::cli_output::note_cli_problem();
        $crate::build::cli_output::eprint_status_line(std::format_args!($($arg)*))
    }};
}
pub(crate) use cli_warn;

/// A build problem that must reach **both** surfaces: the `log` stream (so the
/// diag ring, Send Logs and Sentry breadcrumbs carry it) and the problem count
/// `--strict` decides its exit code from.
///
/// Neither existing macro can do this. `cli_warn!` writes straight to stderr
/// and never passes through `log` (module docs above), so a diagnostic routed
/// through it vanishes from the ring. A bare `log::warn!` prints but is
/// invisible to `--strict`.
///
/// Unresolved wikilinks and asset references sat in that second gap: moss's own
/// guidance tells an agent to add `--strict` as its self-check, and moss's hard
/// rules make `[[wikilink]]` the only sanctioned way to write a link or embed an
/// image — so the single most likely authoring mistake in a moss site printed a
/// `[WARN]` line and still exited 0. Found by an agent-surface audit,
/// 2026-08-06.
macro_rules! log_warn_problem {
    (target: $target:literal, $($arg:tt)*) => {
        $crate::build::cli_output::log_warn_problem!(@ concat!($target, "#counted"), $($arg)*)
    };
    (@ $target:expr, $($arg:tt)*) => {{
        let text = format!($($arg)*);
        $crate::build::cli_output::record_logged_problem($target, &text, || log::warn!(target: $target, "{text}"));
    }};
    ($($arg:tt)*) => {
        $crate::build::cli_output::log_warn_problem!(@ concat!(module_path!(), "#counted"), $($arg)*)
    };
}
pub(crate) use log_warn_problem;

/// Advice that is printed but never a failure: a finding that may be wrong
/// because moss cannot see everything that serves the site (a dead root-
/// relative link may be answered by a proxy or redirect in front of moss).
/// The record rides at `warn` so the default CLI log level shows it, and its
/// `#note` target suffix makes [`log_line_for`] print `[NOTE]`, keep it out of
/// the `--strict` problem count and tally it for the closing line.
macro_rules! log_note {
    ($($arg:tt)*) => {
        log::warn!(target: concat!(module_path!(), "#note"), $($arg)*)
    };
}
pub(crate) use log_note;

/// Report a finished CLI build: the pipeline's own summary, then the problem
/// count if there was one.
///
/// One line the user also needs is deliberately NOT printed here — where a
/// coding agent should read to orient itself in this project. moss writes that
/// guidance during the build, and an agent has no reason to open a dot
/// directory it did not create, so something must say where it is; but "where
/// the guidance lives" is a fact about the CLI's own installation
/// (`cli::agents::sync` resolves it from `current_exe()` and `$HOME`), not
/// about the build that just ran. Each CLI entry point prints it immediately
/// after calling this — see `startup::headless` and `lib::run_cli_build`.
///
/// **Returns the problem count it took**, and that return value is the only
/// way to learn it. [`take_cli_problems`] moves its mark, so by the time this
/// function returns another take reads zero — a caller that decides `--strict`'s
/// exit code by calling `take_cli_problems()` *after* this would always see 0
/// and `--strict` would be green forever. Decide the exit code from the value
/// returned here.
#[must_use = "the returned problem count is the only surviving copy — --strict's exit code depends on it"]
pub fn print_cli_build_result(message: &str, strict: bool, unwritten: bool) -> usize {
    let n = take_cli_problems();
    let built = take_built();
    if unwritten {
        cli_eprintln!("Build failed: the site was not written.");
        return n;
    }
    cli_eprintln!("{}", message);
    if let Some((pages, partials, notes)) = built {
        cli_eprintln!("{}", built_summary_line(pages, partials, n, notes));
    }
    if let Some(line) = problem_summary_line(n, strict) {
        cli_eprintln!("{}", line);
    }
    n
}

/// The closing line of every build, clean or not, so "nothing was wrong" is
/// distinguishable from "nothing was checked": `Built 12 pages (3
/// skipped) · 0 problems`, with ` · 1 note` appended only when there are
/// notes. It deliberately lacks the `moss: ` prefix agents grep for problems.
pub(crate) fn built_summary_line(pages: usize, partials: usize, problems: usize, notes: usize) -> String {
    let noun = |n: usize, one: &str, many: &str| if n == 1 { one.to_string() } else { many.to_string() };
    let skipped = if partials == 0 { String::new() } else { format!(" ({partials} skipped)") };
    let notes = if notes == 0 { String::new() } else { format!(" · {notes} {}", noun(notes, "note", "notes")) };
    format!(
        "Built {pages} {}{skipped} · {problems} {}{notes}",
        noun(pages, "page", "pages"),
        noun(problems, "problem", "problems")
    )
}

/// The one-line problem summary, or `None` when a clean build should stay
/// silent.
///
/// Pure so the wording — singular/plural, and which of the two endings the
/// `--strict` flag earns — is unit-testable without capturing stderr. An agent
/// greps for the leading `moss: `, so that prefix is load-bearing: it is what
/// separates this line from the build's own status chatter on the same stream.
pub(crate) fn problem_summary_line(n: usize, strict: bool) -> Option<String> {
    if n == 0 {
        return None;
    }
    let noun = if n == 1 { "problem" } else { "problems" };
    let ending = if strict {
        "failing because --strict was requested"
    } else {
        "the site was still generated"
    };
    Some(format!("moss: {n} {noun} reported above — {ending}."))
}

#[cfg(test)]
#[path = "cli_output_tests.rs"]
mod tests;

// ─── The headless process logger (crossed from the desktop app's startup path) ─

/// The only `log::Log` a headless build ever installs.
///
/// The app's `tauri_plugin_log` is built inside the `tauri::Builder` chain a
/// headless build skips, and moss-cli has no such chain at all — without this,
/// both run with `log`'s default no-op logger and every `log::warn!` under
/// `build/` (including `log_warn_problem!`, whose entire purpose is to reach
/// both this stream and the `--strict` problem counter) is formatted, then
/// discarded. A disposable, stderr-only sink scoped to the one
/// process the CLI runs.
struct HeadlessLogger {
    level: log::LevelFilter,
}

impl log::Log for HeadlessLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        if let Some((line, counts)) = log_line_for(record) {
            if counts {
                note_cli_problem();
            } else if record.target().ends_with("#note") {
                note_cli_note();
            }
            cli_eprintln!("{}", line);
        }
    }

    fn flush(&self) {}
}

/// What one `log::Record` earns: the line to print (`None` drops it
/// entirely) and whether it counts toward `--strict`. Pulled out of the
/// `log::Log` impl so the decision is testable without installing a
/// process-global logger.
///
/// usvg/resvg (the SVG-rasterization crates moss vendors for favicons, OG
/// cards and math-fallback PNGs) log through this same global `log` facade.
/// A line like `usvg::parser::units: Invalid 'font-size' value: 'huge'.`
/// names no moss file on its own — but which of the three call sites fired
/// it is knowable: [`suppress_renderer_warnings`] is held for the two that
/// rasterize a SVG moss generated itself (the OG card, a math-fallback PNG),
/// so a renderer warning arriving while it is held is dropped from both the
/// printed list and the count (the same call `svg_util::strip_media_queries`
/// already makes for usvg's `@media` warning specifically), and one arriving
/// while it is NOT held is exactly `site_meta::favicon::generate_favicons`
/// rasterizing an author's own SVG — attributed to that file, printed, and
/// counted, rather than left uncounted like before.
fn log_line_for(record: &log::Record) -> Option<(String, bool)> {
    if is_dependency_svg_renderer_warning(record) {
        if renderer_warnings_suppressed() {
            return None;
        }
        return Some((
            format!("[{}] assets/favicon.svg: {}", record.level(), record.args()),
            true,
        ));
    }
    // Every printed `[WARN]` is a problem, whichever call site wrote it: a bare
    // `log::warn!` used to print and not count, so `--strict` and the closing
    // summary disagreed with the screen. `log_warn_problem!` has already counted
    // its own line and says so in the target suffix, which is not printed.
    let target = record.target();
    // A note is for the site's author, who has no use for the module that wrote it.
    if target.ends_with("#note") {
        return Some((format!("[NOTE] {}", record.args()), false));
    }
    let (target, counted) = match target.strip_suffix("#counted") {
        Some(plain) => (plain, true),
        None => (target, false),
    };
    Some((
        format!("[{}] {}: {}", record.level(), target, record.args()),
        record.level() == log::Level::Warn && !counted,
    ))
}

/// Whether `record` came from usvg or resvg.
///
/// A namespace match (`target == dep` or `target` starts with `"dep::"`),
/// never a substring one — a crate that merely starts with the same letters
/// (`usvgutil`, say) is a different crate and must not be swept up.
fn is_dependency_svg_renderer_warning(record: &log::Record) -> bool {
    const DEPENDENCIES: [&str; 2] = ["usvg", "resvg"];
    record.level() == log::Level::Warn
        && DEPENDENCIES.iter().any(|dep| {
            let target = record.target();
            target == *dep || target.starts_with(dep) && target[dep.len()..].starts_with("::")
        })
}

thread_local! {
    /// True while rendering one of moss's OWN generated SVGs through
    /// usvg/resvg (the OG card, a math-fallback PNG) — never while
    /// rasterizing an author-supplied one. See [`suppress_renderer_warnings`].
    static SUPPRESS_RENDERER_WARNINGS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn renderer_warnings_suppressed() -> bool {
    SUPPRESS_RENDERER_WARNINGS.with(std::cell::Cell::get)
}

/// Silence usvg/resvg warnings for the lifetime of the returned guard —
/// wrap every call that rasterizes a moss-GENERATED SVG (never an
/// author-supplied one) in `let _s = suppress_renderer_warnings();`. Such a
/// warning names no moss file (`HeadlessLogger::log`'s doc explains why), so
/// it is dropped rather than printed uncounted.
///
/// Restores the PREVIOUS value on drop rather than hard-resetting to
/// `false`, so a nested call (none exist today) cannot un-suppress an outer
/// one, and drops it even if the wrapped render call panics.
pub(crate) fn suppress_renderer_warnings() -> impl Drop {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            SUPPRESS_RENDERER_WARNINGS.with(|c| c.set(self.0));
        }
    }
    Guard(SUPPRESS_RENDERER_WARNINGS.with(|c| c.replace(true)))
}

/// `MOSS_LOG_LEVEL` parsing for the headless path, defaulting to `Warn`.
///
/// A quieter default than the GUI's (Debug in a dev build, Info in release)
/// is deliberate — CLI stderr is output an agent or a script reads, not a log
/// pane a developer opens on demand. `Warn` is also the level
/// `log_warn_problem!` and the `[phase]` hang-detector traces are pitched at,
/// so the default is exactly the level that keeps the log stream and the
/// `--strict` counter working, with `MOSS_LOG_LEVEL` still available to turn
/// the rest back on.
fn headless_log_level() -> log::LevelFilter {
    match std::env::var("MOSS_LOG_LEVEL").ok().as_deref() {
        Some("error") => log::LevelFilter::Error,
        Some("warn") => log::LevelFilter::Warn,
        Some("info") => log::LevelFilter::Info,
        Some("debug") | Some("trace") => log::LevelFilter::Debug,
        _ => log::LevelFilter::Warn,
    }
}

static INSTALL_HEADLESS_LOGGER: std::sync::Once = std::sync::Once::new();

/// Install [`HeadlessLogger`] once per process. Idempotent so a `--watch`
/// rebuild loop (which re-enters the pipeline, not this function) and any
/// future second call cannot race `log::set_boxed_logger`'s single-assignment
/// contract.
pub fn install_headless_logger() {
    INSTALL_HEADLESS_LOGGER.call_once(|| {
        let level = headless_log_level();
        log::set_max_level(level);
        let _ = log::set_boxed_logger(Box::new(HeadlessLogger { level }));
    });
}

/// Shared prologue of every CLI build entry point (the app binary's
/// `moss build` and moss-cli): folder existence checks plus the unowned-site
/// guard, exiting non-zero on refusal. Exists so the two `main`s cannot
/// drift on what a buildable folder is.
pub fn preflight_cli_build(folder_path: &str) {
    let path = std::path::Path::new(folder_path);
    if !path.exists() {
        cli_eprintln!("Error: Folder does not exist: {}", folder_path);
        std::process::exit(1);
    }
    if !path.is_dir() {
        cli_eprintln!("Error: Path is not a directory: {}", folder_path);
        std::process::exit(1);
    }
    if let Err(msg) = crate::cli::site_guard::guard_cli_open(folder_path, "build") {
        cli_eprintln!("Error: {msg}");
        std::process::exit(1);
    }
    cli_eprintln!("Building website from: {}", folder_path);
}

/// Shared epilogue of a CLI build the pipeline returned from: drain-print the
/// result (printing DRAINS the problem counter — the returned count is the only
/// surviving copy) and print the agent-guidance pointer. Returns the problem
/// count for the caller's strict-mode exit decision. Serve/watch behaviour
/// stays with the caller — it is host policy, not build epilogue.
///
/// An `unwritten` build says so in place of its result: the pipeline's
/// message and the summary describe a site that is not there.
pub fn finish_cli_build(message: &str, folder: &str, strict: bool, unwritten: bool) -> usize {
    let problems = print_cli_build_result(message, strict, unwritten);
    crate::cli::agents::sync::print_guidance_pointer(std::path::Path::new(folder));
    problems
}

/// Waits out the folder's ui-bound background tasks (the picture batch) and
/// says when they are done. A process about to exit or publish awaits it; a
/// serving process runs it beside the watcher, which must see an edit while
/// the batch still runs.
pub async fn wait_for_background_tasks(session: Option<&std::sync::Arc<crate::system::folder_session::FolderSession>>) {
    if let Some(session) = session {
        if session.has_ui_bound() {
            cli_eprintln!("Waiting for background tasks...");
            while session.has_ui_bound() {
                if session.cancel.is_cancelled() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            cli_eprintln!("Background tasks complete");
        }
    }
}
