//! Put a home page's chrome facts where moss looks for them, each only where
//! the folder does not already have its own.
//!
//! - the site name becomes the home note's `title:` (moss takes the site's
//!   title and brand from there); the title it replaces moves to `description:`
//!   when the note has none
//! - the navigation is `nav: true` plus an `order:` on the pages it links to,
//!   which is how moss builds its nav bar and orders it
//! - the logo is the home note's `logo:`, the footer is `footer.md` at the
//!   site root, the icon is `assets/favicon.<ext>`

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use super::super::crawl_state::HostPacer;
use moss_core::page::nav::is_navigational_page;
use crate::build::media::decode::sniff_decode_bytes;
use super::super::crawler::host_of;
use super::super::fetch::{fetch_raw_bytes, hash_url, observe_pace, MAX_RAW_FETCH_BYTES};
use crate::vault::import::page::{with_fields_absent, with_title, write_note};
use super::super::run::ASSETS_SUBDIR;
use moss_core::frontmatter_typed::FrontMatter;
use super::super::writer::rewrite_links;
use super::facts::{is_generic_title, norm_url, Facts, Icon, IconKind, NavEntry};
use super::{Capture, ChromePart, ChromeSummary};

/// Image types a logo is written as, read from its bytes; an ICO is a
/// favicon, not a logo.
const LOGO_EXTENSIONS: &[&str] = &["svg", "png", "jpg", "gif", "webp"];

pub(super) async fn apply(
    capture: &Capture<'_>,
    facts: &Facts,
    grid_feed: bool,
    pacer: &mut HostPacer,
) -> Result<ChromeSummary, String> {
    let mut summary = ChromeSummary { ran: true, ..Default::default() };
    let home_key = norm_url(&capture.home.url);
    let home_note = home_key.as_ref().and_then(|k| capture.written.get(k));

    let home = home_note.map(String::as_str);
    let targets = menu_targets(capture.written, &facts.nav, capture.menu, home);
    capture.client.check_cancelled()?;
    write_nav(capture, &targets, home, &mut summary)?;
    if let (true, Some(rel)) = (capture.home.is_start, home_note) {
        write_home_note(capture, facts, grid_feed, rel, pacer, &mut summary).await?;
    }
    capture.client.check_cancelled()?;
    write_footer(capture, facts, &mut summary)?;
    write_favicon(capture, facts, pacer, &mut summary).await;
    Ok(summary)
}

fn read_note(out_dir: &Path, rel: &str) -> Result<String, String> {
    // allow:raw_read the importer's own output, written moments ago in this run — not a cloud-evictable vault input
    fs::read_to_string(out_dir.join(rel)).map_err(|e| format!("Failed to read {rel}: {e}"))
}

fn rewrite_note(out_dir: &Path, rel: &str, content: &str) -> Result<(), String> {
    // allow:raw_write the importer rewrites a note it wrote moments ago in this run, adding the site chrome only the finished crawl can place
    fs::write(out_dir.join(rel), content).map_err(|e| format!("Failed to write {rel}: {e}"))
}

/// A download can outlive an edit. Recheck the source after the await,
/// then replace it atomically so a failed write cannot truncate the original.
pub(super) fn save_if_unchanged(path: &Path, original: Option<&str>, content: &str) -> Result<bool, String> {
    let save = || -> io::Result<bool> {
        let Some(original) = original else {
            return match create_file(path, content.as_bytes()) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
                result => result.map(|()| true),
            };
        };
        // allow:raw_read recheck the source after fetching the design
        match fs::read_to_string(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Ok(current) if current != original => return Ok(false),
            Err(e) => return Err(e),
            _ => {}
        }
        crate::infra::atomic_write::write_atomic(path, content).map_err(io::Error::other)?;
        Ok(true)
    };
    save().map_err(|e| format!("Failed to update {}: {e}", path.display()))
}

/// An asset or stylesheet that arrived during the download belongs to the author.
pub(super) fn create_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    create_complete(path, |file| file.write_all(bytes))
}

fn create_complete(path: &Path, fill: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or(ErrorKind::InvalidInput)?)?;
    fill(temp.as_file_mut())?;
    temp.persist_noclobber(path).map(|_| ()).map_err(|e| e.error)
}

