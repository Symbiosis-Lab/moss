//! URL metadata fetching and caching for link preview auto-population.
//!
//! When a grid cell contains a bare URL or empty link text, we fetch the
//! page's Open Graph / meta tags to populate the link preview automatically.

use crate::build::cloud_ledger::InputEvidence;
use crate::build::page::link_snapshot;
use crate::moss_paths::MossPaths;
use scraper::{Html, Selector};
use std::collections::HashMap;
use std::path::Path;

/// One link card: what was fetched from the linked page, kept in the site
/// folder (see `link_snapshot`), and what this build derived from its picture.
/// The card shows only the title, the favicon or domain, and the picture.
#[derive(Debug, Clone, Default)]
pub struct LinkMeta {
    pub url: String,
    pub title: Option<String>,
    pub favicon: Option<String>,
    /// The linked page's `og:image` (falling back to `twitter:image`), an
    /// absolute `http(s)://` URL. Never emitted in built HTML: the build
    /// downloads the picture once and serves its own copy, `cover`.
    pub og_image: Option<String>,
    /// The downloaded picture, `<sha256>.<ext>` with the format sniffed from
    /// its bytes. `None` when the page names no picture or its download failed.
    pub cover: Option<String>,
    /// Filled in by `remote_cover::materialize_remote_covers` once `cover` is
    /// encoded into this build's output: `cover_served_path` is a
    /// root-relative path staged there.
    pub cover_served_path: Option<String>,
    pub cover_width: Option<u32>,
    pub cover_height: Option<u32>,
    pub cover_lqip: Option<String>,
    pub cover_color: Option<String>,
    pub state: CardState,
}

/// What a card's picture slot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverSlot {
    /// This build serves the picture.
    Served,
    /// The linked page names no picture.
    None,
    /// A picture belongs here and this build doesn't have it: no entry yet,
    /// or a picture not downloaded or not encoded.
    Missing,
}

impl LinkMeta {
    /// Only an entry whose page names no picture says there is none.
    pub(crate) fn cover_slot(&self) -> CoverSlot {
        if self.cover_served_path.is_some() {
            CoverSlot::Served
        } else if self.state == CardState::Fetched && self.og_image.is_none() {
            CoverSlot::None
        } else {
            CoverSlot::Missing
        }
    }
}

/// Whether the folder holds a card's entry. Only a fetched entry can say a
/// linked page has no picture; until then the card is waiting for one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CardState {
    /// The entry exists: `cover: None` means the page names no picture, or
    /// its download failed.
    Fetched,
    /// No entry yet, or one the cloud still holds.
    #[default]
    NotYet,
}

