//! The app's comment channel: owner-signed moderation (hide / unhide) and the
//! sync-status surface behind Services > Comments.
//!
//! Thin orchestration over the signed-event engine that stays in the build tree
//! (`build::features::comment::{moderation, reduce}`) — no new signing, verify
//! or reduce logic here. Source-agnostic: works for `artalk`, `matters`, or any
//! plugin source.
//!
//! Lives app-side, not under `build/features/`, for two reasons that both
//! survive the crate split: these are `#[tauri::command]` wrappers, and the
//! moderation path signs with `crate::identity`. See `super`'s module doc.

use std::path::Path;

use crate::build::features::comment::cli;
use crate::build::features::comment::moderation::ModKind;
use crate::build::features::sync::{load_comment_sync_state, start_background_sync, CommentSyncState};
use crate::build::ports::{reporter::BuildReporter, spawner::Spawner};
use crate::identity::service::IdentityService;

/// Sign one owner hide or unhide of the comment `(source, target)` and append
/// it to moderation.jsonl, through the engine `moss comments` uses, which
/// finds the comment's page and the site. Source-agnostic.
///
/// The app makes the owner key on first use (a bare load-for-signing errors on
/// a folder that has never deployed, and the folder-open hook may not have run
/// yet). The command line never creates a key. Nothing from the identity
/// service is held across the write.
///
/// The action boundary is logged (entry + outcome) so a user-initiated "Send
/// Logs" report can show whether a Hide actually took effect. Identifiers only
/// (source/id/seq) — never comment content. A failure logs the reason at WARN
/// so it reaches the log ring, not just the frontend toast.
fn record(project_path: &str, kind: ModKind, source: &str, target: &str) -> Result<(), String> {
    let kind_name = kind.as_str();
    log::info!(target: "comment", "moderation {kind_name}: source={source} id={target}");
    if let Err(e) = ensure_owner_key(project_path) {
        log::warn!(target: "comment", "moderation {kind_name} failed for id={target}: {e}");
        return Err(e);
    }
    match cli::set_hidden(project_path, kind, source, target) {
        Ok(seq) => {
            log::info!(target: "comment", "moderation {kind_name} recorded: id={target} seq={seq}");
            Ok(())
        }
        Err(e) => {
            log::warn!(target: "comment", "moderation {kind_name} failed for id={target}: {e}");
            Err(e)
        }
    }
}

/// The app makes the owner key on first use; the command line never does.
fn ensure_owner_key(project_path: &str) -> Result<(), String> {
    IdentityService::new(Path::new(project_path))
        .ensure_signing_key()
        .map(|_| ())
        .map_err(|e| format!("owner identity unavailable: {e}"))
}

#[tauri::command]
#[specta::specta]
pub fn hide_comment(project_path: String, source: String, target: String) -> Result<(), String> {
    record(&project_path, ModKind::Hide, &source, &target)
}

#[tauri::command]
#[specta::specta]
pub fn unhide_comment(project_path: String, source: String, target: String) -> Result<(), String> {
    record(&project_path, ModKind::Unhide, &source, &target)
}

/// Spam: hide the comment and block the link hosts in it; the answer says what
/// it did, and Undo hands it back. Logs identifiers and hosts only, never
/// comment content.
#[tauri::command]
#[specta::specta]
pub fn spam_comment(project_path: String, source: String, target: String) -> Result<cli::SpamOutcome, String> {
    log::info!(target: "comment", "moderation spam: source={source} id={target}");
    let done = ensure_owner_key(&project_path).and_then(|()| cli::mark_spam(&project_path, &[(source.clone(), target.clone())]));
    match &done {
        Ok(o) => log::info!(target: "comment", "moderation spam recorded: id={target} {}", o.line()),
        Err(e) => log::warn!(target: "comment", "moderation spam failed for id={target}: {e}"),
    }
    done
}

/// Undo of [`spam_comment`]: unhide and unblock what that press wrote.
#[tauri::command]
#[specta::specta]
pub fn undo_spam_comment(project_path: String, outcome: cli::SpamOutcome) -> Result<(), String> {
    let done = cli::undo_spam(&project_path, &outcome);
    match &done {
        Ok(()) => log::info!(target: "comment", "moderation spam undone: {} hidden, {} blocked", outcome.hidden.len(), outcome.blocked.len()),
        Err(e) => log::warn!(target: "comment", "moderation spam undo failed: {e}"),
    }
    done
}

