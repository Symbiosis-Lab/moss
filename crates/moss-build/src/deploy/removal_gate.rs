//! Publish guards for lost addresses and older source content.
//!
//! An address a published site has served is a promise: links and
//! subscriptions to it live outside the site. A publish that would stop
//! serving one for a reason other than the author deleting its source is
//! refused until the author either keeps the address working or accepts losing
//! it. The list comes from the build's own comparison with the last publish
//! (`manifest::change_set::removed_addresses`); this module owns what the gate
//! does with it and how it reads.

use crate::build::manifest::change_set::{PendingRemoval, RemovalCause, RemovalReason, RemovedAddress};
use crate::build::feeds::redirect_table::moves_a_folder;
use crate::build::served_path::served_address;

/// A collision verdict belongs to the sealed render, regardless of later builds.
pub(crate) fn refuse_output_collisions(sealed: &crate::build::manifest::SealedManifest) -> Result<(), String> {
    let messages = &sealed.site_hashes_view().output_collisions;
    if messages.is_empty() { Ok(()) } else { Err(messages.join("\n")) }
}

/// How many addresses a message names before counting the rest.
pub(crate) const LIST_CAP: usize = 20;

/// One address and what became of it, in plain words.
pub(crate) fn cause_line(r: &RemovedAddress) -> String {
    let at = served_address(&r.path);
    // Both reasons are read off a recorded source.
    let src = r.source.as_deref().unwrap_or(&r.path);
    match r.reason {
        RemovalReason::AuthorRemoved => return format!("{at} is gone because you deleted its source ({src})."),
        RemovalReason::Withheld => return format!("{at} is no longer published because {src} says `draft: true`."),
        RemovalReason::HeldCopy => return format!("{at} is no longer published because {src} is a copy your cloud drive left beside another page."),
        _ => {}
    }
    pending_line(&r.pending())
}

/// One `[redirects]` line as it goes in `.moss/config.toml`, each address
/// quoted the way TOML reads it back.
pub(crate) fn redirect_line(old: &str, new: &str) -> String {
    let quoted = |s: &str| toml::Value::String(s.to_string()).to_string();
    format!("{} = {}", quoted(old), quoted(new))
}

/// The words for a pending removal, built from its structured cause.
pub(crate) fn pending_line(p: &PendingRemoval) -> String {
    let at = &p.address;
    match &p.cause {
        RemovalCause::Moved { to } => format!(
            "{at} now lives at {to}. To keep the old link working, add {} under [redirects] in .moss/config.toml.",
            redirect_line(at, to)
        ),
        RemovalCause::StillInFolder { source } => {
            format!("{at} is still in your folder ({source}) but is no longer published.")
        }
        RemovalCause::Generated => format!("{at} is no longer published."),
        RemovalCause::Opened => format!("{at} was for members only and would be open to everyone."),
        RemovalCause::InInbox { source } => format!("{at} is public, and its file is in a form's inbox ({source})."),
    }
}

/// One entry of the refusal: a folder that two or more moved addresses share
/// (`old`, `new`, the output paths under it), or one address on its own.
enum Group<'a> {
    Folder { old: String, new: String, paths: Vec<String> },
    One(&'a PendingRemoval),
}

