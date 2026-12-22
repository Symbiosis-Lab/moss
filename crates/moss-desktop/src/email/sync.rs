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

    let ops = {
        let _guard = storage::subscriber_mutation();
        storage::outbox_read(&outbox_path)?
    };
    if ops.is_empty() {
        return Ok(false);
    }

    let result = client
        .apply_ops(ops)
        .await
        .map_err(|e| anyhow::anyhow!("apply_ops failed: {e}"))?;

    let _guard = storage::subscriber_mutation();
    let changed = storage::subscribers_write(&subs_path, &result.state)?;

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

    // 3. Clear outbox of everything the server acknowledged. Rejected and
    //    partial ops do NOT retry — they are surfaced to the user, who is
    //    expected to author a corrected follow-up op.
    let all_drained: Vec<String> = result
        .applied
        .iter()
        .cloned()
        .chain(result.rejected.iter().map(|r| r.id.clone()))
        .chain(result.partial.iter().map(|p| p.op_id.clone()))
        .collect();
    storage::outbox_remove(&outbox_path, &all_drained)?;
    Ok(changed)
}

/// Replace the local subscribers.csv with the server's authoritative list.
/// Returns whether the write actually changed the file's content.
pub async fn sync_subscribers(client: &EmailClient, data_dir: &Path) -> Result<bool> {
    let subs = client
        .list_subscribers()
        .await
        .map_err(|e| anyhow::anyhow!("list_subscribers failed: {e}"))?;
    let _guard = storage::subscriber_mutation();
    storage::subscribers_write(&data_dir.join("subscribers.csv"), &subs)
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
    // sync_subscribers, sync_sent, and drain_outbox all require a real
    // EmailClient (which wraps MossSetaClient + reqwest). Exercising those
    // here would duplicate the mockito harness already used at the Tauri-
    // command integration layer. We rely on:
    //   - storage::* tests for the persistence half
    //   - client::* tests for the HTTP half
    //   - the command integration tests for the end-to-end drain/full_sync paths
}
