//! The folder `moss build` names as its output, which a person uploads to a
//! host of their own. It holds what a publish to such a host sends: no page
//! built for preview only, and nothing [`withheld`] for the moss host. The
//! generation keeps all of it, for the preview and the moss host.

use crate::build::emit::members::withheld;
use crate::build::io_utils::{copy_output, create_output_dir_all, remove_output_dir_all, write_output};
use crate::build::scan::path_collision::logical_path;
use crate::build::stat::FileStat;
use crate::build::store_gc::{prune_to_manifest, WholeGeneration};
use crate::moss_paths::MossPaths;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// The folder to upload for `generation`: the generation itself when all of it
/// is public, else a copy of its public files. Nothing else of an earlier copy
/// is there afterwards. An error means no folder may be named.
pub(crate) fn public_output(mp: &MossPaths, generation: &str) -> Result<PathBuf, String> {
    let _lock = crate::infra::folder_lock::acquire_named(mp.project_root(), "output")?;
    write(mp, generation).map_err(|e| format!("could not write the folder to upload: {e}"))
}

/// What the last run left at the output folder, kept beside it. A file there is
/// kept only while its [`FileStat`] proves nobody touched it since: an edit can
/// put size and mtime back, but not ctime.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Receipt {
    generation: String,
    recorded_at: u64,
    files: HashMap<String, Copied>,
}

/// One copied file: the manifest entry of its bytes, and its own stat.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Copied {
    entry: String,
    stat: FileStat,
}

impl Receipt {
    fn load(path: &Path) -> Self {
        // allow:raw_read regenerable build output
        std::fs::read(path).ok().and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default()
    }

    /// The line of `rel` when the file `now` describes is still that copy of
    /// `entry`. Without a ctime and an inode on both there is no proof.
    fn proven(&self, rel: &str, entry: &str, now: Option<FileStat>) -> Option<Copied> {
        let (copied, now) = (self.files.get(rel)?, now?);
        (copied.entry == entry
            && [&copied.stat, &now].iter().all(|stat| stat.ctime.is_some() && stat.inode.is_some())
            && copied.stat.vouches_for(&now, Some(self.recorded_at)))
        .then(|| copied.clone())
    }
}

fn write(mp: &MossPaths, generation: &str) -> io::Result<PathBuf> {
    let (from, root) = (mp.generation_dir(generation), mp.public_output_dir());
    let (pending, receipt_path) = (root.with_extension("pending"), root.with_extension("json"));
    let output = pending.join(generation);
    let last = Receipt::load(&receipt_path);
    // allow:unlink the folder to upload is beside staging, and the preview serves no file of it
    remove_output_dir_all(&pending)?;
    // From here until the end no folder to upload exists, so a failure leaves none.
    create_output_dir_all(&pending)?;
    let last_output = root.join(&last.generation);
    let one_name = Path::new(&last.generation).file_name().is_some_and(|name| name == last.generation.as_str());
    if one_name && is_real_dir(&root) && is_real_dir(&last_output) {
        // allow:unlink moves the last copy out of the folder to upload
        std::fs::rename(&last_output, &output)?;
    }
    // allow:unlink the folder to upload is beside staging, never in it
    remove_output_dir_all(&root)?;

    let Some(files) = public_files(&from)? else {
        // allow:unlink the unfinished copy is beside staging, never in it
        remove_output_dir_all(&pending)?;
        let _ = std::fs::remove_file(&receipt_path); // allow:unlink it describes a folder that is gone
        return Ok(from);
    };
    let whole = WholeGeneration::load(&mp.generations_dir(), generation);
    let entries: HashMap<String, String> = files
        .iter()
        .map(|rel| {
            let entry = whole.as_ref().and_then(|whole| whole.entry_of(&logical_path(rel)));
            (moss_core::slug::slashed(rel), entry.unwrap_or_default().to_string())
        })
        .collect();
    create_output_dir_all(&output)?;
    let stats = prune_to_manifest(&output, &entries)?;

    let recorded_at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut receipt = Receipt { generation: generation.to_string(), recorded_at, files: HashMap::new() };
    for rel in &files {
        let name = moss_core::slug::slashed(rel);
        let entry = &entries[&name];
        let mut line = last.proven(&name, entry, stats.get(&name).map(FileStat::of));
        if line.is_none() {
            let (source, copied) = (from.join(rel), output.join(rel));
            copy(&source, &copied)?;
            // A generation file edited since it was finished is not its entry's bytes.
            let key = logical_path(rel);
            let source_stat = HashMap::from([(key.clone(), std::fs::symlink_metadata(&source)?)]);
            if whole.as_ref().is_some_and(|whole| whole.still_holds(&key, entry, &source, &source_stat)) {
                line = Some(Copied { entry: entry.clone(), stat: FileStat::of(&std::fs::symlink_metadata(&copied)?) });
            }
        }
        receipt.files.extend(line.map(|line| (name, line)));
    }
    // allow:unlink renames the finished copy into place
    std::fs::rename(&pending, &root)?;
    // Without it the next build copies everything again, which is only slower.
    let kept = serde_json::to_vec(&receipt).map_err(io::Error::from).and_then(|json| write_output(&receipt_path, &json));
    if let Err(e) = kept {
        log::info!("the record of the folder to upload was not kept: {e}");
    }
    // As deep as the generation, so a relative link still reaches its target.
    Ok(root.join(generation))
}

/// A folder itself, not a link to one.
fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The files of `from` any host may serve, or `None` when that is all of them.
fn public_files(from: &Path) -> io::Result<Option<Vec<PathBuf>>> {
    let preview_only = super::publish_view::preview_only(from)?;
    let mut public = Vec::new();
    let mut all = true;
    for entry in walkdir::WalkDir::new(from) {
        let entry = entry?;
        if entry.file_type().is_dir() {
            continue;
        }
        let rel = entry.path().strip_prefix(from).map_err(io::Error::other)?;
        let path = logical_path(rel);
        if preview_only.contains(&path) || withheld(&path) {
            all = false;
        } else {
            public.push(rel.to_path_buf());
        }
    }
    Ok((!all).then_some(public))
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(unix)]
    if from.is_symlink() {
        create_output_dir_all(to.parent().unwrap_or(to))?;
        return crate::build::io_utils::replace_with_symlink(&std::fs::read_link(from)?, to);
    }
    copy_output(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `vouches_for` lets a missing ctime or inode pass, for platforms that report none.
    #[cfg(unix)]
    #[test]
    fn a_line_without_a_ctime_or_an_inode_proves_nothing() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "high at noon").unwrap();
        let now = std::fs::symlink_metadata(file.path()).unwrap();
        let whole = FileStat { mtime_nanos: Some(1), ..FileStat::of(&now) };
        let proven = |line: FileStat, now: FileStat| {
            let files = HashMap::from([("tide".to_string(), Copied { entry: "100644:a".into(), stat: line })]);
            Receipt { generation: String::new(), recorded_at: 0, files }.proven("tide", "100644:a", Some(now)).is_some()
        };
        assert!(proven(whole, whole));
        for lacking in [FileStat { ctime: None, ctime_nanos: None, ..whole }, FileStat { inode: None, ..whole }] {
            assert!(!proven(lacking, whole) && !proven(whole, lacking) && !proven(lacking, lacking), "{lacking:?}");
        }
    }
}
