// File-backed storage for the email channel. Five pieces live under
// `.moss/data/email/`:
//   - outbox.jsonl     (operations queue — Add / Remove / SetScope / Import)
//   - subscribers.csv  (local cache of server state)
//   - subscribers-left.txt  (who had left, once that cache no longer says so)
//   - sent.jsonl       (in-flight → confirmed send records, latest wins)
//   - no rejected.jsonl — rejected ops surface via Tauri event + log::warn!
//
// Whole-file replacements go through `infra::atomic_write`, which writes a
// uniquely named sibling temp file and renames it over the destination, so
// two concurrent writers never rename each other's half-written bytes into
// place. We deliberately
// avoid `fs::hard_link` per the moss iCloud safety rule: iCloud "optimize
// storage" eviction zeros files by shared inode, which would silently corrupt
// every hardlinked copy of the outbox/subscribers at once.
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use anyhow::Result;
use chrono::Utc;
use crate::email::types::*;

/// Format an `Utc::now()` timestamp as RFC 3339, e.g. `2026-05-21T13:24:51Z`.
/// Used wherever we need a string-shaped wire-format date (Subscriber,
/// SentRecord) but want to mint a "now" value locally.
fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

// ====== Common helpers ======

pub(crate) fn ensure_parent(p: &Path) -> Result<()> {
    if let Some(parent) = p.parent() { std::fs::create_dir_all(parent)?; }
    Ok(())
}

pub(crate) fn atomic_write(target: &Path, content: &str) -> Result<()> {
    crate::infra::atomic_write::write_atomic(target, content).map_err(anyhow::Error::msg)
}

// ====== Outbox (jsonl) ======

/// Keep the local-only decision and any resulting append together with respect
/// to server acknowledgements. Never hold this guard during a request.
pub(crate) fn subscriber_mutation() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn outbox_append(path: &Path, op: &OutboxOp) -> Result<()> {
    ensure_parent(path)?;
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(op)?)?;
    Ok(())
}

/// Every record of a JSON-lines file, skipping blank lines; none when the
/// file does not exist yet.
fn read_jsonl<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Vec<T>> {
    if !path.exists() { return Ok(vec![]); }
    let mut out = Vec::new();
    for line in BufReader::new(File::open(path)?).lines() {
        let line = line?;
        if line.trim().is_empty() { continue; }
        out.push(serde_json::from_str(&line)?);
    }
    Ok(out)
}

pub fn outbox_read(path: &Path) -> Result<Vec<OutboxOp>> {
    read_jsonl(path)
}

pub fn outbox_remove(path: &Path, ids: &[String]) -> Result<()> {
    let remaining: Vec<OutboxOp> = outbox_read(path)?
        .into_iter().filter(|op| !ids.iter().any(|i| i == op.id())).collect();
    let mut buf = String::new();
    for op in &remaining { buf.push_str(&serde_json::to_string(op)?); buf.push('\n'); }
    atomic_write(path, &buf)
}

// ====== Subscribers (csv) ======

/// Write the subscriber list to `path`. Returns whether the file's content
/// actually changed — `false` when the serialized list was byte-identical to
/// what was already there, in which case nothing is written.
///
/// The caller (`sync::sync_subscribers` / `email_sync_subscribers`) carries
/// this bool all the way to the frontend, so a background refresh that found
/// nothing new can update only its freshness stamp instead of repainting the
/// whole panel.
pub fn subscribers_write(path: &Path, subs: &[Subscriber]) -> Result<bool> {
    let mut buf: Vec<u8> = Vec::new();
    {
        let mut wtr = csv::Writer::from_writer(&mut buf);
        for s in subs { wtr.serialize(s)?; }
        wtr.flush()?;
    }
    let text = String::from_utf8(buf)?;
    // A background refresh runs on the panel's own cadence and often finds
    // nothing new. The site folder is commonly inside iCloud/Google Drive, so
    // an unconditional write here would upload a byte-identical file on every
    // tick. Comparing against what's on disk first — and skipping the write
    // when they match — is the same guard `infra::toml_rewrite::apply_changes`
    // uses for config.toml, for the same reason.
    if let Ok(existing) = std::fs::read_to_string(path) {
        if existing == text {
            return Ok(false);
        }
    }
    note_left(path, subs)?;
    atomic_write(path, &text)?;
    Ok(true)
}

