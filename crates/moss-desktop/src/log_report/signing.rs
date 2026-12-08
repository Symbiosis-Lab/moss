//! Who signs a Send-Logs upload.
//!
//! The log file is app-scoped (one moss.log per install), so the signature was
//! always "best available identity", not "the folder this log is about". This
//! module makes that explicit: with no folder open, the most recent folder
//! that already has a signing key vouches for the upload — the launcher user
//! is almost always that site's owner, and the moment they most need Send
//! Logs is exactly when a folder failed to open.

use std::path::Path;

/// Which project root signs a Send-Logs upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigningRoot {
    /// The active project. May CREATE a key (unchanged from the pre-launcher
    /// behavior — `ensure_signing_key`).
    Open(std::path::PathBuf),
    /// A recent folder with an EXISTING key. Never creates one: minting a new
    /// pubkey for a vault the user isn't even looking at would be surprising.
    Recent(std::path::PathBuf),
}

/// `identity_context` value: the active project's identity signed the upload.
pub const CONTEXT_OPEN_SITE: &str = "open-site";
/// `identity_context` value: no live workspace — a recent folder's identity
/// vouched for the upload instead.
pub const CONTEXT_RECENT_SITE: &str = "recent-site";

impl SigningRoot {
    /// The `identity_context` vocabulary embedded in the diagnostic summary.
    pub fn context_label(&self) -> &'static str {
        match self {
            SigningRoot::Open(_) => CONTEXT_OPEN_SITE,
            SigningRoot::Recent(_) => CONTEXT_RECENT_SITE,
        }
    }
}

/// Pick the signing root for a Send-Logs upload: the open project when there
/// is one, else the first (most recent) recent folder where `has_identity`
/// holds, else `None` (true first run — nothing can sign).
///
/// Pure so the fallback order is unit-testable; `has_identity` is
/// `Identity::exists` in production (non-creating).
pub fn resolve_signing_root(
    open_project: Option<std::path::PathBuf>,
    recent_paths: &[String],
    has_identity: &dyn Fn(&Path) -> bool,
) -> Option<SigningRoot> {
    if let Some(open) = open_project {
        return Some(SigningRoot::Open(open));
    }
    recent_paths
        .iter()
        .map(std::path::PathBuf::from)
        .find(|p| has_identity(p))
        .map(SigningRoot::Recent)
}

/// First recent folder whose identity actually LOADS, in recency order.
///
/// `has_identity` (`Identity::exists`) only proves `public.json` is on disk;
/// signing additionally needs the secret key, which a selective copy or git
/// checkout can drop. A load failure therefore falls through to the next
/// signable recent instead of aborting the send. `load` is injected so the
/// fall-through order is unit-testable without a filesystem.
pub fn pick_recent_identity<T>(
    recent_paths: &[String],
    has_identity: &dyn Fn(&Path) -> bool,
    load: &dyn Fn(&Path) -> Result<T, String>,
) -> Option<(std::path::PathBuf, T)> {
    recent_paths
        .iter()
        .map(std::path::PathBuf::from)
        .filter(|p| has_identity(p))
        .find_map(|p| match load(&p) {
            Ok(identity) => Some((p, identity)),
            Err(e) => {
                log::warn!("[SendLogs] recent {} has an identity that failed to load ({e}); trying next", p.display());
                None
            }
        })
}

/// Whether Send Logs can produce a signed upload right now: a folder is open,
/// or some recent folder already has a signing identity. Drives the native
/// menu item's enabled state so the launcher (no folder open) still offers
/// Send Logs whenever a signature is possible.
///
/// Takes plain data, NOT an `AppHandle`: one caller is `build_app_menu`, which
/// runs inside the startup `.menu(|app| …)` closure where `app.path()` panics
/// ("state() called before manage() for PathResolver" — the Tauri 2.10
/// regression documented in `app_menu.rs`'s module docs).
/// Callers derive `app_data_dir` themselves ($HOME at menu build, the real
/// PathResolver everywhere else).
pub fn send_logs_available(
    open_project: Option<std::path::PathBuf>,
    app_data_dir: Option<&Path>,
) -> bool {
    let recents = app_data_dir
        .map(crate::startup::recent_folders::load_recent_folder_paths)
        .unwrap_or_default();
    resolve_signing_root(open_project, &recents, &crate::identity::Identity::exists).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_signing_root_prefers_the_open_project() {
        // An open project wins even when recents also have identities, and it
        // does NOT need an existing key (the open-project path may create one,
        // exactly as before).
        let got = resolve_signing_root(
            Some(std::path::PathBuf::from("/open")),
            &["/recent-a".to_string()],
            &|_| true,
        );
        match got {
            Some(SigningRoot::Open(p)) => assert_eq!(p, std::path::PathBuf::from("/open")),
            other => panic!("expected Open(/open), got {other:?}"),
        }
    }

    #[test]
    fn resolve_signing_root_falls_back_to_the_first_recent_with_an_identity() {
        // No folder open: the MOST RECENT folder that already has a signing
        // key signs the upload ("this user reports an app-level problem").
        // Recents without a key (deleted folder, never-published vault) are
        // skipped — the fallback never creates keys.
        let got = resolve_signing_root(
            None,
            &["/no-key".to_string(), "/has-key".to_string(), "/also-has-key".to_string()],
            &|p| p != Path::new("/no-key"),
        );
        match got {
            Some(SigningRoot::Recent(p)) => assert_eq!(p, std::path::PathBuf::from("/has-key")),
            other => panic!("expected Recent(/has-key), got {other:?}"),
        }
    }

    #[test]
    fn resolve_signing_root_is_none_when_no_identity_exists_anywhere() {
        let got = resolve_signing_root(None, &["/a".to_string(), "/b".to_string()], &|_| false);
        assert!(got.is_none(), "true first-run: nothing can sign, item stays disabled");
        let got = resolve_signing_root(None, &[], &|_| true);
        assert!(got.is_none(), "no recents at all");
    }

    #[test]
    fn signing_root_context_labels_are_the_ticket_vocabulary() {
        // These strings land in the DIAGNOSTIC SUMMARY's app_state block and
        // tell a ticket reader what the signing pubkey MEANS.
        assert_eq!(SigningRoot::Open("/x".into()).context_label(), "open-site");
        assert_eq!(SigningRoot::Recent("/x".into()).context_label(), "recent-site");
    }

    #[test]
    fn pick_recent_identity_falls_through_past_a_candidate_whose_key_fails_to_load() {
        // `exists()` only proves public.json; the secret key can still be
        // missing (selective copy, git checkout without the 0600 key file).
        // A load failure must fall through to the NEXT signable recent, not
        // abort the send.
        let got = pick_recent_identity(
            &["/half-copied".to_string(), "/good".to_string()],
            &|_| true,
            &|p: &Path| {
                if p == Path::new("/half-copied") {
                    Err("Private key not found".to_string())
                } else {
                    Ok("loaded-identity")
                }
            },
        );
        match got {
            Some((root, id)) => {
                assert_eq!(root, std::path::PathBuf::from("/good"));
                assert_eq!(id, "loaded-identity");
            }
            None => panic!("expected fall-through to /good"),
        }
    }

    #[test]
    fn pick_recent_identity_is_none_when_every_candidate_fails() {
        let got = pick_recent_identity(
            &["/a".to_string(), "/b".to_string()],
            &|_| true,
            &|_: &Path| Err::<&str, _>("nope".to_string()),
        );
        assert!(got.is_none());
    }
}
