//! What a publish carries for members: who may subscribe (`open` or
//! `invite`) and where their replies go, read by the hosting service, and the
//! members-only version of each gated address.
//!
//! The version only members may read of the address `P` is written at
//! `_gated/P` in the published root: a page at `_gated/<path>/index.html`, a
//! data file at `_gated/<path>`. A page keeps its public version at `P`; a
//! data file has no file at `P`. A host that can check a reader's membership
//! serves `_gated/P` at `P` to a member and never serves the prefix itself.
//! Every other host is sent [`without_gated`] only.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use serde::Serialize;
use crate::build::{context::BuildContext, manifest::{HashBucket, PendingManifest}, served_path::ServedPath};
use crate::config::services::MembersConfig;


pub const MEMBERS_PATH: &str = "_moss/members.json";

pub fn emit(config: &MembersConfig, output: &Path, pending: &mut PendingManifest) -> Result<(), String> {
    let bytes = serde_json::to_vec(config).map_err(|e| format!("Cannot serialize membership policy: {e}"))?;
    BuildContext::for_render(output, pending)
        .emit_held(&ServedPath::for_members_json(), bytes, HashBucket::Files)
        .map_err(|e| format!("Failed to emit {MEMBERS_PATH}: {e}"))
}

/// Where moss's service reads a site's welcome letters and Reply-to from.
pub const EMAIL_DIR: &str = ".moss-email/";

/// Where moss's service reads the addresses of each hand-written list from.
pub const LISTS_DIR: &str = ".moss-lists/";

/// Whether `path` (no leading slash) is in a service directory: what only the
/// host reads, never part of the site a reader or the preview is served.
pub fn is_service_path(path: &str) -> bool {
    path.starts_with(".moss-")
}

/// The site's Reply-to at `.moss-email/sender.json` in the service record.
/// Unset adds nothing, and moss's service replies to the owner's login email.
pub fn emit_sender(config: &MembersConfig, service: &mut crate::build::manifest::ServiceFiles) {
    if let Some(reply_to) = &config.reply_to {
        service.insert(format!("{EMAIL_DIR}sender.json"), serde_json::json!({ "reply_to": reply_to }));
    }
}

pub use crate::build::served_path::GATED_PREFIX;

/// What a host answers at a gated address for a reader who is not a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fallback {
    /// The page's public version, which the publish also holds at the address.
    Projection,
    /// Nothing: the address answers 401 with an empty body.
    Unauthorized,
}

/// The access policy of one gated file, as the upload manifest carries it:
/// `access` is the rule's gate, `subscribers` or `list:<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GatedEntry {
    pub access: String,
    pub fallback: Fallback,
}

/// The whole source of a members page for `gate`: a page for a list ends with
/// a small sign-out button, since its readers signed in to see it.
pub fn with_sign_out<'a>(source: &'a str, gate: moss_core::frontmatter::members::Gate, lang: crate::i18n::Language) -> std::borrow::Cow<'a, str> {
    match gate {
        moss_core::frontmatter::members::Gate::Subscribers => std::borrow::Cow::Borrowed(source),
        moss_core::frontmatter::members::Gate::List(_) => std::borrow::Cow::Owned(format!(
            "{source}\n\n<p class=\"moss-signout\"><button type=\"button\" class=\"moss-btn\" data-moss-signout>{}</button></p>\n",
            crate::i18n::t(lang, "sign_out"),
        )),
    }
}

/// The gate of every gated file, by its output path.
pub type Gates = BTreeMap<String, String>;

/// The gates of the data files `files` holds that sit under a rule, by output
/// path: the same address the file is written at.
pub fn data_file_gates<'a>(
    files: impl IntoIterator<Item = &'a crate::types::content::FileInfo>,
    policy: &moss_core::frontmatter::source_policy::SourcePolicy,
    dir_overrides: &HashMap<String, String>,
) -> Gates {
    use crate::build::scan::members::{file_access, FileAccess};
    files.into_iter().filter_map(|file| {
        let FileAccess::Gated(gate) = file_access(policy, &file.path) else { return None };
        let address = crate::build::render::resolve_path_with_overrides(&file.path, dir_overrides);
        Some((ServedPath::from_source(&address).ok()?.gated().as_str().to_string(), gate.to_string()))
    }).collect()
}

/// The address a gated file is served at, or `None` for a public file.
pub fn gated_address(path: &str) -> Option<&str> {
    path.strip_prefix(GATED_PREFIX)
}

