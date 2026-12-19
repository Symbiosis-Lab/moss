//! The watcher must never see moss's own build output.
//!
//! ```bash
//! cargo test --test watch_self_trigger_test
//! ```
//!
//! # Why this test exists, and why it is shaped like this
//!
//! A build whose output reaches moss's own watcher costs a rebuild, and can
//! loop forever. An exclusion at one more filter site never settles it, and a
//! test of the *predicate* passes while the invariant is broken.
//!
//! So this asserts the invariant directly: take exactly what the app subscribes
//! to, run a real build, and require that nothing under it changed — every
//! path keeps its change time and size, and no path appears or disappears.
//! A write a watcher would report always moves one of those: the file's own
//! stamp, or, for a file created and removed inside the build, its folder's.
//!
//! It reads the filesystem rather than a live watcher's events because event
//! delivery is no witness under load: macOS's fseventsd delivered this test's
//! own setup writes seconds after the watch began, and a real write later
//! than any fixed wait. Reproducing the actual failure needs a 4000-file
//! FSEvents buffer overflow on macOS; this needs one build. It would have
//! caught instances 1, 2, 3 and 5.

use notify::RecursiveMode;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long to wait after the build returns: it hands its media/seal work to
/// background tasks, and a snapshot taken the instant `build_sync` returns
/// would miss their writes.
const SETTLE: Duration = Duration::from_secs(3);

fn write(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
}

/// A site with enough shape to exercise the parts of the pipeline that write:
/// pages, a nested folder, an image (asset pipeline + variants), and a theme.
fn fixture(root: &Path) {
    write(&root.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n\n![pic](pic.png)\n");
    write(&root.join("about.md"), "---\ntitle: About\n---\n\nAbout this site.\n");
    for i in 0..5 {
        write(
            &root.join("posts").join(format!("post-{i}.md")),
            &format!("---\ntitle: Post {i}\n---\n\nBody {i}.\n\n![pic](../pic.png)\n"),
        );
    }
    // A 1x1 PNG — enough for the asset pipeline to emit variants into the
    // build tree, which is the write burst that started the loop.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    fs::create_dir_all(root).unwrap();
    fs::write(root.join("pic.png"), PNG).unwrap();
    // All four `watched: true` registry entries must exist, or `watch_targets`
    // skips them and the test never subscribes to the very paths that are both
    // watched AND written inside `.moss/`. `data/social/` and `assets/` are the
    // two moss writes into itself — a future build step dropping a byte in
    // either would reopen the loop, and without these the test stays green.
    write(&root.join(".moss/theme/style.css"), "body { color: red }\n");
    write(&root.join(".moss/config.toml"), "title = \"Test\"\n");
    fs::create_dir_all(root.join(".moss/assets")).unwrap();
    fs::create_dir_all(root.join(".moss/data/social")).unwrap();
}

#[test]
fn build_produces_no_watcher_events() {
    let dir = tempfile::Builder::new()
        .prefix("moss_watch_self_trigger")
        .tempdir()
        .unwrap();
    let root = dir.path().to_path_buf();
    fixture(&root);

    // Build once first. Creating `.moss/` happens exactly once in a project's
    // life; the loop this test guards is a steady-state property.
    moss::build_sync(&root.to_string_lossy(), false).expect("first build failed");

    // Exactly what the app subscribes to — not a set this test invents, or it
    // would be testing itself.
    let targets = moss::build::watch::scope::watch_targets_with_error(&root)
        .expect("complete fixture watch targets");
    assert!(!targets.is_empty(), "fixture produced no watch targets");

    let before = snapshot(&targets);
    moss::build_sync(&root.to_string_lossy(), false).expect("second build failed");
    std::thread::sleep(SETTLE);
    let after = snapshot(&targets);

    let seen: Vec<&PathBuf> = before
        .keys()
        .chain(after.keys())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();

    if !seen.is_empty() {
        let listed: Vec<String> = seen
            .iter()
            .map(|p| p.strip_prefix(&root).unwrap_or(p).display().to_string())
            .collect();
        panic!(
            "a build changed {} path(s) moss's own watcher subscribes to:\n  {}\n\n\
             Each one costs a rebuild, and that rebuild writes them again. \
             If the path is something moss writes, add it to \
             `moss_build::moss_paths::MOSS_PATH_RULES` — that registry is what \
             `watch_targets` subscribes from, and adding it there fixes every \
             filter site at once.",
            listed.len(),
            listed.join("\n  ")
        );
    }
}

/// What a watcher on `targets` would see change: the change time and size of
/// every path under a recursive target, and of a non-recursive target and its
/// files. A folder under a non-recursive target is recorded as present only:
/// a change inside it reaches no watcher there.
fn snapshot(targets: &[(PathBuf, RecursiveMode)]) -> BTreeMap<PathBuf, Option<(SystemTime, u64)>> {
    let mut out = BTreeMap::new();
    for (target, mode) in targets {
        let recursive = *mode == RecursiveMode::Recursive;
        let depth = if recursive { usize::MAX } else { 1 };
        for entry in walkdir::WalkDir::new(target).max_depth(depth).into_iter().flatten() {
            let Ok(meta) = entry.path().symlink_metadata() else { continue };
            if !recursive && entry.depth() == 1 && meta.is_dir() {
                // A folder's own recursive target, if it has one, keeps its stamp.
                out.entry(entry.path().to_path_buf()).or_insert(None);
            } else {
                out.insert(entry.path().to_path_buf(), Some((change_time(&meta), meta.len())));
            }
        }
    }
    out
}

#[cfg(unix)]
fn change_time(meta: &fs::Metadata) -> SystemTime {
    use std::os::unix::fs::MetadataExt;
    UNIX_EPOCH + Duration::new(meta.ctime() as u64, meta.ctime_nsec() as u32)
}

#[cfg(not(unix))]
fn change_time(meta: &fs::Metadata) -> SystemTime {
    meta.modified().unwrap_or(UNIX_EPOCH)
}