fn has_key(content: &str, key: &str) -> bool {
    moss_core::frontmatter::frontmatter_map(content).contains_key(key)
}

/// A source's menu over pages written without a home page to read one from
/// (a WordPress export whose site could not be reached).
pub(super) fn write_menu(capture: &Capture<'_>) -> Result<(), String> {
    let targets = nav_targets(capture.written, capture.menu, None);
    write_nav(capture, &targets, None, &mut ChromeSummary::default())
}

/// A written page a menu links to, and the words the menu gives it.
struct NavTarget<'a> {
    rel: &'a str,
    label: &'a str,
}

/// The page's own menu first; a source's menu (a WordPress export's) when the page shows none.
fn menu_targets<'a>(written: &'a HashMap<String, String>, nav: &'a [NavEntry], menu: &'a [NavEntry], home_note: Option<&str>) -> Vec<NavTarget<'a>> {
    let targets = nav_targets(written, nav, home_note);
    if targets.len() < 2 && !menu.is_empty() { nav_targets(written, menu, home_note) } else { targets }
}

/// The files [`apply`] would make the nav bar of, if `written` were the pages there.
pub(super) fn nav_bar(written: &HashMap<String, String>, nav: &[NavEntry], menu: &[NavEntry], home_note: Option<&str>) -> HashSet<String> {
    let targets = menu_targets(written, nav, menu, home_note);
    if targets.len() < 2 { return HashSet::new(); }
    targets.iter().map(|target| target.rel.to_string()).collect()
}

/// The written pages a menu links to, in its order, home excluded.
fn nav_targets<'a>(written: &'a HashMap<String, String>, nav: &'a [NavEntry], home_note: Option<&str>) -> Vec<NavTarget<'a>> {
    let mut targets: Vec<NavTarget<'a>> = Vec::new();
    for entry in nav {
        let Some(rel) = norm_url(&entry.url).and_then(|k| written.get(&k)) else {
            continue;
        };
        if Some(rel.as_str()) != home_note && !targets.iter().any(|t| t.rel == rel) {
            targets.push(NavTarget { rel, label: &entry.label });
        }
    }
    targets
}

