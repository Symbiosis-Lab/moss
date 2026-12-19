//! `.moss-email/welcome.<edition>.json` in the service record: the welcome
//! email an author writes as `welcome-email.md` at the root of a language tree.
//!
//! The file is parsed but is never a page (see `footer::is_excluded_from_pages`).
//! moss's service renders `body` and sends it once to each new subscriber of
//! that edition, so the body ships as the author's markdown, unrendered. A file
//! without `subject:` cannot be sent, so it emits nothing.

use crate::build::emit::members::EMAIL_DIR;
use crate::build::footer::{language_tree_split, WELCOME_EMAIL_FILE};
use crate::build::manifest::ServiceFiles;
use crate::build::types::ParsedDocument;

/// Edition name for the root language tree.
const DEFAULT_EDITION: &str = "default";

/// Add one letter per `welcome-email.md` in `documents` to `service`.
pub fn emit(documents: &[ParsedDocument], service: &mut ServiceFiles) -> Result<(), String> {
    for doc in documents {
        let path = doc.source_path.as_deref().unwrap_or("");
        let (tree, within_tree) = language_tree_split(path);
        if within_tree != WELCOME_EMAIL_FILE {
            continue;
        }
        let field = |key: &str| {
            doc.raw_frontmatter
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let Some(subject) = field("subject") else {
            if doc.raw_frontmatter.get("subject").is_some_and(|v| !v.is_string()) {
                log::warn!("'{path}': `subject:` must be text, so no welcome email is sent for this edition");
            } else {
                log::warn!("'{path}' has no `subject:` in its frontmatter, so no welcome email is sent for this edition");
            }
            continue;
        };
        let edition = tree.as_deref().unwrap_or(DEFAULT_EDITION);
        if edition.is_empty() || !edition.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(format!("welcome email '{path}': the language-tree folder must be a bare name"));
        }
        let json = serde_json::json!({
            "subject": subject,
            "preview": field("preview"),
            "from": field("from"),
            "reply_to": field("reply_to"),
            "body": doc.content,
        });
        service.insert(format!("{EMAIL_DIR}welcome.{edition}.json"), json);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::build::{HostPorts, PluginMode};
    use crate::types::services::BuildServices;

    #[tokio::test(flavor = "multi_thread")]
    async fn the_letter_is_kept_beside_the_generation_a_deploy_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let write = |rel: &str, body: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        write(".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
        write(".moss/state.toml", "[deployment]\nsite_id = \"harbor-notes\"\ndeploy_method = \"moss\"\n");
        write("index.md", "---\ntitle: Harbor Notes\n---\n\nHello.\n");
        write("welcome-email.md", "---\nsubject: Welcome aboard\n---\n\nHi {{email}}.\n");

        let host = HostPorts { services: BuildServices::headless(), ..crate::build::ports::host::test_host_ports() };
        let sealed = crate::deploy::one_shot::build_and_seal(
            &crate::vault::paths::VaultRoot::resolve(&root),
            host,
            PluginMode::Skip,
            false,
        )
        .await
        .unwrap()
        .expect("the build seals a generation");

        assert!(!sealed.all_files().contains_key(".moss-email/welcome.default.json"), "a letter is never in the output");
        let generations = crate::moss_paths::MossPaths::new(&root).generations_dir();
        let service = crate::build::manifest::service_files(&generations, sealed.generation_id());
        assert_eq!(service[".moss-email/welcome.default.json"]["subject"], "Welcome aboard");
    }
}
