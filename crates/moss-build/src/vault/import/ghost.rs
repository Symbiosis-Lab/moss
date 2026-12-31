//! Ghost exports adapt into the same typed pages, media and destination table
//! as HTML imports. Only allowlisted content fields enter the project.
use std::{collections::HashMap, path::Path};
use serde_json::Value;
use moss_core::{frontmatter_typed::FrontMatter, frontmatter::members::Members, terms::TermClaim};
use super::items::{base_of, write_items, ImportedPages, Progress};
use super::page::{ImportedPage, PageStyle, media::{MediaWriter, Picture}};
use super::source::{ImportOptions, ImportResult};
use super::scrape::{converter::{embed_urls, extract_images_in_markdown, site_link_urls, rewrite_file_links}, fetch::{Downloaded, LINKED_FILE_MAX_BYTES}, scope::UrlScope};
use super::scrape::{crawl_state::{AssetMap, HostPacer}, fetch::{Client, FileProgress}, run::{ScrapeProgress, ScrapeResult, ASSETS_PREFIX, ASSETS_SUBDIR}, writer::PendingPage};
pub(crate) mod bundle;
mod handoff;
mod design;
#[cfg(test)]
mod design_tests;
mod metadata;
mod paid;
pub mod waiting_readers;

pub(crate) async fn import(mut bundle: bundle::Bundle, folder: &Path, options: ImportOptions, client: &Client, held: &mut ImportedPages, progress: Progress<'_>) -> Result<ImportResult, String> {
    let mut scoped = client.clone();
    scoped.cancel = options.cancel.clone();
    let client = &scoped;
    let check_cancelled = || client.check_cancelled();
    check_cancelled()?;
    let root = std::fs::canonicalize(folder).map_err(|e| e.to_string())?;
    if bundle.root().starts_with(&root) || root.starts_with(bundle.root()) {
        return Err("Keep the export bundle outside the destination project".into());
    }
    let mut report = Vec::new();
    let site = bundle.site_url()
        .and_then(|u| url::Url::parse(&u).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some());
    if site.is_none() {
        report.push("The export has no site address; original addresses and remote images could not be recovered.".into());
    }
    let base = base_of(site.as_ref());
    let rows = |key: &str| bundle.data[key].as_array().cloned().unwrap_or_default();
    let posts = rows("posts");
    let tags = rows("tags");
    let users = rows("users");
    let post_tags = rows("posts_tags");
    let post_authors = rows("posts_authors");
    let post_tiers = rows("posts_products");
    let tiers = rows("products");
    let mut gates = paid::Gates::read(&mut bundle)?;
    let users: Vec<_> = users.into_iter().filter(|user| post_authors.iter().any(|link| link["author_id"] == user["id"])).collect();
    let mut pages = Vec::new();
    let mut ids = HashMap::new();
    let mut assets = AssetMap::beside(folder, site.as_ref().map(url::Url::as_str))?;
    let mut pacer = HostPacer::default();
    let mut restricted = 0;
    let mut cover_only = 0;
    let mut publication = design::Publication::default();
    for post in &posts {
        check_cancelled()?;
        let slug = text(&post, "slug").unwrap_or_else(|| text(&post, "id").unwrap_or("post"));
        let source = base.join(&format!("{slug}/")).map_err(|e| e.to_string())?;
        if source.origin() != base.origin() { return Err("Post slug leaves the site's origin".into()); }
        let visibility = text(&post, "visibility").unwrap_or("public");
        if options.capture_ghost_design && post["type"] == "post" && post["status"] == "published" {
            if publication.sample.is_none() && post["visibility"] == "public" {
                publication.sample = Some(source.clone());
            }
            if let (Some(key), Some(day)) = (super::scrape::design::norm_url(source.as_str()), text(post, "published_at").and_then(|date| date.get(..10))) {
                publication.posts.insert(key, day.to_string());
            }
        }
        let access = (visibility == "members").then_some(Members::Subscribers);
        // Any other restricted visibility is gated by the paying members' list.
        let list = (!matches!(visibility, "public" | "members")).then(|| gates.gate(slug, &post, &post_tiers, &tiers, &mut report));
        if visibility != "public" { restricted += 1; }
        let html = text(&post, "html").unwrap_or("");
        if html.is_empty() { report.push(format!("{slug}: the export has no HTML body; saved an empty page.")); }
        let mut page = ImportedPage {
            frontmatter: FrontMatter {
                uid: text(&post, "uuid").map(str::to_string),
                title: text(&post, "title").map(str::to_string),
                date: text(post, "published_at").or_else(|| text(post, "created_at")).map(post_date),
                description: text(&post, "custom_excerpt").map(str::to_string),
                cover: text(&post, "feature_image").map(|s| absolute(s, &base)),
                origin: site.as_ref().map(|_| source.to_string()),
                draft: (text(&post, "status") != Some("published")).then_some(true),
                members: access,
                tags: Some(relations(&post, &post_tags, "tag_id", &tags, "name")),
                author: Some(relations(&post, &post_authors, "author_id", &users, "name")),
                ..Default::default()
            },
            body: convert(html, &base)?,
        };
        localize(&mut page, &mut bundle, folder, &base, client, site.is_some(), &mut assets, &mut pacer, &mut report).await?;
        cover_only += usize::from(page.cover_only());
        // Ghost's feed gives each entry its post id as the guid.
        if let (Some(uid), Some(id)) = (text(&post, "uuid"), text(&post, "id")) {
            ids.insert(source.to_string(), (uid.to_string(), id.to_string()));
        }
        let current_url = site.as_ref().map(|_| source.to_string());
        let record: Vec<(&str, &str)> = list.iter().map(|name| ("access", name.as_str())).collect();
        held.recognise(source.as_str(), text(&post, "uuid"), None);
        pages.push(PendingPage::new(source.as_str(), &page.render_with(&record, PageStyle::Html))?);
        progress(ScrapeProgress {
            pages_scraped: pages.len(),
            pages_total: options.capture_ghost_design.then_some(posts.len()),
            current_url,
            ..Default::default()
        });
    }
    let in_use = |tag: &Value| post_tags.iter().any(|link| link["tag_id"] == tag["id"] && posts.iter().any(|post| post["id"] == link["post_id"]));
    for tag in tags.iter().filter(|v| text(v, "visibility") != Some("internal") && in_use(v)) {
        check_cancelled()?;
        let (Some(slug), Some(name)) = (text(tag, "slug"), text(tag, "name")) else { continue };
        let source = base.join(&format!("tag/{slug}/")).map_err(|e| e.to_string())?;
        if options.capture_ghost_design {
            publication.archives.extend(super::scrape::design::norm_url(source.as_str()));
        }
        let description = text(tag, "description");
        let mut page = ImportedPage {
            frontmatter: FrontMatter {
                title: Some(name.into()),
                tag_page: Some(TermClaim::Name(name.into())),
                cover: text(tag, "feature_image").map(|s| absolute(s, &base)),
                description: description.map(str::to_string),
                origin: site.as_ref().map(|_| source.to_string()),
                ..Default::default()
            },
            body: description.unwrap_or("").into(),
        };
        held.recognise(source.as_str(), None, Some(name));
        localize(&mut page, &mut bundle, folder, &base, client, site.is_some(), &mut assets, &mut pacer, &mut report).await?;
        pages.push(PendingPage::new(source.as_str(), &page.render(PageStyle::Html))?);
    }
    check_cancelled()?;
    let picture = |key| bundle.setting(key).filter(|s| !s.trim().is_empty()).map(|s| absolute(&s, &base));
    let mut home = ImportedPage {
        frontmatter: FrontMatter {
            title: bundle.setting("title"),
            logo: picture("logo"),
            cover: picture("cover_image"),
            description: bundle.setting("description"),
            origin: site.as_ref().map(|_| base.to_string()),
            ..Default::default()
        },
        body: String::new(),
    };
    // With no address, nothing tells an earlier import's home page from the person's own.
    if site.is_none() && folder.join("index.md").exists() {
        report.push("The folder's home page stays as it is; the export's title and description were not added.".into());
    } else {
        localize(&mut home, &mut bundle, folder, &base, client, site.is_some(), &mut assets, &mut pacer, &mut report).await?;
        pages.push(PendingPage::new(base.as_str(), &home.render(PageStyle::Html))?);
    }
    check_cancelled()?;
    let subscribers = handoff::retain(&mut bundle, folder, options.private_members_dir.as_deref())?;
    let rows = metadata::rows(&mut bundle, &users, &mut report)?;
    if restricted > 0 {
        report.push(match restricted {
            1 => "1 restricted post retains its full source; builds publish only its public preview.".into(),
            n => format!("{n} restricted posts retain their full source; builds publish only their public previews."),
        });
    }
    // Commit the gates, pages and ledger together before observing cancellation again.
    check_cancelled()?;
    gates.write(&root, &mut report)?;
    report.extend(super::page::cover_only_line("Feature images", cover_only));
    report.push(match subscribers {
        Some(_) if options.capture_ghost_design => "Reader files were saved privately. Check Subscribers for their status.".into(),
        // Whoever asked for the import says where the files went.
        Some(_) => "Reader files were kept outside the site folder.".into(),
        None => "No reader list was included.".into(),
    });
    for name in ["comments.json", "routes.yaml", "redirects.yaml"] {
        if bundle.read(name)?.is_none() { report.push(format!("The bundle did not include {name}.")); }
    }
    report.push(match bundle.names.iter().any(|n| n.contains("themes/")) {
        true => "The Ghost theme is not a moss theme and was not installed.".into(),
        false => "No Ghost theme was included.".into(),
    });
    report.push("Newsletter settings, tiers and comments are not imported into pages.".into());
    let (mut result, paths) = write_items(folder, site.as_ref(), held, &pages, rows, report, ScrapeResult::default())?;
    metadata::ledger(folder, &paths, &ids)?;
    super::items::pages_ready(&result.scrape, progress);
    check_cancelled()?;
    if options.capture_ghost_design && site.is_some() {
        let written = paths.fresh(&pages);
        if paths.get(base.as_str()).is_some_and(|path| !paths.kept(path)) {
            let capture = design::capture(folder, &base, &publication, &written, client, &mut pacer, &assets);
            let captured = tokio::select! {
                biased;
                _ = options.cancel.cancelled() => return Err("Import cancelled.".into()),
                result = capture => result,
            };
            check_cancelled()?;
            match captured {
                Ok(summary) => result.scrape.chrome = summary,
                Err(_) => result.report.push("The public site design could not be imported. Your pages were saved.".into()),
            }
            if let Some(line) = result.scrape.chrome.line() { result.report.push(line); }
            super::items::write_report(folder, &result.report, &result.scrape)?;
        }
    }
    check_cancelled()?;
    result.subscribers = subscribers;
    Ok(result)
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> { v[key].as_str().filter(|s| !s.is_empty()) }
fn relations(post: &Value, joins: &[Value], foreign: &str, table: &[Value], field: &str) -> Vec<String> {
    let mut links: Vec<_> = joins.iter().filter(|r| r["post_id"] == post["id"]).collect();
    links.sort_by_key(|r| r["sort_order"].as_i64().unwrap_or(0));
    links.iter()
        .filter_map(|r| table.iter().find(|v| v["id"] == r[foreign]))
        .filter_map(|v| text(v, field))
        .filter(|s| !s.starts_with('#'))
        .map(str::to_string)
        .collect()
}
// Database exports use a space. Keep the clock without inventing a time zone.
fn post_date(value: &str) -> String {
    if value.len() >= 19 && value.as_bytes().get(10) == Some(&b' ') && value.as_bytes().get(19).is_none_or(|b| *b == b'.')
        && chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f").is_ok() {
        return value.replacen(' ', "T", 1);
    }
    value.to_string()
}

