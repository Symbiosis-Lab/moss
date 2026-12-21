use super::*;
use crate::build::manifest::{keep_articles_for_tests, published_article};
use crate::build::scan::article_map::build_article_map;
use crate::build::types::ParsedDocument;
use crate::moss_paths::MossPaths;

fn pages(count: usize, edited: Option<usize>) -> Vec<ParsedDocument> {
    (0..count).map(|n| ParsedDocument {
        title: format!("Page {n}"),
        source_path: Some(format!("notes/{n}.md")),
        url_path: format!("notes/{n}/index.html"),
        uid: Some(format!("uid{n:04}")),
        content: if Some(n) == edited { format!("Words of page {n}, edited.") } else { format!("Words of page {n}.") },
        html_content: format!("<p>Words of page {n}.</p>"),
        ..Default::default()
    }).collect()
}

fn built(docs: &[ParsedDocument]) -> (ArticleMap, BodyShards) {
    build_article_map(docs, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default())
}

/// A site folder whose last publish, `g1`, kept a map of `count` pages.
fn published(count: usize) -> (tempfile::TempDir, ArticleMap) {
    let dir = tempfile::tempdir().unwrap();
    let (mut map, shards) = built(&pages(count, None));
    store_bodies(dir.path(), &mut map, &shards).unwrap();
    keep_articles_for_tests(dir.path(), "g1", &map).unwrap();
    let config = crate::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
    crate::vault::deployment_state::save_domain_config(&dir.path().to_string_lossy(), &config).unwrap();
    crate::vault::deployment_state::record_site_id(&dir.path().to_string_lossy(), "example").unwrap();
    (dir, map)
}

fn shard_file(dir: &std::path::Path, map: &ArticleMap, url: &str) -> std::path::PathBuf {
    let shard = map.articles[url].body.as_ref().unwrap().shard as usize;
    ObjectStore::new(MossPaths::new(dir).cache_local_objects()).get_path(&map.body_shards[shard]).expect("the shard is stored")
}

#[test]
fn a_one_line_edit_changes_exactly_one_shard() {
    let before = built(&pages(300, None)).0;
    let after = built(&pages(300, Some(42))).0;
    assert_eq!(before.body_shards.len(), after.body_shards.len(), "the shard count does not move");
    assert!(before.body_shards.len() >= MIN_SHARDS);
    let changed: Vec<usize> = (0..before.body_shards.len()).filter(|&i| before.body_shards[i] != after.body_shards[i]).collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(changed[0] as u32, after.articles["notes/42/"].body.as_ref().unwrap().shard);
}

#[test]
fn the_shard_count_is_a_power_of_two_from_sixteen_and_is_kept_in_the_map() {
    assert_eq!([0, 1, 1024, 1025, 10_000].map(shard_count), [16, 16, 16, 32, 256]);
    assert_eq!(built(&pages(5, None)).0.body_shards.len(), 16);
}

#[test]
fn a_published_page_is_read_through_its_shard() {
    let (dir, _) = published(40);
    let page = published_article(dir.path(), "notes/7.md").unwrap().unwrap();
    assert_eq!((page.content.as_str(), page.html_content.as_deref()), ("Words of page 7.", Some("<p>Words of page 7.</p>")));
}

#[test]
fn a_missing_shard_is_an_error_naming_the_generation_never_an_empty_body() {
    let (dir, map) = published(40);
    std::fs::remove_file(shard_file(dir.path(), &map, "notes/7/")).unwrap();
    let error = published_article(dir.path(), "notes/7.md").unwrap_err();
    assert!(error.contains("generation g1") && error.contains("notes/7/"), "{error}");
}

#[test]
fn a_damaged_shard_is_an_error_too() {
    let (dir, map) = published(40);
    std::fs::write(shard_file(dir.path(), &map, "notes/7/"), b"[]").unwrap();
    assert!(published_article(dir.path(), "notes/7.md").unwrap_err().contains("generation g1"));
}

