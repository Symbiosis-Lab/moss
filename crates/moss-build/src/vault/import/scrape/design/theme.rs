//! The site's design written where moss reads it: the token overrides in
//! `.moss/theme/style.css`, the font files they name in `.moss/theme/fonts/`,
//! and a fixed `color_scheme` (`dark` for a dark page, else `light`) for a source with no dark scheme. The
//! stylesheet is written only when absent or free of token and article title overrides, the
//! setting only when absent: a re-run never overwrites what the author shaped.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use scraper::Html;
use url::Url;

use super::super::crawl_state::HostPacer;
use super::super::crawler::host_of;
use super::super::fetch::{Client, fetch_raw, fetch_raw_bytes, hash_url, linked_filename, observe_pace};
use moss_core::css::strip_comments;
use moss_core::media::color::wcag::relative_luminance;
use crate::build::components::color_extract::Rgba;
use crate::build::theme_lint::PROP_DECL;
use super::facts::sel;
use super::mapping::{self, Overrides};
use super::style::{self, FontFace, Sheet};
use super::{Capture, ChromePart, ChromeSummary, HomePage, HomeSheets};

pub(super) async fn apply(capture: &Capture<'_>, pacer: &mut HostPacer, summary: &mut ChromeSummary, facts: &style::StyleFacts) -> Result<(), String> {
    capture.client.check_cancelled()?;
    let overrides = mapping::map(facts, &moss_core::contract::tokens::load_tokens()?);
    summary.residuals.extend(overrides.residuals.iter().cloned());
    if overrides.is_empty() {
        return Ok(());
    }
    let theme_dir = capture.out_dir.join(".moss").join("theme");
    let style_path = theme_dir.join("style.css");
    // allow:raw_read the folder the import writes into, read once to keep the author's own stylesheet
    let existing = match fs::read_to_string(&style_path) {
        Ok(css) => Some(css),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Failed to read {}: {e}", style_path.display())),
    };
    if existing.as_deref().is_some_and(has_theme_overrides) {
        summary.theme = ChromePart::LeftUnchanged;
        return Ok(());
    }
    let (faces, fonts) = copy_fonts(&facts.font_faces, &overrides.families, &theme_dir, capture.client, pacer, MAX_FONT_BYTES, &mut summary.residuals).await;
    let css = match existing.as_deref().map(str::trim_end).filter(|c| !c.is_empty()) {
        Some(own) => format!("{own}\n\n{faces}{}", overrides.css()),
        None => format!("{faces}{}", overrides.css()),
    };
    capture.client.check_cancelled()?;
    fs::create_dir_all(&theme_dir).map_err(|e| format!("Failed to create {}: {e}", theme_dir.display()))?;
    if !super::write::save_if_unchanged(&style_path, existing.as_deref(), &css)? {
        summary.theme = ChromePart::LeftUnchanged;
        return Ok(());
    }
    if facts.dark.is_none() {
        fixed_scheme_unless_set(capture.out_dir, scheme_of(&facts.light))?;
    }
    summary.theme = ChromePart::Written;
    summary.tokens = token_count(&overrides);
    summary.fonts = fonts;
    Ok(())
}

fn token_count(overrides: &Overrides) -> usize {
    overrides.light.iter().chain(&overrides.dark).chain(&overrides.home).map(|(t, _)| t).collect::<HashSet<_>>().len()
}

/// Title alignment and leading can be the only imported rules.
fn has_theme_overrides(css: &str) -> bool {
    PROP_DECL.is_match(&strip_comments(css)) || moss_core::css::styles_subject(css, ".moss-article-title")
}

