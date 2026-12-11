//! `moss plugin action <plugin> <action> [<folder>] [--json]`: make a plugin's
//! site-settings action (Connect Stripe, say) without the app, signed with the
//! folder's identity. The headless counterpart of the action button.

use std::path::Path;

use crate::plugins::contributions::site_action;

pub const USAGE: &str = "Usage: moss plugin action <plugin> <action> [<folder>] [--json]";

pub fn run(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let mut words = args.iter().skip(1).filter(|a| *a != "--json");
    let (Some(plugin), Some(action), folder, None) = (words.next(), words.next(), words.next(), words.next()) else {
        eprintln!("{USAGE}");
        return 2;
    };
    if [plugin, action].iter().any(|w| w.starts_with('-')) {
        eprintln!("{USAGE}");
        return 2;
    }
    let folder = folder.map(std::path::PathBuf::from).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("moss plugin action: could not start: {e}");
            return 1;
        }
    };
    match runtime.block_on(act(plugin, action, &folder)) {
        Ok(answer) => {
            println!("{}", say(&answer, json));
            0
        }
        Err(message) => {
            eprintln!("moss plugin action: {message}");
            1
        }
    }
}

/// The service's answer to `plugin`'s `action`, signed with the folder's
/// identity the way a publish signs: a folder with a site and no key of its
/// own is refused as not signed in.
pub async fn act(plugin: &str, action: &str, folder: &Path) -> Result<serde_json::Value, String> {
    let root = crate::vault_root::VaultRoot::resolve(folder);
    let folder = Path::new(root.as_str());
    site_action::call(root.as_str(), plugin, action, |site_id| {
        let mut service = crate::identity::service::IdentityService::new(folder);
        crate::deploy::publish_identity(&mut service, folder, site_id).map_err(|e| e.to_string())
    })
    .await
}

/// What is printed: the answer itself under `--json`, else the address the
/// person opens to finish, or that the service took the call.
fn say(answer: &serde_json::Value, json: bool) -> String {
    match (json, site_action::https_url(answer)) {
        (true, _) => answer.to_string(),
        (false, Some(url)) => format!("Open this address to finish: {url}"),
        (false, None) => "Done.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::contributions::site_action::{manifest_of, NO_LIST};
    use crate::plugins::install::registry_client::{cache::CachedRegistry, enforce::publish, index::accept_index};

    /// A folder published as `her-blog` with a `shop` plugin whose Connect
    /// action posts to commerce.
    fn shop_site() -> tempfile::TempDir {
        let site = tempfile::tempdir().unwrap();
        let dir = site.path().join(".moss/plugins/shop");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            r#"{"name":"shop","version":"1.0.0","contributes":{"site_settings":{"actions":[
                {"id":"connect","label":"Connect","service":"commerce","method":"POST","path":"/sites/{site}/stripe/onboarding"}]}}}"#,
        )
        .unwrap();
        std::fs::write(site.path().join(".moss/state.toml"), "[deployment]\nsite_id = \"her-blog\"\n").unwrap();
        site
    }

    /// The verb goes through the app's own resolution: a plugin moss does not
    /// ship or list is refused with the app's reason, before the folder is
    /// given an identity.
    #[tokio::test]
    async fn the_verb_refuses_a_plugin_moss_does_not_ship_with_the_apps_reason() {
        // The registry snapshot is process-wide; the test below seeds it under this lock.
        let _snapshot = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let site = shop_site();

        assert_eq!(act("shop", "connect", site.path()).await.unwrap_err(), NO_LIST);
        assert!(act("shop", "delete", site.path()).await.unwrap_err().contains("no action"));
        assert!(act("absent", "connect", site.path()).await.unwrap_err().contains("not installed"));
        assert!(!crate::identity::Identity::exists(site.path()), "a refused call makes no identity");
        assert_eq!(say(&serde_json::json!({"url": "https://connect.example/a"}), false), "Open this address to finish: https://connect.example/a");
    }

    /// The registry lists `shop` at exactly this code, and commerce is at
    /// `url`, until dropped, even by a failed assertion.
    struct Listed {
        seta_before: Option<String>,
    }

    impl Listed {
        fn at(hash: &str, url: &str) -> Self {
            let index = format!(
                r#"{{"schema_version":1,"serial":1,"entries":[{{"type":"plugin","id":"shop","display_name":"shop","version":"1.0.0","download_url":"https://example.invalid/shop.zip","sha256":"aa","code_sha256":"{hash}"}}]}}"#
            );
            let seta_before = std::env::var("MOSS_SETA_URL").ok();
            std::env::set_var("MOSS_SETA_URL", url);
            publish(CachedRegistry { index: Some(accept_index(&index, 0).unwrap()), ..CachedRegistry::default() });
            Self { seta_before }
        }
    }

    impl Drop for Listed {
        fn drop(&mut self) {
            publish(CachedRegistry::default());
            match self.seta_before.take() {
                Some(url) => std::env::set_var("MOSS_SETA_URL", url),
                None => std::env::remove_var("MOSS_SETA_URL"),
            }
        }
    }

    /// The `pubkey` an `Authorization: Nostr <base64 JSON>` header signs with.
    fn signer(request: &mockito::Request) -> Option<String> {
        use base64::Engine as _;
        let header = request.header("authorization").first()?.to_str().ok()?.strip_prefix("Nostr ")?.to_owned();
        let json: serde_json::Value = serde_json::from_slice(&base64::engine::general_purpose::STANDARD.decode(header).ok()?).ok()?;
        json["pubkey"].as_str().map(str::to_owned)
    }

    /// Connect Stripe from a folder with no app open: a listed plugin's
    /// action reaches commerce, signed with the folder's identity, and the
    /// verb answers the address the service gave.
    #[tokio::test]
    async fn the_verb_makes_a_listed_plugins_action_signed_with_the_folders_identity() {
        let _local = crate::PinnedEnvironment::pin(crate::config::environment::HostingEnvironment::Local);
        let site = shop_site();
        let identity = crate::identity::Identity::generate().unwrap();
        identity.save(site.path()).unwrap();
        let (manifest, dir) = manifest_of(site.path().to_str().unwrap(), "shop").unwrap();
        let mut commerce = mockito::Server::new_async().await;
        let pubkey = identity.pubkey.clone();
        let mock = commerce
            .mock("POST", "/sites/her-blog/stripe/onboarding")
            .match_request(move |r| signer(r).as_deref() == Some(pubkey.as_str()))
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(r#"{"url":"https://connect.example/her-blog"}"#)
            .create_async()
            .await;
        let _listed = Listed::at(&crate::plugins::bundled::code_hash(&dir, &manifest).unwrap(), &commerce.url());

        let answer = act("shop", "connect", site.path()).await.unwrap();

        assert_eq!(answer["url"], "https://connect.example/her-blog");
        mock.assert_async().await;
    }
}
