//! The markdown and rendered HTML of every article, kept outside the article
//! map. They are nine tenths of its bytes and only syndication and the
//! newsletter read them, one article at a time, so the map names them and a
//! reader asks for the one it needs through [`ArticleBodies::get`].
//!
//! Articles are spread by a stable hash into K shards. K is a power of two with
//! about 32 to 64 articles per shard, written into the map as `body_shards` and
//! never recomputed on read. A shard is its articles' bodies sorted by address
//! and stored under its sha256 in this computer's object store, so an edit
//! changes one shard and the others are not written again.
//!
//! Nothing here is read from a synced folder or another computer: the store is
//! `facts/local-objects` and the map is a file of `build.nosync`. A copy record,
//! which does sync, keeps its own body (`PublishedPost`).
//!
//! Shards are stored before the map that names them is written. The sweep that
//! could take a shard in between cannot run then: `cache::gc` needs the cache
//! lease (`lifecycle::try_begin_cache_gc`), which a build holds throughout.

use crate::build::cache::ObjectStore;
use crate::build::scan::article_map::{ArticleInfo, ArticleMap};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MIN_SHARDS: usize = 16;
const ARTICLES_PER_SHARD: usize = 64;

/// Where one article's body is, and what it must hash to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct BodyRef {
    pub shard: u32,
    pub content_sha: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html_sha: Option<String>,
}

/// An article's markdown and its rendered HTML.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArticleBody {
    pub content: String,
    pub html_content: Option<String>,
}

/// An article with its body: what shaping a copy reads.
pub struct BodiedArticle<'a> {
    info: &'a ArticleInfo,
    pub content: &'a str,
    pub html_content: Option<&'a str>,
}

impl std::ops::Deref for BodiedArticle<'_> {
    type Target = ArticleInfo;
    fn deref(&self) -> &ArticleInfo {
        self.info
    }
}

impl<'a> BodiedArticle<'a> {
    pub fn new(info: &'a ArticleInfo, content: &'a str, html_content: Option<&'a str>) -> Self {
        Self { info, content, html_content }
    }
}

impl ArticleBody {
    pub fn of<'a>(&'a self, info: &'a ArticleInfo) -> BodiedArticle<'a> {
        BodiedArticle::new(info, &self.content, self.html_content.as_deref())
    }
}

/// A digest of 128 bits: enough to tell a changed body, and half the bytes of a full hash in a map of thousands.
pub fn digest(text: &str) -> String {
    use std::fmt::Write;
    Sha256::digest(text.as_bytes()).iter().take(16).fold(String::with_capacity(32), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

#[derive(Serialize)]
struct EntryOut<'a> {
    cs: &'a str,
    c: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    hs: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    h: Option<&'a str>,
}

#[derive(Deserialize)]
struct EntryIn {
    cs: String,
    c: String,
    #[serde(default)]
    hs: Option<String>,
    #[serde(default)]
    h: Option<String>,
}

/// One article's body on its way into a shard.
pub(super) struct Pending<'a> {
    /// What spreads articles over shards: the note identity, else the address.
    pub key: &'a str,
    pub content: &'a str,
    pub html: Option<&'a str>,
}

/// The serialized shards of one build, to store before its map is written.
pub struct BodyShards {
    shards: Vec<Vec<u8>>,
}

fn shard_count(articles: usize) -> usize {
    articles.div_ceil(ARTICLES_PER_SHARD).next_power_of_two().max(MIN_SHARDS)
}

fn shard_of(key: &str, count: usize) -> u32 {
    let hash = Sha256::digest(key.as_bytes());
    let head = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]);
    // `count` is a power of two well inside u32.
    (head as usize % count) as u32
}

