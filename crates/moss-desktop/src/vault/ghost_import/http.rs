//! Every Ghost request. A few unauthenticated looks find the admin's origin; the
//! credential-bearing requests then stay on it, never following a redirect.
use reqwest::{header::{HeaderValue, COOKIE, LOCATION, ORIGIN}, Method, StatusCode};
use serde_json::Value;
use super::bundle::Bundle;

pub const SESSION_COOKIE: &str = "ghost-admin-api-session";
const MAX_RESPONSE: usize = 128 * 1024 * 1024;
/// A bare domain typed as http takes three: to https, to `www`, to `*.ghost.io`.
const MAX_REDIRECTS: usize = 3;

pub struct Admin {
    base: url::Url,
    client: reqwest::Client,
    cookie: HeaderValue,
}

fn admin_url(source: &str) -> Result<url::Url, String> {
    crate::scrape::admit_source(source)?;
    let mut url = url::Url::parse(source).map_err(|_| "Invalid Ghost address.")?;
    url.set_path(&format!("{}/ghost/", url.path().trim_end_matches('/')));
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// Where the site's admin answers: `<site>/ghost/`, or the https `/ghost/` its
/// redirects end at (Ghost(Pro) serves a custom domain's admin from `*.ghost.io`).
/// Asked once, before any cookie exists; the answer is the cookie host, every
/// credentialed request's base and the sign-in panel's only origin.
pub async fn resolve_admin(source: &str) -> Result<url::Url, String> {
    let client = crate::system::proxy_reqwest::build_client(|builder| builder
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(30)))
        .map_err(|_| "Could not create the Ghost connection.")?;
    resolve_admin_with(admin_url(source)?, |url| {
        let request = client.get(url);
        async move {
            let response = request.send().await.map_err(|_| "Could not reach the Ghost site.")?;
            let location = response.headers().get(LOCATION).and_then(|value| value.to_str().ok()).map(str::to_owned);
            Ok((response.status(), location))
        }
    }).await
}

/// The rule, apart from the network: every redirect must lead to another https
/// `/ghost/` moss may ask, and at most `MAX_REDIRECTS` are followed. Plain http
/// stays only for a loopback test site in a debug build.
pub(super) async fn resolve_admin_with<F, Fut>(start: url::Url, fetch: F) -> Result<url::Url, String>
where F: Fn(url::Url) -> Fut,
      Fut: std::future::Future<Output = Result<(StatusCode, Option<String>), String>> {
    let mut at = start;
    for _ in 0..=MAX_REDIRECTS {
        let (status, location) = fetch(at.clone()).await?;
        if !status.is_redirection() {
            return Ok(at);
        }
        at = redirect_target(&at, location)?;
    }
    Err("Ghost's admin redirected too many times.".into())
}

fn redirect_target(from: &url::Url, location: Option<String>) -> Result<url::Url, String> {
    let location = location.ok_or("Ghost's admin redirected without saying where.")?;
    let mut target = from.join(&location).map_err(|_| "Ghost's admin redirected to an invalid address.")?;
    target.set_query(None);
    target.set_fragment(None);
    let secure = target.scheme() == "https" || (cfg!(debug_assertions) && is_loopback(&target));
    if !secure || !target.path().ends_with("/ghost/") || !target.username().is_empty() || target.password().is_some() {
        return Err("Ghost's admin redirected somewhere moss will not sign in.".into());
    }
    if target.origin() != from.origin() {
        crate::scrape::admit_source(target.as_str())?;
    }
    Ok(target)
}