/// The pending removals grouped for the refusal. A moved file's folder pair is
/// its two parent folders when its name is unchanged, a moved page's is its two
/// addresses, and a pair is lifted to its parents while the folder names match
/// and that parent pair is moved too, so a folder moved with its subfolders is
/// one group.
fn groups(pending: &[PendingRemoval]) -> Vec<Group<'_>> {
    fn parent(a: &str) -> Option<&str> {
        let t = a.strip_suffix('/').unwrap_or(a);
        t.rfind('/').map(|i| &t[..=i])
    }
    fn last(a: &str) -> &str {
        a.trim_end_matches('/').rsplit('/').next().unwrap_or("")
    }
    let folder_pair = |p: &PendingRemoval| -> Option<(String, String)> {
        let RemovalCause::Moved { to } = &p.cause else { return None };
        if p.address.ends_with('/') {
            return to.ends_with('/').then(|| (p.address.clone(), to.clone()));
        }
        let (old_dir, new_dir) = (parent(&p.address)?, parent(to)?);
        (last(&p.address) == last(to) && old_dir != new_dir).then(|| (old_dir.to_string(), new_dir.to_string()))
    };
    // Only a line that would move a folder is suggested as one.
    let pair = |p: &PendingRemoval| folder_pair(p).filter(|(old, new)| moves_a_folder(old, new));
    let pairs: Vec<Option<(String, String)>> = pending.iter().map(pair).collect();
    let known: std::collections::BTreeSet<(String, String)> = pairs.iter().flatten().cloned().collect();
    let lift = |mut p: (String, String)| loop {
        match (parent(&p.0), parent(&p.1)) {
            (Some(a), Some(b)) if last(&p.0) == last(&p.1) && known.contains(&(a.to_string(), b.to_string())) => {
                p = (a.to_string(), b.to_string());
            }
            _ => return p,
        }
    };
    let folders: Vec<Option<(String, String)>> = pairs.into_iter().map(|p| p.map(lift)).collect();
    let mut members: std::collections::BTreeMap<&(String, String), Vec<String>> = std::collections::BTreeMap::new();
    for (p, f) in pending.iter().zip(&folders) {
        if let Some(f) = f { members.entry(f).or_default().push(p.path.clone()) }
    }
    let mut printed = std::collections::BTreeSet::new();
    let mut groups = Vec::new();
    for (p, folder) in pending.iter().zip(&folders) {
        match folder.as_ref().filter(|f| members[f].len() > 1) {
            Some(f) if printed.insert(f) => {
                groups.push(Group::Folder { old: f.0.clone(), new: f.1.clone(), paths: members[f].clone() })
            }
            Some(_) => {}
            None => groups.push(Group::One(p)),
        }
    }
    groups
}

/// The refusal's lines: one `[redirects]` line for each folder that two or
/// more moved addresses share, and [`pending_line`] for every other address.
fn grouped_lines(pending: &[PendingRemoval]) -> Vec<String> {
    groups(pending)
        .into_iter()
        .map(|g| match g {
            Group::Folder { old, new, paths } => format!(
                "{} pages under {old} now live under {new}. To keep them working, add {} under [redirects] \
                 in .moss/config.toml.",
                paths.len(),
                redirect_line(&old, &new)
            ),
            Group::One(p) => pending_line(p),
        })
        .collect()
}

/// A `[redirects]` line that keeps moved addresses working: `from` = `to`,
/// and the output paths of the pending removals it keeps.
#[derive(Clone, Debug, serde::Serialize, specta::Type, PartialEq, Eq)]
pub struct ProposedRedirect {
    pub from: String,
    pub to: String,
    pub paths: Vec<String>,
}

/// The redirects that keep every moved address working: one per folder moved
/// together, one per other move.
pub fn proposed_redirects(pending: &[PendingRemoval]) -> Vec<ProposedRedirect> {
    groups(pending)
        .into_iter()
        .filter_map(|g| match g {
            Group::Folder { old, new, paths } => Some(ProposedRedirect { from: old, to: new, paths }),
            Group::One(PendingRemoval { path, address, cause: RemovalCause::Moved { to } }) => {
                Some(ProposedRedirect { from: address.clone(), to: to.clone(), paths: vec![path.clone()] })
            }
            Group::One(_) => None,
        })
        .collect()
}

/// [`proposed_redirects`] as they go in `.moss/config.toml`.
pub(crate) fn redirect_lines(pending: &[PendingRemoval]) -> Vec<String> {
    proposed_redirects(pending).iter().map(|r| redirect_line(&r.from, &r.to)).collect()
}

/// Where a capped list is given in full.
pub(crate) const JSON_LISTS_ALL: &str = "`moss publish --dry-run --json` lists every one";

