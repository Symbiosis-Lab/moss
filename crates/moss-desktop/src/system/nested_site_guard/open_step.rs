//! The half of opening a folder that needs no person: list it, scan it, plan,
//! then put a copy back or ask the provider for what deciding one needs. The
//! surfaces that show the result stay in the parent module.

use super::*;

/// Where an open goes once everything that needs no person is done.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum OpenStep {
    Open,
    /// The folder owns a `.moss`: the guard decides.
    Owned,
    Confirm { report: moss_build::nested_roots::NestedRootsReport, offer_create_anyway: bool },
    /// The one site below an ordinary folder, opened without asking.
    Inside { site: String },
    AskCopy { copy: String },
    Arriving { copy: String },
    FolderArriving,
    RefuseCopies { copies: Vec<String> },
}

/// List the folder, scan it and carry out the plan's silent half: put a copy
/// back, or ask the provider for what deciding one needs. `list` answers
/// whether the listing arrived; `request` is given the copy to fetch.
pub(super) async fn settle_open(
    path: &Path,
    home: Option<&Path>,
    list: impl std::future::Future<Output = bool>,
    now: std::time::Instant,
    request: impl FnOnce(std::path::PathBuf) + Send + 'static,
) -> OpenStep {
    use std::path::PathBuf;
    let mut listed = false;
    if owns_moss_once_listed(path, async { listed = list.await }).await {
        return OpenStep::Owned;
    }
    let (dir, home): (PathBuf, Option<PathBuf>) = (path.to_path_buf(), home.map(Path::to_path_buf));
    let scan = tokio::task::spawn_blocking(move || {
        let plan = |report: &moss_build::nested_roots::NestedRootsReport| plan_with_arrival_wait(&dir, report, listed, now);
        scan_and_plan(&dir, home.as_deref(), plan, |copy_dir| request(copy_dir.to_path_buf()))
    });
    let (report, plan) = match scan.await {
        Ok(planned) => planned,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    };
    match plan {
        UnownedPlan::Proceed => OpenStep::Open,
        UnownedPlan::Confirm { offer_create_anyway } => match opens_directly(&report) {
            Some(only) if listed => OpenStep::Inside { site: only.abs_path.clone() },
            _ => OpenStep::Confirm { report, offer_create_anyway },
        },
        UnownedPlan::HealCopy { copy } => {
            if restore_moss_copy(path, &copy).is_ok() {
                OpenStep::Open
            } else if owns_moss(path) {
                OpenStep::Owned
            } else {
                OpenStep::AskCopy { copy }
            }
        }
        UnownedPlan::AwaitCopy { copy } => OpenStep::Arriving { copy },
        UnownedPlan::AwaitFolder => OpenStep::FolderArriving,
        UnownedPlan::AskCopy { copy } => OpenStep::AskCopy { copy },
        UnownedPlan::RefuseCopies { copies } => OpenStep::RefuseCopies { copies },
    }
}

/// How long a copy may stay undecided before an open stops waiting for it
/// and asks about it instead.
pub(super) const ARRIVAL_DEADLINE: std::time::Duration = std::time::Duration::from_secs(300);

/// The plan for this open. What the plan is waiting on is asked about at a
/// later open in this run past [`ARRIVAL_DEADLINE`] since the first wait: it
/// may never come.
pub(super) fn plan_with_arrival_wait(path: &Path, report: &moss_build::nested_roots::NestedRootsReport, listed: bool, now: std::time::Instant) -> UnownedPlan {
    static FIRST_WAIT: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, std::time::Instant>>> =
        std::sync::LazyLock::new(Default::default);
    let plan = plan_unowned_open(report, if listed { Listing::Settled } else { Listing::Settling });
    let mut first = FIRST_WAIT.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(plan, UnownedPlan::AwaitCopy { .. } | UnownedPlan::AwaitFolder) {
        first.remove(path);
        return plan;
    }
    let since = *first.entry(path.to_path_buf()).or_insert(now);
    if now.duration_since(since) >= ARRIVAL_DEADLINE { plan_unowned_open(report, Listing::Overdue) } else { plan }
}
