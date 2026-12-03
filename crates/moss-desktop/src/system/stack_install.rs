//! Machine-scoped acquisition of the OnionPress stack.
//!
//! The stack executor (`moss_build::system::stack_exec`) acquires and stages the
//! bundle (steps 2-3); this module drives it and owns the rest — plugin declaration,
//! `start`, progress, locking, recovery. A "stack" is an external app bundle
//! (OnionPress.app) moss stages under `~/.moss/stacks/` — the `~/.moss/bin` precedent,
//! user-owned, no admin, then runs.
//!
//! The pipeline:
//! 1. Read the pinned DMG url + sha256 from the OnionPress plugin's own `contributes.stack`
//!    declaration (see [`pin::declared_stack`]), OR a local `.dmg` from [`LOCAL_DMG_ENV`].
//! 2. Acquire the artifact, through [`stack_exec::obtain`].
//! 3. Extract and stage it, through [`stack_exec::stage`].
//! 4. Drive `Contents/MacOS/onionpress start` (long-running first run; progress
//!    by tailing `~/.onionpress/*.log`).
//!
//! There is deliberately no step 5: the menu bar app owns ordinary lifecycle
//! (Start/Stop/Restart, logs, settings, backups, updates, its own uninstall)
//! and the launcher already starts it in `ensure_menubar_running()`; a second
//! launch from here only races it. See the note above [`bring_up`].
//!
//! moss owns the outcome the user asked for (the site is live), installing the
//! stack, publishing to it and removing its staged copy; it does not own the
//! stack's ordinary lifecycle, so there is no Stop command (see the note above
//! [`onionpress_uninstall`]). Only once the stack has demonstrably failed to
//! recover its own serving state may moss drive a recovery, through the verbs
//! OnionPress already exposes: [`recover`], whose entire surface is
//! [`recovery_argv`]. The policy that decides when lives in
//! [`crate::system::stack_serving`]; this module supplies the mechanism. moss
//! mints no onion keys on any path.
//!
//! Progress is reported through a machine-scoped [`DetachedScope`]
//! (`DetachedKind::StackInstall { channel_id }`, `DetachedOwner::Machine`) whose
//! snapshot the [`crate::system::detached_registry::spawn_frontend_forwarder`]
//! pumps to the frontend, keyed by channel id.
//!
//! Three invariants hold across the whole module:
//!
//! - **One install at a time, on the MACHINE.** Install, ensure-ready,
//!   uninstall and recovery are all IPC-reachable and write the same
//!   machine-scoped paths, so all four take [`install_lock`] — a `flock` on a
//!   file beside the stack dir, so a `moss deploy` in another process is
//!   excluded too — and the bundle is assembled at a scratch path and ROTATED
//!   into place. See
//!   [`moss_build::system::stack_exec::layout::incoming_path`] and
//!   [`moss_build::deploy::stack_activity`].
//! - **No unbounded child.** Every subprocess goes through
//!   [`run_bounded_with_tick`], which drains both pipes on their own threads,
//!   stops the child's whole PROCESS GROUP at a deadline, and bounds the
//!   collection of its output separately. Piping without draining deadlocks on
//!   a full pipe buffer; waiting without a deadline hangs the Tauri command
//!   that called it; and killing only the direct child leaves a grandchild
//!   holding the pipes open forever.
//! - **The admin password outlives an uninstall.** It is stored beside the
//!   stack dir, never inside it, because uninstall removes the stack dir while
//!   preserving the site. See [`wp_credentials_path_in`].
//!
//! Everything I/O + macOS-specific (hdiutil, cp, subprocess) is gated behind the
//! live path; the pure pieces (manifest parse, path derivation, re-discovery,
//! hdiutil-output parse, name validation, CLI-JSON parse, start-progress
//! estimate) are unit-tested below.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::build::assets::download::check_disk_space;
use crate::system::detached_registry::{
    DetachedKind, DetachedOwner, DetachedRegistry, DetachedScope, DetachedStepDetail,
};

use moss_build::deploy::stack_activity;
use moss_build::system::stack_exec;

use crate::system::bounded_command::{inherit_env, run_bounded, InheritedEnv};
#[cfg(any(target_os = "macos", test))]
use crate::system::bounded_command::BoundedOutput;
#[cfg(target_os = "macos")]
use crate::system::bounded_command::run_bounded_with_tick;

mod staged;
pub use staged::{staged_install, StagedInstall};
use staged::{clear_installed_stamp, write_installed_stamp};
// Kept as `InstalledStamp` for now; a later change removes the alias.
pub use moss_build::plugins::install::registry_client::receipt::{
    is_placeholder_sha256, Origin, Receipt as InstalledStamp,
};

mod pin;
pub use pin::declared_stack;
use moss_build::plugins::contributions::stack::StackContribution;
#[cfg(test)]
#[path = "stack_install/exec_parity_tests.rs"]
mod exec_parity_tests;

mod obtain;
use obtain::{obtain_stack_artifact, DmgSource};

mod wp_credentials;
#[cfg(test)]
use wp_credentials::parse_stored_password;
#[cfg(target_os = "macos")]
use wp_credentials::wp_credentials_path_migrated;
pub use wp_credentials::{legacy_wp_credentials_path, wp_credentials_path_in};
#[cfg(any(target_os = "macos", test))]
use wp_credentials::{
    record_wp_password, wp_password_for_setup, SetupOutcome, WpPassword, WP_ADMIN_EMAIL,
    WP_ADMIN_USER,
};

/// The only stack channel moss knows how to acquire today — and the deploy
/// plugin id a publish to it routes through, which is why the string is owned
/// one crate down: `deploy::plugin_push` reads it to take the publish lease,
/// and a terminal publish cannot see this crate.
pub use moss_build::deploy::stack_activity::ONIONPRESS as ONIONPRESS_CHANNEL_ID;

/// Env var pointing `install_channel_stack` at a LOCAL `.dmg` (dev/demo path):
/// when set to an existing file, moss skips the network download + sha256 verify
/// and mounts that DMG directly. Lets the whole flow be exercised before the
/// fork publishes its release DMG.
pub const LOCAL_DMG_ENV: &str = "MOSS_ONIONPRESS_LOCAL_DMG";

/// Disk headroom required before an install (DMG bytes + extracted app).
const REQUIRED_DISK_BYTES: u64 = 600 * 1024 * 1024;

/// Loopback ports the receiver may listen on. MUST mirror `RECEIVER_PORTS` in
/// the registry's `plugins/onionpress/src/constants.ts` — a multi-user OnionPress install
/// offsets the port by +10000 per additional macOS user.
const RECEIVER_PORTS: &[u16] = &[8080, 18080, 28080, 38080, 48080];
/// MUST mirror `RECEIVER_API_PATH` in the same contract file.
const RECEIVER_API_PATH: &str = "/wp-json/onionpress/v1";

// ============================================================================
// Paths + re-discovery
// ============================================================================

/// `~/.moss/stacks/onionpress`
pub fn onionpress_stack_dir() -> Result<PathBuf, String> {
    Ok(stack_exec::layout::stacks_root()?.join("onionpress"))
}

/// The staged `.app` inside a stack base dir. Delegates to
/// [`stack_binary_path`], which is the one place this file resolves the
/// bundle, so the two cannot drift apart (extraction lands under
/// `bundle_root`; joining `stack_dir` directly would never find it).
pub fn staged_app_path(stack_dir: &Path) -> PathBuf {
    // `stack_binary_path` is always `<app>/Contents/MacOS/onionpress`.
    stack_binary_path(stack_dir)
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("stack_binary_path always has Contents/MacOS/onionpress under the app")
        .to_path_buf()
}

/// The stack binary inside a staged `.app`. Delegates to
/// [`moss_build::system::stack_exec::layout::binary_path`] against the
/// bundled OnionPress declaration — the same `executable` string and the
/// same `bundle_root` the install pipeline itself resolves — rather than
/// joining `stack_dir` directly.
pub fn stack_binary_path(stack_dir: &Path) -> PathBuf {
    declared_stack(None)
        .and_then(|stack| stack_exec::layout::binary_path(stack_dir, &stack).ok())
        .unwrap_or_else(|| {
            // No bundled OnionPress manifest at all — should not happen in a
            // built binary. Keep resolving under the SAME fixed root
            // `stack_exec::layout::bundle_root` names, rather than silently
            // falling back to `stack_dir` and reintroducing the split.
            stack_dir
                .join("bundle")
                .join("OnionPress.app")
                .join("Contents")
                .join("MacOS")
                .join("onionpress")
        })
}

/// Runs the staged launcher script as its own process. moss does not pin it, so
/// it gets what a terminal program needs and none of the user's other variables
/// (`SSH_AUTH_SOCK`, tokens).
fn launcher_command(bin: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(bin);
    inherit_env(&mut cmd, InheritedEnv::Tools);
    cmd
}

/// Re-discovery: "installed" == the staged `.app` exists on disk. Registry state
/// is in-memory and gone after a restart; disk is the source of truth. On launch
/// moss re-discovers from here — it does NOT re-download or re-start.
pub fn is_installed(stack_dir: &Path) -> bool {
    staged_app_path(stack_dir).is_dir()
}

// ============================================================================
// Name rules (mirror OnionHome / onionnames_client.py)
// ============================================================================

/// 5–40 chars, `^[A-Za-z0-9][A-Za-z0-9._-]*[A-Za-z0-9]$`, not all-numeric.
/// Validated client-side (here) as well as by the CLI, so a bad name fails fast
/// without spawning the binary.
pub fn validate_onion_name(name: &str) -> Result<(), String> {
    let bytes = name.as_bytes();
    let len = bytes.len();
    if len < 5 || len > 40 {
        return Err("Name must be 5–40 characters".to_string());
    }
    let is_edge = |b: u8| b.is_ascii_alphanumeric();
    let is_mid = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-');
    if !is_edge(bytes[0]) || !is_edge(bytes[len - 1]) {
        return Err("Name must start and end with a letter or digit".to_string());
    }
    if !bytes.iter().all(|&b| is_mid(b)) {
        return Err("Name may only contain letters, digits, '.', '_' or '-'".to_string());
    }
    if bytes.iter().all(|b| b.is_ascii_digit()) {
        return Err("Name cannot be all-numeric".to_string());
    }
    Ok(())
}