/// The note kept beside the subscriber list at `list`.
fn left_path(list: &Path) -> PathBuf { list.with_file_name("subscribers-left.txt") }

/// Lowercase addresses that had left when the service last named them. A site
/// that is made again starts with no readers, so its own list cannot say who
/// left. This only keeps an address out of an import.
/// Refuses a link: what is read here is written back into the site folder.
pub(crate) fn left_read(list: &Path) -> Result<BTreeSet<String>> {
    let note = left_path(list);
    if note.is_symlink() { anyhow::bail!("Linked subscriber files."); }
    match std::fs::read_to_string(note) {
        Ok(text) => Ok(text.lines().map(str::to_owned).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(e.into()),
    }
}

/// Runs before the list at `path` is replaced by `next`, so an interruption
/// between the two writes cannot forget anybody.
fn note_left(path: &Path, next: &[Subscriber]) -> Result<()> {
    let address = |s: &Subscriber| s.email.trim().to_lowercase();
    // Anyone can type an address into the form, so a pending one does not count as back.
    let confirmed = |s: &Subscriber| s.status == SubscriberStatus::Confirmed;
    let gone = |s: &Subscriber| matches!(s.status, SubscriberStatus::Unsubscribed | SubscriberStatus::Bounced | SubscriberStatus::Complained);
    // A refresh also repairs a damaged list: take the rows that can still be read.
    let before: Vec<Subscriber> = csv::Reader::from_path(path)
        .map(|mut rows| rows.deserialize().flatten().collect()).unwrap_or_default();
    let reading: HashSet<_> = before.iter().filter(|s| confirmed(s)).map(address).collect();
    let noted = left_read(path)?;
    let mut left = noted.clone();
    left.extend(before.iter().filter(|s| gone(s)).map(address).filter(|email| !reading.contains(email)));
    for s in next.iter().filter(|s| confirmed(s) || gone(s)) { left.remove(&address(s)); }
    if left == noted { return Ok(()); }
    atomic_write(&left_path(path), &left.iter().map(|email| format!("{email}\n")).collect::<String>())
}

/// Read `subscribers.csv`'s own mtime, as an RFC 3339 string.
///
/// The freshness stamp on the Subscribers panel falls back to this when
/// nothing has synced yet this session (a fresh app launch, before any
/// background refresh has completed) — it's the best honest answer to "when
/// did we last know this," short of claiming a sync that didn't happen.
/// `None` when the file doesn't exist yet (a site that has never synced).
pub fn subscribers_cache_mtime(path: &Path) -> Result<Option<String>> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let modified: std::time::SystemTime = meta.modified()?;
    let datetime: chrono::DateTime<Utc> = modified.into();
    Ok(Some(datetime.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)))
}

pub fn subscribers_read(path: &Path) -> Result<Vec<Subscriber>> {
    if !path.exists() { return Ok(vec![]); }
    let mut rdr = csv::Reader::from_path(path)?;
    let mut out = Vec::new();
    for r in rdr.deserialize() { out.push(r?); }
    Ok(out)
}

// ====== Sent (jsonl with in_flight → confirmed) ======

pub fn sent_append(path: &Path, rec: &SentRecord) -> Result<()> {
    ensure_parent(path)?;
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(rec)?)?;
    Ok(())
}

pub fn sent_read(path: &Path) -> Result<Vec<SentRecord>> {
    read_jsonl(path)
}

pub fn sent_latest_for_article(path: &Path, article_id: &str) -> Result<Option<SentRecord>> {
    // Multiple lines per article allowed (in_flight → confirmed); latest wins.
    Ok(sent_read(path)?.into_iter().filter(|r| r.article_id == article_id).last())
}

