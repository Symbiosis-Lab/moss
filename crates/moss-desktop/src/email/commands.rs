//! Tauri commands for the email channel — subscriber operations + article sends.
//!
//! Each `#[tauri::command] #[specta::specta]` here crosses the Rust→TS bindings
//! boundary, so every input/output type must derive `specta::Type` (verified
//! at compile time by `generate-bindings`).
//!
//! Pattern: write to local outbox first, then run `sync::full_sync` so the
//! server-acknowledged state lands in the local CSV before the command returns.
//! Sync errors on mutation commands are swallowed (op stays in outbox; next
//! sync drains it) except for `email_import_subscribers`, where a sync failure
//! is the canonical signal to the importer UI.
//!
//! `email_send_article` is the load-bearing piece: see the comment inside it
//! for the crash-safe `send_id` reuse contract with the server.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;
use tauri::{Emitter, Manager}; // Tauri 2 — required for app.emit(...)
use uuid::Uuid;

use crate::build::features::email::EmailAudience;
use moss_build::build::site_config::site_id_for_folder;
use crate::domain::config::{get_email_reply_to, get_email_send_mode, save_email_reply_to, save_email_send_mode, EmailSendMode};
use crate::email::{audience, client::EmailClient, drafts, storage, sync, types::*};
use crate::identity::Identity;
use moss_build::moss_paths::MossPaths;
use crate::infra::newsletter::publish_guard::{verify_images_published, verify_hosted_pictures_published, verify_page_published};
use crate::vault::ghost_import::bundle::subscribers::transfer;
use crate::infra::newsletter::{self, render_email_html, strip_leading_yaml_blocks, ArticleVault};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SendArticleArgs {
    pub project_path: String,
    pub article_id: String,
    pub title: String,
    pub description: Option<String>,
    pub body_markdown: String,
    /// Scope = top-level folder ("en", "zh") or "" for single-lang sites.
    /// Renamed from `article_lang` to align with the v1 scope vocabulary.
    pub article_scope: String,
    pub site_base_url: String,
    /// Root site name (homepage title). Used as the From-name for now;
    /// per-scope resolution is still to come.
    pub site_name: String,
    /// Resolved subject line for the send (frontend passes the value from
    /// the email-flyout; falls back to `title` when empty).
    pub subject: String,
    /// Resolved preheader for the send (frontend passes the value from the
    /// email-flyout; may be empty).
    pub preview: String,
    /// Explicit audience override.
    ///
    /// `None` (default) → resolve from the persisted `EmailSendMode` config —
    /// preserves the pre-modal wire shape used by `deploy-handler.ts`.
    ///
    /// `Some(_)` → the modal commands (`email_send_test`,
    /// `email_send_draft`) pass the audience explicitly so a "send
    /// test" button can't accidentally fan out to the configured production
    /// audience when the local config drifts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<Audience>,
    /// Addresses to leave out of an `All` / `Scope` send. Ignored for test
    /// sends. Empty sends the audience unchanged.
    #[serde(default)]
    pub left_out: Vec<String>,
}

/// The request body for a real or test send. `audience` is the base audience;
/// the body carries it wrapped in `Except` when the args leave anyone out.
#[allow(deprecated)] // `description` rides along for the rollout window for older servers
fn build_article_send(
    site_id: String,
    send_id: String,
    args: &SendArticleArgs,
    audience: &Audience,
    prepared: Prepared,
) -> ArticleSend {
    let Prepared { subject, preview_text, render } = prepared;
    let EmailRender { from_name, body_html, body_text, read_on_web_url, .. } = render;
    ArticleSend {
        site_id,
        article_id: args.article_id.clone(),
        send_id,
        title: args.title.clone(),
        subject,
        preview: preview_text,
        from_name,
        body_html,
        body_text,
        read_on_web_url,
        article_scope: args.article_scope.clone(),
        description: args.description.clone(),
        audience: audience::wire_audience(audience, &args.left_out),
    }
}

fn email_data_dir(project_path: &str) -> std::path::PathBuf { MossPaths::from_project_str(project_path).data_dir().join("email") }

pub(super) fn make_client(project_path: &str) -> Result<EmailClient, String> {
    // Identity::load + site_id_for_folder both take the PROJECT ROOT, not the
    // `.moss` dir. (MossPaths::root() returns `.moss` — don't use it here.)
    let project_root = Path::new(project_path);
    // load_for_signing (not bare load) forces the secret-key file into memory —
    // the server's auth path signs via the non-lazy signing_key_loaded(), which fails
    // with PrivateKeyNotFound otherwise even though the key is on disk.
    let identity = Identity::load_for_signing(project_root).map_err(|e| e.to_string())?;
    let site_id = site_id_for_folder(project_root)?;
    let env = crate::domain::config::resolve_environment(project_path);
    Ok(EmailClient::new(site_id, &identity, &env))
}

fn rejected_emitter(app: tauri::AppHandle) -> impl Fn(&RejectedOp) + Send + Clone {
    move |r: &RejectedOp| {
        // Tauri 2: `app.emit(event, payload)` via `Emitter` trait.
        let _ = app.emit("email_op_rejected", r.clone());
    }
}

fn partial_emitter(app: tauri::AppHandle) -> impl Fn(&PartialResult) + Send + Clone {
    move |p: &PartialResult| {
        let _ = app.emit("email_op_partial", p.clone());
    }
}

fn subscriber_folder(open: &Path, requested: &str) -> Result<std::path::PathBuf, String> {
    let current = open.canonicalize().map_err(|_| "Site unavailable.")?;
    if current != Path::new(requested).canonicalize().map_err(|_| "Site unavailable.")? {
        return Err("This site is no longer open.".into());
    }
    Ok(current)
}

#[derive(Serialize, Type)]
pub struct LocalSubscribers {
    count: usize,
    rows: Vec<Subscriber>,
}

#[tauri::command]
#[specta::specta]
pub async fn local_ghost_subscribers(
    app: tauri::AppHandle, webview: tauri::Webview,
    state: tauri::State<'_, crate::state::AppState>,
    project_path: String, include_rows: bool,
) -> Result<LocalSubscribers, String> {
    crate::system::window_controller::require_app_shell(webview.label(), "Ghost subscribers")?;
    let session = state.project_path().as_deref().and_then(crate::infra::folder_state::session_for)
        .ok_or("This site is no longer open.")?;
    if !session.is_current() || session.cancel.is_cancelled() { return Err("This site is no longer open.".into()); }
    let folder = subscriber_folder(&session.folder, &project_path)?;
    let data = app.path().app_data_dir().map_err(|_| "Private storage is unavailable.")?;
    let _guard = storage::subscriber_mutation();
    let rows = crate::vault::ghost_import::bundle::subscribers::local_rows(&data, &folder, None)?;
    if !session.is_current() || session.cancel.is_cancelled() { return Err("This site is no longer open.".into()); }
    Ok(LocalSubscribers { count: rows.len(), rows: if include_rows { rows } else { Vec::new() } })
}

#[tauri::command]
#[specta::specta]
pub async fn email_list_subscribers(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    project_path: String,
) -> Result<Vec<Subscriber>, String> {
    let folder = subscriber_folder(&state.require_project_path()?, &project_path)?;
    let mut rows = storage::subscribers_read(&MossPaths::new(&folder).data_dir().join("email/subscribers.csv")).map_err(|e| e.to_string())?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    if crate::vault::ghost_import::bundle::subscribers::append_local(&data, &folder, &mut rows).is_err() {
        let label = crate::infra::app_strings::app_t(crate::infra::app_config::app_language(), "ghost_readers_unavailable");
        let toast = crate::system::utils::ToastPayload::ack(label.to_string());
        crate::system::feedback_router::present_toast_feedback(&app, crate::events::MossEvent::ShowToast(toast), true);
    }
    Ok(rows)
}

/// The Forms tab: each subscribe form the server has responses for.
#[tauri::command]
#[specta::specta]
pub async fn email_list_forms(project_path: String) -> Result<Vec<FormSummary>, String> {
    make_client(&project_path)?.list_forms().await.map_err(|e| e.to_string())
}

/// One form's responses, newest first, each with its delivery.
#[tauri::command]
#[specta::specta]
pub async fn email_form_responses(project_path: String, scope: String) -> Result<Vec<FormResponse>, String> {
    make_client(&project_path)?.form_responses(&scope).await.map_err(|e| e.to_string())
}

/// Retry a failed delivery: the server answers `queued`, `replaced` or `not-failed`.
#[tauri::command]
#[specta::specta]
pub async fn email_retry_delivery(project_path: String, revision: u32) -> Result<String, String> {
    make_client(&project_path)?.retry_delivery(revision).await.map_err(|e| e.to_string())
}

/// When `subscribers.csv` was last written (RFC 3339), `None` if never synced:
/// the freshness stamp's fallback before this session's first refresh.
#[tauri::command]
#[specta::specta]
pub async fn email_subscribers_cache_age(project_path: String) -> Result<Option<String>, String> {
    let path = email_data_dir(&project_path).join("subscribers.csv");
    storage::subscribers_cache_mtime(&path).map_err(|e| e.to_string())
}

/// Pull the server's subscriber and send state into the local caches without a
/// write op, so signups from the public `:::subscribe` form show before the
/// owner edits anything. Runs the mutation commands' `full_sync`: pending local
/// edits drain first and are never overwritten. Returns whether subscribers.csv
/// changed.
async fn run_subscriber_refresh(
    project_path: &str,
    emit_rejected: impl Fn(&RejectedOp) + Send + Clone,
    emit_partial: impl Fn(&PartialResult) + Send + Clone,
) -> Result<bool, String> {
    let client = make_client(project_path)?;
    let data_dir = email_data_dir(project_path);
    sync::full_sync(&client, &data_dir, emit_rejected, emit_partial)
        .await
        .map_err(|e| e.to_string())
}