// ============================================================================
// onionname CLI JSON shapes + parsers
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct NameSuggestion {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct NameCheck {
    pub available: bool,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// False when the registry could not be REACHED, so `available: false`
    /// means "unknown", not "taken". Derived by moss from `reason` — the CLI
    /// flattens both cases into `available: false`. Defaults true so a plain
    /// answer is treated as authoritative.
    #[serde(default = "yes")]
    pub reachable: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct NameRegister {
    pub ok: bool,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub suggestions: Option<Vec<String>>,
}

/// The CLI prints ONE JSON line to stdout; pick the LAST line that looks like a
/// JSON object, so any leading log noise is tolerated.
fn last_json_line(stdout: &str) -> Result<&str, String> {
    stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with('{'))
        .ok_or_else(|| format!("no JSON line in onionname output: {stdout:?}"))
}

pub fn parse_name_suggest(stdout: &str) -> Result<NameSuggestion, String> {
    serde_json::from_str(last_json_line(stdout)?)
        .map_err(|e| format!("bad `onionname suggest` JSON: {e}"))
}

pub fn parse_name_check(stdout: &str) -> Result<NameCheck, String> {
    let mut check: NameCheck = serde_json::from_str(last_json_line(stdout)?)
        .map_err(|e| format!("bad `onionname check` JSON: {e}"))?;
    // Re-expand what the CLI flattened: an unreachable registry is "unknown",
    // never "taken". Only a negative answer can be a transport failure — a
    // positive one was necessarily answered.
    if !check.available && is_unreachable_reason(&check.reason) {
        check.reachable = false;
    }
    Ok(check)
}

pub fn parse_name_register(stdout: &str) -> Result<NameRegister, String> {
    serde_json::from_str(last_json_line(stdout)?)
        .map_err(|e| format!("bad `onionname register` JSON: {e}"))
}

// ============================================================================
// start-progress estimate (log tail)
// ============================================================================

/// The pure log-tail → phase-estimate parser, with its milestone anchors and
/// fixtures. `stack_install` re-exports the API so the module boundary is an
/// implementation detail.
mod start_progress;
use start_progress::step_detail;
pub use start_progress::{
    estimate_start, estimate_start_progress, parse_bootstrap_pct, StartEstimate, StartStep,
};

// ============================================================================
// Bounded subprocess execution
// ============================================================================

/// The last non-empty line of a subcommand's output, or a stand-in when it said
/// nothing. Trailing blank lines are the shell script's own formatting and must
/// not become the "reason" a failure reports.
fn last_output_line(out: &str) -> &str {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .next_back()
        .unwrap_or("no output")
}

/// Deadlines for the OnionPress subcommands moss drives. Each is a LAST RESORT
/// — the number that turns "hung forever, nothing the user can do" into a
/// reported failure — so each is set well above the worst legitimate run
/// rather than tuned to the typical one.
mod timeouts {
    use std::time::Duration;

    /// `start` boots a Colima VM and pulls ~1 GB of container images, which on
    /// a restricted, throttled link is the slowest thing moss ever waits for. An
    /// hour is far past any healthy first run and still bounded.
    pub const START: Duration = Duration::from_secs(60 * 60);
    /// `setup` runs `wp core install` inside an ALREADY running container — no
    /// image pulls, no VM boot. Ten minutes is generous for a database write on
    /// a busy machine.
    pub const SETUP: Duration = Duration::from_secs(10 * 60);
    /// `provision-post-install` installs the bundled mu-plugins and theme
    /// through wp-cli. `--managed` suppresses the api.wordpress.org update
    /// checks that stall each wp-cli call on a restricted network, but the unmanaged
    /// worst case is what the budget has to cover.
    pub const PROVISION: Duration = Duration::from_secs(10 * 60);
    /// `quit` stops the menubar app, the containers (each with docker's own
    /// SIGTERM grace) and finally the Colima VM. Five minutes covers a slow,
    /// orderly teardown; past that the teardown is wedged, and uninstall must
    /// be able to give up rather than hang.
    pub const QUIT: Duration = Duration::from_secs(5 * 60);
    /// One `onionname` invocation. The CLI talks to the registry over Tor,
    /// which can retry internally for a long time; unbounded, a hung call
    /// leaves the UI on "Checking…" forever with no way forward.
    pub const ONIONNAME: Duration = Duration::from_secs(25);
    // There was a LAUNCH_UI here, for `open -a OnionPress.app`. moss no longer
    // launches another app's UI — see the note above `bring_up`.
}

// ============================================================================
// Live install pipeline (integration path)
// ============================================================================

/// Serializes every command that touches the staged stack: install,
/// ensure-ready and uninstall.
///
/// All three are separately dispatched from the frontend, at any moment, and all
/// three act on the SAME machine-scoped paths — one `.part` in the cache, one
/// staged `OnionPress.app`, one running Colima VM. Run concurrently they corrupt
/// each other, and the sharpest case is not two installs but an install and an
/// uninstall: `remove_dir_all(stack_dir)` firing in the middle of a `cp -R`
/// leaves a half-copied bundle that [`is_installed`] (a directory-exists check)
/// then reports as installed forever. The teardown side needs it for the same
/// reason pointed the other way — `quit` needs the binary that a concurrent
/// install is mid-replacement of. There is no per-caller state that would make
/// interleaving safe, so the second caller simply WAITS.
///
/// Taken INSIDE each command's `spawn_blocking`, never across an `.await`: the
/// guard is not `Send` across suspension points and a lock held over one is a
/// deadlock waiting for a scheduler decision.
///
/// A `flock` on a file beside the stack dir, not a mutex in this process —
/// `moss deploy` in a terminal is a second process reaching the same paths,
/// and only the kernel can exclude across processes. Full rationale,
/// including why a killed holder wedges nothing and why the publish lease
/// beside it is a timestamp rather than a second lock:
/// [`moss_build::deploy::stack_activity`].
fn install_lock_queued(
    verb: &str,
    queued: impl FnMut(),
) -> Result<stack_activity::Held, String> {
    stack_activity::StackActivity::machine()?.hold(verb, stack_activity::LOCK_WAIT, queued)
}

fn install_lock(verb: &str) -> Result<stack_activity::Held, String> {
    install_lock_queued(verb, || {})
}

/// True while any install / ensure-ready / uninstall / recovery holds the
/// machine lock — in THIS process or another one. The serving watchdog
/// consults this: a receiver that is down BECAUSE an update is rotating its
/// bundle must not be "recovered" — the queued quit+start would bounce the
/// healthy new stack the moment the update ends.
pub fn install_in_progress() -> bool {
    stack_activity::StackActivity::machine().is_ok_and(|a| a.busy())
}

/// The pin an AUTOMATIC update last failed to deliver, remembered for the
/// life of the process. Publish pre-flight runs ensure-ready every time, so
/// without this a machine that cannot fetch the pin — a restricted network is
/// the ordinary case here — would pay the full download-retry ladder
/// (minutes), and past the download a stack bounce, on EVERY publish. One
/// automatic attempt per pin per session is the ceiling; an explicit catalog
/// install (`install_channel_stack`) is not gated by it, and a new moss build
/// carries a new pin, which re-arms the attempt.
static UPDATE_FAILED_PIN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn update_already_failed(pin: &str) -> bool {
    UPDATE_FAILED_PIN
        .lock()
        .map(|noted| noted.as_deref() == Some(pin))
        .unwrap_or(false)
}

fn note_update_failure(pin: &str) {
    if let Ok(mut noted) = UPDATE_FAILED_PIN.lock() {
        *noted = Some(pin.to_string());
    }
}

// ============================================================================
// Recovery — the only levers moss may pull on a stack that stopped serving
// ============================================================================

/// A rung of moss's recovery, in the order moss climbs them.
///
/// Both are verbs OnionPress already exposes and the user's own menu bar app
/// already runs. That is the whole point: moss owns the OUTCOME (the site is
/// live) and delegates the WORK to the stack's own mechanisms wherever they
/// exist. See [`crate::system::stack_serving`] for when each rung becomes
/// moss's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryTier {
    /// `onionpress start` — idempotent, and enough for a stack that is simply
    /// down or whose services stopped.
    Start,
    /// `onionpress quit` then `onionpress start` — for a stack that is up and
    /// still not serving, where only a full teardown clears the wedge.
    Restart,
}

/// The exact argv moss runs for a rung. Pure, so the surface can be PINNED.
///
/// The pin matters more than it looks: the user has published a vanity
/// `.onion` address, and a "recovery" that minted a new one would be a
/// catastrophic regression — every link to their site would be dead, and
/// nothing could undo it. moss therefore never runs a key-touching verb
/// (`onionname`, `setup`, anything under `--regenerate`); it runs lifecycle
/// verbs only, and the test below is what keeps that true.
pub fn recovery_argv(tier: RecoveryTier) -> &'static [&'static str] {
    match tier {
        RecoveryTier::Start => &["start"],
        RecoveryTier::Restart => &["quit", "start"],
    }
}

/// Run a recovery rung against the installed stack.
///
/// Under [`install_lock`], like every other path that starts or stops the
/// stack — a recovery landing inside an install would run a binary being
/// rotated out from under it. Each verb goes through [`run_bounded_with_tick`]
/// (the module's "no unbounded child" rule), with the same budgets the install
/// path uses for the same verbs.
///
/// Reported like every other lifecycle path, through the same channel-keyed
/// scope and step keys: a watcher-driven recovery that restarts the whole
/// stack must have a task on the feed, or it is invisible to every surface.
#[cfg(target_os = "macos")]
pub fn recover(
    tier: RecoveryTier,
    registry: &std::sync::Arc<DetachedRegistry>,
) -> Result<(), String> {
    let scope = stack_task_scope(registry, "Starting OnionPress");
    let _serialized = install_lock_queued("starting the OnionPress stack", || {
        scope.set_progress_detailed(0.0, Some(DetachedStepDetail::bare("queued")))
    })?;
    let stack_dir = onionpress_stack_dir()?;
    if !is_installed(&stack_dir) {
        return Err("OnionPress is not installed — nothing to recover".to_string());
    }
    let bin = stack_binary_path(&stack_dir);
    for verb in recovery_argv(tier) {
        let timeout = match *verb {
            "quit" => timeouts::QUIT,
            _ => timeouts::START,
        };
        let mut cmd = launcher_command(&bin);
        cmd.arg(verb);
        let what = format!("onionpress {verb}");
        let out = if *verb == "quit" {
            scope.set_progress_detailed(0.02, Some(DetachedStepDetail::bare("stopping")));
            run_bounded_with_tick(&mut cmd, timeout, &what, || {})?
        } else {
            // `start` gets the same log-tail progress the install's start
            // phase reports, over nearly the full bar — starting IS the
            // whole task here.
            let log_dir = dirs::home_dir().map(|h| h.join(".onionpress"));
            let mark = log_dir.as_deref().and_then(log_mark);
            run_bounded_with_tick(
                &mut cmd,
                timeout,
                &what,
                start_log_tick(log_dir, mark, &scope, (0.05, 0.98)),
            )?
        };
        if !out.status.success() {
            // Not fatal on its own: `start` is re-entrant and reports failure
            // on a stack that came up anyway, which is why readiness is judged
            // by the receiver answering and never by an exit code.
            log::warn!(
                "[stack-recover] `onionpress {verb}` exited with {} — judging by the receiver",
                out.status
            );
        }
    }
    if probe_receiver_status().running {
        scope.set_progress(1.0);
        Ok(())
    } else {
        Err("the publish receiver is still not answering after recovery".to_string())
    }
}

#[cfg(not(target_os = "macos"))]
pub fn recover(
    _tier: RecoveryTier,
    _registry: &std::sync::Arc<DetachedRegistry>,
) -> Result<(), String> {
    Err("OnionPress recovery is only supported on macOS".to_string())
}

/// What the supervisor learns from one `/status` read, beyond "is it up":
/// the receiver's own verdict on whether the site is fetchable over Tor,
/// the diagnostics behind it, and — for publish verification — which
/// generation the receiver is currently serving and how fresh its verdict is.
///
/// `reachable: None` means the receiver has no verdict, which is not a
/// negative. `current_generation` reads the live symlink (always current);
/// `status_updated_at` stamps the watchdog-written verdict file, so it ages
/// out `reachable`/`http_code` but never the generation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServingProbe {
    pub running: bool,
    pub reachable: Option<bool>,
    /// HTTP code or curl sentinel behind `reachable` (e.g. `"000:rc=28"`,
    /// `"takeover"`). `None` under the same conditions as `reachable`.
    pub http_code: Option<String>,
    /// Tor's live bootstrap percentage, when reported.
    pub bootstrap_pct: Option<u8>,
    /// The generation id the receiver is serving right now (the plugin's
    /// `moss-<unix_seconds>` id), when reported (receiver >= 1.0 sends it).
    pub current_generation: Option<String>,
    /// Unix seconds when the receiver last refreshed its reachability verdict.
    /// Absent on receivers < 1.3 — absent means "no freshness gate", never
    /// "stale".
    pub status_updated_at: Option<u64>,
}

/// One `/status` read, shaped for the serving supervisor.
pub fn serving_probe() -> ServingProbe {
    let probe = probe_receiver_status();
    ServingProbe {
        running: probe.running,
        reachable: probe.onion_reachable,
        http_code: probe.onion_http_code,
        bootstrap_pct: probe.bootstrap_pct,
        current_generation: probe.current_generation,
        status_updated_at: probe.status_updated_at,
    }
}

/// Is this the launcher's OWN log (`$DATA_DIR/onionpress.log`)?
///
/// `~/.onionpress` is the launcher's DATA dir, and foreign programs write
/// `.log` files into it — `proxy-tunnel.log` appends continuously. So "newest
/// `*.log`" usually resolved to a proxy's log, `estimate_start` found no
/// milestone in it, and the 0.45→0.95 band (the longest stretch of an install)
/// sat frozen at its floor. Prefix rather than exact name so a future rotation stays
/// readable while every foreign writer is still refused.
fn is_launcher_log(path: &Path) -> bool {
    path.extension().map(|x| x == "log").unwrap_or(false)
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with("onionpress"))
            .unwrap_or(false)
}