/// Tauri command: re-trigger the native-process sync (comment + review cache
/// refresh) for an already-opened folder.
///
/// Called from Services > Comments "Retry" button. Returns immediately
/// (the actual network work runs on a spawn_blocking worker). The singleflight
/// guard makes concurrent calls safe — the second is silently dropped.
///
/// Emits a `BackgroundProgress { task: "comment-sync", completed: true }`
/// event on completion (success or failure) so the frontend can update its
/// "Last synced / Last sync failed" status line.
#[tauri::command]
#[specta::specta]
pub async fn trigger_comment_sync(
    folder_path: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    start_comment_sync(folder_path, crate::events::tier2_reporter(Some(&app)), &crate::events::TauriSpawner)
}

/// Start a comment refresh for `folder_path`; its completion reaches `reporter`.
///
/// A services config that cannot be read is an error, not an empty default:
/// an empty config has no comment server, so the refresh would report a FALSE
/// "success" and the UI would show "Last synced just now". The refresh reads
/// the config itself and defaults it, so the check has to happen here.
fn start_comment_sync(
    folder_path: String,
    reporter: std::sync::Arc<dyn BuildReporter>,
    spawner: &dyn Spawner,
) -> Result<(), String> {
    crate::domain::config::get_services_config(&folder_path)?;
    // Most folders have no custom domain, so a missing domain config is normal.
    let domain_config = crate::domain::config::get_domain_config(&folder_path).unwrap_or_default();
    start_background_sync(folder_path, domain_config, reporter, spawner);
    Ok(())
}

