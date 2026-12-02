//! What moss did while sending a copy, appended to the folder's
//! `.moss/logs/send.log` so a failed send can be read afterwards, from any
//! computer the folder syncs to.
//!
//! One JSON object per line: `at`, `send` (the copy's note id), `channel`,
//! `step`, `detail`. A step is written only while a send holds its channel in
//! that folder, so the app's panel steps and a plugin's console find the copy
//! without knowing about copies; a channel's id is its plugin's id. No
//! article text, cookies or tokens: callers pass counts and names, details
//! are capped, and anything shaped like a token is cut.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_BYTES: u64 = 256 * 1024;
const DETAIL_CHARS: usize = 300;
const TOKEN_RUN: usize = 32;

type Key = (PathBuf, String);

/// (folder, channel) → the note ids of the copies being sent, newest last.
static SENDING: Mutex<BTreeMap<Key, Vec<String>>> = Mutex::new(BTreeMap::new());

fn sending() -> std::sync::MutexGuard<'static, BTreeMap<Key, Vec<String>>> {
    SENDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// One key for a folder however it is reached: a plugin's engine holds the
/// resolved path, a send the path it was given.
fn key(folder: &Path, channel: &str) -> Key {
    (folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf()), channel.to_string())
}

/// The file, under the folder.
pub fn path(folder: &Path) -> PathBuf {
    folder.join(".moss/logs/send.log")
}

/// Holds `channel`'s send in `folder` until dropped. Overlapping sends on one
/// channel each hold it; steps go to the newest still holding, whatever order
/// they end in.
pub struct Sending { key: Key, send: String }

/// Mark `send` as the copy `channel` is sending in `folder`.
pub fn begin(folder: &Path, channel: &str, send: &str) -> Sending {
    let key = key(folder, channel);
    sending().entry(key.clone()).or_default().push(send.to_string());
    Sending { key, send: send.to_string() }
}

impl Drop for Sending {
    fn drop(&mut self) {
        let mut map = sending();
        let Some(held) = map.get_mut(&self.key) else { return };
        if let Some(i) = held.iter().rposition(|s| *s == self.send) {
            held.remove(i);
        }
        if held.is_empty() {
            map.remove(&self.key);
        }
    }
}

/// Append a step of `channel`'s send in `folder`; nothing when no send holds it.
/// A log that cannot be written never stops a send.
pub fn note(folder: &Path, channel: &str, step: &str, detail: &str) {
    let Some(send) = sending().get(&key(folder, channel)).and_then(|h| h.last().cloned()) else {
        return;
    };
    let line = serde_json::json!({
        "at": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "send": send,
        "channel": channel,
        "step": step,
        "detail": clean(detail),
    });
    let _ = append(&path(folder), &format!("{line}\n"));
}

fn append(file: &Path, line: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(file).is_ok_and(|m| m.len() >= MAX_BYTES) {
        std::fs::rename(file, file.with_file_name("send.1.log"))?;
    }
    // allow:raw_write an append to the folder's own log, not build output; no truncate
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(line.as_bytes())
}

/// Cut what looks like a key or token, then cap the length.
fn clean(detail: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for c in detail.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '=') {
            run.push(c);
        } else {
            out.push_str(&cut(&run));
            run.clear();
            out.push(c);
        }
    }
    out.push_str(&cut(&run));
    if out.chars().count() > DETAIL_CHARS {
        out = out.chars().take(DETAIL_CHARS).chain(std::iter::once('…')).collect();
    }
    out
}

/// A token is one long stretch of letters mixed with digits; a slug or a
/// file name is short words joined by `-` or `_`.
fn cut(run: &str) -> String {
    let token = run.split(['-', '_']).any(|w| {
        w.len() >= TOKEN_RUN && w.bytes().any(|b| b.is_ascii_digit()) && w.bytes().any(|b| b.is_ascii_alphabetic())
    });
    if token { "…".to_string() } else { run.to_string() }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn lines(folder: &Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(path(folder)).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn a_step_is_written_only_while_its_send_is_held() {
        let dir = tempfile::tempdir().unwrap();
        note(dir.path(), "linkedin", "fill-start", "before");
        {
            let _held = begin(dir.path(), "linkedin", "ab12cd34");
            note(dir.path(), "linkedin", "fill-start", "2 parts, 3 pictures");
            note(dir.path(), "mastodon", "job", "another channel, not sending");
        }
        note(dir.path(), "linkedin", "fill-end", "after");
        let got = lines(dir.path());
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0]["send"], "ab12cd34");
        assert_eq!(got[0]["channel"], "linkedin");
        assert_eq!(got[0]["step"], "fill-start");
        assert_eq!(got[0]["detail"], "2 parts, 3 pictures");
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_reached_through_a_link_is_the_same_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("site"), dir.path().join("link"));
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let _held = begin(&link, "x", "id-1");
        note(&real, "x", "console", "warn: slow");
        assert_eq!(lines(&real).len(), 1);
    }

    #[test]
    fn overlapping_sends_hand_the_channel_on_in_any_order() {
        let dir = tempfile::tempdir().unwrap();
        let a = begin(dir.path(), "x", "id-a");
        let b = begin(dir.path(), "x", "id-b");
        drop(a);
        note(dir.path(), "x", "reveal", "while b holds");
        drop(b);
        note(dir.path(), "x", "reveal", "after both");
        let got = lines(dir.path());
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0]["send"], "id-b");
        let _c = begin(dir.path(), "x", "id-c");
        let d = begin(dir.path(), "x", "id-d");
        drop(d);
        note(dir.path(), "x", "reveal", "c again");
        assert_eq!(lines(dir.path())[1]["send"], "id-c");
    }

    #[test]
    fn tokens_are_cut_and_details_capped() {
        let token = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9abc";
        assert_eq!(clean(&format!("Bearer {token} refused")), "Bearer … refused");
        assert_eq!(clean("a.png, b%20c.png"), "a.png, b%20c.png");
        let url = "https://example.org/notes-on-web3-and-the-future-of-publishing-2026/cover_image_final_v2.png";
        assert_eq!(clean(url), url);
        let long = "word ".repeat(100);
        assert_eq!(clean(&long).chars().count(), DETAIL_CHARS + 1);
    }

    #[test]
    fn a_full_log_rotates_to_one_older_generation() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, vec![b'.'; MAX_BYTES as usize]).unwrap();
        let _held = begin(dir.path(), "x", "id-1");
        note(dir.path(), "x", "job", "first after the cap");
        assert_eq!(std::fs::metadata(file.with_file_name("send.1.log")).unwrap().len(), MAX_BYTES);
        assert_eq!(lines(dir.path()).len(), 1);
    }
}
