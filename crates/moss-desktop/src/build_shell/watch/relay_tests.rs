//! The headless watch relay must reach the SSE carrier (`/__moss/events`).
//!
//! Layer rationale: the defect lives in the app-side relay between the watch
//! rebuild and the event carrier — `emit_tier2` returns early on `app: None`
//! BEFORE translating `FileChanged`, so a browser attached to a headless
//! `moss build --serve --watch` never hears the one event that carries the
//! rebuild's change set. No jsdom or moss-build-internal test can see this:
//! the dead arm is in `crates/moss-desktop`, and the observable contract is bytes on
//! `/__moss/events`. So this test drives the real headless rebuild path
//! (`trigger_rebuild_with_lock` with `app: None`, exactly what headless watch
//! and the sweep dispatch) against a real preview server, and asserts the
//! `FileChanged` frame arrives on the wire.

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

/// Everything received on the SSE socket so far, for a failure message that
/// shows what DID arrive rather than just "nothing matched".
pub(super) type WireLog = Arc<Mutex<Vec<u8>>>;

pub(super) fn spawn_sse_reader(port: u16, token: &str) -> WireLog {
    let log: WireLog = Arc::new(Mutex::new(Vec::new()));
    let token = token.to_string();
    let out = log.clone();
    // Handshake synchronously so the subscription exists before this function
    // returns — `handle_events` subscribes to the bus before streaming, so
    // response headers on the wire mean no later publish can be missed.
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port))
        .expect("connect to the preview server");
    stream
        .set_read_timeout(Some(std::time::Duration::from_millis(500)))
        .unwrap();
    // HTTP/1.0 keeps the body identity-framed (no chunk headers interleaved
    // with the SSE text), so a plain substring search over the log is sound.
    write!(
        stream,
        "GET /__moss/events HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nX-Moss-Token: {token}\r\n\r\n"
    )
    .unwrap();
    let mut headers = Vec::new();
    let mut byte = [0u8; 1];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !headers.ends_with(b"\r\n\r\n") {
        assert!(
            std::time::Instant::now() < deadline,
            "no response headers from /__moss/events; got: {}",
            String::from_utf8_lossy(&headers)
        );
        match stream.read(&mut byte) {
            Ok(1) => headers.push(byte[0]),
            Ok(_) => panic!("server closed the event stream during the handshake"),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(e) => panic!("handshake read failed: {e}"),
        }
    }
    let head = String::from_utf8_lossy(&headers).into_owned();
    assert!(head.contains(" 200 "), "event stream refused: {head}");
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => out.lock().unwrap().extend_from_slice(&buf[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => return,
            }
        }
    });
    log
}