/// `nav: true` and an ascending `order:` on each of `targets`, in order, and
/// `nav_label:` where the menu's words are not the page's title. Fewer than
/// two is not a nav bar.
fn write_nav(
    capture: &Capture<'_>,
    targets: &[NavTarget<'_>],
    home_note: Option<&str>,
    summary: &mut ChromeSummary,
) -> Result<(), String> {
    if targets.len() < 2 {
        // No menu to copy, but moss would still list every root-level page.
        return opt_out_of_auto_nav(capture, targets, home_note);
    }
    for NavTarget { rel, label } in targets {
        let content = read_note(capture.out_dir, rel)?;
        // An author's `nav` or `order` (or its older name `weight`) stands:
        // writing the other half over it would break the order they chose.
        if ["nav", "order", "weight"].iter().any(|key| has_key(&content, key)) {
            continue;
        }
        let title = moss_core::frontmatter::frontmatter_map(&content).get("title").and_then(moss_core::frontmatter::value_as_string);
        let label = label.trim();
        let nav_label = (!label.is_empty() && title.as_deref().map(str::trim) != Some(label)).then(|| label.to_string());
        let fields = FrontMatter { nav: Some(true), order: Some((summary.nav_items + 1) as i32), nav_label, ..Default::default() };
        if let Some(next) = with_fields_absent(&content, &fields) {
            rewrite_note(capture.out_dir, rel, &next)?;
            summary.nav_items += 1;
        }
    }
    summary.nav = if summary.nav_items > 0 { ChromePart::Written } else { ChromePart::LeftUnchanged };
    if summary.nav_items > 0 {
        opt_out_of_auto_nav(capture, targets, home_note)?;
    }
    Ok(())
}

/// moss puts every root-level page of a site with content folders in its nav
/// bar unless the page says otherwise, so the pages the home page's menu does
/// not show are written `nav: false`, or the rendered menu would be longer than
/// the original. The candidate test is moss's own.
fn opt_out_of_auto_nav(
    capture: &Capture<'_>,
    targets: &[NavTarget<'_>],
    home_note: Option<&str>,
) -> Result<(), String> {
    let has_content_folders = capture.written.values().any(|rel| rel.contains('/'));
    for rel in capture.written.values() {
        let stem = Path::new(rel).file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let is_home = Some(rel.as_str()) == home_note;
        let auto = is_navigational_page(!rel.contains('/'), is_home, stem, has_content_folders);
        if !auto || targets.iter().any(|t| t.rel == rel) {
            continue;
        }
        let content = read_note(capture.out_dir, rel)?;
        if let Some(next) = with_fields_absent(&content, &FrontMatter { nav: Some(false), ..Default::default() }) {
            rewrite_note(capture.out_dir, rel, &next)?;
        }
    }
    Ok(())
}

/// Site name as `title:`, the title it replaces as `description:` (only when
/// absent), and the logo as `logo:` (only when absent), in one rewrite.
async fn write_home_note(
    capture: &Capture<'_>,
    facts: &Facts,
    grid_feed: bool,
    rel: &str,
    pacer: &mut HostPacer,
    summary: &mut ChromeSummary,
) -> Result<(), String> {
    let original = read_note(capture.out_dir, rel)?;
    let mut content = original.clone();
    let mut fields = FrontMatter::default();

    if facts.fluid_columns && moss_core::frontmatter::body(&original).lines().any(|line| line.starts_with(":::grid ")) {
        fields.content_width = Some("full".into());
    }
    if grid_feed && !has_key(&original, "children") {
        fields.children_style = Some("grid".into());
    }
    let former = moss_core::frontmatter::frontmatter_map(&original)
        .get("title")
        .and_then(moss_core::frontmatter::value_as_string)
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    if let Some(name) = facts.site_name.as_deref().filter(|n| !capture.keep_title && !n.is_empty() && *n != former) {
        if let Some(next) = with_title(&content, name) {
            content = next;
            if !is_generic_title(&former, name) {
                fields.description = Some(former.clone());
            }
        }
    }

    if has_key(&original, "logo") {
        if facts.logo.is_some() {
            summary.logo = ChromePart::LeftUnchanged;
        }
    } else if let Some(url) = &facts.logo {
        if let Some(file) = download_logo(url, capture, pacer).await {
            fields.logo = Some(format!("./{ASSETS_SUBDIR}/{file}"));
            summary.logo = ChromePart::Written;
        }
    }

    if let Some(next) = with_fields_absent(&content, &fields) {
        content = next;
    }
    if let Some(with_hero) = opening_hero(capture, facts, &content) {
        content = with_hero;
    }
    if content != original {
        capture.client.check_cancelled()?;
        if !save_if_unchanged(&capture.out_dir.join(rel), Some(&original), &content)? && fields.logo.is_some() {
            summary.logo = ChromePart::LeftUnchanged;
        }
    }
    Ok(())
}

/// Reuse only the file saved for this cover. A different sharing image,
/// a failed download or an introduction already in the body stays as it is.
fn opening_hero(capture: &Capture<'_>, facts: &Facts, note: &str) -> Option<String> {
    let (src, text) = facts.hero.as_ref()?;
    let assets = capture.assets?;
    let file = assets.local(src).or_else(|| assets.local(&crate::vault::import::media::original_media_url(src)?))?;
    let cover = moss_core::frontmatter::frontmatter_map(note).get("cover").and_then(moss_core::frontmatter::value_as_string)?;
    let body = moss_core::frontmatter::body(note);
    if cover.trim_start_matches("./") != file.trim_start_matches("./") || body.contains(text) || body.contains(&cover) || body.contains(":::hero") {
        return None;
    }
    let head = note.strip_suffix(body)?;
    let image = moss_core::resolve::fuzzy_path::escape_md_destination(&cover, false);
    let mut title = String::new();
    for c in text.chars() {
        if matches!(c, '\\' | '[' | ']' | '*' | '_' | '`' | '<' | '>' | '#') { title.push('\\'); }
        title.push(c);
    }
    Some(format!("{head}\n:::hero {{mobile=overlay}}\n![]({image})\n# {title}\n:::\n\n{}", body.trim_start()))
}

async fn download_logo(url: &str, capture: &Capture<'_>, pacer: &mut HostPacer) -> Option<String> {
    let bytes = match source_bytes(url, capture, pacer).await {
        Ok(b) => b,
        Err(e) => {
            log::warn!("import: logo {} could not be read: {e}", shown(url));
            return None;
        }
    };
    let Some(ext) = sniff(&bytes).map(|s| s.extension()).filter(|e| LOGO_EXTENSIONS.contains(e)) else {
        log::warn!("import: logo {} is not an image type; skipped", shown(url));
        return None;
    };
    capture.client.check_cancelled().ok()?;
    let file = format!("{}.{ext}", hash_url(url));
    let dir = capture.out_dir.join(ASSETS_SUBDIR);
    // allow:raw_write the author's own source content, not `.moss/build.nosync/` output — the site's logo file
    match fs::create_dir_all(&dir).and_then(|()| create_file(&dir.join(&file), &bytes)) {
        Ok(()) => Some(file),
        // allow:raw_read only reuse an identical, complete source logo
        Err(e) if e.kind() == ErrorKind::AlreadyExists && fs::read(dir.join(&file)).is_ok_and(|saved| saved == bytes) => Some(file),
        Err(e) => {
            log::warn!("import: logo write failed: {e}");
            None
        }
    }
}

fn write_footer(capture: &Capture<'_>, facts: &Facts, summary: &mut ChromeSummary) -> Result<(), String> {
    let Some(markdown) = &facts.footer else { return Ok(()) };
    let markdown = rewrite_links(markdown, &capture.home.url, "footer.md", capture.written, &Default::default(), None);
    place_footer(capture.out_dir, &markdown, summary)?;
    Ok(())
}

/// What `place_footer` left in the folder.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Placed {
    Written,
    /// The folder already had a `footer.md`, which stays; `same` when it
    /// says what this site's footer says.
    Existing { same: bool },
    /// There was nothing to write.
    Nothing,
}

/// Write `footer.md` unless the folder already has one, which is compared
/// with this site's. A footer this run wrote stays reported as written.
pub(super) fn place_footer(out_dir: &Path, markdown: &str, summary: &mut ChromeSummary) -> Result<Placed, String> {
    if markdown.trim().is_empty() {
        return Ok(Placed::Nothing);
    }
    let path = out_dir.join("footer.md");
    if path.exists() {
        // allow:raw_read the folder's own footer, read to compare, never changed here
        let mine = fs::read_to_string(&path).map_err(|e| format!("Failed to read footer.md: {e}"))?;
        let same = super::repeated_tail::same_blocks(&mine, markdown);
        if summary.footer != ChromePart::Written {
            summary.footer = if same { ChromePart::LeftUnchanged } else { ChromePart::Differs };
        }
        return Ok(Placed::Existing { same });
    }
    write_note(out_dir, "footer.md", markdown)?;
    summary.footer = ChromePart::Written;
    Ok(Placed::Written)
}

fn has_favicon(out_dir: &Path) -> bool {
    fs::read_dir(out_dir.join("assets")).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.path().file_stem().is_some_and(|s| s == "favicon"))
    })
}

