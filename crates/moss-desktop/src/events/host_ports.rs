//! The app side of the pipeline's host seam.
//!
//! [`crate::build::HostPorts`] is what the conductor consumes; this module is
//! where the desktop shell (or its absence) answers it. Everything an
//! `AppHandle` lookups the pipeline needs are resolved HERE, once, at
//! the entry point — managed-state lookups captured inside closures so nothing
//! downstream holds a `tauri::State` across an await.

use super::{
    scan_event_emitter, tier2_reporter, AppAnnouncer, TauriSpawner,
};

/// Resolve every host capability the pipeline needs, ONCE, at the entry point.
///
/// With a handle it captures the managed-state lookups inside closures.
/// Without one it is [`HostPorts::headless`](crate::build::HostPorts::headless),
/// the crate's own answer shared with moss-cli, plus the two things the app
/// binary's headless build does differently: its store runs the `.moss`
/// migrations on disk, and an in-process build with no shell
/// (`build_sync(_, true)` in tests) can still be asked for a server.
pub fn host_ports(app: Option<&tauri::AppHandle>, folder_path: &str) -> crate::build::HostPorts {
    use tauri::Manager;

    let Some(app) = app else {
        let mut ports = crate::build::HostPorts::headless(
            folder_path,
            std::sync::Arc::new(AppStore { app: None }),
        );
        // The serve closure for an in-process build with no shell. The CLI
        // serve paths never reach it — the headless driver
        // (`ops::run_headless_build`) installs its own and holds the server's
        // shutdown sender for ctrl-C. What does reach it is
        // `build_sync(_, true)` in tests, which has no shutdown moment of its
        // own, so the sender is kept alive for the life of the process:
        // dropping it would put the server into graceful shutdown. `assets` is
        // the registry this same build fills, so the server answers for a
        // variant that is still encoding instead of 404ing it.
        let assets = ports.services.assets.clone();
        ports.launch_server = Some(std::sync::Arc::new(move |moss_dir, cell| {
            let assets = assets.clone();
            Box::pin(async move {
                // Not a `--watch` caller — this is an in-process test build
                // with no shutdown moment of its own (see the `forget` just
                // below) — so it never stands by for an existing owner, and
                // nothing else in this process waits on a yield notification.
                let (port, _, shutdown_tx) = moss_build::ops::serve::start_server_headless(
                    &moss_dir,
                    cell,
                    assets,
                    moss_build::ops::serve::HeadlessServe::default(),
                )
                .await?;
                std::mem::forget(shutdown_tx);
                Ok(port)
            })
        }));
        return ports;
    };

    let services = build_services_from_app(app, folder_path);
    let launch_server = {
        let app = app.clone();
        std::sync::Arc::new(
            move |moss_dir: String,
                  _cell: Option<moss_build::moss_paths::ServedCell>|
                  -> crate::build::ServerFuture {
                let app = app.clone();
                // The GUI arm reuses/re-keys the app's server and reads the
                // serve-dir cell from managed state, so the build's cell is
                // ignored here: when `SiteDirectoryState` is registered it is
                // the same Arc as `site_dir` below.
                Box::pin(async move {
                    crate::preview::server::start_preview_server(&moss_dir, &app).await
                })
            },
        )
    };

    crate::build::HostPorts {
        // Every caller with an app is the live shell, which manages the
        // dedup cache at startup (lib.rs), so `state()` cannot panic here.
        shell: Some(crate::build::ShellPorts {
            metadata_dedup: (*app
                .state::<std::sync::Arc<crate::build::cache::Singleflight<crate::types::content::MediaMetadata>>>())
            .clone(),
            scan_events: scan_event_emitter(app.clone()),
        }),
        site_dir: app
            .try_state::<crate::types::runtime::SiteDirectoryState>()
            .map(|s| s.current_dir.clone()),
        events: tier2_reporter(Some(app)),
        announcer: std::sync::Arc::new(AppAnnouncer::new(app.clone())),
        // One process, one runtime: the GUI process runs `tauri::async_runtime`
        // and the spawner must land work on it.
        spawner: std::sync::Arc::new(TauriSpawner),
        store: std::sync::Arc::new(AppStore { app: Some(app.clone()) }),
        // The manager cache every command shares.
        plugins: crate::plugins::tauri_app_host::managers(app),
        launch_server: Some(launch_server),
        services,
    }
}

/// The app side of [`crate::build::HostStore`] — the host's own bookkeeping and
/// the two user-owned files only the host may write.
///
/// One type covers both arms: `app: None` is the headless build, whose
/// migrations run on disk exactly as the app's do (it always did, pre-port) —
/// the one answer that separates this binary's headless host from moss-cli's.
struct AppStore {
    app: Option<tauri::AppHandle>,
}

impl crate::build::HostStore for AppStore {
    fn is_pinned(&self, generation: &str) -> bool {
        use tauri::Manager;
        self.app
            .as_ref()
            .and_then(|a| a.try_state::<crate::state::AppState>())
            .map(|st| st.is_generation_pinned(generation))
            .unwrap_or(false)
    }