/// Tauri command: read the persisted last comment-sync outcome.
///
/// The Services > Comments row calls this on mount and again on each
/// `BackgroundProgress { task: "comment-sync", completed: true }` event —
/// the event is a pure change signal; this state is the single source of
/// truth (the frontend must never parse localized advisory text).
#[tauri::command]
#[specta::specta]
pub fn get_comment_sync_state(folder_path: String) -> CommentSyncState {
    load_comment_sync_state(&folder_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each background task's (name, completed) as the refresh reports it.
    #[derive(Default)]
    struct Completions(std::sync::Mutex<Vec<(String, bool)>>);

    impl BuildReporter for Completions {
        fn report(&self, event: &crate::build::progress::PipelineEvent) {
            if let crate::build::progress::PipelineEvent::BackgroundProgress { task, completed, .. } = event {
                self.0.lock().unwrap().push((task.clone(), *completed));
            }
        }
    }

    /// A wait that expects an event is long: under the whole suite the spawned refresh can take seconds.
    async fn completions_within(reporter: &Completions, secs: u64) -> Vec<(String, bool)> {
        for _ in 0..secs * 100 {
            if !reporter.0.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        reporter.0.lock().unwrap().clone()
    }

    #[tokio::test]
    async fn a_retry_starts_the_refresh_and_hears_it_finish() {
        let site = tempfile::tempdir().unwrap();
        let reporter = std::sync::Arc::new(Completions::default());
        let spawner = crate::build::ports::spawner::TokioSpawner;
        start_comment_sync(site.path().to_string_lossy().into_owned(), reporter.clone(), &spawner).unwrap();
        assert_eq!(completions_within(&reporter, 10).await, vec![("comment-sync".to_string(), true)]);
    }

    #[tokio::test]
    async fn a_retry_with_an_unreadable_config_fails_and_starts_nothing() {
        let site = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(site.path().join(".moss")).unwrap();
        std::fs::write(site.path().join(".moss/config.toml"), "[services\nbroken = ").unwrap();
        let reporter = std::sync::Arc::new(Completions::default());
        let spawner = crate::build::ports::spawner::TokioSpawner;
        assert!(start_comment_sync(site.path().to_string_lossy().into_owned(), reporter.clone(), &spawner).is_err());
        assert_eq!(completions_within(&reporter, 1).await, vec![]);
    }
    use crate::build::features::comment::{CommentAuthor, NormalizedComment};
    use crate::build::features::comment::moderation::load_mod_events;
    use crate::build::features::comment::reduce::resolve;
    use crate::identity::keypair::Identity;
    use crate::identity::service::IdentityService;
    use std::fs;
    use std::path::{Path, PathBuf};
    use tempfile::TempDir;

    fn repo_test_tmp() -> PathBuf {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn mk(source: &str, id: &str) -> NormalizedComment {
        NormalizedComment {
            id: id.into(),
            source: source.into(),
            content: "x".into(),
            created_at: "2026-01-01".into(),
            author: CommentAuthor { display_name: Some("A".into()), name: None, url: None },
            reply_to_id: None,
            state: None,
        }
    }

    /// Invented comments on page "pg": artalk 1, 23 and 99, matters m1.
    fn site_with_comments() -> TempDir {
        let tmp = TempDir::new_in(repo_test_tmp()).unwrap();
        let social = tmp.path().join(".moss/data/social");
        fs::create_dir_all(&social).unwrap();
        let file = |ids: &[&str]| {
            let comments: Vec<String> = ids
                .iter()
                .map(|id| format!(r#"{{"id":"{id}","content":"<p>x</p>","createdAt":"2026-01-01T00:00:00Z","author":{{"displayName":"A"}}}}"#))
                .collect();
            format!(r#"{{"articles":{{"pg":{{"comments":[{}]}}}}}}"#, comments.join(","))
        };
        fs::write(social.join("artalk.json"), file(&["1", "23", "99"])).unwrap();
        fs::write(social.join("matters.json"), file(&["m1"])).unwrap();
        tmp
    }

    fn init_owner(dir: &Path) {
        let mut svc = IdentityService::new(dir);
        svc.ensure_signing_key().unwrap();
    }

    #[test]
    fn hide_then_reduce_filters_artalk_and_matters() {
        let tmp = site_with_comments();
        let proj = tmp.path().to_string_lossy().to_string();
        init_owner(tmp.path());

        hide_comment(proj.clone(), "artalk".into(), "23".into()).unwrap();
        hide_comment(proj.clone(), "matters".into(), "m1".into()).unwrap();

        let id = Identity::load_for_signing(tmp.path()).unwrap();
        let events = load_mod_events(&proj);
        assert!(events.iter().all(|e| e.page == "pg" && e.site == "localhost"), "the engine finds the page and the site");
        let comments = vec![mk("artalk", "23"), mk("matters", "m1"), mk("artalk", "99")];
        let visible = resolve(&comments, &events, std::slice::from_ref(&id.pubkey));
        assert_eq!(visible.len(), 1, "only the un-hidden artalk/99 should remain");
        assert_eq!(visible[0].id, "99");
    }

    #[test]
    fn unhide_restores() {
        let tmp = site_with_comments();
        let proj = tmp.path().to_string_lossy().to_string();
        init_owner(tmp.path());
        hide_comment(proj.clone(), "artalk".into(), "23".into()).unwrap();
        unhide_comment(proj.clone(), "artalk".into(), "23".into()).unwrap();
        let id = Identity::load_for_signing(tmp.path()).unwrap();
        let events = load_mod_events(&proj);
        let comments = vec![mk("artalk", "23")];
        assert_eq!(resolve(&comments, &events, std::slice::from_ref(&id.pubkey)).len(), 1);
    }

    #[test]
    fn spam_answers_what_it_did_and_undo_takes_it_back() {
        let tmp = site_with_comments();
        let proj = tmp.path().to_string_lossy().to_string();
        fs::write(
            tmp.path().join(".moss/data/social/douban.json"),
            r#"{"articles":{"p1":{"comments":[{"id":"10","content":"<p>see https://spam.example/x</p>","createdAt":"2026-03-05T10:00:00Z","author":{"displayName":"S"}}]}}}"#,
        )
        .unwrap();

        let spam = || spam_comment(proj.clone(), "douban".into(), "10".into()).unwrap();
        let done = spam();
        assert_eq!(done.hidden, [("douban".to_string(), "10".to_string())]);
        assert_eq!(done.blocked.iter().collect::<Vec<_>>(), ["spam.example"]);
        undo_spam_comment(proj.clone(), done.clone()).unwrap();

        // Spam again finds the comment shown and the host open, so Undo reversed both.
        assert_eq!(spam(), done);
    }

    #[test]
    fn hide_on_a_folder_with_no_key_creates_it_and_hides() {
        let tmp = site_with_comments();
        let proj = tmp.path().to_string_lossy().to_string();
        assert!(Identity::load_for_signing(tmp.path()).is_err(), "starts with no key");
        hide_comment(proj.clone(), "artalk".into(), "23".into()).unwrap();
        let id = Identity::load_for_signing(tmp.path()).unwrap();
        let events = load_mod_events(&proj);
        assert_eq!(events.len(), 1);
        assert!(events[0].verify(&id.pubkey), "the event verifies with the new key");
        assert!(resolve(&[mk("artalk", "23")], &events, std::slice::from_ref(&id.pubkey)).is_empty());
    }

    #[test]
    fn hide_waits_for_the_shared_moderation_lock() {
        let tmp = site_with_comments();
        let proj = tmp.path().to_string_lossy().to_string();
        init_owner(tmp.path());
        let held = moss_build::infra::folder_lock::acquire_named(tmp.path(), "moderation").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let p = proj.clone();
        let t = std::thread::spawn(move || {
            hide_comment(p.clone(), "artalk".into(), "1".into()).unwrap();
            tx.send(()).unwrap();
        });
        assert!(rx.recv_timeout(std::time::Duration::from_millis(500)).is_err(), "hide must wait while the lock is held");
        drop(held);
        rx.recv_timeout(std::time::Duration::from_secs(10)).expect("hide completes once released");
        t.join().unwrap();
    }
}