impl BodyShards {
    /// Shards `bodies` (by address), setting each article's `body` and the
    /// map's `body_shards`.
    pub(super) fn seal(map: &mut ArticleMap, bodies: HashMap<String, Pending<'_>>) -> Self {
        let count = shard_count(bodies.len());
        // (content digest, html digest, content, html), per shard.
        type Entry<'a> = (String, Option<String>, &'a str, Option<&'a str>);
        let mut grouped: Vec<Vec<Entry<'_>>> = (0..count).map(|_| Vec::new()).collect();
        for (url, body) in &bodies {
            let shard = shard_of(body.key, count);
            let (content_sha, html_sha) = (digest(body.content), body.html.map(digest));
            grouped[shard as usize].push((content_sha.clone(), html_sha.clone(), body.content, body.html));
            if let Some(info) = map.articles.get_mut(url) {
                info.body = Some(BodyRef { shard, content_sha, html_sha });
            }
        }
        let shards: Vec<Vec<u8>> = grouped.into_iter().map(|mut group| {
            group.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
            group.dedup_by(|a, b| (&a.0, &a.1) == (&b.0, &b.1));
            let entries: Vec<EntryOut<'_>> = group.iter().map(|(cs, hs, c, h)| EntryOut { cs, c, hs: hs.as_deref(), h: *h }).collect();
            serde_json::to_vec(&entries).unwrap_or_else(|_| b"[]".to_vec())
        }).collect();
        map.body_shards = shards.iter().map(|bytes| ObjectStore::oid_of(bytes)).collect();
        Self { shards }
    }

    pub fn write(&self, store: &ObjectStore) -> Result<(), String> {
        self.shards.iter().try_for_each(|bytes| store.store_bytes(bytes).map(drop))
    }
}

/// Reads the bodies of one article map, from this computer's object store, or
/// from the map's own file when a moss before shards wrote it. A map carries
/// the reader of the place it was loaded from (`ArticleMap::body_of`).
pub struct ArticleBodies {
    store: ObjectStore,
    shards: Vec<String>,
    /// Names the map in an error: the generation, or the latest build.
    label: String,
    /// The file the map was read from, for a map that still holds its bodies inline.
    inline_in: PathBuf,
    loaded: Mutex<HashMap<u32, Arc<Vec<EntryIn>>>>,
    inline: Mutex<Option<Arc<HashMap<String, ArticleBody>>>>,
}

impl ArticleBodies {
    /// The bodies of the latest build's map.
    pub(super) fn latest(mp: &crate::moss_paths::MossPaths, map: &ArticleMap) -> Arc<Self> {
        Self::open(mp, map, "the latest build".to_string(), mp.article_map())
    }

    /// The bodies of the map `generation` kept.
    pub(crate) fn of_generation(mp: &crate::moss_paths::MossPaths, map: &ArticleMap, generation: &str) -> Arc<Self> {
        let file = crate::build::manifest::publish_view::articles_path(&mp.generations_dir(), generation);
        Self::open(mp, map, format!("generation {generation}"), file)
    }

