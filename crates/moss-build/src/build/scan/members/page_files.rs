//! Which files only members pages use, worked out once every page is read, so
//! that a file linked below the members-only line is served as its page is.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use moss_core::frontmatter::members::Access;
use moss_core::frontmatter::source_policy::{composed, SourcePolicy};
use serde::{Deserialize, Serialize};

use super::{closed_by_folder, folder_access, public_kind, FileAccess};
use crate::build::manifest::link_audit::url_attr_values;
use crate::build::markdown::html_post::html_reader;
use crate::build::scan::path_collision::{logical_path, on_disk};
use crate::build::types::ParsedDocument;
use crate::types::content::ProjectStructure;

/// What a members page's whole version names, and who may read that version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembersUses {
    access: Access,
    /// As its HTML writes them.
    addresses: Vec<String>,
    /// Source paths.
    files: Vec<String>,
}

impl MembersUses {
    pub(crate) fn of(access: Access, whole: &ParsedDocument) -> Self {
        let (mut addresses, scripts) = named_in(&whole.html_content);
        // A script names a file in quotes.
        addresses.extend(scripts.split(['"', '\'', '`'])
            .filter(|word| word.contains('.') && !word.contains('\n')).map(String::from));
        Self { access, addresses: addresses.into_iter().collect(), files: whole.drawn_files.clone() }
    }

    /// Source files the page's own text names: a picture or a video is served
    /// under other names than its file's, so its HTML may not lead back to it.
    pub(crate) fn also(&mut self, files: impl IntoIterator<Item = String>) {
        self.files.extend(files);
    }
}

/// Who may fetch each file: the folder rules, and the files that only members
/// pages use. A type of its own, so no caller can ask with the folder rules alone.
#[derive(Debug, Clone, Default)]
pub struct FilePolicy {
    pub(super) folders: SourcePolicy,
    pub(super) pages: BTreeMap<String, FileAccess>,
}

impl FilePolicy {
    pub(crate) fn plain(&self) -> &moss_core::frontmatter::plain_folders::PlainFolders {
        self.folders.plain()
    }
}

/// A file of a members page or folder whose readers a person may not expect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct MembersFile {
    pub file: String,
    /// The members page that uses it; `None` for a file named by its folder.
    pub page: Option<String>,
    pub state: FileState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case", tag = "is", content = "by")]
pub enum FileState {
    /// Open to everyone, as every file of its kind is.
    OpenKind,
    /// Open to everyone, since this public page or file uses it too.
    OpenUsedBy(String),
    /// Not published: this other page, for different readers, uses it too.
    LeftOut(String),
    /// Open to everyone on the live site, at this address, and now for the
    /// page's readers only.
    Closed(String),
}

impl FileState {
    pub(crate) fn is_open(&self) -> bool {
        matches!(self, Self::OpenKind | Self::OpenUsedBy(_))
    }
}

/// The files of a site by every name a page may call them.
struct Names<'a> {
    files: HashMap<String, &'a str>,
    /// The site's own address, as [`host_on`] gives it.
    site: Option<&'a str>,
}

impl<'a> Names<'a> {
    fn new(project: &'a ProjectStructure, dir_overrides: &HashMap<String, String>, site_url: &'a str) -> Self {
        let paths = project.plain_files().map(|f| f.path.as_str())
            .chain(project.image_files.iter().chain(&project.video_files).map(|f| f.path.as_str()));
        let mut files = HashMap::new();
        for path in paths {
            files.insert(composed(&crate::build::render::resolve_path_with_overrides(path, dir_overrides)), path);
        }
        for path in files.values().copied().collect::<Vec<_>>() {
            files.insert(composed(path), path);
            if let Some(folder) = path.strip_suffix("/index.html") { files.entry(composed(folder)).or_insert(path); }
        }
        Self { files, site: host_on(site_url.trim_end_matches('/')) }
    }

    fn file(&self, path: &str) -> Option<&'a str> {
        self.files.get(&composed(path)).copied()
    }

    /// The files `name` may mean on the page `doc`, the likeliest first.
    fn find(&self, doc: &ParsedDocument, name: &str) -> Vec<&'a str> {
        let name = moss_core::html_entities::decode(name);
        let name = name.split(['?', '#']).next().unwrap_or_default();
        let name = match host_on(name) {
            None => name,
            Some(rest) => self.site.and_then(|site| rest.strip_prefix(site)).filter(|path| path.starts_with('/')).unwrap_or_default(),
        };
        if name.is_empty() { return Vec::new(); }
        let name = percent_encoding::percent_decode_str(name).decode_utf8_lossy();
        let folders = if name.starts_with('/') { vec![""] } else {
            let address = doc.url_path.trim_end_matches("index.html").trim_end_matches('/');
            let address = if doc.url_path.ends_with("index.html") { address } else { parent(address) };
            vec![address, parent(doc.source_path.as_deref().unwrap_or_default()), ""]
        };
        let mut found: Vec<&str> = folders.into_iter()
            .filter_map(|folder| self.file(&joined(folder, &name)?))
            .collect();
        found.dedup();
        found
    }
}

