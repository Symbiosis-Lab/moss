//! The single command table.
//!
//! `specta_builder()` is the ONE source of truth for moss's Tauri command set.
//! It is consumed for BOTH runtime routing and TypeScript-bindings generation:
//!
//!  * Runtime routing — `lib::run` calls `specta_builder().invoke_handler()`
//!    and composes it (on the command name) with a small `generate_handler!`
//!    fallback for the invoke-only commands that carry no specta binding
//!    (`e2e_window`, `e2e_panel`, `starter_snapshot_rect`). `Invoke` is not
//!    `Clone`, so the two handlers cannot be tried in sequence — the command
//!    name is inspected up front to pick one.
//!  * Bindings — `generate_typescript_bindings()` (`dev-tools` feature only)
//!    calls `specta_builder().export(...)`. Only that function pulls in
//!    `specta_typescript`, which is an optional dependency gated behind
//!    `dev-tools` — release builds carry neither the exporter code nor
//!    the crate.
//!
//! Ordering rules (load-bearing for `apps/desktop/app/bindings.ts` byte-identity):
//!  * COMMANDS are emitted in list order (an order-sensitive JS object
//!    literal). Never reorder the `collect_commands!` list.
//!  * TYPES (`.typ`) are emitted in `SpectaID` order (a `BTreeMap`), so the
//!    order of `.typ::<..>()` calls is NOT load-bearing — the two dev-only
//!    `tasks_dev` types are therefore appended in a `cfg`-gated tail rather
//!    than spliced mid-chain.

use tauri_specta::{collect_events, Builder};

// Bring the crate-root modules into scope so the command/type lists below read
// as they did in `lib.rs`. The three commands that `lib.rs` referenced by bare
// (imported) name — build_folder,
// build_with_directory_picker, stop_all_preview_servers —
// are instead written with their full `crate::` path below: `#[tauri::command]`
// generates per-command helper macros (`__cmd__*`, `__tauri_command_name_*`,
// `__specta__fn__*`) in the *defining* module, and those resolve for a sibling
// module only through a path-qualified reference, not a bare imported name.
#[cfg(any(debug_assertions, feature = "dev-tools"))]
use crate::tasks_dev;
use crate::{
    app_config, build, deploy, domain, editor, email, events, identity, log_report, publish_preflight,
    newsletter, onboarding, plugins, preview, project, scrape, stale_sources, startup, system,
    task_commands, tasks, updater,
};