/// The cut line of a list `moss publish --dry-run --json` gives in full.
pub(crate) fn more_in_json<T>(rest: &[T]) -> String {
    format!("and {} more; {JSON_LISTS_ALL}", rest.len())
}

/// `items` indented two spaces, one per line, the first `LIST_CAP`, then a cut
/// line saying how many more.
pub(crate) fn capped_lines<T>(items: &[T], line: impl Fn(&T) -> String) -> String {
    capped_lines_cut(items, line, |rest| format!("and {} more", rest.len()))
}

/// [`capped_lines`] with the cut line worded by the caller, who can say what
/// was cut (`rest` is everything past the cap).
pub(crate) fn capped_lines_cut<T>(
    items: &[T],
    line: impl Fn(&T) -> String,
    cut: impl Fn(&[T]) -> String,
) -> String {
    let mut out: String = items.iter().take(LIST_CAP).map(|i| format!("  {}\n", line(i))).collect();
    if items.len() > LIST_CAP {
        out.push_str(&format!("  {}\n", cut(&items[LIST_CAP..])));
    }
    out
}

/// The refusal, which has to stand on its own: a caller with no accept button
/// shows only this text.
pub(crate) fn refusal_text(pending: &[PendingRemoval]) -> String {
    let (inbox, rest): (Vec<PendingRemoval>, Vec<PendingRemoval>) =
        pending.iter().cloned().partition(|p| matches!(p.cause, RemovalCause::InInbox { .. }));
    let (opened, lost): (Vec<PendingRemoval>, Vec<PendingRemoval>) =
        rest.into_iter().partition(|p| p.cause == RemovalCause::Opened);
    // The inbox leads: its pages are public until a publish takes them down.
    let sections = [(inbox, inbox_section as fn(&[PendingRemoval]) -> String), (opened, opened_section), (lost, lost_section)]
        .iter()
        .filter(|(section, _)| !section.is_empty())
        .map(|(section, text)| text(section))
        .collect::<String>();
    // One flag accepts every section, so it is named once, after all of them.
    format!("Nothing published — {sections}To accept everything listed, publish with `moss publish --accept-removals`.")
}

fn inbox_section(pending: &[PendingRemoval]) -> String {
    let (head, them, files) = if pending.len() == 1 {
        ("1 page in a form's inbox is public on your site".to_string(), "it", "its file")
    } else {
        (format!("{} pages in a form's inbox are public on your site", pending.len()), "them", "their files")
    };
    format!(
        "{head}:\n{}An inbox is private. Accept this to take {them} offline, or move {files} out of the inbox to keep {them} public.\n",
        capped_lines_cut(pending, pending_line, more_in_json),
    )
}

fn opened_section(pending: &[PendingRemoval]) -> String {
    let (head, them) = if pending.len() == 1 {
        ("1 address that was for members only would be open to everyone".to_string(), "it")
    } else {
        (format!("{} addresses that were for members only would be open to everyone", pending.len()), "them")
    };
    format!(
        "{head}:\n{}Either keep {them} for members (`members:` on the page, or `cascade:` on its folder's home), or accept that.\n",
        capped_lines_cut(pending, pending_line, more_in_json),
    )
}

fn lost_section(pending: &[PendingRemoval]) -> String {
    let (head, pages, them) = if pending.len() == 1 {
        ("1 page would go offline, and you did not remove it".to_string(), "the page", "it")
    } else {
        (format!("{} pages would go offline, and you did not remove them", pending.len()), "the pages", "them")
    };
    format!(
        "{head}:\n{}Either keep {pages} working (for a moved page, add the redirect shown), or accept losing {them}.\n",
        capped_lines_cut(&grouped_lines(pending), String::clone, more_in_json),
    )
}

