//! Real-process proof that `ownership::request_yield` makes a `--watch`
//! owner give the folder up to whoever claims it next, while a page of its
//! preview is still open, and take it back when that process leaves — the HTTP-requested
//! handoff alongside the owner-record/standby family `folder_owner_record_test.rs`
//! (refusal) and `standby_takeover_test.rs` (takeover-on-crash) already
//! cover. Shares the same process-spawning idioms with both via
//! `served_child.rs`.

#[path = "it/served_child.rs"]
mod served_child;

use served_child::*;
use std::time::{Duration, Instant};

/// A previewed page keeps `/__moss/reload` open for as long as it is on
/// screen, so a server that waited for its connections would never let go.
#[tokio::test]
async fn a_yielded_folder_goes_to_the_next_process_and_comes_back_with_a_page_open() {
    use moss_build::ops::serve::ownership::{find_live_owner, request_yield, YieldOutcome};
    use std::io::{Read, Write};

    let _guard = MOSS_HOME_ENV_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let moss_home = tempfile::tempdir().expect("tempdir for MOSS_HOME");
    let site_root = tempfile::tempdir().expect("tempdir for the site copy");
    copy_dir_recursive(&fixture_input_dir(), site_root.path());
    let site_dir = std::fs::canonicalize(site_root.path()).expect("canonicalize the site copy");
    // This process's own `find_live_owner` and `request_yield` read it.
    std::env::set_var("MOSS_HOME", moss_home.path());

    let mut a = spawn_served_build(&site_dir, moss_home.path(), &["--no-plugins"]);
    let a_port = port_from_url_line(&a.wait_for_access_line(Duration::from_secs(30)));
    assert_eq!(find_live_owner(&site_dir).await.expect("A owns the folder").pid, a.child.id());

    let mut page = std::net::TcpStream::connect(("127.0.0.1", a_port)).expect("connect the open page");
    write!(page, "GET /__moss/reload HTTP/1.1\r\nHost: 127.0.0.1:{a_port}\r\n\r\n").expect("open the reload stream");

    // And a request still arriving, which A cannot end: it must not hold the folder either.
    let mut slow = std::net::TcpStream::connect(("127.0.0.1", a_port)).expect("connect the slow request");
    write!(slow, "GET / HTTP/1.1\r\nHost: 127.0.0.1:{a_port}\r\n").expect("send half a request");

    // B is already standing by, as a second editor's preview would be, so
    // the five seconds below hold no process start.
    let mut b = spawn_served_build(&site_dir, moss_home.path(), &["--no-plugins"]);
    wait_for_line(&b.stderr, "standing by", Duration::from_secs(30))
        .unwrap_or_else(|| panic!("B never stood by; stderr:\n{}", joined(&b.stderr)));

    assert_eq!(request_yield(&site_dir).await.expect("yield request"), YieldOutcome::Accepted);
    let yielded = Instant::now();
    let a_lines_before_b = a.stderr_len();

    let b_url = loop {
        match find_live_owner(&site_dir).await {
            Some(owner) if owner.pid == b.child.id() => break owner.url,
            _ if yielded.elapsed() > Duration::from_secs(5) => panic!(
                "B did not get the folder within five seconds of the yield; A:\n{}\nB:\n{}",
                joined(&a.stderr),
                joined(&b.stderr)
            ),
            _ => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    };

    // A ends the stream it was told to stop serving, so the page can find B.
    page.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut rest = Vec::new();
    let ended = page.read_to_end(&mut rest);
    assert!(ended.is_ok(), "A kept the page's stream open after yielding ({:?} on): {ended:?}", yielded.elapsed());

    let a_ready = a.wait_for_access_line_after(a_lines_before_b, Duration::from_secs(10));
    assert!(a_ready.contains(&b_url), "A's stand-by line must give B's address, got: {a_ready}");
    wait_for_line(&a.stderr, "standing by", Duration::from_secs(10))
        .unwrap_or_else(|| panic!("A never stood by; stderr:\n{}", joined(&a.stderr)));

    let a_lines_before_return = a.stderr_len();
    b.child.kill().expect("kill B");
    let _ = b.child.wait();
    b.join_drain_threads();

    let a_again = port_from_url_line(&a.wait_for_access_line_after(a_lines_before_return, Duration::from_secs(60)));
    let owner = find_live_owner(&site_dir)
        .await
        .unwrap_or_else(|| panic!("A is found again once it serves again; A:\n{}\nB:\n{}", joined(&a.stderr), joined(&b.stderr)));
    assert_eq!((owner.pid, owner.url), (a.child.id(), format!("http://127.0.0.1:{a_again}")));

    drop(slow);
    a.child.kill().expect("kill A");
    let _ = a.child.wait();
    a.join_drain_threads();
    std::env::remove_var("MOSS_HOME");
}

/// Another process takes `a`'s folder and leaves again. Returns `a`'s stderr
/// length from before the return, and the port it serves on after it.
async fn give_the_folder_away_and_get_it_back(a: &ServedChild, site: &std::path::Path, moss_home: &std::path::Path) -> (usize, u16) {
    use moss_build::ops::serve::ownership::{find_live_owner, request_yield, YieldOutcome};

    let mut b = spawn_served_build(site, moss_home, &["--no-plugins"]);
    wait_for_line(&b.stderr, "standing by", Duration::from_secs(30))
        .unwrap_or_else(|| panic!("B never stood by; stderr:\n{}", joined(&b.stderr)));

    assert_eq!(request_yield(site).await.expect("yield request"), YieldOutcome::Accepted);
    let yielded = Instant::now();
    while find_live_owner(site).await.map(|o| o.pid) != Some(b.child.id()) {
        assert!(yielded.elapsed() < Duration::from_secs(10), "B never took the folder; A:\n{}", joined(&a.stderr));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    wait_for_line(&a.stderr, "standing by", Duration::from_secs(30))
        .unwrap_or_else(|| panic!("A never stood by; stderr:\n{}", joined(&a.stderr)));
    let before_return = a.stderr_len();
    b.child.kill().expect("kill B");
    let _ = b.child.wait();
    b.join_drain_threads();
    let port = port_from_url_line(&a.wait_for_access_line_after(before_return, Duration::from_secs(60)));
    (before_return, port)
}

fn home_page(port: u16) -> String {
    use std::io::{Read, Write};
    let mut page = String::new();
    if let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) {
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let _ = write!(stream, "GET / HTTP/1.0\r\nHost: localhost:{port}\r\n\r\n");
        let _ = stream.read_to_string(&mut page);
    }
    page
}

/// The watcher here is blind, as when the system loses the file event, so
/// only the sweep can find a save.
#[tokio::test]
async fn a_save_after_the_folder_comes_back_shows_even_when_its_event_is_lost() {
    let _guard = MOSS_HOME_ENV_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let moss_home = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(root.path()).unwrap().join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.md"), "# Home\n").unwrap();
    std::env::set_var("MOSS_HOME", moss_home.path());

    // With a finished build on disk, the returned server starts on that build
    // and shows a save only if the rebuild moves it.
    let built = std::process::Command::new(env!("CARGO_BIN_EXE_moss-cli")).arg("build").arg(&site).arg("--no-plugins").output().unwrap();
    assert!(built.status.success() && moss_build::moss_paths::MossPaths::new(&site).current_ptr().exists(), "{}", String::from_utf8_lossy(&built.stderr));

    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_moss-cli"));
    command.arg("build").arg(&site).args(["--serve", "--no-plugins"]);
    command.env("MOSS_TEST_WATCH_BLIND", "1").env("MOSS_TEST_SWEEP_TICK_MS", "300");
    let mut a = spawn_piped(command, moss_home.path());
    a.wait_for_access_line(Duration::from_secs(60));
    let (_, port) = give_the_folder_away_and_get_it_back(&a, &site, moss_home.path()).await;

    // The returning watch looks once for pages saved before it started. The
    // first save may be found that way; once it shows, that look is over.
    for text in ["Saved during the return.", "Saved after the return."] {
        std::fs::write(site.join("index.md"), format!("# Home\n\n{text}\n")).unwrap();
        let saved = Instant::now();
        while !home_page(port).contains(text) {
            // Under the 20 s a finished build waits before it replaces the last one.
            assert!(saved.elapsed() < Duration::from_secs(10), "{text:?} never showed; stderr:\n{}", joined(&a.stderr));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    a.child.kill().expect("kill A");
    let _ = a.child.wait();
    a.join_drain_threads();
    std::env::remove_var("MOSS_HOME");
}

/// A watch that took its folder back still previews: a picture added after
/// the return is left to the background rather than decoded in front of the save.
#[tokio::test]
async fn a_watch_back_from_a_yield_leaves_a_new_picture_to_the_background() {
    let _guard = MOSS_HOME_ENV_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let moss_home = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(root.path()).unwrap().join("site");
    std::fs::create_dir_all(site.join("media")).unwrap();
    std::fs::write(site.join("index.md"), "# Home\n").unwrap();
    std::env::set_var("MOSS_HOME", moss_home.path());

    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_moss-cli"));
    command.arg("build").arg(&site).args(["--serve", "--no-plugins"]).env("MOSS_LOG_LEVEL", "debug");
    let mut a = spawn_piped(command, moss_home.path());
    a.wait_for_access_line(Duration::from_secs(60));
    let (before_return, _) = give_the_folder_away_and_get_it_back(&a, &site, moss_home.path()).await;
    let back = Instant::now();
    while !a.stderr.lock().unwrap()[before_return..].iter().any(|l| l.contains("File watcher active")) {
        assert!(back.elapsed() < Duration::from_secs(30), "A never watched again; stderr:\n{}", joined(&a.stderr));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let saved = a.stderr_len();
    noise_png(&site.join("media/new.png"), 600, 0x27D4_EB2F);
    std::fs::write(site.join("index.md"), "# Home\n\n![new](media/new.png)\n").unwrap();
    let rebuilt = Instant::now();
    let lines = loop {
        let lines = a.stderr.lock().unwrap()[saved..].to_vec();
        if let Some(end) = lines.iter().position(|l| l.contains("build.summary")) { break lines[..end].to_vec() }
        assert!(rebuilt.elapsed() < Duration::from_secs(120), "the save never rebuilt; stderr:\n{}", joined(&a.stderr));
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let decoded: Vec<_> = lines.iter().filter(|l| l.contains("Media meta cache miss for")).collect();
    assert!(decoded.is_empty(), "the returned watch decoded the new picture in front of the save: {decoded:?}");

    a.child.kill().expect("kill A");
    let _ = a.child.wait();
    a.join_drain_threads();
    std::env::remove_var("MOSS_HOME");
}