fn absolute(value: &str, base: &url::Url) -> String {
    let value = value.replace("__GHOST_URL__", base.as_str().trim_end_matches('/'));
    base.join(&value).map(|u| u.to_string()).unwrap_or(value)
}
fn convert(html: &str, base: &url::Url) -> Result<String, String> {
    let marker = moss_core::frontmatter::members::MARKER;
    // Convert the halves separately: HTML converters discard comments.
    html.split(marker).map(|part| {
        let (html, _) = super::widgets::carry_widgets(&part.replace("__GHOST_URL__", base.as_str().trim_end_matches('/')), base);
        super::widgets::html_to_markdown(&html).map_err(|e| e.to_string())
    }).collect::<Result<Vec<_>, _>>().map(|parts| parts.join(&format!("\n\n{marker}\n\n")))
}
async fn localize(
    page: &mut ImportedPage, bundle: &mut bundle::Bundle, folder: &Path, base: &url::Url, client: &Client,
    fetch: bool, assets: &mut AssetMap, pacer: &mut HostPacer, report: &mut Vec<String>,
) -> Result<(), String> {
    let mut images: Vec<Picture> = extract_images_in_markdown(&page.body)
        .into_iter()
        .map(|(raw, alt)| Picture { url: absolute(&raw, base), raw, alt })
        .collect();
    for image in page.frontmatter.cover.iter().chain(&page.frontmatter.logo) {
        images.push(Picture::at(image));
    }
    let dir = folder.join(ASSETS_SUBDIR);
    let downloads = MediaWriter { directory: &dir, prefix: ASSETS_PREFIX, client, referer: Some(base.as_str()) };
    let mut remote = Vec::new();
    for picture in images {
        client.check_cancelled()?;
        let (raw, address) = (picture.raw.clone(), picture.url.clone());
        if assets.is_settled(&raw) { continue; }
        let url = url::Url::parse(&address).ok();
        let local = url.as_ref()
            .filter(|u| u.origin() == base.origin())
            .map(|u| u.path().trim_start_matches('/'))
            .filter(|p| p.starts_with("content/images/"));
        let bytes = match local { Some(name) => bundle.read(name)?, None => None };
        if let Some(bytes) = bytes {
            let extension = Path::new(local.unwrap()).extension().and_then(|e| e.to_str()).unwrap_or("bin");
            let local = downloads.bytes(&address, extension, &bytes)?;
            assets.insert(raw, local);
        } else if fetch {
            remote.push(picture);
        } else {
            report.push("An image was absent from the export and its source address is unknown.".into());
        }
    }
    let mut files = FileProgress::new(remote.len());
    let result = tokio::select! {
        biased;
        _ = client.cancel.cancelled() => return Err("Import cancelled.".into()),
        result = downloads.download(&remote, assets, Some((pacer, &mut files))) => result,
    };
    if result.media_failed > 0 {
        report.push(format!("{} images could not be downloaded; their remote links remain.", result.media_failed));
    }
    let scope = UrlScope::new(base.as_str()).map_err(|e| e.to_string())?;
    for address in site_link_urls(&page.body, base.as_str(), &scope).chain(embed_urls(&page.body)) {
        client.check_cancelled()?;
        if assets.is_settled(&address) { continue; }
        let Ok(url) = url::Url::parse(&address) else { continue };
        let name = url.path().trim_start_matches('/');
        if url.origin() != base.origin() || !(name.starts_with("content/files/") || name.starts_with("content/media/")) { continue; }
        if !super::media::is_linked_content_file_url(&address) {
            assets.keep_remote(address);
            report.push(format!("{name} is an unsupported file type. The original link remains."));
            continue;
        }
        match bundle.read(name) {
            Ok(Some(bytes)) => {
                let extension = Path::new(name).extension().and_then(|ext| ext.to_str()).unwrap_or("bin");
                if let Ok(local) = downloads.bytes(&address, extension, &bytes) {
                    assets.insert(address, local);
                    continue;
                }
            }
            Ok(None) if fetch => {
                let result = tokio::select! {
                    biased;
                    _ = client.cancel.cancelled() => return Err("Import cancelled.".into()),
                    result = downloads.linked(&address, assets, pacer, LINKED_FILE_MAX_BYTES) => result,
                };
                if matches!(result, Ok(Downloaded::Saved(_))) { continue; }
            }
            _ => {}
        }
        assets.keep_remote(address);
        report.push(format!("Could not copy {name}. The original link remains."));
    }
    let map = assets.local_map();
    page.localize(&map);
    page.body = rewrite_file_links(&page.body, base.as_str(), &scope, &map);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ghost_sql_dates_keep_the_clock_in_iso_format() {
        let src = tempfile::tempdir().unwrap();
        let data = serde_json::json!({"posts":[
            {"id":"1","slug":"published","title":"Published","status":"published","published_at":"2026-11-22 22:21:16"},
            {"id":"2","slug":"created","title":"Created","status":"draft","created_at":"2026-11-22 22:21:16.123"},
            {"id":"4","slug":"unknown","title":"Unknown","status":"published","published_at":"unreadable date"},
            {"id":"5","slug":"utc","title":"UTC","status":"published","published_at":"2026-11-22T22:21:16.005Z"},
            {"id":"3","slug":"offset","title":"Offset","status":"published","published_at":"2026-11-22T22:21:16-05:00"}
        ]});
        std::fs::write(src.path().join("export.json"), serde_json::json!({"db":[{"data":data}]}).to_string()).unwrap();
        let out = tempfile::tempdir().unwrap();
        super::super::source::import_source(src.path().to_str().unwrap(), out.path(), ImportOptions::default(), |_| {}).await.unwrap();
        assert!(std::fs::read_to_string(out.path().join("unknown.md")).unwrap().contains("unreadable date"));
        for (slug, time) in [("utc", "22:21:16.005Z"), ("published", "22:21:16"), ("created", "22:21:16.123"), ("offset", "22:21:16-05:00")] {
            let note = std::fs::read_to_string(out.path().join(format!("{slug}.md"))).unwrap();
            assert!(note.contains(&format!("date: \"2026-11-22T{time}\"")), "{note}");
        }
    }

    #[test]
    fn empty_audio_thumbnails_do_not_embed_the_post_in_itself() {
        let html = r#"<div class="kg-audio-card"><img src="" alt="audio-thumbnail" class="kg-audio-thumbnail kg-audio-hide"><audio src="/content/media/tone.wav"></audio><p>Morning bells</p></div>"#;
        let base = url::Url::parse("https://publication.example/").unwrap();
        let body = convert(html, &base).unwrap();
        assert!(body.contains("tone.wav") && body.contains("Morning bells") && !body.contains("audio-thumbnail"), "{body}");
        let visible = html.replace("src=\"\"", "src=\"/content/images/picture.png\"").replace(" kg-audio-hide", "");
        assert!(convert(&visible, &base).unwrap().contains("picture.png"));
        let lazy = convert(r#"<img src=" " data-src="lazy.jpg"><img src="" srcset="wide.jpg 2x">"#, &base).unwrap();
        assert!(lazy.contains("lazy.jpg") && lazy.contains("wide.jpg"), "{lazy}");
    }

    #[tokio::test]
    async fn oversized_media_keeps_its_link_and_the_following_page() {
        let src = tempfile::tempdir().unwrap();
        let root = src.path();
        std::fs::create_dir_all(root.join("content/media")).unwrap();
        std::fs::File::create(root.join("content/media/long.mp4")).unwrap().set_len(129 * 1024 * 1024).unwrap();
        let data = serde_json::json!({"posts":[
            {"id":"1","slug":"film","html":"<video src=\"/content/media/long.mp4\"></video>","title":"Film","status":"published"},
            {"id":"2","slug":"later","html":"<p>After the film.</p><video src=\"/content/media/long.mp4\"></video>","title":"Later","status":"published"}
        ]});
        std::fs::write(root.join("export.json"), serde_json::json!({"db":[{"data":data}]}).to_string()).unwrap();
        let out = tempfile::tempdir().unwrap();
        let result = super::super::source::import_source(root.to_str().unwrap(), out.path(), ImportOptions::default(), |_| {}).await.unwrap();
        assert_eq!(result.report.iter().filter(|line| line.contains("long.mp4")).count(), 1, "{:?}", result.report);
        assert!(std::fs::read_to_string(out.path().join("film.md")).unwrap().contains("/content/media/long.mp4"));
        assert!(std::fs::read_to_string(out.path().join("later.md")).unwrap().contains("After the film."));
    }

    #[tokio::test]
    async fn media_and_file_cards_use_the_export_without_a_site_address() {
        let src = tempfile::tempdir().unwrap();
        let root = src.path();
        for file in ["media/tone.wav", "media/clip.mp4", "files/notes.txt", "files/manual.pdf", "files/code.js"] {
            let path = root.join("content").join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap();
        }
        let html = r#"<audio src="__GHOST_URL__/content/media/tone.wav"></audio><div class="kg-audio-player">0:00</div><video><source src="/content/media/clip.mp4"></video><p><a href="/content/files/notes.txt">Notes</a> <a href="/content/files/manual.pdf#page=2">Manual</a> <a href="/content/files/code.js">Script</a></p>"#;
        let data = serde_json::json!({"posts":[{"id":"1","slug":"cards","html":html,"title":"Cards","status":"published"}]});
        std::fs::write(root.join("export.json"), serde_json::json!({"db":[{"data":data}]}).to_string()).unwrap();
        let out = tempfile::tempdir().unwrap();
        let result = super::super::source::import_source(root.to_str().unwrap(), out.path(), ImportOptions::default(), |_| {}).await.unwrap();
        assert!(result.report.iter().any(|line| line.contains("code.js")), "{:?}", result.report);
        let note = std::fs::read_to_string(out.path().join("cards.md")).unwrap();
        assert_eq!(note.matches("](./assets/imported/").count(), 4, "{note}");
        assert!(!note.contains("0:00"), "{note}");
        assert!(note.contains(".pdf#page=2)") && note.contains("/content/files/code.js"), "{note}");
        let mut contents: Vec<_> = std::fs::read_dir(out.path().join(ASSETS_SUBDIR)).unwrap()
            .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap()).collect();
        contents.sort();
        assert_eq!(contents, ["files/manual.pdf", "files/notes.txt", "media/clip.mp4", "media/tone.wav"]);
    }
}
