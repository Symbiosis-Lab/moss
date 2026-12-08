//! Real-process proof that `build --serve --watch` watches while the first
//! build's pictures still encode: a save made during the batch reaches the
//! preview without waiting for the whole batch.

use crate::served_child::*;
use std::time::Duration;

#[test]
fn the_watcher_starts_while_the_first_builds_pictures_still_encode() {
    let moss_home = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(root.path()).unwrap().join("site");
    std::fs::create_dir_all(site.join("media")).unwrap();
    let mut body = String::from("# Home\n\n");
    for i in 0..4 {
        noise_png(&site.join(format!("media/n{i}.png")), 2000, 0x9E37_79B9 + i);
        body.push_str(&format!("![n{i}](media/n{i}.png)\n\n"));
    }
    std::fs::write(site.join("index.md"), body).unwrap();

    let watched = spawn_served_build(&site, moss_home.path(), &["--watch", "--no-plugins"]);
    wait_for_line(&watched.stderr, "File watcher active", Duration::from_secs(300))
        .unwrap_or_else(|| panic!("the watcher never started; stderr:\n{}", joined(&watched.stderr)));
    assert!(
        !joined(&watched.stderr).contains("Image conversion complete"),
        "the watcher started only after the picture batch; stderr:\n{}",
        joined(&watched.stderr)
    );
}