/// Refresh the local subscriber + send caches from the server (pull-only).
/// Resolves `true` iff subscribers.csv actually changed.
///
/// Called by the Subscribers settings section on mount/refresh so the panel
/// reflects the server's live audience even when the owner has never performed a
/// local write. From the UI's perspective this is best-effort background work:
/// the panel paints the local cache immediately, then calls this and repaints on
/// success (mirrors the analytics section's local-first pattern). The bool lets
/// the panel skip that repaint — and the DOM work of an open add-form or inline
/// edit it would otherwise disturb — when a refresh finds nothing new.
#[tauri::command]
#[specta::specta]
pub async fn email_sync_subscribers(
    app: tauri::AppHandle,
    project_path: String,
) -> Result<bool, String> {
    let outcome = run_subscriber_refresh(
        &project_path,
        rejected_emitter(app.clone()),
        partial_emitter(app),
    )
    .await;
    match &outcome {
        Ok(changed) => log::info!(target: "email", "sync_subscribers ok (changed={changed})"),
        Err(e) => log::warn!(target: "email", "sync_subscribers failed: {e}"),
    }
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn email_add_subscriber(
    app: tauri::AppHandle,
    project_path: String,
    email: String,
    scope: String,
) -> Result<(), String> {
    log::info!(target: "email", "add_subscriber: scope={scope}");
    {
        let _guard = storage::subscriber_mutation();
        let outbox = email_data_dir(&project_path).join("outbox.jsonl");
        let op = OutboxOp::Add {
            id: Uuid::new_v4().to_string(),
            ts: Utc::now().timestamp_millis(),
            email,
            scope,
        };
        storage::outbox_append(&outbox, &op).map_err(|e| e.to_string())?;
    }
    let outcome = async {
        let client = make_client(&project_path)?;
        let data_dir = email_data_dir(&project_path);
        let _ = sync::full_sync(
            &client,
            &data_dir,
            rejected_emitter(app.clone()),
            partial_emitter(app),
        )
        .await;
        Ok(())
    }
    .await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "add_subscriber ok"),
        Err(e) => log::warn!(target: "email", "add_subscriber failed: {e}"),
    }
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn email_remove_subscriber(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    project_path: String,
    email: String,
    local: bool,
) -> Result<(), String> {
    let folder = subscriber_folder(&state.require_project_path()?, &project_path)?;
    let project_path = folder.to_str().ok_or("Site unavailable.")?.to_owned();
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let email = email.trim().to_lowercase();
    log::info!(target: "email", "remove_subscriber");
    {
        let _guard = storage::subscriber_mutation();
        if crate::vault::ghost_import::bundle::subscribers::remove_local(&data, &folder, &email, local)? { return Ok(()); }
        let outbox = email_data_dir(&project_path).join("outbox.jsonl");
        let op = OutboxOp::Remove {
            id: Uuid::new_v4().to_string(),
            ts: Utc::now().timestamp_millis(),
            email,
        };
        storage::outbox_append(&outbox, &op).map_err(|e| e.to_string())?;
    }
    let outcome = async {
        let client = make_client(&project_path)?;
        let data_dir = email_data_dir(&project_path);
        let _ = sync::full_sync(
            &client,
            &data_dir,
            rejected_emitter(app.clone()),
            partial_emitter(app),
        )
        .await;
        Ok(())
    }
    .await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "remove_subscriber ok"),
        Err(e) => log::warn!(target: "email", "remove_subscriber failed: {e}"),
    }
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn email_set_subscriber_scope(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    project_path: String,
    email: String,
    scope: String,
) -> Result<(), String> {
    let folder = subscriber_folder(&state.require_project_path()?, &project_path)?;
    let project_path = folder.to_str().ok_or("Site unavailable.")?.to_owned();
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let email = email.trim().to_lowercase();
    log::info!(target: "email", "set_subscriber_scope: scope={scope}");
    {
        let _guard = storage::subscriber_mutation();
        if crate::vault::ghost_import::bundle::subscribers::local_only(&data, &folder, &email)? {
            return Err("This Ghost subscriber is stored locally.".into());
        }
        let outbox = email_data_dir(&project_path).join("outbox.jsonl");
        let op = OutboxOp::SetScope {
            id: Uuid::new_v4().to_string(),
            ts: Utc::now().timestamp_millis(),
            email,
            scope,
        };
        storage::outbox_append(&outbox, &op).map_err(|e| e.to_string())?;
    }
    let outcome = async {
        let client = make_client(&project_path)?;
        let data_dir = email_data_dir(&project_path);
        let _ = sync::full_sync(
            &client,
            &data_dir,
            rejected_emitter(app.clone()),
            partial_emitter(app),
        )
        .await;
        Ok(())
    }
    .await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "set_subscriber_scope ok"),
        Err(e) => log::warn!(target: "email", "set_subscriber_scope failed: {e}"),
    }
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn email_import_subscribers(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    project_path: String,
    rows: Vec<ImportRow>,
    stated: bool,
) -> Result<(), String> {
    use crate::vault::ghost_import::bundle::subscribers;
    let scoped = rows.iter().any(|r| !r.scope.is_empty());
    let session = if scoped { None } else { subscribers::transfer::manual_session(webview.label(), Path::new(&project_path))? };
    let Some(session) = session else {
        if stated { return Err("This newsletter cannot accept a statement.".into()); }
        return legacy_import(app, project_path, rows).await;
    };
    let data = app.path().app_data_dir().map_err(|_| "Private storage unavailable.")?;
    subscribers::append_paste(&data, &session.folder, &rows, stated)?;
    subscribers::transfer::resume(&app, &session);
    if session.is_current() && !session.cancel.is_cancelled() {
        crate::events::emit_moss_event(&app, crate::events::MossEvent::LocalSubscribersChanged);
    }
    Ok(())
}

pub(crate) async fn legacy_import(
    app: tauri::AppHandle,
    project_path: String,
    rows: Vec<ImportRow>,
) -> Result<(), String> {
    let row_count = rows.len();
    log::info!(target: "email", "import_subscribers: count={row_count}");
    {
        let _guard = storage::subscriber_mutation();
        let outbox = email_data_dir(&project_path).join("outbox.jsonl");
        let op = OutboxOp::Import {
            id: Uuid::new_v4().to_string(),
            ts: Utc::now().timestamp_millis(),
            rows,
            mode: ImportMode::Trusted,
        };
        storage::outbox_append(&outbox, &op).map_err(|e| e.to_string())?;
    }
    let outcome = async {
        let client = make_client(&project_path)?;
        let data_dir = email_data_dir(&project_path);
        sync::full_sync(
            &client,
            &data_dir,
            rejected_emitter(app.clone()),
            partial_emitter(app),
        )
        .await
        .map_err(|e| e.to_string())
        .map(|_changed| ())
    }
    .await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "import_subscribers ok: count={row_count}"),
        Err(e) => log::warn!(target: "email", "import_subscribers failed: {e}"),
    }
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn email_get_send_record(
    project_path: String,
    article_id: String,
) -> Result<Option<SentRecord>, String> {
    let path = email_data_dir(&project_path).join("sent.jsonl");
    storage::sent_latest_for_article(&path, &article_id).map_err(|e| e.to_string())
}

/// The letters not known to be sent, for the status line to take up after a restart.
#[tauri::command]
#[specta::specta]
pub fn email_unfinished_sends(project_path: String) -> Result<Vec<SentRecord>, String> {
    let mut sends = storage::sent_read(&email_data_dir(&project_path).join("sent.jsonl")).map_err(|e| e.to_string())?;
    sends.retain(|send| send.status == SentStatus::InFlight);
    Ok(sends)
}

/// Lamp inputs for the channel rail: whether a draft exists + whether this
/// article has a confirmed send. (`armed` is frontend state.)
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ArticleLamp {
    pub has_draft: bool,
    pub sent: bool,
}

#[tauri::command]
#[specta::specta]
pub async fn email_article_lamp(
    project_path: String,
    article_id: String,
) -> Result<ArticleLamp, String> {
    let has_draft = drafts::exists(&project_path, &article_id);
    let path = email_data_dir(&project_path).join("sent.jsonl");
    let sent = storage::sent_latest_for_article(&path, &article_id)
        .map_err(|e| e.to_string())?
        .map(|r| r.status == SentStatus::Confirmed)
        .unwrap_or(false);
    Ok(ArticleLamp { has_draft, sent })
}

