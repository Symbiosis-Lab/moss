//! What the starter cache reaches outside itself, so a test can stand in for
//! each: the wired [`Env`], the registry as last verified, how a download is
//! fetched, and what the registry rules out ([`resolve`], [`Failure`]).

use std::path::{Path, PathBuf};
use std::time::Duration;

use moss_build::plugins::install::registry_client::cache::{CachedRegistry, RevocationVerdict};
use moss_build::plugins::install::registry_client::index::StarterEntry;
use moss_build::types::events::{StarterFailure, StarterStateRow};

use super::{MAX_EXPANDED_BYTES, POSTER_WAIT};

/// Fetch `url` into `dest`, verifying the sha256 and reporting progress: in
/// the app, `large_download::fetch_verified`.
pub(super) type FetchFn = dyn Fn(&str, &Path, &str, &moss_build::system::large_download::ProgressFn<'_>) -> Result<(), FetchError>
    + Send
    + Sync;

/// Why a fetch failed. The card tells them apart: wrong bytes are "Couldn't
/// load the preview", missing ones "Preview needs a connection".
#[derive(Debug)]
pub(crate) enum FetchError {
    /// The whole download arrived and did not match the published sha256.
    Mismatch,
    /// It did not arrive: the network, the server, or the disk under the `.part`.
    Transport(String),
}

impl FetchError {
    /// `fetch_verified` answers a `String`; its one hash failure ends its
    /// message with "sha256 mismatch". Read here, at the one place that calls
    /// it, so nothing else depends on its wording.
    pub(super) fn from_fetch_verified(e: String) -> Self {
        if e.ends_with("sha256 mismatch") { FetchError::Mismatch } else { FetchError::Transport(e) }
    }
}
/// The app's [`FetchFn`]: `fetch_verified`, with its one hash failure told apart.
pub(super) fn fetch_over_network(
    url: &str,
    dest: &Path,
    sha: &str,
    progress: &moss_build::system::large_download::ProgressFn<'_>,
) -> Result<(), FetchError> {
    moss_build::system::large_download::fetch_verified(url, dest, sha, "starter", Some(progress))
        .map_err(FetchError::from_fetch_verified)
}

/// How much space is free on the volume holding a path.
pub(super) type FreeSpaceFn = dyn Fn(&Path) -> Option<u64> + Send + Sync;

/// What the cache reaches outside itself, so a test can stand in for each.
pub(crate) struct Env {
    /// `<OS cache dir>/starters`.
    pub(crate) root: PathBuf,
    /// This moss: a starter whose `min_moss_version` is above it is listed
    /// but never fetched ([`listed`]).
    pub(crate) app_version: semver::Version,
    pub(crate) emit: Box<dyn Fn(StarterStateRow) + Send + Sync>,
    /// The last verified registry index and kill list.
    pub(crate) registry: Box<dyn Fn() -> CachedRegistry + Send + Sync>,
    /// Re-fetch the registry and publish it, blocking.
    pub(crate) refresh: Box<dyn Fn() + Send + Sync>,
    pub(crate) fetch: Box<FetchFn>,
    pub(crate) free_space: Box<FreeSpaceFn>,
    /// The most bytes one archive may unpack to: [`MAX_EXPANDED_BYTES`].
    pub(crate) max_expanded: u64,
    /// How long a list waits for posters it is fetching ([`POSTER_WAIT`]).
    pub(crate) poster_wait: Duration,
}

impl Env {
    pub(super) fn for_app(app: &tauri::AppHandle) -> Self {
        use tauri::Manager;
        let root = app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir().join("moss")).join("starters");
        let app_version = semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("crate version is semver");
        let app = app.clone();
        Env {
            root,
            app_version,
            emit: Box::new(move |row| {
                crate::events::emit_moss_event_all(&app, crate::events::MossEvent::StarterState(row))
            }),
            registry: Box::new(registry_snapshot),
            refresh: Box::new(|| {
                use moss_build::plugins::install::registry_client::{enforce, fetch};
                if let Some(dir) = crate::infra::app_config::app_data_dir_early() {
                    enforce::publish(fetch::refresh(&dir).cache);
                }
            }),
            fetch: Box::new(fetch_over_network),
            free_space: Box::new(|path| fs2::available_space(path).ok()),
            max_expanded: MAX_EXPANDED_BYTES,
            poster_wait: POSTER_WAIT,
        }
    }
}

