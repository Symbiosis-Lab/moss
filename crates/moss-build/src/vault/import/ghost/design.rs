//! Signed-in exports stage the site address separately from the database.
//! The public reader never receives the browser session.
use std::{collections::{HashMap, HashSet}, path::Path};
use url::Url;
use super::super::scrape::{
    crawl_state::HostPacer,
    crawler::{host_of, looks_like_html_page},
    design::{capture_site_chrome, fetch_sheets, Capture, ChromeSummary, HomePage},
    fetch::{fetch_page, observe_pace, Client},
    scope::{is_within_scope, UrlScope},
};

async fn public_page(url: &Url, scope: &UrlScope, client: &Client, pacer: &mut HostPacer) -> Option<String> {
    let address = url.as_str();
    if !is_within_scope(scope, address) { return None; }
    let host = host_of(address);
    pacer.wait(&host).await;
    let response = fetch_page(address, client, Some(scope)).await;
    observe_pace(pacer, &host, &response);
    let (html, kind, landed) = response.ok()?;
    // A private Ghost publication can redirect to a password page on the same site.
    if !is_within_scope(scope, &landed) || Url::parse(&landed).ok()?.path() != url.path() { return None; }
    looks_like_html_page(&kind, &html).then_some(html)
}

#[derive(Default)]
pub(super) struct Publication {
    pub sample: Option<Url>,
    pub posts: HashMap<String, String>,
    pub archives: HashSet<String>,
}

pub(super) async fn capture(
    out_dir: &Path, base: &Url, publication: &Publication, written: &HashMap<String, String>,
    client: &Client, pacer: &mut HostPacer, assets: &super::AssetMap,
) -> Result<ChromeSummary, String> {
    let scope = UrlScope::new(base.as_str()).map_err(|e| e.to_string())?;
    let html = public_page(base, &scope, client, pacer).await.ok_or("Home page unavailable")?;
    let home = HomePage { url: base.to_string(), html, is_start: true };
    let listed = super::super::scrape::design::export_feed(&home.html, base, &publication.posts, &publication.archives);
    let post = match publication.sample.as_ref() {
        Some(url) => public_page(url, &scope, client, pacer).await,
        None => None,
    };
    let sheets = fetch_sheets(&home, client, pacer).await;
    capture_site_chrome(&Capture {
        out_dir, client, home: &home, sheets: &sheets, keep_title: true, assets: Some(assets), listed: listed.as_ref(), post: post.as_deref(), written, menu: &[],
        newsletter: true,
    }, pacer).await
}