/// Shared by `email_send_article` and `email_preview_render`: resolves
/// render_email_html's arguments identically for both paths and returns
/// the mail with the "Read on the web" line already prepended — so the two
/// callers can only ever differ in `unsubscribe_url`.
struct EmailRender {
    from_name: String,
    body_html: String,
    body_text: String,
    /// The post's own page, which the "Read on the web" line links and the server
    /// is sent as the post's address.
    read_on_web_url: String,
    /// Site files the body's images point at, for the publish-before-send check.
    image_paths: Vec<String>,
    /// Image references that name no file in the vault.
    unresolved_images: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn assemble_email_render(
    project_path: &str,
    article_id: &str,
    body_markdown: &str,
    site_base_url: &str,
    site_name: &str,
    article_scope: &str,
    preview_text: &str,
    unsubscribe_url: &str,
) -> EmailRender {
    // At the address the last publish serves it; the site's address stands in
    // when no publish says where the post is. `site_base_url` has no path:
    // only moss's own hosting arms a newsletter, and it serves from the root.
    let read_on_web_url = moss_build::build::manifest::published_pages(Path::new(project_path))
        .and_then(|pages| pages.article(article_id).map(|post| format!("{}/{}", site_base_url.trim_end_matches('/'), post.url_path)))
        .unwrap_or_else(|| site_base_url.to_string());
    let pages = crate::email::page_loader::load_pages_for_email(project_path);
    let from_name =
        crate::email::site_name::resolve_site_name_for_scope(&pages, site_name, article_scope);
    let math = newsletter::site_math(project_path);
    let hard_line_breaks = crate::domain::config::get_site_hard_line_breaks(project_path)
        .ok()
        .flatten()
        .unwrap_or(true);
    // The folder's files as they are now, so a picture added since the last
    // publish still resolves and `verify_images_published` can say to publish
    // first; listing only what was published would call it a misspelled name.
    // `article_id` is the article's source path, which relative references
    // resolve from.
    let graph = moss_build::editor::resolve::asset_resolver::project_graph(Path::new(project_path));
    let vault = ArticleVault::new(&graph, article_id);
    let (body_html_inner, body_text_inner) = render_email_html(
        body_markdown,
        site_base_url,
        &from_name,
        preview_text,
        unsubscribe_url,
        Some(&pages),
        article_scope,
        math,
        hard_line_breaks,
        &read_on_web_url,
        Some(&vault),
    );
    EmailRender {
        from_name,
        body_html: body_html_inner,
        body_text: body_text_inner,
        read_on_web_url,
        image_paths: vault.image_paths(),
        unresolved_images: vault.unresolved_images(),
    }
}

/// Everything `email_send_article` derives from its arguments before it talks
/// to anyone: subject, preheader, and the rendered body, with the publish door
/// and the publish-before-send guards applied. No AppHandle, no network, so a
/// test can hold it against what Preview renders.
struct Prepared {
    subject: String,
    preview_text: String,
    render: EmailRender,
}

fn prepare_send(args: &SendArticleArgs) -> Result<Prepared, String> {
    // The publish door: this moss is new enough for the site, and a
    // members-only article names the members floor, so an older moss refuses
    // the folder instead of publishing that page whole.
    let folder = Path::new(&args.project_path);
    crate::build::site_config::publish_door(folder, crate::build::scan::page_restricted(folder, &args.article_id))?;
    verify_page_published(&args.project_path, &args.article_id)?;
    // Pass empty unsubscribe_url so the renderer emits the {{UNSUBSCRIBE_URL}}
    // placeholder; the server substitutes it per recipient at send time.
    //
    // Preheader source: `args.preview` (resolved server-side from the
    // email-flyout); fall back to `args.description` for callers still on
    // the pre-v1 wire shape. The deprecated `description` field on
    // ArticleSend below carries the same value for moss-on-old-server.
    let preview_text = if args.preview.is_empty() { args.description.clone().unwrap_or_default() } else { args.preview.clone() };
    // Subject defaults to title when the flyout didn't override it.
    let subject = if args.subject.is_empty() { args.title.clone() } else { args.subject.clone() };

    let math = newsletter::site_math(&args.project_path);

    // Publish-before-send: typeset math is delivered as
    // PNGs hosted on the site; sending before those bytes are online
    // puts broken images in inboxes forever (Gmail's proxy caches the
    // miss). Applies to test sends too — a test send exists to preview
    // the real email, and a broken preview reads as a moss bug.
    verify_hosted_pictures_published(&args.project_path, &args.body_markdown, math)?;

    // Page set, From-name, math and hard_line_breaks
    // resolution, render_email_html, and the "Read on the web" prepend
    // all live in `assemble_email_render` — shared with
    // `email_preview_render` so Preview can never drift from Send.
    let render = assemble_email_render(
        &args.project_path,
        &args.article_id,
        &args.body_markdown,
        &args.site_base_url,
        &args.site_name,
        &args.article_scope,
        &preview_text,
        "",
    );
    verify_images_published(&args.project_path, &render.image_paths, &render.unresolved_images)?;
    Ok(Prepared { subject, preview_text, render })
}

/// Render the composer's current fields exactly as `email_send_article`
/// would, so Preview can never drift from what subscribers receive. The
/// unsubscribe URL is a placeholder — the server substitutes the real one
/// per recipient only at send time. The composer passes its live, unsaved
/// fields directly rather than a saved draft; `article_id` (the article's
/// source path) is what relative image references resolve from.
#[tauri::command]
#[specta::specta]
pub async fn email_preview_render(
    project_path: String,
    article_id: String,
    subject: String,
    preview: String,
    body: String,
    site_base_url: String,
    site_name: String,
    article_scope: String,
) -> Result<String, String> {
    let render = assemble_email_render(
        &project_path,
        &article_id,
        &body,
        &site_base_url,
        &site_name,
        &article_scope,
        &preview,
        "#unsubscribe",
    );
    let _ = subject; // rendered inline by the composer's own header row, not by render_email_html
    Ok(render.body_html)
}

/// The id a send goes out under, and whether it needs a local record.
///
/// A letter that has a record keeps its id, so the server answers for that send and
/// mails nobody twice: one under way is followed, and a finished one answers `deduped`,
/// which the composer shows (another computer can have sent the letter while this
/// composer was open). Its record stays as it is: a second, newer line would show a
/// sent letter as still sending.
fn send_id_for(newest: Option<SentRecord>, aud: &Audience) -> Result<(String, bool), String> {
    if matches!(aud, Audience::Test(_)) {
        return Ok((Uuid::new_v4().to_string(), false));
    }
    match newest {
        None => Ok((Uuid::new_v4().to_string(), true)),
        Some(r) if r.status == SentStatus::Unknown => {
            Err("A newer moss scheduled or changed this send. Update moss to manage it.".to_string())
        }
        Some(r) => Ok((r.send_id, false)),
    }
}

/// Days a send would take. `uploading` readers are not on the service yet; a letter to one
/// language section does not go to them. `None` when the server gives no answer.
pub(crate) async fn send_days(client: &EmailClient, audience: &Audience, left_out: &[String], uploading: &[String]) -> Option<u32> {
    let left: std::collections::HashSet<String> = left_out.iter().map(|email| email.trim().to_lowercase()).collect();
    let waiting = if audience::reaches_imported(audience) {
        uploading.iter().filter(|email| !left.contains(*email)).count()
    } else {
        0
    };
    match client.estimate_send(&audience::wire_audience(audience, left_out), waiting).await {
        Ok(estimate) => Some(estimate.days),
        Err(e) => {
            log::info!(target: "email", "send_days: no estimate: {e}");
            None
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn email_send_days(app: tauri::AppHandle, project_path: String, audience: Audience, left_out: Vec<String>) -> Option<u32> {
    let client = make_client(&project_path).ok()?;
    let uploading = transfer::awaited::uploading(&app, Path::new(&project_path), false).unwrap_or_default();
    send_days(&client, &audience, &left_out, &uploading).await
}

/// Posts one letter to the readers the service has. It fixes the recipients when the letter arrives,
/// so `uploaded`, the readers still going up from this computer, comes first.
pub(crate) async fn deliver(
    client: &EmailClient,
    args: &SendArticleArgs,
    aud: &Audience,
    uploaded: impl std::future::Future<Output = Result<(), String>>,
    emit_rejected: impl Fn(&RejectedOp) + Send + Clone,
    emit_partial: impl Fn(&PartialResult) + Send + Clone,
    build: impl FnOnce(String) -> ArticleSend,
) -> Result<SendResult, String> {
    let data_dir = email_data_dir(&args.project_path);
    // Drain the outbox first so the send uses the latest server-side subscriber state.
    // The upload cannot finish while the outbox holds a change.
    sync::full_sync(client, &data_dir, emit_rejected, emit_partial).await.map_err(|e| e.to_string())?;
    let uploaded = if matches!(aud, Audience::Test(_)) { Ok(()) } else { uploaded.await };

    let sent_path = data_dir.join("sent.jsonl");
    let newest = storage::sent_latest_for_article(&sent_path, &args.article_id).map_err(|e| e.to_string())?;
    if let Err(e) = uploaded {
        log::warn!(target: "email", "send_article: the wait for uploading readers failed: {e}");
        // The send history is the service's own, read just now: without a record there, nothing was sent.
        return Err(match newest {
            Some(_) => audience::not_accepted(aud),
            None if [transfer::awaited::UPLOADING, transfer::awaited::NOT_ONLINE].contains(&e.as_str()) => e,
            None => transfer::awaited::UNCHECKED.into(),
        });
    }
    let (send_id, is_new) = send_id_for(newest, aud)?;
    let send = build(send_id.clone());

    if is_new {
        let in_flight = SentRecord {
            send_id: send_id.clone(),
            article_id: args.article_id.clone(),
            audience: send.audience.clone(),
            status: SentStatus::InFlight,
            recipient_count: None,
            // String form (RFC 3339, seconds, Z suffix) matches Subscriber.subscribed_at
            // and the server's /sent endpoint's `sent_at` wire shape.
            sent_at: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            left_out: if matches!(send.audience, Audience::Except(_)) { args.left_out.clone() } else { vec![] },
            audience_size: None,
        };
        storage::sent_append(&sent_path, &in_flight).map_err(|e| e.to_string())?;
    }

    let result = client.send_article(&send).await.map_err(|e| audience::send_error(e, &send.audience))?;

    if !matches!(aud, Audience::Test(_)) {
        sync::record_send_result(&sent_path, &send_id, &result).map_err(|e| e.to_string())?;
    }
    Ok(result)
}

#[tauri::command]
#[specta::specta]
pub async fn email_send_article(
    app: tauri::AppHandle,
    args: SendArticleArgs,
) -> Result<SendResult, String> {
    let article_id = args.article_id.clone();
    let article_scope = args.article_scope.clone();
    log::info!(
        target: "email",
        "send_article: article_id={article_id} scope={article_scope}"
    );
    let outcome = async {
        let prepared = prepare_send(&args)?;
        // Audience source: explicit args.audience overrides config. The modal
        // commands (`email_send_test`, `email_send_draft`) always pass
        // Some(...) so a config drift between modal-open and dispatch can't
        // re-target a "test" send at the production audience. Pre-modal callers
        // (e.g. deploy-handler.ts) leave audience=None and get the config-derived
        // value, matching the wire shape.
        let aud = match &args.audience {
            Some(a) => a.clone(),
            None => {
                let send_mode = get_email_send_mode(&args.project_path).map_err(|e| e.to_string())?;
                audience::resolve_audience(&send_mode)
            }
        };
        let client = make_client(&args.project_path)?;
        let site_id = site_id_for_folder(Path::new(&args.project_path))?;
        let uploaded = transfer::readers_uploaded(&app, Path::new(&args.project_path), audience::reaches_imported(&aud));
        deliver(&client, &args, &aud, uploaded, rejected_emitter(app.clone()), partial_emitter(app.clone()), |send_id| {
            build_article_send(site_id, send_id, &args, &aud, prepared)
        })
        .await
    }
    .await;
    match &outcome {
        Ok(r) => log::info!(
            target: "email",
            "send_article ok: article_id={article_id} recipients={:?} deduped={}",
            r.recipient_count,
            r.deduped,
        ),
        Err(e) => log::warn!(target: "email", "send_article failed: article_id={article_id} {e}"),
    }
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn email_get_send_mode(project_path: String) -> Result<EmailSendMode, String> {
    get_email_send_mode(&project_path)
}

#[tauri::command]
#[specta::specta]
pub async fn email_set_send_mode(
    project_path: String,
    mode: EmailSendMode,
) -> Result<(), String> {
    // Log the mode DISCRIMINANT only — EmailSendMode::Test carries the test
    // recipient address, which must never be logged (it would reach the crash
    // reporter's breadcrumbs). The Scope `value` is a folder/lang id (not PII).
    let mode_label = match &mode {
        EmailSendMode::All => "all".to_string(),
        EmailSendMode::Scope { value } => format!("scope:{value}"),
        EmailSendMode::Test { .. } => "test".to_string(),
    };
    log::info!(target: "email", "set_send_mode: mode={mode_label}");
    let outcome = async { save_email_send_mode(&project_path, mode) }.await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "set_send_mode ok"),
        Err(e) => log::warn!(target: "email", "set_send_mode failed: {e}"),
    }
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn email_get_reply_to(project_path: String) -> Result<Option<String>, String> {
    get_email_reply_to(&project_path)
}

/// The address is not logged: it is a person's email.
#[tauri::command]
#[specta::specta]
pub async fn email_set_reply_to(project_path: String, reply_to: String) -> Result<(), String> {
    save_email_reply_to(&project_path, &reply_to)
}

/// IPC wrapper over [`crate::email::audience::site_audiences`], which owns the
/// behaviour and documents it.
#[tauri::command]
#[specta::specta]
pub async fn email_site_langs(project_path: String) -> Result<Vec<EmailAudience>, String> {
    Ok(crate::email::audience::site_audiences(&project_path))
}

// ---------------------------------------------------------------------------
// Send-modal commands
// ---------------------------------------------------------------------------
//
// Two commands carve `email_send_article` into the modal's two paths:
//
//   email_send_test           — dispatch an Audience::Test send. Never touches
//                                the file. Hard-refuses any audience that
//                                isn't Test(...) so a misbehaving frontend
//                                can't escalate "test" into a real fan-out.
//
//   email_send_draft          — dispatch the email DRAFT (subject/preview/body
//                                from .moss/data/email/drafts/), then delete the
//                                draft on a confirmed send. Never rewrites the
//                                article — the draft is decoupled from the post.
//
// Both delegate to `email_send_article` for the actual send (single source of
// truth for the crash-safe send_id reuse contract); the carve is purely the
// "what-happens-before-dispatch" half.

/// Dispatch a test send to the writer's account.
///
/// Refuses any audience that isn't `Audience::Test(_)` — the frontend always
/// shapes `args.audience` as `Some(Audience::Test(writer_email))` for this
/// command. Without the guard a buggy/malicious caller could route the test
/// button at the configured production audience.
#[tauri::command]
#[specta::specta]
pub async fn email_send_test(
    app: tauri::AppHandle,
    args: SendArticleArgs,
) -> Result<SendResult, String> {
    log::info!(target: "email", "send_test: article_id={}", args.article_id);
    match &args.audience {
        Some(Audience::Test(_)) => {}
        Some(other) => {
            log::warn!(target: "email", "send_test refused: wrong audience {other:?}");
            return Err(format!(
                "email_send_test requires Audience::Test, got {other:?}"
            ));
        }
        None => {
            log::warn!(target: "email", "send_test refused: audience=None");
            return Err(
                "email_send_test requires args.audience = Some(Audience::Test(_))".to_string(),
            );
        }
    }
    // Test sends never write back to the file; just dispatch via the
    // shared article-send path. `email_send_article` honours args.audience
    // when present (see the `aud` match at the top of that function).
    // Outcome is logged by email_send_article's own boundary.
    email_send_article(app, args).await
}

/// One send's state; confirms the local record once the server reports it sent.
#[tauri::command]
#[specta::specta]
pub async fn email_send_progress(project_path: String, send_id: String) -> Result<SendProgress, String> {
    sync::send_progress(&make_client(&project_path)?, &email_data_dir(&project_path), &send_id)
        .await
        .map_err(|e| e.to_string())
}

/// The article a letter starts from: as the site's last publish built it, else
/// the public part of its file, without the frontmatter.
async fn seed_article(project_path: &str, article_id: &str) -> Result<newsletter::ParsedArticle, String> {
    if let Some(published) = newsletter::published_for_email(project_path, article_id)? {
        return Ok(published);
    }
    let content = crate::plugins::project_files::read_project_file_impl(project_path, None, article_id).await?;
    Ok(newsletter::public_article(project_path, article_id, &content))
}

/// Return the draft for this article, seeding one from [`seed_article`] when
/// none exists yet. The draft is a markdown file under
/// `.moss/data/email/drafts/`, decoupled from the post — sending it never
/// rewrites the article.
///
/// A stored draft is returned with leading YAML mapping blocks removed: older
/// builds re-attached the article's frontmatter on every save. The send path
/// strips the same blocks, so nothing the author could have meant to send is
/// lost, and the stored file is left untouched. A draft that may hold members'
/// text is marked, never changed.
#[tauri::command]
#[specta::specta]
pub async fn email_draft_get_or_seed(
    project_path: String,
    article_id: String,
) -> Result<drafts::OpenedDraft, String> {
    log::info!(target: "email", "draft_get_or_seed: article_id={article_id}");
    let outcome = async {
        let draft = match drafts::read(&project_path, &article_id) {
            Some(mut existing) => {
                existing.body = strip_leading_yaml_blocks(&existing.body).to_string();
                existing
            }
            None => {
                let article = seed_article(&project_path, &article_id).await?;
                let draft = drafts::Draft {
                    subject: article.title.clone(),
                    preview: newsletter::email_preview(&project_path, &article),
                    seeded_from: moss_core::page::content_hash(article.body.as_bytes()),
                    body: article.body,
                    left_out: Vec::new(),
                };
                drafts::write(&project_path, &article_id, &draft)?;
                draft
            }
        };
        let may_hold_members_text = crate::plugins::project_files::read_project_file_impl(&project_path, None, &article_id).await
            .map_or(true, |content| newsletter::holds_members_text(&project_path, &article_id, &content, &draft));
        Ok(drafts::OpenedDraft { draft, may_hold_members_text })
    }
    .await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "draft_get_or_seed ok: article_id={article_id}"),
        Err(e) => log::warn!(target: "email", "draft_get_or_seed failed: article_id={article_id} {e}"),
    }
    outcome
}

/// Persist edits to the draft. Preserves the existing `seeded_from`; falls back
/// to hashing the new body if there is no prior draft (defensive — save
/// normally follows a seed).
#[tauri::command]
#[specta::specta]
pub async fn email_draft_save(
    project_path: String,
    article_id: String,
    subject: String,
    preview: String,
    body: String,
    left_out: Vec<String>,
) -> Result<(), String> {
    log::info!(target: "email", "draft_save: article_id={article_id}");
    let outcome = async {
        let seeded_from = drafts::read(&project_path, &article_id)
            .map(|d| d.seeded_from)
            .unwrap_or_else(|| moss_core::page::content_hash(body.as_bytes()));
        drafts::write(
            &project_path,
            &article_id,
            &drafts::Draft { subject, preview, body, seeded_from, left_out },
        )
    }
    .await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "draft_save ok: article_id={article_id}"),
        Err(e) => log::warn!(target: "email", "draft_save failed: article_id={article_id} {e}"),
    }
    outcome
}