pub fn sent_confirm(path: &Path, send_id: &str, recipient_count: u32) -> Result<()> {
    let mut records = sent_read(path)?;
    for r in records.iter_mut().filter(|r| r.send_id == send_id && r.status == SentStatus::InFlight) {
        r.status = SentStatus::Confirmed;
        r.recipient_count = Some(recipient_count);
        r.sent_at = now_rfc3339();
    }
    sent_replace_all(path, &records)
}

pub fn sent_take_id(path: &Path, from: &str, to: &str) -> Result<()> {
    let mut records = sent_read(path)?;
    for r in records.iter_mut().filter(|r| r.send_id == from) {
        r.send_id = to.to_string();
    }
    sent_replace_all(path, &records)
}

pub fn sent_replace_all(path: &Path, records: &[SentRecord]) -> Result<()> {
    let mut buf = String::new();
    for r in records { buf.push_str(&serde_json::to_string(r)?); buf.push('\n'); }
    atomic_write(path, &buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use crate::email::types::*;

    #[test]
    fn who_left_is_kept_when_a_list_is_replaced_even_a_damaged_one() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("subscribers.csv");
        let row = |email: &str, scope: &str, status| Subscriber {
            email: email.into(), scope: scope.into(), status, subscribed_at: "2026-05-21".into(), legacy_pre_scope: false,
        };
        subscribers_write(&path, &[row("Left@x.com", "", SubscriberStatus::Unsubscribed), row("half@x.com", "en", SubscriberStatus::Unsubscribed),
            row("half@x.com", "de", SubscriberStatus::Confirmed), row("reads@x.com", "", SubscriberStatus::Confirmed),
            row("typed@x.com", "", SubscriberStatus::Unsubscribed), row("typed@x.com", "en", SubscriberStatus::Pending)]).unwrap();
        assert!(!left_path(&path).exists(), "the list itself still says who left");
        let damaged = std::fs::read_to_string(&path).unwrap() + "one,field\n";
        std::fs::write(&path, damaged).unwrap();
        assert!(subscribers_read(&path).is_err());
        subscribers_write(&path, &[]).unwrap();
        assert_eq!(left_read(&path).unwrap().into_iter().collect::<Vec<_>>(), ["left@x.com", "typed@x.com"]);
        subscribers_write(&path, &[row("left@x.com", "", SubscriberStatus::Pending)]).unwrap();
        assert_eq!(left_read(&path).unwrap().len(), 2);
        subscribers_write(&path, &[row("left@x.com", "", SubscriberStatus::Confirmed)]).unwrap();
        assert_eq!(left_read(&path).unwrap().into_iter().collect::<Vec<_>>(), ["typed@x.com"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_note_of_who_left_is_refused_and_not_copied_into_the_site() {
        let (dir, elsewhere) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        let (path, private) = (dir.path().join("subscribers.csv"), elsewhere.path().join("private.txt"));
        std::fs::write(&private, "a private line\n").unwrap();
        subscribers_write(&path, &[Subscriber {
            email: "left@x.com".into(), scope: String::new(), status: SubscriberStatus::Unsubscribed, subscribed_at: String::new(), legacy_pre_scope: false,
        }]).unwrap();
        std::os::unix::fs::symlink(&private, left_path(&path)).unwrap();
        assert!(subscribers_write(&path, &[]).is_err());
        assert!(left_path(&path).is_symlink());
        assert_eq!(std::fs::read_to_string(&private).unwrap(), "a private line\n");
    }

    #[test]
    fn outbox_append_read_remove() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("outbox.jsonl");
        let op1 = OutboxOp::Add { id: "a".into(), ts: 1, email: "x@x.com".into(), scope: "en".into() };
        let op2 = OutboxOp::Remove { id: "b".into(), ts: 2, email: "y@x.com".into() };
        outbox_append(&path, &op1).unwrap();
        outbox_append(&path, &op2).unwrap();
        assert_eq!(outbox_read(&path).unwrap().len(), 2);
        outbox_remove(&path, &["a".into()]).unwrap();
        let rem = outbox_read(&path).unwrap();
        assert_eq!(rem.len(), 1);
        assert_eq!(rem[0].id(), "b");
    }

    // Unix-only: it proves "no write" by making the directory read-only, and a
    // read-only attribute on a Windows directory does not block creating files in it.
    #[cfg(unix)]
    #[test]
    fn subscribers_write_skips_identical_content() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().unwrap();
        let path = dir.path().join("subscribers.csv");
        let subs = vec![Subscriber {
            email: "a@x.com".into(), scope: "en".into(),
            status: SubscriberStatus::Confirmed,
            subscribed_at: "2026-05-21".into(),
            legacy_pre_scope: false,
        }];
        assert_eq!(subscribers_write(&path, &subs).unwrap(), true, "a fresh write should report changed");
        let before = std::fs::read_to_string(&path).unwrap();

        // Make the containing directory read-only: a write attempt (even just
        // creating the sibling temp file the atomic-rename dance starts with)
        // would fail here. The test only passes if subscribers_write actually
        // skips the write for identical content, rather than reproducing the
        // same bytes — a `rename()` over the existing file wouldn't itself
        // need directory-write permission, but creating the new temp file does.
        let mut perms = std::fs::metadata(dir.path()).unwrap().permissions();
        perms.set_mode(0o555);
        std::fs::set_permissions(dir.path(), perms).unwrap();

        let result = subscribers_write(&path, &subs);

        // Restore permissions before TempDir cleans up.
        let mut perms = std::fs::metadata(dir.path()).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(dir.path(), perms).unwrap();

        assert_eq!(result.unwrap(), false, "identical content should be skipped and reported unchanged");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn subscribers_cache_mtime_reads_the_file_mtime_and_is_none_when_absent() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("subscribers.csv");

        assert_eq!(subscribers_cache_mtime(&path).unwrap(), None);

        subscribers_write(&path, &[]).unwrap();
        let mtime = subscribers_cache_mtime(&path).unwrap();
        assert!(mtime.is_some());
        // RFC 3339 round-trips through chrono's own parser.
        chrono::DateTime::parse_from_rfc3339(&mtime.unwrap()).expect("valid RFC 3339");
    }

    #[test]
    fn subscribers_csv_roundtrip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("subscribers.csv");
        // Local CSV writes `subscribed_at` as a plain date string. serde
        // rename means the CSV column header will be `subscribedAt` —
        // round-trip exercises both write and read paths.
        let subs = vec![Subscriber {
            email: "a@x.com".into(), scope: "en".into(),
            status: SubscriberStatus::Confirmed,
            subscribed_at: "2026-05-21".into(),
            legacy_pre_scope: false,
        }];
        subscribers_write(&path, &subs).unwrap();
        let back = subscribers_read(&path).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].email, "a@x.com");
        assert_eq!(back[0].subscribed_at, "2026-05-21");
        assert_eq!(back[0].scope, "en");
        assert_eq!(back[0].status, SubscriberStatus::Confirmed);
        assert!(!back[0].legacy_pre_scope);
    }

    #[test]
    fn sent_in_flight_then_confirm() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("sent.jsonl");
        let rec = SentRecord {
            send_id: "id1".into(), article_id: "a.md".into(),
            audience: Audience::All, status: SentStatus::InFlight,
            recipient_count: None,
            sent_at: now_rfc3339(),
            left_out: vec![], audience_size: None,
        };
        sent_append(&path, &rec).unwrap();
        sent_confirm(&path, "id1", 1247).unwrap();
        let latest = sent_latest_for_article(&path, "a.md").unwrap().unwrap();
        assert_eq!(latest.status, SentStatus::Confirmed);
        assert_eq!(latest.recipient_count, Some(1247));
    }
}
