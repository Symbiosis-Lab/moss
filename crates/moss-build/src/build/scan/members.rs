//! The members policy for a reader that runs before the build's own scan,
//! from the same home election the page map uses.
use std::collections::HashSet;
use std::path::Path;
use moss_core::frontmatter::plain_folders::PlainFolders;
use moss_core::frontmatter::source_policy::{declared_cascade, HomeCascade, SourcePolicy};
use moss_core::frontmatter::members::{AccessProjection, Gate};
use crate::build::scan::{classify, page_map, path_collision::{logical_path, nfc_name_order, on_disk}};
use crate::types::content::FileInfo;

mod page_files;
pub use page_files::{FilePolicy, FileState, MembersFile, MembersUses};
pub(crate) use page_files::decide;

/// Access policy changes invalidate cached parses and rendered pages.
pub(crate) const CACHE_REVISION: &str = "access-3";

/// Who may fetch a file that is not a page, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileAccess {
    /// No restricting cascade covers it, or it is a page, whose access its
    /// own render applies.
    Public,
    /// A restricting cascade covers it, and its kind keeps it public.
    PublicByKind(PublicKind),
    /// Only the readers of this gate may fetch it.
    Gated(Gate),
    /// No supported reader gets these bytes.
    Withheld,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PublicKind {
    Script,
    /// A picture, video, audio, notebook, stylesheet or font.
    Other,
}

impl FileAccess {
    pub(crate) fn is_public(self) -> bool {
        matches!(self, Self::Public | Self::PublicByKind(_))
    }
}

/// Why a file of this kind is public wherever it sits: pictures, video and
/// audio, since a members page's public part (its cover, its preview) may show
/// them and their encoders write beside them; a notebook, which its own viewer
/// serves; and the stylesheets, scripts and fonts a public version draws with.
fn public_kind(rel_path: &str) -> Option<PublicKind> {
    use moss_core::resolve::ext_kind::{reference_kind_for_ext, ExtKind};
    let ext = Path::new(rel_path).extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    if matches!(ext.as_str(), "js" | "mjs") { return Some(PublicKind::Script); }
    let public = matches!(reference_kind_for_ext(&ext), ExtKind::Image | ExtKind::Video | ExtKind::Audio | ExtKind::Transclusion | ExtKind::Notebook)
        || matches!(ext.as_str(), "css" | "woff" | "woff2" | "ttf" | "otf");
    public.then_some(PublicKind::Other)
}

/// The access a folder's cascade gives the file at `rel_path`. A file beneath
/// a restricting cascade is gated by where it sits, unless its kind is public,
/// so renaming it cannot open it.
fn folder_access(policy: &SourcePolicy, rel_path: &str) -> FileAccess {
    if classify::is_page_path(Path::new(rel_path)) { return FileAccess::Public; }
    let Some(closed) = closed_by_folder(policy, rel_path) else { return FileAccess::Public };
    public_kind(rel_path).map_or(closed, FileAccess::PublicByKind)
}

/// The access a restricting cascade over `rel_path` gives, whatever its kind.
fn closed_by_folder(policy: &SourcePolicy, rel_path: &str) -> Option<FileAccess> {
    let access = policy.inherited(rel_path).filter(|access| access.is_restricted())?;
    Some(access.gate().map_or(FileAccess::Withheld, FileAccess::Gated))
}

/// Who may fetch the file at `rel_path`: its folder's readers when a rule
/// covers it, else the readers of the members pages that alone use it.
pub(crate) fn file_access(policy: &FilePolicy, rel_path: &str) -> FileAccess {
    match folder_access(&policy.folders, rel_path) {
        FileAccess::Public => policy.pages.get(rel_path).copied().unwrap_or(FileAccess::Public),
        folder => folder,
    }
}

/// The scripts a members folder publishes to everyone, in the order given:
/// each that gets an address and is public only by its kind.
fn folder_scripts<'a>(files: impl IntoIterator<Item = &'a FileInfo>, policy: &SourcePolicy) -> Vec<MembersFile> {
    files.into_iter().map(|file| file.path.as_str())
        .filter(|path| !crate::build::render::is_ignored_root_theme_file(path) && crate::build::served_path::ServedPath::from_source(path).is_ok())
        .filter(|path| folder_access(policy, path) == FileAccess::PublicByKind(PublicKind::Script))
        .map(|path| MembersFile { file: path.to_string(), page: None, state: FileState::OpenKind })
        .collect()
}