/// Every stylesheet of the home page in document order: each `<style>` as
/// written after the sheets it `@import`s, each linked one fetched. A sheet
/// that cannot be fetched, and one a fetched sheet `@import`s (not followed),
/// leave the read incomplete; the notes name each.
pub(crate) async fn fetch_sheets(home: &HomePage, client: &Client, pacer: &mut HostPacer) -> HomeSheets {
    let mut read = HomeSheets::default();
    let Ok(base) = Url::parse(&home.url) else { return read };
    let found: Vec<Result<String, Url>> = {
        let doc = Html::parse_document(&home.html);
        doc.select(&sel("style, link[rel~=stylesheet][href]"))
            .filter(|e| e.value().attr("media").is_none_or(|m| !m.trim().eq_ignore_ascii_case("print")))
            .flat_map(|e| -> Vec<Result<String, Url>> {
                let fetch = |h: &str| base.join(h.trim()).ok().filter(|u| matches!(u.scheme(), "http" | "https")).map(Err);
                match e.value().name() {
                    "style" => {
                        let css: String = e.text().collect();
                        crate::build::render::css_import_urls(&css).iter().filter_map(|h| fetch(h)).chain([Ok(css)]).collect()
                    }
                    _ => e.value().attr("href").and_then(fetch).into_iter().collect(),
                }
            })
            .collect()
    };
    for item in found {
        match item {
            Ok(css) => read.sheets.push(Sheet { css, base: base.clone() }),
            Err(url) => {
                let host = host_of(url.as_str());
                pacer.wait(&host).await;
                let fetched = fetch_raw(url.as_str(), client).await;
                observe_pace(pacer, &host, &fetched);
                match fetched {
                    Ok(css) => {
                        for imported in crate::build::render::css_import_urls(&css) {
                            read.notes.push(format!("stylesheet {url} imports {imported}, which is not read"));
                        }
                        read.sheets.push(Sheet { css, base: url });
                    }
                    Err(e) => read.notes.push(format!("stylesheet {url} could not be read ({e}), so what it styles is missing")),
                }
            }
        }
    }
    read
}

/// The most font bytes one import copies. A family that would pass it is not
/// copied at all: a variable face and its subsets run to a few hundred KB, so
/// this holds the faces of several families, not a font service's catalogue.
const MAX_FONT_BYTES: usize = 8 * 1024 * 1024;

/// Fetch each face of the families a font token names into `fonts/`, and the
/// `@font-face` rules that serve them from there, within `max_bytes` in all.
/// A file of the same name already in `fonts/` is used as it is, never
/// overwritten. Returns the rules and the families copied.
async fn copy_fonts(
    faces: &[FontFace],
    families: &[String],
    theme_dir: &Path,
    client: &Client,
    pacer: &mut HostPacer,
    max_bytes: usize,
    notes: &mut Vec<String>,
) -> (String, Vec<String>) {
    let dir = theme_dir.join("fonts");
    let (mut css, mut copied, mut spent) = (String::new(), Vec::<String>::new(), 0usize);
    // Source address -> the file serving it.
    let mut files: HashMap<String, String> = HashMap::new();
    for family in families {
        if copied.iter().any(|c| c.eq_ignore_ascii_case(family)) {
            continue;
        }
        // Each face with its file, and the bytes to write (none when the file is already there).
        let mut found: Vec<(&FontFace, String, Option<Vec<u8>>)> = Vec::new();
        for face in faces.iter().filter(|f| f.family.eq_ignore_ascii_case(family)) {
            if let Some(file) = files.get(&face.source) {
                found.push((face, file.clone(), None));
                continue;
            }
            let scheme = Url::parse(&face.source).map(|u| u.scheme().to_string()).unwrap_or_default();
            if !matches!(scheme.as_str(), "http" | "https") {
                notes.push(format!("font {} is served as a {scheme}: address, which is not copied", face.family));
                continue;
            }
            let name = linked_filename(&face.source);
            let taken = files.values().any(|f| *f == name) || found.iter().any(|(_, f, _)| *f == name);
            let file = if taken { format!("{}.{}", hash_url(&face.source), name.rsplit('.').next().unwrap_or("woff2")) } else { name };
            if dir.join(&file).exists() {
                found.push((face, file, None));
                continue;
            }
            let host = host_of(&face.source);
            pacer.wait(&host).await;
            let fetched = fetch_raw_bytes(&face.source, client).await;
            observe_pace(pacer, &host, &fetched);
            match fetched {
                Ok(bytes) if is_font(&bytes) => found.push((face, file, Some(bytes))),
                Ok(_) => notes.push(format!("font {} at {} is not a font file (WOFF2, WOFF, TrueType or OpenType), so it is not copied", face.family, face.source)),
                Err(e) => notes.push(format!("font {} at {} could not be fetched ({e}), so it is not copied", face.family, face.source)),
            }
        }
        let size: usize = found.iter().filter_map(|(_, _, bytes)| bytes.as_ref().map(Vec::len)).sum();
        if spent + size > max_bytes {
            notes.push(format!("font {family} ({} KB) would pass the {} MB of fonts one import copies; not copied", size / 1024, max_bytes / (1024 * 1024)));
            continue;
        }
        spent += size;
        for (face, file, bytes) in found {
            if client.cancel.is_cancelled() { return (css, copied); }
            if let Some(bytes) = bytes {
                if let Err(e) = fs::create_dir_all(&dir).and_then(|()| super::write::create_file(&dir.join(&file), &bytes)) {
                    log::warn!("import: font {} not written: {e}", face.source);
                    continue;
                }
            }
            files.insert(face.source.clone(), file.clone());
            css.push_str(&face_rule(face, &file));
            if !copied.contains(&face.family) {
                copied.push(face.family.clone());
            }
        }
    }
    (css, copied)
}