/// Newest launcher log under `~/.onionpress` — the only place its child
/// processes (colima, docker compose) explain failures, and the only file the
/// milestone table in `start_progress.rs` describes. See [`is_launcher_log`].
fn newest_log(log_dir: &Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(log_dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| is_launcher_log(&e.path()))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// Read the newest `*.log` under `~/.onionpress` and estimate start progress,
/// scoped to content written AFTER `mark` — the CLI appends to one log across
/// runs, so an unscoped read finds a PREVIOUS run's "OnionPress is running!"
/// and reports a run that has barely started as complete. A log the mark
/// doesn't cover (rotated/new) is scanned whole, same as
/// [`last_logged_error_since`].
fn tail_estimate(
    log_dir: &Path,
    mark: Option<&(std::path::PathBuf, u64)>,
) -> Option<StartEstimate> {
    let newest = newest_log(log_dir)?;
    let contents = std::fs::read_to_string(&newest).ok()?;
    let scoped = match mark {
        Some((p, len)) if *p == newest => contents.get(*len as usize..).unwrap_or(""),
        _ => contents.as_str(),
    };
    Some(estimate_start(scoped))
}

/// Snapshot of the newest OnionPress log at spawn time: (path, byte length).
/// The CLI appends to one log across runs, so a failure scan must only look
/// at content written AFTER this mark — an unscoped scan attached a previous
/// run's compose ERROR to a later run whose stack was actually up.
fn log_mark(log_dir: &Path) -> Option<(std::path::PathBuf, u64)> {
    let p = newest_log(log_dir)?;
    let len = std::fs::metadata(&p).ok()?.len();
    Some((p, len))
}

/// The last `ERROR` line the OnionPress CLI logged since `mark` — appended to
/// the exit-code error so a start failure names its cause instead of just
/// "exited with 1". A log file the mark doesn't cover (rotated/new) is
/// scanned whole.
fn last_logged_error_since(
    log_dir: &Path,
    mark: Option<&(std::path::PathBuf, u64)>,
) -> Option<String> {
    let newest = newest_log(log_dir)?;
    let contents = std::fs::read_to_string(&newest).ok()?;
    let scoped = match mark {
        Some((p, len)) if *p == newest => contents.get(*len as usize..).unwrap_or(""),
        _ => contents.as_str(),
    };
    scoped
        .lines()
        .rev()
        .find(|l| l.contains("ERROR"))
        .map(|l| l.trim().to_string())
}

/// Proxy env for the `onionpress start` child. The docker daemon runs INSIDE
/// the Colima VM and never sees the macOS system proxy (CFNetwork is
/// per-process), so image pulls from registry-1.docker.io go direct — which
/// stalls behind restrictive networks, the exact failure the DMG download had
/// before it was routed through the proxy. `colima start` reads HTTP(S)_PROXY
/// from its own environment and installs them into the VM (rewriting
/// localhost to the host-gateway address), so passing the resolved proxy here
/// routes the pulls too. NOTE: a VM that is already running keeps its old env
/// — the OnionPress script only restarts it on CPU/RAM mismatch.
fn proxy_env_pairs(proxy: &str) -> Vec<(&'static str, String)> {
    let mut pairs: Vec<(&'static str, String)> =
        ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"]
            .iter()
            .map(|k| (*k, proxy.to_string()))
            .collect();
    for k in ["NO_PROXY", "no_proxy"] {
        pairs.push((k, "localhost,127.0.0.1".to_string()));
    }
    pairs
}

/// The start verb's progress tick, shared by [`start_stack`] and [`recover`]:
/// re-read the launcher's log tail and map the estimate into `band` with its
/// step detail. Throttled to ~750 ms — the bounded wait ticks every 100 ms,
/// and re-reading a growing log that often is pure waste.
#[cfg(target_os = "macos")]
fn start_log_tick<'a>(
    log_dir: Option<std::path::PathBuf>,
    mark: Option<(std::path::PathBuf, u64)>,
    scope: &'a DetachedScope,
    band: (f32, f32),
) -> impl FnMut() + 'a {
    let mut last_tail = std::time::Instant::now() - std::time::Duration::from_secs(1);
    move || {
        if last_tail.elapsed() < std::time::Duration::from_millis(750) {
            return;
        }
        last_tail = std::time::Instant::now();
        if let Some(ref dir) = log_dir {
            if let Some(est) = tail_estimate(dir, mark.as_ref()) {
                scope.set_progress_detailed(
                    band.0 + est.frac * (band.1 - band.0),
                    Some(step_detail(&est.step)),
                );
            }
        }
    }
}

/// Start the staged stack (long-running first run). Progress is read from the
/// log tail and mapped into the caller's `band` (the install pipeline hands
/// this phase a thin tail slice; a bare recovery IS the whole task and hands
/// it nearly the full bar); the child's exit status decides success.
#[cfg(target_os = "macos")]
fn start_stack(stack_dir: &Path, scope: &DetachedScope, band: (f32, f32)) -> Result<(), String> {
    let bin = stack_binary_path(stack_dir);
    if !bin.exists() {
        return Err(format!("staged binary missing: {}", bin.display()));
    }
    let log_dir = dirs::home_dir().map(|h| h.join(".onionpress"));
    let mark = log_dir.as_deref().and_then(log_mark);
    let mut cmd = launcher_command(&bin);
    cmd.arg("start");
    if let Some(proxy) = crate::system::proxy::resolve_proxy_for_url("https://registry-1.docker.io/") {
        log::info!(
            "[stack-install] passing system proxy '{proxy}' to OnionPress (colima installs it into the VM for docker pulls)"
        );
        cmd.envs(proxy_env_pairs(&proxy));
    }
    let out = run_bounded_with_tick(
        &mut cmd,
        timeouts::START,
        "OnionPress start",
        start_log_tick(log_dir.clone(), mark.clone(), scope, band),
    )?;

    if out.status.success() {
        return Ok(());
    }
    // A REFUSAL is not an exit code, it is a sentence — and the launcher writes
    // it to stderr only, never to its log file, so both of the sources below
    // come up empty for it. Checked first for that reason.
    if let Some(code) = start_refusal(&out.stderr) {
        return Err(format!("{code}: {}", last_output_line(&out.stderr)));
    }
    let detail = log_dir
        .as_deref()
        .and_then(|d| last_logged_error_since(d, mark.as_ref()))
        // stderr is the fallback: without it the user got "exited with exit
        // status: 1", which names nothing and routed every such failure to the
        // generic check-your-connection copy.
        .or_else(|| Some(last_output_line(&out.stderr)).filter(|l| *l != "no output").map(str::to_string))
        .map(|l| format!(" — {l}"))
        .unwrap_or_default();
    Err(format!(
        "OnionPress start exited with {}{detail}",
        out.status
    ))
}

/// The launcher's own refusals, recognized on stderr and mapped to a STABLE
/// reason code the frontend localizes (`FAILURE_REASONS` in
/// `stack-download.ts`). The CODE is moss's contract, not the vendor's wording,
/// and an unrecognized refusal still reaches the user verbatim.
///
/// Today there is one: `start` refuses when its PID lock holds a LIVE pid and
/// no receiver answered — a second `start` colliding with one still booting. It
/// echoes to stderr, exits 1, and logs nothing; an older onionpress also
/// popped its own dialog, the only thing that spoke when moss dropped
/// the stderr it had drained. Newer onionpress suppresses that dialog when
/// moss-launched, so reading stderr is the whole fix. Two patterns because two launchers are in the field.
///
/// **Not, by itself, a failure.** [`bring_up`] judges by capability, so a
/// refusal ending with an answering receiver is logged and discarded; it
/// reaches a user only when the stack ALSO never came up.
pub(crate) fn start_refusal(stderr: &str) -> Option<&'static str> {
    let s = stderr.to_lowercase();
    (s.contains("start: refused") || s.contains("already starting up")).then_some("already-starting")
}

#[cfg(not(target_os = "macos"))]
fn start_stack(_stack_dir: &Path, _scope: &DetachedScope, _band: (f32, f32)) -> Result<(), String> {
    Err("OnionPress stack start is only supported on macOS".to_string())
}

/// Did `onionpress setup` return WITHOUT applying the credentials it was given?
///
/// `setup`'s first act is
/// `if wp_is_installed; then echo "WordPress is already installed."; exit 0; fi`
/// — an early exit with status 0, taken before `setup_wordpress_cli` ever looks
/// at `--user`/`--pass`. So a successful exit does NOT mean the password moss
/// passed is the password WordPress accepts, and this line on stdout is the only
/// evidence either way.
///
/// Matched on the whole sentence rather than a bare "already installed", which
/// the same CLI also prints about an imported Tor key and about the bundled
/// WordPress plugins it re-checks on every bring-up.
fn setup_skipped_install(stdout: &str) -> bool {
    stdout
        .lines()
        .any(|line| line.to_ascii_lowercase().contains("wordpress is already installed"))
}

/// Run one provisioning subcommand of the staged launcher, turning a non-zero
/// exit into a recoverable failure that quotes the CLI's own verdict.
///
/// stderr may echo the command line — and with it the admin password — so only
/// stdout is surfaced, and even that is checked against the secret first: the
/// quoted reason reaches moss's permanent log and its crash breadcrumbs, and
/// the launcher is an external script moss does not pin. One version that
/// echoed `--pass` would write the password somewhere it outlives the install.
#[cfg(any(target_os = "macos", test))]
fn run_launcher(
    bin: &Path,
    args: &[&str],
    timeout: std::time::Duration,
    pass: &WpPassword,
) -> Result<BoundedOutput, ProvisionError> {
    let what = format!("onionpress {}", args[0]);
    let mut cmd = launcher_command(bin);
    cmd.args(args);
    let out = run_bounded(&mut cmd, timeout, &what).map_err(ProvisionError::Recoverable)?;
    if !out.status.success() {
        let reason = last_output_line(&out.stdout);
        return Err(ProvisionError::Recoverable(format!(
            "{what} failed ({}): {}",
            out.status,
            if reason.contains(pass.as_str()) {
                "<withheld: the launcher echoed the admin password>"
            } else {
                reason
            }
        )));
    }
    Ok(out)
}

/// Install WordPress with the credentials moss owns, recording what happened to
/// the password on both sides of the call.
///
/// The password travels in argv, which is readable via `ps` by any process
/// running as this user. That is a deliberate, documented residual exposure,
/// not an oversight: the staged CLI's `setup` accepts the admin password
/// through `--pass` and NOWHERE else. Reading the bundled launcher script
/// (Contents/MacOS/onionpress, `setup_wordpress_cli`) shows it parses only
/// `--user/--pass/--email/--title/--from-backup`, consults no environment
/// variable, and offers no non-interactive stdin channel — its only other input
/// path is an interactive prompt sequence (username → password → confirm →
/// title) that moss would have to script blind, where any reordering in a future
/// release means a silent hang or a wrong password applied to the user's site.
/// The CLI also forwards the password on to `wp core install --admin_password=…`
/// inside the container, so argv exposure exists at that hop regardless of how
/// moss passes it. Bounded like every other child: a `setup` that decides to
/// prompt anyway reads EOF from a null stdin, and cannot outlive its deadline.
#[cfg(any(target_os = "macos", test))]
fn setup_wordpress(bin: &Path, creds: &Path, pass: &WpPassword) -> Result<(), ProvisionError> {
    // Written down BEFORE the call, because by the time `setup` fails the
    // password may already be live on the site. See `record_wp_password`.
    record_wp_password(creds, pass, SetupOutcome::Pending)
        .map_err(ProvisionError::CredentialsLost)?;

    let setup = run_launcher(
        bin,
        &[
            "setup", "--user", WP_ADMIN_USER, "--pass", pass.as_str(), "--email", WP_ADMIN_EMAIL,
            "--title", "OnionPress",
        ],
        timeouts::SETUP,
        pass,
    )?;
    // Downgraded to the unknown-record ONLY on positive evidence that nothing
    // was applied. Absence of evidence — a timeout, a truncated stdout, a
    // launcher that changed its wording — leaves the stored password alone,
    // because a wrong one on file is recoverable and a missing one is not.
    let outcome = if setup_skipped_install(&setup.stdout) {
        SetupOutcome::AlreadyInstalled
    } else {
        SetupOutcome::Installed
    };
    record_wp_password(creds, pass, outcome).map_err(ProvisionError::CredentialsLost)
}

/// Make a STARTED stack publishable.
///
/// `start` brings containers up but leaves a bare WordPress: until it is
/// installed and the bundled mu-plugins are provisioned, the moss receiver
/// route does not exist, so publish sees "not running" on a perfectly healthy
/// stack. Both steps are idempotent (`setup` exits early once WordPress is
/// installed; `provision-post-install` re-installs in place), so this runs on
/// every bring-up.
///
/// `setup` PROMPTS interactively when credentials are omitted — it would hang
/// forever under moss. Always pass them.
///
/// Progress: both wp-cli passes report into `band` under a "provisioning"
/// step — each is tens of seconds, and until this said so the bar sat on the
/// start phase's final tick claiming the wait was over.
#[cfg(target_os = "macos")]
fn provision_stack(
    stack_dir: &Path,
    scope: &DetachedScope,
    band: (f32, f32),
) -> Result<(), ProvisionError> {
    let bin = stack_binary_path(stack_dir);
    let creds = wp_credentials_path_migrated(stack_dir).map_err(ProvisionError::CredentialsLost)?;
    let pass = wp_password_for_setup(&creds).map_err(ProvisionError::CredentialsLost)?;

    log::info!("[stack-install] provisioning WordPress (idempotent)");
    scope.set_progress_detailed(band.0, Some(DetachedStepDetail::bare("provisioning")));
    setup_wordpress(&bin, &creds, &pass)?;

    log::info!("[stack-install] installing bundled plugins + theme (moss receiver)");
    scope.set_progress_detailed(
        band.0 + (band.1 - band.0) * 0.5,
        Some(DetachedStepDetail::bare("provisioning")),
    );
    // --managed: moss owns setup, so OnionPress must not run its own
    // end-user onboarding wizard (it redirects every admin page until
    // completed, which blocks the settings the user actually needs) and
    // WordPress must not stall admin pages on api.wordpress.org update
    // checks, which stall each call on a restricted network.
    run_launcher(
        &bin,
        &["provision-post-install", "--managed"],
        timeouts::PROVISION,
        &pass,
    )?;

    claim_setup_complete();
    Ok(())
}

