//! Which version of its page a copy carries. A copy links to the live page, so
//! it says what that page says, whatever the folder says now.

use std::collections::HashMap;
use std::path::Path;

use crate::syndication::record::{CopyRecord, PublishedPost};
use crate::syndication::shape::ShapeOptions;
use crate::build::manifest::{published_pages, PublishedPages};
use crate::build::scan::article_map::{ArticleInfo, ArticleMap};
use crate::plugins::manager::copies::host_of;

/// The latest build and the last publish, read once for a run.
pub(super) struct Pages<'a> {
    latest: &'a ArticleMap,
    by_uid: &'a HashMap<String, &'a ArticleInfo>,
    /// `None` where this computer does not hold that publish.
    live: Option<PublishedPages>,
    /// The hosts the publish is served at.
    hosts: Vec<String>,
}

/// A post with the build it is in, which says its language, the site's name
/// and which formulas were drawn.
pub(super) struct Page<'a> {
    pub published: PublishedPost,
    /// For the log.
    pub from: &'static str,
    map: &'a ArticleMap,
    files: Option<&'a Path>,
}

impl<'a> Pages<'a> {
    pub fn read(folder: &Path, latest: &'a ArticleMap, by_uid: &'a HashMap<String, &'a ArticleInfo>) -> Self {
        let config = crate::build::site_config::get_domain_config(&folder.to_string_lossy()).unwrap_or_default();
        let hosts = match config.onion_host() {
            // An onion publish is not what the site's domain serves.
            Some(onion) => vec![onion],
            None => [&config.domain, &config.site_url, &config.last_deployment_url].into_iter().flatten().filter_map(|a| site_host(a)).collect(),
        };
        Self { latest, by_uid, live: published_pages(folder), hosts }
    }

    /// The page `record`'s copy carries, at `site`. `fresh`: no attempt that
    /// may have reached the network is being finished. Such an attempt goes on
    /// with the post it began with: its key is the same, so the network may
    /// answer with the first copy whatever it is sent now.
    ///
    /// `None` where the site does not serve the page. The folder's own build
    /// answers only where no publish is known and the record keeps no post.
    ///
    /// An error where the page's text cannot be read from the build that holds it.
    pub fn of(&'a self, record: &CopyRecord, site: &str, fresh: bool) -> Result<Option<Page<'a>>, String> {
        let live = self.live.as_ref();
        let kept = record.post.as_deref().filter(|_| !(fresh && live.is_some() && self.serves(site)));
        let mut page = match (kept, live) {
            (Some(post), _) => Page { published: post.clone(), from: "its record", map: self.latest, files: None },
            (None, Some(live)) => {
                let Some(article) = live.articles().find(|a| a.uid.as_ref() == Some(&record.uid)) else { return Ok(None) };
                Page { published: PublishedPost::new(article, live.map())?, from: "the last publish", map: live.map(), files: Some(live.files()) }
            }
            (None, None) => {
                let Some(article) = self.by_uid.get(&record.uid) else { return Ok(None) };
                Page { published: PublishedPost::new(article, self.latest)?, from: "the latest build", map: self.latest, files: None }
            }
        };
        // The copy's address is written into the file where it is now.
        if let Some(now) = self.by_uid.get(&record.uid) {
            page.published.article.source_path.clone_from(&now.source_path);
        }
        Ok(Some(page))
    }

    /// The page `record`'s copy carries when the folder's page would make another copy.
    pub fn behind(&'a self, record: &CopyRecord, site: &str) -> Result<Option<Page<'a>>, String> {
        match self.of(record, site, true)? {
            Some(page) => Ok(self.ahead_of(&page, &record.uid)?.then_some(page)),
            None => Ok(None),
        }
    }

    /// Whether the folder's page would make another copy than `page`. The
    /// texts are compared by digest, so no body is read for the folder's page.
    pub fn ahead_of(&self, page: &Page<'_>, uid: &str) -> Result<bool, String> {
        self.by_uid.get(uid).map_or(Ok(false), |now| page.published.is_copy_of_now(now, self.latest).map(|same| !same))
    }

    /// Whether `site` is an address of the target the last publish went to.
    fn serves(&self, site: &str) -> bool {
        site_host(site).is_some_and(|host| self.hosts.contains(&host))
    }
}

impl Page<'_> {
    pub fn shape(&self, config: &crate::config::ConfigFile, folder: &Path, channel: &str) -> ShapeOptions {
        let mut shape = ShapeOptions::new(config, folder, self.map, &self.published.article, channel, self.published.lang.as_deref());
        if let Some(files) = self.files {
            shape.output = Some(files.to_path_buf());
        }
        shape
    }
}

/// An address's host; a site answers with and without `www.`.
fn site_host(address: &str) -> Option<String> {
    host_of(address).map(|h| h.strip_prefix("www.").map(str::to_string).unwrap_or(h))
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
