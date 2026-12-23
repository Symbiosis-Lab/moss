//! Which pages a Live verdict has to find current on the public address, and
//! whether a body fetched there is the page this folder published.
//!
//! Pure apart from reading the publish record; the fetch is the app's.
//!
//! "Current" is the record's own hash of the page. A generation marker in the
//! page would change every page of every site on each publish, and a status or
//! a `Last-Modified` header cannot tell an old copy from a new one. The host's
//! edge edits HTML on the way out, so its edits are undone before hashing:
//! each is an insertion or a reversible encoding, and nothing else may differ.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::build::assets::paths::compute_binary_hash;
use crate::build::manifest::change_set::PublishedSnapshot;
use crate::build::served_path::served_address;
use crate::vault::import::scrape::extractor::email_protection;

/// One page the public address must serve as published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnconfirmedPage {
    /// The address a visitor opens, with its leading slash.
    pub address: String,
    /// The page's hash as published.
    hash: String,
}

impl UnconfirmedPage {
    /// Is `body`, as the public address served it, this page?
    pub fn is_served_by(&self, body: &[u8]) -> bool {
        compute_binary_hash(body) == self.hash
            || std::str::from_utf8(body)
                .is_ok_and(|html| compute_binary_hash(without_edge_edits(html).as_bytes()) == self.hash)
    }
}

/// The pages of the folder's last publish to `site_id` that no Live verdict
/// covers yet. Empty once that publish was confirmed.
pub fn unconfirmed_pages(folder: &Path, site_id: &str) -> Vec<UnconfirmedPage> {
    let Some(record) = super::publish_record_for(folder, site_id) else { return Vec::new() };
    if is_confirmed(folder, &record) {
        return Vec::new();
    }
    record
        .unconfirmed_pages
        .iter()
        .filter_map(|output| {
            let entry = record.files.get(output)?;
            let hash = entry.split_once(':').map_or(entry.as_str(), |(_mode, hash)| hash);
            Some(UnconfirmedPage { address: served_address(output), hash: hash.to_string() })
        })
        .collect()
}

/// The output paths the new record owes a check: every page whose published
/// bytes differ from `prev`, and every page `prev` still owed. Without the
/// second half a later publish of another page would bury a page whose old
/// copy is still being served.
pub(crate) fn owed_pages(
    folder: &Path,
    prev: Option<&PublishedSnapshot>,
    pages: &HashMap<String, String>,
    files: &HashMap<String, String>,
) -> BTreeSet<String> {
    let still_owed = prev.filter(|p| !p.unconfirmed_pages.is_empty() && !is_confirmed(folder, p)).map(|p| &p.unconfirmed_pages);
    pages
        .values()
        .filter(|output| output.ends_with(".html"))
        .filter(|output| {
            files.get(*output).is_some_and(|entry| {
                prev.and_then(|p| p.files.get(*output)) != Some(entry) || still_owed.is_some_and(|owed| owed.contains(*output))
            })
        })
        .cloned()
        .collect()
}

fn is_confirmed(folder: &Path, record: &PublishedSnapshot) -> bool {
    crate::build::site_config::get_domain_config(&folder.to_string_lossy())
        .is_ok_and(|config| config.last_verified_generation == Some(record.live_generation_id()))
}

static SCRIPT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<script\b.*?</script>").unwrap());
static HIDDEN_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/cdn-cgi/l/email-protection#([0-9a-f]+)").unwrap());
static HIDDEN_TEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<(?:a|span)\b[^>]*\bdata-cfemail="([0-9a-f]+)"[^>]*>[^<]*</(?:a|span)>"#).unwrap()
});

/// `html` without what the edge wrote into it: scripts it serves itself, and
/// email addresses it hides from scrapers. An address that does not decode is
/// left as served, so the page reads as not current.
fn without_edge_edits(html: &str) -> String {
    let html = SCRIPT.replace_all(html, |script: &Captures| {
        if script[0].contains("/cdn-cgi/") { String::new() } else { script[0].to_string() }
    });
    let html = HIDDEN_LINK.replace_all(&html, |link: &Captures| {
        address(&link[1]).map_or_else(|| link[0].to_string(), |address| format!("mailto:{address}"))
    });
    HIDDEN_TEXT.replace_all(&html, |text: &Captures| address(&text[1]).unwrap_or_else(|| text[0].to_string())).into_owned()
}

/// The decoded address, spelled as moss writes it into HTML.
fn address(hex: &str) -> Option<String> {
    email_protection::decode(hex).map(|address| address.replace("&amp;", "&").replace('&', "&amp;"))
}

#[cfg(test)]
#[path = "public_pages_tests.rs"]
mod tests;