/// The publish summary's lines: those of each page, then a count of the
/// scripts in members folders and the first. `None` is a folder no build in
/// this process has listed.
pub(crate) fn members_files_lines(files: Option<&[MembersFile]>) -> Vec<String> {
    let Some(files) = files else { return vec!["Files of members pages: not listed.".into()] };
    let mut lines = page_lines(files);
    match files.iter().filter(|file| file.page.is_none()).map(|file| &file.file).collect::<Vec<_>>()[..] {
        [] => {}
        [only] => lines.push(format!("1 script in a members folder is published to everyone: {only}")),
        [first, ref rest @ ..] => lines.push(format!("{} scripts in members folders are published to everyone, first {first}", rest.len() + 1)),
    }
    lines
}

/// What a person is told about the files each members page uses.
fn page_lines(files: &[MembersFile]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut pages: Vec<&str> = files.iter().filter_map(|file| file.page.as_deref()).collect();
    pages.sort_unstable();
    pages.dedup();
    for page in pages {
        let on_page = |file: &&MembersFile| file.page.as_deref() == Some(page);
        let open: Vec<String> = files.iter().filter(on_page).filter(|file| file.state.is_open()).map(|file| match &file.state {
            FileState::OpenUsedBy(by) if by == page => format!("{} (also in its open part)", file.file),
            FileState::OpenUsedBy(by) => format!("{} (also used by {by})", file.file),
            _ => file.file.clone(),
        }).collect();
        if !open.is_empty() {
            let by_kind = |html: bool| files.iter().filter(on_page).any(|file| file.state == FileState::OpenKind && page_files::is_html(&file.file) == html);
            let media = if by_kind(false) { " Pictures, video and audio are always public." } else { "" };
            let html = if by_kind(true) { " An HTML page is public unless its folder is for members." } else { "" };
            lines.push(format!("{page} is for members, but anyone can open these files: {}.{media}{html}", open.join(", ")));
        }
        for file in files.iter().filter(on_page) {
            match &file.state {
                FileState::LeftOut(other) => lines.push(format!("{} is used by two pages with different readers, {page} and {other}, so it is not published. Keep one copy for each page.", file.file)),
                FileState::Closed(_) => lines.push(format!("{} was open to everyone. Now only the readers of {page} can open it.", file.file)),
                _ => {}
            }
        }
    }
    lines
}

/// The embeds a page may not show, one line each naming the page and the
/// embed as the author wrote it: in its public
/// source, any file only members may read; in the `whole` source of a page
/// with a members-only version, a file its own readers may not read.
pub(crate) fn gated_embeds(
    policy: &SourcePolicy,
    source_path: &str,
    public_source: &str,
    whole: Option<(&str, Gate)>,
    parse_config: &moss_core::ast::ParseConfig,
    graph: &moss_core::content_graph::ContentGraph,
) -> Vec<String> {
    let mut embeds = embeds_of(policy, source_path, public_source, None, parse_config, graph);
    if let Some((whole, gate)) = whole {
        embeds.extend(embeds_of(policy, source_path, whole, Some(gate), parse_config, graph));
    }
    embeds.into_iter().map(|embed| format!("  {source_path} embeds {embed}")).collect()
}

/// The embeds in `source` of a gated file whose access is not `allowed`.
fn embeds_of(
    policy: &SourcePolicy,
    source_path: &str,
    source: &str,
    allowed: Option<Gate>,
    parse_config: &moss_core::ast::ParseConfig,
    graph: &moss_core::content_graph::ContentGraph,
) -> Vec<String> {
    authored_files(source_path, source, parse_config, graph)
        .filter(|(reference, _)| reference.is_embed)
        .filter(|(_, file)| match folder_access(policy, file) {
            FileAccess::Gated(gate) => allowed != Some(gate),
            FileAccess::Withheld => true,
            _ => false,
        })
        .map(|(reference, _)| reference.raw.text)
        .collect()
}

