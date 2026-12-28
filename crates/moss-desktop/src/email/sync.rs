// Sync orchestration for the email channel. Glue between the outbox/
// subscribers/sent storage and the EmailClient HTTP surface.
//
// - drain_outbox: applies queued ops via `EmailClient::apply_ops`, persists
//   the server-returned canonical subscriber state, surfaces rejected and
//   partial-import results via callbacks (event-bus targets at the command
//   layer), and clears the outbox of every op the server acknowledged
//   (applied + rejected + partial — none retry).
// - sync_subscribers / sync_sent: thin reconciliation helpers that overwrite
//   the local CSV / JSONL with the server's authoritative listing.
// - full_sync: drain_outbox -> sync_subscribers (only if drain emptied the
//   outbox, otherwise an outbox surviving the apply would get clobbered) ->
//   sync_sent.
// - record_send_result / send_progress: a send seta finishes in the
//   background stays in flight locally until seta reports it sent.
//
// Unit tests live at the Tauri-command integration layer: drain_outbox takes
// a concrete `&EmailClient`, so testing the orchestration requires an HTTP
// mock, which is already set up there. The pieces this module
// glues together (storage::* and EmailClient::*) have their own coverage.
use std::path::Path;
use anyhow::Result;
use crate::email::client::EmailClient;
use crate::email::{storage, types::*};

fn snapshot(path: &Path) -> Result<Vec<u8>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

// A generic refresh can repair damaged rows, but only ghost-state can release
// a hold. Refuse repair if a damaged record could itself contain a hold.
fn reconcile(path: &Path, before: &[u8], mut rows: Vec<Subscriber>) -> Result<Option<bool>> {
    if snapshot(path)? != before { return Ok(None); }
    let mut retained = Vec::new();
    // A missing header or an open quote can consume a whole held row.
    let marker = |v: &[u8]| v.windows(b"held".len()).any(|part| part == b"held");
    if marker(before) {
        let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(before);
        let header = reader.byte_headers()?.clone();
        let expected = ["email", "scope", "status", "subscribedAt", "legacyPreScope"];
        anyhow::ensure!(matches!(header.len(), 4 | 5)
            && header.iter().eq(expected.map(str::as_bytes).into_iter().take(header.len())), "Damaged subscriber header");
        for record in reader.byte_records() {
            let record = record?;
            if !record.iter().any(marker) { continue; }
            anyhow::ensure!(record.len() == header.len()
                && !record.iter().any(|v| v.contains(&b'\n') || v.contains(&b'\r'))
                && record.get(3) != Some(b"held".as_slice()), "Damaged subscriber record");
            let row: Subscriber = record.deserialize(Some(&header))?;
            anyhow::ensure!(moss_build::identity::verify_email::validate_email(&row.email).is_ok(), "Damaged subscriber address");
            if row.status == SubscriberStatus::Held { retained.push(row); }
        }
    }
    let held: std::collections::HashSet<_> = retained.iter()
        .map(|r| r.email.trim().to_ascii_lowercase()).collect();
    if !held.is_empty() {
        let mut seen = std::collections::HashSet::new();
        for row in &mut rows {
            let email = row.email.trim().to_ascii_lowercase();
            if held.contains(&email) {
                seen.insert(email);
                if matches!(row.status, SubscriberStatus::Pending | SubscriberStatus::Confirmed | SubscriberStatus::Unverified) {
                    row.status = SubscriberStatus::Held;
                }
            }
        }
        rows.extend(retained.into_iter().filter(|r| !seen.contains(&r.email.trim().to_ascii_lowercase())));
    }
    storage::subscribers_write(path, &rows).map(Some)
}

// Only the first ack of an operation may notify. A later edit can append
// while the request runs, so never trust a response to name unsent rows.
fn settle(path: &Path, sent: &[String], reply: &mut SyncResult) -> Result<bool> {
    let queue = storage::outbox_read(path)?;
    let sent: std::collections::HashSet<_> = sent.iter().map(String::as_str).collect();
    let mut pending: std::collections::HashSet<_> = queue.iter().map(OutboxOp::id)
        .filter(|id| sent.contains(id)).collect();
    let all = sent.len() == pending.len();
    let mut done = Vec::new();
    let mut take = |id: &str| {
        let first = pending.remove(id);
        if first { done.push(id.to_owned()); }
        first
    };
    reply.rejected.retain(|r| take(&r.id));
    reply.partial.retain(|p| take(&p.op_id));
    for id in &reply.applied { take(id); }
    if !done.is_empty() { storage::outbox_remove(path, &done)?; }
    Ok(all && pending.is_empty())
}