/// Tell OnionPress that setup is already done, so its MenubarApp never shows
/// its own setup window.
///
/// moss performs first-run setup itself, through moss's UI. OnionPress decides
/// "is this a first run?" purely by the absence of this marker (menubar.py:
/// `_is_first_run`), and only its Python setup flow ever writes it — so a
/// moss-provisioned stack looked unconfigured, and launching the menubar icon
/// popped OnionPress's setup window over moss. Writing the marker as part of
/// provisioning keeps setup a moss-only experience.
///
/// Best-effort: the marker is presentation, not correctness.
fn claim_setup_complete() {
    let Some(dir) = dirs::home_dir().map(|h| h.join(".onionpress")) else {
        return;
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!("[stack-install] could not create {}: {e}", dir.display());
        return;
    }
    let marker = dir.join(".setup_complete");
    match std::fs::write(&marker, "provisioned by moss\n") {
        Ok(()) => log::info!("[stack-install] marked OnionPress setup complete (no setup window)"),
        Err(e) => log::warn!("[stack-install] could not write {}: {e}", marker.display()),
    }
}

#[cfg(not(target_os = "macos"))]
fn provision_stack(
    _stack_dir: &Path,
    _scope: &DetachedScope,
    _band: (f32, f32),
) -> Result<(), ProvisionError> {
    Err(ProvisionError::Recoverable(
        "OnionPress provisioning is only supported on macOS".to_string(),
    ))
}

/// Why provisioning failed — and, crucially, whether a publish receiver that
/// answers is allowed to excuse it.
#[derive(Debug, Clone, PartialEq)]
enum ProvisionError {
    /// Ordinary provisioning trouble. [`bring_up`] judges the stack by
    /// CAPABILITY rather than by exit code, so if the receiver answers, this is
    /// noise and is logged as a warning.
    Recoverable(String),
    /// moss could not READ or PERSIST the admin credentials — the one failure a
    /// healthy receiver actively HIDES rather than merely survives. The stack
    /// comes up, publish works, the install is declared a success, and the only
    /// copy of the admin password was never written. Its owner finds out weeks
    /// later, at wp-admin, with no way back in: the same permanent lockout the
    /// credentials file was moved out of the uninstall path to prevent. So
    /// [`bring_up`] refuses to excuse this one, whatever the receiver says.
    CredentialsLost(String),
}

impl ProvisionError {
    fn detail(&self) -> &str {
        match self {
            ProvisionError::Recoverable(m) | ProvisionError::CredentialsLost(m) => m,
        }
    }
}

/// Wall-time-honest phase bands for the install bar, weighted by the same
/// slow-network first run that calibrated `start_progress`:
/// the ~167 MB DMG download is minutes, staging is seconds, `onionpress
/// start` (Colima boot + ~1 GB of docker pulls) dominates everything, and the
/// wp-cli provisioning passes are tens of seconds each.
const BAND_DOWNLOAD_END: f32 = 0.35;
const BAND_STAGE_END: f32 = 0.45;
const BAND_START_END: f32 = 0.95;
const BAND_PROVISION_END: f32 = 0.99;

/// The full blocking install, driven under a machine-scoped [`DetachedScope`].
fn install_onionpress_blocking(
    scope: &DetachedScope,
    declared: Option<&StackContribution>,
) -> Result<(), String> {
    // Held for the WHOLE pipeline: cache `.part`, staged bundle and bring-up
    // are all machine-scoped, so a second caller must queue, not interleave —
    // and SAY it is queueing, since the wait can be another install's length.
    let _serialized = install_lock_queued("installing the OnionPress stack", || {
        scope.set_progress_detailed(0.0, Some(DetachedStepDetail::bare("queued")))
    })?;
    install_onionpress_locked(scope, declared)
}

/// The pipeline body. The caller holds [`install_lock`] — split out so
/// [`ensure_ready_blocking`], which already holds it, can run an update
/// without deadlocking on the non-reentrant mutex.
fn install_onionpress_locked(
    scope: &DetachedScope,
    declared: Option<&StackContribution>,
) -> Result<(), String> {
    let stack_dir = onionpress_stack_dir()?;
    std::fs::create_dir_all(&stack_dir)
        .map_err(|e| format!("create {}: {e}", stack_dir.display()))?;

    check_disk_space(&stack_dir, REQUIRED_DISK_BYTES)?;

    // 1) DMG file (0.0..0.35) — verified, resumable, cached — plus the stamp
    //    recording the identity it was verified against. Routed through the
    //    stack executor; the artifact is NOT deleted on
    //    failure below, so a retry after a stage/start failure costs no
    //    network.
    let (dmg, stamp) = obtain_stack_artifact(scope, &stack_dir, declared)?;

    // 2) Stage through the executor (0.35..0.45): extraction and atomic
    //    rotation for whatever `archive_format` the winning source declares
    //    — mount/copy/detach/no-quarantine-assert for `dmg`, all internal to
    //    `stack_exec::extract` now. Quit-if-running is threaded through as
    //    `before_extract` (a freestanding
    //    step run before ever calling `stage` was verified only by hand on a
    //    Mac): replacing a running stack's bundle strands its menubar app,
    //    its containers and its Colima VM with no binary left to stop them,
    //    so it is stopped before the executor unpacks anything, and a quit
    //    that fails aborts the whole stage — `stage` never extracts or
    //    rotates if `before_extract` refuses. `clear_installed_stamp`
    //    threads through as `before_replace`, forgetting the old stamp at
    //    the last safe moment, immediately before the first rename of the
    //    rotation, so an attempt that aborts earlier — quit refused, mount
    //    failed, copy failed — leaves the intact old bundle still stamped
    //    with what it truthfully is.
    let stack = declared.ok_or_else(|| "the OnionPress plugin declares no stack".to_string())?;
    let home = stack_exec::StackHome { root: &stack_dir, stack };
    let mut before_extract = || -> Result<(), stack_exec::StackExecError> {
        if is_installed(&stack_dir) && probe_receiver_status().running {
            log::info!("[stack-install] stopping the running stack before replacing its bundle");
            // An orderly quit can take minutes (containers, then the Colima VM).
            scope.set_progress_detailed(BAND_DOWNLOAD_END, Some(DetachedStepDetail::bare("stopping")));
            quit_stack(&stack_dir).map_err(stack_exec::StackExecError::Extract)?;
        }
        Ok(())
    };
    let mut before_replace = || clear_installed_stamp(&stack_dir);
    stack_exec::stage(&home, &dmg.as_artifact(), &mut before_extract, &mut before_replace)
        .map_err(|e| e.to_string())?;
    scope.set_progress_detailed(BAND_STAGE_END, Some(DetachedStepDetail::bare("preparing")));

    // 3) Start + provision, verified by the receiver answering (0.45..0.99).
    //    Without provisioning the stack runs but has no receiver route, so
    //    publish reports "not running" on a healthy stack.
    bring_up(
        &stack_dir,
        scope,
        (BAND_STAGE_END, BAND_START_END),
        (BAND_START_END, BAND_PROVISION_END),
    )?;

    // Stamped only now, with the install PROVEN — staged, unquarantined, and
    // answering. A bundle that stages but cannot come up must keep reading as
    // stale, or the stamp would disarm the very re-install that could fix it;
    // the retry it leaves behind is cheap, since the cached DMG below is only
    // released on this same success path.
    write_installed_stamp(&stack_dir, &stamp);

    // Fully installed, running and publishable — the cached DMG is done.
    dmg.release();
    scope.set_progress(1.0);
    Ok(())
}

/// Start + provision, and judge the result by CAPABILITY rather than by exit
/// code: the stack is ready when its publish receiver answers.
///
/// `onionpress start` exits 1 when `wait_for_services` times out waiting for
/// **Tor** to bootstrap (120s), even with WordPress and the receiver fully up.
/// On a restricted network that is the ordinary case — Tor is precisely what
/// gets blocked — so trusting the exit code reports a publishable stack as a
/// failed install. (Same class as the launcher's EXIT-trap bug: an exit status
/// conflating "not everything is ready" with "this failed".) Tor still being
/// mid-bootstrap only delays reachability of the `.onion` from outside; it
/// does not affect publishing, which goes over loopback.
fn bring_up(
    stack_dir: &Path,
    scope: &DetachedScope,
    start_band: (f32, f32),
    provision_band: (f32, f32),
) -> Result<(), String> {
    let start_result = start_stack(stack_dir, scope, start_band);
    // Provision regardless: the receiver route only exists once the bundled
    // mu-plugins are installed, and services may be up even when start
    // reported failure.
    let provision_result = provision_stack(stack_dir, scope, provision_band);

    // Checked BEFORE the capability probe, because the probe is exactly what
    // would bury it: a lost admin password is not cured by a receiver that
    // answers, it is concealed by one. See `ProvisionError::CredentialsLost`.
    if let Err(ProvisionError::CredentialsLost(detail)) = &provision_result {
        return Err(format!(
            "OnionPress is running, but moss could not save the WordPress admin password \
             ({detail}) — without that file nobody, including you, can sign in to the site. Free \
             up disk space (or fix the permissions on ~/.moss/stacks) and start OnionPress again."
        ));
    }

    if probe_receiver_status().running {
        if let Err(e) = &start_result {
            log::warn!(
                "[stack] `onionpress start` reported '{e}', but the publish receiver is answering \
                 — continuing (Tor bootstrap lags WordPress on a restricted network)"
            );
        }
        if let Err(e) = &provision_result {
            log::warn!(
                "[stack] provisioning reported '{}' but the receiver is answering",
                e.detail()
            );
        }
        return Ok(());
    }

    // Genuinely not ready — surface the earliest real failure.
    start_result?;
    provision_result.map_err(|e| e.detail().to_string())?;
    Err("OnionPress is running but its publish receiver is not answering".to_string())
}

// ── moss does not launch the menu bar app ────────────────────────────────
//
// moss never runs `open -a OnionPress.app`; `no_vendor_ui_launch_test` fails the
// build if an auto-launch comes back. Two reasons: menubar.py's launch splash (a
// floating panel with no close button) is built unconditionally in its
// `__init__`, before any first-run check, so launching it pops that window over
// moss on every stack start — not just on install, since `bring_up` is also
// reached from `ensure_onionpress_ready`. And `onionpress start` already revives
// the menu bar app itself in `ensure_menubar_running()`, so launching it again
// races that same process for the same port (`[Errno 48] Address already in
// use`). Because of the race, the icon is running either way, which is what
// keeps the advanced-user surface (Start/Stop/Restart, View Logs, Settings,
// Backup/Restore, Check for Updates, OnionPress's own Uninstall) reachable
// without moss opening anything.
//
// This does not remove the splash itself, which also fires from the launcher's
// own launch — that needs a fork-side gate on `show_launch_splash()`.

/// Full teardown: `onionpress quit` stops the menubar app, the containers AND
/// the Colima VM. Returns the post-quit probe so callers can report status
/// without paying for a second sweep of the ports.
///
/// Judged by CAPABILITY, not by exit code — the same principle `bring_up`
/// documents, pointed the other way. `quit` walks several layers down and any
/// of them can grumble (a container already gone, colima reporting a stopped
/// VM) while everything it was asked to stop is in fact stopped. The receiver
/// no longer answering IS the stack being down, so a disagreeing exit code is
/// logged and the teardown counted as successful. Conversely a clean exit
/// while the receiver still answers is a failure, whatever the status says.
fn quit_stack(stack_dir: &Path) -> Result<ReceiverProbe, String> {
    let bin = stack_binary_path(stack_dir);
    if !bin.exists() {
        return Err(format!(
            "OnionPress is not installed ({} missing) — nothing to stop",
            bin.display()
        ));
    }
    log::info!("[stack-stop] running `onionpress quit` (menubar, containers, Colima VM)");
    // Bounded: `onionpress_uninstall` waits on this, so an unbounded `quit`
    // that wedges — a container that will not stop, a Colima VM stuck shutting
    // down — hangs the uninstall command with nothing left to cancel it.
    let mut cmd = launcher_command(&bin);
    cmd.arg("quit");
    let out = run_bounded(&mut cmd, timeouts::QUIT, "onionpress quit")?;

    let probe = probe_receiver_status();
    if probe.running {
        let detail = out.stderr.lines().last().unwrap_or("no output");
        return Err(format!(
            "OnionPress quit ({}) but its publish receiver is still answering: {detail}",
            out.status
        ));
    }
    if !out.status.success() {
        log::warn!(
            "[stack-stop] `onionpress quit` exited with {}, but the publish receiver has stopped \
             answering — treating the stack as down",
            out.status
        );
    }
    Ok(probe)
}

/// The machine-scoped task every stack-lifecycle path reports through — keyed
/// by the onionpress channel so the frontend places it on the catalog tile.
fn stack_task_scope(registry: &std::sync::Arc<DetachedRegistry>, label: &str) -> DetachedScope {
    DetachedScope::new(
        registry.clone(),
        DetachedKind::StackInstall {
            channel_id: ONIONPRESS_CHANNEL_ID.to_string(),
        },
        DetachedOwner::Machine,
        label,
    )
}

