//! The app's half of the publish check: the commands behind Redirect and
//! "Publish anyway" for a removed address, and the two answers for a folder
//! whose pages don't link to the previous and next page.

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

/// Write `series:` on `home`, the home page of a folder the last build named
/// as unlinked: `true` shows the links between its pages, `false` goes without
/// them. Any other file is refused, since the caller names the path.
#[tauri::command]
#[specta::specta]
pub async fn answer_unlinked_folder(folder: String, home: String, links: bool) -> Result<(), String> {
    let projection = moss_build::system::build_records::records().publish_preflight(&folder);
    if !projection.is_some_and(|p| p.unlinked_folders.iter().any(|f| f.home == home)) {
        return Err(format!("{home} is not waiting for an answer"));
    }
    moss_build::vault::fs::set_series(std::path::Path::new(&folder), &home, links)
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

    #[tokio::test]
    async fn an_answer_goes_on_the_home_the_build_named_and_nowhere_else() {
        let site = tempfile::tempdir().unwrap();
        let folder = site.path().to_string_lossy().to_string();
        std::fs::create_dir(site.path().join("Walks")).unwrap();
        let walks = site.path().join("Walks/Walks.md");
        std::fs::write(&walks, "---\ntitle: Walks # mine\norder: [b, a]\n---\n\nWalks.\n").unwrap();
        std::fs::write(site.path().join("index.md"), "Home.\n").unwrap();
        let named = moss_build::build::types::UnlinkedFolder { folder: "Walks".into(), home: "Walks/Walks.md".into(), step_in: None };
        moss_build::system::build_records::records().install_publish_preflight(&folder, moss_build::build::types::PublishPreflightProjection {
            build_generation: 1, missing_references: vec![], unresolved_inputs: vec![], drafts_linked: vec![], remote_pictures: vec![], unlinked_folders: vec![named],
            members_files: Vec::new(),
        });
        for (links, line) in [(true, "series: true"), (false, "series: false")] {
            answer_unlinked_folder(folder.clone(), "Walks/Walks.md".into(), links).await.unwrap();
            assert_eq!(std::fs::read_to_string(&walks).unwrap(), format!("---\ntitle: Walks # mine\norder: [b, a]\n{line}\n---\n\nWalks.\n"));
        }
        assert!(answer_unlinked_folder(folder, "index.md".into(), true).await.is_err());
        assert_eq!(std::fs::read_to_string(site.path().join("index.md")).unwrap(), "Home.\n");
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