/// The canonical command list. Written ONCE here; the dev-only
/// `tasks_dev::dev_simulate_panel_task` (whose module is
/// `#[cfg(any(debug_assertions, feature = "dev-tools"))]`) is spliced in at its
/// historical position from the caller's `$dev` tokens, so the release command
/// surface matches the old `invoke_handler!` gating while the debug-built
/// bindings still contain it.
///
/// `$dev` is captured as raw token-trees (not a `:path` fragment): a captured
/// `:path` becomes opaque and `collect_commands!`'s inner `$b:ident` matcher
/// rejects it, whereas raw tokens splice through transparently. The caller
/// therefore passes the command path *with its trailing comma* in debug builds.
///
/// `collect_commands` is named bare, so it resolves where the list is
/// expanded: tauri-specta's here, a size probe in `registry_tests.rs`.
macro_rules! command_list {
    ($($dev:tt)*) => {
        collect_commands![
            crate::build_shell::build_folder,
            preview::takeover::folder_engine,
            crate::system::commands::build_with_directory_picker,
            crate::system::commands::stop_all_preview_servers,
            crate::system::cadence::set_watch_cadence,
            startup::launcher_commands::launcher_pick_folder,
            startup::launcher_commands::launcher_open_recent_folder,
            startup::launcher_commands::launcher_list_sites,
            startup::launcher_commands::launcher_remove_site,
            startup::launcher_commands::launcher_reveal_site,
            startup::launcher_commands::launcher_classify_drop,
            startup::launcher_commands::launcher_open_drop,
            startup::launcher_commands::launcher_locate_site,
            startup::launcher_commands::launcher_new_site,
            startup::launcher_commands::launcher_pick_import_target,
            startup::launcher_commands::launcher_drag_address,
            startup::deep_link::take_pending_import,
            startup::launcher_commands::take_pending_starter_picker,
            startup::launcher_commands::launcher_take_pending_settings,
            startup::launcher_commands::show_launcher,
            startup::launcher_commands::open_app_settings,
            system::feedback_router::take_pending_toasts,
            system::feedback_router::toast_action,
            updater::line::update_line,
            startup::launcher_commands::about_section,
            system::feedback_router::preview_take_workspace_feedback,
            system::swipe_stream::preview_swipe_phase_stream,
            preview::commands::deploy_site,
            preview::commands::set_preview_requirement,
            editor::terms::resolve_term,
            plugins::syndicate::send_copies,
            plugins::syndicate::read_post_channels,
            plugins::syndicate::set_post_channel,
            plugins::syndicate::post_again,
            plugins::syndicate::skip_copy,
            plugins::syndicate::stop_copies,
            plugins::syndicate::adopt_copy,
            plugins::syndicate::remove_copy,
            plugins::syndicate::check_copies,
            plugins::plugin_install::get_syndicator_plugins,
            plugins::plugin_install::get_available_channels,
            plugins::plugin_install::get_channel_icon,
            system::stack_install::install_channel_stack,
            system::stack_install::ensure_onionpress_ready,
            system::stack_install::onionpress_stack_status,
            system::stack_install::onionpress_uninstall,
            system::stack_install::onionpress_name_suggest,
            system::stack_install::onionpress_name_check,
            system::stack_install::onionpress_name_register,
            system::stack_install::open_onion_url,
            system::stack_serving::get_publish_verdict,
            system::stack_serving::resume_publish_verification,
            system::nested_site_guard::wire::submit_threshold_decision,
            system::nested_site_guard::wire::acknowledge_threshold_prompt,
            plugins::plugin_config::list_site_files_with_sizes,
            plugins::plugin_install::install_plugin,
            plugins::plugin_install::uninstall_plugin,
            plugins::plugin_install::update_plugin,
            plugins::plugin_install::set_folder_trust,
            plugins::plugin_install::refresh_slot_content,
            plugins::plugin_install::connect_account,
            plugins::plugin_install::channel_account,
            plugins::plugin_install::sign_out_account,
            plugins::commands::publish_setup::check_publish_setup,
            plugins::commands::publish_setup::run_publish_setup_check,
            plugins::commands::secrets::set_plugin_secret,
            plugins::commands::secrets::clear_plugin_secret,
            plugins::commands::site_settings::read_plugin_site_settings,
            plugins::commands::site_settings::save_plugin_site_settings,
            plugins::commands::site_settings::add_plugin_site_entry,
            plugins::commands::site_settings::call_plugin_action,
            plugins::commands::site_secret::set_plugin_site_secret,
            plugins::commands::site_secret::plugin_site_secret_status,
            plugins::commands::credential_prompt::submit_credential_prompt,
            plugins::commands::credential_prompt::abandon_credential_prompts,
            plugins::plugin_config::get_bundled_plugin_icon,
            plugins::plugin_config::get_plugin_state,
            plugins::plugin_config::get_installed_plugin_configs,
            plugins::plugin_config::read_plugin_file,
            plugins::plugin_config::write_plugin_file,
            plugins::plugin_config::plugin_file_exists,
            plugins::plugin_config::read_project_file,
            plugins::plugin_config::read_site_file,
            plugins::plugin_runtime::fetch_url,
            plugins::plugin_runtime::http_post,
            plugins::plugin_runtime::http_post_multipart,
            plugins::plugin_runtime::html_to_markdown,
            plugins::plugin_runtime::http_get,
            plugins::plugin_config::list_project_files,
            plugins::plugin_config::list_project_tree,
            // `runtime::binary`, not the `plugin_runtime` re-export: `#[tauri::command]`
            // generates hidden `__cmd__*` items that a `pub use` does not carry. Same
            // position in the list — order is fixed.
            plugins::plugin_runtime::binary::download_tool,
            plugins::plugin_runtime::binary::resolve_git_path,
            plugins::plugin_runtime::get_plugin_cookie,
            plugins::plugin_runtime::set_plugin_cookie,
            plugins::plugin_runtime::clear_plugin_cookies,
            plugins::plugin_runtime::open_action_panel,
            plugins::plugin_runtime::browser::fill_browser_panel,
            plugins::plugin_runtime::open_system_browser,
            plugins::plugin_runtime::close_action_panel,
            plugins::plugin_runtime::browser_chrome_action,
            plugins::plugin_runtime::retry_browser_panel,
            plugins::plugin_runtime::drop_over_panel,
            plugins::plugin_runtime::close_signed_in_panel,
            plugins::plugin_runtime::action_panel_loading_painted,
            plugins::plugin_runtime::browser_panel_open,
            plugins::plugin_runtime::browser::chrome::browser_panel_chrome,
            plugins::plugin_runtime::probe_login_reachability,
            plugins::plugin_runtime::set_action_panel_html,
            plugins::plugin_runtime::get_divider_info,
            plugins::plugin_runtime::browser::divider::relay_divider_pointer,
            plugins::plugin_runtime::set_divider_position,
            plugins::plugin_runtime::update_action_panel_bump,
            plugins::plugin_runtime::set_action_panel_edge,
            plugins::plugin_runtime::set_panel_full_width,
            plugins::plugin_runtime::plugin_message,
            plugins::plugin_runtime::report_plugin_task_lifecycle_command,
            plugins::plugin_runtime::get_plugin_env_var,
            plugins::plugin_config::install_builtin_channel,
            plugins::plugin_config::uninstall_builtin_channel,
            plugins::plugin_config::is_builtin_channel_installed,
            domain::commands::search_domains,
            domain::commands::suggest_domains,
            domain::commands::suggest_domains_fast,
            domain::commands::suggest_domains_extended,
            domain::commands::get_user_domains,
            domain::commands::check_domain_availability,
            domain::commands::initiate_domain_purchase,
            domain::commands::complete_domain_purchase,
            domain::commands::verify_crypto_payment,
            domain::commands::configure_domain_dns,
            domain::commands::get_stored_payment_method,
            domain::commands::charge_saved_for_domain,
            domain::commands::get_payment_method_billing,
            domain::commands::get_stripe_publishable_key,
            domain::commands::is_stripe_configured,
            domain::commands::get_moss_seta_url,
            identity::commands::request_email_verification,
            identity::commands::check_email_verification,
            identity::commands::request_reverify,
            domain::commands::get_domain_status,
            domain::commands::get_dns_zone,
            domain::commands::ensure_domain_fully_ready_cmd,
            domain::setup_commands::deployment_setup_get_snapshot,
            domain::setup_commands::deployment_setup_recheck,
            domain::setup_commands::deployment_setup_dismiss,
            domain::commands::get_assignable_domains,
            domain::commands::assign_domain,
            domain::commands::get_domain_status_for_host,
            domain::commands::get_domain_view,
            domain::commands::resend_registrant_verification,
            domain::commands::get_deployment_status,
            domain::commands::save_domain_selection,
            domain::commands::get_hosting_environment,
            domain::commands::get_features_toggle,
            domain::commands::save_features_toggle,
            domain::commands::get_site_header,
            domain::commands::save_site_header,
            domain::commands::get_ai_settings,
            domain::commands::save_ai_settings,
            domain::connect::commands::probe_domain,
            domain::connect::commands::discover_dns_provider,
            domain::connect::commands::link_custom_domain,
            domain::connect::commands::get_domain_cdn,
            domain::connect::commands::get_domain_setup_link,
            domain::last_registrant::get_last_registrant,
            domain::last_registrant::save_last_registrant,
            identity::commands::generate_identity,
            identity::commands::get_identity,
            identity::commands::has_identity,
            identity::commands::export_identity,
            identity::commands::import_identity,
            identity::commands::link_email_to_identity,
            identity::commands::reconcile_identity_email_if_needed,
            project::open_hooks::run_project_open_hooks,
            deploy::push_site,
            deploy::setup_moss_host,
            deploy::check_site_id_available,
            deploy::get_deploy_config,
            deploy::check_subscription_status,
            deploy::get_deploy_targets,
            deploy::set_deploy_target,
            deploy::server::get_server_rows,
            deploy::server::save_server,
            deploy::server::save_server_address,
            deploy::server::check_server,
            deploy::server::connect_server,
            deploy::set_deployment_site_url,
            deploy::set_deployment_onion_name,
            deploy::get_published_site_url,
            deploy::check_remote_pictures,
            deploy::sync_analytics_events,
            domain::events_sync::read_analytics_events,
            domain::events_sync::read_analytics_visits,
            domain::events_sync::connect_analytics,
            domain::events_sync::analytics_plugin,
            crate::channels::comments::trigger_comment_sync,
            crate::channels::comments::get_comment_sync_state,
            // Legacy newsletter commands (get_subscriber_count,
            // get_subscriber_list, remove_subscriber, export_subscribers_csv)
            // dropped; only get_article_email_defaults survives. Mirror in the
            // invoke_handler! block above.
            newsletter::get_article_email_defaults,
            scrape::start_native_import_task,
            scrape::recognise_import_source,
            scrape::prepare_import_target,
            crate::vault::ghost_browser::start_ghost_import,
            crate::vault::ghost_browser::cancel_ghost_import,
            crate::vault::ghost_browser::pending_import_members,
            crate::vault::ghost_browser::add_import_members,
            crate::vault::ghost_browser::discard_import_members,
            app_config::get_app_config,
            app_config::set_app_config,
            app_config::set_send_reports,
            app_config::may_send_reports,
            app_config::get_terminal_path,
            app_config::set_terminal_path,
            app_config::set_app_locale,
            app_config::set_shell_theme,
            log_report::send_logs,
            editor::commands::get_schema,
            editor::commands::open_editor,
            editor::panel::close_editor_panel,
            editor::commands::open_email_composer,
            editor::commands::get_project_path,
            editor::commands::reveal_entry,
            editor::commands::copy_files_to_project,
            editor::engine_host::engine_invoke,
            editor::attachments::get_attachment_folder_setting,
            editor::attachments::save_attachment_folder_setting,
            editor::attachments::attachment_folder_dialog_start,
            email::commands::email_list_subscribers,
            email::commands::email_subscribers_cache_age,
            email::commands::email_list_forms,
            email::commands::email_form_responses,
            crate::vault::request_forms::request_forms,
            crate::vault::request_forms::request_form_entries,
            email::commands::email_retry_delivery,
            email::commands::email_sync_subscribers,
            email::commands::email_add_subscriber,
            email::commands::email_remove_subscriber,
            email::commands::email_set_subscriber_scope,
            email::commands::email_import_subscribers,
            email::commands::email_get_send_record,
            email::commands::email_article_lamp,
            email::commands::email_send_article,
            email::commands::email_send_test,
            email::commands::email_draft_get_or_seed,
            email::commands::email_draft_save,
            email::commands::email_preview_render,
            email::commands::email_draft_delete,
            email::commands::email_send_draft,
            email::commands::email_send_progress,
            email::commands::email_get_send_mode,
            email::commands::email_set_send_mode,
            email::commands::email_get_reply_to,
            email::commands::email_set_reply_to,
            email::commands::email_site_langs,
            email::newsletter::newsletter_status,
            email::newsletter::newsletter_set_service,
            email::newsletter::newsletter_connect,
            email::newsletter::newsletter_pick_sender,
            email::newsletter::newsletter_disconnect,
            task_commands::cancel_task,
            task_commands::task_resend,
            task_commands::task_recheck,
            // dev-only row spliced here (present only in debug / dev-tools builds):
            $($dev)*
            onboarding::onboarding_start_writing,
            onboarding::open_plugins_view,
            onboarding::return_to_editor,
            crate::channels::comments::hide_comment,
            crate::channels::comments::unhide_comment,
            crate::channels::comments::spam_comment,
            crate::channels::comments::undo_spam_comment,
            deploy::get_publish_change_set,
            deploy::ready_to_publish_folder,
            publish_preflight::get_pending_removals,
            publish_preflight::accept_removed_addresses,
            publish_preflight::add_redirect,
            stale_sources::list_stale_sources,
            onboarding::starters::starter_list,
            onboarding::starters::starter_states,
            onboarding::starters::starter_want,
            onboarding::starters::starter_retry,
            onboarding::starters::starter_preview,
            onboarding::starters::starter_preview_failed,
            onboarding::starters::starter_preview_stop,
            onboarding::starters::starter_apply,
            plugins::plugin_install::carried::get_folder_trust,
            log_report::paint::report_paint,
        ]
    };
}