/// A full web address from its host on, `www.` left off: a site answers with
/// and without it. `None` for a path.
fn host_on(address: &str) -> Option<&str> {
    let (scheme, rest) = address.split_once("//")?;
    (scheme.is_empty() || scheme.ends_with(':')).then(|| rest.strip_prefix("www.").unwrap_or(rest))
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `rel` read from `folder`, or `None` when it leaves the site.
fn joined(folder: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => { parts.pop()?; }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// A text to look for file names in: as written, and percent-decoded.
struct Searched(Vec<String>);

impl Searched {
    fn new(text: &str) -> Self {
        let mut forms = vec![composed(text)];
        if text.contains('%') { forms.push(composed(&percent_encoding::percent_decode_str(text).decode_utf8_lossy())); }
        Self(forms)
    }

    /// Whether the text holds the whole file name `name`: `plan.pdf` is not in
    /// `floorplan.pdf`. Only ASCII letters can lengthen a name, since Chinese
    /// text sets no space before one.
    fn mentions(&self, name: &str) -> bool {
        let name = composed(name);
        let part_of_name = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        self.0.iter().any(|text| {
            let mut before = None;
            let mut rest = text.as_str();
            while let Some((head, tail)) = rest.split_once(name.as_str()) {
                if !part_of_name(head.chars().next_back().or(before)) && !part_of_name(tail.chars().next()) { return true; }
                before = name.chars().next_back();
                rest = tail;
            }
            false
        })
    }
}

/// Every attribute value in `html`, templates included, and the text of its
/// scripts. Which of them name a file is for the caller to match: a theme's
/// script may read an address from an attribute of its own.
fn named_in(html: &str) -> (BTreeSet<String>, String) {
    let values = std::cell::RefCell::new(BTreeSet::new());
    let scripts = std::cell::RefCell::new(String::new());
    let mut reader = html_reader(lol_html::Settings {
        element_content_handlers: vec![
            lol_html::element!("*", |el| {
                values.borrow_mut().extend(el.attributes().iter().map(|attribute| attribute.value()));
                Ok(())
            }),
            lol_html::text!("script", |text| {
                scripts.borrow_mut().push_str(text.as_str());
                if text.last_in_text_node() { scripts.borrow_mut().push('\n'); }
                Ok(())
            }),
        ],
        ..lol_html::Settings::default()
    });
    match reader.write(html.as_bytes()).and_then(|()| reader.end()) {
        Ok(()) => (values.take(), scripts.take()),
        Err(_) => (url_attr_values(html).into_iter().collect(), html.to_string()),
    }
}

/// An HTML page of the author's own. Its folder can close it; a page that links it cannot.
pub(super) fn is_html(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| matches!(ext.to_ascii_lowercase().as_str(), "html" | "htm"))
}

/// The words in a front matter value, at any depth.
fn strings(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::String(text) => { out.push_str(text); out.push('\n'); }
        serde_json::Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        serde_json::Value::Object(fields) => fields.values().for_each(|item| strings(item, out)),
        _ => {}
    }
}

const TEXT: &[&str] = &["html", "htm", "js", "mjs", "css", "json", "geojson", "csv", "tsv", "txt", "xml", "svg", "yaml", "yml", "toml", "webmanifest"];

fn is_text(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| TEXT.contains(&ext.to_lowercase().as_str()))
}

/// The site's own text files, and the theme and settings the site is drawn with.
fn text_files(root: &Path, project: &ProjectStructure) -> BTreeSet<String> {
    let moss = crate::moss_paths::MossPaths::new(root);
    let drawn_with = [moss.theme_dir(), moss.config(), moss.redirects(), moss.places()].into_iter()
        .flat_map(|path| walkdir::WalkDir::new(path).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()).map(walkdir::DirEntry::into_path))
        .filter_map(|path| path.strip_prefix(root).ok().map(logical_path));
    project.html_files.iter().chain(&project.other_files).map(|file| file.path.clone())
        .chain(drawn_with).filter(|path| is_text(path)).collect()
}

