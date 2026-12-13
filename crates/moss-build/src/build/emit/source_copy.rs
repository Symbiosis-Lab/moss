//! `[site] publish_source = true`: the site's source, Markdown pages and data
//! files in their own folders, published under `_moss/source/` with a README
//! that says what the files are. Off by default.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::build::context::BuildContext;
use crate::build::manifest::{HashBucket, PendingManifest};
use crate::build::scan::path_collision::{logical_path, on_disk};
use crate::build::served_path::ServedPath;
use crate::build::types::ParsedDocument;
use crate::types::content::ProjectStructure;
use moss_core::frontmatter::source_policy::SourcePolicy;

/// Extensions copied into the source folder beside the pages. The build keeps
/// no record of which page reads which data file, so every public one goes.
const DATA_SOURCE_EXTENSIONS: &[&str] = &["csv", "tsv", "json", "yaml", "yml", "bib"];

/// The README that says what the published files are.
const SOURCE_README: &str = "_moss/source/README.md";

/// Whether a page's source is for no visitor: a page the publish leaves out,
/// the welcome letter, a guest's page, or a page meant only for those sent its
/// address (out of search, itself or by its folder), whose path would give it away.
fn private_source(doc: &ParsedDocument) -> bool {
    let letter = |path: &str| moss_core::source_edit::policy::language_tree_split(path).1 == crate::build::footer::WELCOME_EMAIL_FILE;
    doc.is_draft() || doc.guest || doc.hidden_from_search_engines() || doc.source_path.as_deref().is_some_and(letter)
}

/// A page's source as a visitor may read it: no members-only text, private comment or deleted text.
fn public_text(source_policy: &SourcePolicy, path: &str, source: &str) -> String {
    let public = source_policy.public_source(path, source);
    let body = moss_core::frontmatter::body(&public);
    let head = public.strip_suffix(body).unwrap_or_default();
    format!("{head}{}", without_html_comments(&moss_core::resolve::prepare_markdown_source(body, 0).0))
}

/// `body` without its HTML comments; code, and the members marker, are left as written.
fn without_html_comments(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut at = 0;
    for range in moss_core::inert_regions::InertRegions::scan(body).ranges() {
        let text = body.get(range.clone()).unwrap_or_default();
        if text.trim_start().starts_with("<!--") && text.trim() != moss_core::frontmatter::members::MARKER {
            out.push_str(body.get(at..range.start).unwrap_or_default());
            at = range.end;
        }
    }
    out.push_str(body.get(at..).unwrap_or_default());
    out
}

/// The site's own front matter fields a reader sees: those a page places or
/// cards, and a term kind's name lists with their claims.
pub fn site_fields(decls: &[moss_core::fields::FieldDecl], kinds: &[moss_core::terms::config::RawKind]) -> BTreeSet<String> {
    let lists = kinds.iter().flat_map(|kind| &kind.fields).flat_map(|field| [field.clone(), moss_core::terms::claim_field_key(field)]);
    moss_core::fields::shown(decls).into_iter().map(str::to_string).chain(lists).collect()
}

/// The files the source copy holds, relative to the site root, in composed
/// name order. A map layer's source folder is out of the scanned structure but
/// is source a rebuilt folder needs, so all its files join the copy here, scans
/// included: the published site carries a scan only as warped tiles.
fn source_files(structure: &ProjectStructure, source_policy: &SourcePolicy, documents: &[ParsedDocument]) -> Vec<String> {
    let private: BTreeSet<String> = documents.iter().filter(|doc| private_source(doc)).filter_map(ParsedDocument::source_path_slashed).collect();
    let root = Path::new(&structure.root_path);
    let layer_files = crate::config::map_layers::declared_sources(root).into_iter().flat_map(|source| {
        walkdir::WalkDir::new(on_disk(root, &source))
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| e.path().strip_prefix(root).ok().map(logical_path))
            .collect::<Vec<_>>()
    });
    let mut files: Vec<String> = structure
        .markdown_files
        .iter()
        .chain(&structure.other_files)
        .filter(|file| moss_core::source_edit::policy::is_page_path(Path::new(&file.path)) || DATA_SOURCE_EXTENSIONS.contains(&file.file_type.as_str()))
        .map(|file| file.path.clone())
        .chain(layer_files)
        .filter(|path| !path.split('/').any(|segment| segment == "_moss" || segment == "node_modules"))
        .filter(|path| crate::build::scan::members::file_access(source_policy, path).is_public() && !private.contains(path))
        .collect();
    files.sort_unstable_by(|a, b| crate::build::scan::path_collision::nfc_order(a, b));
    files.dedup();
    files
}

/// The published source, decided once before pages render: each file's path and
/// the bytes written for it. A page's markdown copy links to its source only
/// when this holds it, so a link never points at a file the build left out.
#[derive(Default)]
pub struct PublishedSource {
    files: BTreeMap<String, Vec<u8>>,
    /// Pages whose front matter could not be read, so they are left out.
    unread: Vec<String>,
    /// From [`site_fields`].
    site_fields: BTreeSet<String>,
}

impl std::fmt::Debug for PublishedSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PublishedSource").field("files", &self.files.keys()).field("unread", &self.unread).finish_non_exhaustive()
    }
}