/// The policy of every gated file in `files` (output path to manifest entry),
/// keyed by the file's own path. The fallback is read from the files: a gated
/// file whose address also holds a public file falls back to it. A gated file
/// with no gate is an error: guessing one could widen its audience.
pub fn gated_entries(files: &HashMap<String, String>, gates: &Gates) -> Result<BTreeMap<String, GatedEntry>, String> {
    files.keys().filter_map(|path| Some((path, gated_address(path)?))).map(|(path, address)| {
        let fallback = if files.contains_key(address) { Fallback::Projection } else { Fallback::Unauthorized };
        let access = gates.get(path).cloned().ok_or_else(|| format!("{path} is members-only but no record says for whom, so it was not published"))?;
        Ok((path.clone(), GatedEntry { access, fallback }))
    }).collect()
}

/// Whether only moss hosting may hold this file: a members-only version, or
/// a service file (letter, Reply-to, list). Any other host serves every file it holds to everyone.
pub fn withheld(path: &str) -> bool {
    gated_address(path).is_some() || is_service_path(path)
}

/// `files` without the members-only versions: what a moss server that cannot
/// check membership is sent. Says so when that leaves something out.
pub fn without_gated(files: &HashMap<String, String>) -> HashMap<String, String> {
    let public: HashMap<_, _> = files.iter().filter(|(path, _)| gated_address(path).is_none()).map(|(p, e)| (p.clone(), e.clone())).collect();
    let withheld = files.len() - public.len();
    if withheld > 0 {
        crate::build::cli_output::log_note!(
            "{withheld} members-only {} not published: this host cannot check who is a member. Public versions are published.",
            if withheld == 1 { "file was" } else { "files were" }
        );
    }
    public
}

/// Whether `files` holds a members-only version.
pub fn has_gated(files: &HashMap<String, String>) -> bool {
    files.keys().any(|path| gated_address(path).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(paths: &[&str]) -> HashMap<String, String> {
        paths.iter().map(|p| (p.to_string(), "100644:0123456789abcdef".to_string())).collect()
    }

    #[test]
    fn the_upload_manifest_names_each_gated_file_with_its_access_and_fallback() {
        let files = files(&["index.html", "post/index.html", "_gated/post/index.html", "_gated/map/detail/incidents.csv"]);
        let gates = Gates::from(["_gated/post/index.html", "_gated/map/detail/incidents.csv"].map(|p| (p.to_string(), "subscribers".to_string())));
        let gated = gated_entries(&files, &gates).unwrap();
        assert_eq!(
            serde_json::to_value(&gated).unwrap(),
            serde_json::json!({
                "_gated/map/detail/incidents.csv": { "access": "subscribers", "fallback": "unauthorized" },
                "_gated/post/index.html": { "access": "subscribers", "fallback": "projection" },
            })
        );
    }

    #[test]
    fn a_gate_names_a_list_for_its_file_and_a_file_without_one_is_refused() {
        let files = files(&["_gated/a/index.html", "_gated/b/index.html"]);
        let mut gates = Gates::from([("_gated/a/index.html".to_string(), "list:applicants".to_string())]);
        assert!(gated_entries(&files, &gates).unwrap_err().contains("_gated/b/index.html"));
        gates.insert("_gated/b/index.html".to_string(), "subscribers".to_string());
        let gated = serde_json::to_value(gated_entries(&files, &gates).unwrap()).unwrap();
        assert_eq!(gated["_gated/a/index.html"]["access"], "list:applicants");
        assert_eq!(gated["_gated/b/index.html"]["access"], "subscribers");
    }

    #[test]
    fn a_host_that_cannot_check_membership_is_sent_no_gated_file() {
        let files = files(&["index.html", "post/index.html", "_gated/post/index.html", "_gated/data.json"]);
        let mut public: Vec<_> = without_gated(&files).into_keys().collect();
        public.sort();
        assert_eq!(public, ["index.html", "post/index.html"]);
        assert!(gated_entries(&without_gated(&files), &Gates::new()).unwrap().is_empty());
    }

    #[test]
    fn every_service_directory_is_a_service_path() {
        assert!(is_service_path(EMAIL_DIR) && is_service_path(LISTS_DIR));
        assert!(is_service_path(".moss-lists/a.json") && !is_service_path("blog/.moss-lists/a.json") && !is_service_path("index.html"));
    }

    #[test]
    fn only_moss_hosting_may_hold_the_members_versions_and_the_letters() {
        for path in ["_gated/index.html", ".moss-email/sender.json", ".moss-email/welcome.de.json"] {
            assert!(withheld(path), "{path}");
        }
        for path in ["index.html", "post/_gated.html", "notes/.moss-email.txt"] {
            assert!(!withheld(path), "{path}");
        }
    }

    #[test]
    fn no_source_file_may_sit_under_the_reserved_name_at_any_depth() {
        for path in ["_gated/notes.csv", "_Gated/notes.csv", "notes/_gated/x.csv", "notes/_GATED/deep/x.csv"] {
            assert!(ServedPath::from_source(path).is_err(), "{path}");
        }
        assert!(ServedPath::from_source("_gated.csv").is_ok());
        assert!(ServedPath::from_source("notes/gated/x.csv").is_ok());
    }
}