/// The single command table, consumed for both runtime routing and bindings.
pub fn specta_builder() -> Builder<tauri::Wry> {
    use tauri_specta::collect_commands;
    #[cfg(any(debug_assertions, feature = "dev-tools"))]
    let commands = command_list!(tasks_dev::dev_simulate_panel_task,);
    #[cfg(not(any(debug_assertions, feature = "dev-tools")))]
    let commands = command_list!();

    let builder = Builder::<tauri::Wry>::new()
        .commands(commands)
        .events(collect_events![events::DividerPointer])
        // Email event payloads — emitted via `app.emit("email_op_rejected", ...)`
        // and similar in `email::commands`. Force into bindings so the UI can
        // type-check the `listen` handlers without hand-typing the structs.
        .typ::<email::types::RejectedOp>()
        .typ::<email::types::PartialResult>()
        .typ::<email::types::SyncResult>()
        .typ::<email::types::OutboxOp>()
        .typ::<email::types::ImportMode>()
        .typ::<crate::types::events::ProgressUpdate>()
        .typ::<crate::types::events::FileChangeEvent>()
        .typ::<crate::types::content::FileInfo>()
        .typ::<crate::types::content::ProjectStructure>()
        .typ::<moss_build::config::deployment::DeploymentConfig>()
        .typ::<crate::types::content::MossConfig>()
        .typ::<crate::types::content::SiteResult>()
        .typ::<crate::build::types::ParsedDocument>()
        .typ::<plugins::types::PluginProgressEvent>()
        // PanelTask foundational enums. Plugin-side TS callers need these to
        // construct PluginTaskSignal payloads.
        .typ::<plugins::types::PluginHook>()
        .typ::<plugins::types::TriggerContext>()
        // PanelTask primitive. Renderers consume
        // these via the typed event bus; bundling them here keeps the
        // bindings.ts surface in sync with the Rust source of truth.
        .typ::<tasks::TaskState>()
        .typ::<tasks::TaskScope>()
        .typ::<tasks::TaskTone>()
        .typ::<tasks::TaskKind>()
        .typ::<tasks::WindowId>()
        .typ::<tasks::PanelTaskWire>()
        // Plugin-side PanelTask lifecycle payload.
        // The TS `startTask()` API encodes lifecycle calls as this enum;
        // bundling the type into bindings keeps the wire shape pinned.
        .typ::<plugins::runtime::PluginTaskLifecycle>()
        .typ::<plugins::runtime::window::ActionPanelOpened>()
        .typ::<system::utils::ToastAction>()
        .typ::<system::utils::ToastPayload>()
        .typ::<plugins::commands::PluginInfo>()
        .typ::<plugins::commands::BinaryExecutionResult>()
        .typ::<plugins::project_files::SiteFileInfo>()
        .typ::<system::window::ExtractedCookie>()
        .typ::<plugins::DeployResult>()
        .typ::<plugins::Toast>()
        .typ::<plugins::ToastOutcome>()
        .typ::<domain::types::DomainSearchResult>()
        .typ::<domain::types::OwnedDomain>()
        .typ::<domain::types::PaymentIntent>()
        .typ::<domain::types::DomainPurchaseResult>()
        .typ::<domain::types::StoredPaymentMethod>()
        .typ::<domain::types::DomainDeploymentConfig>()
        .typ::<domain::types::DeploymentStatus>()
        .typ::<domain::types::ConfigureResult>()
        .typ::<domain::last_registrant::LastRegistrant>()
        .typ::<plugins::types::DnsTarget>()
        .typ::<identity::commands::PublicIdentity>()
        .typ::<identity::commands::ReconcileState>()
        .typ::<identity::commands::ReconcileOutcome>()
        .typ::<project::open_hooks::HookOutcome>()
        .typ::<project::open_hooks::ProjectOpenReport>()
        .typ::<scrape::ScrapeProgress>()
        .typ::<scrape::ScrapeResult>()
        .typ::<editor::commands::CopiedFile>()
        .typ::<editor::commands::CopyReport>()
        .typ::<editor::commands::SkippedImport>()
        .typ::<editor::commands::ImportSkipReason>()
        .typ::<app_config::AppConfig>()
        .typ::<app_config::AutoUpdatePreference>()
        .typ::<deploy::progress::DeployProgress>()
        .typ::<deploy::progress::DeployStage>()
        .typ::<events::MossEvent>();

    // Dev-only PanelTask simulation types. Their module is cfg-gated, so they
    // are appended only in debug / dev-tools builds. Type emission order is
    // SpectaID-sorted, so appending here is byte-identical to the historical
    // mid-chain position.
    #[cfg(any(debug_assertions, feature = "dev-tools"))]
    let builder = builder
        .typ::<tasks_dev::SimulatedStep>()
        .typ::<tasks_dev::DevSimulateArgs>();

    builder
}

