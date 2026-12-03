//! Real end-to-end "Send logs" round-trip.
//!
//! Exercises the ACTUAL client composition (`read_log_content` +
//! `build_log_payload`) on a realistic, oversized log and ships the payload
//! over real HTTP to a local receiver that stores the body verbatim — exactly
//! what the hosting service's intake does with the `logs` field (which items 1-3 do not
//! change). Confirms end-to-end:
//!   - tail-not-head truncation + head-truncation marker (log > 768 KB),
//!   - the `=== LOG TAIL ===` section marker,
//!   - whole-body PII scrub (email + card) in the log body AND the user note,
//!   - that the `=== DEPLOY START/END … status=failed ===` span survives.

use std::io::{Read, Write};
use std::net::TcpListener;

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn parse_content_length(headers: &str) -> usize {
    headers
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0)
}

#[tokio::test]
async fn send_logs_roundtrip_stores_tail_marked_scrubbed_body() {
    // 1. Receiver: accept one POST, capture the request body, reply 200.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let receiver = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = Vec::new();
        let mut tmp = [0u8; 8192];
        loop {
            let n = stream.read(&mut tmp).unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(hdr_end) = find_subslice(&buf, b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&buf[..hdr_end]).to_string();
                let body_have = buf.len() - (hdr_end + 4);
                if body_have >= parse_content_length(&headers) {
                    break;
                }
            }
        }
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 16\r\n\r\n{\"success\":true}",
        );
        let body_start = find_subslice(&buf, b"\r\n\r\n").unwrap() + 4;
        String::from_utf8_lossy(&buf[body_start..]).to_string()
    });

    // 2. Realistic moss.log in a repo-local temp dir: oldest head (must drop),
    //    >768 KB of noise, then — in the tail — the PII line + the deploy
    //    failure span + the newest line.
    // Repo-local temp dir (house rule: never /tmp or $HOME). Create it so the
    // test is self-sufficient on a fresh checkout / CI, not reliant on the dir
    // pre-existing.
    let test_tmp = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/test-tmp");
    std::fs::create_dir_all(test_tmp).unwrap();
    let tmp = tempfile::TempDir::new_in(test_tmp).unwrap();
    let mut log = String::new();
    log.push_str("HEAD_OLDEST_LINE_should_be_dropped\n");
    log.push_str(&"[INFO] Image cache hit noise line .....\n".repeat(40_000)); // ~1.5 MB
    log.push_str("[INFO] user alice@example.com paid with card 4242424242424242\n");
    log.push_str("=== DEPLOY START d12345ab site=mysite ===\n");
    log.push_str("[ERROR] push failed: upstream returned 500\n");
    log.push_str("=== DEPLOY END d12345ab status=failed ===\n");
    log.push_str("TAIL_NEWEST_LINE_must_survive\n");
    std::fs::write(tmp.path().join("moss.log"), &log).unwrap();

    // 3. REAL client composition.
    let logs = moss::log_report::read_log_content(tmp.path()).unwrap();
    let payload = moss::log_report::build_log_payload(
        "0.7.3-test",
        "macos",
        &logs,
        Some("ping me at alice@example.com"),
    );

    // 4. REAL HTTP POST.
    let client = moss_build::system::proxy_reqwest::client();
    let resp = client
        .post(format!("http://{addr}/api/logs"))
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "receiver accepted the POST");

    // 5. Inspect the STORED body (what seta would persist for `logs`).
    let received = receiver.join().unwrap();
    let stored: serde_json::Value = serde_json::from_str(&received).unwrap();
    let body = stored["logs"].as_str().unwrap();

    // Body opens with DIAGNOSTIC SUMMARY, then LOG TAIL follows.
    assert!(
        body.starts_with("=== DIAGNOSTIC SUMMARY"),
        "diagnostic summary must open the body; got: {}",
        &body[..body.len().min(120)]
    );
    assert!(
        body.contains("=== LOG TAIL ==="),
        "log tail section marker must be present in the body"
    );
    assert!(
        body.contains("truncated"),
        "head truncation is marked (log was > 768 KB)"
    );
    assert!(
        body.contains("TAIL_NEWEST_LINE_must_survive"),
        "the most-recent tail survives"
    );
    assert!(
        !body.contains("HEAD_OLDEST_LINE_should_be_dropped"),
        "the oldest head is dropped"
    );
    assert!(
        body.contains("=== DEPLOY END d12345ab status=failed ==="),
        "the deploy failure span is grep-locatable in the tail"
    );
    assert!(
        body.contains("<email>") && body.contains("<card>"),
        "PII in the log body is scrubbed"
    );
    assert!(
        !body.contains("alice@example.com") && !body.contains("4242424242424242"),
        "raw PII does not survive in the body"
    );
    assert!(
        stored["user_note"].as_str().unwrap().contains("<email>"),
        "user_note is scrubbed too"
    );
    assert!(
        body.len() < 800 * 1024,
        "stored body respects the tail budget, got {} bytes",
        body.len()
    );

    // Drop an evidence artifact for manual inspection.
    std::fs::write(std::path::Path::new(test_tmp).join("roundtrip-stored.log"), body).unwrap();
}