/// The refusal for an upload that has no sources: every missing page is
/// unexplained, because nothing here could show the author deleted it.
pub(crate) fn prebuilt_refusal(paths: &[String]) -> String {
    let pending: Vec<PendingRemoval> = paths
        .iter()
        .map(|path| PendingRemoval {
            path: path.clone(),
            address: served_address(path),
            cause: RemovalCause::Generated,
        })
        .collect();
    format!(
        "{} A prebuilt folder has no sources to show you deleted a page on purpose, so every missing page counts.",
        refusal_text(&pending)
    )
}

/// The refusal for `folder_path`, or `None` when the last build found nothing
/// the author has not accepted.
pub(crate) fn refusal_for(folder_path: &str) -> Option<String> {
    let pending = crate::system::build_records::records().pending_removals(folder_path);
    (!pending.is_empty()).then(|| refusal_text(&pending))
}

/// Compare only sources this generation publishes, against actual publishes to its target.
pub(crate) fn stale_content(
    folder: &std::path::Path,
    sealed: &crate::build::manifest::SealedManifest,
) -> std::collections::BTreeMap<String, String> {
    use super::history::{HistoryStore, Trigger};
    let records = HistoryStore::in_vault(folder).list_records();
    let target = crate::build::manifest::backfill::publish_target(&crate::moss_paths::MossPaths::new(folder));
    let publishes: Vec<_> = records.iter().map(|(_, r)| r)
        .filter(|r| r.trigger == Trigger::Publish && target.as_ref().is_none_or(|t| &r.target == t)).collect();
    let mut stale = std::collections::BTreeMap::new();
    let Some(latest) = publishes.last() else { return stale };
    let uids: std::collections::HashMap<&str, &str> =
        sealed.published_uids().filter_map(|(src, meta)| Some((src, meta.uid.as_deref()?))).collect();
    for (src, hash) in crate::build::manifest::change_set::page_source_hashes(sealed.site_hashes_view()) {
        let Some(previous) = latest.entries.get(&src) else { continue };
        if previous.hash == hash { continue; }
        if uids.get(src.as_str()).is_some_and(|uid| differs_only_by_the_stamp(folder, &src, &hash, uid, &previous.hash)) { continue; }
        let mtime = sealed.sources().get(&src).and_then(|m| m.stat.mtime_nanos.map(|n| (m.stat.mtime, n)));
        let older_time = mtime.zip(previous.source_mtime).is_some_and(|(now, before)| now < before);
        let older_hash = publishes.iter().any(|r| r.target == latest.target
            && r.entries.get(&src).is_some_and(|e| e.hash == hash));
        if older_time || older_hash {
            // Acceptance expires when either side of the proposed rollback changes.
            stale.insert(src, format!("{}:{}", previous.hash, hash));
        }
    }
    stale
}

/// Whether the source is the published page give or take the note ID moss
/// writes into it after a publish: without it, as a copy from a checkout or a
/// sync has it, or with it, for history written before a publish recorded the
/// stamped bytes.
fn differs_only_by_the_stamp(folder: &std::path::Path, src: &str, hash: &str, uid: &str, published: &str) -> bool {
    let digest = |text: &str| crate::build::render::blocking::source_metadata(None, text.as_bytes()).hash;
    let path = crate::build::scan::path_collision::on_disk(folder, src);
    let Ok(Some(text)) = crate::build::cloud_readiness::read_input_if_present(&path) else { return false };
    if digest(&text) != hash {
        return false;
    }
    let others = match super::landed::with_uid_stamp(&text, uid) {
        Ok(Some(stamped)) => vec![stamped],
        _ if crate::build::markdown::parse_typed_frontmatter(&text).uid.as_deref() == Some(uid) => unstamped_shapes(&text),
        _ => return false,
    };
    others.iter().any(|other| digest(other) == published)
}

