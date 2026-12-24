//! The readers a letter waits for: the service fixes the recipients when the letter arrives.
use super::*;
use std::collections::BTreeSet;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(120);
/// The wait ended before every answer came. The composer has the words.
pub(crate) const UPLOADING: &str = "readers_uploading";
/// The wait ended before the site was online. The composer has the words.
pub(crate) const NOT_ONLINE: &str = "readers_not_online";
/// The wait failed for any other reason. The composer has the words, the log has the reason.
pub(crate) const UNCHECKED: &str = "readers_unchecked";

#[derive(Default)]
pub(super) struct Awaited {
    pub(super) readers: BTreeSet<String>,
    pub(super) withdrawals: bool,
    /// Readers the service has added.
    added: Vec<String>,
    retry: Option<i64>,
}

impl Awaited {
    /// Whether a letter waits. Withdrawals hold every letter, `readers` only one that goes to them.
    pub(super) fn holds(&self, readers: bool) -> bool { self.withdrawals || (readers && !self.readers.is_empty()) }
}

/// Everyone whose answer from the service can still come today. Refused rows, rows for a later day and
/// rows behind a withdrawal that is not itself awaited would hold a letter for nothing.
fn awaited(list: &List, excluded: &HashSet<String>, now: i64) -> Result<Awaited, String> {
    let group = audience(list, excluded)?;
    let mut open: Vec<(&str, Vec<TransferRow>)> = Vec::new();
    let mut retry: Option<i64> = None;
    let mut added = Vec::new();
    if let Some(plan) = &list.transfer {
        for b in &plan.batches {
            for result in b.receipt.iter().flat_map(|r| &r.results).filter(|r| r.status == "added") {
                let row = b.request.rows.get(result.index).ok_or(CHANGED)?;
                if stands(&group, &b.request.source, row) { added.push(row.email.clone()); }
            }
            // The import that replaced a request carries everyone who still belongs in it.
            if b.receipt.is_some() || b.refused || b.superseded { continue; }
            open.push((&b.request.source, b.request.rows.iter().filter(|row| stands(&group, &b.request.source, row)).cloned().collect()));
        }
        for put_off in retries(plan, &group)? {
            if !put_off.outage && put_off.when >= now { continue; }
            retry = Some(retry.map_or(put_off.when, |old| old.min(put_off.when)));
            open.push((&put_off.batch.request.source, put_off.rows));
        }
    }
    if pending(list) {
        open.extend(unsent(list, group)?.into_iter().map(|((_, source, _), (_, rows))| (source, rows)));
    }
    let withdrawn: HashSet<&str> = open.iter()
        .filter(|(_, rows)| rows.iter().any(|r| r.suppressed.is_some())).map(|(source, _)| *source).collect();
    let mut found = Awaited { withdrawals: !withdrawn.is_empty(), added, retry, ..Default::default() };
    for (source, rows) in open {
        if !withdrawn.contains(source) && list.transfer.as_ref().is_some_and(|p| !p.suppressed_first(source)) { continue; }
        found.readers.extend(rows.into_iter().filter(|r| r.suppressed.is_none()).map(|r| r.email));
    }
    Ok(found)
}

impl Open {
    pub(super) fn of(app: &impl online::TransferPorts, folder: &Path) -> Result<Self, String> {
        Ok(Self { data: app.private_data().ok_or(WAIT)?, session: session_for(folder).ok_or(CHANGED)? })
    }

    pub(super) fn awaited(&self) -> Result<Awaited, String> {
        if !reference(self.current()?)?.exists() { return Ok(Awaited::default()); }
        self.change(|list, excluded| Ok((awaited(list, &excluded, chrono::Utc::now().timestamp())?, false)))
    }

    /// The awaited readers who are not in the local copy of the service's list. With `added`, also those the
    /// service has by now: the copy is refreshed only after the last upload.
    pub(super) fn uploading(&self, added: bool) -> Result<Vec<String>, String> {
        let found = self.awaited()?;
        let mut readers = found.readers;
        if added { readers.extend(found.added); }
        if readers.is_empty() { return Ok(Vec::new()); }
        for known in storage::subscribers_read(&reference(self.current()?)?.with_file_name("subscribers.csv")).map_err(|_| CHANGED)? {
            readers.remove(&normalized(&known.email));
        }
        Ok(readers.into_iter().collect())
    }

    /// Uploads what a letter waits for, for at most `limit`. `false` when it waits for nothing.
    pub(super) async fn settle(&self, limit: Duration, readers: bool) -> Result<bool, String> {
        if !self.awaited()?.holds(readers) { return Ok(false); }
        let deadline = chrono::Utc::now().timestamp() + limit.as_secs() as i64;
        let runner = self.session.extension::<Runner>();
        let upload = async {
            loop {
                let turn = runner.lock.lock().await;
                // An upload that was already running may have answered everything.
                if !self.awaited()?.holds(readers) { return Ok(true); }
                let drained = self.drain().await;
                drop(turn);
                let left = self.awaited()?;
                if !left.holds(readers) { return Ok(true); }
                let pause = match (drained, left.retry) {
                    (Ok(_), Some(when)) if when > deadline => return Err(UPLOADING.to_string()),
                    (Ok(_), Some(when)) => (when - chrono::Utc::now().timestamp() + 1).max(1) as u64,
                    _ => 5,
                };
                tokio::time::sleep(Duration::from_secs(pause)).await;
            }
        };
        let ended = tokio::time::timeout(limit, upload).await;
        ended.unwrap_or_else(|_| Err(if self.waits_to_connect()? == Some(ReadersWait::WhenOnline) { NOT_ONLINE } else { UPLOADING }.into()))
    }
}

/// The imported readers a letter from `folder` waits for, so the composer can count them.
#[tauri::command]
#[specta::specta]
pub fn email_awaited_readers(app: tauri::AppHandle, folder: String) -> Result<Vec<String>, String> {
    uploading(&app, Path::new(&folder), true)
}

pub(crate) fn uploading(app: &tauri::AppHandle, folder: &Path, added: bool) -> Result<Vec<String>, String> {
    if !takes_ghost_readers(folder) { return Ok(Vec::new()); }
    Open::of(app, folder)?.uploading(added)
}

/// Waits until everything a letter from `folder` waits for has an answer. `readers`: it goes to imported readers.
pub(crate) async fn readers_uploaded(app: &tauri::AppHandle, folder: &Path, readers: bool) -> Result<(), String> {
    if !takes_ghost_readers(folder) { return Ok(()); }
    let at = Open::of(app, folder)?;
    online::ask_now(app, &at.session);
    let outcome = at.settle(LIMIT, readers).await;
    // Rows for later days keep their timer.
    if outcome != Ok(false) { resume(app, &at.session); }
    outcome.map(|_| ())
}
