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

/// Extensions copied into the source folder: the pages and the data they use.
const DATA_SOURCE_EXTENSIONS: &[&str] = &["csv", "tsv", "json", "yaml", "yml", "bib"];

/// The README that says what the published files are.
const SOURCE_README: &str = "_moss/source/README.md";

/// Whether a page's source is for no visitor: a page the publish leaves out, or the welcome letter.
fn private_source(doc: &ParsedDocument) -> bool {
    let letter = |path: &str| moss_core::source_edit::policy::language_tree_split(path).1 == crate::build::footer::WELCOME_EMAIL_FILE;
    doc.is_draft() || doc.source_path.as_deref().is_some_and(letter)
}

/// A page's source as a visitor may read it: no members-only text, private comment or deleted text.
fn public_text(source_policy: &moss_core::frontmatter::source_policy::SourcePolicy, path: &str, source: &str) -> String {
    let public = source_policy.public_source(path, source);
    let body = moss_core::frontmatter::body(&public);
    let head = public.strip_suffix(body).unwrap_or_default();
    format!("{head}{}", moss_core::resolve::prepare_markdown_source(body, 0).0)
}

/// The files the source copy holds, relative to the site root, in composed
/// name order. A map layer's source folder is out of the scanned structure but
/// is source a rebuilt folder needs, so all its files join the copy here, scans
/// included: the published site carries a scan only as warped tiles.
fn source_files(structure: &ProjectStructure, source_policy: &moss_core::frontmatter::source_policy::SourcePolicy, documents: &[ParsedDocument]) -> Vec<String> {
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

/// What the pipeline knows about the site when it writes the source copy.
pub struct SiteFacts<'a> {
    pub structure: &'a ProjectStructure,
    pub documents: &'a [ParsedDocument],
    pub license: Option<String>,
    pub source_policy: &'a moss_core::frontmatter::source_policy::SourcePolicy,
}

/// Write the source copy and its README into the stage when `enabled`.
pub fn from_build(enabled: bool, site: SiteFacts<'_>, stage_dir: &Path, pending: &mut PendingManifest) -> std::io::Result<()> {
    if !enabled {
        return Ok(());
    }
    let root = Path::new(&site.structure.root_path);
    let mut copied = Vec::new();
    for rel in source_files(site.structure, site.source_policy, site.documents) {
        // A file the sync client has not materialised yet is left out of this
        // copy rather than failing the build.
        let Ok(bytes) = std::fs::read(on_disk(root, &rel)) else { continue };
        let bytes = if moss_core::source_edit::policy::is_page_path(Path::new(&rel)) {
            public_text(site.source_policy, &rel, &String::from_utf8_lossy(&bytes)).into_bytes()
        } else { bytes };
        let Ok(served) = ServedPath::for_source_copy(&rel) else { continue };
        BuildContext::for_render(stage_dir, pending).emit(&served, &bytes, HashBucket::Files)?;
        copied.push(rel);
    }
    let readme = readme(root, &copied, site.documents, site.license.as_deref());
    let served = ServedPath::from_cached(SOURCE_README).map_err(std::io::Error::other)?;
    BuildContext::for_render(stage_dir, pending).emit(&served, readme.as_bytes(), HashBucket::Files)
}

fn readme(root: &Path, files: &[String], documents: &[ParsedDocument], license: Option<&str>) -> String {
    let mut fields: BTreeMap<&str, usize> = BTreeMap::new();
    for document in documents.iter().filter(|doc| !private_source(doc)) {
        for key in document.raw_frontmatter.keys() {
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
    if let Some(license) = license {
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