    /// Never writes `config.toml`: the build reads it migrated in memory (and
    /// a home page's `analytics:` front matter as a fallback), and the file is
    /// saved only by an edit its author asked for.
    ///
    /// The email rename ran only from the `build_folder` command, so
    /// `moss build` skipped it — being a port rather than a call
    /// inside one caller is what keeps the two arms from drifting apart again.
    fn run_vault_migrations(&self, root: &crate::vault::paths::VaultRoot) {
        if let Err(e) = crate::infra::email_paths_migration::migrate_legacy_paths(root.path()) {
            log::warn!(target: "config", "email: legacy-path migration failed: {}", e);
        }
    }
}

    /// Construct [`BuildServices`](crate::types::services::BuildServices) from a
    /// running Tauri app — extracts `Arc<T>` from managed state. Carved out of
    /// `types/services.rs`: the struct lives in `moss-build`,
    /// the one constructor that reads Tauri managed state lives here.
    ///
    /// This is the primary constructor for GUI and CLI modes where Tauri is running.
    /// Each field clones the `Arc` out of Tauri's managed state so the build pipeline
    /// can outlive any individual Tauri command scope.
    ///
    /// `folder_path` identifies the folder being built so the right `FolderSession`
    /// is attached. If no session is registered for that path (e.g. early in the
    /// startup race), `session` is None and UiBound counter ops are no-ops.
    pub(crate) fn build_services_from_app(
        app: &tauri::AppHandle,
        folder_path: &str,
    ) -> crate::types::services::BuildServices {
        use crate::types::assets::AssetRegistry;
        use crate::types::content::MediaMetadata;
        use crate::types::runtime::{
            ChildProcessRegistry, ImageConversionState, NotebookConversionState,
            VideoConversionState,
        };
        use tauri::Manager;

        let session = crate::system::folder_session::registry().get(folder_path);

        let cancellation = app
            .try_state::<std::sync::Arc<VideoConversionState>>()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| std::sync::Arc::new(VideoConversionState::default()));

        let image_cancellation = app
            .try_state::<std::sync::Arc<ImageConversionState>>()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| std::sync::Arc::new(ImageConversionState::default()));

        let notebook_cancellation = app
            .try_state::<std::sync::Arc<NotebookConversionState>>()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| std::sync::Arc::new(NotebookConversionState::default()));

        let processes = app
            .try_state::<std::sync::Arc<ChildProcessRegistry>>()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| std::sync::Arc::new(ChildProcessRegistry::new()));

        let assets = app
            .try_state::<std::sync::Arc<AssetRegistry>>()
            .map(|s| (*s).clone());

        let in_flight_videos = app
            .try_state::<std::sync::Arc<crate::build::cache::Singleflight<crate::build::media::video::VideoConversionOutcome>>>()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| std::sync::Arc::new(crate::build::cache::Singleflight::new()));

        let in_flight_images = app
            .try_state::<std::sync::Arc<crate::build::cache::Singleflight<Option<crate::build::media::image::ImageConversionOutcome>>>>()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| std::sync::Arc::new(crate::build::cache::Singleflight::new()));

        let in_flight_metadata = app
            .try_state::<std::sync::Arc<crate::build::cache::Singleflight<MediaMetadata>>>()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| std::sync::Arc::new(crate::build::cache::Singleflight::new()));

        // The Job registry: a separate channel from `reporter`. Cloned
        // out of Tauri state so the media workers can spawn child Jobs + drive
        // the Build receipt. `build_parent` starts empty — the parent Build Job
        // is minted LAZILY by the first media worker that does real work, so a
        // content-only rebuild mints zero Jobs.
        let task_registry = app
            .try_state::<std::sync::Arc<crate::tasks::TaskRegistry>>()
            .map(|s| (*s).clone());

        crate::types::services::BuildServices {
            session,
            cancellation,
            image_cancellation,
            notebook_cancellation,
            processes,
            reporter: crate::events::tier2_reporter(Some(app)),
            spawner: Some(std::sync::Arc::new(crate::events::TauriSpawner)),
            assets,
            in_flight_videos,
            in_flight_images,
            in_flight_metadata,
            skipped_symlinks: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0)),
            videos_converted: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0)),
            task_registry,
            build_parent: std::sync::Arc::new(std::sync::Mutex::new(None)),
            page_count: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            // Both filled by `run_pipeline`, which is the one place that knows.
            deploy_video_max_size_mb: None,
            plugins_skipped: false,
        }
    }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::HostStore;

    /// Opening a site must not save a migrated config or leave a backup: one
    /// build by a newer app on a synced folder would otherwise lock
    /// another machine's released moss out of publishing. Ablated by calling
    /// `config_migrations::persist_migration` or the old front-matter
    /// analytics copy from `run_vault_migrations`.
    #[test]
    fn build_entry_leaves_an_older_config_byte_identical() {
        for original in ["schema_version = 6\n\n[site]\ntitle = \"Example\"\n", "schema_version = 4\n", "schema_version = 6\nmin_moss_version = \"0.1.0\"\n"] {
            let dir = tempfile::tempdir().unwrap();
            let moss = dir.path().join(".moss");
            std::fs::create_dir_all(&moss).unwrap();
            std::fs::write(moss.join("config.toml"), original).unwrap();
            std::fs::write(moss.join(".gitignore"), "data/\ndeploy/\n").unwrap();
            std::fs::write(dir.path().join("index.md"), "---\ntitle: Home\nanalytics: https://example.goatcounter.com/count\n---\n").unwrap();

            let root = crate::vault::paths::VaultRoot::resolve(dir.path().to_str().unwrap());
            AppStore { app: None }.run_vault_migrations(&root);

            assert_eq!(std::fs::read_to_string(moss.join("config.toml")).unwrap(), original);
            assert_eq!(std::fs::read_to_string(moss.join(".gitignore")).unwrap(), "data/\ndeploy/\n");
            let names: Vec<String> = std::fs::read_dir(&moss)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert!(names.iter().all(|n| !n.contains(".bak-v")), "no backup: {names:?}");
        }
    }
}
