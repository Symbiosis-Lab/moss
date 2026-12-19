//! Surface selection + delivery for the toasts Rust sends.
//! Keeps app-level command feedback (updates, send-logs, language)
//! independent of whether a document (preview) window exists, and a folder's
//! own toasts (a plugin's, a deploy's) inside that folder's window.
//! The rules it enforces (one toast on the surface the user can see, built in
//! Rust, taken only by that surface) are the rules this module enforces.

use crate::system::main_window::MainWindowState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackTarget {
    Preview,
    /// The editor panel's webview: the surface on screen when it covers the
    /// window (a loose document, or a site's full-width editor).
    ActionPanel,
    Launcher,
    None,
}

/// What a piece of feedback is about, which decides the surfaces it may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The app itself (an update check, Send Logs): any surface, and the
    /// launcher is brought up for the user's own action when nothing is on
    /// screen.
    App { user_initiated: bool },
    /// The open folder (a plugin's toast, a deploy, a domain going live): that
    /// folder's window only. Never the launcher, which knows nothing about the
    /// folder; held for the next folder window when none is up.
    Workspace,
}

/// Choose where a feedback event should render: the surface the user can
/// actually see, among those its `scope` may use.
/// `launcher_visible` is the frontmost-surface tiebreak; `panel_covers_window`
/// is true when the editor panel fills the window and the preview is hidden
/// under it. Only the user's own app-level action summons the launcher when
/// nothing is on screen (HIG calm: a background result must never pop a window).
pub fn select_feedback_target(
    main: MainWindowState,
    launcher_visible: bool,
    panel_covers_window: bool,
    scope: Scope,
) -> FeedbackTarget {
    if launcher_visible && scope != Scope::Workspace {
        return FeedbackTarget::Launcher;
    }
    // Document mode has NO preview webview: the editor panel is the
    // only surface there. A site's full-width editor hides the preview natively
    // (`PreviewPlacement::Hidden`), so `Preview` would render into nothing.
    if matches!(main, MainWindowState::Document)
        || (matches!(main, MainWindowState::Interactive) && panel_covers_window)
    {
        return FeedbackTarget::ActionPanel;
    }
    if matches!(main, MainWindowState::Interactive) {
        return FeedbackTarget::Preview;
    }
    if scope == (Scope::App { user_initiated: true }) {
        FeedbackTarget::Launcher
    } else {
        FeedbackTarget::None
    }
}

// ── What is waiting, and where each toast is ─────────────────────────────────

use crate::events::MossEvent;
use crate::plugins::commands::ACTION_PANEL_LABEL;
use crate::startup::launcher::LAUNCHER_LABEL;
use crate::system::main_window::main_window_state;
use crate::system::utils::ToastPayload;
use crate::system::window_controller::{show_launcher_window, PREVIEW_LABEL};
use moss_build::types::events::PublishReceipt;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tauri::Manager;

/// The three webviews that can draw a toast.
const SURFACES: [&str; 3] = [LAUNCHER_LABEL, PREVIEW_LABEL, ACTION_PANEL_LABEL];

/// The two that belong to the folder window.
const FOLDER_SURFACES: [&str; 2] = [PREVIEW_LABEL, ACTION_PANEL_LABEL];

/// Everything Rust knows about the toasts of the three windows. One record
/// under one lock, so "where a toast is" and "what is waiting to be drawn
/// there" cannot disagree.
#[derive(Default)]
struct Toasts {
    /// Events waiting to be taken, keyed by the surface each was routed to. A
    /// surface takes only its own: the one that is pinged is the one that
    /// renders, so the editor panel can never swallow a toast meant for the
    /// launcher.
    queued: BTreeMap<&'static str, Vec<MossEvent>>,
    /// The surface each id-carrying toast is on, or queued for. A flow of
    /// several events about one toast (checking → result → refinement)
    /// outlives a layout change, so each event is routed against where the
    /// toast already is.
    ///
    /// A webview does not report a dismissal back, so an entry can outlive its
    /// toast. That costs a dismiss or an update sent to a surface that no
    /// longer shows the toast, which is a no-op there.
    holders: BTreeMap<String, &'static str>,
    /// Results about the OPEN FOLDER waiting for its window: the publish
    /// receipt, and a folder toast that finished while no folder window was
    /// up. Taken ONLY by the preview shell
    /// (`preview_take_workspace_feedback`) — never by the launcher, which is
    /// the app's home surface, not a stand-in workspace: a deploy toast
    /// there reads as noise from a folder the launcher knows nothing about.
    held_for_folder: Vec<MossEvent>,
}

static TOASTS: Mutex<Toasts> =
    Mutex::new(Toasts { queued: BTreeMap::new(), holders: BTreeMap::new(), held_for_folder: Vec::new() });

/// Poison-recover: a poisoned record must degrade to "still delivers
/// feedback", never to a silent permanent drop.
fn toasts() -> std::sync::MutexGuard<'static, Toasts> {
    TOASTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Append `event` to a queue. An event whose `queued_event_id` resolves to
/// `Some` REPLACES a queued entry with the same id instead of appending: the
/// queue can sit unread across several announces (a retried publish, a
/// reload), and two copies of one result is never what the user meant.
/// Id-less events append.
fn enqueue_into(q: &mut Vec<MossEvent>, event: MossEvent) {
    if let Some(id) = queued_event_id(&event) {
        if let Some(slot) = q.iter_mut().find(|e| queued_event_id(e).as_deref() == Some(id.as_str())) {
            // Cross-kind merge: an update replacing a still-queued (never
            // rendered) toast must stay RENDERABLE — a bare ShowToastUpdate
            // no-ops at render time when its toast never existed, silencing
            // the flow. The update's payload is the toast's final state.
            *slot = match (&*slot, event) {
                (MossEvent::ShowToast(_), MossEvent::ShowToastUpdate(p)) => MossEvent::ShowToast(p),
                (_, event) => event,
            };
            return;
        }
    }
    q.push(event);
}

/// The id a queued entry dedupes on (`enqueue_into`). `ShowToast`/
/// `ShowToastUpdate` key off their own payload id. `PublishReceipt` carries
/// no id field, but the invariant still applies to it: only one publish is
/// ever in flight for a workspace, so a receipt queued before the preview
/// mounts (the user never saw it) must be REPLACED by the next one, not
/// stacked behind it — a fixed id gives it the same dedup slot every toast
/// gets from its own id.
/// Every other event kind has no dedup identity and always appends.
fn queued_event_id(event: &MossEvent) -> Option<String> {
    match event {
        MossEvent::ShowToast(p) | MossEvent::ShowToastUpdate(p) => p.id.clone(),
        MossEvent::PublishReceipt(_) => Some("publish-receipt".to_string()),
        _ => None,
    }
}