fn is_loopback(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Member rows show only the letters someone joined. Use the publication's
/// inventory to distinguish a single newsletter from a subset of several.
fn reader_export(db: &Value, body: &[u8]) -> Result<Vec<u8>, String> {
    let invalid = "Ghost returned an invalid reader list.";
    let mut list: Value = serde_json::from_slice(body).map_err(|_| invalid)?;
    let rows = list["members"].as_array().ok_or(invalid)?;
    let pagination = &list["meta"]["pagination"];
    let complete = pagination.get("next").is_some_and(Value::is_null)
        && pagination["total"].as_u64() == Some(rows.len() as u64);
    if !complete { return Err("Ghost returned an incomplete reader list. Try importing again.".into()); }
    let scope = db.pointer("/db/0/data/newsletters").and_then(Value::as_array)
        .and_then(|all| match all.as_slice() {
            [letter] if letter["status"] == "active" => letter["id"].as_str().filter(|id| !id.trim().is_empty()),
            _ => None,
        });
    list["moss_complete"] = true.into();
    list["moss_single_newsletter_id"] = scope.into();
    serde_json::to_vec(&list).map_err(|_| invalid.into())
}

impl Admin {
    pub fn new(base: url::Url, session: &str) -> Result<Self, String> {
        if session.is_empty() || session.contains([';', '\r', '\n']) {
            return Err("Ghost returned an invalid session cookie.".into());
        }
        let mut cookie = HeaderValue::from_str(&format!("{SESSION_COOKIE}={session}"))
            .map_err(|_| "Ghost returned an invalid session cookie.")?;
        cookie.set_sensitive(true);
        let client = crate::system::proxy_reqwest::build_client(|builder| builder
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(30)))
            .map_err(|_| "Could not create the Ghost connection.")?;
        Ok(Self { base, client, cookie })
    }

    async fn request(&self, method: Method, endpoint: &str) -> Result<(StatusCode, Vec<u8>), String> {
        let url = self.base.join(endpoint).map_err(|_| "Invalid Ghost endpoint.")?;
        if url.origin() != self.base.origin() || !url.path().starts_with(&format!("{}api/admin/", self.base.path())) {
            return Err("Refused a Ghost request outside the admin origin.".into());
        }
        let mut response = self.client.request(method, url)
            .header(ORIGIN, self.base.origin().ascii_serialization())
            .header(COOKIE, self.cookie.clone())
            .send().await.map_err(|_| "The Ghost request failed.")?;
        let status = response.status();
        if status.is_redirection() {
            return Err("Ghost redirected an authenticated request; import stopped.".into());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "Could not read the Ghost response.")? {
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE {
                return Err("The Ghost export is too large to import in this version.".into());
            }
            body.extend_from_slice(&chunk);
        }
        Ok((status, body))
    }

    async fn get(&self, endpoint: &str) -> Result<Option<Vec<u8>>, String> {
        let (status, body) = self.request(Method::GET, endpoint).await?;
        match status {
            StatusCode::OK => Ok(Some(body)),
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => Ok(None),
            StatusCode::UNAUTHORIZED => Err("The Ghost session expired. Sign in again.".into()),
            _ => Err("Ghost could not export this part of the site.".into()),
        }
    }

    pub async fn logout(&self) -> Result<(), String> {
        let (status, _) = self.request(Method::DELETE, "api/admin/session/").await?;
        if status.is_success() || status == StatusCode::UNAUTHORIZED { Ok(()) }
        else { Err("Ghost could not end the session. Its local cookies were cleared.".into()) }
    }

    pub async fn fetch(&self, bundle: &mut Bundle, source: &str) -> Result<(), String> {
        let export = self.get("api/admin/db/").await?.ok_or("This Ghost account cannot export content.")?;
        let json: Value = serde_json::from_slice(&export).map_err(|_| "Ghost returned an invalid export.")?;
        if !json.pointer("/db/0/data/posts").is_some_and(Value::is_array) {
            return Err("Ghost returned an invalid content export.".into());
        }
        bundle.write("export.json", &export)?;
        for (endpoint, filename) in [
            ("api/admin/members/?include=newsletters,labels&limit=all", "members.json"),
            ("api/admin/redirects/download/", "redirects.yaml"),
            ("api/admin/settings/routes/yaml/", "routes.yaml"),
        ] {
            if let Some(bytes) = self.get(endpoint).await? {
                if filename == "members.json" {
                    bundle.write(filename, &reader_export(&json, &bytes)?)?;
                } else {
                    bundle.write(filename, &bytes)?;
                }
            } else {
                bundle.missing.push(filename);
            }
        }
        let mut comments = vec![];
        let mut page = 1;
        let mut comment_bytes = 0usize;
        loop {
            let endpoint = format!("api/admin/comments/?limit=100&page={page}");
            let Some(bytes) = self.get(&endpoint).await? else {
                bundle.missing.push("comments.json");
                break;
            };
            comment_bytes = comment_bytes.saturating_add(bytes.len());
            if comment_bytes > MAX_RESPONSE {
                return Err("Ghost comments exceed this version's import limit.".into());
            }
            let response: Value = serde_json::from_slice(&bytes).map_err(|_| "Ghost returned invalid comments.")?;
            comments.extend(response.get("comments").and_then(Value::as_array).ok_or("Ghost returned invalid comments.")?.iter().cloned());
            match response.pointer("/meta/pagination/next").and_then(Value::as_u64) {
                Some(next) if next > page && next <= 1000 => page = next,
                Some(_) => return Err("Ghost returned invalid comment pagination.".into()),
                None => {
                    bundle.write("comments.json", &serde_json::to_vec(&serde_json::json!({ "comments": comments })).unwrap())?;
                    break;
                }
            }
        }
        if let Some(bytes) = self.get("api/admin/themes/").await? {
            let themes: Value = serde_json::from_slice(&bytes).map_err(|_| "Ghost returned invalid themes.")?;
            let name = themes.get("themes").and_then(Value::as_array)
                .and_then(|all| all.iter().find(|v| v.get("active").and_then(Value::as_bool) == Some(true)))
                .and_then(|v| v.get("name")).and_then(Value::as_str);
            if let Some(name) = name.filter(|n| !n.is_empty() && !n.contains("..") && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))) {
                if let Some(zip) = self.get(&format!("api/admin/themes/{name}/download/")).await? {
                    bundle.write(&format!("themes/{name}.zip"), &zip)?;
                } else {
                    bundle.missing.push("theme");
                }
            } else {
                bundle.missing.push("theme");
            }
        } else {
            bundle.missing.push("theme");
        }
        bundle.write("site.json", &serde_json::to_vec(&serde_json::json!({
            "url": source, "admin_url": self.base.as_str(), "title": json.pointer("/db/0/data/settings")
                .and_then(Value::as_array).and_then(|settings| settings.iter().find(|v| v["key"] == "title"))
                .and_then(|v| v.get("value")).and_then(Value::as_str).unwrap_or_default(),
        })).unwrap())
    }
}

#[cfg(test)]
#[path = "http_tests.rs"]
pub(super) mod tests;
