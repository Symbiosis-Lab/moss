//! The installed plugins the loader refused, listed for the surfaces that
//! have to say so.
//!
//! Its own file because it is the counterpart of `discover_plugins` rather
//! than a step inside it: everything here is DISPLAY ONLY — nothing on this
//! path constructs a `Plugin` or can execute one, and every row it returns
//! is rendered disabled or waiting.

use std::path::PathBuf;

use moss_build::plugins::types::PluginManifest;
use moss_build::plugins::Capability;

use crate::plugins::commands::PluginInfo;
use crate::plugins::install::registry_client::enforce::{self, Refusal};

/// Every plugin installed in the folder, with the loader's own verdict on it
/// — asked about the installed manifest, so the two cannot disagree.
pub(super) fn installed_in(project_path: &str) -> Vec<(PathBuf, PluginManifest, Option<Refusal>)> {
    let plugins_dir = moss_build::moss_paths::MossPaths::new(std::path::Path::new(project_path)).plugins_dir();
    let mut installed: Vec<_> = std::fs::read_dir(plugins_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            let manifest = crate::plugins::bundled::read_installed_manifest(&dir)?;
            let verdict = enforce::verdict(&manifest, &dir);
            Some((dir, manifest, verdict))
        })
        .collect();
    installed.sort_by(|a, b| a.0.cmp(&b.0));
    installed
}

fn refused_in(project_path: &str) -> Vec<(PathBuf, PluginManifest, Refusal)> {
    installed_in(project_path)
        .into_iter()
        .filter_map(|(dir, manifest, verdict)| Some((dir, manifest, verdict?)))
        .collect()
}

/// The installed syndicators `discover_plugins` refused, for the publish rail.
///
/// They are absent from the loaded list by construction — `load_plugin` fails
/// on every refusal, which is the point — and absent is the wrong answer for
/// this rail. The publish button would simply vanish mid-session and the
/// only explanation would live in a settings tab the user has no reason to
/// open. Asking only about revocation once left a floor-refused plugin absent
/// from this list AND from the loaded one, so this asks the whole verdict.
pub(super) fn listed_for_display(project_path: &str, already: &[PluginInfo]) -> Vec<PluginInfo> {
    let builtin_ids = crate::plugins::registry::get_builtin_channel_ids();
    refused_in(project_path)
        .into_iter()
        .filter(|(_, manifest, _)| {
            manifest.has_capability(&Capability::Syndicate)
                && !builtin_ids.contains(&manifest.name.as_str())
                && !already.iter().any(|p| p.name == manifest.name)
        })
        .map(|(dir, manifest, refusal)| PluginInfo {
            refusal: Some(refusal),
            ..PluginInfo::from_manifest(&manifest, &dir)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install_by_hand(root: &std::path::Path, id: &str, version: &str, floor: &str) {
        let dir = root.join(".moss").join("plugins").join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.js"), "export default {};").unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            format!(
                r#"{{"name":"{id}","version":"{version}","entry":"index.js",
                     "capabilities":["syndicate"],"min_moss_version":"{floor}"}}"#
            ),
        )
        .unwrap();
    }

    /// The publish rail lists what the loader refused, so the button explains
    /// itself instead of disappearing.
    ///
    /// Withdrawal was the only refusal this asked about, and the floor is the
    /// other one `load_plugin` acts on: a plugin built for a newer moss was
    /// absent from the loaded list AND from this one, which is precisely the
    /// vanishing button this exists to prevent.
    #[test]
    fn a_syndicator_built_for_a_newer_moss_is_listed_and_disabled() {
        let tmp = tempfile::tempdir().unwrap();
        let vault = tmp.path().to_str().unwrap();

        install_by_hand(tmp.path(), "stranger", "1.0.0", "99.0.0");
        let listed = listed_for_display(vault, &[]);
        let row = listed.iter().find(|p| p.name == "stranger").expect("listed, not dropped");
        let refusal = row.refusal.clone().expect("and it says why");
        assert!(
            matches!(&refusal, Refusal::Incompatible { needs, .. } if needs == "99.0.0"),
            "the loader's own sentence, and not a withdrawal: {refusal:?}"
        );
        // A floor this moss meets is not a refusal, so the rail has nothing to
        // add — the plugin loads and the discovered list already has it.
        install_by_hand(tmp.path(), "ordinary", "1.0.0", "0.0.1");
        let listed = listed_for_display(vault, &[]);
        assert!(!listed.iter().any(|p| p.name == "ordinary"));

        // And one the loader already returned is not listed twice.
        let already = listed.clone();
        assert!(listed_for_display(vault, &already).is_empty());

        // The row is built the same way the loaded list builds one, icon
        // included: a hardcoded `icon.svg` would hand the rail a path
        // to a file that is not there for a plugin using another of the four
        // conventions.
        std::fs::write(tmp.path().join(".moss/plugins/stranger/logo.png"), b"png").unwrap();
        let listed = listed_for_display(vault, &[]);
        let row = listed.iter().find(|p| p.name == "stranger").unwrap();
        assert!(
            row.icon_path.as_deref().is_some_and(|p| p.ends_with("logo.png")),
            "the convention list, not one name: {:?}",
            row.icon_path
        );
    }
}