/// The id of a queued toast, shown or patched. `None` for anything else in a
/// queue (the publish receipt), which no toast id may ever match.
fn queued_toast_id(event: &MossEvent) -> Option<&str> {
    match event {
        MossEvent::ShowToast(p) | MossEvent::ShowToastUpdate(p) => p.id.as_deref(),
        _ => None,
    }
}

/// One thing delivering an event does to a webview.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Remove the copy of toast `id` left on surface `on`.
    Dismiss { on: &'static str, id: String },
    /// Tell a surface to take its queue.
    Ping(&'static str),
    /// Bring the launcher window up. Always last: the launcher is persistent,
    /// so its listener is already mounted, and a cold one drains as it mounts.
    SummonLauncher,
}

/// What an event does to the toast it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToastRole<'a> {
    /// Shows toast `id`, replacing a copy already on the same surface.
    Shows(&'a str),
    /// Changes toast `id` only where it is still on screen.
    Patches(&'a str),
}

fn toast_role(event: &MossEvent) -> Option<ToastRole<'_>> {
    match event {
        MossEvent::ShowToast(p) => p.id.as_deref().map(ToastRole::Shows),
        MossEvent::ShowToastUpdate(p) => p.id.as_deref().map(ToastRole::Patches),
        _ => None,
    }
}

/// Where an event is delivered, and the stale copy to remove first.
#[derive(Debug, PartialEq, Eq)]
struct Delivery {
    to: &'static str,
    /// `(surface, toast id)`: the toast is moving here from another surface.
    dismiss: Option<(&'static str, String)>,
}

impl Toasts {
    /// Queue an event for `surface`'s next take.
    fn queue(&mut self, surface: &'static str, event: MossEvent) {
        enqueue_into(self.queued.entry(surface).or_default(), event);
    }

    /// Take everything queued for `surface`.
    fn take(&mut self, surface: &str) -> Vec<MossEvent> {
        self.queued.remove(surface).unwrap_or_default()
    }

    /// Keep a folder result for the preview shell's next take.
    fn hold_for_folder(&mut self, event: MossEvent) {
        enqueue_into(&mut self.held_for_folder, event);
    }

    /// Take everything held for the folder window.
    fn take_held(&mut self) -> Vec<MossEvent> {
        std::mem::take(&mut self.held_for_folder)
    }

    /// Queue `event` for the surface it belongs on and return what must then
    /// be done to the webviews, in order. An event with no surface returns
    /// nothing: an app-level one is dropped, a folder's is kept for the next
    /// folder window. Pull-only: a delivered event rides the queue, so a
    /// surface that is booting or reloading misses nothing — its mount-time
    /// take catches up.
    ///
    /// The event is queued BEFORE the steps run: a summoned cold launcher
    /// drains as it mounts, and the event must already be there.
    fn deliver(&mut self, target: Option<&'static str>, mut event: MossEvent, scope: Scope) -> Vec<Step> {
        // The surface draws the answer to the user's own action at once, even
        // under a waiting screen, where it holds a background result back.
        if let MossEvent::ShowToast(toast) | MossEvent::ShowToastUpdate(toast) = &mut event {
            toast.user_initiated = scope == (Scope::App { user_initiated: true });
        }
        let role = toast_role(&event);
        let what = match role {
            Some(ToastRole::Shows(id)) => format!("show {id}"),
            Some(ToastRole::Patches(id)) => format!("patch {id}"),
            None => "event".to_string(),
        };
        // Only the answer to the user's own action brings the launcher up or to
        // the front: a background result must not, and neither must a patch,
        // which changes a toast only where it is still on screen.
        let summons = scope == (Scope::App { user_initiated: true }) && !matches!(role, Some(ToastRole::Patches(_)));
        let Some(Delivery { to, dismiss }) = self.route(role, target) else {
            if scope == Scope::Workspace {
                log::info!("[Feedback] {what} held: no folder window is open");
                self.hold_for_folder(event);
            } else {
                log::info!("[Feedback] {what} dropped: no surface on screen");
            }
            return Vec::new();
        };
        log::info!("[Feedback] {what} -> {to}");

        let mut steps = Vec::new();
        if let Some((on, id)) = dismiss {
            steps.push(Step::Dismiss { on, id });
        }
        self.queue(to, event);
        steps.push(Step::Ping(to));
        if summons && to == LAUNCHER_LABEL {
            steps.push(Step::SummonLauncher);
        }
        steps
    }

    /// Route one event against the surface the user can see now (`target`).
    ///
    /// A toast that is SHOWN goes to `target`; a copy left on another surface
    /// is dismissed there, and one still waiting to be drawn there is dropped
    /// (the dismiss would miss it), so a persistent spinner is never stranded
    /// behind a layout change. A PATCH goes to the surface holding the toast, since
    /// only that copy can change; a webview ignores a patch for a toast it no
    /// longer shows.
    fn route(&mut self, role: Option<ToastRole<'_>>, target: Option<&'static str>) -> Option<Delivery> {
        match role {
            None => target.map(|to| Delivery { to, dismiss: None }),
            Some(ToastRole::Patches(id)) => {
                self.holders.get(id).copied().or(target).map(|to| Delivery { to, dismiss: None })
            }
            Some(ToastRole::Shows(id)) => {
                let to = target?;
                let left = self.holders.insert(id.to_string(), to).filter(|old| *old != to);
                if let Some(old) = left {
                    self.unqueue(&[old], id);
                }
                Some(Delivery { to, dismiss: left.map(|old| (old, id.to_string())) })
            }
        }
    }

    /// Drop toast `id` from what is waiting to be drawn on `surfaces`.
    fn unqueue(&mut self, surfaces: &[&'static str], id: &str) {
        for surface in surfaces {
            if let Some(queue) = self.queued.get_mut(surface) {
                queue.retain(|event| queued_toast_id(event) != Some(id));
            }
        }
    }

    /// `surface` has just mounted, so it draws nothing it drew before: forget
    /// that it held anything, except the toasts still queued for it, which it
    /// is about to draw. It is also shown `standing`, unless a toast with that
    /// id is already waiting: that one is newer than the standing state (the
    /// answer to a check the user just made). Returns the dismiss owed to the
    /// surface `standing` moved from.
    fn remount(&mut self, surface: &'static str, standing: Option<ToastPayload>) -> Vec<Step> {
        let waiting: Vec<String> = self
            .queued
            .get(surface)
            .into_iter()
            .flatten()
            .filter_map(|event| match toast_role(event) {
                Some(ToastRole::Shows(id)) => Some(id.to_string()),
                _ => None,
            })
            .collect();
        self.holders.retain(|id, on| *on != surface || waiting.contains(id));
        let Some(toast) = standing.filter(|toast| !toast.id.as_ref().is_some_and(|id| waiting.contains(id))) else {
            return Vec::new();
        };
        let event = MossEvent::ShowToast(toast);
        let Some(Delivery { to, dismiss }) = self.route(toast_role(&event), Some(surface)) else {
            return Vec::new();
        };
        self.queue(to, event);
        dismiss.map(|(on, id)| Step::Dismiss { on, id }).into_iter().collect()
    }

    /// Forget folder toast `id` wherever it is recorded or queued, and return
    /// the surface that must be told to remove it: the one holding it, or
    /// `target` for a toast that webview drew itself. A toast held by the
    /// launcher is the app's own that happens to share the id, and is left
    /// alone.
    fn withdraw(&mut self, id: &str, target: Option<&'static str>) -> Option<&'static str> {
        self.unqueue(&FOLDER_SURFACES, id);
        self.held_for_folder.retain(|event| queued_toast_id(event) != Some(id));
        match self.holders.get(id).copied() {
            Some(on) if !FOLDER_SURFACES.contains(&on) => None,
            Some(on) => {
                self.holders.remove(id);
                Some(on)
            }
            None => target,
        }
    }

    /// Drop what was queued for the folder window's two surfaces and what they
    /// were showing. What is held for the NEXT folder window stays.
    fn forget_folder_surfaces(&mut self) {
        for surface in FOLDER_SURFACES {
            self.queued.remove(surface);
        }
        self.holders.retain(|_, on| !FOLDER_SURFACES.contains(on));
    }
}

// ── Commands: a surface takes what was routed to it ──────────────────────────

/// A surface takes the toasts routed to it: on its drain ping, and once as it
/// mounts (`mounted`), which catches a ping that landed while it was booting
/// or reloading.
///
/// A webview that has just mounted shows nothing, whatever it showed before a
/// reload, so `mounted` also resets what Rust believes it holds and hands it
/// the app's standing toast (the update offer, or its download). Never on a
/// ping drain: that would bring a dismissed offer back with every unrelated
/// toast.
#[tauri::command]
#[specta::specta]
pub fn take_pending_toasts(app: tauri::AppHandle, webview: tauri::Webview, mounted: bool) -> Vec<MossEvent> {
    let Some(surface) = SURFACES.into_iter().find(|label| *label == webview.label()) else {
        return Vec::new();
    };
    // The launcher is its own window's surface; a folder window has one of
    // two, and only that one may draw the standing toast. Read before the
    // lock: nothing asks a window anything while holding it.
    let shows_standing = mounted
        && (surface == LAUNCHER_LABEL || surface_label(current_target(&app, Scope::Workspace)) == Some(surface));
    let mut toasts = toasts();
    if mounted {
        let standing = shows_standing.then(|| crate::updater::standing_toast(&app)).flatten();
        for step in toasts.remount(surface, standing) {
            tell(&app, step);
        }
    }
    toasts.take(surface)
}

/// Taken by the PREVIEW shell on its ping and as it mounts, alongside its own
/// queue. Folder results that finished while no folder window was open are
/// delivered by the next folder open — never by the launcher.
#[tauri::command]
#[specta::specta]
pub fn preview_take_workspace_feedback() -> Vec<MossEvent> {
    toasts().take_held()
}

/// What a Rust-built button (a toast's, the update line's, App Settings' About section's) asks for.
#[derive(Debug, PartialEq, Eq)]
enum ToastCommand {
    CheckForUpdates,
    InstallUpdate,
    RestoreSite,
    Quit,
    ChooseFolder,
    OpenSubscribers,
}

/// The fixed list of button keys (`ToastAction::event`). A webview can only
/// ask for what Rust itself put on a toast.
fn toast_command(key: &str) -> Option<ToastCommand> {
    match key {
        crate::updater::feedback::RETRY_ACTION => Some(ToastCommand::CheckForUpdates),
        crate::updater::feedback::INSTALL_ACTION => Some(ToastCommand::InstallUpdate),
        crate::startup::recent_folders::RESTORE_SITE_ACTION => Some(ToastCommand::RestoreSite),
        crate::system::shutdown::QUIT_ACTION => Some(ToastCommand::Quit),
        crate::system::nested_site_guard::CHOOSE_FOLDER_ACTION => Some(ToastCommand::ChooseFolder),
        crate::vault::ghost_browser::OPEN_SUBSCRIBERS_ACTION => Some(ToastCommand::OpenSubscribers),
        _ => None,
    }
}

/// Run the action a Rust-built toast button names.
#[tauri::command]
#[specta::specta]
pub fn toast_action(app: tauri::AppHandle, key: String) {
    match toast_command(&key) {
        Some(ToastCommand::CheckForUpdates) => crate::updater::start_manual_check(&app),
        Some(ToastCommand::InstallUpdate) => crate::updater::start_install(&app),
        Some(ToastCommand::RestoreSite) => crate::startup::recent_folders::restore_last_removed(&app),
        Some(ToastCommand::Quit) => {
            crate::system::shutdown::begin_shutdown(&app, crate::system::shutdown::ShutdownOutcome::Quit)
        }
        Some(ToastCommand::ChooseFolder) => {
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::system::commands::build_with_directory_picker(app).await {
                    log::warn!("[Feedback] folder picker from a toast failed: {e}");
                }
            });
        }
        Some(ToastCommand::OpenSubscribers) => {
            crate::events::emit_moss_event_to(&app, PREVIEW_LABEL,
                MossEvent::OpenSettingsModal { section: Some("email".into()) });
        }
        None => log::warn!("[Feedback] Unknown toast action: {key}"),
    }
}

// ── Presenting: pick the surface, queue, ping ────────────────────────────────

/// Per-surface drain-ping names. `emit_to` is audible to every webview's
/// Any-target listener, so targeting lives in the NAME: each surface
/// listens only for its own ping — registration is the filter, exactly like
/// the workspace ping below.
pub const APP_FEEDBACK_PING_LAUNCHER: &str = "app-feedback-pending-launcher";
pub const APP_FEEDBACK_PING_PREVIEW: &str = "app-feedback-pending-preview";
pub const APP_FEEDBACK_PING_ACTION_PANEL: &str = "app-feedback-pending-action-panel";

/// Per-surface names for "remove the toast you show", for the same reason:
/// a dismiss every webview heard could remove the copy the toast just moved to.
pub const APP_FEEDBACK_DISMISS_LAUNCHER: &str = "app-feedback-dismiss-launcher";
pub const APP_FEEDBACK_DISMISS_PREVIEW: &str = "app-feedback-dismiss-preview";
pub const APP_FEEDBACK_DISMISS_ACTION_PANEL: &str = "app-feedback-dismiss-action-panel";

fn app_feedback_dismiss(label: &str) -> &'static str {
    if label == LAUNCHER_LABEL {
        APP_FEEDBACK_DISMISS_LAUNCHER
    } else if label == ACTION_PANEL_LABEL {
        APP_FEEDBACK_DISMISS_ACTION_PANEL
    } else {
        APP_FEEDBACK_DISMISS_PREVIEW
    }
}

fn app_feedback_ping(label: &str) -> &'static str {
    if label == LAUNCHER_LABEL {
        APP_FEEDBACK_PING_LAUNCHER
    } else if label == ACTION_PANEL_LABEL {
        APP_FEEDBACK_PING_ACTION_PANEL
    } else {
        APP_FEEDBACK_PING_PREVIEW
    }
}

