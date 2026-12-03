//! moss re-asking for a credential, on a plugin's behalf, while the plugin
//! waits.
//!
//! `rejectSecret` forgets the value AND moss draws its own modal, so the
//! plugin's error path is catch → reject → retry.
//!
//! The awkward part is where the wait lives. The engine seam is a synchronous
//! dispatch from QuickJS, and this arm has to wait on a person. It parks
//! the same way the threshold guard does (`system::nested_site_guard::wire`): a
//! oneshot per question, keyed by a generation token, resolved by a command
//! only moss's own shell may issue. Two differences, both because a plugin is
//! the one waiting: several plugins can be parked at once, so the pending slot
//! is a map rather than one cell; and the wait is unbounded, so the plugin's
//! hook is marked as waiting on a person for as long as the modal is open
//! (`PluginHookState::begin_person_wait`) — the inactivity watchdog's host-call
//! reprieve is capped at ten minutes and would kill a hook whose modal is
//! simply still on screen.
//!
//! A shell that goes away mid-question would otherwise strand the plugin for
//! good — the watchdog is deliberately held off while a question is open, so
//! nothing else would ever end the wait. The shell therefore calls
//! [`abandon_credential_prompts`] as it comes up: anything still parked at that
//! moment has no surface showing it, and cancel is the only safe answer when
//! nobody is there to give another.

use moss_build::types::events::{CredentialRequest, MossEvent};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tokio::sync::oneshot;

/// Questions currently on screen, by token. Not one slot: two plugins can be
/// parked at once, and a second question must not silently drop the first.
fn pending() -> &'static Mutex<HashMap<u32, oneshot::Sender<Option<String>>>> {
    static PENDING: OnceLock<Mutex<HashMap<u32, oneshot::Sender<Option<String>>>>> =
        OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mint_token() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Ask, and wait for the answer. `Ok(None)` = the user cancelled, or the shell
/// went away without answering.
///
/// `label`/`help_url` come from the plugin's manifest, resolved by the caller —
/// this module never reads a plugin's own words for them.
pub async fn ask(
    app: &tauri::AppHandle,
    plugin: &str,
    plugin_name: String,
    key: String,
    label: String,
    help_url: Option<String>,
    detail: Option<String>,
) -> Option<String> {
    let token = mint_token();
    let (tx, rx) = oneshot::channel();
    pending()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(token, tx);

    // Held for the whole wait: while it lives the watchdog treats the hook as
    // paused on the user rather than as silent.
    let _waiting = person_wait(app, plugin);

    crate::events::emit_moss_event_to(
        app,
        crate::system::window_controller::PREVIEW_LABEL,
        MossEvent::CredentialRequest(CredentialRequest {
            token,
            plugin: plugin.to_string(),
            plugin_name,
            key,
            label,
            help_url,
            detail,
        }),
    );

    // A dropped sender (window closed, shell reloaded) is a cancel.
    let answer = rx.await.unwrap_or(None);
    pending()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&token);
    answer
}

/// What moss should call this field, from the plugin's own manifest.
///
/// `None` when the manifest does not declare this key as a `secret` setting —
/// and then moss draws nothing. The words on a credential field have to come
/// from a declaration a human reviewed, never from the argument the plugin
/// passed to `rejectSecret`; a plugin that could name the field could ask for
/// something else entirely under moss's own chrome. An undeclared key still
/// gets erased, which is all `rejectSecret` ever did.
///
/// Whichever of the plugin's contributions declared the key: since `setup` was
/// hoisted off deploy targets a login channel can name a credential too, and
/// `rejectSecret` says only the key.
pub(crate) fn declared_credential(
    project_path: &str,
    plugin_id: &str,
    key: &str,
) -> Option<(String, String, Option<String>)> {
    use moss_build::plugins::contributions::FieldType;
    let plugin = crate::plugins::discovery::discover_installed_plugins(project_path)
        .ok()?
        .into_iter()
        .find(|p| p.manifest.name == plugin_id)?;
    plugin.manifest.capabilities.iter().find_map(|capability| {
        let field = plugin
            .manifest
            .setup_for(capability)?
            .settings
            .iter()
            .find(|f| f.field_type == FieldType::Secret && f.key == key)?;
        Some((
            crate::plugins::registry::contribution_display_name(&plugin.manifest, capability),
            field.label.clone(),
            field.help_url.clone(),
        ))
    })
}

/// Mark the plugin's running hook as waiting on a person, until the guard drops.
/// `None` when there is no hook state to mark — a prompt outside any hook still
/// works, it just has no watchdog to hold off.
fn person_wait(
    app: &tauri::AppHandle,
    plugin: &str,
) -> Option<crate::plugins::commands::PersonWaitGuard> {
    use tauri::Manager;
    app.try_state::<crate::plugins::commands::PluginHookState>()
        .map(|state| state.begin_person_wait(plugin))
}