/// What the bytes are, whatever the link declared: a 404 page served with a
/// 200, or a stray HTML shell, is none of these and not an icon.
#[derive(Debug, PartialEq, Eq)]
enum Sniffed {
    /// Written as-is under the extension its kind names.
    Icon(IconKind),
    /// WebP, JPEG or GIF, with its extension: an icon is decoded and written
    /// as a PNG, a logo is written as it is.
    Raster(&'static str),
}

impl Sniffed {
    fn extension(&self) -> &'static str {
        match self {
            Sniffed::Icon(kind) => kind.extension(),
            Sniffed::Raster(ext) => ext,
        }
    }
}

fn sniff(bytes: &[u8]) -> Option<Sniffed> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some(Sniffed::Icon(IconKind::Png));
    }
    if bytes.starts_with(&[0, 0, 1, 0]) {
        return Some(Sniffed::Icon(IconKind::Ico));
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(Sniffed::Raster("gif"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Sniffed::Raster("jpg"));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(Sniffed::Raster("webp"));
    }
    // `<svg` must open the document: only a BOM, whitespace, comments, an XML
    // prolog and a doctype may come first, all within the first KB.
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let mut rest = head.trim_start_matches('\u{FEFF}').trim_start();
    while rest.starts_with("<?") || rest.starts_with("<!") {
        rest = rest.split_once('>')?.1.trim_start();
    }
    rest.starts_with("<svg").then_some(Sniffed::Icon(IconKind::Svg))
}