/// Decide who may fetch each file, and list the files of members pages whose
/// readers a person may not expect. `live` answers whether the last publish
/// serves an address to everyone.
pub(crate) fn decide(
    root: &Path,
    folders: &SourcePolicy,
    project: &ProjectStructure,
    documents: &[ParsedDocument],
    dir_overrides: &HashMap<String, String>,
    site_url: &str,
    live: &dyn Fn(&str) -> bool,
) -> (FilePolicy, Vec<MembersFile>) {
    // Passthrough Markdown is a file here, so it takes its folder's access.
    let raw_markdown = project.other_files.iter().filter(|file| crate::build::scan::classify::is_page_path(Path::new(&file.path)))
        .filter_map(|file| Some((file.path.clone(), closed_by_folder(folders, &file.path)?))).collect();
    let mut policy = FilePolicy { folders: folders.clone(), pages: raw_markdown };
    // A draft is not published, so its readers count only when no other page has a say.
    let mut members: Vec<_> = documents.iter().filter_map(|doc| Some((doc, doc.members_uses.as_ref()?))).collect();
    if members.is_empty() { return (policy, Vec::new()); }
    members.sort_by_key(|(doc, _)| doc.is_draft());

    let names = Names::new(project, dir_overrides, site_url);
    let page_name = |doc: &ParsedDocument| doc.source_path.clone().unwrap_or_else(|| doc.url_path.clone());
    let mut public_uses: BTreeMap<&str, String> = BTreeMap::new();
    let mut public_text = Vec::new();
    for doc in documents.iter().filter(|doc| !doc.is_draft()) {
        let (addresses, mut text) = named_in(&doc.html_content);
        for file in addresses.iter().flat_map(|name| names.find(doc, name)).chain(doc.drawn_files.iter().filter_map(|path| names.file(path))) {
            public_uses.entry(file).or_insert_with(|| page_name(doc));
        }
        doc.raw_frontmatter.values().for_each(|value| strings(value, &mut text));
        if !text.is_empty() { public_text.push((page_name(doc), Searched::new(&text))); }
    }
    let named_in_public = |file: &str| public_uses.get(file).cloned()
        .or_else(|| public_text.iter().find(|(_, text)| text.mentions(leaf(file))).map(|(page, _)| page.clone()));

    let mut listed = Vec::new();
    // Each file only members pages use, with the first page that does.
    let mut closed: BTreeMap<&str, (&ParsedDocument, Access)> = BTreeMap::new();
    let mut left_out: BTreeMap<&str, String> = BTreeMap::new();
    for (doc, uses) in &members {
        let files: BTreeSet<&str> = uses.addresses.iter().filter_map(|name| names.find(doc, name).into_iter().next())
            .chain(uses.files.iter().filter_map(|path| names.file(path))).collect();
        for file in files {
            if policy.pages.contains_key(file) || folder_access(folders, file) != FileAccess::Public && public_kind(file).is_none() { continue; }
            let state = match (public_kind(file).is_some() || is_html(file), named_in_public(file)) {
                (true, Some(_)) => continue,
                (true, None) => FileState::OpenKind,
                (false, Some(by)) => FileState::OpenUsedBy(by),
                (false, None) => {
                    match closed.get(file) {
                        Some((_, access)) if *access != uses.access && !doc.is_draft() => { left_out.entry(file).or_insert_with(|| page_name(doc)); }
                        Some(_) => {}
                        None => { closed.insert(file, (doc, uses.access)); }
                    }
                    continue;
                }
            };
            listed.push(MembersFile { file: file.to_string(), page: Some(page_name(doc)), state });
        }
    }

    // A text file that is closed itself is no public use, and one found public
    // makes its own mentions count, so this repeats until nothing opens.
    if !closed.is_empty() {
        let mut texts: Vec<(String, Vec<&str>)> = text_files(root, project).into_iter()
            .filter(|path| folder_access(folders, path).is_public())
            .filter_map(|path| {
                let on_disk = on_disk(root, &path);
                if crate::build::icloud::is_evicted(&on_disk) { return None; }
                let text = std::fs::read(on_disk).ok()?;
                let text = Searched::new(&String::from_utf8_lossy(&text));
                let named: Vec<&str> = closed.keys().copied().filter(|file| *file != path && text.mentions(leaf(file))).collect();
                (!named.is_empty()).then_some((path, named))
            })
            .collect();
        while let Some(at) = texts.iter().position(|(path, _)| !closed.contains_key(path.as_str())) {
            let (path, named) = texts.swap_remove(at);
            for file in named {
                if let Some((doc, _)) = closed.remove(file) {
                    left_out.remove(file);
                    listed.push(MembersFile { file: file.to_string(), page: Some(page_name(doc)), state: FileState::OpenUsedBy(path.clone()) });
                }
            }
        }
    }
    for (file, (doc, access)) in closed {
        let other = left_out.remove(file);
        policy.pages.insert(file.to_string(), access.gate().filter(|_| other.is_none()).map_or(FileAccess::Withheld, FileAccess::Gated));
        let address = crate::build::render::resolve_path_with_overrides(file, dir_overrides);
        let state = other.map(FileState::LeftOut).or_else(|| live(&address).then_some(FileState::Closed(address)));
        if let Some(state) = state {
            listed.push(MembersFile { file: file.to_string(), page: Some(page_name(doc)), state });
        }
    }
    (policy, listed)
}