/// The registry as last verified, offline included: the same cache the plugin
/// catalog reads, re-validated on the way off disk.
///
/// A debug build reads the index from `MOSS_STARTER_INDEX` (a local
/// `index.json`) instead when it is set. A per-worktree build never refreshes
/// the registry cache (`registry_refresh_allowed`), and the live index has no
/// starters until the registry publishes them, so development needs a door
/// that does not write the user's cache or its serial floor.
fn registry_snapshot() -> CachedRegistry {
    use moss_build::plugins::install::registry_client::cache;
    #[allow(unused_mut)]
    let mut cached = crate::infra::app_config::app_data_dir_early().map(|d| cache::load(&d)).unwrap_or_default();
    #[cfg(debug_assertions)]
    if let Ok(path) = std::env::var("MOSS_STARTER_INDEX") {
        use moss_build::plugins::install::registry_client::index::accept_index;
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|raw| accept_index(&raw, 0).map_err(|e| e.to_string())) {
            Ok(index) => cached.index = Some(index),
            Err(e) => log::warn!("MOSS_STARTER_INDEX {path:?} is unusable: {e}"),
        }
    }
    cached
}

/// Why a starter cannot be fetched, and whether a later show of interest may
/// try again on its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Failure {
    pub(super) reason: StarterFailure,
    pub(super) retry: bool,
}

impl Failure {
    pub(super) const fn retryable(reason: StarterFailure) -> Self {
        Failure { reason, retry: true }
    }
    /// The kill list withdrew it: no amount of interest fetches it.
    pub(super) const REVOKED: Failure = Failure { reason: StarterFailure::Other, retry: false };
}

/// The index entry to fetch `id` from, unless the registry rules it out. No
/// index at all is the first-run offline state, so it reads as a connection
/// failure; an entry the kill list covers, or that it cannot currently read,
/// is never fetched.
pub(super) fn resolve(registry: &CachedRegistry, id: &str) -> Result<StarterEntry, Failure> {
    let index = registry.index.as_ref().ok_or(Failure::retryable(StarterFailure::Connection))?;
    let entry = index
        .starters()
        .into_iter()
        .find(|e| e.id == id)
        .ok_or(Failure::retryable(StarterFailure::Other))?;
    match registry.revocation_for(id, &entry.version) {
        RevocationVerdict::NotRevoked => Ok(entry),
        RevocationVerdict::Revoked(_) | RevocationVerdict::Unknown => Err(Failure::REVOKED),
    }
}

/// `<root>/<id>/<sha>`, refusing a hash that is not one (the index names this
/// directory, and it is created and deleted).
pub(super) fn sha_dir(root: &Path, id: &str, sha: &str) -> Result<PathBuf, Failure> {
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::retryable(StarterFailure::Verify));
    }
    Ok(root.join(id).join(sha.to_ascii_lowercase()))
}

/// The starters the index lists, in card order (`order`, then id), each with
/// the moss version it needs when `app_version` is below its floor. An entry
/// whose floor is not semver is dropped: nothing can say whether it opens.
pub(super) fn listed(registry: &CachedRegistry, app_version: &semver::Version) -> Vec<(StarterEntry, Option<String>)> {
    let mut found: Vec<(StarterEntry, Option<String>)> = registry
        .index
        .iter()
        .flat_map(|index| index.starters())
        .filter_map(|entry| {
            let Some(floor) = entry.min_moss_version.clone() else { return Some((entry, None)) };
            match moss_build::system::floor_met(&floor, &app_version.to_string()) {
                Some(met) => Some((entry, (!met).then_some(floor))),
                None => {
                    log::warn!("starter {:?} skipped: min_moss_version {floor:?} is not semver", entry.id);
                    None
                }
            }
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    found
}

/// Which theme a poster is drawn for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scheme {
    Light,
    Dark,
}

impl Scheme {
    pub(super) const ALL: [Scheme; 2] = [Scheme::Light, Scheme::Dark];

    /// The name in `moss-starter://<id>/posters/<name>`.
    pub(super) fn file(self) -> &'static str {
        match self {
            Scheme::Light => "home-light.jpg",
            Scheme::Dark => "home-dark.jpg",
        }
    }

    pub(super) fn from_file(name: &str) -> Option<Scheme> {
        Scheme::ALL.into_iter().find(|s| s.file() == name)
    }

    /// The poster's URL and sha256 in the index, when it lists one.
    pub(super) fn source(self, entry: &StarterEntry) -> Option<(&str, &str)> {
        let (url, sha) = match self {
            Scheme::Light => (&entry.poster_light_url, &entry.poster_light_sha256),
            Scheme::Dark => (&entry.poster_dark_url, &entry.poster_dark_sha256),
        };
        Some((url.as_deref()?, sha.as_deref()?))
    }
}

/// Where `entry`'s poster for `scheme` is (or will be) cached: a directory
/// named by the poster's own sha256, so the file in it is the one the index
/// promised (it is placed only after the hash is checked).
pub(super) fn poster_path(root: &Path, entry: &StarterEntry, scheme: Scheme) -> Option<PathBuf> {
    let (_, sha) = scheme.source(entry)?;
    Some(sha_dir(root, &entry.id, sha).ok()?.join("poster.jpg"))
}
