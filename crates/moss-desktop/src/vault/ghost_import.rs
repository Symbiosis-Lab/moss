//! Ghost session lifecycle. WebKit supplies transient cookies; Rust exports the
//! bundle, ends the session, and clears the browser before anything is imported.
pub mod bundle;
mod http;
mod refusal;
pub use http::resolve_admin;
pub(crate) use refusal::Refusal;
use bundle::Bundle;
use http::{Admin, SESSION_COOKIE};
use moss_build::vault::import::{ImportOptions, RecognisedSource, SourceKind};
use std::{path::Path, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
pub enum Signal {
    Continue,
    PublicOnly,
    Cancel,
}

impl From<u8> for Signal {
    fn from(value: u8) -> Self {
        [Signal::Continue, Signal::PublicOnly, Signal::Cancel].into_iter()
            .find(|signal| *signal as u8 == value)
            .unwrap_or(Signal::Cancel)
    }
}

#[async_trait::async_trait]
pub trait LoginPanel: Send + Sync {
    async fn clear(&self, domain: &str) -> Result<(), String>;
    async fn open(&self, url: &url::Url) -> Result<(), String>;
    async fn cookies(&self, domain: &str) -> Result<Vec<crate::system::window::ExtractedCookie>, String>;
    async fn close(&self) -> Result<(), String>;
    async fn transferring(&self) -> Result<(), String> { Ok(()) }
    fn signal(&self) -> Signal;
}

pub enum Export { Bundle(Bundle), PublicOnly }

/// A folder can be replaced without changing the window's session.
pub(super) fn destination<'a>(folder: &'a Path, active: impl Fn() -> bool + 'a) -> Result<impl Fn() -> bool + 'a, String>
{
    let identity = bundle::folder_identity(folder)?;
    Ok(move || active() && bundle::folder_identity(folder) == Ok(identity))
}

/// The content-import boundary. A bundle the engine does not read as a Ghost
/// export keeps no readers and never reaches `import`. Otherwise the folder's
/// reader handoff is claimed in app data before `import` runs, and `import`
/// gets the export with options that have the engine write the readers there.
/// On return, readers the engine wrote are the folder's waiting list only when
/// the import succeeded, and the second value says so; otherwise they are
/// gone. Staging is always removed.
/// `own_site` is the address the person typed; the export's own address grants nothing.
pub async fn import_export<T, E, F, Fut>(exported: Export, own_site: Option<String>, data: &Path, folder: &Path, current: impl Fn() -> bool, import: F) -> (Result<T, E>, bool)
where F: FnOnce(Option<std::path::PathBuf>, ImportOptions, bool) -> Fut,
      Fut: std::future::Future<Output = Result<T, E>>,
      E: From<String> {
    let cancelled = || E::from("Import cancelled.".to_string());
    if !current() { return (Err(cancelled()), false); }
    let finish = |result| if current() { result } else { Err(cancelled()) };
    match exported {
        Export::PublicOnly => {
            let result = import(None, ImportOptions { own_site, ..Default::default() }, false).await;
            (finish(result), false)
        }
        Export::Bundle(bundle) => {
            let found = moss_build::vault::import::recognise_source(&bundle.path().to_string_lossy(), None).await;
            if !matches!(found, Ok(RecognisedSource { kind: SourceKind::Ghost, .. })) {
                return (Err(String::from("Ghost sent an export this version cannot import.").into()), false);
            }
            if !current() { return (Err(cancelled()), false); }
            let readers = match bundle::preserve_signed_in(data, folder, &bundle.source) {
                Ok(readers) => readers,
                Err(error) => return (Err(error.into()), false),
            };
            let options = ImportOptions { private_members_dir: Some(readers.directory().to_owned()), capture_ghost_design: true, own_site, ..Default::default() };
            if !current() { return (Err(cancelled()), false); }
            let result = finish(import(Some(bundle.path().to_owned()), options, !bundle.missing.is_empty()).await);
            let kept = match readers.settle_signed_in(&result) {
                Ok(kept) => kept,
                Err(error) => return (Err(error.into()), false),
            };
            match bundle.remove() {
                Ok(()) => (result, kept),
                Err(error) => (Err(error.into()), kept),
            }
        }
    }
}

fn captured_cookie(cookies: Vec<crate::system::window::ExtractedCookie>, host: &str) -> Result<Option<String>, String> {
    let mut matches = cookies.into_iter().filter(|c| c.name == SESSION_COOKIE
        && c.domain.trim_start_matches('.').eq_ignore_ascii_case(host) && !c.value.is_empty());
    let first = matches.next().map(|c| c.value);
    if matches.next().is_some() {
        return Err(Refusal::SignInAgain.into());
    }
    Ok(first)
}

async fn interrupted(panel: &impl LoginPanel) -> Signal {
    loop {
        let signal = panel.signal();
        if signal != Signal::Continue {
            return signal;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// `admin_url` is what `resolve_admin` answered for `source`: the sign-in opens
/// there, the session cookie is read for its host, and requests go to it.
pub async fn export(panel: &impl LoginPanel, source: &str, cache: &Path, admin_url: url::Url) -> Result<Export, String> {
    let host = admin_url.host_str().ok_or("Ghost needs a host.")?.to_string();
    let cleanup_url = admin_url.clone();
    let mut admin = None;
    let mut fresh = false;
    let mut result = async {
        panel.clear(&host).await?;
        fresh = true;
        panel.open(&admin_url).await?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(600);
        let mut read_errors = 0;
        let session = loop {
            match panel.signal() {
                Signal::PublicOnly => { panel.transferring().await?; return Ok(Export::PublicOnly); }
                Signal::Cancel => return Err("Import cancelled.".into()),
                Signal::Continue => {}
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(Refusal::SignInTimedOut.into());
            }
            match panel.cookies(&host).await {
                Ok(cookies) => {
                    read_errors = 0;
                    if let Some(cookie) = captured_cookie(cookies, &host)? {
                        break cookie;
                    }
                }
                Err(_) => {
                    read_errors += 1;
                    if read_errors >= 5 {
                        return Err("Could not read the Ghost sign-in session.".into());
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        };
        admin = Some(Admin::new(admin_url, &session)?);
        panel.transferring().await?;
        let mut bundle = Bundle::create(cache)?;
        bundle.source = source.to_owned();
        tokio::select! {
            biased;
            signal = interrupted(panel) => match signal {
                Signal::PublicOnly => Ok(Export::PublicOnly),
                _ => Err("Import cancelled.".into()),
            },
            result = admin.as_ref().unwrap().fetch(&mut bundle, source) => {
                result?;
                match panel.signal() {
                    Signal::Continue => Ok(Export::Bundle(bundle)),
                    Signal::PublicOnly => Ok(Export::PublicOnly),
                    Signal::Cancel => Err("Import cancelled.".into()),
                }
            }
        }
    }.await;
    // Cleanup is outside the cancellable future. Every captured session gets
    // DELETE, including export failure, browser close and folder switch.
    // Cancellation can race cookie creation between two poll ticks. Capture once
    // more before clearing so a just-established session is also ended remotely.
    if admin.is_none() && fresh {
        match panel.cookies(&host).await.and_then(|cookies| captured_cookie(cookies, &host)) {
            Ok(Some(session)) => match Admin::new(cleanup_url, &session) {
                Ok(captured) => admin = Some(captured),
                Err(error) => result = Err(error),
            },
            Ok(None) => {},
            Err(_) => result = Err("Could not check the final Ghost session before clearing cookies.".into()),
        }
    }
    let logout = match admin { Some(admin) => admin.logout().await, None => Ok(()) };
    let close = panel.close().await;
    let clear = panel.clear(&host).await;
    for cleanup in [logout, close, clear] {
        if let Err(error) = cleanup {
            result = Err(error);
        }
    }
    result
}

#[cfg(test)]
#[path = "ghost_import_tests.rs"]
mod tests;
