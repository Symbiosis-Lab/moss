//! The app's half of the removed-address gate: the command behind
//! the app's "Publish anyway".

/// The removals that would refuse a publish of `folder` right now: unexplained
/// and not accepted, each with its served address and structured cause. The
/// engine's own list, so the app asks the same question the gate does.
#[tauri::command]
#[specta::specta]
pub async fn get_pending_removals(
    folder: String,
) -> Vec<moss_build::build::manifest::change_set::PendingRemoval> {
    moss_build::system::build_records::records().pending_removals(&folder)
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

    /// The command is only worth having if the shared publish gate then lets the
    /// publish through, so this reads the gate itself rather than the record.
    #[tokio::test]
    async fn accepting_shown_addresses_opens_the_gate_for_exactly_those() {
        let folder = "/tmp/accept-removed-addresses-test-vault".to_string();
        let records = moss_build::system::build_records::records();
        records.record_removed_addresses(&folder, vec![unexplained("feed.xml")]);
        assert_eq!(get_pending_removals(folder.clone()).await.len(), 1);
        assert!(moss_build::deploy::refuse_publish(&folder).is_err());

        let ignored = accept_removed_addresses(folder.clone(), paths(&["feed.xml"])).await.unwrap();
        assert!(ignored.is_empty());
        assert!(moss_build::deploy::refuse_publish(&folder).is_ok());
        assert!(get_pending_removals(folder.clone()).await.is_empty());

        // A rebuild that finds one more address asks about that one only.
        records.record_removed_addresses(&folder, vec![unexplained("feed.xml"), unexplained("atom.xml")]);
        let pending = get_pending_removals(folder.clone()).await;
        assert_eq!(pending.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["atom.xml"]);
        assert!(moss_build::deploy::refuse_publish(&folder).is_err());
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
        let pending = get_pending_removals(folder.clone()).await;
        assert_eq!(pending.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["atom.xml"]);
    }
}
