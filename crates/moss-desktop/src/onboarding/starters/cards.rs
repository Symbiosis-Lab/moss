//! The picker's cards and their posters: what the registry index lists, the
//! posters fetched for it into the starters cache, and the `moss-starter://`
//! scheme that serves them from there.

use std::path::PathBuf;
use std::time::Instant;

use moss_build::plugins::install::registry_client::index::StarterEntry;
use serde::{Deserialize, Serialize};
use specta::Type;

use super::env::{listed, poster_path, resolve, Scheme};
use super::{lock, Archive, StarterCache};

/// One card in the picker.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct StarterRow {
    pub id: String,
    pub name: String,
    pub line: String,
    pub credit: String,
    pub available: bool,
    /// `moss-starter://<id>/posters/home-{light,dark}.jpg`, present only when
    /// the verified poster is in the cache (`StarterCache::list` stats it).
    pub poster_light: Option<String>,
    pub poster_dark: Option<String>,
    /// A full site made with this starter, opened in the browser from its
    /// card. Only an `https://` URL from the index; absent otherwise.
    pub demo_url: Option<String>,
}

/// The HTTP response for one poster request. `Access-Control-Allow-Origin: *`
/// is what lets the picker page (`http://localhost:<port>`, a different
/// origin from `moss-starter://`) load a poster with `crossOrigin =
/// "anonymous"` and draw it into a canvas without tainting it — a tainted
/// canvas makes WebGL's texImage2D throw a SecurityError, which broke every
/// wash leg to a starter whose print was its poster.
pub(super) fn poster_response(r: moss_build::editor::source_asset::SourceAssetResponse) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(r.status)
        .header("Content-Type", &r.content_type)
        .header("Cache-Control", "no-cache")
        .header("Access-Control-Allow-Origin", "*")
        .body(r.body)
        .unwrap()
}

/// Serve `moss-starter://<id>/posters/home-{light,dark}.jpg` from the cache:
/// only a poster that was fetched and checked against the index
/// ([`StarterCache::poster_file`]), through the same scoped-serving core the
/// editor's `moss-source://` mount uses.
pub(super) fn register_poster_scheme<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.register_asynchronous_uri_scheme_protocol("moss-starter", |ctx, request, responder| {
        use tauri::Manager;
        let app = ctx.app_handle().clone();
        let uri = request.uri();
        let id = uri.host().unwrap_or("").to_string();
        let request_path = percent_encoding::percent_decode_str(uri.path()).decode_utf8_lossy().into_owned();
        tauri::async_runtime::spawn(async move {
            use moss_build::editor::source_asset::{serve_source_asset, SourceAssetResponse};
            let file = app.state::<StarterCache>().poster_file(&id, &request_path);
            let response = match file {
                Some(file) => serve_source_asset(file.parent().unwrap_or(&file), "/poster.jpg", None).await,
                None => SourceAssetResponse::not_found(),
            };
            responder.respond(poster_response(response));
        });
    })
}