/// Bring an INSTALLED stack to a publishable state, doing whatever is missing:
/// start it if it is down, provision it if the receiver route is absent.
///
/// This exists because moss owns the stack's lifecycle. Telling the user to go
/// start OnionPress themselves is a dead end — moss installed it, so moss
/// starts it. Returns the post-recovery status; `installed: false` is the one
/// case the caller must handle (offer to install).
fn ensure_ready_blocking(
    registry: &std::sync::Arc<DetachedRegistry>,
    declared: Option<StackContribution>,
) -> Result<StackStatus, String> {
    // The task is registered LAZILY — only once there is something to report
    // (a queued wait, or an actual bring-up). An unconditional registration
    // would early-return with zero ticks whenever the receiver already
    // answered, and that progress-less task would paint every surface as an
    // install stuck at 0% with no terminal to ever clear it.
    let mut scope: Option<DetachedScope> = None;
    // Same guard as the install: this path stages nothing but it DOES start and
    // provision, and an install racing it would be tearing the staged bundle
    // out from under the binary this is about to run.
    let _serialized = install_lock_queued("starting the OnionPress stack", || {
        scope
            .get_or_insert_with(|| stack_task_scope(registry, "Starting OnionPress"))
            .set_progress_detailed(0.0, Some(DetachedStepDetail::bare("queued")));
    })?;
    let stack_dir = onionpress_stack_dir()?;
    let mut staged = staged_install(&stack_dir, declared.as_ref());
    if !staged.installed {
        return Ok(ReceiverProbe::default().into_status(staged, None));
    }

    // The staged copy is behind the pin this build ships (or predates stamping
    // entirely — same verdict, see `receipt::stale_against_pin`): replace it BEFORE
    // the running-probe early return, or an old stack that is already up keeps
    // answering publishes on its old tor image forever. The
    // install pipeline stops a running stack before rotating the bundle and
    // brings the new one up itself.
    //
    // On failure moss continues with whatever is installed rather than turning
    // "stale" into "down". In the ordinary failure — the download, which
    // crosses a restricted network — the existing install is untouched; past the
    // rotation the bundle on disk is the new one and the fall-through below
    // retries bring-up on it, which is also the best remaining move. Either
    // way the failed pin is remembered, so the attempt costs its minutes once
    // per session, not once per publish.
    if staged.update_available {
        let pin = declared.as_ref().map(|s| s.version.clone()).unwrap_or_default();
        if update_already_failed(&pin) {
            log::info!(
                "[stack-ready] pinned OnionPress update already failed this session — not \
                 retrying automatically; continuing with the installed copy"
            );
        } else {
            log::info!("[stack-ready] staged OnionPress is behind the pinned release — updating");
            let scope =
                scope.get_or_insert_with(|| stack_task_scope(registry, "Updating OnionPress"));
            match install_onionpress_locked(scope, declared.as_ref()) {
                Ok(()) => {
                    return Ok(probe_receiver_status()
                        .into_status(staged_install(&stack_dir, declared.as_ref()), None))
                }
                Err(e) => {
                    note_update_failure(&pin);
                    log::warn!(
                        "[stack-ready] could not update OnionPress to the pinned release ({e}) — \
                         continuing with the installed copy"
                    );
                    // The attempt may have cleared the stamp mid-rotation.
                    staged = staged_install(&stack_dir, declared.as_ref());
                }
            }
        }
    }

    let probe = probe_receiver_status();
    if probe.running {
        // Nothing to do. A scope created for the queued wait drops here and
        // leaves the feed, which the frontend treats as terminal.
        return Ok(probe.into_status(staged, None));
    }

    log::info!("[stack-ready] receiver not answering — starting + provisioning the stack");
    let scope = scope.get_or_insert_with(|| stack_task_scope(registry, "Starting OnionPress"));
    // Starting IS the whole task here (nothing was downloaded or staged), so
    // the start phases get nearly the full bar rather than the thin tail
    // slice they occupy inside an install, with the tail reserved for the
    // wp-cli provisioning passes.
    scope.set_progress(0.02);
    bring_up(&stack_dir, scope, (0.02, 0.90), (0.90, 0.98))?;
    scope.set_progress(1.0);

    Ok(probe_receiver_status().into_status(staged, None))
}

// ============================================================================
// Tauri commands
// ============================================================================

/// Machine-scoped install: download → verify → stage → start the OnionPress
/// stack. Progress is emitted through the DetachedRegistry keyed by
/// `channel_id`. Runs the blocking pipeline off the async runtime; the
/// `DetachedScope` moves into the task so Drop deregisters on every exit path
/// (success, error, panic) and the frontend sees the task disappear.
#[tauri::command]
#[specta::specta]
pub async fn install_channel_stack(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    channel_id: String,
) -> Result<(), String> {
    use tauri::Manager;

    if channel_id != ONIONPRESS_CHANNEL_ID {
        return Err(format!("Unknown stack channel: {channel_id}"));
    }

    let registry = app
        .state::<std::sync::Arc<DetachedRegistry>>()
        .inner()
        .clone();
    let declared = pin::declared_stack(state.project_path().as_deref());

    let scope = stack_task_scope(&registry, "Installing OnionPress");

    tokio::task::spawn_blocking(move || {
        let scope = scope; // own it for the whole install; Drop deregisters
        // Log any stage's failure (download / stage / start) with its message —
        // the frontend only sees "failed", so the log is the diagnostic record.
        install_onionpress_blocking(&scope, declared.as_ref())
            .inspect_err(|e| log::error!("[stack-install] install failed: {e}"))
    })
    .await
    .map_err(|e| format!("install task join failed: {e}"))?
}

/// Bring the installed stack to a publishable state (start + provision as
/// needed) and report the result. Progress is machine-scoped like the install,
/// so the hairline shows the recovery while the publish modal waits.
#[tauri::command]
#[specta::specta]
pub async fn ensure_onionpress_ready(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<StackStatus, String> {
    use tauri::Manager;
    let registry = app
        .state::<std::sync::Arc<DetachedRegistry>>()
        .inner()
        .clone();
    let declared = pin::declared_stack(state.project_path().as_deref());
    // No task is registered here — `ensure_ready_blocking` registers one
    // lazily, so an ensure that finds the receiver already answering leaves
    // no trace on the detached-tasks feed.
    tokio::task::spawn_blocking(move || {
        ensure_ready_blocking(&registry, declared)
            .inspect_err(|e| log::error!("[stack-ready] could not make OnionPress ready: {e}"))
    })
    .await
    .map_err(|e| format!("ensure-ready task join failed: {e}"))?
}

/// Re-discovery status for a stack channel: `installed` reads the disk (staged
/// `.app` exists), `running` probes the receiver `/status`. On launch the
/// frontend calls this to re-discover without re-downloading or re-starting.
///
/// `onion_address` is the public `.onion` the site is reachable at: the live
/// `/status` answer, else the project's persisted `site_url`. `None` only
/// when no publish ever recorded an address either.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct StackStatus {
    pub installed: bool,
    /// The manifest version the staged app was installed from, per its stamp
    /// (see [`InstalledStamp`]). `None` for a pre-stamp or local-DMG install —
    /// distinct from `version`, which is the RUNNING receiver's own report.
    pub installed_version: Option<String>,
    /// This build pins a manifest the staged copy does not match — including
    /// the no-stamp case, which must count as stale. ensure-ready
    /// applies the update itself; this flag lets the UI say so.
    pub update_available: bool,
    pub running: bool,
    pub version: Option<String>,
    pub onion_address: Option<String>,
    /// Tor's live bootstrap percentage (0-100), or `None` if unknown (stack
    /// down, or a receiver build old enough to omit the field). 100 once Tor
    /// can make circuits. The name step uses this to tell "Tor is
    /// still connecting" apart from "the registry is unreachable but Tor is
    /// fine" — the two currently collapse into one misleading message.
    pub bootstrap_pct: Option<u8>,
    /// Whether the site is reachable through the live Tor network right now,
    /// unlike `running`, which only means the local
    /// containers came up. `None` when unknown: the stack is down, a
    /// receiver build old enough to omit the field (< 1.1), or the
    /// receiver's own dual-probe health check hasn't completed a cycle yet.
    /// `None` must never be read as "confirmed unreachable" — only `Some(false)`
    /// means that.
    pub onion_reachable: Option<bool>,
    /// The HTTP code (or curl-failure sentinel, e.g. `"000:rc=28"`, or
    /// `"takeover"` for an OnionHeaven takeover response) behind
    /// `onion_reachable`, for diagnostics. `None` under the same conditions
    /// as `onion_reachable`.
    pub onion_http_code: Option<String>,
    /// The onion name claimed for the active project,
    /// read from that project's `state.toml`. `None` when no project is open
    /// (e.g. the dev console's global re-discovery probe), or when the
    /// project never claimed one (skipped naming, or not an OnionPress site).
    pub onion_name: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn onionpress_stack_status(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<StackStatus, String> {
    let stack_dir = onionpress_stack_dir()?;
    let project_path = state.project_path();
    let declared = pin::declared_stack(project_path.as_deref());
    let (staged, probe) = tokio::task::spawn_blocking(move || {
        (staged_install(&stack_dir, declared.as_ref()), probe_receiver_status())
    })
    .await
    .unwrap_or_default();
    let config = project_path
        .and_then(|p| crate::domain::config::get_domain_config(&p.to_string_lossy()).ok());
    Ok(probe.into_status(staged, config.as_ref()))
}

/// Everything ONE `/status` response tells us. The receiver reports its
/// version AND the site's `.onion` address in the same body, so both ride home
/// on a single request — a second HTTP call for the address would double the
/// probe cost on a stack that is down (every port timing out twice).
#[derive(Debug, Clone, Default, PartialEq)]
struct ReceiverProbe {
    running: bool,
    version: Option<String>,
    onion_address: Option<String>,
    bootstrap_pct: Option<u8>,
    onion_reachable: Option<bool>,
    onion_http_code: Option<String>,
    /// The generation the atomic symlink points at, per the same response.
    current_generation: Option<String>,
    /// When the receiver last refreshed its verdict (unix seconds, >= 1.3).
    status_updated_at: Option<u64>,
}

impl ReceiverProbe {
    /// Fold a probe into the status shape the frontend receives. `config` is
    /// the active project's persisted deployment record: it names the claimed
    /// onion name, and when the live probe has no address (stack down, Tor
    /// still publishing) the stable `site_url` address answers instead.
    fn into_status(
        self,
        staged: StagedInstall,
        config: Option<&crate::domain::types::DomainDeploymentConfig>,
    ) -> StackStatus {
        StackStatus {
            installed: staged.installed,
            installed_version: staged.installed_version,
            update_available: staged.update_available,
            running: self.running,
            version: self.version,
            onion_address: self.onion_address.or_else(|| config.and_then(|c| c.onion_host())),
            bootstrap_pct: self.bootstrap_pct,
            onion_reachable: self.onion_reachable,
            onion_http_code: self.onion_http_code,
            onion_name: config.and_then(|c| c.onion_name.clone()),
        }
    }
}

/// Best-effort `/status` probe across the SAME loopback ports the frontend
/// contract probes (`RECEIVER_PORTS`): a multi-user install offsets the port
/// by +10000 per extra user, so pinning 8080 reports a healthy stack as down.
fn probe_receiver_status() -> ReceiverProbe {
    for port in RECEIVER_PORTS {
        let hit = probe_receiver_port(*port);
        if hit.running {
            return hit;
        }
    }
    ReceiverProbe::default()
}

/// Probe one port's `/status`.
fn probe_receiver_port(port: u16) -> ReceiverProbe {
    let url = format!("http://127.0.0.1:{port}{RECEIVER_API_PATH}/status");
    let resp = match ureq::get(&url)
        .timeout(std::time::Duration::from_secs(3))
        .call()
    {
        Ok(r) => r,
        Err(_) => return ReceiverProbe::default(),
    };
    match resp.into_string() {
        Ok(body) => parse_receiver_status(&body),
        Err(_) => ReceiverProbe::default(),
    }
}

/// Interpret a `/status` body. `running` is true only when the body is JSON
/// carrying `receiver_version`; `onion_address` is read from that SAME
/// response and is absent until Tor has published the hidden service.
///
/// The answering port is not returned: moss shows no admin URL, since
/// OnionPress's menu bar opens the local site itself, on whichever port that
/// install runs.
fn parse_receiver_status(body: &str) -> ReceiverProbe {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return ReceiverProbe::default();
    };
    let Some(version) = v.get("receiver_version").and_then(|x| x.as_str()) else {
        return ReceiverProbe::default();
    };
    ReceiverProbe {
        running: true,
        version: Some(version.to_string()),
        onion_address: v
            .get("onion_address")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        bootstrap_pct: v
            .get("bootstrap_pct")
            .and_then(|x| x.as_u64())
            .map(|x| x.min(100) as u8),
        onion_reachable: v.get("onion_reachable").and_then(|x| x.as_bool()),
        onion_http_code: v
            .get("onion_http_code")
            .and_then(|x| x.as_str())
            .map(str::to_string),
        current_generation: v
            .get("current_generation")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        // `as_u64` rejects strings, floats and negatives — a malformed stamp
        // degrades to "no freshness gate", never to a fabricated age.
        status_updated_at: v.get("status_updated_at").and_then(|x| x.as_u64()),
    }
}

// There is no `onionpress_stop` command, and there should not be one.
//
// OnionPress's own menu bar app owns the stack's lifecycle for the user: Start,
// Stop, Restart, a live status icon, View Logs, Settings, Backup/Restore, Check
// for Updates and its own Uninstall. `onionpress start` — which moss runs on
// every bring-up — revives that app itself in `ensure_menubar_running()`, so
// those controls are reachable without moss launching anything (see the note
// above). A Stop command here made moss a SECOND owner of a process it does
// not supervise: moss's settings badge went stale the moment the menu bar was
// used, and two Stop buttons raced one Colima VM. moss still tears the stack
// down internally — `quit_stack` runs before an uninstall and before replacing
// a staged bundle — because those are moss's own operations on its own copy of
// the app, not a lifecycle surface handed to the user.

/// Remove moss's staged OnionPress app, stopping it first.
///
/// Deleting a running stack's binary would strand the menubar app, the
/// containers and the Colima VM with no way left to stop them, so the quit
/// path runs first and a stack that refuses to stop aborts the uninstall.
#[tauri::command]
#[specta::specta]
pub async fn onionpress_uninstall() -> Result<(), String> {
    let stack_dir = onionpress_stack_dir()?;
    tokio::task::spawn_blocking(move || {
        // Under the install lock: `remove_dir_all` landing in the middle of an
        // install's `cp -R` is what leaves a half-deleted stack dir that
        // `is_installed` reports as installed forever.
        let _serialized = install_lock("removing the OnionPress stack")?;
        // Guard on the binary rather than `is_installed`: a half-removed stack
        // (dir present, binary gone) has nothing to quit and must still be
        // removable.
        if stack_binary_path(&stack_dir).exists() {
            quit_stack(&stack_dir)?;
        }

        // Remove ONLY moss's staged copy under `~/.moss/stacks/onionpress`.
        //
        // NEVER touch `~/.onionpress`. That directory is the USER'S SITE DATA
        // — the WordPress database, their uploads, and the Tor hidden-service
        // keys that own their .onion address. Removing moss's staged app must
        // not delete their WordPress content: uninstalling the program is not
        // consent to destroy what was written with it, and the .onion keys are
        // unrecoverable. A later reinstall re-adopts that data as it stands.
        match std::fs::remove_dir_all(&stack_dir) {
            Ok(()) => {
                log::info!("[stack-uninstall] removed staged app at {}", stack_dir.display());
                Ok(())
            }
            // Already gone — uninstall is idempotent, the end state is what
            // was asked for.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                log::info!(
                    "[stack-uninstall] nothing to remove at {} — already gone",
                    stack_dir.display()
                );
                Ok(())
            }
            Err(e) => Err(format!("remove {}: {e}", stack_dir.display())),
        }
    })
    .await
    .map_err(|e| format!("uninstall task join failed: {e}"))?
}