impl PublishedSource {
    pub fn read(structure: &ProjectStructure, documents: &[ParsedDocument], source_policy: &SourcePolicy, site_fields: BTreeSet<String>) -> Self {
        let root = Path::new(&structure.root_path);
        let mut out = Self { site_fields, ..Self::default() };
        for rel in source_files(structure, source_policy, documents) {
            // A file the sync client has not materialised yet is left out of this
            // copy rather than failing the build.
            let Ok(bytes) = std::fs::read(on_disk(root, &rel)) else { continue };
            if ServedPath::for_source_copy(&rel).is_err() {
                continue;
            }
            let bytes = if moss_core::source_edit::policy::is_page_path(Path::new(&rel)) {
                let text = public_text(source_policy, &rel, &String::from_utf8_lossy(&bytes));
                let Some(kept) = moss_core::frontmatter::kept::kept_fields(&text, |field| out.keeps(field)) else {
                    out.unread.push(rel);
                    continue;
                };
                kept.into_bytes()
            } else { bytes };
            out.files.insert(rel, bytes);
        }
        out
    }

    /// The address of `doc`'s source file in the published folder, when it is there.
    pub(crate) fn link(&self, doc: &ParsedDocument) -> Option<ServedPath> {
        let path = doc.source_path_slashed().filter(|path| self.files.contains_key(path))?;
        ServedPath::for_source_copy(&path).ok()
    }

    /// Whether a top-level front matter field is published: a built-in one a
    /// page shows, or one of the site's own a reader sees.
    fn keeps(&self, field: &str) -> bool {
        moss_core::schema_fields::shown_in_source(field) || self.site_fields.contains(field)
    }
}

/// What the pipeline knows about the site when it writes the source copy.
pub struct SiteFacts<'a> {
    pub structure: &'a ProjectStructure,
    pub documents: &'a [ParsedDocument],
    pub license: Option<String>,
}

/// Write the source copy and its README into the stage, when the source is published.
pub fn from_build(published: Option<&PublishedSource>, site: SiteFacts<'_>, stage_dir: &Path, pending: &mut PendingManifest) -> std::io::Result<()> {
    let Some(published) = published else { return Ok(()) };
    for (rel, bytes) in &published.files {
        let Ok(served) = ServedPath::for_source_copy(rel) else { continue };
        BuildContext::for_render(stage_dir, pending).emit(&served, bytes, HashBucket::Files)?;
    }
    if let Some(first) = published.unread.first() {
        crate::build::cli_output::log_note!("{} source file(s) left out of the published source, as their front matter could not be read, the first {first}", published.unread.len());
    }
    let unlisted: BTreeSet<String> = site.documents.iter().filter(|doc| doc.listed == Some(false)).filter_map(ParsedDocument::source_path_slashed).collect();
    let mut listed: Vec<&String> = published.files.keys().filter(|rel| !unlisted.contains(*rel)).collect();
    listed.sort_unstable_by(|a, b| crate::build::scan::path_collision::nfc_order(a, b));
    let readme = readme(Path::new(&site.structure.root_path), &listed, &site, published);
    let served = ServedPath::from_cached(SOURCE_README).map_err(std::io::Error::other)?;
    BuildContext::for_render(stage_dir, pending).emit(&served, readme.as_bytes(), HashBucket::Files)
}

/// The README: the files a reader is pointed to, and the kept fields.
fn readme(root: &Path, files: &[&String], site: &SiteFacts<'_>, published: &PublishedSource) -> String {
    let mut fields: BTreeMap<&str, usize> = BTreeMap::new();
    for document in site.documents.iter().filter(|doc| doc.source_path_slashed().is_some_and(|path| published.files.contains_key(&path))) {
        for key in document.raw_frontmatter.keys().filter(|key| published.keeps(key)) {
            *fields.entry(key.as_str()).or_default() += 1;
        }
    }
    let mut out = format!(
        "# Source files\n\nThe source of this site: the Markdown pages and data files it is built from, in their original folders. They are plain text. Copy the folder anywhere and a Markdown editor, or moss, reads it as it is.\n\n## Files\n\n"
    );
    for file in files {
        out.push_str(&format!("- `{file}`\n"));
    }
    if !fields.is_empty() {
        out.push_str("\n## Front matter fields\n\nA page starts with a block between two `---` lines. The fields this site uses, with the number of pages that set each:\n\n");
        for (field, count) in &fields {
            out.push_str(&format!("- `{field}` ({count})\n"));
        }
    }
    out.push_str(&layer_sections(root));
    if let Some(license) = &site.license {
        out.push_str(&format!("\n## Licence\n\n{license}\n"));
    }
    out
}

/// One section per map layer folder: what its three kinds of file are, and
/// where each plate came from, read from the plate's `region.json`.
fn layer_sections(root: &Path) -> String {
    let mut out = String::new();
    for source in crate::config::map_layers::declared_sources(root) {
        out.push_str(&format!(
            "\n## Map layer `{source}`\n\nA historical map the site draws under its places. For each plate, `<id>.annotation.json` is its georeference (control points tying the scan to places on the earth), the image is the part of the scan the site uses, and `<id>.region.json` says which part, at what scale, where it came from and under what rights.\n\n"
        ));
        let mut regions: Vec<_> = walkdir::WalkDir::new(on_disk(root, &source))
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file() && e.file_name().to_string_lossy().ends_with(".region.json"))
            .map(|e| e.into_path())
            .collect();
        regions.sort_by(|a, b| crate::build::scan::path_collision::nfc_order(&a.to_string_lossy(), &b.to_string_lossy()));
        for path in regions {
            let id = path.file_name().map(|n| n.to_string_lossy().trim_end_matches(".region.json").to_string()).unwrap_or_default();
            let region: serde_json::Value = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let field = |k: &str| region.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
            let mut line = format!("- `{id}`: from {}", field("source").unwrap_or_else(|| "a source not stated".into()));
            if let Some(credit) = field("credit") {
                line.push_str(&format!("; {credit}"));
            }
            if let Some(rights) = field("rights") {
                line.push_str(&format!("; rights: {rights}"));
            }
            if let Some(by) = field("georeferenced_by") {
                line.push_str(&format!("; georeferenced by {by}"));
            }
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
#[path = "source_copy_tests.rs"]
mod tests;
