//! The nested-moss-folder guard: keep two stacked `.moss/` roots from ever
//! being minted, and repair the ones that already were.
//!
//! Detection lives in `moss_build::nested_roots` (pure, bounded, injectable);
//! this module is the app-side DECISION layer: it maps a
//! [`NestedRootsReport`] through the decision table to a [`GuardDecision`],
//! asks the user on the threshold screen when a
//! preview webview is alive to render it — wire contract in [`wire`],
//! surface seam in [`screen`] — falls back to `tauri-plugin-dialog` when no
//! webview exists yet (fresh opens mount the window only after the guard
//! settles), and runs the remediation flow for roots where the damage is
//! already done.
//!
//! A double vault asks one question: the losing side is un-vaulted, with no ack bookkeeping.

use moss_build::nested_roots::{
    classify_root, find_nested_roots, owns_moss, scan_below, NestedRootInfo, NestedRootsReport,
    RootClass, ScanLimits,
};
use std::path::{Path, PathBuf};
use crate::system::utils::dialog::ask;

pub mod remediation;
pub mod screen;
mod open_step;
pub mod wire;

pub use remediation::{remediate_accidental_root, RemediationOutcome};
pub(crate) use remediation::moss_dir_is_pristine;
use screen::ThresholdScreen;
use open_step::{settle_open, OpenStep};
#[cfg(test)]
use open_step::{plan_with_arrival_wait, ARRIVAL_DEADLINE};

/// What the user (or the table's fast path) decided about an open request.
/// `OpenNested` carries the absolute path to open INSTEAD — a nested site.
/// `unasked` is true when the guard chose it, not the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardDecision {
    OpenHere,
    OpenNested { path: String, unasked: bool },
    Cancel,
}

// What opening a folder that is not a site does, the primary-site pick and the
// CLI refusals live in moss-build, so moss-cli shares one policy.
pub use moss_build::cli::site_guard::{
    cli_refusal_message, class_description, default_limits, guard_cli_open, pick_primary,
    plan_unowned_open, request_copy_evidence, restore_moss_copy, scan_and_plan, Listing, UnownedPlan,
};

/// Which side of the double-vault question moss guesses is the real site.
/// `Nested` carries an index into
/// `NestedRootsReport::nested`. A suggestion is a DEFAULT — it decides which
/// option is primary/focused on the surface — never a silent decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteSuggestion {
    Outer,
    Nested(usize),
}

/// The double-vault question as handed to the surface: the detector's report plus
/// the decision layer's guess. It is the ONE wire-shaped
/// type — the frontend renders `suggestion`, it never
/// re-derives the policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoubleVaultQuestion {
    pub report: NestedRootsReport,
    pub suggestion: Option<SiteSuggestion>,
}

