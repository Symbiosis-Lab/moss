//! Where the OnionPress stack's pin comes from, now that it is a plugin
//! declaration and not a file compiled into this binary.

use std::path::Path;

use moss_build::plugins::bundled::{get_bundled_plugin_info, read_installed_manifest};
use moss_build::plugins::contributions::stack::{self, StackContribution, StackSource};

use super::ONIONPRESS_CHANNEL_ID;

/// The stack the installed OnionPress plugin declares, else the bundled one.
///
/// Plain version first: a folder can carry its own copy of the plugin, and
/// nothing about opening a folder stops someone from dropping a
/// `manifest.json` in it with a bumped version, an attacker's download url,
/// and a sha256 that matches that url — that combination would be
/// downloaded and run with no click from the user, if this function
/// trusted whatever `.moss/plugins/onionpress/` held. So an installed
/// declaration is trusted only once it passes the same admission check
/// `load_plugin` and the install-refusal screen already run
/// (`enforce::verdict`): a manifest that check would refuse to run is
/// refused here too, and the bundled declaration is used instead.
///
/// Once past the gate, the installed copy wins over the bundled one because
/// that is the whole point: a re-pin reaches an existing vault through
/// a registry publish, and the bundled copy is only ever as new as the
/// binary. A machine-scoped install with no folder open, or an installed copy
/// the gate refuses, both fall through to the bundled declaration — which is
/// what today's `include_str!` gave it.
///
/// Resolved ONCE at each entry point and threaded down as a value, never
/// re-read mid-pipeline — the bytes verified and the bytes recorded must not
/// drift (see the stamp comment at `stack_install.rs`'s bring-up path).
pub fn declared_stack(project: Option<&Path>) -> Option<StackContribution> {
    if let Some(project) = project {
        let plugin_dir = project.join(".moss").join("plugins").join(ONIONPRESS_CHANNEL_ID);
        let manifest_path = plugin_dir.join("manifest.json");
        match read_installed_manifest(&plugin_dir) {
            Some(manifest) => {
                match moss_build::plugins::install::registry_client::enforce::verdict(&manifest, &plugin_dir) {
                    Some(refusal) => log::warn!(
                        "[stack-install] installed onionpress manifest at {} refused ({}); using \
                         the bundled stack declaration instead",
                        plugin_dir.display(),
                        refusal.sentence(&manifest)
                    ),
                    None => match manifest.contributes.and_then(|c| c.stack) {
                        Some(declared) => return Some(declared),
                        None => log::warn!(
                            "[stack-install] installed onionpress manifest at {} has no \
                             contributes.stack; using the bundled stack declaration instead",
                            manifest_path.display()
                        ),
                    },
                }
            }
            // No manifest to warn about — the common case of no OnionPress
            // plugin installed in this project at all.
            None if !manifest_path.exists() => {}
            None => log::warn!(
                "[stack-install] installed onionpress manifest at {} could not be read or \
                 parsed; using the bundled stack declaration instead",
                manifest_path.display()
            ),
        }
    }
    get_bundled_plugin_info(ONIONPRESS_CHANNEL_ID)
        .and_then(|manifest| manifest.contributes.and_then(|c| c.stack))
}

/// The one source this platform can install from, if any — this host's own
/// platform key, read once here so the selection itself
/// (`contributions::stack::artifact_source`) stays a pure function of its
/// arguments and is tested that way.
pub fn artifact_source(stack: &StackContribution) -> Option<&StackSource> {
    let key = crate::build::assets::binary_resolver::get_current_platform();
    stack::artifact_source(stack, key.as_deref().ok())
}

/// The `(url, sha256)` this pipeline can actually download, or the honest
/// reason there is nothing to acquire: no source for this platform, a
/// `path` source — `obtain_stack_artifact` only ever fetches a download — or a download
/// source with no `sha256` at all. `StackContribution::validate` already
/// refuses that shape at parse time, so this arm should be unreachable in
/// practice; it stays a named error rather than `unwrap_or_default`'s silent
/// `""`, which would otherwise lean on the distant, generic
/// `is_placeholder_sha256("")` check to catch what is really a missing field.
pub fn download_source(stack: &StackContribution) -> Result<(String, String), String> {
    match artifact_source(stack) {
        Some(StackSource::Download { url, sha256: Some(sha256), .. }) => {
            Ok((url.clone(), sha256.clone()))
        }
        Some(StackSource::Download { url, sha256: None, .. }) => Err(format!(
            "the OnionPress plugin's download source for {url} declares no sha256"
        )),
        Some(StackSource::Path { .. }) => Err(
            "the OnionPress plugin declares a path source, which this pipeline cannot install \
             from"
                .to_string(),
        ),
        None => Err("the OnionPress plugin declares no source for this platform".to_string()),
    }
}

#[cfg(test)]
#[path = "pin_tests.rs"]
mod pin_tests;