/// The target for the app's live state: the one place the three inputs of
/// [`select_feedback_target`] are read.
fn current_target(app: &tauri::AppHandle, scope: Scope) -> FeedbackTarget {
    let launcher_visible = app
        .get_webview_window(LAUNCHER_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    // On screen only as the slot's occupant (a browser-panel leaves the warm
    // editor hidden) and not mid-close, same test as `preview_tiling`'s fence.
    let panel_covers_window = app.get_webview(ACTION_PANEL_LABEL).is_some()
        && app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL).is_none()
        && !crate::system::panel_animator::is_closing()
        && app
            .try_state::<crate::system::utils::DividerState>()
            .map(|d| {
                let snap = d.snapshot();
                snap.panel_visible && snap.is_full_width
            })
            .unwrap_or(false);
    select_feedback_target(main_window_state(app), launcher_visible, panel_covers_window, scope)
}

/// The webview a target names, or `None` when no surface is on screen.
fn surface_label(target: FeedbackTarget) -> Option<&'static str> {
    match target {
        FeedbackTarget::Preview => Some(PREVIEW_LABEL),
        FeedbackTarget::ActionPanel => Some(ACTION_PANEL_LABEL),
        FeedbackTarget::Launcher => Some(LAUNCHER_LABEL),
        FeedbackTarget::None => None,
    }
}