/// Parse OG/meta tags from HTML content.
///
/// Priority: og:title > `<title>` for title.
///
/// No description is read: the card does not show one.
pub fn parse_link_meta(url: &str, html: &str) -> LinkMeta {
    let document = Html::parse_document(html);

    // og:title
    let og_title = Selector::parse(r#"meta[property="og:title"]"#)
        .ok()
        .and_then(|sel| document.select(&sel).next())
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // <title> fallback
    let title_tag = Selector::parse("title")
        .ok()
        .and_then(|sel| document.select(&sel).next())
        .map(|el| el.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty());

    let title = og_title.or(title_tag);

    // Favicon: <link rel="icon" href="..."> or <link rel="shortcut icon" href="...">
    let favicon_href = Selector::parse(r#"link[rel="icon"]"#)
        .ok()
        .and_then(|sel| document.select(&sel).next())
        .and_then(|el| el.value().attr("href"))
        .or_else(|| {
            Selector::parse(r#"link[rel="shortcut icon"]"#)
                .ok()
                .and_then(|sel| document.select(&sel).next())
                .and_then(|el| el.value().attr("href"))
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let origin = extract_origin(url);

    // Cover image: og:image, falling back to twitter:image (the same
    // priority order as title). Resolved with the same `resolve_url` a
    // relative favicon uses, but restricted to http(s) — unlike a favicon,
    // this is never inlined; the build downloads it, so a `data:` or other
    // opaque-scheme value is simply not a fetchable image. Computed before
    // the favicon match below, which consumes `origin` by value on its
    // `None` arm.
    let og_image_content = Selector::parse(r#"meta[property="og:image"]"#)
        .ok()
        .and_then(|sel| document.select(&sel).next())
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            Selector::parse(r#"meta[name="twitter:image"]"#)
                .ok()
                .and_then(|sel| document.select(&sel).next())
                .and_then(|el| el.value().attr("content"))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });
    let og_image = og_image_content
        .map(|href| resolve_url(&href, &origin))
        .filter(|url| is_http_url(url));

    let favicon = match favicon_href {
        Some(href) => {
            let resolved = resolve_url(&href, &origin);
            // The fetched page is untrusted, and this string is copied
            // verbatim into `<img src="…">` on every page that links out
            // to it (`build::components::grid_card::render_external_card`). `data:,` (no payload after
            // the comma) is a deliberate "we have no favicon" placeholder
            // some sites emit to stop browsers guessing /favicon.ico, and
            // anything else that isn't a small http(s)/raster-data URL is
            // dropped the same way rather than handed to the sink — see
            // `is_safe_favicon_url`.
            if is_safe_favicon_url(&resolved) {
                Some(resolved)
            } else {
                None
            }
        }
        None => origin.map(|o| format!("{o}/favicon.ico")),
    };

    // `cover` is filled in by `fetch_link_meta_with_timeout`: downloading is
    // I/O, and this stays pure so it can be tested with a plain HTML string.
    LinkMeta { url: url.to_string(), title, favicon, og_image, ..Default::default() }
}

/// True for a URL a build may issue an HTTP(S) request against. Used to
/// gate `og_image`: a favicon may be inlined as `data:`, but a cover image
/// is always downloaded, so anything without an http(s) scheme is simply
/// not a candidate.
fn is_http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Extract origin (scheme + host) from a URL string.
/// Returns `Some("https://example.com")` for `https://example.com/path`.
fn extract_origin(url: &str) -> Option<String> {
    let (scheme, after_scheme) = url.split_once("://")?;
    // The host runs to whichever of path / query / fragment starts first.
    let host = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        None
    } else {
        Some(format!("{scheme}://{host}"))
    }
}

/// Raster favicon MIME types kept verbatim as a `data:` URL. SVG is
/// deliberately excluded even though it is `image/*`: an SVG payload can
/// carry `<script>` or an `onload` handler, and while every current
/// browser disables script execution for an `<img>`-context image, that is
/// a property of the browser, not of these bytes — the same fetched page
/// is untrusted regardless.
const ALLOWED_DATA_FAVICON_TYPES: [&str; 5] =
    ["image/png", "image/jpeg", "image/gif", "image/webp", "image/x-icon"];

/// A fetched page's `data:` favicon fully controls this string, and it is
/// copied into every generated page that links there — 8 KiB comfortably
/// fits a 16×16–32×32 icon.
const MAX_DATA_FAVICON_BYTES: usize = 8 * 1024;

/// True for a favicon URL safe to hand to `render_external_card`'s `<img
/// src="…">`: `http(s)://` (already the fetch origin's own scheme, or an
/// absolute URL the page named), or a small `data:` URL of a raster image
/// type with an actual payload. Everything else — `data:,` (the "no
/// favicon" placeholder), `data:image/svg+xml` and `data:text/html`
/// (script-capable payloads), and opaque schemes such as `javascript:`,
/// `file:`, `blob:`, `mailto:` (never a renderable image, `file:` a small
/// local-disclosure risk if the built page is ever opened over `file://`)
/// — comes from an untrusted fetched page and is dropped to `None` rather
/// than reaching the sink.
fn is_safe_favicon_url(url: &str) -> bool {
    if url.starts_with("https://") || url.starts_with("http://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("data:") else {
        return false;
    };
    let Some((media_type, data)) = rest.split_once(',') else {
        return false;
    };
    let mime = media_type.split(';').next().unwrap_or("");
    !data.is_empty()
        && ALLOWED_DATA_FAVICON_TYPES.contains(&mime)
        && url.len() <= MAX_DATA_FAVICON_BYTES
}

/// Resolve a potentially relative URL against an origin.
fn resolve_url(href: &str, origin: &Option<String>) -> String {
    if moss_core::resolve::link_class::has_scheme(href) {
        // Already absolute: https:, http:, data:, mailto:, blob:, ... A
        // scheme means the href is opaque and self-contained — joining it
        // onto an origin produced `https://example.org/data:,` for a
        // page's `data:,` favicon placeholder, which 404s in the browser.
        href.to_string()
    } else if href.starts_with("//") {
        // Protocol-relative
        if let Some(ref o) = origin {
            let scheme = o.split("://").next().unwrap_or("https");
            format!("{scheme}:{href}")
        } else {
            format!("https:{href}")
        }
    } else if href.starts_with('/') {
        // Root-relative
        if let Some(ref o) = origin {
            format!("{o}{href}")
        } else {
            href.to_string()
        }
    } else {
        // Relative path — prepend origin + /
        if let Some(ref o) = origin {
            format!("{o}/{href}")
        } else {
            href.to_string()
        }
    }
}
/// `build.nosync/cache/link-meta/`: entries written before the fetched half
/// moved into the site folder, under `covers/` what each build derives from a
/// picture, and under `slow/` the addresses whose last fetch timed out.
fn cache_dir(moss_dir: &Path) -> std::path::PathBuf {
    MossPaths::from_moss_dir(moss_dir.to_path_buf()).cache_link_meta()
}

/// What a build derived from one picture, kept on this machine only.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Derived {
    served_path: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    lqip: Option<String>,
    color: Option<String>,
}

/// An entry as an older moss kept it in `build.nosync`.
#[derive(serde::Deserialize)]
struct OldEntry {
    title: Option<String>,
    favicon: Option<String>,
    og_image: Option<String>,
    cover_oid: Option<String>,
    cover_ext: Option<String>,
}

fn derived_path(moss_dir: &Path, cover: &str) -> std::path::PathBuf {
    cache_dir(moss_dir).join("covers").join(format!("{cover}.json"))
}

/// A link's card: the fetched half from the site folder, with what this
/// machine derived from its picture while that picture is here, so a card
/// whose picture has not reached this machine draws none. An entry still in
/// the cloud is served URL-only and is not fetched. An entry is kept until it
/// is deleted, never aged out: a card that refreshed itself would change
/// between two builds of the same source.
fn read_cache(moss_dir: &Path, url: &str, evidence: Option<&InputEvidence>) -> Option<LinkMeta> {
    let fetched = match link_snapshot::read(moss_dir, url, evidence) {
        link_snapshot::Entry::Fetched(fetched) => fetched,
        link_snapshot::Entry::InCloud => return Some(empty(url)),
        link_snapshot::Entry::Absent => migrate_old_entry(moss_dir, url, evidence)?,
    };
    let mut meta = LinkMeta { url: fetched.url, title: fetched.title, favicon: fetched.favicon, og_image: fetched.og_image, cover: fetched.cover, state: CardState::Fetched, ..Default::default() };
    let derived = meta
        .cover
        .as_deref()
        .filter(|cover| link_snapshot::is_here(&link_snapshot::cover_path(moss_dir, cover)))
        .and_then(|cover| serde_json::from_slice::<Derived>(&std::fs::read(derived_path(moss_dir, cover)).ok()?).ok());
    if let Some(d) = derived {
        (meta.cover_served_path, meta.cover_width, meta.cover_height, meta.cover_lqip, meta.cover_color) = (d.served_path, d.width, d.height, d.lqip, d.color);
    }
    Some(meta)
}

/// Moves an entry an older moss kept in `build.nosync` into the site folder,
/// once, and removes the old one only after the move is written. Its picture
/// comes along when this machine still holds the bytes; otherwise it is
/// downloaded again, like any picture that did not download.
fn migrate_old_entry(moss_dir: &Path, url: &str, evidence: Option<&InputEvidence>) -> Option<link_snapshot::Fetched> {
    let (old_path, old) = old_entry(moss_dir, url)?;
    let objects = crate::build::cache::ObjectStore::for_site(&MossPaths::from_moss_dir(moss_dir.to_path_buf()));
    let bytes = old.cover_oid.as_deref().and_then(|oid| std::fs::read(objects.ready_blob(oid)?).ok());
    let cover = bytes.zip(old.cover_ext.as_deref()).and_then(|(b, ext)| link_snapshot::store_cover(moss_dir, &b, ext));
    let fetched = link_snapshot::Fetched { cover, favicon: old.favicon, og_image: old.og_image, title: old.title, url: url.to_string() };
    if link_snapshot::write(moss_dir, &fetched).is_ok() {
        // allow:unlink the old link-meta entry under build.nosync, now in the site folder
        let _ = std::fs::remove_file(&old_path);
        if let Some(evidence) = evidence {
            let card = link_snapshot::card_path(moss_dir, url);
            let cover = fetched.cover.as_deref().map(|cover| link_snapshot::cover_path(moss_dir, cover));
            for path in [Some(card), cover, Some(old_path)].into_iter().flatten() {
                evidence.moss_left(&path);
            }
        }
    }
    Some(fetched)
}

fn old_entry(moss_dir: &Path, url: &str) -> Option<(std::path::PathBuf, OldEntry)> {
    let path = cache_dir(moss_dir).join(format!("{}.json", link_snapshot::url_key(url)));
    let old = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    Some((path, old))
}

/// Whether a fetch has nothing left to bring for `url`: its entry is in the
/// folder (or the cloud), and any picture its page names was downloaded. An
/// older moss's entry counts and stays where it is; the build's read moves it.
fn is_settled(moss_dir: &Path, url: &str) -> bool {
    match link_snapshot::read(moss_dir, url, None) {
        link_snapshot::Entry::Fetched(f) => !f.picture_failed(),
        link_snapshot::Entry::InCloud => true,
        link_snapshot::Entry::Absent => old_entry(moss_dir, url).is_some(),
    }
}

/// How long a build that ends does not wait again for an address that used up
/// its timeout.
const SLOW_FOR: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Written when a fetch of `url` used up its timeout; the time it was written
/// says when. Kept on this machine only: another network may reach the address.
fn slow_path(moss_dir: &Path, url: &str) -> std::path::PathBuf {
    cache_dir(moss_dir).join("slow").join(link_snapshot::url_key(url))
}

/// A time ahead of the clock says nothing, so the address is asked again.
fn is_slow(moss_dir: &Path, url: &str) -> bool {
    let noted = std::fs::metadata(slow_path(moss_dir, url)).and_then(|m| m.modified());
    noted.is_ok_and(|at| at.elapsed().is_ok_and(|age| age < SLOW_FOR))
}

/// For a build made to publish: it asks for every card it lacks, whatever
/// timed out before, since what it leaves out goes live. Its first fetch notes
/// an address that times out again, so it waits for one only once.
pub(crate) fn forget_slow(mp: &MossPaths) {
    // allow:unlink notes of slow addresses, which the next fetch writes again
    let _ = std::fs::remove_dir_all(mp.cache_link_meta().join("slow"));
}

/// Saves what a fetch brought back into the site folder.
fn save_fetched(moss_dir: &Path, meta: &LinkMeta) {
    let fetched = link_snapshot::Fetched {
        cover: meta.cover.clone(),
        favicon: meta.favicon.clone(),
        og_image: meta.og_image.clone(),
        title: meta.title.clone(),
        url: meta.url.clone(),
    };
    if let Err(e) = link_snapshot::write(moss_dir, &fetched) {
        log::info!(target: "link-meta", "could not save the card for {}: {e}", meta.url);
    }
}

/// Saves what this build derived from a card's picture, on this machine only.
pub(crate) fn save_derived(moss_dir: &Path, meta: &LinkMeta) {
    let Some(cover) = meta.cover.as_deref() else { return };
    let derived = Derived {
        served_path: meta.cover_served_path.clone(),
        width: meta.cover_width,
        height: meta.cover_height,
        lqip: meta.cover_lqip.clone(),
        color: meta.cover_color.clone(),
    };
    let Ok(json) = serde_json::to_string_pretty(&derived) else { return };
    // Every build saves this, nearly always unchanged; it is rebuildable, so it needs no flush.
    if let Err(e) = crate::build::io_utils::write_output_if_changed(&derived_path(moss_dir, cover), json.as_bytes()) {
        log::info!(target: "link-meta", "{e}");
    }
}

/// Response body size cap for a link-metadata fetch. Title and favicon
/// live in `<head>`, so nothing legitimate needs more; a page that never
/// closes its head or a misconfigured server pointed at a large binary
/// must not tie up a fetch worker copying megabytes it will never parse.
/// Enforced by capping the reader (`Read::take`), not by trusting a
/// `Content-Length` header — an untrusted server can lie about or omit it.
const MAX_LINK_META_RESPONSE_BYTES: u64 = 512 * 1024;

/// Read at most [`MAX_LINK_META_RESPONSE_BYTES`] from `reader`, lossy-UTF8
/// decoded, and whether the read itself succeeded (a genuine I/O error, not
/// hitting the cap, is the only way this is `false`). Split out from
/// [`fetch_link_meta_with_timeout`] so the cap's behavior can be pinned
/// with a plain in-memory reader — no network, no timing — rather than a
/// wall-clock race against a throttled test server.
fn read_capped_body(reader: impl std::io::Read) -> (String, bool) {
    use std::io::Read as _;
    let mut buf = Vec::new();
    let read_ok = reader
        .take(MAX_LINK_META_RESPONSE_BYTES)
        .read_to_end(&mut buf)
        .is_ok();
    (String::from_utf8_lossy(&buf).into_owned(), read_ok)
}

const UNSAFE_ADDRESS: &str = "private, link-local or local address";

/// A ureq agent that resolves the system proxy for `url`, connects only to
/// addresses [`safe_answers`] keeps, and does not follow redirects (see
/// [`get_checked`]), with `timeout` set THREE ways: the overall
/// per-call timeout, plus the connect and read phases individually. Belt and
/// suspenders: ureq's overall/connect timeout has been found unreliable against
/// some stalls. The orchestrator (`fetch_all_link_meta_parallel_bounded`) is the
/// actual backstop: it stops WAITING on a stuck worker at the deadline whatever
/// ureq does internally.
fn link_agent(url: &str, timeout: std::time::Duration) -> ureq::Agent {
    link_agent_looking_up(url, timeout, |netloc| std::net::ToSocketAddrs::to_socket_addrs(netloc).map(Iterator::collect))
}

/// [`link_agent`] with the name lookup given. Behind a proxy the proxy is
/// what ureq looks up, so the lookup is left to it.
fn link_agent_looking_up(
    url: &str,
    timeout: std::time::Duration,
    lookup: impl Fn(&str) -> std::io::Result<Vec<std::net::SocketAddr>> + Send + Sync + 'static,
) -> ureq::Agent {
    let (builder, proxied) = crate::system::proxy::builder(url);
    let builder = builder.timeout(timeout).timeout_connect(timeout).timeout_read(timeout).redirects(0);
    if proxied {
        return builder.build();
    }
    builder.resolver(move |netloc: &str| safe_answers(netloc, lookup(netloc)?)).build()
}

/// The answers to a lookup of `netloc` (`host:port`) a link preview may
/// connect to. When the lookup had answers and none is left, an error: an
/// empty list would read as a name that does not exist.
fn safe_answers(netloc: &str, answers: Vec<std::net::SocketAddr>) -> std::io::Result<Vec<std::net::SocketAddr>> {
    use crate::system::address::{classify, is_local_name, AddressClass::Loopback};
    if answers.is_empty() {
        return Ok(answers);
    }
    let host = netloc.rsplit_once(':').map_or(netloc, |(host, _)| host);
    // This machine is reached by its address or its own name, never by a name someone else chose.
    let this_machine = is_local_name(host) || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok();
    let kept: Vec<_> = answers
        .into_iter()
        .filter(|answer| !is_unsafe_address(answer.ip()) && (this_machine || classify(answer.ip()) != Loopback))
        .collect();
    if kept.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, UNSAFE_ADDRESS));
    }
    Ok(kept)
}

#[cfg(test)]
thread_local! {
    /// Calls to `get_checked` on this thread, so a test can tell a refusal from a failed connection.
    static GET_CHECKED_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// GET `url` through the system proxy, re-checking every redirect target with
/// [`is_unsafe_fetch_target`] before it is requested. A refused hop is an
/// `Err`, which every caller already degrades to "no card this build".
fn get_checked(url: &str, timeout: std::time::Duration) -> Result<ureq::Response, crate::system::redirects::RedirectError> {
    #[cfg(test)]
    GET_CHECKED_CALLS.with(|n| n.set(n.get() + 1));
    let validate = |next: &str| {
        if is_unsafe_fetch_target(next) {
            Err(UNSAFE_ADDRESS.to_string())
        } else {
            Ok(())
        }
    };
    crate::system::redirects::get_following_redirects(
        &link_agent(url, timeout),
        url,
        "moss/0.1 (+https://moss.sh)",
        None,
        None,
        validate,
        |next| next,
        |_| false,
    )
}

/// The bare host from an `http(s)://` URL — same lightweight ad-hoc parsing
/// style as [`extract_origin`] above, not the `url` crate (not already a
/// direct dependency of this crate). Handles a bracketed IPv6-with-port form
/// (`[::1]:8080`) and a plain `host:port`/`host` form; anything else
/// (malformed input) falls through to the raw string, which then simply
/// fails the `IpAddr` parse in [`is_unsafe_fetch_target`] and is treated as
/// an ordinary hostname.
fn bare_host(url: &str) -> &str {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or(after_scheme);
    let authority = authority.rsplit('@').next().unwrap_or(authority); // drop userinfo
    match authority.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(rest),
        None => authority.split(':').next().unwrap_or(authority),
    }
}

/// True when `url`'s host is written as an address that is private,
/// link-local (where cloud providers serve instance metadata), unspecified or
/// multicast, in any IPv6 form that carries an IPv4 one. Applied to the start
/// URL and to every redirect target ([`get_checked`]); a name is checked by
/// what it resolves to when the request connects ([`safe_answers`]).
///
/// A build fetches the addresses its pages link to, and a linked page can
/// redirect anywhere: on a hosted or CI build that must not reach the
/// machine's own network. A loopback address written out is fetched: the
/// author wrote it, and this crate's tests serve from `127.0.0.1`.
fn is_unsafe_fetch_target(url: &str) -> bool {
    bare_host(url).parse().is_ok_and(is_unsafe_address)
}