// There is no `onionpress_wp_credentials` command either, and no wp-admin URL
// builder left to serve one.
//
// OnionPress ships `onionpress-auto-login.php`, and its menu bar mints one-time
// login tokens (`menubar.py:_generate_login_url`, used by "Open Local Site" and
// three other paths), so the menu bar drops the user into wp-admin ALREADY
// AUTHENTICATED. The user never needs the password moss generated, which makes
// showing it a secret moved onto a screen for no gain. moss still MINTS and
// RECORDS one — `wp core install` cannot run unattended without a password —
// but that file is break-glass recovery now, read by a human at
// the credentials folder under `~/.moss/stacks/`, never by the UI.

/// Run `onionname <args>` on the staged binary and return its stdout.
/// Reasons the onionname CLI emits when it could not REACH the registry, as
/// opposed to reaching it and being told the name is taken.
///
/// `onionnames_registrar._parse_response` maps a failed curl to
/// `status="unreachable"` with one of these, or the fallback `curl_rc_<n>` —
/// but the CLI's JSON flattens all of it to `available: false`, which reads
/// downstream as "that name is taken". On a network where Tor is blocked the
/// registry is unreachable for EVERY name, so treating it as "taken" makes the
/// name step unpassable.
pub fn is_unreachable_reason(reason: &str) -> bool {
    matches!(
        reason,
        "timeout"
            | "exec_failed"
            | "dns_error"
            | "connect_refused"
            | "empty_reply"
            | "connection_reset"
    ) || reason.starts_with("curl_rc_")
}

fn run_onionname(stack_dir: &Path, args: &[&str]) -> Result<String, String> {
    let bin = stack_binary_path(stack_dir);
    if !bin.exists() {
        return Err(format!(
            "OnionPress is not installed ({} missing) — install the stack first",
            bin.display()
        ));
    }
    // Drained while it runs, not after it exits. Piping both streams and only
    // polling `try_wait` deadlocks as soon as the child fills the ~64 KB pipe
    // buffer — and this child is chatty (the bundled Python CLI logs its Tor
    // attempts), which is how a `check` that the registry had already answered
    // came back as a 25 s timeout. See `run_bounded_with_tick`.
    let mut cmd = launcher_command(&bin);
    cmd.arg("onionname").args(args);
    let what = format!("onionname {}", args.join(" "));
    let out = run_bounded(&mut cmd, timeouts::ONIONNAME, &what)?;
    if !out.status.success() {
        return Err(format!("{what} failed: {}", out.stderr));
    }
    Ok(out.stdout)
}

#[tauri::command]
#[specta::specta]
pub async fn onionpress_name_suggest() -> Result<NameSuggestion, String> {
    let dir = onionpress_stack_dir()?;
    tokio::task::spawn_blocking(move || {
        let out = run_onionname(&dir, &["suggest"])?;
        parse_name_suggest(&out)
    })
    .await
    .map_err(|e| format!("task join failed: {e}"))?
}

#[tauri::command]
#[specta::specta]
pub async fn onionpress_name_check(name: String) -> Result<NameCheck, String> {
    validate_onion_name(&name)?;
    let dir = onionpress_stack_dir()?;
    tokio::task::spawn_blocking(move || {
        let out = run_onionname(&dir, &["check", &name])?;
        parse_name_check(&out)
    })
    .await
    .map_err(|e| format!("task join failed: {e}"))?
}

#[tauri::command]
#[specta::specta]
pub async fn onionpress_name_register(name: String) -> Result<NameRegister, String> {
    validate_onion_name(&name)?;
    let dir = onionpress_stack_dir()?;
    tokio::task::spawn_blocking(move || {
        let out = run_onionname(&dir, &["register", &name])?;
        parse_name_register(&out)
    })
    .await
    .map_err(|e| format!("task join failed: {e}"))?
}

// ============================================================================
// Opening a .onion address
// ============================================================================

/// Which opener the address was actually handed to — `"tor-browser"` when Tor
/// Browser is installed, `"os-default"` when moss fell through to the OS's
/// normal opener because it isn't.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct OnionOpenOutcome {
    pub opened_with: String,
}

/// An address moss will open via `open_onion_url`: an `http(s)` URL whose
/// host's LAST label is `onion`.
///
/// Pure, and deliberately parsed rather than substring-matched — this check
/// decides what gets launched, and `https://evil.com/x.onion` reads as onion-ish
/// to anything looking for `.onion` anywhere in the string while being an
/// ordinary clearnet URL.
pub fn is_onion_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https")
        && parsed.host_str().is_some_and(|host| {
            host.trim_end_matches('.')
                .to_ascii_lowercase()
                .ends_with(".onion")
        })
}

/// Where Tor Browser lives on macOS, in the order moss tries them: the
/// machine-wide install first, then the per-user one. Pure — deciding which of
/// these exists is [`installed_tor_browser`]'s job — so the list itself is
/// testable on a machine that has never seen Tor Browser.
pub fn tor_browser_candidates() -> Vec<PathBuf> {
    let mut candidates = vec![PathBuf::from("/Applications/Tor Browser.app")];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Applications").join("Tor Browser.app"));
    }
    candidates
}

/// The first candidate that is actually on disk, or `None`.
fn installed_tor_browser() -> Option<PathBuf> {
    tor_browser_candidates().into_iter().find(|p| p.is_dir())
}

/// Open a `.onion` address, preferring Tor Browser when it's installed.
///
/// When Tor Browser is missing, moss does not hard-error: it falls back to the OS's
/// default opener, so a user with something else registered to handle `.onion`
/// links (e.g. OnionHeaven's own browser extension) can still reach it. Chrome
/// and Safari can't resolve a `.onion` host, which is why Tor Browser comes
/// first. So: try Tor
/// Browser first, and if it isn't there, leave the interaction to the OS —
/// its own "can't open this" experience is a better fallback than a custom
/// moss error dialog.
#[tauri::command]
#[specta::specta]
pub async fn open_onion_url(url: String) -> Result<OnionOpenOutcome, String> {
    if !is_onion_url(&url) {
        return Err(format!(
            "not a .onion web address: {url} — moss only opens http(s) links to a .onion host here"
        ));
    }
    tokio::task::spawn_blocking(move || match installed_tor_browser() {
        Some(app) => {
            // The address itself stays out of the log — it is the user's site,
            // and the app path is what a failure here is about.
            log::info!("[onion-open] handing the address to {}", app.display());
            // allow:vendor_ui the user asked to visit their own .onion address
            let out = std::process::Command::new("open")
                .arg("-a")
                .arg(&app)
                .arg(&url)
                .output()
                .map_err(|e| format!("failed to launch Tor Browser at {}: {e}", app.display()))?;
            if !out.status.success() {
                let detail = String::from_utf8_lossy(&out.stderr);
                let detail = detail.lines().last().unwrap_or("no output");
                return Err(format!(
                    "Tor Browser did not open the address ({}): {detail}",
                    out.status
                ));
            }
            Ok(OnionOpenOutcome {
                opened_with: "tor-browser".to_string(),
            })
        }
        None => {
            log::info!("[onion-open] Tor Browser not installed, handing the address to the OS opener");
            // allow:vendor_ui same user action, no Tor Browser to hand it to
            let out = std::process::Command::new("open")
                .arg(&url)
                .output()
                .map_err(|e| format!("failed to open the address: {e}"))?;
            if !out.status.success() {
                let detail = String::from_utf8_lossy(&out.stderr);
                let detail = detail.lines().last().unwrap_or("no output");
                return Err(format!(
                    "failed to open the address ({}): {detail}",
                    out.status
                ));
            }
            Ok(OnionOpenOutcome {
                opened_with: "os-default".to_string(),
            })
        }
    })
    .await
    .map_err(|e| format!("open task join failed: {e}"))?
}