/// Route an app-level toast: select the surface (launcher-visible wins; else
/// the folder window's surface; else summon the launcher for user-initiated
/// results, HIG-calm drop for background ones), then deliver pull-only.
/// Exactly-once rendering comes from the take-once queue, not from emit
/// targeting — the Any-target double-show class is dead by
/// construction.
pub fn present_toast_feedback(app: &tauri::AppHandle, event: MossEvent, user_initiated: bool) {
    present(app, event, Scope::App { user_initiated });
}

/// Show a toast about the OPEN FOLDER (a plugin's, a deploy's, a domain going
/// live) in that folder's window: the preview, or the editor panel when it is
/// what the user sees. With no folder window up it waits for the next one
/// (`Toasts::held_for_folder`); it never renders on, or summons, the launcher.
pub fn present_workspace_toast(app: &tauri::AppHandle, event: MossEvent) {
    present(app, event, Scope::Workspace);
}

fn present(app: &tauri::AppHandle, event: MossEvent, scope: Scope) {
    debug_assert!(matches!(event, MossEvent::ShowToast(_) | MossEvent::ShowToastUpdate(_)));
    let target = surface_label(current_target(app, scope));
    let summon = {
        // Held until the webviews have been told: two events racing would
        // otherwise interleave one's dismiss with the other's ping.
        let mut toasts = toasts();
        let mut summon = false;
        for step in toasts.deliver(target, event, scope) {
            summon |= step == Step::SummonLauncher;
            tell(app, step);
        }
        summon
    };
    // Outside the lock: showing a window waits on the main thread, and the
    // main thread may itself be waiting to present (a menu click).
    if summon {
        let _ = show_launcher_window(app, false);
    }
}

/// Tell a webview what a [`Step`] asks of it. Bringing the launcher up is the
/// caller's to do, after it has let go of the lock.
fn tell(app: &tauri::AppHandle, step: Step) {
    match step {
        Step::Dismiss { on, id } => crate::events::emit_toast_dismiss(app, on, app_feedback_dismiss(on), &id),
        Step::Ping(label) => crate::events::emit_signal_to(app, label, app_feedback_ping(label)),
        Step::SummonLauncher => {}
    }
}

/// Remove toast `id`: a plugin withdrawing its own toast. Told to the folder
/// surface showing it, or to the folder's current surface for a toast that
/// webview drew itself; a copy still waiting in a queue is dropped unshown.
pub fn dismiss_workspace_toast(app: &tauri::AppHandle, id: &str) {
    let target = surface_label(current_target(app, Scope::Workspace));
    let mut toasts = toasts();
    if let Some(on) = toasts.withdraw(id, target) {
        tell(app, Step::Dismiss { on, id: id.to_string() });
    }
}

/// The folder window closed: what was queued for its two surfaces was about a
/// moment that has passed, and the toasts they showed are gone with them.
pub fn forget_folder_surfaces() {
    toasts().forget_folder_surfaces();
}

// ── Folder results with no toast surface of their own ───────────────────────

/// Plain Tauri event pinging the preview shell that a folder result is held.
/// Carries no payload — the result itself always rides the queue, and the
/// shell responds by taking it (`preview_take_workspace_feedback`).
pub const WORKSPACE_FEEDBACK_PING: &str = "workspace-feedback-pending";

/// Announce a completed publish via its receipt — held for the preview shell
/// + a ping (pull-only, see `queue_workspace_feedback_and_ping`). Not routed
/// through the `push_site` invoke promise, which a webview reload destroys
/// ("Couldn't find callback id …") — the user then saw a finished deploy with
/// no confirmation. Deliberately NOT `present_toast_feedback`: a publish
/// confirmation is about the open folder, so it must never render on (or
/// summon) the launcher. And not `present_workspace_toast` either: the receipt
/// is a dialog only the preview shell can draw.
///
/// Replaces the `deploy_success_toast`/`announce_deploy_success` pair.
/// Same delivery
/// contract, a richer payload than a toast id + host link.
pub fn announce_publish_receipt(app: &tauri::AppHandle, receipt: PublishReceipt) {
    queue_workspace_feedback_and_ping(&mut toasts(), MossEvent::PublishReceipt(receipt), &mut |label, name| {
        crate::events::emit_signal_to(app, label, name);
    });
}

