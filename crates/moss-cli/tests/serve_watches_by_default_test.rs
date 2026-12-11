//! Real-process proof that `build --serve` alone rebuilds an edited page: a
//! preview that never shows an edit is wrong by default, so watching needs no
//! flag and `--no-watch` is the opt-out.

#[path = "it/served_child.rs"]
mod served_child;

use served_child::*;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

fn get(port: u16, path: &str) -> String {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(s, "GET {path} HTTP/1.0\r\nHost: localhost:{port}\r\n\r\n").unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

#[test]
fn an_edit_is_rebuilt_under_serve_alone() {
    let moss_home = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(root.path()).unwrap().join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\nOriginal sentence.\n").unwrap();

    let child = spawn_served_build(&site, moss_home.path(), &["--no-plugins"]);
    let line = child.wait_for_access_line(Duration::from_secs(60));
    let port = port_from_url_line(&line);
    wait_for_line(&child.stderr, "seal+persist", Duration::from_secs(60))
        .unwrap_or_else(|| panic!("first build never sealed:\n{}", joined(&child.stderr)));
    assert!(get(port, "/").contains("Original sentence."), "premise: the first build is served");

    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\nReplaced sentence.\n").unwrap();

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if get(port, "/").contains("Replaced sentence.") {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the served page never picked up the edit; stderr:\n{}",
            joined(&child.stderr)
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}