// ─── Bindings export ─────────────────────────────────────────────────────────
// Lives beside the command table it reads: `generate_typescript_bindings`
// exports `specta_builder()` above, so the two move together by definition.

/// Regenerate TypeScript bindings (`dev-tools` builds only — the feature is
/// what makes the optional `specta_typescript` dependency available).
///
/// Called from `main()` before starting the Tauri runtime (`tauri dev` enables
/// `dev-tools`, see apps/desktop/scripts/dev.cjs), and from the `generate-artifacts` binary
/// for CI drift checks. Returns the absolute path of the written file on
/// success so CLI callers can echo it.
#[cfg(feature = "dev-tools")]
pub fn generate_typescript_bindings() -> Result<std::path::PathBuf, String> {
    log::debug!("Generating TypeScript bindings...");

    // The command table and full type surface live in
    // `registry::specta_builder()` — the same builder used for runtime routing.
    // Only the export step (which pulls in `specta_typescript`) stays gated to
    // dev-tools builds here, keeping the exporter out of the release code path.
    let builder = crate::registry::specta_builder();

    let bindings_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("apps/desktop/app/bindings.ts");
    let config = specta_typescript::Typescript::default().bigint(specta_typescript::BigIntExportBehavior::Number);
    builder
        .export(config, &bindings_path)
        .map_err(|e| format!("Failed to export TypeScript bindings: {}", e))?;
    reroute_bindings_imports(&bindings_path)?;
    log::debug!("TypeScript bindings exported to {}", bindings_path.display());
    Ok(bindings_path)
}