/// The confidence-ordered guess at which folder is the real site.
///
/// 1. The outer root is provider-root/home-shaped and a nested site exists →
///    the nested site (nobody's site is their whole Google Drive). With more
///    than one nested candidate, the uniquely-published one; if zero or
///    several are published, no suggestion among them.
/// 2. Exactly one side is non-pristine (identity secret, `site_id`, or
///    user-authored data) → that side: a pristine `.moss` is scaffolding, a
///    non-pristine one is a real site.
/// 3. Neither fires → `None`; the surface presents the candidates as peers.
///
/// Pure over the report plus per-side pristineness (the two facts that need
/// filesystem reads are computed by the caller), so every rule is testable.
pub(crate) fn suggest_site(
    report: &NestedRootsReport,
    outer_pristine: bool,
    nested_pristine: &[bool],
) -> Option<SiteSuggestion> {
    // Shape first. Consumes its case entirely: an ambiguous drive-shaped
    // outer never falls through to the pristineness rule.
    if report.root_class != RootClass::Normal && !report.nested.is_empty() {
        if report.nested.len() == 1 {
            return Some(SiteSuggestion::Nested(0));
        }
        let mut published = report
            .nested
            .iter()
            .enumerate()
            .filter(|(_, n)| n.published == Some(true));
        return match (published.next(), published.next()) {
            (Some((i, _)), None) => Some(SiteSuggestion::Nested(i)),
            _ => None,
        };
    }

    // Then pristineness: exactly one non-pristine party across both sides.
    let mut non_pristine: Vec<SiteSuggestion> = Vec::new();
    if !outer_pristine {
        non_pristine.push(SiteSuggestion::Outer);
    }
    for (i, pristine) in nested_pristine.iter().enumerate() {
        if !pristine {
            non_pristine.push(SiteSuggestion::Nested(i));
        }
    }
    match non_pristine.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// The one site an unowned open goes straight into, without asking: an
/// ordinary folder (never a drive, home or Desktop-class root) whose walk
/// finished, whose own listing was read whole, with no copy of `.moss` that
/// could be the folder's own site, and exactly one site below it. Anything
/// else could hide a second site or be the person's real one, so it asks.
pub(crate) fn opens_directly(report: &NestedRootsReport) -> Option<&NestedRootInfo> {
    match report.nested.as_slice() {
        [only]
            if report.root_class == RootClass::Normal
                && !report.truncated
                && report.root_listing_complete
                && !report.moss_copies.iter().any(|c| c.is_site_data()) =>
        {
            Some(only)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// GUI guard
// ---------------------------------------------------------------------------

/// The toast key of [`opened_inside_toast`]'s one action: the folder picker.
pub const CHOOSE_FOLDER_ACTION: &str = "folder:choose";

/// What the window says after the guard went into the one site inside the
/// folder the person opened: where it landed, and the way back out.
pub fn opened_inside_toast(
    lang: crate::infra::app_config::AppLanguage,
    asked_for: &Path,
    site: &Path,
) -> crate::system::utils::ToastPayload {
    let t = |key| crate::infra::app_strings::app_t(lang, key);
    crate::system::utils::ToastPayload {
        actions: Some(vec![crate::system::utils::ToastAction::new(t("guard_choose_folder"), CHOOSE_FOLDER_ACTION)]),
        // The only sign of where the open landed, so it waits to be seen.
        await_attention: Some(true),
        ..crate::system::utils::ToastPayload::advisory(
            t("guard_opened_inside").replace("{name}", &folder_name(site)).replace("{folder}", &folder_name(asked_for)),
            // The one severity the toast draws as plain information.
            moss_build::advisory::Severity::ShippedDegraded,
        )
    }
}

/// What the window says after an open of a folder inside a site went to the
/// whole site: publishing from there sends all of it, so the person is told.
pub fn opened_whole_site_toast(
    lang: crate::infra::app_config::AppLanguage,
    opened: &Path,
    site: &Path,
) -> crate::system::utils::ToastPayload {
    let t = |key| crate::infra::app_strings::app_t(lang, key);
    crate::system::utils::ToastPayload {
        await_attention: Some(true),
        ..crate::system::utils::ToastPayload::advisory(
            t("guard_opened_whole_site").replace("{name}", &folder_name(site)).replace("{folder}", &folder_name(opened)),
            moss_build::advisory::Severity::ShippedDegraded,
        )
    }
}

/// The one notice an open owes: the site it went into below the folder, or
/// the whole site it went up to from a folder inside it.
pub fn open_notice(
    lang: crate::infra::app_config::AppLanguage,
    asked_for: Option<&Path>,
    rerooted_from: Option<&Path>,
    site: &Path,
) -> Option<crate::system::utils::ToastPayload> {
    match (asked_for, rerooted_from) {
        (Some(folder), _) => Some(opened_inside_toast(lang, folder, site)),
        (None, Some(opened)) => Some(opened_whole_site_toast(lang, opened, site)),
        (None, None) => None,
    }
}

/// The folder an open settled on. `asked_for` is the folder the person
/// opened when the guard went into the one site inside it without asking,
/// so the window can say where it landed; a site the person picked is None.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardOpen {
    pub path: String,
    pub asked_for: Option<PathBuf>,
}

/// GUI guard. Returns the effective folder to open: the original path, a
/// redirect (nested site or owning vault), or `None` to abort — in which case
/// the launcher is surfaced so the app is never an invisible tray-only ghost.
///
/// Nothing is written anywhere (no `.moss`, no recents entry, no build side
/// effects) until this returns `Some` — the caller's recents recording and
/// build both sit behind it.
pub async fn guard_gui_open(app: &tauri::AppHandle, folder_path: &str) -> Option<GuardOpen> {
    let opened = settle(folder_path.to_string(), |path| async move { gui_decision(app, &path).await }).await;
    if opened.is_none() {
        if let Err(e) = crate::startup::launcher::show_launcher(app) {
            log::warn!("[nested_site_guard] failed to surface launcher on cancel: {e}");
        }
    }
    opened
}

/// Run `decide` on each folder it redirects to until it opens one as is.
/// A redirect target is a folder the guard has not looked at yet: a site
/// below whose data sits in a copy of `.moss` would otherwise be opened
/// without one, and get a new `.moss` beside its own data. Every redirect
/// is to a site found below the folder, so this ends; one that is not is
/// refused rather than followed.
async fn settle<F, Fut>(mut path: String, mut decide: F) -> Option<GuardOpen>
where
    F: FnMut(String) -> Fut,
    Fut: std::future::Future<Output = GuardDecision>,
{
    let mut asked_for = None;
    loop {
        match decide(path.clone()).await {
            GuardDecision::OpenHere => return Some(GuardOpen { path, asked_for }),
            GuardDecision::OpenNested { path: next, unasked } => {
                if next == path || !Path::new(&next).starts_with(&path) {
                    log::warn!("[nested_site_guard] refused a redirect that is not below the folder");
                    return None;
                }
                let from = std::mem::replace(&mut path, next);
                asked_for = unasked.then(|| asked_for.unwrap_or_else(|| PathBuf::from(from)));
            }
            GuardDecision::Cancel => return None,
        }
    }
}

/// Funnel up-resolve: when `folder_path` lies INSIDE
/// a vault — and is not itself a root — return the owning root plus the
/// folder's root-relative, `/`-separated path. `build_with_preview_window`
/// calls this BEFORE the guard, re-rooting the open and threading the rel
/// path into `target_file`, so the user still lands on the folder they
/// pointed at AND a suspicious vault reached via a subdir still gets its
/// question (the guard then sees the vault root itself).
pub fn owning_vault_redirect(folder_path: &str) -> Option<(String, String)> {
    let resolved = crate::vault::paths::resolve_input(folder_path);
    if owns_moss(&resolved) {
        return None;
    }
    let vault = crate::vault::paths::VaultRoot::find_containing(&resolved)?;
    resolved
        .strip_prefix(vault.path())
        .ok()
        .filter(|rel| !rel.as_os_str().is_empty())
        .map(|rel| {
            (
                vault.as_str().to_string(),
                moss_core::slug::normalize_separators(&rel.to_string_lossy()),
            )
        })
}

/// Combine a redirect's rel path with the caller's target (which was
/// relative to the ORIGINAL folder) into one root-relative target.
pub fn redirected_target(rel: &str, target_file: Option<&str>) -> String {
    match target_file {
        Some(t) => format!("{rel}/{t}"),
        None => rel.to_string(),
    }
}

async fn gui_decision(app: &tauri::AppHandle, folder_path: &str) -> GuardDecision {
    // One threshold-screen pass per guard run; `finish` tells the frontend
    // how it ended so a cancelled question restores the overlay it covered.
    let mut screen = ThresholdScreen::new(app);
    let decision = gui_decision_inner(app, folder_path, &mut screen).await;
    screen.finish(&decision);
    decision
}

async fn gui_decision_inner(
    app: &tauri::AppHandle,
    folder_path: &str,
    screen: &mut ThresholdScreen<'_>,
) -> GuardDecision {
    let path = Path::new(folder_path);
    let home = dirs::home_dir();

    // An existing root always opens; a suspicious-shaped one with
    // nested vaults gets the one which-folder-is-the-site question. A
    // folder INSIDE a vault never reaches this point: the funnel
    // re-roots via `owning_vault_redirect` before calling the guard.
    // The checking beat narrates the listing and the scan on any live
    // surface; a clean Proceed then flows straight into the build's own
    // overlay (no interstitial flash).
    let list = async {
        screen.checking();
        let dir = path.to_path_buf();
        tokio::task::spawn_blocking(move || {
            moss_build::cli::site_guard::list_allowing_download(&dir, LISTING_WAIT)
        })
        .await
        .unwrap_or(false)
    };
    let request = |copy_dir: std::path::PathBuf| request_copy_evidence(&copy_dir, LISTING_WAIT);
    match settle_open(path, home.as_deref(), list, std::time::Instant::now(), request).await {
        OpenStep::Open => GuardDecision::OpenHere,
        OpenStep::Owned => existing_root_decision(app, folder_path, home.as_deref(), screen).await,
        OpenStep::Confirm { report, offer_create_anyway } => {
            log::info!(
                "[nested_site_guard] '{}' needs confirmation: class={:?} nested={} truncated={}",
                crate::types::runtime::redact_home_dir(folder_path),
                report.root_class,
                report.nested.len(),
                report.truncated,
            );
            confirm_unowned_open(app, folder_path, &report, offer_create_anyway, screen).await
        }
        OpenStep::Inside { site } => {
            screen.retract();
            GuardDecision::OpenNested { path: site, unasked: true }
        }
        OpenStep::AskCopy { copy } => restore_copy_decision(app, folder_path, &copy, screen).await,
        OpenStep::Arriving { copy } => {
            screen.retract();
            let notice = arriving_notice(crate::infra::app_config::app_language(), &copy);
            notify(app, &notice.title, &notice.body, &notice.button).await;
            GuardDecision::Cancel
        }
        OpenStep::FolderArriving => {
            screen.retract();
            let notice = folder_arriving_notice(crate::infra::app_config::app_language());
            notify(app, &notice.title, &notice.body, &notice.button).await;
            GuardDecision::Cancel
        }
        OpenStep::RefuseCopies { copies } => {
            screen.retract();
            let notice = copies_refusal(crate::infra::app_config::app_language(), &copies);
            notify(app, &notice.title, &notice.body, &notice.button).await;
            GuardDecision::Cancel
        }
    }
}

/// How long an open waits for a cloud folder's listing to arrive.
const LISTING_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Does `path` own a `.moss/`, asking once more after `list` has run?
/// A Drive or iCloud folder whose listing has not arrived yet lacks its
/// `.moss` entry for a moment, and "no `.moss`" is what leads to offering a
/// new site. `list` is lazy: a folder that already owns one never waits.
async fn owns_moss_once_listed(path: &Path, list: impl std::future::Future<Output = ()>) -> bool {
    if owns_moss(path) {
        return true;
    }
    list.await;
    owns_moss(path)
}

/// Two stacked vaults are ONE question —
/// which folder is the correct site? Whatever the user picks is what moss
/// opens; the losing side's `.moss` is removed in the same action, so the
/// question does not come back (no ack, no once-per-root bookkeeping), except
/// when the losing side is published: its `.moss` is kept and the question
/// returns on the next open. Normal-shaped roots pay one string
/// predicate and open immediately; a suspicious root with nothing nested has
/// no peer to weigh against, so it opens too.
async fn existing_root_decision(
    app: &tauri::AppHandle,
    folder_path: &str,
    home: Option<&Path>,
    screen: &mut ThresholdScreen<'_>,
) -> GuardDecision {
    let path = Path::new(folder_path);
    if classify_root(path, home) == RootClass::Normal {
        return GuardDecision::OpenHere;
    }
    screen.checking();
    let report = scan_suspicious_root(path, home);
    if report.nested.is_empty() {
        return GuardDecision::OpenHere;
    }
    // Lead the question with a guess. The two pristineness
    // facts are bounded reads (the outer root + ≤5 candidates).
    let outer_pristine = moss_dir_is_pristine(path);
    let nested_pristine: Vec<bool> = report
        .nested
        .iter()
        .map(|n| moss_dir_is_pristine(Path::new(&n.abs_path)))
        .collect();
    let suggestion = suggest_site(&report, outer_pristine, &nested_pristine);
    let question = DoubleVaultQuestion { report, suggestion };
    resolve_double_vault(app, folder_path, &question, screen).await
}

/// Scan below a suspicious existing root, refusing to let a truncated-empty
/// result read like a verified-clean one. The shape to guard: a Drive root
/// whose real site sits deeper than the default cap reaches — a silent
/// `OpenHere` there means the question is never asked, forever. So a scan
/// that found nothing AND hit a cap gets ONE bounded retry with raised
/// limits (4x dirs, 2x depth); if that is still truncated-empty, the open
/// proceeds (the table has no refusal row for an existing root) but says so
/// loudly instead of returning the same silent value as a clean scan.
fn scan_suspicious_root(path: &Path, home: Option<&Path>) -> NestedRootsReport {
    let limits = default_limits();
    let report = scan_below(path, home, &limits);
    if !(report.nested.is_empty() && report.truncated) {
        return report;
    }
    let raised = ScanLimits {
        max_depth: limits.max_depth * 2,
        max_dirs: limits.max_dirs * 4,
        max_reported: limits.max_reported,
    };
    let report = scan_below(path, home, &raised);
    if report.nested.is_empty() && report.truncated {
        log::warn!(
            "[nested_site_guard] '{}' is suspicious-shaped and too large to verify \
             ({} folders scanned, still truncated, nothing found) — opening as-is; \
             a site deeper inside will not be asked about until it is opened directly",
            crate::types::runtime::redact_home_dir(&path.to_string_lossy()),
            report.dirs_visited,
        );
    }
    report
}

/// The one-question surface for two stacked vaults. On a live preview webview it is the
/// threshold screen (picking a card IS the decision — the screen's copy names
/// the removal, so no second beat); otherwise the dialog chain below, where
/// the suggestion decides which side is the pre-focused OK button and the
/// non-suggested side always goes through a confirm beat, so dismissing a
/// dialog never removes anything.
async fn resolve_double_vault(
    app: &tauri::AppHandle,
    folder_path: &str,
    question: &DoubleVaultQuestion,
    screen: &mut ThresholdScreen<'_>,
) -> GuardDecision {
    let report = &question.report;
    if let Some(answer) = screen
        .prompt(wire::ThresholdPrompt::owned(report, wire::suggested_site(report, question.suggestion), screen.token()))
        .await
    {
        return match screen::map_owned_decision(answer, report) {
            screen::OwnedResolution::OpenNested(abs_path) => {
                unvault(app, Path::new(folder_path)).await;
                GuardDecision::OpenNested { path: abs_path, unasked: false }
            }
            screen::OwnedResolution::KeepOuter => {
                for site in &report.nested {
                    unvault(app, Path::new(&site.abs_path)).await;
                }
                if report.truncated {
                    log::warn!(
                        "[nested_site_guard] scan was truncated; deeper nested roots \
                         (if any) will be asked about on the next open"
                    );
                }
                GuardDecision::OpenHere
            }
            screen::OwnedResolution::Cancel => GuardDecision::Cancel,
        };
    }
    // Dialog fallback from here (no surface, or the prompt was never acked):
    // take down any checking narration before the native dialog shows.
    screen.retract();
    // The candidate offered by name: the suggested one, else the primary.
    let offered = match question.suggestion {
        Some(SiteSuggestion::Nested(i)) => report.nested.get(i),
        _ => pick_primary(&report.nested),
    };
    let Some(offered) = offered else {
        return GuardDecision::OpenHere;
    };
    let desc = class_description(&report.root_class)
        .unwrap_or_else(|| "a folder moss should not own whole".to_string());
    let list = report
        .nested
        .iter()
        .map(|s| format!("  - {}", s.rel_path))
        .collect::<Vec<_>>()
        .join("\n");
    let lead = match question.suggestion {
        Some(SiteSuggestion::Nested(_)) => {
            format!("\n\nThis looks like your site: {}.", offered.rel_path)
        }
        Some(SiteSuggestion::Outer) => {
            "\n\nThis whole folder looks like the site.".to_string()
        }
        None => String::new(),
    };
    let body = format!(
        "This whole folder was set up as a site, but it looks like {desc} and \
         it contains {what}:\n{list}{more}{lead}\n\n\
         Which folder is your site? moss keeps that one and removes its own \
         data from the other, unless that one is published; your files are \
         not touched.",
        what = if report.nested.len() == 1 { "a site of its own".to_string() } else { format!("{} sites of its own", report.nested.len()) },
        more = if report.truncated { "\n  (…and possibly more)" } else { "" },
    );

    let open_nested_label = format!("Open '{}'", offered.name);
    let keep_outer_label = "Keep this whole folder";
    // The OK button is the suggested side; a suggestion is a default, never
    // a silent decision — the other side stays one interaction away.
    let ok_is_nested = !matches!(question.suggestion, Some(SiteSuggestion::Outer));
    let (ok_label, cancel_label) = if ok_is_nested {
        (open_nested_label.as_str(), keep_outer_label)
    } else {
        (keep_outer_label, open_nested_label.as_str())
    };

    let chose_ok = ask(app, "Which folder is your site?", &body, ok_label, cancel_label).await;
    let nested_wins = chose_ok == ok_is_nested;

    if nested_wins {
        if !chose_ok {
            // Non-suggested side via the cancel button (or a dismissed
            // dialog): confirm before anything is removed.
            let confirm = format!(
                "Open '{rel}' as the site? moss will set aside this whole \
                 folder's own site data; your files stay where they are.",
                rel = offered.rel_path,
            );
            if !ask(app, "Open the site inside?", &confirm, &format!("Open '{}'", offered.name), "Cancel").await {
                return GuardDecision::Cancel;
            }
        }
        // The nested site wins: un-vault the accidental outer root.
        unvault(app, Path::new(folder_path)).await;
        return GuardDecision::OpenNested { path: offered.abs_path.clone(), unasked: false };
    }

    if !chose_ok {
        // Outer chosen via the cancel button (or a dismissed dialog) — one
        // confirm beat before the nested side's moss data is set aside.
        let confirm = format!(
            "Keep this whole folder as the site? moss will set aside its own \
             data inside:\n{list}\n\nThose folders' files stay where they are.",
        );
        if !ask(app, "Keep this folder as the site?", &confirm, "Keep this folder", "Cancel").await {
            return GuardDecision::Cancel;
        }
    }
    for site in &report.nested {
        unvault(app, Path::new(&site.abs_path)).await;
    }
    if report.truncated {
        log::warn!(
            "[nested_site_guard] scan was truncated; deeper nested roots (if any) \
             will be asked about on the next open"
        );
    }
    GuardDecision::OpenHere
}

/// Remove a losing root's `.moss` and strip it from recents. Not fatal — the
/// open the user asked for still proceeds, and a surviving `.moss` simply
/// re-raises the question next time — but a failure is SAID, not just logged,
/// and the recents entry is stripped only when the `.moss` actually went:
/// stripping it after a failed removal would leave a live vault the launcher
/// no longer shows, which is the folder silently vanishing from moss's UI.
async fn unvault(app: &tauri::AppHandle, root: &Path) {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());
    match remediate_accidental_root(root) {
        Ok(RemediationOutcome::KeptPublished) => {
            log::info!(
                "[nested_site_guard] kept published site '{}'",
                crate::types::runtime::redact_home_dir(&root.to_string_lossy()),
            );
            let t = |key| crate::infra::app_strings::app_t(crate::infra::app_config::app_language(), key);
            notify(app, t("guard_kept_published_title"), &t("guard_kept_published").replace("{name}", &name), t("guard_ok")).await;
        }
        Ok(outcome) => {
            log::info!(
                "[nested_site_guard] un-vaulted '{}': {:?}",
                crate::types::runtime::redact_home_dir(&root.to_string_lossy()),
                outcome,
            );
            if let Err(e) = crate::startup::recent_folders::remove_recent_folder_path(
                app,
                &root.to_string_lossy(),
            ) {
                log::warn!("[nested_site_guard] failed to strip recents entry: {e}");
            }
        }
        Err(e) => {
            log::warn!("[nested_site_guard] un-vault failed: {e}");
            notify(
                app,
                "Couldn't remove moss's data",
                &format!(
                    "moss couldn't remove its own data from '{name}'. Nothing there \
                     was changed — it is untouched, and moss will ask about it again \
                     next time it comes up."
                ),
                "OK",
            )
            .await;
        }
    }
}

/// The prevention question for an unowned folder: the threshold screen when a live
/// preview webview can render it AND there is a site to show (the screen has
/// no nothing-found template — N=0 shapes keep the dialog), the dialog chain
/// otherwise.
async fn confirm_unowned_open(
    app: &tauri::AppHandle,
    folder_path: &str,
    report: &NestedRootsReport,
    offer_create_anyway: bool,
    screen: &mut ThresholdScreen<'_>,
) -> GuardDecision {
    if !report.nested.is_empty() {
        if let Some(answer) = screen
            .prompt(wire::ThresholdPrompt::unowned(report, screen.token()))
            .await
        {
            return screen::map_unowned_decision(answer, report);
        }
    }
    // Dialog fallback from here: take down any checking narration first so
    // the native dialog does not stack over a live "Checking…" overlay.
    screen.retract();
    let Some(primary) = pick_primary(&report.nested) else {
        let lang = crate::infra::app_config::app_language();
        return match nothing_found(lang, report, offer_create_anyway) {
            NothingFound::Ask(q) => {
                let cancel = crate::infra::app_strings::app_t(lang, "guard_cancel");
                if ask(app, &q.title, &q.body, &q.button, cancel).await {
                    GuardDecision::OpenHere
                } else {
                    GuardDecision::Cancel
                }
            }
            NothingFound::Refuse(notice) => {
                notify(app, &notice.title, &notice.body, &notice.button).await;
                GuardDecision::Cancel
            }
        };
    };

    let lang = crate::infra::app_config::app_language();
    let notice = sites_inside_question(lang, folder_path, report, primary);
    if ask(app, &notice.title, &notice.body, &notice.button, crate::infra::app_strings::app_t(lang, "guard_cancel")).await {
        return GuardDecision::OpenNested { path: primary.abs_path.clone(), unasked: false };
    }
    GuardDecision::Cancel
}

/// The threshold screen's question in a native dialog: the folder opened, the
/// sites in it, and a button for the one Return opens.
fn sites_inside_question(
    lang: crate::infra::app_config::AppLanguage,
    folder_path: &str,
    report: &NestedRootsReport,
    primary: &NestedRootInfo,
) -> Notice {
    let t = |key| crate::infra::app_strings::app_t(lang, key);
    let mut body = report.nested.iter().map(|s| s.rel_path.as_str()).collect::<Vec<_>>().join("\n");
    if report.truncated {
        body = format!("{body}\n\n{}", t("guard_more_sites"));
    }
    Notice {
        title: folder_name(Path::new(folder_path)),
        body,
        button: t("guard_open_site").replace("{name}", &primary.name),
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// The folder's `.moss` sits under another name and the plan could not
/// decide alone: ask to put it back, and do it only on the person's click.
async fn restore_copy_decision(
    app: &tauri::AppHandle,
    folder_path: &str,
    copy: &str,
    screen: &mut ThresholdScreen<'_>,
) -> GuardDecision {
    screen.retract();
    let lang = crate::infra::app_config::app_language();
    let t = |key| crate::infra::app_strings::app_t(lang, key);
    let notice = copy_question(lang, copy);
    if !ask(app, &notice.title, &notice.body, &notice.button, t("guard_cancel")).await {
        return GuardDecision::Cancel;
    }
    match restore_moss_copy(Path::new(folder_path), copy) {
        Ok(()) => GuardDecision::OpenHere,
        Err(e) => {
            log::warn!("[nested_site_guard] could not put '{copy}' back: {e}");
            notify(app, t("guard_copy_failed_title"), t("guard_copy_failed"), t("guard_ok")).await;
            GuardDecision::Cancel
        }
    }
}

/// The question whose button puts one copy back.
fn copy_question(lang: crate::infra::app_config::AppLanguage, copy: &str) -> Notice {
    let t = |key| crate::infra::app_strings::app_t(lang, key).to_string();
    Notice { title: t("guard_copy_title"), body: t("guard_copy").replace("{copy}", copy), button: t("guard_copy_use") }
}

/// The folder is still arriving from its cloud: say so and change nothing.
fn arriving_notice(lang: crate::infra::app_config::AppLanguage, copy: &str) -> Notice {
    let t = |key| crate::infra::app_strings::app_t(lang, key).to_string();
    Notice { title: t("guard_arriving_title"), body: t("guard_arriving").replace("{copy}", copy), button: t("guard_ok") }
}

/// The folder's own listing is still arriving: say so and change nothing.
fn folder_arriving_notice(lang: crate::infra::app_config::AppLanguage) -> Notice {
    let t = |key| crate::infra::app_strings::app_t(lang, key).to_string();
    Notice { title: t("guard_arriving_title"), body: t("guard_folder_arriving"), button: t("guard_ok") }
}

/// The refusal for several copies: names them and changes nothing.
fn copies_refusal(lang: crate::infra::app_config::AppLanguage, copies: &[String]) -> Notice {
    let t = |key| crate::infra::app_strings::app_t(lang, key).to_string();
    let names = copies.iter().map(|c| format!("“{c}”")).collect::<Vec<_>>().join(", ");
    Notice { title: t("guard_copies_title"), body: t("guard_copies").replace("{copies}", &names), button: t("guard_ok") }
}

#[derive(Debug, PartialEq, Eq)]
struct Notice {
    title: String,
    body: String,
    button: String,
}

#[derive(Debug, PartialEq, Eq)]
enum NothingFound {
    Ask(Notice),
    Refuse(Notice),
}

/// The scan found no site inside but still needs an answer. Set-up is asked
/// only where the decision table offers it (a plain folder whose own listing
/// was complete); a folder whose listing was not, or a drive-shaped one, is
/// refused.
fn nothing_found(lang: crate::infra::app_config::AppLanguage, report: &NestedRootsReport, offer_create_anyway: bool) -> NothingFound {
    let t = |key| crate::infra::app_strings::app_t(lang, key).to_string();
    if offer_create_anyway {
        return NothingFound::Ask(Notice {
            title: t("guard_setup_title"),
            body: t("guard_setup_unchecked"),
            button: t("guard_setup"),
        });
    }
    NothingFound::Refuse(match class_description(&report.root_class) {
        Some(desc) => Notice {
            title: "This folder is not a site".to_string(),
            body: format!(
                "This looks like {desc}. Making it a site would sweep everything \
                 in it into one website.\n\nChoose the folder that holds your site instead.",
            ),
            button: "Choose a different folder".to_string(),
        },
        None => Notice {
            title: t("guard_scan_incomplete_title"),
            body: t("guard_scan_incomplete"),
            button: t("guard_ok"),
        },
    })
}

/// Single-button acknowledgment (a suspicious root with nothing nested, or a failed
/// un-vault): there is nothing to decide, only something the user must see.
async fn notify(app: &tauri::AppHandle, title: &str, body: &str, button: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCustom(button.to_string()))
        .show(move |_| {
            let _ = tx.send(());
        });
    let _ = rx.await;
}

#[cfg(test)]
#[path = "nested_site_guard/nested_site_guard_tests.rs"]
mod tests;