fn wire_contains(log: &WireLog, needle: &str, wait: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + wait;
    loop {
        if String::from_utf8_lossy(&log.lock().unwrap()).contains(needle) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_watch_rebuild_publishes_file_changed_on_the_sse_carrier() {
    let tmp = tempfile::tempdir().unwrap();
    // NOT the tempdir itself: `tempfile` names it `.tmpXXXX`, and a hidden
    // vault root scans as empty — both builds would legitimately produce no
    // diff and the test would time out for the wrong reason.
    let vault = tmp.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    let folder = vault.to_string_lossy().to_string();
    std::fs::write(vault.join("index.md"), "# Home\n\nfirst body\n").unwrap();

    // Initial build, headless — gives the rebuild a manifest to diff against.
    crate::build::build_with_options(&folder, false, None, None, true, true, None, true)
        .await
        .expect("initial build");

    // The preview server, exactly as headless `--serve` runs it.
    let ctx = moss_build::ops::serve::InvokeCtx::standalone();
    let site_dir =
        moss_build::ops::serve::serve_dir_for_site_path(vault.join(".moss").to_str().unwrap());
    let cell = site_dir.into_cell();
    let (port, _, _shutdown_tx) = moss_build::ops::serve::start_server(
        moss_build::ops::serve::ServeConfig {
            invoke: Some(ctx.clone()),
            ..moss_build::ops::serve::ServeConfig::new(cell, 63700)
        },
    )
    .await
    .expect("preview server should start");
    let token = ctx.token().expect("start_server binds the served vault").to_string();

    let wire = spawn_sse_reader(port, &token);

    // A real content change, then the watcher's own rebuild path with no app —
    // the exact call headless watch and the sweep make.
    std::fs::write(
        vault.join("index.md"),
        "# Home\n\na completely different second body\n",
    )
    .unwrap();
    crate::build_shell::watch::trigger_rebuild_with_lock(
        &crate::build_shell::watch::RebuildHost::resolve(None, &super::open_race_tests::a_session(&folder)),
        None,
        &[],
        crate::build::BuildTrigger::Full,
        crate::build::BuildReason::Watch,
    )
    .await;

    // The rebuild has fully run (the no-worker path builds inline), so the
    // publish — if the relay is alive — already happened; 10s covers only
    // socket delivery.
    let got_file_changed =
        wire_contains(&wire, "\"kind\":\"FileChanged\"", std::time::Duration::from_secs(10));
    if !got_file_changed {
        let seen = String::from_utf8_lossy(&wire.lock().unwrap()).into_owned();
        panic!(
            "headless watch rebuild produced no FileChanged on /__moss/events — \
             the browser attached to `moss build --serve --watch` cannot refresh. \
             Frames that DID arrive:\n{seen}"
        );
    }
}

/// The app's own rename reaches the preview even when the rebuild carries no
/// pairs (a coalesced request, the sweep, a thaw): the page is reported as
/// moved, not deleted, so the preview follows it instead of going home.
#[tokio::test(flavor = "multi_thread")]
async fn an_announced_rename_is_reported_as_moved_by_a_rebuild_with_no_pairs() {
    let tmp = tempfile::tempdir().unwrap();
    let vault = tmp.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    let folder = vault.to_string_lossy().to_string();
    std::fs::write(vault.join("index.md"), "# Home\n").unwrap();
    std::fs::write(vault.join("announced-a.md"), "# Alpha\n\nbody\n").unwrap();

    crate::build::build_with_options(&folder, false, None, None, true, true, None, true)
        .await
        .expect("initial build");
    let old_output = crate::build::load_previous_hashes(&folder)
        .source_to_output
        .get("announced-a.md")
        .cloned()
        .expect("the first build knows announced-a.md");

    let ctx = moss_build::ops::serve::InvokeCtx::standalone();
    let site_dir =
        moss_build::ops::serve::serve_dir_for_site_path(vault.join(".moss").to_str().unwrap());
    let cell = site_dir.into_cell();
    let (port, _, _shutdown_tx) = moss_build::ops::serve::start_server(
        moss_build::ops::serve::ServeConfig {
            invoke: Some(ctx.clone()),
            ..moss_build::ops::serve::ServeConfig::new(cell, 63710)
        },
    )
    .await
    .expect("preview server should start");
    let token = ctx.token().expect("start_server binds the served vault").to_string();
    let wire = spawn_sse_reader(port, &token);

    super::announced::announce_renames(&vault, vec![("announced-a.md".into(), "announced-b.md".into())]);
    std::fs::rename(vault.join("announced-a.md"), vault.join("announced-b.md")).unwrap();
    // Edited as well as moved: the engine pairs a rename by itself only when
    // the bytes are the same, so here only the announced pair can pair it.
    std::fs::write(vault.join("announced-b.md"), "# Alpha\n\nbody, edited after the move\n").unwrap();
    crate::build_shell::watch::trigger_rebuild_with_lock(
        &crate::build_shell::watch::RebuildHost::resolve(None, &super::open_race_tests::a_session(&folder)),
        None,
        &[],
        crate::build::BuildTrigger::Full,
        crate::build::BuildReason::Watch,
    )
    .await;

    // The event bus is process-wide, so a sibling test's rebuild can publish
    // here too: pick this vault's frame by the page it changed.
    assert!(
        wire_contains(&wire, "announced-b/index.html", std::time::Duration::from_secs(10)),
        "no FileChanged for announced-b.md arrived: {}",
        String::from_utf8_lossy(&wire.lock().unwrap())
    );
    let seen = String::from_utf8_lossy(&wire.lock().unwrap()).into_owned();
    let frame = seen
        .lines()
        .find(|l| l.contains("\"kind\":\"FileChanged\"") && l.contains("announced-b/index.html"))
        .expect("a FileChanged frame for announced-b.md");
    let json: serde_json::Value =
        serde_json::from_str(frame.trim_start_matches("data:").trim()).expect("frame json");
    let event = &json["payload"]["payload"];
    let moved = event["moved_output_paths"]
        .as_array()
        .unwrap_or_else(|| panic!("no moved_output_paths in {frame}"));
    assert!(
        moved.iter().any(|p| p[0] == old_output.as_str()),
        "the old output {old_output} must be reported as moved, got {frame}"
    );
    let deleted = event["deleted_paths"].as_array().cloned().unwrap_or_default();
    assert!(
        !deleted.iter().any(|p| p == old_output.as_str()),
        "the old output must not be reported deleted, got {frame}"
    );
    assert!(
        super::announced::with_held(&vault, &[]).is_empty(),
        "the rebuild that used the announced rename must forget it"
    );
}