/// Discard a draft (no-op if absent).
#[tauri::command]
#[specta::specta]
pub async fn email_draft_delete(
    project_path: String,
    article_id: String,
) -> Result<(), String> {
    log::info!(target: "email", "draft_delete: article_id={article_id}");
    let outcome = async { drafts::delete(&project_path, &article_id) }.await;
    match &outcome {
        Ok(_) => log::info!(target: "email", "draft_delete ok: article_id={article_id}"),
        Err(e) => log::warn!(target: "email", "draft_delete failed: article_id={article_id} {e}"),
    }
    outcome
}

/// Dispatch a draft send (NO writeback to the article) via the shared
/// `email_send_article` path, then best-effort delete the draft on a confirmed
/// send. A delete failure must not fail a confirmed send — `sent.jsonl` is the
/// authoritative "already emailed" record; an orphaned draft is benign.
#[tauri::command]
#[specta::specta]
pub async fn email_send_draft(
    app: tauri::AppHandle,
    args: SendArticleArgs,
) -> Result<SendResult, String> {
    log::info!(target: "email", "send_draft: article_id={}", args.article_id);
    let project_path = args.project_path.clone();
    let article_id = args.article_id.clone();
    // Outcome is logged by email_send_article's own boundary.
    let result = email_send_article(app, args).await?;
    if let Err(e) = drafts::delete(&project_path, &article_id) {
        log::warn!(target: "email", "send_draft: draft cleanup failed after confirmed send: article_id={article_id} {e}");
    }
    Ok(result)
}

#[cfg(test)]
mod assemble_email_render_tests {
    use super::*;

    const MD: &str = "Hello **world**, see [the site](https://example.com/other).";

    #[test]
    fn preview_equals_send_apart_from_the_unsubscribe_url() {
        let EmailRender { from_name: send_from, body_html: send_html, body_text: send_text, .. } = assemble_email_render(
            "/nonexistent", "a.md", MD, "https://example.com", "Example", "",
            "A preview line", "",
        );
        let EmailRender { from_name: preview_from, body_html: preview_html, body_text: preview_text, .. } = assemble_email_render(
            "/nonexistent", "a.md", MD, "https://example.com", "Example", "",
            "A preview line", "#unsubscribe",
        );
        assert_eq!(send_from, preview_from);
        // The plain-text footer does literally interpolate unsubscribe_url
        // (newsletter.rs's plain-text walker: "Unsubscribe: {unsubscribe_url}"),
        // so it needs its own normalization: compare only
        // the text up to "Unsubscribe: ", dropping the varying suffix.
        let normalize_text = |t: &str| t.split("Unsubscribe: ").next().unwrap_or(t).to_string();
        assert_eq!(normalize_text(&send_text), normalize_text(&preview_text));
        let normalize = |h: &str| h.replace("{{UNSUBSCRIBE_URL}}", "U").replace("#unsubscribe", "U");
        assert_eq!(normalize(&send_html), normalize(&preview_html));
    }

    /// A vault with one of each way an article can name an image, laid out
    /// as the site build sees it. File contents do not matter: the content
    /// graph is built from names.
    fn image_vault() -> (tempfile::TempDir, String) {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();
        for rel in ["assets/photo.jpg", "assets/png1.png", "assets/sub/hero.webp", "assets/my photo.jpg", "assets/照片.jpg", "posts/x.jpg", "posts/foo.md"] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let root = root.to_str().unwrap().to_string();
        (tmp, root)
    }

    fn img_srcs(html: &str) -> Vec<String> {
        html.split("<img")
            .skip(1)
            .filter_map(|m| m.split("src=\"").nth(1)?.split('"').next().map(str::to_string))
            .collect()
    }

    const IMAGES_MD: &str = "![[photo.jpg]]\n\n![[photo.jpg|a caption]]\n\n![](x.jpg)\n\n![[hero.webp]]\n\n![[png1.png]]\n";

    /// Each way of naming an image lands on the URL the published site
    /// serves (`/assets/photo.jpg` etc. were read off a real `moss build` of
    /// this layout), on the site's own host.
    #[test]
    fn every_image_reference_shape_resolves_to_its_published_url() {
        let (_tmp, root) = image_vault();
        let EmailRender { body_html: html, image_paths, .. } = assemble_email_render(
            &root, "posts/foo.md", IMAGES_MD, "https://example.com", "Example", "",
            "A preview line", "",
        );
        assert_eq!(
            img_srcs(&html),
            [
                // bare wikilink, file in assets/
                "https://example.com/assets/photo.jpg",
                // wikilink with a caption: the caption is not part of the name
                "https://example.com/assets/photo.jpg",
                // relative markdown image beside the article in posts/
                "https://example.com/posts/x.jpg",
                // bare wikilink, file in a nested asset folder; the pipeline
                // publishes only .webp variants for a webp source, so this
                // is the one file the site has
                "https://example.com/assets/sub/hero.webp",
                "https://example.com/assets/png1.png",
            ]
        );
        assert!(html.contains("a caption"), "the wikilink caption is shown as the caption");
        // What the publish-before-send guard will check for existence online.
        assert_eq!(
            image_paths,
            ["assets/photo.jpg", "assets/png1.png", "assets/sub/hero.webp", "posts/x.jpg"]
        );
    }

    /// The site percent-encodes file names in `<img src>`; the email does the
    /// same, while the publish check keeps the real on-disk name.
    #[test]
    fn spaces_and_cjk_in_file_names_are_encoded_in_the_url_only() {
        let (_tmp, root) = image_vault();
        let render = assemble_email_render(
            &root, "posts/foo.md", "![[my photo.jpg]]\n\n![[照片.jpg]]\n", "https://example.com", "Example", "",
            "", "",
        );
        assert_eq!(
            img_srcs(&render.body_html),
            ["https://example.com/assets/my%20photo.jpg", "https://example.com/assets/%E7%85%A7%E7%89%87.jpg"]
        );
        assert_eq!(render.image_paths, ["assets/my photo.jpg", "assets/照片.jpg"]);
    }