/// The bytes to write for a fetched favicon and the kind they are written as,
/// or `None` when they are not an icon moss can use or a raster will not decode.
fn icon_to_write(bytes: Vec<u8>) -> Option<(Vec<u8>, IconKind)> {
    match sniff(&bytes)? {
        Sniffed::Icon(kind) => Some((bytes, kind)),
        Sniffed::Raster(_) => {
            // Decoding is bounded by the same allocation ceiling as every other
            // image decode in moss-build (media/decode.rs).
            let img = sniff_decode_bytes(&bytes).ok()?;
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png).ok()?;
            Some((out.into_inner(), IconKind::Png))
        }
    }
}

/// The bytes a `data:` URL carries, base64 or percent-encoded.
fn decode_data_url(url: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let (header, data) = url.strip_prefix("data:")?.split_once(',')?;
    if header.split(';').any(|p| p.eq_ignore_ascii_case("base64")) {
        let data: String = urlencoding::decode(data).ok()?.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD.decode(data).ok()
    } else {
        Some(urlencoding::decode_binary(data.as_bytes()).into_owned())
    }
}

/// An image's bytes: decoded from a `data:` URL, or fetched, both capped at
/// the same size.
async fn source_bytes(url: &str, capture: &Capture<'_>, pacer: &mut HostPacer) -> Result<Vec<u8>, String> {
    if url.starts_with("data:") {
        let bytes = decode_data_url(url).ok_or_else(|| "the data: URL does not decode".to_string())?;
        if bytes.len() > MAX_RAW_FETCH_BYTES {
            return Err(format!("the data: URL exceeds {MAX_RAW_FETCH_BYTES} bytes"));
        }
        return Ok(bytes);
    }
    let host = host_of(url);
    pacer.wait(&host).await;
    let result = fetch_raw_bytes(url, capture.client).await;
    observe_pace(pacer, &host, &result);
    result.map_err(|e| e.to_string())
}

/// A source URL as a warning names it; a `data:` URL is too long to print.
fn shown(url: &str) -> &str {
    if url.starts_with("data:") { "written inline as a data: URL" } else { url }
}

async fn write_favicon(
    capture: &Capture<'_>,
    facts: &Facts,
    pacer: &mut HostPacer,
    summary: &mut ChromeSummary,
) {
    let Some(Icon { url, .. }) = &facts.favicon else { return };
    if has_favicon(capture.out_dir) {
        summary.favicon = ChromePart::LeftUnchanged;
        return;
    }
    let label = shown(url);
    let (bytes, kind) = match source_bytes(url, capture, pacer).await {
        Ok(b) => match icon_to_write(b) {
            Some(found) => found,
            None => {
                log::warn!("import: favicon {label} is not an image moss can use as an icon (SVG, PNG, ICO, WebP, JPEG or GIF); skipped");
                return;
            }
        },
        Err(e) => {
            log::warn!("import: favicon {label} could not be read: {e}");
            return;
        }
    };
    if capture.client.check_cancelled().is_err() { return; }
    if has_favicon(capture.out_dir) {
        summary.favicon = ChromePart::LeftUnchanged;
        return;
    }
    let dir = capture.out_dir.join("assets");
    // allow:raw_write the author's own source content, not `.moss/build.nosync/` output — the site's icon file
    let written = fs::create_dir_all(&dir)
        .and_then(|()| create_file(&dir.join(format!("favicon.{}", kind.extension())), &bytes));
    match written {
        Ok(()) => summary.favicon = ChromePart::Written,
        Err(e) => log::warn!("import: favicon write failed: {e}"),
    }
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