/// Each file `source` names, with the reference as the author wrote it.
fn authored_files<'a>(
    source_path: &'a str,
    source: &str,
    parse_config: &moss_core::ast::ParseConfig,
    graph: &'a moss_core::content_graph::ContentGraph,
) -> impl Iterator<Item = (moss_core::resolve::authored_assets::AuthoredAssetRef, String)> + 'a {
    use moss_core::resolve::asset_class::{resolve_file_target, AssetResolution};
    moss_core::resolve::authored_assets::extract_authored_asset_refs(source, parse_config).into_iter().filter_map(move |reference| {
        let (target, _) = moss_core::resolve::embeds::split_embed_target(&reference.raw.text);
        let target = target.split('|').next().unwrap_or(target).trim();
        // Else another site's file would count as the one here of the same name.
        if moss_core::resolve::link_class::is_external(target) { return None; }
        let file = match resolve_file_target(target, source_path, graph) {
            AssetResolution::Resolved { root_rel, .. } => root_rel,
            AssetResolution::Ambiguous { chosen, .. } => chosen,
            AssetResolution::NotFound => return None,
        };
        Some((reference, file))
    })
}

/// The files a members page's `whole` source names and its public source does not.
pub(crate) fn files_below_the_line(
    source_path: &str,
    public_source: &str,
    whole: &str,
    parse_config: &moss_core::ast::ParseConfig,
    graph: &moss_core::content_graph::ContentGraph,
) -> Vec<String> {
    let public: HashSet<String> = authored_files(source_path, public_source, parse_config, graph).map(|(_, file)| file).collect();
    authored_files(source_path, whole, parse_config, graph).map(|(_, file)| file).filter(|file| !public.contains(file)).collect()
}

/// The members checks a build makes once it has read its pages: stop on an
/// embed its readers may not read, then say which files of members pages and
/// folders are open.
pub(crate) fn check_build(folder: &str, embeds: &[String], files: &[FileInfo], policy: &FilePolicy, mut listed: Vec<MembersFile>) -> Result<(), String> {
    refuse_gated_embeds(embeds)?;
    let scripts = folder_scripts(files, &policy.folders);
    listed.extend(scripts.into_iter().filter(|script| !listed.iter().any(|file| file.file == script.file)).collect::<Vec<_>>());
    crate::system::build_records::records().record_members_files(folder, name_files(folder, listed));
    Ok(())
}

/// Name the files on the list, and return it for the dry run and the publish
/// dialog. A build that ends unchanged repeats the list of the build it keeps,
/// without the closings a publish has made since.
pub(crate) fn name_files(folder: &str, mut listed: Vec<MembersFile>) -> Vec<MembersFile> {
    let live = crate::build::manifest::backfill::published_dir(&crate::moss_paths::MossPaths::new(Path::new(folder)));
    listed.retain(|file| match &file.state {
        FileState::Closed(address) => live.as_ref().is_some_and(|dir| dir.join(address).is_file()),
        _ => true,
    });
    for line in page_lines(&listed) {
        crate::build::cli_output::log_note!("{line}");
    }
    for MembersFile { file, .. } in listed.iter().filter(|file| file.page.is_none()) {
        crate::build::cli_output::log_note!("{file} is in a members folder and is published to everyone. Put members-only data in a CSV or JSON file.");
    }
    listed
}

/// Stop a build that would show a file to readers who may not read it.
fn refuse_gated_embeds(embeds: &[String]) -> Result<(), String> {
    if embeds.is_empty() { return Ok(()); }
    Err(format!(
        "Nothing built: a page embeds a file its readers may not read:\n{}\nMove the embed below \
         `<!--members-only-->` on a page for the same members, or move the file out of the members folder.",
        embeds.join("\n")
    ))
}

/// Whether the body of the page at `rel_path`, under the site folder `root`,
/// is members-only by the rule a build of the folder applies. A page that is
/// in the cloud or cannot be read counts as restricted.
pub fn page_restricted(root: &Path, rel_path: &str) -> bool {
    let rel = logical_path(rel_path.trim_start_matches("./"));
    let path = on_disk(root, &rel);
    if crate::build::icloud::is_evicted(&path) { return true; }
    let Ok(content) = std::fs::read_to_string(path) else { return true };
    public_page(root, &rel, &content).access.is_restricted()
}

/// The page at `rel_path` as everyone may read it, and who may read the rest,
/// for a reader of the file outside the build.
pub fn public_page<'a>(root: &Path, rel_path: &str, content: &'a str) -> AccessProjection<'a> {
    let root = crate::vault::paths::VaultRoot::resolve(root);
    let pages = site_pages(root.path(), &plain_folders(root.path()));
    load(&pages, &root, &crate::build::icloud::is_evicted).project(&logical_path(rel_path.trim_start_matches("./")), content)
}

