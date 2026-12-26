//! Asks a published site again until it answers, while readers wait for that. The service gets readers only
//! for the generation this folder published, at its own address, once it is public.
use super::*;
use moss_build::vault::import::CancellationToken;
use std::future::Future;
use std::time::Duration;

/// Seconds from one question to the next. The last one repeats.
const PAUSES: [u64; 8] = [5, 10, 20, 40, 60, 60, 120, 300];
const LIMIT: Duration = Duration::from_secs(60 * 60);

#[derive(Default)]
struct Asking(std::sync::Mutex<Option<CancellationToken>>);

/// What the transfer needs of the app. A test answers for the site itself.
pub(crate) trait TransferPorts: Clone + Send + Sync + 'static {
    fn private_data(&self) -> Option<PathBuf>;
    /// Asks the site once. What it says comes back through `answered`.
    fn check_site(&self, session: &Arc<FolderSession>) -> impl Future<Output = ()> + Send;
    fn readers_changed(&self);
}

impl TransferPorts for tauri::AppHandle {
    fn private_data(&self) -> Option<PathBuf> { self.path().app_data_dir().ok() }
    fn check_site(&self, session: &Arc<FolderSession>) -> impl Future<Output = ()> + Send {
        crate::deploy::app_seam::check_moss_site(self, session)
    }
    fn readers_changed(&self) {
        crate::events::emit_moss_event(self, crate::events::MossEvent::LocalSubscribersChanged);
    }
}

/// After the site's answer was kept. A live site gets its readers; after any other answer it is asked again
/// while readers wait. `changed`: the answer before was another one.
pub(crate) fn answered<A: TransferPorts>(app: &A, session: &Arc<FolderSession>, state: PublishVerdictState, changed: bool) {
    if state == PublishVerdictState::Live { return resume(app, session); }
    keep_asking(app, session);
    // The readers list says what its readers wait for.
    if changed { app.readers_changed(); }
}

impl Open {
    /// What the site answered when it was last asked, if that keeps readers or withdrawals here.
    pub(super) fn held_by_site(&self) -> Result<Option<PublishVerdictState>, String> {
        let state = self.session.extension::<DesktopFolderState>().latest_moss_verdict().map(|v| v.state);
        let Some(state) = state.filter(|s| *s != PublishVerdictState::Live) else { return Ok(None); };
        Ok(self.awaited()?.holds(true).then_some(state))
    }

    /// What they wait for, if it has a name. An older version still being served is online, and `Offline`
    /// is this computer's own connection, not the site's.
    pub(super) fn waits_to_connect(&self) -> Result<Option<ReadersWait>, String> {
        Ok(match self.held_by_site()? {
            Some(PublishVerdictState::UnreachableHere) => Some(ReadersWait::WhenOnline),
            Some(PublishVerdictState::Offline) => Some(ReadersWait::WhenBackOnline),
            _ => None,
        })
    }
}

/// Goes on asking after an answer that keeps readers here. Does nothing while the questions already go on.
pub(super) fn keep_asking<A: TransferPorts>(app: &A, session: &Arc<FolderSession>) { ask(app, session, false) }

/// Asks at once, and starts the pauses and the limit again.
pub(super) fn ask_now<A: TransferPorts>(app: &A, session: &Arc<FolderSession>) { ask(app, session, true) }

/// For a publish, whose own check asks about the new generation.
pub(crate) fn stop_asking(session: &FolderSession) {
    if let Some(old) = session.extension::<Asking>().0.lock().unwrap().take() { old.cancel(); }
}

fn ask<A: TransferPorts>(app: &A, session: &Arc<FolderSession>, now: bool) {
    if !takes_ghost_readers(&session.folder) { return; }
    let Ok(open) = Open::of(app, &session.folder) else { return; };
    let held = move || open.held_by_site().is_ok_and(|state| state.is_some());
    if !held() { return; }
    let turn = session.cancel.child_token();
    {
        let asking = session.extension::<Asking>();
        let mut running = asking.0.lock().unwrap();
        if let Some(old) = running.as_ref().filter(|old| !old.is_cancelled()) {
            if !now { return; }
            old.cancel();
        }
        *running = Some(turn.clone());
    }
    let (app, session) = (app.clone(), session.clone());
    tauri::async_runtime::spawn(async move {
        let check = || app.check_site(&session);
        tokio::select! {
            _ = turn.cancelled() => (),
            _ = ask_while(held, now, check) => turn.cancel(),
        }
    });
}

/// Only the pauses count towards the limit, so a computer that sleeps loses none of it.
pub(super) async fn ask_while<F: Future<Output = ()>>(held: impl Fn() -> bool, now: bool, mut check: impl FnMut() -> F) {
    if now { check().await; }
    let mut waited = Duration::ZERO;
    let mut pauses = PAUSES.into_iter().map(Duration::from_secs);
    let mut pause = Duration::ZERO;
    while held() {
        pause = pauses.next().unwrap_or(pause);
        waited += pause;
        if waited > LIMIT { return; }
        tokio::time::sleep(pause).await;
        if held() { check().await; }
    }
}