/// The addresses [`is_unsafe_fetch_target`] refuses.
fn is_unsafe_address(ip: std::net::IpAddr) -> bool {
    use crate::system::address::{classify, AddressClass::*};
    matches!(classify(ip), Private | LinkLocal | Unspecified | Multicast)
}

/// Fetch (or serve from the cache, however old) one URL's link metadata.
///
/// Its caller is [`fetch_all_link_meta_parallel_bounded`]'s worker pool,
/// which hands it the per-request timeout rather than this function
/// picking one.
///
/// # Visibility
///
/// **`private` only — do not widen.** This function does blocking network
/// I/O (ureq's connect timeout is unreliable and can stall well past the
/// timeout given). Calling it from the build's render path freezes the
/// pipeline; it runs only on the worker pool below.
fn fetch_link_meta_with_timeout(url: &str, moss_dir: &Path, timeout: std::time::Duration) -> LinkMeta {
    // 1. Check cache; a picture that did not download is asked for again.
    if let Some(cached) = read_cache(moss_dir, url, None) {
        return match (cached.state, cached.og_image.as_deref(), &cached.cover) {
            (CardState::Fetched, Some(image), None) => retry_picture(moss_dir, cached.clone(), image, timeout),
            _ => cached,
        };
    }

    // 2. Refuse an unsafe target rather than fetch it — see `is_unsafe_fetch_target`.
    if is_unsafe_fetch_target(url) {
        return empty(url);
    }

    // 3. Try HTTP fetch
    let result = get_checked(url, timeout);

    match result {
        Ok(resp) => {
            let (html, read_ok) = read_capped_body(resp.into_reader());
            if read_ok {
                let mut meta = parse_link_meta(url, &html);
                if let Some(image) = meta.og_image.clone() {
                    apply_download(&mut meta, download_og_image(&image, moss_dir, timeout));
                }
                save_fetched(moss_dir, &meta);
                LinkMeta { state: CardState::Fetched, ..meta }
            } else {
                empty(url)
            }
        }
        Err(_) => empty(url),
    }
}

/// Response body size cap for a downloaded cover image — generous enough
/// for a real social-preview image, small enough that a misconfigured
/// server pointed at a large file can't tie up a fetch worker.
const MAX_OG_IMAGE_DOWNLOAD_BYTES: u64 = 5 * 1024 * 1024;

/// Decode-time dimension cap for a downloaded cover image. No real
/// social-preview image is anywhere near this large; the point is rejecting
/// a "decompression bomb" — a few compressed bytes whose header claims an
/// enormous canvas — from its declared dimensions alone, before the decoder
/// allocates a pixel buffer for it. `image::Limits::default()`'s 512MiB
/// allocation ceiling alone still lets every one of `FETCH_CONCURRENCY`'s
/// parallel workers hold up to 512MiB decoding one at once; this tightens
/// that ceiling rather than replacing it.
const MAX_OG_IMAGE_DIMENSION: u32 = 10_000;

/// The smallest picture a card draws as its cover, the 200×200 floor link
/// previews elsewhere hold to. A smaller `og:image` is the site's icon, which
/// the card already shows beside its host; stretched to a cover it is a blur.
const MIN_OG_IMAGE_EDGE: u32 = 200;

/// Download `image_url`, verify it is a raster image moss's pipeline can
/// re-encode, and keep it in the site folder (`link_snapshot::store_cover`).
/// Returns its `cover` name, whose extension is the SNIFFED format (magic
/// bytes via `image::guess_format`), never trusted from the URL or a
/// `Content-Type` header, since both come from an untrusted server. `None` on
/// any failure: non-image content type, oversized body, bytes that don't
/// decode, or a target [`is_unsafe_fetch_target`] refuses — every case
/// degrades to "no cover", never a build failure.
/// Why a picture did not download.
#[derive(Debug, PartialEq, Eq)]
enum PictureFailed {
    /// Never will: the address is refused, gone (404, 410) or not a picture
    /// moss can read.
    Gone,
    /// Might next time: a timeout, a connection error, a server error, any
    /// other refusal, or a page answering in the picture's place.
    Retry,
}

/// A stored picture becomes the card's cover; a gone one is forgotten, so the
/// card is one with no picture.
fn apply_download(meta: &mut LinkMeta, download: Result<String, PictureFailed>) {
    match download {
        Ok(cover) => meta.cover = Some(cover),
        Err(PictureFailed::Gone) => meta.og_image = None,
        Err(PictureFailed::Retry) => {}
    }
}

/// Downloads a fetched card's picture again, keeping the rest of its entry.
/// A retry that fails leaves the entry's bytes, and so the file, untouched.
fn retry_picture(moss_dir: &Path, mut meta: LinkMeta, image: &str, timeout: std::time::Duration) -> LinkMeta {
    apply_download(&mut meta, download_og_image(image, moss_dir, timeout));
    save_fetched(moss_dir, &meta);
    meta
}

fn download_og_image(image_url: &str, moss_dir: &Path, timeout: std::time::Duration) -> Result<String, PictureFailed> {
    use PictureFailed::{Gone, Retry};
    if is_unsafe_fetch_target(image_url) {
        return Err(Gone);
    }
    let resp = get_checked(image_url, timeout).map_err(|e| match e {
        crate::system::redirects::RedirectError::Http(ureq::Error::Status(404 | 410, _)) => Gone,
        _ => Retry,
    })?;
    // An explicit non-image Content-Type is something answering in the
    // picture's place, a captive portal or an error page, not word that the
    // picture is gone; its body is not downloaded.
    if let Some(ct) = resp.header("Content-Type") {
        let ct = ct.split(';').next().unwrap_or(ct).trim();
        if !ct.is_empty() && !ct.starts_with("image/") {
            return Err(Retry);
        }
    }
    let mut buf = Vec::new();
    {
        use std::io::Read as _;
        resp.into_reader()
            .take(MAX_OG_IMAGE_DOWNLOAD_BYTES)
            .read_to_end(&mut buf)
            .map_err(|_| Retry)?;
    }
    // The authoritative check: sniff the magic bytes and require moss's
    // pipeline to actually be able to decode it. `should_skip`'s CMYK/
    // animated/SVG rejections in the real conversion still apply later —
    // this only rules out "not an image at all" and a truncated download
    // (a cap mid-stream will usually fail to decode as a complete image).
    let format = image::guess_format(&buf).map_err(|_| Gone)?;
    let ext = match format {
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Png => "png",
        image::ImageFormat::WebP => "webp",
        _ => return Err(Gone),
    };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_OG_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_OG_IMAGE_DIMENSION);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&buf));
    reader.set_format(format);
    reader.limits(limits);
    let picture = reader.decode().map_err(|_| Gone)?;
    if picture.width() < MIN_OG_IMAGE_EDGE || picture.height() < MIN_OG_IMAGE_EDGE {
        return Err(Gone);
    }
    link_snapshot::store_cover(moss_dir, &buf, ext).ok_or(Retry)
}

/// A `LinkMeta` with only its URL, for a URL that could not be fetched.
fn empty(url: &str) -> LinkMeta {
    LinkMeta { url: url.to_string(), ..Default::default() }
}

/// Number of concurrent in-flight fetches in a parallel fetch.
///
/// 8 is the sweet spot: high enough that ~30 typical URLs finish in roughly
/// one slow-host's worth of wall time, low enough that we don't open more
/// sockets than a residential ISP appreciates. Bumping this won't help when
/// the latency floor is server-side rate limits per origin: a single slow
/// host with 8+ URLs in the set still serializes through that host's
/// throughput.
const FETCH_CONCURRENCY: usize = 8;

/// Total wall-time budget for a parallel fetch. Workers stop pulling new
/// URLs from the queue once the budget is exceeded; in-flight requests are
/// not interrupted (ureq lacks a cooperative cancel API), but the queue
/// drains quickly past that point. Bounds worst-case CLI hang on a long URL
/// list with no network from `(N / 8) * 30s` (per-URL ureq stall) down to
/// this value. URLs not fetched this build are picked up next build.
const FETCH_BUDGET: std::time::Duration = std::time::Duration::from_secs(60);

/// Fetch metadata for multiple URLs in parallel. Skips URLs already in the
/// cache, so calling this repeatedly is cheap (no network). Returns the count
/// of URLs that were actually fetched.
/// `on_cold` hears how many need the network, before any request, so a
/// caller can say why it is waiting.
///
/// Callers: [`fetch_for_ending_build`], a publish ([`settle`]), and the
/// background fetch an interactive build asks for once it returns
/// (`features::sync::fetch_link_meta_in_background`).
///
/// # Visibility
///
/// **`pub(crate)` only — do not widen.** Same blocking-I/O constraint as
/// `fetch_link_meta_with_timeout`.
pub(crate) fn fetch_all_link_meta_parallel(urls: &[&str], moss_dir: &Path, on_cold: impl FnOnce(usize)) -> usize {
    fetch_all_link_meta_parallel_bounded(urls, moss_dir, FETCH_BUDGET, std::time::Duration::from_secs(10), on_cold)
}

/// [`fetch_all_link_meta_parallel`] for a build that exits when done: it holds
/// the command up, so an address that timed out within [`SLOW_FOR`] is left
/// out. Its card stays listed as waiting for the first build after that and
/// for a publish ([`settle`], [`forget_slow`]).
pub(crate) fn fetch_for_ending_build(urls: &[&str], moss_dir: &Path, on_cold: impl FnOnce(usize)) {
    let worth_waiting: Vec<&str> = urls.iter().copied().filter(|url| !is_slow(moss_dir, url)).collect();
    fetch_all_link_meta_parallel(&worth_waiting, moss_dir, on_cold);
}