/// Deliver a folder result pull-only: ALWAYS hold it, then ping the preview
/// shell.
///
/// There is deliberately no push/emit branch and no launcher parameter:
/// - a live shell takes on the ping (near-instant);
/// - a booting shell (mid-reload) or absent shell misses the ping harmlessly —
///   its mount-time take catches up;
/// - the launcher can never see this queue, so folder results never render
///   on the app's home surface.
/// Take-once makes double-delivery impossible, which is what lets "hold
/// always + ping" replace the old readiness-guessing Emit/Enqueue split.
/// Best-effort across processes: the queue is process memory.
fn queue_workspace_feedback_and_ping(toasts: &mut Toasts, event: MossEvent, ping: &mut dyn FnMut(&str, &str)) {
    toasts.hold_for_folder(event);
    ping(PREVIEW_LABEL, WORKSPACE_FEEDBACK_PING);
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::main_window::MainWindowState::*;

    use FeedbackTarget as T;

    /// The user's own app-level action, the scope most delivery tests run in.
    const USER: Scope = Scope::App { user_initiated: true };

    /// The whole table for app-level feedback: (window state, launcher
    /// visible, editor covers window, user initiated) -> where the toast goes.
    #[test]
    fn feedback_goes_to_the_surface_the_user_can_see() {
        let cases = [
            // The launcher wins whenever it is on screen.
            (Interactive, true, false, true, T::Launcher),
            (Document, true, false, false, T::Launcher),
            (Dormant, true, false, true, T::Launcher),
            // Split view and preview-only: the preview shell.
            (Interactive, false, false, true, T::Preview),
            (Interactive, false, false, false, T::Preview),
            // A site's full-width editor hides the preview natively.
            (Interactive, false, true, true, T::ActionPanel),
            (Interactive, false, true, false, T::ActionPanel),
            // No preview exists, the editor panel is the surface,
            // user-initiated or not.
            (Document, false, true, true, T::ActionPanel),
            (Document, false, false, false, T::ActionPanel),
            // No surface: summon the launcher only for the user's own action.
            (Dormant, false, false, true, T::Launcher),
            (Absent, false, false, true, T::Launcher),
            (Dormant, false, false, false, T::None),
            (Absent, false, false, false, T::None),
        ];
        for (main, launcher, covers, user, want) in cases {
            assert_eq!(
                select_feedback_target(main, launcher, covers, Scope::App { user_initiated: user }),
                want,
                "{main:?} launcher={launcher} covers={covers} user={user}"
            );
        }
    }

    /// A toast about the open folder (a plugin's, a deploy's) goes to that
    /// folder's window whatever the launcher is doing, and to no surface when
    /// no folder window is up: (window state, launcher visible, editor covers).
    #[test]
    fn folder_feedback_never_goes_to_the_launcher() {
        let cases = [
            (Interactive, false, false, T::Preview),
            (Interactive, true, false, T::Preview),
            (Interactive, true, true, T::ActionPanel),
            (Document, true, false, T::ActionPanel),
            (Dormant, true, false, T::None),
            (Absent, false, false, T::None),
        ];
        for (main, launcher, covers, want) in cases {
            assert_eq!(
                select_feedback_target(main, launcher, covers, Scope::Workspace),
                want,
                "{main:?} launcher={launcher} covers={covers}"
            );
        }
    }

    /// The manual check's flow across a layout change: the spinner goes up in
    /// split view (preview), the user goes full-width, and the result arrives.
    #[test]
    fn a_shown_toast_follows_the_user_and_clears_the_copy_it_left() {
        let mut toasts = Toasts::default();
        let shows = Some(ToastRole::Shows("update-check"));

        let first = toasts.route(shows, Some(PREVIEW_LABEL));
        assert_eq!(first, Some(Delivery { to: PREVIEW_LABEL, dismiss: None }));

        let moved = toasts.route(shows, Some(ACTION_PANEL_LABEL));
        assert_eq!(
            moved,
            Some(Delivery {
                to: ACTION_PANEL_LABEL,
                dismiss: Some((PREVIEW_LABEL, "update-check".to_string())),
            })
        );

        // Same surface again: replaced in place, nothing to clear.
        let again = toasts.route(shows, Some(ACTION_PANEL_LABEL));
        assert_eq!(again, Some(Delivery { to: ACTION_PANEL_LABEL, dismiss: None }));
    }

    /// The diagnosis refinement lands ~6s after the failure toast. It must
    /// reach the copy on screen even if the user changed layout in between.
    #[test]
    fn a_patch_goes_to_the_surface_holding_the_toast() {
        let mut toasts = Toasts::default();
        toasts.route(Some(ToastRole::Shows("update-check")), Some(PREVIEW_LABEL));

        let patch = toasts.route(Some(ToastRole::Patches("update-check")), Some(ACTION_PANEL_LABEL));
        assert_eq!(patch, Some(Delivery { to: PREVIEW_LABEL, dismiss: None }));
        // A patch does not move the toast.
        assert_eq!(toasts.holders.get("update-check"), Some(&PREVIEW_LABEL));

        // Never shown anywhere: the current surface gets it (a no-op there).
        let orphan = toasts.route(Some(ToastRole::Patches("other")), Some(LAUNCHER_LABEL));
        assert_eq!(orphan, Some(Delivery { to: LAUNCHER_LABEL, dismiss: None }));
    }

    #[test]
    fn a_toast_with_no_surface_to_show_on_is_dropped_and_holds_nothing() {
        let mut toasts = Toasts::default();
        assert_eq!(toasts.route(Some(ToastRole::Shows("update-check")), None), None);
        assert!(toasts.holders.is_empty());
        assert_eq!(toasts.route(None, None), None);
    }

    #[test]
    fn each_event_names_the_toast_it_touches() {
        assert_eq!(toast_role(&MossEvent::ShowToast(test_toast("a"))), Some(ToastRole::Shows("a")));
        assert_eq!(toast_role(&MossEvent::ShowToastUpdate(test_toast("a"))), Some(ToastRole::Patches("a")));
        assert_eq!(
            toast_role(&MossEvent::ShowToast(crate::system::utils::ToastPayload::ack("no id"))),
            None
        );
    }

    /// `emit_to` is heard by every webview, so a surface is addressed by the
    /// event NAME it alone listens for.
    #[test]
    fn each_surface_has_its_own_ping_and_dismiss_names() {
        assert_eq!(app_feedback_ping(LAUNCHER_LABEL), APP_FEEDBACK_PING_LAUNCHER);
        assert_eq!(app_feedback_ping(PREVIEW_LABEL), APP_FEEDBACK_PING_PREVIEW);
        assert_eq!(app_feedback_ping(ACTION_PANEL_LABEL), APP_FEEDBACK_PING_ACTION_PANEL);
        assert_eq!(app_feedback_dismiss(LAUNCHER_LABEL), APP_FEEDBACK_DISMISS_LAUNCHER);
        assert_eq!(app_feedback_dismiss(PREVIEW_LABEL), APP_FEEDBACK_DISMISS_PREVIEW);
        assert_eq!(app_feedback_dismiss(ACTION_PANEL_LABEL), APP_FEEDBACK_DISMISS_ACTION_PANEL);
    }

    fn test_toast(msg: &str) -> crate::system::utils::ToastPayload {
        crate::system::utils::ToastPayload::ack(msg).with_id(msg)
    }

    /// App-level feedback is pull-only — the event rides the selected
    /// surface's OWN queue and only that surface is pinged. Another surface
    /// draining (the launcher mounting, a hidden editor) takes nothing, so it
    /// can neither render the toast in the wrong window nor discard it.
    #[test]
    fn an_event_is_queued_for_and_pings_only_its_surface() {
        let mut toasts = Toasts::default();

        let steps = toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("logs-sent")), USER);

        assert_eq!(steps, vec![Step::Ping(PREVIEW_LABEL)]);
        assert!(toasts.take(LAUNCHER_LABEL).is_empty());
        assert!(toasts.take(ACTION_PANEL_LABEL).is_empty());
        assert_eq!(toasts.take(PREVIEW_LABEL).len(), 1, "event rides its surface's queue");
        assert!(toasts.take_held().is_empty(), "workspace queue untouched");
    }

    /// The manual check across a layout change, end to end: the spinner went
    /// up on the preview, the user went full-width, the result arrives. The
    /// spinner must be removed from the preview or it spins there forever.
    #[test]
    fn a_toast_that_moved_is_dismissed_where_it_was_left() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);

        let steps = toasts.deliver(Some(ACTION_PANEL_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);

        assert_eq!(
            steps,
            vec![
                Step::Dismiss { on: PREVIEW_LABEL, id: "update-check".to_string() },
                Step::Ping(ACTION_PANEL_LABEL),
            ]
        );
        assert_eq!(toasts.take(ACTION_PANEL_LABEL).len(), 1);
    }

    /// A user's own action with nothing on screen brings the launcher up to
    /// show the result. A later patch of that toast must not: it only changes
    /// a toast still on screen, and the user may have closed the launcher.
    #[test]
    fn showing_a_toast_summons_the_launcher_and_patching_it_does_not() {
        let mut toasts = Toasts::default();

        let shown = toasts.deliver(Some(LAUNCHER_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);
        assert_eq!(shown, vec![Step::Ping(LAUNCHER_LABEL), Step::SummonLauncher]);

        let patched = toasts.deliver(None, MossEvent::ShowToastUpdate(test_toast("update-check")), USER);
        assert_eq!(patched, vec![Step::Ping(LAUNCHER_LABEL)]);
    }

    /// Send Logs under a waiting screen: the toast and its result both carry
    /// the mark the surface draws at once on. A background toast carries none.
    #[test]
    fn only_the_answer_to_the_users_own_action_is_marked_user_initiated() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("send-logs")), USER);
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToastUpdate(test_toast("send-logs")), USER);
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("plugin")), Scope::Workspace);
        let marks: Vec<bool> = toasts
            .take(PREVIEW_LABEL)
            .into_iter()
            .map(|event| match event {
                MossEvent::ShowToast(toast) | MossEvent::ShowToastUpdate(toast) => toast.user_initiated,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(marks, [true, false], "the patch merged into its still-queued toast, which keeps the mark");
    }

    /// A background result with no surface on screen is dropped WITHOUT
    /// queueing: a queued one would pop at some unrelated later mount.
    #[test]
    fn an_event_with_no_surface_is_neither_queued_nor_pinged() {
        let mut toasts = Toasts::default();

        let steps = toasts.deliver(None, MossEvent::ShowToast(test_toast("update-check")), USER);

        assert!(steps.is_empty());
        for label in [LAUNCHER_LABEL, PREVIEW_LABEL, ACTION_PANEL_LABEL] {
            assert!(toasts.take(label).is_empty());
        }
    }

    /// A deploy's or a plugin's toast that finishes after its folder window
    /// closed is kept for the next folder window, not shown on the launcher
    /// and not lost.
    #[test]
    fn a_folder_toast_with_no_folder_window_waits_for_the_next_one() {
        let mut toasts = Toasts::default();

        let steps = toasts.deliver(None, MossEvent::ShowToast(test_toast("domain-live")), Scope::Workspace);

        assert!(steps.is_empty(), "no surface to ping");
        for label in [LAUNCHER_LABEL, PREVIEW_LABEL, ACTION_PANEL_LABEL] {
            assert!(toasts.take(label).is_empty());
        }
        assert_eq!(toasts.take_held().len(), 1, "held for the next folder window");
    }

    /// A plugin dismissing its toast reaches the surface the toast is on, and
    /// a copy not drawn yet is never drawn.
    #[test]
    fn a_withdrawn_toast_is_removed_where_it_is_shown_and_where_it_waits() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(ACTION_PANEL_LABEL), MossEvent::ShowToast(test_toast("deploy")), USER);
        toasts.hold_for_folder(MossEvent::ShowToast(test_toast("deploy")));
        toasts.hold_for_folder(MossEvent::ShowToast(test_toast("other")));

        assert_eq!(toasts.withdraw("deploy", Some(PREVIEW_LABEL)), Some(ACTION_PANEL_LABEL));

        assert!(toasts.holders.is_empty());
        assert!(toasts.take(ACTION_PANEL_LABEL).is_empty(), "the queued copy is dropped");
        assert_eq!(toasts.take_held().len(), 1, "only the other toast still waits");
        // A toast the webview drew itself has no holder: the folder's current
        // surface is told, and ignores an id it does not show.
        assert_eq!(toasts.withdraw("drawn-by-the-shell", Some(PREVIEW_LABEL)), Some(PREVIEW_LABEL));
        assert_eq!(toasts.withdraw("drawn-by-the-shell", None), None);
    }

    /// A plugin naming an id the app itself uses (the update offer's) cannot
    /// remove the app's toast from the launcher, shown or still waiting.
    #[test]
    fn a_plugin_cannot_withdraw_the_apps_own_toast_from_the_launcher() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(LAUNCHER_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);

        assert_eq!(toasts.withdraw("update-check", Some(PREVIEW_LABEL)), None);

        assert_eq!(toasts.holders.get("update-check"), Some(&LAUNCHER_LABEL));
        assert_eq!(toasts.take(LAUNCHER_LABEL).len(), 1);
    }

    /// A publish receipt shares the workspace queue under a fixed dedup id; a
    /// plugin dismissing a toast by that name must not take the receipt.
    #[test]
    fn withdrawing_a_toast_never_drops_a_queued_publish_receipt() {
        let mut toasts = Toasts::default();
        let receipt = PublishReceipt::from_moss_push("https://one.mosspub.com", 3, 0, true, "gen-1".to_string());
        toasts.hold_for_folder(MossEvent::PublishReceipt(receipt));

        toasts.withdraw("publish-receipt", None);

        assert_eq!(toasts.take_held().len(), 1);
    }

    /// A window that reloads has lost its toasts, so Rust stops routing patches
    /// to it; and it is handed the update offer, which is how an update found
    /// before the window existed reaches the user.
    #[test]
    fn a_surface_that_mounts_holds_nothing_and_takes_the_standing_toast() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("send-logs")), USER);
        toasts.deliver(Some(LAUNCHER_LABEL), MossEvent::ShowToast(test_toast("elsewhere")), USER);
        // Both were drawn, then the preview reloaded.
        toasts.take(PREVIEW_LABEL);
        toasts.take(LAUNCHER_LABEL);

        toasts.remount(PREVIEW_LABEL, Some(test_toast("update-check")));

        assert_eq!(toasts.holders.get("send-logs"), None, "the reloaded window no longer shows it");
        assert_eq!(toasts.holders.get("elsewhere"), Some(&LAUNCHER_LABEL), "another window's toast is untouched");
        assert_eq!(toasts.holders.get("update-check"), Some(&PREVIEW_LABEL));
        assert_eq!(toasts.take(PREVIEW_LABEL).len(), 1, "the offer is the first thing it takes");

        // With no standing toast a mount queues nothing.
        toasts.remount(PREVIEW_LABEL, None);
        assert!(toasts.take(PREVIEW_LABEL).is_empty());
    }

    /// Closing the folder window empties what was routed to its two surfaces;
    /// the launcher's queue and toasts are another window's.
    #[test]
    fn closing_the_folder_window_forgets_its_surfaces_only() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("on-preview")), USER);
        toasts.deliver(Some(ACTION_PANEL_LABEL), MossEvent::ShowToast(test_toast("on-editor")), USER);
        toasts.deliver(Some(LAUNCHER_LABEL), MossEvent::ShowToast(test_toast("on-launcher")), USER);
        toasts.hold_for_folder(MossEvent::ShowToast(test_toast("for-the-next-window")));

        toasts.forget_folder_surfaces();

        assert!(toasts.take(PREVIEW_LABEL).is_empty());
        assert!(toasts.take(ACTION_PANEL_LABEL).is_empty());
        assert_eq!(toasts.take(LAUNCHER_LABEL).len(), 1);
        assert_eq!(toasts.holders.keys().collect::<Vec<_>>(), vec!["on-launcher"]);
        assert_eq!(toasts.take_held().len(), 1, "what waits for the next folder window stays");
    }

    /// The folder window's teardown is what calls it. Without the call, a toast
    /// routed to a window that closed first is drawn when the next one opens.
    #[test]
    fn closing_the_folder_window_is_what_forgets_its_surfaces() {
        let shutdown = include_str!("shutdown.rs");
        let body = &shutdown[shutdown.find("fn teardown_workspace_body(").expect("the teardown")..];
        let body = &body[..body.find("\n\u{7d}\n").expect("fn end")];
        assert!(body.contains("feedback_router::forget_folder_surfaces()"), "{body}");
    }

    /// A check started while the preview was still booting: its spinner is
    /// queued for the preview, which then mounts and draws it. The preview must
    /// still count as holding it, or the result shown elsewhere after a layout
    /// change would leave that spinner spinning.
    #[test]
    fn a_toast_drawn_by_the_mount_itself_is_still_held_there() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);

        toasts.remount(PREVIEW_LABEL, None);
        assert_eq!(toasts.take(PREVIEW_LABEL).len(), 1);

        let moved = toasts.deliver(Some(ACTION_PANEL_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);
        assert_eq!(moved[0], Step::Dismiss { on: PREVIEW_LABEL, id: "update-check".to_string() });
    }

    /// The answer to a check the user just made is newer than the standing
    /// offer; a mount must not swap it for the offer.
    #[test]
    fn the_standing_toast_never_replaces_a_newer_one_waiting_under_its_id() {
        let mut toasts = Toasts::default();
        let failed = crate::system::utils::ToastPayload::ack("Couldn't check").with_id("update-check");
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(failed), USER);

        let offer = crate::system::utils::ToastPayload::ack("Ready to install").with_id("update-check");
        toasts.remount(PREVIEW_LABEL, Some(offer));

        let taken = toasts.take(PREVIEW_LABEL);
        assert_eq!(taken.len(), 1);
        let MossEvent::ShowToast(toast) = &taken[0] else { panic!("a toast, got {:?}", taken[0]) };
        assert_eq!(toast.what, "Couldn't check");
    }

    /// A download's progress, or an update found in the background, is shown
    /// on the launcher when that is what is on screen, but never brings it up
    /// or to the front: only the answer to the user's own action does.
    #[test]
    fn a_background_toast_never_raises_the_launcher() {
        let mut toasts = Toasts::default();
        let background = Scope::App { user_initiated: false };

        let steps = toasts.deliver(Some(LAUNCHER_LABEL), MossEvent::ShowToast(test_toast("update-check")), background);

        assert_eq!(steps, vec![Step::Ping(LAUNCHER_LABEL)]);
    }

    /// The dismiss sent to the surface a toast left reaches only a toast that
    /// is drawn. A copy still waiting there (the webview was booting) has to
    /// go too, or it is drawn later on a surface the toast has left.
    #[test]
    fn a_toast_that_moves_leaves_no_copy_waiting_behind() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("unrelated")), USER);

        toasts.deliver(Some(ACTION_PANEL_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);

        let left: Vec<_> = toasts.take(PREVIEW_LABEL).iter().filter_map(queued_event_id).collect();
        assert_eq!(left, vec!["unrelated"]);
    }

    /// The standing toast moves like any other: handed to a window that
    /// mounts, it is removed from the window that showed it.
    #[test]
    fn the_standing_toast_handed_to_a_mount_leaves_the_window_that_had_it() {
        let mut toasts = Toasts::default();
        toasts.deliver(Some(PREVIEW_LABEL), MossEvent::ShowToast(test_toast("update-check")), USER);
        toasts.take(PREVIEW_LABEL);

        let steps = toasts.remount(LAUNCHER_LABEL, Some(test_toast("update-check")));

        assert_eq!(steps, vec![Step::Dismiss { on: PREVIEW_LABEL, id: "update-check".to_string() }]);
        assert_eq!(toasts.take(LAUNCHER_LABEL).len(), 1);
    }

    /// A patch waiting for a toast that is not on screen draws nothing, so it
    /// must not stand in for the offer.
    #[test]
    fn a_waiting_patch_does_not_keep_the_standing_toast_away() {
        let mut toasts = Toasts::default();
        toasts.queue(PREVIEW_LABEL, MossEvent::ShowToastUpdate(test_toast("update-check")));

        toasts.remount(PREVIEW_LABEL, Some(test_toast("update-check")));

        let taken = toasts.take(PREVIEW_LABEL);
        assert!(matches!(taken.as_slice(), [MossEvent::ShowToast(_)]), "{taken:?}");
    }

    /// The buttons Rust puts on a toast, and nothing else, do something.
    #[test]
    fn each_button_key_names_its_command_and_an_unknown_key_names_none() {
        use crate::updater::feedback::{INSTALL_ACTION, RETRY_ACTION};
        assert_eq!(toast_command(RETRY_ACTION), Some(ToastCommand::CheckForUpdates));
        assert_eq!(toast_command(INSTALL_ACTION), Some(ToastCommand::InstallUpdate));
        assert_eq!(
            toast_command(crate::startup::recent_folders::RESTORE_SITE_ACTION),
            Some(ToastCommand::RestoreSite)
        );
        assert_eq!(toast_command(crate::system::shutdown::QUIT_ACTION), Some(ToastCommand::Quit));
        assert_eq!(
            toast_command(crate::system::nested_site_guard::CHOOSE_FOLDER_ACTION),
            Some(ToastCommand::ChooseFolder)
        );
        assert_eq!(
            toast_command(crate::vault::ghost_browser::OPEN_SUBSCRIBERS_ACTION),
            Some(ToastCommand::OpenSubscribers)
        );
        assert_eq!(toast_command("open-url:https://example.com"), None);
        assert_eq!(toast_command(""), None);
    }

    /// A result update landing before its still-queued ack
    /// was drained must MERGE into a renderable toast — a bare queued
    /// ShowToastUpdate no-ops at render time (updateToast on an id that never
    /// rendered), silencing the whole flow.
    #[test]
    fn queued_update_replacing_an_unrendered_ack_merges_into_a_toast() {
        let mut toasts = Toasts::default();
        toasts.queue(LAUNCHER_LABEL, MossEvent::ShowToast(
            crate::system::utils::ToastPayload::ack("Sending logs…").with_id("send-logs"),
        ));
        toasts.queue(LAUNCHER_LABEL, MossEvent::ShowToastUpdate(
            crate::system::utils::ToastPayload::ack("Logs sent. Reference: R-1").with_id("send-logs"),
        ));
        let drained = toasts.take(LAUNCHER_LABEL);
        assert_eq!(drained.len(), 1, "same id replaces, never stacks");
        match &drained[0] {
            MossEvent::ShowToast(p) => {
                assert_eq!(p.what, "Logs sent. Reference: R-1", "the update's payload wins");
            }
            other => panic!("must drain as a renderable ShowToast, got {other:?}"),
        }
    }

    #[test]
    fn pending_feedback_drains_fifo_and_empties() {
        let mut toasts = Toasts::default();
        toasts.queue(LAUNCHER_LABEL, MossEvent::ShowToast(test_toast("a")));
        toasts.queue(LAUNCHER_LABEL, MossEvent::ShowToast(test_toast("b")));
        let drained = toasts.take(LAUNCHER_LABEL);
        assert_eq!(drained.len(), 2);
        assert!(toasts.take(LAUNCHER_LABEL).is_empty(), "second drain empty");
    }

    /// `announce_publish_receipt` queues
    /// via `queue_workspace_feedback_and_ping`, so this exercises that same call shape —
    /// only the `&tauri::AppHandle`-bound emit closure is swapped for a recording one,
    /// since this crate has no mock `AppHandle` for unit tests. A `PublishReceipt` has
    /// no `id` field of its own; `queued_event_id`'s fixed `"publish-receipt"` id is what
    /// makes a second announce (this one differs in both url and generation) replace the
    /// first instead of stacking behind it.
    #[test]
    fn announcing_publish_receipt_twice_queues_exactly_one_entry() {
        let mut toasts = Toasts::default();
        toasts.take_held();
        let mut noop = |_label: &str, _name: &str| {};
        let first = PublishReceipt::from_moss_push("https://one.mosspub.com", 3, 0, true, "gen-1".to_string());
        let second = PublishReceipt::from_moss_push("https://two.mosspub.com", 5, 1, false, "gen-2".to_string());
        queue_workspace_feedback_and_ping(&mut toasts, MossEvent::PublishReceipt(first), &mut noop);
        queue_workspace_feedback_and_ping(&mut toasts, MossEvent::PublishReceipt(second.clone()), &mut noop);
        let drained = toasts.take_held();
        assert_eq!(drained.len(), 1, "re-announcing must replace, not append");
        let MossEvent::PublishReceipt(receipt) = &drained[0] else {
            panic!("expected a PublishReceipt, got {:?}", drained[0]);
        };
        assert_eq!(receipt, &second, "the latest receipt wins, in full");
    }

    // ── Workspace-scoped feedback: pull-only delivery ─────────

    /// Pull-only: every announce ENQUEUES (never a direct render emit)
    /// and pings the preview shell. A live shell drains on the ping; a
    /// booting/absent shell misses the ping harmlessly and catches up via its
    /// mount-time drain. Take-once draining makes double-delivery impossible,
    /// so the old Interactive-but-listeners-not-mounted loss windows close by
    /// construction — there is no readiness to guess.
    #[test]
    fn announce_enqueues_and_pings_the_preview_shell() {
        let mut toasts = Toasts::default();
        let mut pings: Vec<(String, String)> = Vec::new();
        queue_workspace_feedback_and_ping(&mut toasts, 
            MossEvent::ShowToast(test_toast("published")),
            &mut |label, name| pings.push((label.to_string(), name.to_string())),
        );
        assert_eq!(
            pings,
            vec![(PREVIEW_LABEL.to_string(), WORKSPACE_FEEDBACK_PING.to_string())],
            "exactly one ping, to the preview shell only",
        );
        assert!(toasts.take(LAUNCHER_LABEL).is_empty(), "launcher queue untouched");
        assert!(toasts.take(PREVIEW_LABEL).is_empty(), "the preview's app queue too");
        let queued = toasts.take_held();
        assert_eq!(queued.len(), 1, "the toast itself rides the queue, not the ping");
        assert_eq!(queued_event_id(&queued[0]).as_deref(), Some("published"));
    }

    /// The workspace queue is drained ONLY by the preview shell's mount. The
    /// launcher's drain must never see (and thus never render) a queued deploy
    /// confirmation.
    #[test]
    fn workspace_queue_is_invisible_to_the_launcher_drain() {
        let mut toasts = Toasts::default();
        toasts.hold_for_folder(MossEvent::ShowToast(test_toast("queued")));
        assert!(
            toasts.take(LAUNCHER_LABEL).is_empty(),
            "launcher drain must not surface workspace feedback",
        );
        let workspace = toasts.take_held();
        assert_eq!(workspace.len(), 1, "preview drain delivers it, exactly once");
        assert_eq!(queued_event_id(&workspace[0]).as_deref(), Some("queued"));
        assert!(toasts.take_held().is_empty(), "draining is a take");
    }

    /// The retried-publish case specifically: SAME site (url unchanged), a
    /// second generation queued before the preview ever drained the first.
    /// The user only ever meant the latest publish to be confirmed — same
    /// id-dedup semantics as the app-level queue's `ShowToast`/`ShowToastUpdate`
    /// branch, generalized in `queued_event_id` to cover `PublishReceipt` too.
    #[test]
    fn workspace_reannounce_replaces_not_appends() {
        let mut toasts = Toasts::default();
        toasts.take_held();
        let mut noop = |_label: &str, _name: &str| {};
        let stale = PublishReceipt::from_moss_push("https://tide.mosspub.com", 2, 0, false, "gen-100".to_string());
        let latest = PublishReceipt::from_moss_push("https://tide.mosspub.com", 4, 0, false, "gen-101".to_string());
        queue_workspace_feedback_and_ping(&mut toasts, MossEvent::PublishReceipt(stale), &mut noop);
        queue_workspace_feedback_and_ping(&mut toasts, MossEvent::PublishReceipt(latest), &mut noop);
        let drained = toasts.take_held();
        assert_eq!(drained.len(), 1, "re-announcing must replace, not append");
        let MossEvent::PublishReceipt(receipt) = &drained[0] else {
            panic!("expected a PublishReceipt, got {:?}", drained[0]);
        };
        assert_eq!(receipt.generation_id, "gen-101", "the latest generation wins");
    }

}