    /// An image the vault has no file for still gets a URL, and that URL is
    /// handed to the send guard, which refuses and names it.
    #[test]
    fn an_image_the_vault_cannot_name_is_reported_for_the_publish_check() {
        let (_tmp, root) = image_vault();
        let render = assemble_email_render(
            &root, "posts/foo.md", "![](gone.jpg)\n", "https://example.com", "Example", "",
            "", "",
        );
        assert_eq!(render.unresolved_images, ["gone.jpg"]);
        assert!(render.image_paths.is_empty());
        let err = prepare_send(&send_args(&root, "![](gone.jpg)\n")).err().unwrap();
        assert_eq!(err, "Image 'gone.jpg' isn't in your site folder; check its name.");
    }

    fn send_args(root: &str, body: &str) -> SendArticleArgs {
        SendArticleArgs {
            project_path: root.into(),
            article_id: "posts/foo.md".into(),
            title: "T".into(),
            description: None,
            body_markdown: body.into(),
            article_scope: String::new(),
            site_base_url: "https://example.com".into(),
            site_name: "Example".into(),
            subject: String::new(),
            preview: "A preview line".into(),
            audience: None,
            left_out: vec![],
        }
    }

    /// What Preview shows is what Send sends: the body `email_preview_render`
    /// returns equals the body `prepare_send` (the part of
    /// `email_send_article` that renders) produces, bar the unsubscribe
    /// placeholder, which the server fills per recipient.
    #[test]
    fn preview_body_equals_the_body_send_prepares() {
        let (_tmp, root) = image_vault();
        let args = send_args(&root, &format!("Hello **world**.\n\n{IMAGES_MD}"));
        let sent = prepare_send(&args).unwrap().render.body_html;
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let previewed = rt
            .block_on(email_preview_render(
                args.project_path.clone(), args.article_id.clone(), args.subject.clone(),
                args.preview.clone(), args.body_markdown.clone(), args.site_base_url.clone(),
                args.site_name.clone(), args.article_scope.clone(),
            ))
            .unwrap();
        let normalize = |h: &str| h.replace("{{UNSUBSCRIBE_URL}}", "U").replace("#unsubscribe", "U");
        assert!(sent.contains("/assets/photo.jpg"), "the fixture must exercise the vault path");
        assert_eq!(normalize(&sent), normalize(&previewed));
    }

    /// The math guard keeps its strict base behaviour: no recorded deploy
    /// means refuse.
    #[test]
    fn send_still_refuses_math_before_any_publish() {
        let (_tmp, root) = image_vault();
        let err = prepare_send(&send_args(&root, "Energy $E=mc^2$.\n")).err().unwrap();
        assert!(err.contains("Publish the site first"), "{err}");
    }
}

#[cfg(test)]
mod helper_tests {
    //! Unit tests for `SendArticleArgs` serde.
    use super::*;
    use crate::email::types::Audience;

    fn make_args(audience: Option<Audience>) -> SendArticleArgs {
        SendArticleArgs {
            project_path: "/nonexistent".into(),
            article_id: "posts/example.md".into(),
            title: "T".into(),
            description: None,
            body_markdown: String::new(),
            article_scope: String::new(),
            site_base_url: "https://example.com".into(),
            site_name: "Example".into(),
            subject: String::new(),
            preview: String::new(),
            audience,
            left_out: vec![],
        }
    }