/// The worker pool behind [`fetch_all_link_meta_parallel`], with the budget
/// and per-request timeout as parameters so tests can shrink them.
/// Enforces `budget` in the ORCHESTRATOR, not per request: ureq's own timeout
/// is unreliable, and a blackholed public host can stall ~30s past it. The
/// workers are detached, never joined, and each sends a completion signal over
/// a channel as it finishes; the orchestrator waits only on that channel, so it
/// returns at the deadline no matter how long a straggler keeps running.
///
/// A straggler is ABANDONED for this build's purposes: its result never
/// reaches this function's return value, so the render that follows never
/// sees it. But `fetch_link_meta_with_timeout` writes the cache internally
/// as its very last step before returning — a straggler that eventually
/// finishes (while the process is still alive; a one-shot CLI build that
/// exits right after this call kills it first) still leaves a cache
/// entry for whatever reads it next, exactly like a URL this budget never
/// reached at all. Nothing needs to special-case that: it falls out of
/// simply not cancelling the thread (ureq has no cancellation API, and Rust
/// threads can't be force-killed either).
fn fetch_all_link_meta_parallel_bounded(
    urls: &[&str],
    moss_dir: &Path,
    budget: std::time::Duration,
    per_request_timeout: std::time::Duration,
    on_cold: impl FnOnce(usize),
) -> usize {
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::Instant;

    let cold = cold_urls(urls, moss_dir);
    if cold.is_empty() {
        return 0;
    }
    on_cold(cold.len());

    let queue = Arc::new(Mutex::new(cold.clone().into_iter()));
    let moss_dir_owned = moss_dir.to_path_buf();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let worker_count = FETCH_CONCURRENCY.min(cold.len());

    for _ in 0..worker_count {
        let queue = Arc::clone(&queue);
        let moss_dir = moss_dir_owned.clone();
        let done_tx = done_tx.clone();
        // Not joined, not scoped: a worker that outlives this function's
        // deadline is exactly the case this design exists to not wait on.
        std::thread::spawn(move || {
            loop {
                let next = match queue.lock() {
                    Ok(mut q) => q.next(),
                    // Mutex poisoning means a sibling worker panicked. Bail
                    // quietly rather than propagating a poison panic here —
                    // the orchestrator's own budget-exceeded warning below
                    // already reports an incomplete run.
                    Err(_) => break,
                };
                let Some(url) = next else { break };
                let started = Instant::now();
                let _ = fetch_link_meta_with_timeout(&url, &moss_dir, per_request_timeout);
                if started.elapsed() >= per_request_timeout && !is_settled(&moss_dir, &url) {
                    if let Err(e) = crate::build::io_utils::write_output(&slow_path(&moss_dir, &url), url.as_bytes()) {
                        log::info!(target: "link-meta", "could not note a slow address: {e}");
                    }
                }
                // A send error means the receiver was already dropped (the
                // orchestrator returned at its deadline) — that IS the
                // abandonment this function provides; nothing to do about it.
                let _ = done_tx.send(());
            }
        });
    }
    // Drop our own sender: once every worker's clone is ALSO dropped (they
    // all reach the end of their loop), `recv`/`recv_timeout` correctly
    // reports the channel as disconnected instead of hanging forever.
    drop(done_tx);

    let deadline = Instant::now() + budget;
    let mut completed = 0usize;
    while completed < cold.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match done_rx.recv_timeout(remaining) {
            Ok(()) => completed += 1,
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            // Every worker finished (queue drained) before the deadline —
            // not the timeout path, but the same "nothing left to wait for"
            // outcome.
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    if completed < cold.len() {
        crate::build::cli_output::log_note!(
            "link-meta fetch budget ({:?}) exceeded: {} of {} cold URLs fetched before the deadline; \
             stragglers keep running and may still warm the cache for a later reader, but this build won't wait on them",
            budget, completed, cold.len()
        );
    }
    completed
}

/// The URLs a fetch can still bring something for: no entry in the folder or
/// the cloud, or a picture that did not download. Only these are fetched.
pub(crate) fn cold_urls(urls: &[&str], moss_dir: &Path) -> Vec<String> {
    urls.iter().filter(|u| !is_settled(moss_dir, u)).map(|u| (*u).to_string()).collect()
}

/// The cards of `read` missing their picture that a fetch can bring. One the
/// cloud holds is not one.
pub(crate) fn waiting_cards(read: &HashMap<String, LinkMeta>, moss_dir: &Path) -> Vec<String> {
    let missing: Vec<&str> = read.iter().filter(|(_, m)| m.cover_slot() == CoverSlot::Missing).map(|(u, _)| u.as_str()).collect();
    cold_urls(&missing, moss_dir)
}

/// The cards the generation a manifest describes showed with no entry, kept
/// beside that manifest.
pub(crate) fn waiting_path(hashes_path: &Path) -> std::path::PathBuf {
    hashes_path.with_file_name("link-cards-waiting.json")
}

/// What [`settle`] found for the cards the current generation shows waiting.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Settled {
    /// Now have an entry: the generation is stale, and a rebuild shows them.
    pub fetched: usize,
    /// Still have none: they publish URL-only.
    pub waiting: usize,
}

/// Bring the link cards of the current generation up to date, synchronously:
/// fetch the ones it showed with no entry, with the full budget, including any
/// a background fetch already gave up on. When `fetched` is not zero the
/// generation is stale and a publish rebuilds it. `None` when the list is
/// absent or unreadable, so which cards are waiting is not known.
pub fn settle(mp: &MossPaths) -> Option<Settled> {
    settle_with(mp, |urls, moss_dir| {
        fetch_all_link_meta_parallel(urls, moss_dir, say_fetching);
    })
}

/// [`settle`] for a build about to end at its entry, which goes on to render
/// when `fetched` is not zero.
pub(crate) fn settle_for_ending_build(mp: &MossPaths) -> Option<Settled> {
    settle_with(mp, |urls, moss_dir| fetch_for_ending_build(urls, moss_dir, say_fetching))
}

/// A slow site can hold a fetch up to the full budget; say why.
fn say_fetching(cold: usize) {
    crate::build::cli_output::eprint_status_line(format_args!("Fetching {cold} link previews…"));
}

fn settle_with(mp: &MossPaths, fetch: impl FnOnce(&[&str], &Path)) -> Option<Settled> {
    let listed: Vec<String> = serde_json::from_slice(&std::fs::read(waiting_path(&mp.hashes())).ok()?).ok()?;
    if listed.is_empty() {
        return Some(Settled::default());
    }
    let moss_dir = mp.root();
    let refs: Vec<&str> = listed.iter().map(String::as_str).collect();
    fetch(&refs, moss_dir);
    let fetched = refs.iter().filter(|u| is_settled(moss_dir, u)).count();
    log::info!(target: "link-meta", "{fetched} of {} waiting link cards fetched", listed.len());
    Some(Settled { fetched, waiting: listed.len() - fetched })
}