#[test]
fn a_generation_kept_by_the_store_still_answers_after_a_sweep() {
    let (dir, map) = published(40);
    let mp = MossPaths::new(dir.path());
    // Nothing else marks the shards: the sweep keeps them for the generation's map alone.
    std::fs::create_dir_all(mp.generation_dir("g1")).unwrap();
    let token = crate::build::lifecycle::try_begin_cache_gc(&mp).expect("nothing is building");
    crate::build::cache::gc(&mp, &token).unwrap();
    drop(token);
    assert_eq!(published_article(dir.path(), "notes/7.md").unwrap().unwrap().content, "Words of page 7.");
    assert!(map.body_shards.iter().all(|oid| ObjectStore::new(mp.cache_local_objects()).get_path(oid).is_some()));
}

#[test]
fn the_latest_maps_shards_survive_a_sweep_before_any_generation_holds_them() {
    let dir = tempfile::tempdir().unwrap();
    let (mut map, shards) = built(&pages(40, None));
    store_bodies(dir.path(), &mut map, &shards).unwrap();
    let mp = MossPaths::new(dir.path());
    std::fs::create_dir_all(mp.build_dir()).unwrap();
    map.save_linked(&dir.path().join(".moss")).unwrap();
    let token = crate::build::lifecycle::try_begin_cache_gc(&mp).unwrap();
    crate::build::cache::gc(&mp, &token).unwrap();
    let loaded = ArticleMap::load(&dir.path().join(".moss")).unwrap();
    assert_eq!(loaded.body_of(&loaded.articles["notes/3/"]).unwrap().content, "Words of page 3.");
}

#[test]
fn a_generation_sealed_with_its_bodies_inline_still_yields_them() {
    let dir = tempfile::tempdir().unwrap();
    let generations = MossPaths::new(dir.path()).generations_dir();
    std::fs::create_dir_all(&generations).unwrap();
    let old = r#"{"articles":{"notes/a/":{"source_path":"notes/a.md","title":"A","content":"Inline words.","html_content":"<p>Inline words.</p>","url_path":"notes/a/","date":null}}}"#;
    std::fs::write(crate::build::manifest::publish_view::articles_path(&generations, "g1"), old).unwrap();
    let config = crate::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
    crate::vault::deployment_state::save_domain_config(&dir.path().to_string_lossy(), &config).unwrap();
    crate::vault::deployment_state::record_site_id(&dir.path().to_string_lossy(), "example").unwrap();
    let page = published_article(dir.path(), "notes/a.md").unwrap().unwrap();
    assert_eq!((page.content.as_str(), page.html_content.as_deref()), ("Inline words.", Some("<p>Inline words.</p>")));
}

#[test]
fn a_copy_record_keeps_its_text_in_the_shape_it_always_had() {
    use crate::syndication::record::PublishedPost;
    let old = serde_json::json!({
        "article": { "source_path": "a.md", "title": "A", "content": "Kept words.", "html_content": "<p>Kept words.</p>", "url_path": "a/", "date": null, "uid": "u1" },
        "lang": "en"
    });
    let post: PublishedPost = serde_json::from_value(old.clone()).unwrap();
    assert_eq!((post.content.as_str(), post.html_content.as_deref(), post.lang.as_deref()), ("Kept words.", Some("<p>Kept words.</p>"), Some("en")));
    let written = serde_json::to_value(&post).unwrap();
    assert_eq!(written["article"]["content"], "Kept words.");
    assert_eq!(written["article"]["html_content"], "<p>Kept words.</p>");
    assert_eq!(serde_json::from_value::<PublishedPost>(written).unwrap(), post);
}

#[test]
fn whether_a_page_changed_is_known_without_reading_its_shard() {
    use crate::syndication::record::PublishedPost;
    let (dir, mut map) = published(40);
    let post = PublishedPost::new(&map.articles["notes/7/"], &map).unwrap();
    std::fs::remove_file(shard_file(dir.path(), &map, "notes/7/")).unwrap();
    assert!(post.is_copy_of_now(&map.articles["notes/7/"], &map).unwrap(), "the same words, by digest alone");
    let (edited, _) = built(&pages(40, Some(7)));
    map.articles.insert("notes/7/".into(), edited.articles["notes/7/"].clone());
    assert!(!post.is_copy_of_now(&map.articles["notes/7/"], &map).unwrap());
}