/// Rewrite the tauri-specta import block in `bindings.ts` so the runtime
/// `invoke`/`Channel` come from `./platform/invoke` and the event API from
/// `./platform/listen`, instead of `@tauri-apps/api/core` / `.../event` (so
/// a browser-hostable frontend flows all Tauri access through ONE indirection;
/// desktop stays a passthrough). tauri-specta hardcodes these imports in its
/// exporter and offers no header hook, so this is a deterministic post-process.
///
/// **This lives here, inside `generate_typescript_bindings`, rather than in the
/// `generate-artifacts` dev-bin, because the export has more than one caller** —
/// `main()` on debug startup as well as the dev-bin — and only the dev-bin used
/// to reroute. Debug startup silently rewrote the file with raw `@tauri-apps/*`
/// imports, so `npm run dev` reverted the seam in a CI-gated generated file and
/// left the browser carrier importing a Tauri-only surface. Rerouting at the
/// single point of export makes every caller produce identical bytes.
///
/// Only the two runtime import sources change; the `type WebviewWindow` import
/// stays on `@tauri-apps/*` (type-only, erased at build).
#[cfg(feature = "dev-tools")]
fn reroute_bindings_imports(path: &std::path::Path) -> Result<(), String> {
    const TAURI_CORE_IMPORT: &str = "import {\n\tinvoke as TAURI_INVOKE,\n\tChannel as TAURI_CHANNEL,\n} from \"@tauri-apps/api/core\";";
    const SEAM_CORE_IMPORT: &str = "import {\n\tinvoke as TAURI_INVOKE,\n\tChannel as TAURI_CHANNEL,\n} from \"./platform/invoke\";";
    const TAURI_EVENT_IMPORT: &str = "import * as TAURI_API_EVENT from \"@tauri-apps/api/event\";";
    const SEAM_EVENT_IMPORT: &str = "import * as TAURI_API_EVENT from \"./platform/listen\";";

    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("reading {} for reroute: {e}", path.display()))?;

    if !src.contains(TAURI_CORE_IMPORT) || !src.contains(TAURI_EVENT_IMPORT) {
        return Err(format!(
            "reroute: could not find the expected tauri-specta import block in {}. \
             tauri-specta's emitted header changed — update the constants in \
             reroute_bindings_imports (crates/moss-desktop/src/lib.rs).",
            path.display()
        ));
    }

    let rerouted = src
        .replace(TAURI_CORE_IMPORT, SEAM_CORE_IMPORT)
        .replace(TAURI_EVENT_IMPORT, SEAM_EVENT_IMPORT);
    std::fs::write(path, rerouted)
        .map_err(|e| format!("writing rerouted {}: {e}", path.display()))
}

#[cfg(all(test, any(debug_assertions, feature = "dev-tools")))]
#[path = "registry_tests.rs"]
mod tests;