/// The page as it may have read before `with_uid_stamp`: the field added to
/// its block, an empty `uid:` filled in, or the whole block written for it.
fn unstamped_shapes(text: &str) -> Vec<String> {
    let remove = moss_core::frontmatter::FieldEdit::Remove { key: "uid".into() };
    let mut shapes: Vec<String> = moss_core::frontmatter::edit_fields(text, &[remove]).into_iter().collect();
    let Some(span) = moss_core::frontmatter::frontmatter_span(text) else { return shapes };
    let Some(fields) = text.get(span.fields.clone()) else { return shapes };
    let mut at = span.fields.start;
    for line in fields.split_inclusive('\n') {
        let end = at + line.len();
        if let (true, Some(before), Some(after)) = (line.starts_with("uid:"), text.get(..at), text.get(end..)) {
            let newline = if line.ends_with("\r\n") { "\r\n" } else if line.ends_with('\n') { "\n" } else { "" };
            // Setting a null `uid` rewrites its whole line, so how it was written is lost.
            shapes.extend(["uid:", "uid: ", "uid: ~", "uid: null"].map(|empty| format!("{before}{empty}{newline}{after}")));
            if let (true, Some(body)) = (fields == line, text.get(span.body..)) {
                shapes.push(format!("{}{body}", if text.starts_with('\u{feff}') { "\u{feff}" } else { "" }));
            }
        }
        at = end;
    }
    shapes
}

fn stale_refusal_text(pages: &[String]) -> Option<String> {
    if pages.is_empty() { return None; }
    Some(format!(
        "Nothing published — these pages would roll back to older source content:\n{}\nRestore the current files and rebuild. \
         If this is a deliberate revert, accept it with `moss publish --accept-stale-content`.",
        pages.iter().map(|p| format!("  {p}")).collect::<Vec<_>>().join("\n"),
    ))
}

pub(crate) fn refuse_stale_generation(folder: &std::path::Path, sealed: &crate::build::manifest::SealedManifest) -> Result<(), String> {
    let pending = crate::system::build_records::records().unaccepted_stale_content(
        &folder.to_string_lossy(), stale_content(folder, sealed),
    );
    stale_refusal_text(&pending).map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(paths: &[&str]) -> std::collections::HashMap<String, String> {
        paths.iter().map(|p| (p.to_string(), "100644:0123456789abcdef".to_string())).collect()
    }

    /// An address that was for members only and is now served whole to
    /// everyone refuses the publish; one that stays gated, or becomes gated,
    /// or is gone altogether, is not opened.
    #[test]
    fn an_address_that_was_for_members_and_would_be_open_refuses_the_publish() {
        use crate::build::manifest::change_set::opened_addresses;
        let last = files(&["index.html", "post/index.html", "_gated/post/index.html", "_gated/map/rows.csv", "_gated/kept/index.html", "kept/index.html", "_gated/gone.csv"]);
        let now = files(&["index.html", "post/index.html", "map/rows.csv", "_gated/kept/index.html", "kept/index.html", "_gated/new.csv"]);
        let mut opened = opened_addresses(&last, &now);
        opened.sort();
        assert_eq!(opened, ["map/rows.csv", "post/index.html"]);

        let pending: Vec<PendingRemoval> = opened.iter().map(|path| RemovedAddress {
            path: path.clone(), reason: RemovalReason::Opened, moved_to: None, source: None,
        }.pending()).collect();
        assert_eq!(
            refusal_text(&pending),
            "Nothing published — 2 addresses that were for members only would be open to everyone:\n  \
             /map/rows.csv was for members only and would be open to everyone.\n  \
             /post/ was for members only and would be open to everyone.\n\
             Either keep them for members (`members:` on the page, or `cascade:` on its folder's home), or accept that.\n\
             To accept everything listed, publish with `moss publish --accept-removals`."
        );
        let accepted = opened.into_iter().collect();
        let removed = [RemovedAddress { path: "post/index.html".into(), reason: RemovalReason::Opened, moved_to: None, source: None }];
        assert!(crate::build::manifest::change_set::pending_removals(&removed, Some(&accepted)).is_empty(), "accepting publishes");
        assert_eq!(crate::build::manifest::change_set::pending_removals(&removed, None).len(), 1);
    }
}