/// Apply the queued outbox ops, persist the new canonical subscriber state,
/// surface rejected/partial outcomes via the supplied callbacks, and clear
/// the outbox of every acknowledged op.
///
/// No-op (returns `Ok(false)`) when the outbox is empty. Otherwise returns
/// whether the canonical-state write actually changed subscribers.csv (see
/// `storage::subscribers_write`).
pub async fn drain_outbox(
    client: &EmailClient,
    data_dir: &Path,
    emit_rejected: impl Fn(&RejectedOp) + Send,
    emit_partial: impl Fn(&PartialResult) + Send,
) -> Result<bool> {
    let outbox_path = data_dir.join("outbox.jsonl");
    let subs_path = data_dir.join("subscribers.csv");

    let (ops, before) = {
        let _guard = storage::subscriber_mutation();
        let ops = storage::outbox_read(&outbox_path)?;
        if ops.is_empty() { return Ok(false); }
        (ops, snapshot(&subs_path)?)
    };

    let sent: Vec<_> = ops.iter().map(|op| op.id().to_owned()).collect();
    let mut result = client
        .apply_ops(ops)
        .await
        .map_err(|e| anyhow::anyhow!("apply_ops failed: {e}"))?;

    let changed = {
        let _guard = storage::subscriber_mutation();
        if settle(&outbox_path, &sent, &mut result)? {
            reconcile(&subs_path, &before, result.state)
        } else { Ok(None) }
    };

    // 2. Surface rejections + partials via event + log (no on-disk persistence).
    for r in &result.rejected {
        log::warn!(target: "email", "op rejected: {} ({})", r.id, r.reason);
        emit_rejected(r);
    }
    for p in &result.partial {
        log::warn!(
            target: "email",
            "op partial: {} applied={} remaining={} ({})",
            p.op_id, p.rows_applied, p.rows_remaining, p.reason
        );
        emit_partial(p);
    }

    // full_sync fetches authoritative state after the queue empties, even
    // when a competing refresh won or the previous GET failed before restart.
    Ok(changed?.unwrap_or(false))
}

/// Replace the local subscribers.csv with the server's authoritative list.
/// Returns whether the write actually changed the file's content.
pub async fn sync_subscribers(client: &EmailClient, data_dir: &Path) -> Result<bool> {
    let path = data_dir.join("subscribers.csv");
    let before = snapshot(&path)?;
    let subs = client
        .list_subscribers()
        .await
        .inspect_err(|_e| {
            // The message leaves out why a connection failed; a failing test prints it.
            #[cfg(test)]
            eprintln!("list_subscribers: {_e:?}");
        })
        .map_err(|e| anyhow::anyhow!("list_subscribers failed: {e}"))?;
    let _guard = storage::subscriber_mutation();
    if !storage::outbox_read(&data_dir.join("outbox.jsonl"))?.is_empty() { return Ok(false); }
    reconcile(&path, &before, subs)?.ok_or_else(|| anyhow::anyhow!("Subscriber list changed during refresh"))
}

/// Replace sent.jsonl with the server's authoritative send history.
pub async fn sync_sent(client: &EmailClient, data_dir: &Path) -> Result<()> {
    let records = client
        .list_sent()
        .await
        .map_err(|e| anyhow::anyhow!("list_sent failed: {e}"))?;
    storage::sent_replace_all(&data_dir.join("sent.jsonl"), &records)
}

/// Confirm the local record of a send seta has finished, or deduped (an
/// earlier call sent it; the article is still emailed once). A send seta is
/// still finishing stays in flight, which resumes under the same send id.
///
/// seta answers with another id than `asked` when another computer is already
/// sending the letter; the record takes that id, the one the send is followed by.
pub fn record_send_result(sent_path: &Path, asked: &str, result: &SendResult) -> Result<()> {
    if result.send_id != asked {
        storage::sent_take_id(sent_path, asked, &result.send_id)?;
    }
    match result.state {
        None | Some(SendState::Sent) => storage::sent_confirm(sent_path, &result.send_id, result.recipient_count),
        Some(_) => Ok(()),
    }
}

/// One send's state from seta; confirms the local record once it is sent.
pub async fn send_progress(client: &EmailClient, data_dir: &Path, send_id: &str) -> Result<SendProgress> {
    let progress = client
        .send_progress(send_id)
        .await
        .map_err(|e| anyhow::anyhow!("send_progress failed: {e}"))?;
    if progress.state == SendState::Sent {
        storage::sent_confirm(&data_dir.join("sent.jsonl"), send_id, progress.recipient_count)?;
    }
    Ok(progress)
}

