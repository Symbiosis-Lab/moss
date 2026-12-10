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

/// With the watcher blind, only the sweep can see a save. Nothing is sealed
/// until the picture batch ends, so the sweep judges the save against the
/// shown build alone, and the page shows before the seal. The save waits out
/// the watcher's start-time check, which would otherwise catch it first.
#[test]
fn a_save_the_watcher_missed_during_the_first_picture_batch_shows_before_the_seal() {
    let moss_home = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(root.path()).unwrap().join("site");
    std::fs::create_dir_all(site.join("media")).unwrap();
    let mut body = String::from("# Home\n\n");
    for i in 0..6 {
        noise_png(&site.join(format!("media/n{i}.png")), 2400, 0x9E37_79B9 + i);
        body.push_str(&format!("![n{i}](media/n{i}.png)\n\n"));
    }
    std::fs::write(site.join("index.md"), &body).unwrap();

    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_moss-cli"));
    command
        .arg("build")
        .arg(&site)
        .args(["--serve", "--watch", "--no-plugins"])
        .env("MOSS_TEST_WATCH_BLIND", "1")
        .env("MOSS_TEST_SWEEP_TICK_MS", "300");
    let child = spawn_piped(command, moss_home.path());
    let port = port_from_url_line(&child.wait_for_access_line(Duration::from_secs(300)));
    wait_for_line(&child.stderr, "File watcher active", Duration::from_secs(300))
        .unwrap_or_else(|| panic!("the watcher never started; stderr:\n{}", joined(&child.stderr)));
    assert!(!joined(&child.stderr).contains("seal+persist"), "premise: the batch outlasts the watcher's start; stderr:\n{}", joined(&child.stderr));

    std::thread::sleep(Duration::from_secs(1));
    std::fs::write(site.join("index.md"), format!("{body}A sentence saved mid-batch.\n")).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(300);
    loop {
        let page = ureq::get(&format!("http://localhost:{port}/")).call().ok().and_then(|r| r.into_string().ok()).unwrap_or_default();
        if page.contains("A sentence saved mid-batch.") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the save never showed; stderr:\n{}", joined(&child.stderr));
        std::thread::sleep(Duration::from_millis(100));
    }
    let log = joined(&child.stderr);
    assert!(!log.contains("seal+persist"), "the save showed only after the seal; stderr:\n{log}");
    assert!(log.contains("Sweep caught") && !log.contains("saved before the watcher started"), "the sweep did not catch the save; stderr:\n{log}");

    // A few more passes: the stash the rebuild showed must hold the save, or
    // the sweep finds it again and warns of a rebuild that changed nothing.
    std::thread::sleep(Duration::from_secs(2));
    let log = joined(&child.stderr);
    assert!(!log.contains("seal+persist"), "premise: those passes ran before the seal; stderr:\n{log}");
    assert!(!log.contains("survived their rebuild"), "the sweep judged the save again after its rebuild; stderr:\n{log}");
}