// ============================================================================
// Tests (pure helpers; the live hdiutil/download/start path is integration-only)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// The vanity `.onion` the user published must survive every recovery
    /// moss can drive. It does because moss cannot mint one: recovery runs
    /// lifecycle verbs and nothing else. Adding a verb here that touches keys
    /// (`onionname`, `setup`, any `--regenerate`) would hand a published site
    /// a new address, breaking every link to it, irreversibly.
    #[test]
    fn recovery_touches_lifecycle_verbs_only_never_keys() {
        let all: Vec<&str> = [RecoveryTier::Start, RecoveryTier::Restart]
            .iter()
            .flat_map(|t| recovery_argv(*t).iter().copied())
            .collect();
        assert!(!all.is_empty());
        for verb in all {
            assert!(
                matches!(verb, "start" | "quit"),
                "recovery must not run `{verb}` — only the stack's own lifecycle verbs"
            );
        }
    }

    /// Climbing costs the user more, so the cheap rung comes first.
    #[test]
    fn the_first_rung_is_the_cheapest_one() {
        assert_eq!(recovery_argv(RecoveryTier::Start), &["start"]);
        assert_eq!(recovery_argv(RecoveryTier::Restart), &["quit", "start"]);
    }

    /// The bands are an ordered partition of the bar with room left for the
    /// final 1.0 — an inversion here renders as progress running backwards.
    #[test]
    fn install_bands_partition_the_bar_in_order() {
        let bands = [
            0.0,
            BAND_DOWNLOAD_END,
            BAND_STAGE_END,
            BAND_START_END,
            BAND_PROVISION_END,
            1.0,
        ];
        assert!(bands.windows(2).all(|w| w[0] < w[1]), "{bands:?}");
    }

    #[test]
    fn the_last_stdout_line_is_what_a_failure_quotes() {
        // The CLI's verdict is its final line; the trailing blank lines it
        // pads output with must not become the reported reason.
        assert_eq!(
            last_output_line("  Installing WordPress...\n  Setup complete!\n\n"),
            "Setup complete!"
        );
        assert_eq!(last_output_line(""), "no output");
        assert_eq!(last_output_line("\n \n"), "no output");
    }

    /// `~/.onionpress` is the launcher's DATA dir, not a log dir: a proxy
    /// writes `proxy-tunnel.log` into it and appends continuously, so "newest
    /// `*.log`" would pick a file with no launcher milestones in it and the whole
    /// start band would freeze at its floor for the length of the install.
    /// Prefix rather than exact name, so a future rotation to
    /// `onionpress-2.log` still reads while every foreign writer stays out.
    #[test]
    fn only_the_launchers_own_log_is_a_progress_source() {
        assert!(is_launcher_log(Path::new("/d/onionpress.log")));
        assert!(is_launcher_log(Path::new("/d/onionpress-2026-08-18.log")));
        assert!(!is_launcher_log(Path::new("/d/proxy-tunnel.log")));
        assert!(!is_launcher_log(Path::new("/d/launcher.log")));
        assert!(!is_launcher_log(Path::new("/d/onionpress.pid")));
        assert!(!is_launcher_log(Path::new("/d/onionpress")));
    }

    /// The regression itself: a foreign log that is strictly NEWER must not win.
    #[test]
    fn a_newer_foreign_log_does_not_displace_the_launchers() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("onionpress.log"), "starting\n").unwrap();
        // Written second, so it is unambiguously the newest `*.log` present.
        std::fs::write(dir.path().join("proxy-tunnel.log"), "proxy\n").unwrap();
        assert_eq!(
            newest_log(dir.path()),
            Some(dir.path().join("onionpress.log"))
        );
        assert_eq!(newest_log(&dir.path().join("nope")), None);
    }

    /// The refusal is a SENTENCE, not an exit code, and it exists only on
    /// stderr. Both launcher generations are recognized — the stable line
    /// newer onionpress emits, and the prose every older DMG emits —
    /// and an ordinary start failure must not be mistaken for one.
    #[test]
    fn a_collided_start_is_recognized_from_either_launcher() {
        assert_eq!(
            start_refusal("start: refused — PID 4823 is already starting this stack\n"),
            Some("already-starting")
        );
        assert_eq!(
            start_refusal("OnionPress is already starting up (PID 4823).\n"),
            Some("already-starting")
        );
        assert_eq!(start_refusal(""), None);
        assert_eq!(start_refusal("Error: Cannot connect to the Docker daemon\n"), None);
    }

    /// LIVE end-to-end install against the real machine — acquire (or reuse the
    /// cached) DMG, mount, stage, assert un-quarantined, and run the stack's
    /// `start` to completion. Ignored by default: it touches `~/.moss/stacks`,
    /// boots Colima and pulls images, so it is a deliberate, human-invoked
    /// check of the one seam unit tests cannot reach (the CLI's exit status and
    /// the container bring-up), not a CI test.
    ///
    ///   cargo test --lib system::stack_install::tests::live_install \
    ///     -- --ignored --nocapture
    /// LIVE recovery check: with the stack STOPPED, `ensure_ready_blocking`
    /// must start + provision it and come back publishable — no user action.
    /// NOTE: on a machine whose staged app is behind (or unstamped against)
    /// the embedded pin, this now runs the full pinned UPDATE first —
    /// download, bundle rotation, restart — not just a start.
    ///
    ///   cargo test --lib system::stack_install::tests::live_ensure_ready \
    ///     -- --ignored --nocapture
    #[test]
    #[ignore = "live: starts containers on this machine"]
    fn live_ensure_ready() {
        let registry = DetachedRegistry::new();
        let declared = pin::declared_stack(None);
        let status = ensure_ready_blocking(&registry, declared).expect("recovery must succeed");
        assert!(status.installed, "stack is installed");
        assert!(status.running, "receiver answers after recovery");
    }

    #[test]
    #[ignore = "live: mutates ~/.moss/stacks, boots Colima + containers"]
    fn live_install() {
        let registry = DetachedRegistry::new();
        let scope = stack_task_scope(&registry, "Installing OnionPress (live test)");
        let declared = pin::declared_stack(None);
        install_onionpress_blocking(&scope, declared.as_ref()).expect("live install must succeed");
    }

    #[test]
    fn unreachable_reasons_are_not_taken_names() {
        // Transport failures the registrar emits (onionnames_registrar
        // _parse_response) — all mean "could not ask", not "already taken".
        for r in [
            "timeout",
            "exec_failed",
            "dns_error",
            "connect_refused",
            "empty_reply",
            "connection_reset",
            "curl_rc_97",
            "curl_rc_7",
        ] {
            assert!(is_unreachable_reason(r), "{r} is a transport failure");
        }
        // A real registry verdict is authoritative.
        for r in ["taken", "reserved", "invalid_format", ""] {
            assert!(!is_unreachable_reason(r), "{r} is a real answer");
        }
    }

    #[test]
    fn a_curl_failure_parses_as_unknown_rather_than_taken() {
        // The body the receiver returns while Tor is unreachable.
        let c = parse_name_check(r#"{"available": false, "reason": "curl_rc_97", "suggestions": []}"#)
            .unwrap();
        assert!(!c.available);
        assert!(!c.reachable, "must not be reported as taken");
    }

    #[test]
    fn a_genuine_taken_answer_stays_authoritative() {
        let c = parse_name_check(r#"{"available": false, "reason": "taken", "suggestions": ["a1"]}"#)
            .unwrap();
        assert!(!c.available);
        assert!(c.reachable, "the registry answered");
        assert_eq!(c.suggestions, vec!["a1"]);

        let ok = parse_name_check(r#"{"available": true, "reason": "", "suggestions": []}"#).unwrap();
        assert!(ok.available && ok.reachable);
    }

    #[test]
    #[cfg(unix)]
    fn a_launched_stack_gets_neither_the_ssh_agent_nor_a_token() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let bin = stack_binary_path(tmp.path());
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(
            &bin,
            "#!/bin/sh\necho \"agent=${SSH_AUTH_SOCK:-none} token=${MOSS_STACK_TEST_TOKEN:-none} home=${HOME:+set}\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A real agent socket is kept; a fake one exists only during the launch.
        let fake_agent = std::env::var_os("SSH_AUTH_SOCK").is_none();
        if fake_agent {
            std::env::set_var("SSH_AUTH_SOCK", "/nonexistent/agent.sock");
        }
        std::env::set_var("MOSS_STACK_TEST_TOKEN", "secret");

        let out = run_onionname(tmp.path(), &["check"]);
        std::env::remove_var("MOSS_STACK_TEST_TOKEN");
        if fake_agent {
            std::env::remove_var("SSH_AUTH_SOCK");
        }
        assert_eq!(out.unwrap().trim(), "agent=none token=none home=set");
    }

    #[test]
    fn proxy_env_covers_both_cases_and_spares_loopback() {
        let pairs = proxy_env_pairs("http://127.0.0.1:8118");
        let get = |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            assert_eq!(get(k), Some("http://127.0.0.1:8118"), "{k}");
        }
        for k in ["NO_PROXY", "no_proxy"] {
            assert_eq!(get(k), Some("localhost,127.0.0.1"), "{k}");
        }
    }

    #[test]
    fn last_logged_error_scopes_to_content_after_the_mark() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(
            last_logged_error_since(tmp.path(), None),
            None,
            "no logs => no detail"
        );

        // A previous run's ERROR is already in the log at spawn time.
        let log = tmp.path().join("onionpress.log");
        std::fs::write(
            &log,
            "[18:39] ERROR: 'docker compose up' failed after 3 attempts.\n",
        )
        .unwrap();
        let mark = log_mark(tmp.path()).expect("mark");

        // Unmarked scan (legacy/rotated-file path) still sees it…
        assert!(last_logged_error_since(tmp.path(), None).is_some());
        // …but a scan scoped to the mark must NOT resurface the stale line.
        assert_eq!(last_logged_error_since(tmp.path(), Some(&mark)), None);

        // An ERROR appended after the mark is this run's, and is reported.
        let mut contents = std::fs::read_to_string(&log).unwrap();
        contents.push_str(
            "[19:00] Starting...\n\
             [19:00] ERROR: tor bootstrap timed out.\n",
        );
        std::fs::write(&log, contents).unwrap();
        assert_eq!(
            last_logged_error_since(tmp.path(), Some(&mark)),
            Some("[19:00] ERROR: tor bootstrap timed out.".to_string())
        );
    }

    #[test]
    fn name_validation_accepts_valid() {
        for ok in ["maple", "moss.blog", "a-b_c", "user1234", "x".repeat(40).as_str()] {
            assert!(validate_onion_name(ok).is_ok(), "should accept {ok:?}");
        }
    }

    #[test]
    fn name_validation_rejects_invalid() {
        assert!(validate_onion_name("abc").is_err(), "too short");
        assert!(validate_onion_name(&"a".repeat(41)).is_err(), "too long");
        assert!(validate_onion_name("-abcd").is_err(), "leading dash");
        assert!(validate_onion_name("abcd-").is_err(), "trailing dash");
        assert!(validate_onion_name("ab cd").is_err(), "space");
        assert!(validate_onion_name("ab/cd").is_err(), "slash");
        assert!(validate_onion_name("12345").is_err(), "all-numeric");
        assert!(validate_onion_name("naïvely").is_err(), "non-ascii");
    }

    #[test]
    fn parse_suggest_json() {
        let got = parse_name_suggest(r#"{"name":"maple"}"#).unwrap();
        assert_eq!(got.name, "maple");
        // Tolerates leading log noise, takes the last JSON line.
        let noisy = "loading registrar...\n{\"name\":\"willow\"}\n";
        assert_eq!(parse_name_suggest(noisy).unwrap().name, "willow");
        assert!(parse_name_suggest("no json here").is_err());
    }

    #[test]
    fn parse_check_json() {
        let avail = parse_name_check(r#"{"available":true,"reason":"","suggestions":[]}"#).unwrap();
        assert!(avail.available);
        let taken =
            parse_name_check(r#"{"available":false,"reason":"taken","suggestions":["b2","b3"]}"#)
                .unwrap();
        assert!(!taken.available);
        assert_eq!(taken.reason, "taken");
        assert_eq!(taken.suggestions, vec!["b2", "b3"]);
        // Missing optional fields default.
        let minimal = parse_name_check(r#"{"available":true}"#).unwrap();
        assert_eq!(minimal.reason, "");
        assert!(minimal.suggestions.is_empty());
    }

    #[test]
    fn parse_register_json_both_shapes() {
        let ok = parse_name_register(
            r#"{"ok":true,"name":"maple","address":"abc.onion","url":"http://abc.onion/"}"#,
        )
        .unwrap();
        assert!(ok.ok);
        assert_eq!(ok.address.as_deref(), Some("abc.onion"));
        assert_eq!(ok.url.as_deref(), Some("http://abc.onion/"));

        let err =
            parse_name_register(r#"{"ok":false,"error":"taken","suggestions":["b2"]}"#).unwrap();
        assert!(!err.ok);
        assert_eq!(err.error.as_deref(), Some("taken"));
        assert_eq!(err.suggestions.unwrap(), vec!["b2"]);
    }

    #[test]
    fn receiver_status_carries_the_onion_address_from_the_same_response() {
        let probe =
            parse_receiver_status(r#"{"receiver_version":"1.2.0","onion_address":"abcdef.onion"}"#);
        assert!(probe.running);
        assert_eq!(probe.version.as_deref(), Some("1.2.0"));
        assert_eq!(probe.onion_address.as_deref(), Some("abcdef.onion"));
    }

    #[test]
    fn receiver_status_tolerates_a_missing_or_empty_onion_address() {
        // Tor has not published the hidden service yet — running, no address.
        let pending = parse_receiver_status(r#"{"receiver_version":"1.2.0"}"#);
        assert!(pending.running, "no address does NOT mean not running");
        assert_eq!(pending.onion_address, None);

        let blank = parse_receiver_status(r#"{"receiver_version":"1.2.0","onion_address":"  "}"#);
        assert_eq!(blank.onion_address, None, "whitespace is not an address");
    }

    #[test]
    fn receiver_status_carries_the_bootstrap_percentage() {
        let probe = parse_receiver_status(
            r#"{"receiver_version":"1.2.0","bootstrap_pct":42}"#,
        );
        assert_eq!(probe.bootstrap_pct, Some(42));

        // Absent field (older receiver build) — unknown, not zero.
        let unknown = parse_receiver_status(r#"{"receiver_version":"1.2.0"}"#);
        assert_eq!(unknown.bootstrap_pct, None);

        // `null` (status.json unreadable on the receiver side) — same as absent.
        let null = parse_receiver_status(
            r#"{"receiver_version":"1.2.0","bootstrap_pct":null}"#,
        );
        assert_eq!(null.bootstrap_pct, None);

        // Defensive clamp: never report over 100 even if the source glitches.
        let over = parse_receiver_status(
            r#"{"receiver_version":"1.2.0","bootstrap_pct":150}"#,
        );
        assert_eq!(over.bootstrap_pct, Some(100));
    }

    #[test]
    fn receiver_status_carries_reachability_when_present() {
        let reachable = parse_receiver_status(
            r#"{"receiver_version":"1.1","onion_reachable":true,"onion_http_code":"301"}"#,
        );
        assert_eq!(reachable.onion_reachable, Some(true));
        assert_eq!(reachable.onion_http_code.as_deref(), Some("301"));

        let unreachable = parse_receiver_status(
            r#"{"receiver_version":"1.1","onion_reachable":false,"onion_http_code":"takeover"}"#,
        );
        assert_eq!(unreachable.onion_reachable, Some(false));
        assert_eq!(unreachable.onion_http_code.as_deref(), Some("takeover"));
    }

    #[test]
    fn receiver_status_treats_absent_or_null_reachability_as_unknown_not_unreachable() {
        // Older receiver build (< 1.1) that never sends the field at all.
        let absent = parse_receiver_status(r#"{"receiver_version":"1.0"}"#);
        assert_eq!(absent.onion_reachable, None);
        assert_eq!(absent.onion_http_code, None);

        // Receiver 1.1+ that hasn't completed a reachability check cycle yet.
        let not_yet = parse_receiver_status(
            r#"{"receiver_version":"1.1","onion_reachable":null,"onion_http_code":null}"#,
        );
        assert_eq!(not_yet.onion_reachable, None);
        assert_eq!(not_yet.onion_http_code, None);
    }

    #[test]
    fn receiver_status_rejects_bodies_without_a_version() {
        // Some other server on the port, or an error page.
        assert_eq!(parse_receiver_status("<html>nope</html>"), ReceiverProbe::default());
        assert_eq!(parse_receiver_status(r#"{"error":"nope"}"#), ReceiverProbe::default());
    }

    #[test]
    fn receiver_status_carries_the_current_generation() {
        // Publish verification compares this against the generation moss just
        // shipped — origin-level proof the atomic symlink points at THIS publish.
        let probe = parse_receiver_status(
            r#"{"receiver_version":"1.2.0","current_generation":"moss-1755300000"}"#,
        );
        assert_eq!(probe.current_generation.as_deref(), Some("moss-1755300000"));

        // Absent (nothing committed yet), blank, or non-string — all unknown.
        let absent = parse_receiver_status(r#"{"receiver_version":"1.2.0"}"#);
        assert_eq!(absent.current_generation, None);
        let blank = parse_receiver_status(
            r#"{"receiver_version":"1.2.0","current_generation":"  "}"#,
        );
        assert_eq!(blank.current_generation, None);
        let wrong_type = parse_receiver_status(
            r#"{"receiver_version":"1.2.0","current_generation":7}"#,
        );
        assert_eq!(wrong_type.current_generation, None);
    }

    #[test]
    fn receiver_status_carries_the_verdict_freshness_stamp_when_present() {
        // Receiver >= 1.3 passes status.json's own `updated_at` through, so a
        // frozen verdict file can be aged out instead of trusted forever.
        let stamped = parse_receiver_status(
            r#"{"receiver_version":"1.3","status_updated_at":1755300123}"#,
        );
        assert_eq!(stamped.status_updated_at, Some(1_755_300_123));

        // 1.2 never sends it; malformed values degrade to "no gate", because a
        // fabricated age could hold a healthy verdict at "no verdict" forever.
        let absent = parse_receiver_status(r#"{"receiver_version":"1.2.0"}"#);
        assert_eq!(absent.status_updated_at, None);
        for bad in [
            r#"{"receiver_version":"1.3","status_updated_at":null}"#,
            r#"{"receiver_version":"1.3","status_updated_at":"1755300123"}"#,
            r#"{"receiver_version":"1.3","status_updated_at":-5}"#,
        ] {
            assert_eq!(parse_receiver_status(bad).status_updated_at, None, "{bad}");
        }
    }

    #[test]
    fn probe_folds_into_status() {
        let staged = StagedInstall {
            installed: true,
            installed_version: Some("v2.4.110-moss.1".into()),
            update_available: true,
        };
        let status =
            parse_receiver_status(r#"{"receiver_version":"1.2.0","onion_address":"abcdef.onion"}"#)
                .into_status(staged, None);
        assert!(status.installed && status.running);
        assert_eq!(status.installed_version.as_deref(), Some("v2.4.110-moss.1"));
        assert!(status.update_available);
        assert_eq!(status.onion_address.as_deref(), Some("abcdef.onion"));

        let down = ReceiverProbe::default().into_status(StagedInstall::default(), None);
        assert!(!down.installed && !down.running);
        assert!(!down.update_available);
        assert_eq!(down.version, None);
        assert_eq!(down.onion_address, None);
    }

    /// The credentials path a test writes to, inside a scratch dir.
    fn test_creds_path(tmp: &TempDir) -> PathBuf {
        wp_credentials_path_in(tmp.path())
    }

    /// A stand-in for `Contents/MacOS/onionpress` that runs `script` — the only
    /// way to exercise what moss does around a launcher whose behaviour is the
    /// whole point (exit codes, the "already installed" line, silence).
    #[cfg(unix)]
    fn fake_onionpress(tmp: &TempDir, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let bin = stack_binary_path(tmp.path());
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }

    #[test]
    fn a_lost_admin_password_is_never_excused_by_a_healthy_receiver() {
        // `bring_up` judges the stack by capability, which is right for
        // Tor-bootstrap noise and catastrophic for a password that was never
        // written: the site comes up, publish works, and its owner is locked
        // out with nothing reported.
        let excused = |e: &ProvisionError| matches!(e, ProvisionError::Recoverable(_));
        assert!(!excused(&ProvisionError::CredentialsLost(
            "No space left on device".to_string()
        )));
        assert!(excused(&ProvisionError::Recoverable(
            "onionpress setup failed (exit status: 1)".to_string()
        )));
        assert_eq!(
            ProvisionError::CredentialsLost("disk full".into()).detail(),
            "disk full",
            "the cause is carried through to the user"
        );
    }

    #[test]
    fn setup_output_says_when_it_applied_no_credentials() {
        // The exact early-exit line, printed before `setup` reads --user/--pass.
        assert!(setup_skipped_install("WordPress is already installed.\n"));
        // Tolerates surrounding noise and casing from the launcher's logging.
        assert!(setup_skipped_install(
            "Starting containers...\n[info] wordpress is already installed.\n"
        ));
        // A real install applies what it was given.
        assert!(!setup_skipped_install(
            "  Installing WordPress...\n\n  Setup complete! Your site is now running.\n"
        ));
        assert!(!setup_skipped_install(""));
    }

    #[test]
    fn other_already_installed_chatter_is_not_the_setup_signal() {
        // The same CLI prints "already installed" about Tor keys and bundled
        // WordPress plugins on every bring-up; only the WordPress sentence
        // means the credentials were skipped.
        assert!(!setup_skipped_install("Key already installed for: abcdef.onion\n"));
        assert!(!setup_skipped_install(
            "Internet Archive plugin already installed, checking activation status...\n"
        ));
        assert!(!setup_skipped_install("Cache Enabler already installed, checking activation...\n"));
    }

    #[test]
    #[cfg(unix)]
    fn a_password_setup_already_applied_survives_a_setup_that_then_fails() {
        // The live sequence: `setup_wordpress_cli` applies --pass, and only
        // AFTERWARDS does the launcher `docker compose up -d tor`, which `set
        // -e` turns into a non-zero exit of the whole script when Tor is
        // blocked — the ordinary case on the network this feature exists for.
        // The password is live on the site at that point. Kept only in memory,
        // it dies with the error, the next bring-up mints a new one, `setup`
        // declines to apply it ("WordPress is already installed."), and the
        // owner is locked out of their own site permanently.
        let tmp = TempDir::new().unwrap();
        let bin = fake_onionpress(&tmp, "echo 'Installing WordPress...'; echo 'ERROR: tor'; exit 1");
        let creds = test_creds_path(&tmp);
        let pass = wp_password_for_setup(&creds).unwrap();
        let secret = pass.as_str().to_string();

        let err = setup_wordpress(&bin, &creds, &pass).expect_err("a non-zero setup still fails");
        assert!(
            matches!(err, ProvisionError::Recoverable(_)),
            "and fails recoverably — the receiver may still be fine: {err:?}"
        );

        let stored = std::fs::read_to_string(&creds).expect("the password reached disk BEFORE setup");
        assert_eq!(
            parse_stored_password(&stored).as_deref(),
            Some(secret.as_str()),
            "the only copy of a possibly-applied password is not thrown away"
        );
        assert!(
            stored.contains("has not seen it confirm"),
            "and the file says how much moss actually knows: {stored}"
        );
    }

    #[test]
    #[cfg(unix)]
    fn only_a_setup_that_says_so_downgrades_the_password_to_unknown() {
        let tmp = TempDir::new().unwrap();
        let creds = test_creds_path(&tmp);

        // POSITIVE evidence that nothing was applied: drop the guess.
        let bin = fake_onionpress(&tmp, "echo 'WordPress is already installed.'; exit 0");
        let pass = wp_password_for_setup(&creds).unwrap();
        setup_wordpress(&bin, &creds, &pass).expect("an early exit is a success");
        let contents = std::fs::read_to_string(&creds).unwrap();
        assert_eq!(parse_stored_password(&contents), None, "no `pass:` line");

        // ABSENCE of evidence — a launcher that says nothing at all — is not
        // the same thing, and must leave the password moss handed over alone.
        std::fs::remove_file(&creds).unwrap();
        let bin = fake_onionpress(&tmp, "exit 0");
        let pass = wp_password_for_setup(&creds).unwrap();
        let secret = pass.as_str().to_string();
        setup_wordpress(&bin, &creds, &pass).expect("a quiet success is a success");
        let contents = std::fs::read_to_string(&creds).unwrap();
        assert_eq!(
            parse_stored_password(&contents).as_deref(),
            Some(secret.as_str()),
            "silence is not a confession"
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_launcher_that_echoes_the_password_never_gets_it_into_a_log_line() {
        // The failure reason is spliced into moss's permanent log and its crash
        // breadcrumbs. Today's launcher does not echo `--pass`; it is an
        // external script moss does not pin, and one that did would write the
        // secret somewhere it outlives the install.
        let tmp = TempDir::new().unwrap();
        let bin = fake_onionpress(&tmp, "echo \"wp core install --admin_password=$5\"; exit 1");
        let creds = test_creds_path(&tmp);
        let pass = wp_password_for_setup(&creds).unwrap();

        let err = setup_wordpress(&bin, &creds, &pass).expect_err("exit 1 is a failure");
        assert!(
            !err.detail().contains(pass.as_str()),
            "the secret is withheld from the reason: {}",
            err.detail()
        );
        assert!(err.detail().contains("withheld"), "and says so: {}", err.detail());
    }

    // The tail-scope test needs one real fixture; the estimator's own tests
    // (and the other fixtures) live with the parser in start_progress.rs.
    /// A complete run, start to `OnionPress is running!`.
    const LOG_SUCCESS_TAIL: &str = include_str!("stack_install/fixtures/start-success-tail.log");

    #[test]
    fn a_previous_runs_completion_does_not_saturate_a_new_run() {
        // The CLI appends to ONE log across runs, so the estimate must be
        // scoped to what THIS run wrote — unscoped, the previous run's
        // "OnionPress is running!" reports a run that just started as done.
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("onionpress.log"), LOG_SUCCESS_TAIL).unwrap();
        let mark = log_mark(tmp.path());
        assert!(mark.is_some());
        let mut contents = LOG_SUCCESS_TAIL.to_string();
        contents.push_str("[2026-01-05 10:31:41] Starting OnionPress containers...\n");
        std::fs::write(tmp.path().join("onionpress.log"), &contents).unwrap();

        let scoped = tail_estimate(tmp.path(), mark.as_ref()).unwrap();
        assert!(scoped.frac < 0.5, "the old run's completion must not count: {}", scoped.frac);
        let unscoped = tail_estimate(tmp.path(), None).unwrap();
        assert!((unscoped.frac - 1.0).abs() < f32::EPSILON, "the trap the mark closes");
    }

    #[test]
    fn onion_urls_are_accepted_over_both_http_and_https() {
        assert!(is_onion_url("http://abcdef.onion/"));
        assert!(is_onion_url("https://abcdef.onion/"));
        assert!(is_onion_url("http://abcdef.onion/wp-admin?x=1"));
        // Case and the FQDN trailing dot are host spelling, not identity.
        assert!(is_onion_url("http://ABCDEF.ONION/"));
        assert!(is_onion_url("http://abcdef.onion./"));
    }

    #[test]
    fn a_clearnet_url_is_never_opened_as_onion() {
        assert!(!is_onion_url("https://example.com"));
        // The trap this check exists for: `.onion` in the PATH of a normal host.
        assert!(!is_onion_url("https://evil.com/x.onion"));
        assert!(!is_onion_url("https://onion.example.com/"));
        // Only web schemes — never hand `file:`/`javascript:` to a browser here.
        assert!(!is_onion_url("file:///Users/me/abcdef.onion"));
    }

    #[test]
    fn a_non_url_is_rejected_rather_than_guessed_at() {
        assert!(!is_onion_url("abcdef.onion"), "no scheme is not a URL");
        assert!(!is_onion_url(""));
        assert!(!is_onion_url("not a url at all"));
    }

    #[test]
    fn tor_browser_is_looked_for_in_applications_first() {
        let candidates = tor_browser_candidates();
        assert!(!candidates.is_empty(), "there is always somewhere to look");
        assert_eq!(
            candidates[0],
            PathBuf::from("/Applications/Tor Browser.app"),
            "the machine-wide install wins"
        );
        // Unix-only claim: these are macOS paths, and `/Applications/...` is
        // not `is_absolute()` under Windows path rules.
        if cfg!(unix) {
            assert!(
                candidates.iter().all(|p| p.is_absolute()),
                "`open -a` needs absolute paths"
            );
        }
    }
}
