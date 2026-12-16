//! The folder `moss build` names as its output, which a person uploads to a
//! host of their own. It holds what a publish to such a host sends: no page
//! built for preview only, and nothing [`withheld`] for the moss host. The
//! generation keeps all of it, for the preview and the moss host.

use crate::build::emit::members::withheld;
use crate::build::io_utils::{copy_output, create_output_dir_all, remove_output_dir_all};
use crate::build::scan::path_collision::logical_path;
use crate::moss_paths::MossPaths;
use std::io;
use std::path::{Path, PathBuf};

/// The folder to upload for `generation`: the generation itself when all of it
/// is public, else a copy of its public files. Any earlier copy is gone
/// afterwards. An error means no folder may be named.
pub(crate) fn public_output(mp: &MossPaths, generation: &str) -> Result<PathBuf, String> {
    let _lock = crate::infra::folder_lock::acquire_named(mp.project_root(), "output")?;
    write(mp, generation).map_err(|e| format!("could not write the folder to upload: {e}"))
}

fn write(mp: &MossPaths, generation: &str) -> io::Result<PathBuf> {
    let (from, root) = (mp.generation_dir(generation), mp.public_output_dir());
    let pending = root.with_extension("pending");
    // allow:unlink the folder to upload is beside staging, and the preview serves no file of it
    remove_output_dir_all(&pending)?;
    remove_output_dir_all(&root)?;

    let Some(files) = public_files(&from)? else { return Ok(from) };
    for rel in &files {
        copy(&from.join(rel), &pending.join(generation).join(rel))?;
    }
    // allow:unlink renames the finished copy into place
    std::fs::rename(&pending, &root)?;
    // As deep as the generation, so a relative link still reaches its target.
    Ok(root.join(generation))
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