/// Read the cached metadata for a set of URLs. Pure cache reader, no I/O
/// other than disk reads of the existing cache files; never makes HTTP calls.
///
/// For URLs not in the cache, returns an empty `LinkMeta` (URL only, no title)
/// so render can still produce a card with the URL displayed; the build asks
/// for them in the background, and the build after the fetch lands renders fully.
/// An entry is served however old it is, until it is deleted.
/// A card or picture the cloud still holds is marked pending in `evidence`.
pub fn read_link_meta_from_cache(urls: &[&str], moss_dir: &Path, evidence: Option<&InputEvidence>) -> HashMap<String, LinkMeta> {
    let mut map = HashMap::new();
    let mut missing = 0usize;
    for url in urls {
        match read_cache(moss_dir, url, evidence) {
            Some(meta) => {
                map.insert(url.to_string(), meta);
            }
            None => {
                missing += 1;
                map.insert(url.to_string(), empty(url));
            }
        }
    }
    if missing > 0 {
        // Without this, "link previews look broken on first build" has no breadcrumb.
        log::info!(
            target: "link-meta",
            "{} URL(s) not yet in cache (a later build shows them once they are fetched)",
            missing
        );
    }
    map
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_parse_og_title() {
        let html = r#"
        <html><head>
            <meta property="og:title" content="My Cool Site">
            <meta property="og:description" content="A description of the site">
            <title>Fallback Title</title>
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.title.as_deref(), Some("My Cool Site"));
        // Description is intentionally not parsed for new entries (renderer
        // ignores it; saves bandwidth + bytes per cache file).
    }

    #[test]
    fn test_parse_og_image() {
        let html = r#"
        <html><head>
            <meta property="og:image" content="https://example.com/cover.jpg">
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.og_image.as_deref(), Some("https://example.com/cover.jpg"));
    }

    #[test]
    fn test_parse_og_image_relative_resolves_against_origin() {
        let html = r#"
        <html><head>
            <meta property="og:image" content="/assets/cover.png">
        </head></html>
        "#;
        let meta = parse_link_meta("https://example.com/post", html);
        assert_eq!(meta.og_image.as_deref(), Some("https://example.com/assets/cover.png"));
    }

    #[test]
    fn test_parse_twitter_image_fallback_when_no_og_image() {
        let html = r#"
        <html><head>
            <meta name="twitter:image" content="https://example.com/twitter-card.jpg">
        </head></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.og_image.as_deref(), Some("https://example.com/twitter-card.jpg"));
    }

    #[test]
    fn test_parse_og_image_prefers_og_over_twitter() {
        let html = r#"
        <html><head>
            <meta property="og:image" content="https://example.com/og.jpg">
            <meta name="twitter:image" content="https://example.com/twitter.jpg">
        </head></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.og_image.as_deref(), Some("https://example.com/og.jpg"));
    }

    #[test]
    fn test_parse_og_image_absent_when_no_meta_tag() {
        let html = "<html><head><title>No cover here</title></head></html>";
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.og_image, None);
    }

    #[test]
    fn test_parse_og_image_data_url_is_not_a_fetch_candidate() {
        // Unlike a favicon, a cover image is never inlined — the build
        // downloads it, and a `data:` URL is not something to download.
        let html = r#"
        <html><head>
            <meta property="og:image" content="data:image/png;base64,iVBORw0KGgo=">
        </head></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.og_image, None);
    }

    #[test]
    fn test_parse_fallback_to_title_tag() {
        let html = r#"
        <html><head>
            <title>Page Title</title>
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.title.as_deref(), Some("Page Title"));
    }

    #[test]
    fn test_parse_empty_html() {
        let meta = parse_link_meta("https://example.com", "");
        assert_eq!(meta.title, None);

        let meta2 = parse_link_meta("https://example.com", "<html><body>no head</body></html>");
        assert_eq!(meta2.title, None);
    }

    #[test]
    fn test_cache_write_and_read() {
        let (_site, tmp) = site_moss();

        let meta = LinkMeta {
            url: "https://example.com".to_string(),
            title: Some("Test Title".to_string()),
            ..Default::default()
        };

        save_fetched(&tmp, &meta);
        let read_back = read_cache(&tmp, "https://example.com", None);
        assert!(read_back.is_some());
        let read_back = read_back.unwrap();
        assert_eq!(read_back.title.as_deref(), Some("Test Title"));
    }

    /// A `.moss` inside a folder of its own, removed when the guard drops. The
    /// folder names the build store, so no two tests share one.
    fn site_moss() -> (tempfile::TempDir, PathBuf) {
        let site = tempfile::tempdir().unwrap();
        let moss = site.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        (site, moss)
    }

    #[test]
    fn read_link_meta_from_cache_returns_cached_or_empty_no_io_side_effect() {
        let (_site, tmp) = site_moss();

        // Pre-populate cache for one URL only.
        let cached = LinkMeta {
            url: "https://cached.example".to_string(),
            title: Some("Cached".to_string()),
            ..Default::default()
        };
        save_fetched(&tmp, &cached);

        let urls = vec!["https://cached.example", "https://uncached.example"];
        let result = read_link_meta_from_cache(&urls, &tmp, None);

        assert_eq!(
            result.get("https://cached.example").and_then(|m| m.title.as_deref()),
            Some("Cached")
        );
        assert_eq!(
            result.get("https://uncached.example").and_then(|m| m.title.as_deref()),
            None,
            "uncached URL gets empty meta (URL-only card, not a hang or panic)"
        );
    }

    #[test]
    fn a_card_with_no_entry_is_waiting_and_a_fetched_one_without_a_picture_is_not() {
        let (_site, tmp) = site_moss();
        save_fetched(&tmp, &LinkMeta { url: "https://no-picture.example".into(), title: Some("No picture".into()), ..Default::default() });
        let cards = read_link_meta_from_cache(&["https://no-picture.example", "https://not-fetched.example"], &tmp, None);
        assert_eq!((cards["https://no-picture.example"].state, cards["https://no-picture.example"].cover.as_deref()), (CardState::Fetched, None));
        assert_eq!(cards["https://not-fetched.example"].state, CardState::NotYet);
    }

    /// A card whose fetched page names a picture that did not download.
    fn seed_failed_picture(tmp: &Path, url: &str, image: &str) {
        save_fetched(tmp, &LinkMeta { url: url.into(), title: Some("Kept title".into()), og_image: Some(image.into()), ..Default::default() });
    }

    /// The generation showed `url` waiting, so a publish settles it.
    fn list_waiting(tmp: &Path, url: &str) -> MossPaths {
        let mp = MossPaths::from_moss_dir(tmp.to_path_buf());
        let path = waiting_path(&mp.hashes());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_vec(&[url]).unwrap()).unwrap();
        mp
    }

    #[test]
    fn a_gone_picture_closes_the_card_up_after_one_retry() {
        let (_site, tmp) = site_moss();
        let url = "https://gone-picture.example/";
        let (base, server) = spawn_404_server();
        seed_failed_picture(&tmp, url, &format!("{base}/cover.png"));
        assert!(!is_settled(&tmp, url), "a picture that did not download is waiting");
        let settled = settle(&list_waiting(&tmp, url));
        assert_eq!(settled, Some(Settled { fetched: 1, waiting: 0 }), "the card changed, so the publish rebuilds");
        let _ = server.join();
        let card = read_cache(&tmp, url, None).unwrap();
        assert_eq!((card.og_image.as_deref(), card.title.as_deref()), (None, Some("Kept title")));
        assert_eq!(card.cover_slot(), CoverSlot::None);
        // The 404 server answered once; a second retry would fail to connect and leave it waiting.
        assert!(is_settled(&tmp, url));
    }

    #[test]
    fn a_picture_that_cannot_be_reached_leaves_its_entry_as_it_was() {
        let (_site, tmp) = site_moss();
        let url = "https://unreachable-picture.example/";
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        seed_failed_picture(&tmp, url, &format!("http://{closed}/cover.png"));
        let card_path = link_snapshot::card_path(&tmp, url);
        let before = (std::fs::read(&card_path).unwrap(), std::fs::metadata(&card_path).unwrap().modified().unwrap());
        let settled = settle(&list_waiting(&tmp, url));
        assert_eq!(settled, Some(Settled { fetched: 0, waiting: 1 }), "nothing changed, so no rebuild");
        let after = (std::fs::read(&card_path).unwrap(), std::fs::metadata(&card_path).unwrap().modified().unwrap());
        assert_eq!(after, before, "the entry is not written, so no watch event rebuilds the page");
        assert!(!is_settled(&tmp, url), "it is asked for again next time");
    }

    /// A page whose first visitor gets no answer and every later one the page.
    pub(crate) fn spawn_page_silent_once() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/page", listener.local_addr().unwrap());
        let visits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = visits.clone();
        std::thread::spawn(move || {
            let mut unanswered = None;
            for mut stream in listener.incoming().flatten() {
                if counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    unanswered = Some(stream);
                    continue;
                }
                let _ = stream.read(&mut [0u8; 2048]);
                let html = "<html><head><title>Answered</title></head></html>";
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html\r\n\r\n{html}", html.len()).as_bytes());
            }
            drop(unanswered);
        });
        (url, visits)
    }

    pub(crate) fn time_out_once(tmp: &Path, url: &str) {
        fetch_all_link_meta_parallel_bounded(&[url], tmp, std::time::Duration::from_secs(30), std::time::Duration::from_millis(200), |_| {});
    }

    #[test]
    fn a_build_that_ends_does_not_wait_again_for_an_address_that_timed_out_and_a_publish_does() {
        let (_site, tmp) = site_moss();
        let (url, visits) = spawn_page_silent_once();
        time_out_once(&tmp, &url);
        let mp = list_waiting(&tmp, &url);
        assert_eq!(settle_for_ending_build(&mp), Some(Settled { fetched: 0, waiting: 1 }));
        assert_eq!(visits.load(std::sync::atomic::Ordering::SeqCst), 1, "the build asked again");
        assert_eq!(settle(&mp), Some(Settled { fetched: 1, waiting: 0 }), "a publish asks for every waiting card");
    }

    #[test]
    fn an_address_that_timed_out_long_ago_is_asked_again() {
        let (_site, tmp) = site_moss();
        let (url, _visits) = spawn_page_silent_once();
        time_out_once(&tmp, &url);
        let note = std::fs::File::options().write(true).open(slow_path(&tmp, &url)).unwrap();
        note.set_modified(std::time::SystemTime::now() - SLOW_FOR).unwrap();
        assert_eq!(settle_for_ending_build(&list_waiting(&tmp, &url)), Some(Settled { fetched: 1, waiting: 0 }));
    }

    #[test]
    fn an_address_that_fails_at_once_is_not_noted_as_slow() {
        let (_site, tmp) = site_moss();
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let url = format!("http://{closed}/page");
        fetch_all_link_meta_parallel(&[&url], &tmp, |_| {});
        assert!(!is_slow(&tmp, &url));
    }

    #[test]
    fn test_favicon_from_link_rel_icon() {
        let html = r#"
        <html><head>
            <link rel="icon" href="https://example.com/icon.png">
            <title>Test</title>
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.favicon.as_deref(), Some("https://example.com/icon.png"));
    }

    #[test]
    fn test_favicon_shortcut_icon_relative() {
        let html = r#"
        <html><head>
            <link rel="shortcut icon" href="/favicon.ico">
            <title>Test</title>
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.com/some/page", html);
        assert_eq!(meta.favicon.as_deref(), Some("https://example.com/favicon.ico"));
    }

    #[test]
    fn test_favicon_fallback_when_no_link_tag() {
        let html = r#"
        <html><head><title>Test</title></head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.com/page", html);
        assert_eq!(meta.favicon.as_deref(), Some("https://example.com/favicon.ico"));
    }

    #[test]
    fn test_favicon_protocol_relative() {
        let html = r#"
        <html><head>
            <link rel="icon" href="//cdn.example.com/icon.png">
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.com", html);
        assert_eq!(meta.favicon.as_deref(), Some("https://cdn.example.com/icon.png"));
    }

    // `resolve_url` unit tests: a `data:` (or any other scheme-carrying)
    // href is already absolute and must never be joined to the origin —
    // that join produced the malformed `https://example.org/data:,`, a
    // real 404 seen for pages that declare `<link rel="icon" href="data:,">`
    // as a "no favicon" placeholder.
    #[test]
    fn resolve_url_data_scheme_is_not_joined_to_origin() {
        let origin = Some("https://example.org".to_string());
        assert_eq!(resolve_url("data:,", &origin), "data:,");
    }

    #[test]
    fn resolve_url_data_image_base64_is_not_joined_to_origin() {
        let origin = Some("https://example.org".to_string());
        let data_url = "data:image/png;base64,iVBORw0KGgo=";
        assert_eq!(resolve_url(data_url, &origin), data_url);
    }

    #[test]
    fn resolve_url_absolute_https_is_unchanged() {
        let origin = Some("https://example.org".to_string());
        assert_eq!(
            resolve_url("https://cdn.example.com/icon.png", &origin),
            "https://cdn.example.com/icon.png"
        );
    }

    #[test]
    fn resolve_url_protocol_relative_takes_scheme_from_origin() {
        let origin = Some("https://example.org".to_string());
        assert_eq!(
            resolve_url("//cdn.example.com/icon.png", &origin),
            "https://cdn.example.com/icon.png"
        );
    }

    #[test]
    fn resolve_url_root_relative_is_joined_to_origin() {
        let origin = Some("https://example.org".to_string());
        assert_eq!(resolve_url("/favicon.ico", &origin), "https://example.org/favicon.ico");
    }

    #[test]
    fn resolve_url_relative_path_is_joined_to_origin() {
        let origin = Some("https://example.org".to_string());
        assert_eq!(resolve_url("icon.png", &origin), "https://example.org/icon.png");
    }

    #[test]
    fn test_favicon_empty_data_url_placeholder_yields_no_favicon() {
        // Some sites declare `data:,` (empty payload) as a deliberate
        // "we have no favicon, don't bother guessing /favicon.ico either"
        // signal. Render must produce no <img> at all — same as when a
        // page has no <link rel="icon"> and (unlike that case) we must
        // not fall back to guessing /favicon.ico, since the site already
        // told us explicitly there is nothing to show.
        let html = r#"
        <html><head>
            <link rel="icon" href="data:,">
            <title>Test</title>
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.org/page", html);
        assert_eq!(meta.favicon, None);
    }

    #[test]
    fn test_favicon_data_image_base64_is_kept_verbatim() {
        let html = r#"
        <html><head>
            <link rel="icon" href="data:image/png;base64,iVBORw0KGgo=">
        </head><body></body></html>
        "#;
        let meta = parse_link_meta("https://example.org/page", html);
        assert_eq!(
            meta.favicon.as_deref(),
            Some("data:image/png;base64,iVBORw0KGgo=")
        );
    }

    // The favicon string is copied verbatim into `<img src="…">` on every
    // page that links out to the fetched site (`render_external_card`). A
    // fetched page is untrusted input, so any scheme other than http(s) or
    // a small raster `data:` image must be dropped to `None` rather than
    // handed to the sink — `has_scheme`/`resolve_url` only decide
    // whether to join to an origin, not whether the result is safe to emit.
    #[test]
    fn favicon_javascript_scheme_is_dropped() {
        let html = r#"<html><head><link rel="icon" href="javascript:alert(1)"></head></html>"#;
        let meta = parse_link_meta("https://example.org/page", html);
        assert_eq!(meta.favicon, None);
    }

    #[test]
    fn favicon_file_scheme_is_dropped() {
        let html = r#"<html><head><link rel="icon" href="file:///etc/passwd"></head></html>"#;
        let meta = parse_link_meta("https://example.org/page", html);
        assert_eq!(meta.favicon, None);
    }

    #[test]
    fn favicon_mailto_scheme_is_dropped() {
        let html = r#"<html><head><link rel="icon" href="mailto:x@example.org"></head></html>"#;
        let meta = parse_link_meta("https://example.org/page", html);
        assert_eq!(meta.favicon, None);
    }

    #[test]
    fn favicon_data_svg_is_dropped() {
        // SVG can carry `<script>`/event-handler content; excluded even
        // though it is `image/*` — see `is_safe_favicon_url`.
        let html = r#"<html><head><link rel="icon" href="data:image/svg+xml,<svg onload=alert(1)>"></head></html>"#;
        let meta = parse_link_meta("https://example.org/page", html);
        assert_eq!(meta.favicon, None);
    }

    #[test]
    fn favicon_data_text_html_is_dropped() {
        let html = r#"<html><head><link rel="icon" href="data:text/html,<script>alert(1)</script>"></head></html>"#;
        let meta = parse_link_meta("https://example.org/page", html);
        assert_eq!(meta.favicon, None);
    }

    #[test]
    fn favicon_oversized_data_url_is_dropped() {
        let huge = "A".repeat(9 * 1024);
        let html = format!(
            r#"<html><head><link rel="icon" href="data:image/png;base64,{huge}"></head></html>"#
        );
        let meta = parse_link_meta("https://example.org/page", &html);
        assert_eq!(meta.favicon, None);
    }

    #[test]
    fn is_safe_favicon_url_accepts_http_https_and_small_raster_data_urls() {
        assert!(is_safe_favicon_url("https://example.org/icon.png"));
        assert!(is_safe_favicon_url("http://example.org/icon.png"));
        assert!(is_safe_favicon_url("data:image/png;base64,iVBORw0KGgo="));
        assert!(is_safe_favicon_url("data:image/x-icon;base64,AA=="));
    }

    #[test]
    fn is_safe_favicon_url_rejects_non_raster_and_opaque_schemes() {
        assert!(!is_safe_favicon_url("data:,"));
        assert!(!is_safe_favicon_url("data:image/svg+xml,<svg/>"));
        assert!(!is_safe_favicon_url("data:text/html,<script></script>"));
        assert!(!is_safe_favicon_url("javascript:alert(1)"));
        assert!(!is_safe_favicon_url("file:///etc/passwd"));
        assert!(!is_safe_favicon_url("mailto:x@example.org"));
        assert!(!is_safe_favicon_url("blob:https://example.org/abc"));
    }

    /// Helper: write a fresh (today-stamped) cache entry for a URL so a
    /// fetch sees it as already there.
    fn seed_fresh_cache(moss_dir: &Path, url: &str, title: &str) {
        let meta = LinkMeta {
            url: url.to_string(),
            title: Some(title.to_string()),
            ..Default::default()
        };
        save_fetched(moss_dir, &meta);
    }

    /// Helper: an entry as an older moss left it in `build.nosync`, fetched a
    /// year ago, its picture in the object store.
    fn seed_old_cache(moss_dir: &Path, url: &str, title: &str, cover: Option<&[u8]>) {
        let store = crate::build::cache::ObjectStore::for_site(&MossPaths::from_moss_dir(moss_dir.to_path_buf()));
        let oid = cover.map(|b| store.store_bytes(b).unwrap());
        let old = serde_json::json!({
            "url": url, "title": title, "favicon": null, "og_image": "https://old.example.test/og.png",
            "cover_oid": oid, "cover_ext": oid.as_ref().map(|_| "png"),
            "cover_served_path": "_moss/link/0123456789abcdef.png", "fetched_at": "2025-11-07T00:00:00Z",
        });
        let path = cache_dir(moss_dir).join(format!("{}.json", link_snapshot::url_key(url)));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, old.to_string()).unwrap();
    }

    #[test]
    fn test_fetch_all_parallel_skips_fresh() {
        let (_site, tmp) = site_moss();
        seed_fresh_cache(&tmp, "https://x.example.test/", "X");
        seed_fresh_cache(&tmp, "https://y.example.test/", "Y");
        // All URLs fresh → fetched count is 0, no thread is spawned (loop
        // bound is `cold.len()` which is zero).
        let urls = ["https://x.example.test/", "https://y.example.test/"];
        let fetched = fetch_all_link_meta_parallel(&urls, &tmp, |_| {});
        assert_eq!(fetched, 0);
        // And the cached titles are still readable as-is.
        assert_eq!(
            read_cache(&tmp, "https://x.example.test/", None).and_then(|m| m.title),
            Some("X".to_string())
        );
    }

    /// Minimal HTTP server for tests. Serves a fixed response for any GET
    /// request, then exits. Avoids pulling in a full HTTP test crate; we just
    /// need to drive the parallel-fetch path against something deterministic.
    fn spawn_test_server(html: &'static str, requests: usize) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        let handle = std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let body = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html\r\n\r\n{}",
                    html.len(),
                    html
                );
                let _ = stream.write_all(body.as_bytes());
            }
        });
        (url, handle)
    }

    #[test]
    fn test_parallel_fetch_actually_populates_cold_cache() {
        // Exercise the genuine parallel-fetch path: cold URLs, real (loopback)
        // HTTP, real cache files written by the fetch. Closes the gap that
        // the other tests leave open by only seeding fresh caches.
        let html: &'static str = r#"<html><head>
            <meta property="og:title" content="Test Title">
            <link rel="icon" href="/favicon.ico">
        </head><body>hi</body></html>"#;

        let (url, server) = spawn_test_server(html, 3);
        let url1 = format!("{url}/a");
        let url2 = format!("{url}/b");
        let url3 = format!("{url}/c");

        let (_site, tmp) = site_moss();

        // Three cold URLs → parallel fetcher actually spawns workers.
        let urls = [url1.as_str(), url2.as_str(), url3.as_str()];
        let fetched = fetch_all_link_meta_parallel(&urls, &tmp, |_| {});
        assert_eq!(fetched, 3, "all 3 cold URLs should have been fetched");

        // Each URL now has a populated cache entry with the parsed og:title.
        for u in &urls {
            let cached = read_cache(&tmp, u, None).expect("cache miss after fetch");
            assert_eq!(cached.title.as_deref(), Some("Test Title"));
        }

        // Re-running on hot cache: zero fetches.
        let refetch = fetch_all_link_meta_parallel(&urls, &tmp, |_| {});
        assert_eq!(refetch, 0, "hot cache must produce zero fetches");

        let _ = server.join();
    }

    /// An entry an older moss kept in `build.nosync` moves into the site folder
    /// once, picture included, and is served without a fetch however old it is.
    #[test]
    fn an_old_entry_moves_into_the_site_folder_without_a_fetch() {
        let (_site, tmp) = site_moss();
        let url = "https://old.example.test/";
        seed_old_cache(&tmp, url, "Old Title", Some(b"old picture"));
        assert_eq!(fetch_all_link_meta_parallel(&[url], &tmp, |_| {}), 0);
        let served = fetch_link_meta_with_timeout(url, &tmp, std::time::Duration::from_millis(1));
        assert_eq!(served.title.as_deref(), Some("Old Title"));
        assert_eq!(served.cover_served_path, None, "derived fields are not carried over");
        let link_snapshot::Entry::Fetched(snapshot) = link_snapshot::read(&tmp, url, None) else { panic!("moved into the site folder") };
        let cover = snapshot.cover.expect("its picture comes along");
        assert_eq!(std::fs::read(link_snapshot::cover_path(&tmp, &cover)).unwrap(), b"old picture");
        assert!(!cache_dir(&tmp).join(format!("{}.json", link_snapshot::url_key(url))).exists());
    }

    /// A picture this machine no longer holds is not fetched again: the card
    /// moves without one.
    #[test]
    fn an_old_entry_whose_picture_is_gone_moves_without_one() {
        let (_site, tmp) = site_moss();
        let url = "https://old.example.test/";
        seed_old_cache(&tmp, url, "Old Title", Some(b"old picture"));
        let store = crate::build::cache::ObjectStore::for_site(&MossPaths::from_moss_dir(tmp.clone()));
        let oid = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"old picture"));
        std::fs::remove_file(store.blob_path(&oid)).unwrap();
        let served = read_cache(&tmp, url, None).unwrap();
        assert_eq!((served.title.as_deref(), served.cover), (Some("Old Title"), None));
    }

    /// An old entry whose move cannot be written is served and kept, so the
    /// next build tries the move again rather than losing the card.
    #[test]
    fn an_old_entry_stays_until_its_move_is_written() {
        let (_site, tmp) = site_moss();
        let url = "https://old.example.test/";
        seed_old_cache(&tmp, url, "Old Title", None);
        let social = MossPaths::from_moss_dir(tmp.clone()).social_dir();
        std::fs::create_dir_all(&social).unwrap();
        std::fs::write(social.join("links"), b"a file where the folder belongs").unwrap();
        assert_eq!(read_cache(&tmp, url, None).unwrap().title.as_deref(), Some("Old Title"));
        assert!(cache_dir(&tmp).join(format!("{}.json", link_snapshot::url_key(url))).exists());
    }

    /// Deleting a card's entry fetches it again: nothing left in
    /// `build.nosync` brings the old title back.
    #[test]
    fn a_deleted_entry_is_not_restored_from_the_local_cache() {
        let (_site, tmp) = site_moss();
        let url = "https://old.example.test/";
        seed_old_cache(&tmp, url, "Old Title", None);
        assert!(read_cache(&tmp, url, None).is_some());
        let entry = MossPaths::from_moss_dir(tmp.clone()).social_dir().join("links").join(format!("{}.json", link_snapshot::url_key(url)));
        std::fs::remove_file(entry).unwrap();
        assert!(read_cache(&tmp, url, None).is_none());
    }

    /// What a build derived from a picture is read back only for that
    /// picture, and only while the picture is on this machine.
    #[test]
    fn derived_fields_follow_the_picture_they_were_made_from() {
        let (_site, tmp) = site_moss();
        let url = "https://x.example.test/";
        let first = link_snapshot::store_cover(&tmp, b"first", "png");
        let mut meta = LinkMeta { cover: first.clone(), cover_width: Some(3), ..empty(url) };
        save_fetched(&tmp, &meta);
        save_derived(&tmp, &meta);
        assert_eq!(read_cache(&tmp, url, None).unwrap().cover_width, Some(3));
        meta.cover = link_snapshot::store_cover(&tmp, b"second", "png");
        save_fetched(&tmp, &meta);
        assert_eq!(read_cache(&tmp, url, None).unwrap().cover_width, None);
    }

    #[cfg(unix)]
    #[test]
    fn saving_the_same_derived_fields_leaves_the_file_alone() {
        use std::os::unix::fs::MetadataExt;
        let (_site, tmp) = site_moss();
        let cover = link_snapshot::store_cover(&tmp, b"picture", "png");
        let mut meta = LinkMeta { cover: cover.clone(), cover_width: Some(3), ..empty("https://x.example.test/") };
        let path = derived_path(&tmp, cover.as_deref().unwrap());
        save_derived(&tmp, &meta);
        let inode = std::fs::metadata(&path).unwrap().ino();
        save_derived(&tmp, &meta);
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), inode, "an identical save must not replace the file");
        meta.cover_width = Some(4);
        save_derived(&tmp, &meta);
        assert!(std::fs::read_to_string(&path).unwrap().contains('4'), "a changed save still lands");
    }

    /// A card whose picture has not reached this machine renders without one,
    /// even where an earlier build here derived files from it.
    #[test]
    fn a_card_draws_no_picture_while_its_picture_is_missing() {
        let (_site, tmp) = site_moss();
        let url = "https://x.example.test/";
        let cover = link_snapshot::store_cover(&tmp, b"picture", "png");
        let meta = LinkMeta { cover: cover.clone(), cover_served_path: Some("_moss/link/x.png".into()), ..empty(url) };
        save_fetched(&tmp, &meta);
        save_derived(&tmp, &meta);
        std::fs::remove_file(link_snapshot::cover_path(&tmp, &cover.unwrap())).unwrap();
        let card = &read_link_meta_from_cache(&[url], &tmp, None)[url];
        assert_eq!((card.title.as_deref(), card.cover_served_path.as_deref()), (None, None));
    }

    /// A card in the cloud is requested and held from publish, not fetched.
    #[test]
    fn a_card_in_the_cloud_is_requested_not_fetched() {
        let (_site, tmp) = site_moss();
        let moss_dir = tmp.join(".moss");
        let url = "https://x.example.test/";
        seed_fresh_cache(&moss_dir, url, "Title");
        let entry = MossPaths::from_moss_dir(moss_dir.clone()).social_dir().join("links").join(format!("{}.json", link_snapshot::url_key(url)));
        let _cloud = crate::build::icloud::pretend::evicted(&entry);
        let evidence = InputEvidence::new(&tmp);
        assert_eq!(read_link_meta_from_cache(&[url], &moss_dir, Some(&evidence))[url].title, None);
        assert_eq!(crate::build::icloud::pretend::requests_for(&entry), 1);
        assert_eq!(evidence.unresolved_structural(), [format!(".moss/data/social/links/{}.json", link_snapshot::url_key(url))]);
        assert_eq!(fetch_all_link_meta_parallel(&[url], &moss_dir, |_| panic!("fetched a card the cloud holds")), 0);
    }

    /// A picture in the cloud is not drawn from an earlier build's files.
    #[test]
    fn a_picture_in_the_cloud_is_not_drawn() {
        let (_site, tmp) = site_moss();
        let url = "https://x.example.test/";
        let cover = link_snapshot::store_cover(&tmp, b"picture", "png");
        let meta = LinkMeta { cover: cover.clone(), cover_served_path: Some("_moss/link/x.png".into()), ..empty(url) };
        save_fetched(&tmp, &meta);
        save_derived(&tmp, &meta);
        let _cloud = crate::build::icloud::pretend::evicted(&link_snapshot::cover_path(&tmp, &cover.unwrap()));
        assert_eq!(read_cache(&tmp, url, None).unwrap().cover_served_path, None);
    }

    // ── build-time fetch: budget, per-request timeout, response cap ────────

    /// A server that sleeps `delay_ms` before responding, `requests` times —
    /// each accepted connection handled on its OWN thread, so the client's
    /// concurrent workers are actually served in parallel rather than
    /// serialized behind a single accept loop (which is fine for the other
    /// tests' instant responses, but would hide the budget's effect here).
    fn spawn_slow_test_server(
        html: &'static str,
        delay_ms: u64,
        requests: usize,
    ) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        let handle = std::thread::spawn(move || {
            let mut workers = Vec::with_capacity(requests);
            for _ in 0..requests {
                let Ok((mut stream, _)) = listener.accept() else { break };
                workers.push(std::thread::spawn(move || {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                    let body = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html\r\n\r\n{}",
                        html.len(),
                        html
                    );
                    let _ = stream.write_all(body.as_bytes());
                }));
            }
            for w in workers {
                let _ = w.join();
            }
        });
        (url, handle)
    }

    #[test]
    fn a_short_total_budget_leaves_the_slow_remainder_cold() {
        // More URLs than `FETCH_CONCURRENCY` (8): unbudgeted, the second
        // 300ms round completes too. 450ms fits one round with each worker
        // saving its card to disk, and not two. The count is the check; a
        // wall clock here reads scheduler stalls on a loaded machine. A budget
        // shorter than one response is
        // `the_orchestrator_never_waits_on_a_stuck_worker`.
        let html = "<html><head><title>Slow</title></head></html>";
        let url_count = 16;
        let (base, server) = spawn_slow_test_server(html, 300, url_count);
        let urls: Vec<String> = (0..url_count).map(|i| format!("{base}/{i}")).collect();
        let url_refs: Vec<&str> = urls.iter().map(String::as_str).collect();
        let (_site, tmp) = site_moss();

        let fetched = fetch_all_link_meta_parallel_bounded(
            &url_refs,
            &tmp,
            std::time::Duration::from_millis(450),
            std::time::Duration::from_secs(5),
            |_| {},
        );

        assert!(
            fetched < url_count,
            "a 450ms budget must not wait for a second 300ms round: fetched {fetched} of {url_count}"
        );
        assert!(fetched > 0, "a budget comfortably above one round's response time should still see it complete");

        // Deliberately not joined: the whole point of this test is that the
        // budget stops the client short of `url_count` connections, so the
        // server's accept loop is left waiting for ones that never arrive.
        // Joining it here would hang the test on exactly the behavior being
        // proven correct.
        drop(server);
    }

    #[test]
    fn the_orchestrator_never_waits_on_in_flight_work_past_the_deadline() {
        // The server answers only when the test lets it, or after 30 s. A call
        // that waited on the in-flight request would come back after the answer;
        // one that returns at its 20 ms deadline comes back before it, however
        // loaded the machine is.
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicBool, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let url = format!("http://127.0.0.1:{}/only", listener.local_addr().unwrap().port());
        let answered = std::sync::Arc::new(AtomicBool::new(false));
        let (release, held) = std::sync::mpsc::channel::<()>();
        let server = {
            let answered = answered.clone();
            std::thread::spawn(move || {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let _ = stream.read(&mut [0u8; 1024]);
                let _ = held.recv_timeout(std::time::Duration::from_secs(30));
                let html = "<html><head><title>Slow</title></head></html>";
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html\r\n\r\n{html}", html.len()).as_bytes());
                answered.store(true, Ordering::SeqCst);
            })
        };
        let urls = [url.as_str()];
        let (_site, tmp) = site_moss();

        let fetched = fetch_all_link_meta_parallel_bounded(
            &urls,
            &tmp,
            std::time::Duration::from_millis(20),
            std::time::Duration::from_secs(60),
            |_| {},
        );

        assert!(!answered.load(Ordering::SeqCst), "the call waited for the in-flight response instead of returning at its deadline");
        assert_eq!(fetched, 0);
        let _ = release.send(());
        let _ = server.join();
    }

    #[test]
    fn a_host_that_accepts_and_never_answers_is_given_up_on_at_the_request_timeout() {
        // Accept and hold: the connection succeeds and no byte ever comes
        // back, so only the per-request timeout ends the wait. The budget is
        // far longer, so returning near the timeout proves which one bound it.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            while let Ok((stream, _)) = listener.accept() {
                std::mem::forget(stream);
            }
        });
        let url = format!("http://127.0.0.1:{port}/silent");
        let (_site, tmp) = site_moss();

        let start = std::time::Instant::now();
        let fetched = fetch_all_link_meta_parallel_bounded(
            &[url.as_str()],
            &tmp,
            std::time::Duration::from_secs(30),
            std::time::Duration::from_millis(500),
            |_| {},
        );
        let elapsed = start.elapsed();

        assert_eq!(fetched, 1, "the silent host was tried and given up on, not skipped");
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "a silent host must cost about its request timeout, not the budget: {elapsed:?}"
        );
    }

    #[test]
    fn read_capped_body_stops_at_the_byte_ceiling_not_the_stream_end() {
        // Deterministic — no network, no timing race. `io::repeat` is an
        // infinite reader; if the cap didn't apply, `.take()` inside
        // `read_capped_body` would never stop and this test would hang
        // rather than fail, which is exactly why the size is finite but
        // still 100x the cap: enough to prove truncation, never enough to
        // make an ablated cap's "read everything" branch slow.
        use std::io::Read as _;
        let source = std::io::repeat(b'x').take(100 * MAX_LINK_META_RESPONSE_BYTES);
        let (body, read_ok) = read_capped_body(source);
        assert!(read_ok);
        assert_eq!(body.len() as u64, MAX_LINK_META_RESPONSE_BYTES);
    }

    #[test]
    fn read_capped_body_passes_through_a_response_under_the_cap_untouched() {
        let html = "<html><head><title>Small</title></head></html>";
        let (body, read_ok) = read_capped_body(html.as_bytes());
        assert!(read_ok);
        assert_eq!(body, html);
    }

    /// A server that sends a real `<title>` immediately, then pads the body
    /// far past the response cap. Proves the cap is actually WIRED into the
    /// network fetch path (`read_capped_body` above pins the cap's own byte
    /// logic in isolation) — the outcome checked is the parsed title, not a
    /// timing race, so this stays reliable under parallel test-suite load.
    fn spawn_oversized_test_server(body_len: usize, requests: usize) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        let handle = std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let prefix = "<html><head><title>Oversized</title></head><body>";
                let suffix = "</body></html>";
                let pad_len = body_len.saturating_sub(prefix.len() + suffix.len());
                let mut body = String::with_capacity(body_len);
                body.push_str(prefix);
                body.extend(std::iter::repeat('x').take(pad_len));
                body.push_str(suffix);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
        });
        (url, handle)
    }

    #[test]
    fn a_response_far_over_the_cap_still_yields_the_title_that_fits_near_the_front() {
        let (base, server) = spawn_oversized_test_server(4 * 1024 * 1024, 1);
        let (_site, tmp) = site_moss();
        let url = format!("{base}/big");
        let meta = fetch_link_meta_with_timeout(&url, &tmp, std::time::Duration::from_secs(10));
        assert_eq!(meta.title.as_deref(), Some("Oversized"));
        let _ = server.join();
    }

    // ── og:image download ───────────────────────────────────────────────

    /// A real (encoded) PNG of `width`×`height`, generated in-memory.
    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([200, 40, 40]));
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    /// A server that responds once with `body` under `content_type` (or no
    /// header at all when `content_type` is `None`), then a 404 for every
    /// request after the first — mirrors a real "image present at first
    /// path, missing everywhere else" origin without a second listener.
    fn spawn_byte_server(
        body: Vec<u8>,
        content_type: Option<&'static str>,
    ) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        let handle = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let ct_header = content_type
                .map(|ct| format!("Content-Type: {ct}\r\n"))
                .unwrap_or_default();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{ct_header}\r\n", body.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });
        (url, handle)
    }

    fn spawn_404_server() -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}");
        let handle = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        });
        (url, handle)
    }

    #[test]
    fn download_og_image_stores_a_real_image_and_returns_its_oid_and_format() {
        let png = png_bytes(MIN_OG_IMAGE_EDGE, MIN_OG_IMAGE_EDGE);
        let (base, server) = spawn_byte_server(png.clone(), Some("image/png"));
        let (_site, tmp) = site_moss();
        let result = download_og_image(&format!("{base}/cover.png"), &tmp, std::time::Duration::from_secs(5));
        let Ok(cover) = result else { panic!("a real PNG must download and decode: {result:?}") };
        assert!(cover.ends_with(".png"), "{cover}");
        let stored = link_snapshot::cover_path(&tmp, &cover);
        assert_eq!(std::fs::read(stored).unwrap(), png, "stored in the site folder, identical to the download");
        let _ = server.join();
    }

    #[test]
    fn a_page_answering_for_the_picture_is_tried_again() {
        let (base, server) = spawn_byte_server(b"<html>Sign in to the Wi-Fi</html>".to_vec(), Some("text/html"));
        let (_site, tmp) = site_moss();
        let result = download_og_image(&format!("{base}/cover.png"), &tmp, std::time::Duration::from_secs(5));
        assert_eq!(result, Err(PictureFailed::Retry), "a captive portal must not make a card forget its picture");
        let _ = server.join();
    }

    #[test]
    fn download_og_image_rejects_bytes_that_dont_actually_decode() {
        // A server can claim any Content-Type it likes — the sniff+decode
        // is the real gate, not the header.
        let (base, server) = spawn_byte_server(b"this is not image data at all".to_vec(), Some("image/jpeg"));
        let (_site, tmp) = site_moss();
        let result = download_og_image(&format!("{base}/fake.jpg"), &tmp, std::time::Duration::from_secs(5));
        assert_eq!(result, Err(PictureFailed::Gone), "a lying Content-Type must not bypass the decode check");
        let _ = server.join();
    }

    #[test]
    fn download_og_image_turns_away_a_site_icon() {
        // A pad names its 32×32 favicon (a PNG behind `favicon.ico`) as its og:image.
        let (base, server) = spawn_byte_server(png_bytes(32, 32), Some("image/x-icon"));
        let (_site, tmp) = site_moss();
        let result = download_og_image(&format!("{base}/assets/favicon.ico"), &tmp, std::time::Duration::from_secs(5));
        assert_eq!(result, Err(PictureFailed::Gone), "an icon is not a cover");
        let _ = server.join();
    }

    #[test]
    fn download_og_image_returns_none_on_404() {
        let (base, server) = spawn_404_server();
        let (_site, tmp) = site_moss();
        let result = download_og_image(&format!("{base}/missing.png"), &tmp, std::time::Duration::from_secs(5));
        assert_eq!(result, Err(PictureFailed::Gone), "a 404 picture is gone");
        let _ = server.join();
    }

    // ── unsafe fetch targets (SSRF-style guard) ─────────────────────────

    #[test]
    fn bare_host_strips_scheme_port_userinfo_and_ipv6_brackets() {
        assert_eq!(bare_host("https://example.com/a?b#c"), "example.com");
        assert_eq!(bare_host("http://example.com:8080/"), "example.com");
        assert_eq!(bare_host("http://user:pass@example.com/"), "example.com");
        assert_eq!(bare_host("http://[::1]:8080/"), "::1");
        assert_eq!(bare_host("http://[fe80::1]/"), "fe80::1");
    }

    /// An agent for which `host` resolves to `answers`, and the address to ask it for.
    fn agent_resolving(host: &str, port: u16, answers: &[&str]) -> (ureq::Agent, String) {
        let answers: Vec<std::net::SocketAddr> = answers.iter().map(|ip| std::net::SocketAddr::new(ip.parse().unwrap(), port)).collect();
        let url = format!("http://{host}:{port}/");
        (link_agent_looking_up(&url, std::time::Duration::from_secs(5), move |_| Ok(answers.clone())), url)
    }

    #[test]
    fn a_name_that_resolves_only_to_refused_addresses_is_not_connected_to() {
        // The last is a name someone else chose for this machine.
        for answers in [&["10.0.0.5"][..], &["169.254.169.254"], &["::ffff:192.168.1.1", "100.64.0.1"], &["127.0.0.1", "::1"]] {
            let (agent, url) = agent_resolving("preview.test", 80, answers);
            let error = agent.get(&url).call().expect_err("no connection is made");
            assert!(error.to_string().contains(UNSAFE_ADDRESS), "{answers:?}: {error}");
        }
    }

    #[test]
    fn a_name_is_fetched_from_the_answer_that_is_allowed() {
        let (base, server) = spawn_test_server("<title>ok</title>", 1);
        let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
        let (agent, url) = agent_resolving("localhost", port, &["10.0.0.5", "127.0.0.1"]);
        assert_eq!(agent.get(&url).call().unwrap().status(), 200);
        server.join().unwrap();
    }

    #[test]
    fn is_unsafe_fetch_target_blocks_private_and_link_local_v4() {
        assert!(is_unsafe_fetch_target("http://10.0.0.5/"));
        assert!(is_unsafe_fetch_target("http://172.16.0.1/"));
        assert!(is_unsafe_fetch_target("http://192.168.1.1/"));
        // The address every major cloud provider serves instance metadata
        // from — the highest-value real-world target this guard exists for.
        assert!(is_unsafe_fetch_target("http://169.254.169.254/latest/meta-data/"));
        assert!(is_unsafe_fetch_target("http://0.0.0.0/"));
    }

    #[test]
    fn is_unsafe_fetch_target_blocks_the_shared_address_space_and_the_zero_network() {
        for url in ["http://100.64.0.1/", "http://100.127.255.254/", "http://[::ffff:100.64.0.1]/", "http://0.1.2.3/", "http://[::ffff:0.1.2.3]/"] {
            assert!(is_unsafe_fetch_target(url), "{url}");
        }
        assert!(!is_unsafe_fetch_target("http://100.128.0.1/"));
    }

    #[test]
    fn is_unsafe_fetch_target_blocks_link_local_and_unique_local_v6() {
        assert!(is_unsafe_fetch_target("http://[fe80::1]/"));
        assert!(is_unsafe_fetch_target("http://[fc00::1]/"));
        assert!(is_unsafe_fetch_target("http://[fd12:3456::1]/"));
        assert!(is_unsafe_fetch_target("http://[::]/"));
    }

    #[test]
    fn is_unsafe_fetch_target_reads_ipv4_written_in_an_ipv6_form() {
        for form in ["::ffff:169.254.169.254", "::169.254.169.254", "64:ff9b::169.254.169.254", "::ffff:10.0.0.5"] {
            assert!(is_unsafe_fetch_target(&format!("http://[{form}]/page")), "{form}");
        }
        // Its loopback decision holds in every form, and a public address stays public.
        for form in ["::ffff:127.0.0.1", "::127.0.0.1", "64:ff9b::127.0.0.1", "::ffff:93.184.216.34", "64:ff9b::93.184.216.34"] {
            assert!(!is_unsafe_fetch_target(&format!("http://[{form}]/")), "{form}");
        }
    }

    #[test]
    fn is_unsafe_fetch_target_allows_loopback_and_ordinary_hosts() {
        // Loopback is deliberately NOT blocked — see the doc comment on
        // `is_unsafe_fetch_target`: this crate's own test suite fakes a real
        // remote server with a `127.0.0.1` listener throughout, so blocking
        // it would make the guarded fetch untestable in this codebase's own
        // idiom, for a narrower threat than link-local/private already cover.
        assert!(!is_unsafe_fetch_target("http://127.0.0.1:4000/"));
        assert!(!is_unsafe_fetch_target("http://[::1]/"));
        assert!(!is_unsafe_fetch_target("http://localhost/"));
        assert!(!is_unsafe_fetch_target("https://example.com/post"));
        assert!(!is_unsafe_fetch_target("https://lantern.example/"));
    }

    #[test]
    fn fetch_link_meta_with_timeout_refuses_a_private_target_without_a_cache_entry() {
        // 169.254.169.254 is unreachable from here either way, so `None` alone
        // cannot tell a refusal from a connection that failed: count requests.
        let (_site, tmp) = site_moss();
        let before = GET_CHECKED_CALLS.with(|n| n.get());
        let meta = fetch_link_meta_with_timeout(
            "http://169.254.169.254/latest/meta-data/",
            &tmp,
            std::time::Duration::from_secs(5),
        );
        assert_eq!(meta.title, None, "an unsafe target must never be fetched");
        assert!(read_cache(&tmp, "http://169.254.169.254/latest/meta-data/", None).is_none());
        assert_eq!(GET_CHECKED_CALLS.with(|n| n.get()), before, "must reject before calling get_checked");
    }

    #[test]
    fn download_og_image_refuses_a_private_target() {
        let (_site, tmp) = site_moss();
        let start = std::time::Instant::now();
        let result = download_og_image(
            "http://169.254.169.254/latest/meta-data/iam/",
            &tmp,
            std::time::Duration::from_secs(5),
        );
        let elapsed = start.elapsed();
        assert_eq!(result, Err(PictureFailed::Gone), "an unsafe target must never be downloaded");
        assert!(
            elapsed < std::time::Duration::from_millis(200),
            "must reject before attempting any connection, not after timing one out: {elapsed:?}"
        );
    }

    // ── og:image decompression-bomb guard ───────────────────────────────

    /// A REAL, validly-encoded, small (well under a megabyte on the wire)
    /// PNG that is nonetheless absurdly wide — the shape a "declared
    /// dimensions far past what a real image needs" bomb takes, but genuinely
    /// decodable if nothing capped it. Deliberately real rather than a
    /// truncated/fake file: a fake one would be rejected by the decode step
    /// regardless of any dimension limit, which would prove nothing about
    /// `MAX_OG_IMAGE_DIMENSION` specifically. Deliberately narrow height (10px)
    /// so the total pixel count — and so `image::Limits::default()`'s
    /// pre-existing 512MiB allocation ceiling — stays far under its own
    /// threshold, isolating THIS cap rather than riding on that one.
    fn absurdly_wide_png_bytes() -> Vec<u8> {
        let width = MAX_OG_IMAGE_DIMENSION * 5;
        let img = image::RgbImage::from_pixel(width, 10, image::Rgb([10, 10, 10]));
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn download_og_image_rejects_a_canvas_over_the_dimension_cap() {
        let bomb = absurdly_wide_png_bytes();
        // Real image, but its declared width alone (5x the cap) already
        // dwarfs anything a real og:image needs — the point of the test.
        let (base, server) = spawn_byte_server(bomb, Some("image/png"));
        let (_site, tmp) = site_moss();
        let result = download_og_image(&format!("{base}/wide.png"), &tmp, std::time::Duration::from_secs(5));
        assert_eq!(result, Err(PictureFailed::Gone), "a canvas over MAX_OG_IMAGE_DIMENSION must be rejected");
        let _ = server.join();
    }

    #[test]
    fn download_og_image_accepts_a_real_image_well_under_the_dimension_cap() {
        // Guards against an over-tight cap breaking the ordinary case.
        let (base, server) = spawn_byte_server(png_bytes(MIN_OG_IMAGE_EDGE, MIN_OG_IMAGE_EDGE), Some("image/png"));
        let (_site, tmp) = site_moss();
        let result = download_og_image(&format!("{base}/cover.png"), &tmp, std::time::Duration::from_secs(5));
        assert!(result.is_ok(), "an ordinary small image must still download");
        let _ = server.join();
    }

    #[tokio::test]
    async fn a_redirect_to_a_private_address_is_refused_not_followed() {
        let mut server = mockito::Server::new_async().await;
        let _m = server
            .mock("GET", "/start")
            .with_status(302)
            .with_header("Location", "http://169.254.169.254/latest/meta-data/")
            .create_async()
            .await;
        let url = format!("{}/start", server.url());
        let err = tokio::task::spawn_blocking(move || get_checked(&url, std::time::Duration::from_secs(5)))
            .await
            .unwrap()
            .expect_err("a redirect to a link-local address must be refused");
        match err {
            crate::system::redirects::RedirectError::Http(ureq::Error::Status(_, resp)) => assert!(resp.status_text().contains("disallowed"), "{}", resp.status_text()),
            other => panic!("expected a refusal, got a transport error: {other}"),
        }
    }

    #[tokio::test]
    async fn a_redirect_to_a_safe_address_is_still_followed() {
        let mut server = mockito::Server::new_async().await;
        let _old = server.mock("GET", "/old").with_status(301).with_header("Location", "/new").create_async().await;
        let _new = server
            .mock("GET", "/new")
            .with_status(200)
            .with_header("content-type", "text/html")
            .with_body("<html><head><title>Moved Here</title></head></html>")
            .create_async()
            .await;
        let url = format!("{}/old", server.url());
        let (_site, tmp) = site_moss();
        let meta = tokio::task::spawn_blocking(move || {
            fetch_link_meta_with_timeout(&url, &tmp, std::time::Duration::from_secs(5))
        })
        .await
        .unwrap();
        assert_eq!(meta.title.as_deref(), Some("Moved Here"));
    }
}