    fn site(article: &str) -> (tempfile::TempDir, SendArticleArgs) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".moss")).unwrap();
        std::fs::create_dir_all(tmp.path().join("posts")).unwrap();
        std::fs::write(tmp.path().join(".moss/config.toml"), "[site]\nname = \"Example\"\n").unwrap();
        std::fs::write(tmp.path().join("posts/example.md"), article).unwrap();
        let args = SendArticleArgs { project_path: tmp.path().to_str().unwrap().into(), ..make_args(None) };
        (tmp, args)
    }

    #[test]
    fn email_send_refuses_a_version_ahead_config() {
        let (tmp, args) = site("Body");
        let future = moss_build::config::migrations::CURRENT_VERSION + 1;
        std::fs::write(tmp.path().join(".moss/config.toml"), format!("schema_version = {future}\n"))
            .unwrap();
        let err = prepare_send(&args).err().unwrap();
        assert!(err.contains("schema_version") && err.contains("newer"), "got: {err}");
    }

    /// A members page added after the last publish has no floor yet: mailing
    /// it writes one, so an older moss cannot publish the folder whole.
    #[test]
    fn mailing_a_members_article_writes_the_members_floor() {
        moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
        let (tmp, args) = site("---\nmembers: paid\n---\nBody");
        if let Err(e) = prepare_send(&args) { panic!("{e}") }
        let config = std::fs::read_to_string(tmp.path().join(".moss/config.toml")).unwrap();
        let floor = format!("min_moss_version = \"{}\"", moss_build::vault::config::MEMBERS_MOSS);
        assert!(config.contains(&floor), "got: {config}");
    }

    /// The mail names pages as the last publish serves them, not as the folder
    /// has them now; before a first publish the folder is all there is.
    #[test]
    fn the_mail_lists_and_names_what_the_last_publish_serves() {
        let (tmp, args) = site("Body");
        let write = |rel: &str, text: &str| {
            let path = tmp.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("en/index.md", "---\ntitle: Renamed since\n---\n");
        write("en/later.md", "---\ntitle: Later\n---\nWritten after the publish");
        let render = |scope: &str| {
            assemble_email_render(&args.project_path, &args.article_id, ":::recent\n:::\n", "https://example.com", "Example", scope, "", "https://example.com/u")
        };
        assert!(render("").body_html.contains("https://example.com/en/later.html"), "no publish to read: the folder's own pages");

        let page = |source: &str, title: &str, address: &str| serde_json::json!({ "source_path": source, "title": title, "content": "", "url_path": address, "date": null });
        let map = serde_json::from_value(serde_json::json!({
            "articles": {
                "posts/example/": page("posts/example.md", "Example", "posts/example/"),
                "en/journey/": page("en/旅程.md", "Journey", "en/journey/"),
                "en/held/": page("en/held.md", "Held", "en/held/"),
            },
            "pages": { "": "index.md", "en/": "en/index.md" },
            "page_titles": { "": "Home", "en/": "English" },
        }))
        .unwrap();
        moss_build::build::manifest::keep_articles_for_tests(tmp.path(), "g1", &map).unwrap();
        moss_build::build::manifest::hold_back_for_tests(tmp.path(), "g1", &["en/held/index.html"]).unwrap();
        let live = moss_build::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
        moss_build::vault::deployment_state::save_domain_config(&args.project_path, &live).unwrap();
        moss_build::vault::deployment_state::record_site_id(&args.project_path, "example").unwrap();

        let mail = render("en");
        assert_eq!(mail.from_name, "English", "the home page as published, not as renamed since");
        assert!(mail.body_html.contains(r#"href="https://example.com/en/journey/""#), "a page whose file is gone keeps its published address: {}", mail.body_html);
        assert!(!mail.body_html.contains("Held"), "a held-back page is not listed");
        assert!(!mail.body_html.contains("Later"), "a page written since is not listed");
        assert!(!mail.body_html.contains("en/index.html"), "a section's home is not a post");
    }

    /// "Read on the web" goes to the post, at the address the last publish
    /// serves it, and the server is sent the same address.
    #[test]
    fn read_on_the_web_links_the_post_at_its_published_address() {
        let (tmp, args) = site("Body");
        let map = serde_json::from_value(serde_json::json!({ "articles": { "writing/hello/": {
            "source_path": args.article_id, "title": "Example", "content": "Body", "url_path": "writing/hello/", "date": null
        } } }))
        .unwrap();
        moss_build::build::manifest::keep_articles_for_tests(tmp.path(), "g1", &map).unwrap();
        let live = moss_build::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
        moss_build::vault::deployment_state::save_domain_config(&args.project_path, &live).unwrap();
        moss_build::vault::deployment_state::record_site_id(&args.project_path, "example").unwrap();
        let mail = assemble_email_render(&args.project_path, &args.article_id, "Body", "https://example.com", "Example", "", "", "https://example.com/u");
        assert!(mail.body_html.contains(r#"<a href="https://example.com/writing/hello/" style="color:#888;font-size:.9em;">Read on the web</a>"#), "got: {}", mail.body_html);
        assert!(mail.body_text.starts_with("Read on the web: https://example.com/writing/hello/\n"), "got: {}", mail.body_text);
        let prepared = Prepared { subject: "S".into(), preview_text: String::new(), render: mail };
        let wire = build_article_send("site".into(), "id".into(), &args, &Audience::All, prepared);
        assert_eq!(wire.read_on_web_url, "https://example.com/writing/hello/");
    }

    /// A picture added after the publish resolves in the folder, and the send
    /// stops on it: the published site does not have the file.
    #[test]
    fn a_picture_added_after_the_publish_stops_the_send() {
        let (tmp, mut args) = site("Body");
        args.body_markdown = "![](photo.jpg)".into();
        let live = moss_build::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
        moss_build::vault::deployment_state::save_domain_config(&args.project_path, &live).unwrap();
        moss_build::vault::deployment_state::record_site_id(&args.project_path, "example").unwrap();
        std::fs::write(tmp.path().join("posts/photo.jpg"), b"jpg").unwrap();
        let err = prepare_send(&args).err().unwrap();
        assert!(err.starts_with("This email shows images the published site does not have yet"), "got: {err}");
    }

    /// The email links to the post's page, so the send follows what the last
    /// publish serves, whatever the file says now.
    #[test]
    fn a_post_the_last_publish_does_not_serve_is_not_mailed() {
        let (tmp, args) = site("Body");
        if let Err(e) = prepare_send(&args) { panic!("nothing says what was published, so the send goes on: {e}") }

        let map = serde_json::from_value(serde_json::json!({ "articles": { "posts/example/": {
            "source_path": args.article_id, "title": "Example", "content": "Body", "url_path": "posts/example/", "date": null
        } } }))
        .unwrap();
        moss_build::build::manifest::keep_articles_for_tests(tmp.path(), "g1", &map).unwrap();
        let live = moss_build::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
        moss_build::vault::deployment_state::save_domain_config(&args.project_path, &live).unwrap();
        moss_build::vault::deployment_state::record_site_id(&args.project_path, "example").unwrap();
        if let Err(e) = prepare_send(&args) { panic!("a published post is mailed: {e}") }

        // Held back, and the file no longer says why.
        moss_build::build::manifest::hold_back_for_tests(tmp.path(), "g1", &["posts/example/index.html"]).unwrap();
        let err = prepare_send(&args).err().unwrap();
        assert_eq!(err, "The published site does not show this post. Publish the site, then send the email.");

        let file = tmp.path().join(&args.article_id);
        std::fs::write(&file, format!("---\ndraft: true\n---\n{}", std::fs::read_to_string(&file).unwrap())).unwrap();
        let err = prepare_send(&args).err().unwrap();
        assert_eq!(err, "The published site does not show this post. Remove `draft: true` and publish the site, then send the email.");

        // A page the publish did not have at all: its address would be a 404.
        let mut absent = args.clone();
        absent.article_id = "posts/new.md".into();
        std::fs::write(tmp.path().join("posts/new.md"), "New").unwrap();
        let err = prepare_send(&absent).err().unwrap();
        assert!(err.starts_with("The published site does not show this post. Publish the site"), "got: {err}");
    }

    #[test]
    fn mailing_a_public_article_leaves_the_config_alone() {
        let (tmp, args) = site("Body");
        let before = std::fs::read(tmp.path().join(".moss/config.toml")).unwrap();
        if let Err(e) = prepare_send(&args) { panic!("{e}") }
        assert_eq!(std::fs::read(tmp.path().join(".moss/config.toml")).unwrap(), before);
    }

    #[test]
    fn send_args_audience_field_defaults_to_none_for_legacy_callers() {
        // Verify the wire shape: deploy-handler.ts builds SendArticleArgs
        // without an `audience` field — serde should accept that and leave
        // audience = None. (#[serde(default, skip_serializing_if = ...)].)
        let json = r#"{
            "project_path": "/p",
            "article_id": "a.md",
            "title": "T",
            "description": null,
            "body_markdown": "",
            "article_scope": "",
            "site_base_url": "https://x",
            "site_name": "X",
            "subject": "",
            "preview": "",
            "read_on_web_url": "https://x/a/"
        }"#;
        let args: SendArticleArgs = serde_json::from_str(json).expect("parse legacy args");
        assert!(args.audience.is_none(), "legacy callers default audience=None");
    }

    #[test]
    fn send_args_audience_round_trips_when_present() {
        // Modal callers pass audience explicitly; check it survives the
        // serde round-trip (so the test-send-can't-fan-out guard sees the
        // value the frontend sent).
        let args = make_args(Some(Audience::Test("writer@example.com".into())));
        let json = serde_json::to_string(&args).unwrap();
        assert!(
            json.contains("\"audience\""),
            "audience serialized when Some: {json}"
        );
        let parsed: SendArticleArgs = serde_json::from_str(&json).unwrap();
        match parsed.audience {
            Some(Audience::Test(addr)) => assert_eq!(addr, "writer@example.com"),
            other => panic!("expected Some(Test(...)) got {other:?}"),
        }
    }

    fn request_body(base: Audience, left_out: &[&str]) -> serde_json::Value {
        let mut args = make_args(Some(base.clone()));
        args.left_out = left_out.iter().map(|a| a.to_string()).collect();
        let prepared = Prepared {
            subject: "S".into(),
            preview_text: String::new(),
            render: EmailRender {
                from_name: "Example".into(),
                body_html: "<p>x</p>".into(),
                body_text: "x".into(),
                read_on_web_url: String::new(),
                image_paths: vec![],
                unresolved_images: vec![],
            },
        };
        serde_json::to_value(build_article_send("site".into(), "id".into(), &args, &base, prepared)).unwrap()
    }

    #[test]
    fn send_body_carries_except_only_when_someone_is_left_out() {
        let scope = || Audience::Scope("en".into());
        assert_eq!(
            request_body(scope(), &[])["audience"],
            serde_json::json!({"type":"scope","value":"en"})
        );
        assert_eq!(
            request_body(scope(), &["a@x.com"])["audience"],
            serde_json::json!({"type":"except","value":{"base":{"type":"scope","value":"en"},"addresses":["a@x.com"]}})
        );
        assert_eq!(
            request_body(Audience::All, &["a@x.com"])["audience"]["value"]["base"],
            serde_json::json!({"type":"all"})
        );
        // A test send ignores the list.
        let test = || Audience::Test("me@x.com".into());
        assert_eq!(request_body(test(), &["a@x.com"])["audience"], serde_json::json!({"type":"test","value":"me@x.com"}));
    }

    #[test]
    fn a_400_on_an_except_send_becomes_the_server_not_ready_message() {
        use crate::domain::seta::client::SetaError;
        let except = audience::wire_audience(&Audience::All, &["a@x.com".to_string()]);
        let msg = audience::send_error(SetaError::Api { status: 400, message: "audience required".into() }, &except);
        assert_eq!(msg, "Leaving people out isn't available on the server yet. Tick everyone back in to send.");
        // Other statuses, and a 400 without an except audience, keep their own text.
        let other = audience::send_error(SetaError::Api { status: 500, message: "boom".into() }, &except);
        assert!(other.contains("500"), "got: {other}");
        let plain = audience::send_error(SetaError::Api { status: 400, message: "bad".into() }, &Audience::All);
        assert!(plain.contains("bad"), "got: {plain}");
    }

    fn project_with_article(rel: &str, content: &[u8]) -> (tempfile::TempDir, String) {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let file = tmp.path().join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, content).unwrap();
        let p = tmp.path().to_str().unwrap().to_string();
        (tmp, p)
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(f)
    }

    #[test]
    fn draft_get_or_seed_returns_an_existing_draft_unchanged() {
        // A reopen after the article changed must not wipe an in-progress draft.
        let (_tmp, p) = project_with_article("posts/x.md", b"---\ntitle: T\n---\nbody A\n");
        block_on(async {
            let first = email_draft_get_or_seed(p.clone(), "posts/x.md".into()).await.unwrap().draft;
            let seed_hash = first.seeded_from.clone();
            std::fs::write(
                std::path::Path::new(&p).join("posts/x.md"),
                "---\ntitle: T2\n---\nbody B\n",
            ).unwrap();
            let second = email_draft_get_or_seed(p.clone(), "posts/x.md".into()).await.unwrap().draft;
            assert_eq!(second.body, "body A\n");
            assert_eq!(second.subject, "T");
            assert_eq!(second.seeded_from, seed_hash);
        });
    }

    #[test]
    fn draft_save_preserves_seeded_from() {
        // Editing via save keeps the ORIGINAL seed hash (drift detection).
        let (_tmp, p) = project_with_article("y.md", b"seed body");
        block_on(async {
            let seeded = email_draft_get_or_seed(p.clone(), "y.md".into()).await.unwrap().draft;
            let original = seeded.seeded_from.clone();
            email_draft_save(
                p.clone(), "y.md".into(), "S2".into(), "P2".into(), "edited body".into(), vec!["a@x.com".into()],
            ).await.unwrap();
            let reloaded = email_draft_get_or_seed(p.clone(), "y.md".into()).await.unwrap().draft;
            assert_eq!(reloaded.body, "edited body");
            assert_eq!(reloaded.subject, "S2");
            assert_eq!(reloaded.seeded_from, original);
            assert_eq!(reloaded.left_out, ["a@x.com"]);
        });
    }

    #[test]
    fn make_client_force_loads_signing_key_so_seta_calls_can_sign() {
        // Regression for the Subscribers "Add failed: apply_ops failed: Identity
        // error: Private key not found. It may need to be regenerated." bug.
        //
        // make_client loaded the identity LAZILY via Identity::load and handed it
        // straight to EmailClient. The server signing path (
        // signing_key_loaded()) is NON-lazy: it never reads the secret-key file.
        // So every email call to the server failed with PrivateKeyNotFound even though the
        // key file exists on disk. make_client must force the key into memory
        // before building the client (mirroring moss_build::cli::domain's client_for_folder).
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();

        // Persist an identity to disk (writes .moss/identity/secret-key). A fresh
        // Identity::load of this folder is exactly the lazy state make_client sees.
        Identity::generate().unwrap().save(root).unwrap();
        // site_id_for_folder reads .moss/state.toml [deployment].site_id.
        std::fs::write(
            root.join(".moss").join("state.toml"),
            "[deployment]\nsite_id = \"site-test\"\n",
        )
        .unwrap();

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let mut server = mockito::Server::new_async().await;
            let mock = server
                .mock("POST", "/api/sites/site-test/subscribers/batch")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(r#"{"applied":[],"rejected":[],"partial":[],"state":[]}"#)
                .create_async()
                .await;
            // localhost URL → resolve_environment = Local; for_environment uses it
            // directly. mockito serves on 127.0.0.1 (passes the safe-url check).
            std::env::set_var("MOSS_SETA_URL", server.url());

            let client = make_client(root.to_str().unwrap()).expect("make_client should succeed");
            // Empty ops still POSTs (and therefore signs) — the signing is the
            // step that regressed; the op set is irrelevant to the bug.
            let result = client.apply_ops(vec![]).await;

            std::env::remove_var("MOSS_SETA_URL");

            assert!(
                result.is_ok(),
                "apply_ops must sign with the on-disk key, got: {:?}",
                result.err()
            );
            mock.assert_async().await;
        });
    }

    fn in_flight(send_id: &str) -> SentRecord {
        SentRecord {
            send_id: send_id.into(),
            article_id: "posts/a.md".into(),
            audience: Audience::All,
            status: SentStatus::InFlight,
            recipient_count: None,
            sent_at: "2026-11-03T00:00:00Z".into(),
            left_out: vec![],
            audience_size: None,
        }
    }

    #[test]
    fn a_send_the_server_is_still_finishing_stays_in_flight() {
        let tmp = tempfile::TempDir::new().unwrap();
        let sent = tmp.path().join("sent.jsonl");
        storage::sent_append(&sent, &in_flight("s1")).unwrap();
        let answer = |state: Option<SendState>| SendResult {
            recipient_count: 100,
            send_id: "s1".into(),
            deduped: false,
            left_out: vec![],
            audience_size: Some(120),
            state,
            days_left: None,
            held_reason: None,
        };

        sync::record_send_result(&sent, "s1", &answer(Some(SendState::Sending))).unwrap();
        assert_eq!(storage::sent_latest_for_article(&sent, "posts/a.md").unwrap().unwrap().status, SentStatus::InFlight);

        sync::record_send_result(&sent, "s1", &answer(None)).unwrap();
        let latest = storage::sent_latest_for_article(&sent, "posts/a.md").unwrap().unwrap();
        assert_eq!((latest.status, latest.recipient_count), (SentStatus::Confirmed, Some(100)));
    }

    #[test]
    fn a_letter_with_a_record_keeps_its_id_and_gets_no_second_line() {
        let with = |status| Some(SentRecord { status, ..in_flight("s1") });
        assert!(send_id_for(None, &Audience::All).unwrap().1);
        for status in [SentStatus::InFlight, SentStatus::Confirmed] {
            assert_eq!(send_id_for(with(status), &Audience::All).unwrap(), ("s1".to_string(), false));
        }
        assert!(send_id_for(with(SentStatus::Unknown), &Audience::All).is_err());

        let (id, line) = send_id_for(with(SentStatus::Confirmed), &Audience::Test("me@example.com".into())).unwrap();
        assert!(id != "s1" && !line);
    }

    #[test]
    fn a_letter_another_computer_is_sending_is_recorded_under_that_send() {
        let tmp = tempfile::TempDir::new().unwrap();
        let sent = tmp.path().join("sent.jsonl");
        storage::sent_append(&sent, &in_flight("mine")).unwrap();
        let theirs = SendResult {
            recipient_count: 100,
            send_id: "theirs".into(),
            deduped: false,
            left_out: vec![],
            audience_size: Some(1846),
            state: Some(SendState::Sending),
            days_left: None,
            held_reason: None,
        };
        sync::record_send_result(&sent, "mine", &theirs).unwrap();
        // What following the send does once seta reports it sent.
        storage::sent_confirm(&sent, "theirs", 1846).unwrap();
        let latest = storage::sent_latest_for_article(&sent, "posts/a.md").unwrap().unwrap();
        assert_eq!((latest.send_id.as_str(), latest.status, latest.recipient_count), ("theirs", SentStatus::Confirmed, Some(1846)));
    }

    #[test]
    fn following_a_send_confirms_it_once_the_server_has_sent_it() {
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();
        Identity::generate().unwrap().save(root).unwrap();
        std::fs::write(root.join(".moss").join("state.toml"), "[deployment]\nsite_id = \"site-test\"\n").unwrap();
        let project = root.to_str().unwrap().to_string();
        let sent = email_data_dir(&project).join("sent.jsonl");
        storage::sent_append(&sent, &in_flight("s1")).unwrap();

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let mut server = mockito::Server::new_async().await;
            std::env::set_var("MOSS_SETA_URL", server.url());
            let sending = server
                .mock("GET", "/api/sites/site-test/email/sends/s1")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(r#"{"send_id":"s1","article_id":"posts/hello","audience":{"type":"except","value":{"base":{"type":"all"},"addresses":["c@example.com"]}},"state":"sending","days_left":3,"recipient_count":60,"audience_size":1000,"attempts":2,"next_attempt_at":"2026-11-15T10:00:00.000Z"}"#)
                .create_async()
                .await;
            let p = email_send_progress(project.clone(), "s1".into()).await.unwrap();
            assert_eq!((p.state, p.recipient_count, p.days_left), (SendState::Sending, 60, Some(3)));
            assert_eq!(storage::sent_latest_for_article(&sent, "posts/a.md").unwrap().unwrap().status, SentStatus::InFlight);
            let unfinished = email_unfinished_sends(project.clone()).unwrap();
            assert_eq!(unfinished.iter().map(|send| send.send_id.as_str()).collect::<Vec<_>>(), ["s1"]);
            sending.remove_async().await;

            let held = server
                .mock("GET", "/api/sites/site-test/email/sends/s1")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(r#"{"send_id":"s1","state":"failed","held_reason":"60 of 600 addresses bounced","recipient_count":600,"audience_size":1000}"#)
                .create_async()
                .await;
            let p = email_send_progress(project.clone(), "s1".into()).await.unwrap();
            assert_eq!(p.held_reason.as_deref(), Some("60 of 600 addresses bounced"));
            assert_eq!(email_unfinished_sends(project.clone()).unwrap().len(), 1, "a restart asks about it again");
            held.remove_async().await;

            server
                .mock("GET", "/api/sites/site-test/email/sends/s1")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(r#"{"send_id":"s1","state":"sent","recipient_count":120,"audience_size":120,"sent_at":"t"}"#)
                .create_async()
                .await;
            email_send_progress(project.clone(), "s1".into()).await.unwrap();
            assert!(email_unfinished_sends(project.clone()).unwrap().is_empty());
            std::env::remove_var("MOSS_SETA_URL");
        });
        let latest = storage::sent_latest_for_article(&sent, "posts/a.md").unwrap().unwrap();
        assert_eq!((latest.status, latest.recipient_count), (SentStatus::Confirmed, Some(120)));
    }

    #[test]
    fn sync_subscribers_pulls_server_list_into_local_csv_without_a_write() {
        // Falsifier for the "subscribers never download on view" bug: an
        // audience collected server-side (the public `:::subscribe` form) has
        // no local subscribers.csv, and viewing must be able to pull it WITHOUT
        // the owner first performing a write op. `run_subscriber_refresh` (what
        // the `email_sync_subscribers` command runs) does a pure GET on an empty
        // outbox and materializes `.moss/data/email/subscribers.csv`.
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();
        Identity::generate().unwrap().save(root).unwrap();
        std::fs::write(
            root.join(".moss").join("state.toml"),
            "[deployment]\nsite_id = \"site-test\"\n",
        )
        .unwrap();

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let mut server = mockito::Server::new_async().await;
            let subs_mock = server
                .mock("GET", "/api/sites/site-test/subscribers")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(
                    r#"{"subscribers":[{"email":"reader@example.com","scope":"","status":"confirmed","subscribedAt":"2026-06-01","legacyPreScope":false}]}"#,
                )
                .create_async()
                .await;
            let sent_mock = server
                .mock("GET", "/api/sites/site-test/sent")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(r#"{"sends":[]}"#)
                .create_async()
                .await;
            std::env::set_var("MOSS_SETA_URL", server.url());

            // No local subscribers.csv yet — exactly the server-collected case.
            let data_dir = email_data_dir(root.to_str().unwrap());
            assert!(!data_dir.join("subscribers.csv").exists());

            let changed = run_subscriber_refresh(root.to_str().unwrap(), |_| {}, |_| {})
                .await
                .expect("pull-only refresh should succeed");
            assert!(changed, "materializing a fresh subscribers.csv is a change");

            std::env::remove_var("MOSS_SETA_URL");

            let csv = std::fs::read_to_string(data_dir.join("subscribers.csv"))
                .expect("subscribers.csv must exist after the pull");
            assert!(
                csv.contains("reader@example.com"),
                "server subscriber must be written to the local CSV, got: {csv}"
            );
            subs_mock.assert_async().await;
            sent_mock.assert_async().await;
        });
    }

    #[test]
    fn run_subscriber_refresh_reports_unchanged_on_a_second_identical_pull() {
        // The frontend's freshness stamp depends on this: a background refresh
        // that finds nothing new must say so, so the panel can update only the
        // stamp instead of repainting over an in-progress edit.
        let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();
        Identity::generate().unwrap().save(root).unwrap();
        std::fs::write(
            root.join(".moss").join("state.toml"),
            "[deployment]\nsite_id = \"site-test\"\n",
        )
        .unwrap();

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let mut server = mockito::Server::new_async().await;
            let subs_mock = server
                .mock("GET", "/api/sites/site-test/subscribers")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(
                    r#"{"subscribers":[{"email":"reader@example.com","scope":"","status":"confirmed","subscribedAt":"2026-06-01","legacyPreScope":false}]}"#,
                )
                .expect(2)
                .create_async()
                .await;
            let sent_mock = server
                .mock("GET", "/api/sites/site-test/sent")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(r#"{"sends":[]}"#)
                .expect(2)
                .create_async()
                .await;
            std::env::set_var("MOSS_SETA_URL", server.url());

            let first = run_subscriber_refresh(root.to_str().unwrap(), |_| {}, |_| {})
                .await
                .expect("first pull should succeed");
            assert!(first, "the first pull materializes the file — a change");

            let second = run_subscriber_refresh(root.to_str().unwrap(), |_| {}, |_| {})
                .await
                .expect("second pull should succeed");
            assert!(!second, "an identical second pull must report unchanged");

            std::env::remove_var("MOSS_SETA_URL");
            subs_mock.assert_async().await;
            sent_mock.assert_async().await;
        });
    }
}