    fn open(mp: &crate::moss_paths::MossPaths, map: &ArticleMap, label: String, inline_in: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            store: ObjectStore::new(mp.cache_local_objects()),
            shards: map.body_shards.clone(),
            label,
            inline_in,
            loaded: Mutex::default(),
            inline: Mutex::default(),
        })
    }

    /// `article`'s body; an error naming the map when it cannot be had, never an empty body.
    pub fn get(&self, article: &ArticleInfo) -> Result<ArticleBody, String> {
        match &article.body {
            Some(at) => self.shard_body(article, at),
            // Old-format arm: a map written before shards holds its bodies inline,
            // and only such a map has empty `body_shards` (a new one has at least
            // `MIN_SHARDS`). Delete it, with `inline` and `inline_in`, only once no
            // retained or deploy-pinned map can still have empty `body_shards`.
            // A release number does not decide that: a pin lasts until the site's
            // next deploy, which may never come.
            None if self.shards.is_empty() => self.inline_body(article),
            None => Err(format!("the article {} has no body recorded in {}", article.url_path, self.label)),
        }
    }

    fn shard_body(&self, article: &ArticleInfo, at: &BodyRef) -> Result<ArticleBody, String> {
        let lost = |why: &str| format!("the body of {} cannot be read from {}: {why}", article.url_path, self.label);
        let oid = self.shards.get(at.shard as usize).ok_or_else(|| lost("the map names no such shard"))?;
        let shard = self.shard(at.shard, oid).map_err(|why| lost(&why))?;
        let entry = shard.binary_search_by(|e| (&e.cs, &e.hs).cmp(&(&at.content_sha, &at.html_sha))).ok().map(|i| &shard[i]).ok_or_else(|| lost("its shard does not hold it"))?;
        if digest(&entry.c) != at.content_sha || entry.h.as_deref().map(digest) != at.html_sha {
            return Err(lost("its shard is damaged"));
        }
        Ok(ArticleBody { content: entry.c.clone(), html_content: entry.h.clone() })
    }

    fn shard(&self, index: u32, oid: &str) -> Result<Arc<Vec<EntryIn>>, String> {
        let mut loaded = self.loaded.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(shard) = loaded.get(&index) {
            return Ok(shard.clone());
        }
        let path = self.store.get_path(oid).ok_or_else(|| format!("shard {oid} is missing or damaged"))?;
        // allow:raw_read a blob the store just verified against its name
        let bytes = std::fs::read(&path).map_err(|e| format!("shard {oid} is unreadable ({e})"))?;
        let shard: Arc<Vec<EntryIn>> = Arc::new(serde_json::from_slice(&bytes).map_err(|e| format!("shard {oid} is malformed ({e})"))?);
        loaded.insert(index, shard.clone());
        Ok(shard)
    }

    fn inline_body(&self, article: &ArticleInfo) -> Result<ArticleBody, String> {
        #[derive(Deserialize)]
        struct Old {
            articles: HashMap<String, OldBody>,
        }
        #[derive(Deserialize)]
        struct OldBody {
            #[serde(default)]
            source_path: String,
            #[serde(default)]
            content: String,
            #[serde(default)]
            html_content: Option<String>,
        }
        let mut cached = self.inline.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if cached.is_none() {
            // allow:raw_read regenerable build output under `.moss/build.nosync/`
            let bytes = std::fs::read(&self.inline_in).map_err(|e| format!("the bodies of {} cannot be read ({e})", self.label))?;
            let old: Old = serde_json::from_slice(&bytes).map_err(|e| format!("the bodies of {} cannot be read ({e})", self.label))?;
            *cached = Some(Arc::new(old.articles.into_values().map(|b| (b.source_path, ArticleBody { content: b.content, html_content: b.html_content })).collect()));
        }
        // By source: the address an article is looked up at may have been moved since.
        cached.as_ref().and_then(|all| all.get(&article.source_path)).cloned()
            .ok_or_else(|| format!("the body of {} is not in {}", article.url_path, self.label))
    }
}

/// The shard oids a map file names, for the sweep that keeps them. `None` when
/// the file is absent; an error when it is there and cannot be read, which would
/// mark less and so delete more.
pub fn shard_oids_in(file: &std::path::Path) -> Result<Option<Vec<String>>, String> {
    #[derive(Deserialize)]
    struct Named {
        #[serde(default)]
        body_shards: Vec<String>,
    }
    // allow:raw_read regenerable build output under `.moss/build.nosync/`
    match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice::<Named>(&bytes).map(|n| Some(n.body_shards)).map_err(|e| format!("{} unreadable ({e})", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} unreadable ({e})", file.display())),
    }
}

impl std::fmt::Debug for ArticleBodies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ArticleBodies({})", self.label)
    }
}

/// Stores `bodies` (address, markdown, HTML) for the articles of `map` in
/// `folder`'s store and names them in the map, as a build does, so a test can
/// stand up a map whose articles have text.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn give_bodies(folder: &std::path::Path, map: &mut ArticleMap, bodies: &[(&str, &str, Option<&str>)]) -> Result<(), String> {
    let keys: Vec<String> = bodies.iter().map(|(url, _, _)| map.articles.get(*url).and_then(|a| a.uid.clone()).unwrap_or_else(|| (*url).to_string())).collect();
    let pending: HashMap<String, Pending<'_>> = bodies.iter().zip(&keys)
        .map(|((url, content, html), key)| ((*url).to_string(), Pending { key, content, html: *html }))
        .collect();
    let shards = BodyShards::seal(map, pending);
    store_bodies(folder, map, &shards)
}

/// Stores `shards`, built beside `map`, in `folder`'s store and makes them the
/// map's bodies, as a build does before it writes the map.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn store_bodies(folder: &std::path::Path, map: &mut ArticleMap, shards: &BodyShards) -> Result<(), String> {
    let mp = crate::moss_paths::MossPaths::new(folder);
    shards.write(&ObjectStore::new(mp.cache_local_objects()))?;
    map.bodies = Some(ArticleBodies::latest(&mp, map));
    Ok(())
}

#[cfg(test)]
#[path = "article_bodies_tests.rs"]
mod tests;