/// Drain pending ops, then (if drain emptied the outbox) refresh subscribers
/// from the server, then refresh sent history.
///
/// The subscribers refresh is skipped if the outbox still has ops after
/// drain: that would indicate an in-flight enqueue race, and clobbering the
/// canonical state we just wrote from `apply_ops` with a separate `GET
/// /subscribers` could discard ops the server is mid-applying.
///
/// Returns whether subscribers.csv's content changed — the OR of whatever
/// `drain_outbox` and `sync_subscribers` each report. `email_sync_subscribers`
/// carries this to the frontend so a refresh that found nothing new can
/// update only its freshness stamp instead of repainting the whole panel.
pub async fn full_sync(
    client: &EmailClient,
    data_dir: &Path,
    emit_rejected: impl Fn(&RejectedOp) + Send + Clone,
    emit_partial: impl Fn(&PartialResult) + Send + Clone,
) -> Result<bool> {
    let mut changed = drain_outbox(client, data_dir, emit_rejected.clone(), emit_partial.clone()).await?;
    if storage::outbox_read(&data_dir.join("outbox.jsonl"))?.is_empty() {
        changed |= sync_subscribers(client, data_dir).await?;
    }
    sync_sent(client, data_dir).await?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_incomplete_ack_removes_only_acknowledged_ops_and_refuses_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("outbox.jsonl");
        let sent = ["first".to_owned(), "second".to_owned()];
        for id in &sent {
            storage::outbox_append(&path, &OutboxOp::Remove {
                id: id.clone(), ts: 1, email: "reader@example.test".into(),
            }).unwrap();
        }
        let mut reply = SyncResult {
            applied: vec!["first".into()], state: vec![], rejected: vec![], partial: vec![],
        };
        assert!(!settle(&path, &sent, &mut reply).unwrap());
        let persisted = storage::outbox_read(&path).unwrap();
        assert_eq!(persisted.iter().map(OutboxOp::id).collect::<Vec<_>>(), ["second"]);
    }

    #[test]
    fn ghost_competing_acknowledgements_settle_once_and_leave_later_edits_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("outbox.jsonl");
        for id in ["a", "b", "c", "later"] {
            storage::outbox_append(&path, &OutboxOp::Remove {
                id: id.into(), ts: 1, email: "reader@example.test".into(),
            }).unwrap();
        }
        let mut reply = SyncResult {
            applied: vec!["a".into(), "later".into()], state: vec![],
            rejected: vec![RejectedOp { id: "b".into(), reason: "invalid".into() }],
            partial: vec![PartialResult { op_id: "c".into(), rows_applied: 1, rows_remaining: 1, reason: "quota".into() }],
        };
        let sent = ["a".to_owned(), "b".into(), "c".into()];
        assert!(settle(&path, &sent, &mut reply).unwrap());
        assert_eq!((reply.rejected.len(), reply.partial.len()), (1, 1));
        assert!(!settle(&path, &sent, &mut reply).unwrap());
        assert!(reply.rejected.is_empty() && reply.partial.is_empty());
        let persisted = storage::outbox_read(&path).unwrap();
        assert_eq!(persisted.iter().map(OutboxOp::id).collect::<Vec<_>>(), ["later"]);
    }

    #[test]
    fn ghost_hold_survives_generic_refresh_and_stale_reply() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("subscribers.csv");
        let mut row = Subscriber {
            email: "reader@example.test".into(), scope: String::new(), subscribed_at: "2026-01-01".into(),
            status: SubscriberStatus::Held, legacy_pre_scope: false,
        };
        let held = [row.clone()];
        storage::subscribers_write(&path, &held).unwrap();
        let original = snapshot(&path).unwrap();
        row.status = SubscriberStatus::Pending;
        assert_eq!(reconcile(&path, &original, vec![row.clone()]).unwrap(), Some(false));
        assert_eq!(reconcile(&path, &original, vec![]).unwrap(), Some(false));
        row.status = SubscriberStatus::Confirmed;
        assert_eq!(reconcile(&path, &original, vec![row.clone()]).unwrap(), Some(false));
        assert_eq!(storage::subscribers_read(&path).unwrap(), held);
        let mut moved = row.clone();
        moved.scope = "other".into();
        reconcile(&path, &original, vec![row.clone(), moved]).unwrap();
        assert!(storage::subscribers_read(&path).unwrap().iter().all(|r| r.status == SubscriberStatus::Held));
        storage::subscribers_write(&path, &held).unwrap();
        row.status = SubscriberStatus::Unsubscribed;
        assert_eq!(reconcile(&path, &original, vec![row.clone()]).unwrap(), Some(true));
        assert_eq!(reconcile(&path, &original, vec![]).unwrap(), None);
        assert_eq!(storage::subscribers_read(&path).unwrap(), vec![row]);
    }
}