#[cfg(test)]
mod draft_frontmatter_tests {
    //! The composer must never see the article's frontmatter, whatever shape it
    //! has, and a body that is only prose must reach subscribers unchanged.
    use super::*;

    fn seed(rel: &str, article: &[u8]) -> (tempfile::TempDir, String, drafts::Draft) {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let file = tmp.path().join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, article).unwrap();
        let p = tmp.path().to_str().unwrap().to_string();
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let d = rt
            .block_on(email_draft_get_or_seed(p.clone(), rel.into()))
            .unwrap().draft;
        (tmp, p, d)
    }

    fn render(body: &str) -> (String, String) {
        let r = assemble_email_render(
            "/nonexistent", "a.md", body, "https://example.com", "Ex", "", "p", "",
        );
        (r.body_html, r.body_text)
    }

    /// The composer opens once the site's publish has landed; an edit made
    /// while it uploaded is in the file but not on the site, and is not mailed.
    #[test]
    fn seed_takes_the_text_the_site_published_not_a_later_edit() {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        std::fs::create_dir_all(tmp.path().join("posts")).unwrap();
        std::fs::write(tmp.path().join("posts/a.md"), "---\ntitle: Edited\n---\nEdited while it uploaded.\n").unwrap();
        let mut map: moss_build::build::scan::article_map::ArticleMap = serde_json::from_value(serde_json::json!({ "articles": { "posts/a/": {
            "source_path": "posts/a.md", "title": "As published", "url_path": "posts/a/", "date": null,
            "frontmatter": { "title": "As published", "description": "The published summary." }
        } } }))
        .unwrap();
        moss_build::build::scan::article_bodies::give_bodies(tmp.path(), &mut map, &[("posts/a/", "As published.", None)]).unwrap();
        moss_build::build::manifest::keep_articles_for_tests(tmp.path(), "g1", &map).unwrap();
        let p = tmp.path().to_str().unwrap().to_string();
        let live = moss_build::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
        moss_build::vault::deployment_state::save_domain_config(&p, &live).unwrap();
        moss_build::vault::deployment_state::record_site_id(&p, "example").unwrap();

        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let draft = rt.block_on(email_draft_get_or_seed(p.clone(), "posts/a.md".into())).unwrap().draft;
        assert_eq!((draft.subject.as_str(), draft.preview.as_str(), draft.body.as_str()), ("As published", "The published summary.", "As published."));
    }

    const GATED: &str = "---\ntitle: Notes\naccess: paid\n---\nFor everyone.\n<!--members-only-->\nFor paying readers.\n";

    /// A site whose last publish built `source` at `posts/a.md`, with `body` as its article text.
    fn published_site(source: &str, body: &str) -> (tempfile::TempDir, String) {
        let tmp = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        std::fs::create_dir_all(tmp.path().join("posts")).unwrap();
        std::fs::write(tmp.path().join("posts/a.md"), source).unwrap();
        let p = tmp.path().to_str().unwrap().to_string();
        publish(tmp.path(), body);
        (tmp, p)
    }

    fn publish(root: &std::path::Path, body: &str) {
        let mut map: moss_build::build::scan::article_map::ArticleMap = serde_json::from_value(serde_json::json!({
            "articles": { "posts/a/": { "source_path": "posts/a.md", "title": "Notes", "url_path": "posts/a/", "date": null, "frontmatter": { "title": "Notes" } } },
            "pages": { "posts/": "posts/index.md" }
        }))
        .unwrap();
        moss_build::build::scan::article_bodies::give_bodies(root, &mut map, &[("posts/a/", body, None)]).unwrap();
        moss_build::build::manifest::keep_articles_for_tests(root, "g1", &map).unwrap();
        let live = moss_build::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
        moss_build::vault::deployment_state::save_domain_config(root.to_str().unwrap(), &live).unwrap();
        moss_build::vault::deployment_state::record_site_id(root.to_str().unwrap(), "example").unwrap();
    }

    fn open(p: &str, rel: &str) -> drafts::OpenedDraft {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(email_draft_get_or_seed(p.into(), rel.into())).unwrap()
    }

    fn assert_public_part(opened: &drafts::OpenedDraft) {
        let draft = &opened.draft;
        assert!(!format!("{draft:?}").contains("paying readers"), "{draft:?}");
        assert!(draft.body.contains("For everyone."), "{draft:?}");
        assert_eq!(draft.subject, "Notes");
        assert!(!opened.may_hold_members_text);
    }

    /// Clearing the build folder takes the record of what was published.
    #[test]
    fn a_seed_after_the_build_folder_was_cleared_is_the_public_part() {
        let (tmp, p) = published_site(GATED, "For everyone.");
        std::fs::remove_dir_all(moss_build::moss_paths::MossPaths::new(tmp.path()).generations_dir()).unwrap();
        assert_public_part(&open(&p, "posts/a.md"));
    }

    /// Another computer has the folder and its synced state, never `build.nosync`.
    #[test]
    fn a_seed_on_a_second_computer_is_the_public_part() {
        let (tmp, _) = published_site(GATED, "For everyone.");
        let other = tempfile::TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        for entry in walkdir::WalkDir::new(tmp.path()).into_iter().filter_entry(|e| e.file_name() != "build.nosync").map(Result::unwrap) {
            let to = other.path().join(entry.path().strip_prefix(tmp.path()).unwrap());
            if entry.file_type().is_dir() { std::fs::create_dir_all(to).unwrap() } else { std::fs::copy(entry.path(), to).map(drop).unwrap() }
        }
        assert_public_part(&open(other.path().to_str().unwrap(), "posts/a.md"));
    }

    /// A folder home is published but is no article, so the record has no text for it.
    #[test]
    fn the_seed_of_a_gated_folder_home_is_its_public_part() {
        let (tmp, p) = published_site("Post", "Post");
        std::fs::write(tmp.path().join("posts/index.md"), GATED).unwrap();
        assert_public_part(&open(&p, "posts/index.md"));
    }

    /// The rule on the folder's home gates a post that says nothing itself.
    #[test]
    fn the_seed_of_a_post_gated_by_its_folder_is_the_public_part() {
        let (_t, p, _) = seed("other.md", b"Other");
        std::fs::create_dir_all(std::path::Path::new(&p).join("posts")).unwrap();
        std::fs::write(std::path::Path::new(&p).join("posts/index.md"), "---\ncascade: {access: paid}\n---\nHome").unwrap();
        std::fs::write(std::path::Path::new(&p).join("posts/a.md"), GATED.replace("access: paid\n", "")).unwrap();
        assert_public_part(&open(&p, "posts/a.md"));
    }

    #[test]
    fn a_draft_from_when_the_post_was_public_says_so_and_keeps_its_text() {
        let public = GATED.replace("access: paid\n", "").replace("<!--members-only-->\n", "");
        let (tmp, p) = published_site(&public, "For everyone.\nFor paying readers.");
        let first = open(&p, "posts/a.md");
        assert!(!first.may_hold_members_text, "the post is public");

        std::fs::write(tmp.path().join("posts/a.md"), GATED).unwrap();
        publish(tmp.path(), "For everyone.");
        let again = open(&p, "posts/a.md");
        assert_eq!((&again.draft.body, &again.draft.subject), (&first.draft.body, &first.draft.subject));
        assert!(again.may_hold_members_text);
    }

    /// The site still shows the whole post, so the draft starts from it.
    #[test]
    fn a_draft_opened_between_gating_the_post_and_publishing_it_says_so() {
        let (_t, p) = published_site(GATED, "For everyone.\nFor paying readers.");
        let first = open(&p, "posts/a.md");
        assert_eq!(first.draft.body, "For everyone.\nFor paying readers.", "seeded from what the site shows");
        assert!(first.may_hold_members_text, "first opened");
        assert!(open(&p, "posts/a.md").may_hold_members_text, "reopened");
    }

    #[test]
    fn a_draft_from_the_public_part_has_no_warning_after_that_part_is_edited() {
        let (tmp, p) = published_site(GATED, "For everyone.");
        open(&p, "posts/a.md");
        std::fs::write(tmp.path().join("posts/a.md"), GATED.replace("For everyone.", "For every reader.")).unwrap();
        publish(tmp.path(), "For every reader.");
        assert!(!open(&p, "posts/a.md").may_hold_members_text);
    }

    #[test]
    fn deleting_the_members_text_from_a_draft_clears_the_warning() {
        let (_t, p) = published_site(&GATED.replace("For everyone.\n<!--members-only-->\n", ""), "For paying readers.");
        let draft = open(&p, "posts/a.md").draft;
        let save = |preview: &str, body: &str| {
            tokio::runtime::Builder::new_current_thread().build().unwrap()
                .block_on(email_draft_save(p.clone(), "posts/a.md".into(), "Notes".into(), preview.into(), body.into(), vec![])).unwrap();
            open(&p, "posts/a.md").may_hold_members_text
        };
        assert!(save("Hello.", &draft.body), "still in the body");
        assert!(save(&draft.preview, "Hello."), "still in the preview");
        assert!(!save("Hello.", "Hello."));
    }

    /// The published text has the author's comments and suggested edits resolved.
    #[test]
    fn members_text_is_found_as_the_site_published_it() {
        let source = GATED.replace("For paying readers.", "For {++paying ++}readers.%% check %%");
        let (_t, p) = published_site(&source, "For everyone.\nFor paying readers.");
        assert!(open(&p, "posts/a.md").may_hold_members_text);
    }

    #[test]
    fn a_draft_started_from_the_public_part_has_no_warning_when_reopened() {
        let (_t, p) = published_site(GATED, "For everyone.");
        open(&p, "posts/a.md");
        assert!(!open(&p, "posts/a.md").may_hold_members_text);
    }

    #[test]
    fn seed_splits_frontmatter_of_every_article_shape_exactly_once() {
        let cases: [(&str, &[u8], &str); 6] = [
            ("yaml", b"---\ntitle: Hi\n---\n## Body\n", "## Body\n"),
            ("invalid yaml", b"---\ntitle: [unclosed\n---\n## Body\n", "## Body\n"),
            ("simplified dialect", b"title: Hi\ndate: 2026-01-01\n---\n## Body\n", "## Body\n"),
            ("crlf", b"---\r\ntitle: Hi\r\n---\r\n## Body\r\n", "## Body\n"),
            ("bom", b"\xEF\xBB\xBF---\ntitle: Hi\n---\n## Body\n", "## Body\n"),
            ("no frontmatter", b"## Body\n", "## Body\n"),
        ];
        for (name, article, want) in cases {
            let (_t, _p, d) = seed("posts/a.md", article);
            assert_eq!(d.body, want, "{name}");
        }
    }

    #[test]
    fn seed_keeps_a_horizontal_rule_and_a_leading_field_like_line_in_the_body() {
        // Only the FIRST block is frontmatter; a second `---` pair in the body is the author's.
        let (_t, _p, d) = seed("a.md", b"---\ntitle: Hi\n---\n---\nnote: moved\n---\nText\n");
        assert_eq!(d.body, "---\nnote: moved\n---\nText\n");
    }

    #[test]
    fn open_save_open_save_never_grows_the_draft() {
        let (_t, p, first) = seed("posts/a.md", b"---\ntitle: Hi\ndate: 2026-01-01\n---\n## Body\n");
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let mut body = first.body.clone();
        for _ in 0..3 {
            rt.block_on(email_draft_save(p.clone(), "posts/a.md".into(), "S".into(), "P".into(), body.clone(), vec![])).unwrap();
            let again = rt
                .block_on(email_draft_get_or_seed(p.clone(), "posts/a.md".into()))
                .unwrap().draft;
            assert_eq!(again.body, first.body);
            body = again.body;
        }
        let on_disk = std::fs::read_to_string(drafts_path_for_test(&p, "posts/a.md")).unwrap();
        assert_eq!(on_disk.matches("title: Hi").count(), 0, "{on_disk}");
    }

    fn drafts_path_for_test(p: &str, id: &str) -> std::path::PathBuf {
        moss_build::moss_paths::MossPaths::from_project_str(p)
            .data_dir().join("email").join("drafts").join(id)
    }

    #[test]
    fn a_stored_draft_with_stacked_frontmatter_loads_clean_and_stays_untouched_on_disk() {
        let (_t, p, _d) = seed("a.md", b"## Body\n");
        let dirty = "---\ndate: 2026-09-15\nuid: x\n---\n---\ndescription: d\nuid: x\n---\n## Body\n";
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(email_draft_save(p.clone(), "a.md".into(), "S".into(), "P".into(), dirty.into(), vec![])).unwrap();
        let before = std::fs::read_to_string(drafts_path_for_test(&p, "a.md")).unwrap();
        let loaded = rt
            .block_on(email_draft_get_or_seed(p.clone(), "a.md".into()))
            .unwrap().draft;
        assert_eq!(loaded.body, "## Body\n");
        assert_eq!(std::fs::read_to_string(drafts_path_for_test(&p, "a.md")).unwrap(), before);
    }

    #[test]
    fn a_two_block_body_renders_without_the_second_block() {
        let two = "---\ndate: 2026-03-02\nurl: meetup\nuid: c41f90d2\n---\n---\ndescription: Spring Meetup\ndate: 2026-03-02\nuid: c41f90d2\n---\n## Hello again\n\nBody.\n";
        for body in [two.to_string(), two.replace('\n', "\r\n"), format!("\u{feff}{two}")] {
            let (html, text) = render(&body);
            assert!(!html.contains("description:") && !html.contains("uid:"), "{html}");
            assert!(!text.contains("description:") && !text.contains("uid:"), "{text}");
            assert!(html.contains("Hello again") && html.contains("Body."));
        }
    }

    #[test]
    fn prose_that_looks_like_frontmatter_survives_the_send_render() {
        for (body, must_contain) in [
            ("Note: the event moved.\n\nBody here.\n", "Note: the event moved."),
            ("note: the event moved.\n---\nBody here.\n", "note: the event moved."),
            ("---\nA paragraph between two rules.\n---\nBody here.\n", "A paragraph between two rules."),
            ("---\n\nBody here.\n\n---\nMore.\n", "Body here."),
        ] {
            let (html, text) = render(body);
            assert!(html.contains(must_contain), "html lost {must_contain:?}: {html}");
            assert!(text.contains(must_contain), "text lost {must_contain:?}: {text}");
        }
    }
}