/// The shell's answer to one parked question.
///
/// `value` is `None` for Cancel. The token has to be the question's own: an
/// answer meant for a modal the user already dismissed must not resolve the one
/// that replaced it.
#[tauri::command]
#[specta::specta]
pub fn submit_credential_prompt(
    webview: tauri::Webview,
    token: u32,
    value: Option<String>,
) -> Result<(), String> {
    submit_from(webview.label(), token, value)
}

/// [`submit_credential_prompt`] with the caller's label passed in, so both the
/// caller rule and the token rule are testable without a live `tauri::Webview`.
fn submit_from(label: &str, token: u32, value: Option<String>) -> Result<(), String> {
    crate::system::window_controller::require_app_shell(label, "answering a credential prompt")?;
    let sender = pending()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&token);
    match sender {
        // A send can only fail when the asker already gave up (hook cancelled);
        // the question is settled either way.
        Some(tx) => {
            let _ = tx.send(value);
            Ok(())
        }
        None => Err(format!("no credential prompt is awaiting token {token}")),
    }
}

/// Cancel every parked question, because the surface that was showing them is
/// gone. Called by the shell on mount: a reload leaves the engine and its
/// waiting hooks alive but takes the modal with it.
#[tauri::command]
#[specta::specta]
pub fn abandon_credential_prompts(webview: tauri::Webview) -> Result<(), String> {
    abandon_from(webview.label())
}

/// [`abandon_credential_prompts`] with the caller's label passed in.
fn abandon_from(label: &str) -> Result<(), String> {
    crate::system::window_controller::require_app_shell(label, "abandoning credential prompts")?;
    let parked: Vec<_> = pending()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .drain()
        .collect();
    for (_, tx) in parked {
        let _ = tx.send(None);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes every test here, because `pending()` is ONE map for the
    /// process and `abandon_from` empties it wholesale — that is the behaviour
    /// under test in `a_reloaded_shell_cancels_what_it_can_no_longer_show`, and
    /// run concurrently it drops a sibling's parked sender, so the sibling's
    /// `submit_from` fails with "nobody awaits". Observed as an intermittent
    /// full-suite failure that always passed when the module ran alone.
    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serialized() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An answer quoting a token nobody parked is refused rather than dropped
    /// silently — the shell has a bug worth surfacing, and no plugin is helped
    /// by pretending otherwise.
    #[test]
    fn an_answer_nobody_awaits_is_refused() {
        let _lock = serialized();
        assert!(submit_from("preview", u32::MAX, Some("tok".into())).is_err());
    }

    /// The answer reaches the question that quoted the token, and only it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_answer_resolves_the_question_that_quoted_the_token() {
        let _lock = serialized();
        let (tx_a, rx_a) = oneshot::channel();
        let (tx_b, rx_b) = oneshot::channel();
        let (a, b) = (mint_token(), mint_token());
        {
            let mut map = pending().lock().unwrap();
            map.insert(a, tx_a);
            map.insert(b, tx_b);
        }

        submit_from("preview", b, Some("for-b".into())).unwrap();
        assert_eq!(rx_b.await.unwrap(), Some("for-b".to_string()));

        // A's question is untouched, and cancelling it answers null.
        submit_from("preview", a, None).unwrap();
        assert_eq!(rx_a.await.unwrap(), None);
    }

    /// A shell that comes up while a question is parked answers it — otherwise
    /// the plugin waits on a modal nobody can see, and the watchdog is held off
    /// precisely so that wait cannot end on its own.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_reloaded_shell_cancels_what_it_can_no_longer_show() {
        let _lock = serialized();
        let (tx, rx) = oneshot::channel();
        let token = mint_token();
        pending().lock().unwrap().insert(token, tx);

        abandon_from("preview").unwrap();

        assert_eq!(rx.await.unwrap(), None);
        assert!(submit_from("preview", token, Some("late".into())).is_err(), "the slot is gone");
    }

    /// Only moss's own shell may answer — a plugin webview supplying a token it
    /// saw in an event must not be able to resolve someone else's question, nor
    /// cancel it by abandoning the lot.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_plugin_webview_can_neither_answer_nor_abandon() {
        let _lock = serialized();
        let (tx, rx) = oneshot::channel();
        let token = mint_token();
        pending().lock().unwrap().insert(token, tx);

        for label in ["plugin-runtime", "action-panel", "browser-panel", "main"] {
            submit_from(label, token, Some("stolen".into()))
                .expect_err("only moss's own shell may answer");
            abandon_from(label).expect_err("only moss's own shell may abandon");
        }

        // Still parked: every refusal happened before the slot was touched.
        submit_from("preview", token, Some("mine".into())).unwrap();
        assert_eq!(rx.await.unwrap(), Some("mine".to_string()));
    }
}