impl StarterCache {
    /// The picker's cards: the starters the registry index lists, in its
    /// order, and nothing else. Reads the cached index; with none cached
    /// (a first run) and `may_refresh`, fetches it first, so the cards appear
    /// after one successful fetch and work offline afterwards. With no index
    /// at all the list is empty.
    ///
    /// A poster is fetched into the cache (hash-checked) when it is not
    /// there. This waits for them at most [`Env::poster_wait`]: one that
    /// arrives later, or fails, leaves its card without a cover this time and
    /// is tried again the next time the list is asked for. A revoked starter
    /// is not listed.
    pub(crate) fn list(&self, may_refresh: bool) -> Vec<StarterRow> {
        let env = self.env();
        let mut registry = (env.registry)();
        if may_refresh && registry.index.is_none() {
            (env.refresh)();
            registry = (env.registry)();
        }
        self.sync_rows(env, &registry);
        let cards: Vec<(StarterEntry, Option<String>)> =
            listed(&registry, &env.app_version).into_iter().filter(|(e, _)| resolve(&registry, &e.id).is_ok()).collect();
        let wanted: Vec<(StarterEntry, Scheme)> = cards
            .iter()
            .filter(|(_, needs)| needs.is_none())
            .flat_map(|(e, _)| Scheme::ALL.map(|s| (e.clone(), s)))
            .filter(|(e, s)| poster_path(&env.root, e, *s).is_some_and(|p| !p.is_file()))
            .collect();
        self.fetch_posters(wanted);
        cards
            .into_iter()
            .map(|(entry, needs)| {
                let available = needs.is_none();
                let poster = |s: Scheme| {
                    let cached = poster_path(&env.root, &entry, s).is_some_and(|p| p.is_file());
                    (available && cached).then(|| format!("moss-starter://{}/posters/{}", entry.id, s.file()))
                };
                let demo_url = entry.demo_url.clone().filter(|url| {
                    let https = url::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host().is_some());
                    if !https {
                        log::warn!("starter {:?}: demo_url {url:?} is not an https:// URL, so its card links nowhere", entry.id);
                    }
                    https
                });
                StarterRow {
                    poster_light: poster(Scheme::Light),
                    poster_dark: poster(Scheme::Dark),
                    name: if entry.display_name.is_empty() { entry.id.clone() } else { entry.display_name.clone() },
                    line: entry.description.clone(),
                    credit: entry.credit.clone(),
                    available,
                    demo_url: demo_url.filter(|_| available),
                    id: entry.id,
                }
            })
            .collect()
    }

    /// Fetch each poster on its own thread and wait for them all, up to
    /// [`Env::poster_wait`]; a fetch still running then carries on alone.
    fn fetch_posters(&self, wanted: Vec<(StarterEntry, Scheme)>) {
        let (done, finished) = std::sync::mpsc::channel();
        let pending = wanted.len();
        for (entry, scheme) in wanted {
            let (cache, done) = (self.clone(), done.clone());
            std::thread::spawn(move || {
                cache.fetch_poster(&entry, scheme);
                let _ = done.send(());
            });
        }
        let deadline = Instant::now() + self.env().poster_wait;
        for _ in 0..pending {
            if finished.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_err() {
                break;
            }
        }
    }

    /// Put `entry`'s poster for `scheme` in the cache unless it is there:
    /// `fetch_verified` places it only once its sha256 matches the index's,
    /// and never leaves a wrong file behind. A failure is logged; the card
    /// shows no cover.
    fn fetch_poster(&self, entry: &StarterEntry, scheme: Scheme) {
        let env = self.env();
        let (Some((url, sha)), Some(dest)) = (scheme.source(entry), poster_path(&env.root, entry, scheme)) else { return };
        let flight = self.flight(&entry.id, Archive::Poster);
        let _held = lock(&flight);
        // Asked again under the lock: another list may have fetched it.
        if dest.is_file() {
            return;
        }
        if let Err(e) = (env.fetch)(url, &dest, sha, &|_, _| {}) {
            log::warn!("starter {:?}: its poster {url} was not fetched: {e:?}", entry.id);
        }
    }

    /// The cached poster file for a `moss-starter://` request path
    /// (`/posters/home-light.jpg`) of `id`: the one the current index names,
    /// and only when it is there. Anything else (another file, an id the
    /// index does not list, a poster not fetched) is `None`.
    pub(crate) fn poster_file(&self, id: &str, request_path: &str) -> Option<PathBuf> {
        let scheme = Scheme::from_file(request_path.strip_prefix("/posters/")?)?;
        // Not wired yet: no list has run, so no poster URL was handed out.
        let env = self.0.env.get()?;
        let entry = resolve(&(env.registry)(), id).ok()?;
        poster_path(&env.root, &entry, scheme).filter(|p| p.is_file())
    }
}