/// The folders the settings name as plain, for a reader outside the build.
/// Settings that cannot be read fail the build, so nothing is published under them.
pub(crate) fn plain_folders(root: &Path) -> PlainFolders {
    crate::build::site_config::read_project_config(&root.to_string_lossy()).and_then(|config| config.plain_folders()).unwrap_or_default()
}

/// The pages a build of `root` scans, in its walk's order.
pub(crate) fn site_pages(root: &Path, plain: &PlainFolders) -> Vec<FileInfo> {
    let walk = classify::SiteWalk::new(root, plain);
    walkdir::WalkDir::new(root).sort_by(nfc_name_order).into_iter()
        .filter_entry(|e| walk.left_out(e).is_none())
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && classify::is_page_path(e.path()))
        .map(|e| {
            let path = logical_path(e.path().strip_prefix(root).unwrap_or(e.path()));
            let file_type = e.path().extension().map_or(String::new(), |ext| ext.to_string_lossy().to_lowercase());
            FileInfo { path, file_type, size: 0, modified: None }
        })
        .collect()
}

/// Whether the site's settings name members (`[members]` in `.moss/config.toml`).
/// Settings that cannot be read count as naming them.
pub(crate) fn config_declares_members(root: &Path) -> bool {
    crate::build::site_config::read_project_config(&root.to_string_lossy()).map_or(true, |config| config.section(&["members"]).is_some())
}