/// The `@font-face` rule serving `face` from `fonts/<file>`, with only plain
/// values of the descriptors and formats moss carries.
fn face_rule(face: &FontFace, file: &str) -> String {
    let format = face.format.as_deref().filter(|f| style::FONT_FORMATS.iter().any(|(name, _)| name == f)).map(|f| format!(" format(\"{f}\")")).unwrap_or_default();
    let descriptors: String = face
        .descriptors
        .iter()
        .filter(|(p, v)| DESCRIPTORS.contains(&p.as_str()) && v.chars().all(|c| c.is_ascii_alphanumeric() || " ,+%.?-".contains(c)))
        .map(|(p, v)| format!("  {p}: {v};\n"))
        .collect();
    format!("@font-face {{\n  font-family: \"{}\";\n  src: url(fonts/{file}){format};\n{descriptors}}}\n", face.family)
}

/// The `@font-face` descriptors carried over; values are checked to be plain.
const DESCRIPTORS: &[&str] = &["font-style", "font-weight", "font-stretch", "font-display", "unicode-range"];

/// Whether the bytes open as a font file: an error page served with a 200 is not one.
fn is_font(bytes: &[u8]) -> bool {
    [b"wOF2".as_slice(), b"wOFF", b"OTTO", b"true", &[0, 1, 0, 0]].iter().any(|magic| bytes.starts_with(magic))
}

/// Relative luminance at which black and white text have equal contrast (about 0.179).
const CONTRAST_MIDPOINT: f32 = 0.18;

/// The scheme a source with no dark variant is fixed to: `"dark"` when its
/// page is dark and its text is light, else `"light"`, so the scheme agrees
/// with the colour tokens written beside it. The page colour is blended over
/// white by its alpha first, so a translucent wash over a light page reads light.
fn scheme_of(colours: &style::Colours) -> &'static str {
    // Text ignores its alpha: alpha 1.0 leaves its colour unblended.
    let lum = |c: Rgba, alpha: f32| {
        let channel = |v: u8| (f32::from(v) * alpha + 255.0 * (1.0 - alpha)) / 255.0;
        relative_luminance(channel(c.rgb.0), channel(c.rgb.1), channel(c.rgb.2))
    };
    match (colours.background, colours.text) {
        (Some(bg), Some(text)) if lum(bg, bg.alpha) < CONTRAST_MIDPOINT && lum(text, 1.0) >= CONTRAST_MIDPOINT && lum(text, 1.0) > lum(bg, bg.alpha) => "dark",
        _ => "light",
    }
}

/// `[site] color_scheme = <scheme>`, unless the folder already says.
fn fixed_scheme_unless_set(out_dir: &Path, scheme: &str) -> Result<(), String> {
    let config = crate::vault::config::load_managed_toml(&out_dir.join(".moss").join("config.toml"))?;
    if config.root.get("site").and_then(|s| s.get("color_scheme")).is_some() {
        return Ok(());
    }
    crate::vault::config::save_site_str(&out_dir.to_string_lossy(), "color_scheme", scheme)
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
