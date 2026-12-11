//! The app's half of the removed-address gate: the commands behind
//! the publish check's Redirect and "Publish anyway".

use moss_build::build::manifest::change_set::PendingRemoval;
use moss_build::deploy::ProposedRedirect;

/// What a publish of `folder` would lose right now: the removals that would
/// refuse it (unexplained and not accepted), and the `[redirects]` lines that
/// keep the moved ones, grouped as `moss deploy` proposes them.
#[derive(serde::Serialize, specta::Type)]
pub struct PendingRemovals {
    pub removals: Vec<PendingRemoval>,
    pub redirects: Vec<ProposedRedirect>,
}

fn pending(folder: &str) -> PendingRemovals {
    let removals = moss_build::system::build_records::records().pending_removals(folder);
    let redirects = moss_build::deploy::proposed_redirects(&removals);
    PendingRemovals { removals, redirects }
}

/// The engine's own list, so the app asks the same question the gate does.
#[tauri::command]
#[specta::specta]
pub async fn get_pending_removals(folder: String) -> PendingRemovals {
    pending(&folder)
}

/// Keep `from` working by sending it to `to`: only a line the gate proposes
/// right now, since anything else is a stale modal or a caller writing
/// arbitrary redirects into the site's config. The caller makes the folder
/// ready to publish before it asks what is still pending.
#[tauri::command]
#[specta::specta]
pub async fn add_redirect(folder: String, from: String, to: String) -> Result<(), String> {
    if !pending(&folder).redirects.iter().any(|r| r.from == from && r.to == to) {
        return Err(format!("{from} → {to} is not a redirect this publish needs"));
    }
    moss_build::vault::config::add_redirect(std::path::Path::new(&folder), &from, &to)
}

/// The author's explicit acceptance of losing the addresses they were shown
/// (the gate's second way out; the first is a redirect). Accepts only `paths`
/// that are still unexplained removals of the current build, and returns the
/// ones it ignored, so a rebuild that changed the list while the modal was
/// open is never accepted unseen. The publish itself is the caller's next
/// step, not this command's.
#[tauri::command]
#[specta::specta]
pub async fn accept_removed_addresses(folder: String, paths: Vec<String>) -> Result<Vec<String>, String> {
    Ok(moss_build::system::build_records::records().accept_unexplained_removals(&folder, &paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unexplained(path: &str) -> crate::build::manifest::change_set::RemovedAddress {
        crate::build::manifest::change_set::RemovedAddress {
            path: path.to_string(),
            reason: crate::build::manifest::change_set::RemovalReason::Unexplained,
            moved_to: None,
            source: None,
        }
    }

    fn paths(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    const MINE: &str = "# mine\n[site]\ntitle = \"Mine\"\n";

    fn moved_site() -> (tempfile::TempDir, String) {
        let site = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(site.path().join(".moss")).unwrap();
        std::fs::write(site.path().join(".moss/config.toml"), MINE).unwrap();
        let folder = site.path().to_string_lossy().to_string();
        let moved = crate::build::manifest::change_set::RemovedAddress { moved_to: Some("new/index.html".into()), source: Some("new.md".into()), ..unexplained("old/index.html") };
        moss_build::system::build_records::records().record_removed_addresses(&folder, vec![moved]);
        (site, folder)
    }

    #[tokio::test]
    async fn a_proposed_redirect_is_written_and_accepts_nothing() {
        let (site, folder) = moved_site();
        let line = get_pending_removals(folder.clone()).await.redirects.remove(0);
        add_redirect(folder.clone(), line.from, line.to).await.unwrap();
        let config = std::fs::read_to_string(site.path().join(".moss/config.toml")).unwrap();
        assert!(config.starts_with(MINE) && config.contains(r#""/old/" = "/new/""#), "{config}");
        assert!(moss_build::deploy::refuse_publish(&folder).is_err(), "only a rebuild that reads the line lets the publish through");
    }

    #[tokio::test]
    async fn a_redirect_the_gate_did_not_propose_is_refused() {
        let (site, folder) = moved_site();
        assert!(add_redirect(folder, "/old/".into(), "/elsewhere/".into()).await.is_err());
        assert_eq!(std::fs::read_to_string(site.path().join(".moss/config.toml")).unwrap(), MINE);
    }

    /// The command is only worth having if the shared publish gate then lets the
    /// publish through, so this reads the gate itself rather than the record.
    #[tokio::test]
    async fn accepting_shown_addresses_opens_the_gate_for_exactly_those() {
        let folder = "/tmp/accept-removed-addresses-test-vault".to_string();
        let records = moss_build::system::build_records::records();
        records.record_removed_addresses(&folder, vec![unexplained("feed.xml")]);
        assert_eq!(get_pending_removals(folder.clone()).await.removals.len(), 1);
        assert!(moss_build::deploy::refuse_publish(&folder).is_err());

        let ignored = accept_removed_addresses(folder.clone(), paths(&["feed.xml"])).await.unwrap();
        assert!(ignored.is_empty());
        assert!(moss_build::deploy::refuse_publish(&folder).is_ok());
        assert!(get_pending_removals(folder.clone()).await.removals.is_empty());

        // A rebuild that finds one more address asks about that one only.
        records.record_removed_addresses(&folder, vec![unexplained("feed.xml"), unexplained("atom.xml")]);
        let pending = get_pending_removals(folder.clone()).await.removals;
        assert_eq!(pending.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["atom.xml"]);
        assert!(moss_build::deploy::refuse_publish(&folder).is_err());
    }

    /// A preview seal the publish reuses holds the data files its build went
    /// without; the gate reads that record, so the publish names them and stops.
    #[tokio::test]
    async fn a_reused_seal_that_went_without_a_data_file_is_not_published() {
        let folder = "/tmp/pack-missing-publish-test-vault".to_string();
        let records = moss_build::system::build_records::records();
        let file = moss_build::infra::packs::Pack::Pele.file_name();
        records.record_pack_misses(&folder, vec![file.clone()]);
        let refusal = moss_build::deploy::refuse_publish(&folder).expect_err("a seal with a miss is refused");
        assert!(refusal.contains(&file) && refusal.contains("MOSS_PACK_DIR"), "{refusal}");

        records.record_pack_misses(&folder, Vec::new());
        assert!(moss_build::deploy::refuse_publish(&folder).is_ok());
    }

    /// The modal showed `feed.xml`; a rebuild added `atom.xml` before the click.
    /// Accepting what was shown leaves the new address pending, and an address
    /// that is not a current removal comes back as ignored.
    #[tokio::test]
    async fn accepting_never_covers_an_address_the_author_did_not_see() {
        let folder = "/tmp/accept-removed-addresses-unseen-vault".to_string();
        let records = moss_build::system::build_records::records();
        records.record_removed_addresses(&folder, vec![unexplained("feed.xml"), unexplained("atom.xml")]);

        let ignored = accept_removed_addresses(folder.clone(), paths(&["feed.xml", "nope.xml"])).await.unwrap();
        assert_eq!(ignored, paths(&["nope.xml"]));
        let pending = get_pending_removals(folder.clone()).await.removals;
        assert_eq!(pending.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["atom.xml"]);
    }
}