/// The pages are not read here, so what the last build read of them stands
/// in as evidence that the site uses members.
pub(crate) fn load(files: &[FileInfo], root: &crate::vault::paths::VaultRoot, is_evicted: &dyn Fn(&Path) -> bool) -> SourcePolicy {
    let locate = |p: &str| on_disk(Path::new(root.path()), p);
    // No reserved folders: a home they would displace still restricts here.
    let plain = plain_folders(root.path());
    let scanned = page_map::FrontmatterScanCache::load(&crate::moss_paths::MossPaths::new(root.path()).cache_frontmatter_scan(), &plain, []);
    let (overrides, winners) = page_map::elect_homes_with_evicted(files, root, &HashSet::new(), &locate, is_evicted, &scanned);
    let uses_members = config_declares_members(root.path()) || scanned.declares_members(files);
    SourcePolicy::from_homes(page_map::folder_homes(&winners, &overrides, root.name()).into_iter().map(|home| {
        let path = locate(home);
        let cascade = if is_evicted(&path) { HomeCascade::Pending } else {
            std::fs::read_to_string(path).map_or(HomeCascade::Unreadable, |text| HomeCascade::Read(declared_cascade(&scanned.source_policy.plain_source(home, &text))))
        };
        (home, cascade)
    }), uses_members).with_plain_of(&scanned.source_policy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moss_core::frontmatter::members::{Access, Declaration, Members};

    /// A root given as `.` still elects its self-named home: the root's name
    /// comes from the resolved folder, not the path as typed.
    #[test]
    fn a_self_named_root_home_of_a_dot_root_declares_for_the_site() {
        let parent = tempfile::tempdir().unwrap();
        let site = parent.path().join("journal");
        std::fs::create_dir(&site).unwrap();
        std::fs::write(site.join("journal.md"), "---\ncascade: {members: paid}\n---\nHome").unwrap();
        std::fs::write(site.join("post.md"), "Post").unwrap();
        let files: Vec<_> = ["journal.md", "post.md"].map(|path| FileInfo { path: path.into(), file_type: "md".into(), size: 0, modified: None }).into();
        let root = crate::vault::paths::VaultRoot::resolve_in(Path::new("."), &site);
        let policy = load(&files, &root, &|_| false);
        assert_eq!(policy.inherited("post.md"), Some(Access::Declared(Members::Paid)));
        assert_eq!(policy.inherited("journal.md"), None);
    }

    /// The pre-scan reader applies the same rule to a home it cannot read.
    #[test]
    fn an_unread_home_restricts_only_where_the_settings_or_pages_use_members() {
        let site = tempfile::tempdir().unwrap();
        std::fs::create_dir(site.path().join("notes")).unwrap();
        std::fs::write(site.path().join("notes/index.md"), "Notes").unwrap();
        std::fs::write(site.path().join("notes/article.md"), "Article").unwrap();
        let files: Vec<_> = ["notes/index.md", "notes/article.md"].map(|path| FileInfo { path: path.into(), file_type: "md".into(), size: 0, modified: None }).into();
        let root = crate::vault::paths::VaultRoot::resolve(site.path());
        let unread = |p: &Path| p.ends_with("notes/index.md");
        assert_eq!(load(&files, &root, &unread).inherited("notes/article.md"), None);
        std::fs::write(site.path().join("notes/index.md"), [0xff, 0xfe]).unwrap();
        assert_eq!(load(&files, &root, &|_| false).inherited("notes/article.md"), Some(Access::Denied), "an unreadable home restricts");
        std::fs::create_dir(site.path().join(".moss")).unwrap();
        std::fs::write(site.path().join(".moss/config.toml"), "[members]\n").unwrap();
        assert_eq!(load(&files, &root, &unread).inherited("notes/article.md"), Some(Access::Denied));
    }

    fn site(pages: &[(&str, &[u8])]) -> tempfile::TempDir {
        let site = tempfile::tempdir().unwrap();
        for (path, bytes) in pages {
            let path = site.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        site
    }

    /// Why a file is public is one answer: a script under a restricting
    /// cascade is public by its kind, and nowhere else is it singled out.
    #[test]
    fn a_script_under_a_restricting_cascade_is_public_by_kind() {
        let policy = |homes: &[(&str, Option<Members>)]| SourcePolicy::from_homes(homes.iter().map(|(home, access)| (*home, HomeCascade::Read(access.map(Declaration::legacy)))), false);
        let notes = policy(&[("notes/index.md", Some(Members::Subscribers)), ("notes/open/index.md", Some(Members::Public)), ("ledger/index.md", Some(Members::Paid))]);
        let script = FileAccess::PublicByKind(PublicKind::Script);
        assert_eq!(folder_access(&notes, "notes/detail.js"), script);
        assert_eq!(folder_access(&notes, "notes/charts/regions.MJS"), script);
        assert_eq!(folder_access(&notes, "ledger/totals.js"), script, "a paid cascade restricts too");
        assert_eq!(folder_access(&notes, "detail.js"), FileAccess::Public, "no cascade");
        assert_eq!(folder_access(&notes, "notes/open/detail.js"), FileAccess::Public, "the nearest cascade is public");
        assert_eq!(folder_access(&policy(&[]), "notes/detail.js"), FileAccess::Public);
        assert_eq!(folder_access(&notes, "notes/detail.json"), FileAccess::Gated(Gate::Subscribers));
        assert_eq!(folder_access(&notes, "ledger/detail.json"), FileAccess::Withheld);
        for other in ["notes/site.css", "notes/face.woff2", "notes/cover.jpg"] {
            assert_eq!(folder_access(&notes, other), FileAccess::PublicByKind(PublicKind::Other), "{other}");
        }
        assert_eq!(folder_access(&notes, "notes/article.md"), FileAccess::Public, "a page's access is its render's");
        assert!(folder_access(&notes, "notes/detail.js").is_public());
    }

    #[test]
    fn a_page_declaring_members_is_restricted() {
        let site = site(&[("index.md", b"Home"), ("post.md", b"---\nmembers: paid\n---\nBody")]);
        assert!(page_restricted(site.path(), "post.md"));
    }

    #[test]
    fn a_page_under_a_folder_cascade_is_restricted() {
        let site = site(&[("notes/index.md", b"---\ncascade: {members: paid}\n---\nNotes"), ("notes/article.md", b"Article")]);
        assert!(page_restricted(site.path(), "notes/article.md"));
        assert!(page_restricted(site.path(), "./notes/article.md"), "a path spelled from the folder still meets the cascade");
        assert!(!page_restricted(site.path(), "notes/index.md"), "a home's cascade covers its folder, not itself");
    }

    #[test]
    fn a_public_page_and_a_public_override_are_not_restricted() {
        let site = site(&[
            ("index.md", b"Home"),
            ("post.md", b"Post"),
            ("notes/index.md", b"---\ncascade: {members: subscribers}\n---\nNotes"),
            ("notes/open.md", b"---\nmembers: public\n---\nOpen"),
        ]);
        assert!(!page_restricted(site.path(), "post.md"));
        assert!(!page_restricted(site.path(), "notes/open.md"));
    }

    #[test]
    fn a_page_that_cannot_be_read_is_restricted() {
        let site = site(&[("index.md", b"Home"), ("post.md", &[0xff, 0xfe])]);
        assert!(page_restricted(site.path(), "post.md"));
        assert!(page_restricted(site.path(), "missing.md"));
    }
}
