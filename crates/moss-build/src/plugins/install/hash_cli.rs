//! `moss plugin hash <plugin-dir> [--json]` — the code hash the loader keys
//! consent on, for a directory that is not part of any site.
//!
//! The registry pins this value per plugin version, so its scripts ask the
//! pinned moss for it instead of keeping a second implementation of the hash.

use std::path::Path;

const USAGE: &str = "Usage: moss plugin hash <plugin-dir> [--json]\n       moss plugin check <plugin-dir> [--json]\n       moss plugin install <id> [<folder>]\n       moss plugin update <id> [<folder>]";

/// The `moss plugin` verbs: `hash` and `check` here, the rest in their own files.
pub fn run(args: &[String]) -> i32 {
    if matches!(args.first().map(String::as_str), Some("install" | "update")) {
        return super::install_cli::run(args);
    }
    match args.first().map(String::as_str) {
        Some("secret") => return super::secret_cli::run(args),
        Some("action") => return super::action_cli::run(args),
        _ => {}
    }
    let verb = args.first().map(String::as_str);
    if !matches!(verb, Some("hash" | "check")) {
        eprintln!("{USAGE}");
        return 2;
    }
    let Some((dir, json)) = dir_and_json(&args[1..]) else {
        eprintln!("{USAGE}");
        return 2;
    };
    if verb == Some("check") {
        return report_check(Path::new(dir), json);
    }
    match hash(Path::new(dir)) {
        Ok((id, version, hash)) if json => {
            println!("{}", serde_json::json!({"id": id, "version": version, "code_sha256": hash}));
            0
        }
        Ok((_, _, hash)) => {
            println!("{hash}");
            0
        }
        Err(message) => {
            eprintln!("moss plugin hash: {message}");
            1
        }
    }
}

fn dir_and_json(words: &[String]) -> Option<(&String, bool)> {
    let mut dir = None;
    let mut json = false;
    for arg in words {
        if arg == "--json" && !json {
            json = true;
        } else if arg.starts_with('-') || dir.is_some() {
            return None;
        } else {
            dir = Some(arg);
        }
    }
    Some((dir?, json))
}

/// `moss plugin check`: whether this moss would load the plugin, refusing
/// what the loader refuses for any computer and folder, so the registry asks
/// moss instead of keeping a copy of its rules.
fn report_check(dir: &Path, json: bool) -> i32 {
    let problems = check(dir);
    if json {
        println!("{}", serde_json::json!({"ok": problems.is_empty(), "problems": problems}));
    } else if problems.is_empty() {
        println!("{}: this moss loads it", dir.display());
    } else {
        for problem in &problems {
            eprintln!("moss plugin check: {problem}");
        }
    }
    i32::from(!problems.is_empty())
}

/// The loader's own refusals that hold for any computer and folder: withdrawal,
/// platform and trust depend on where it runs, so they are left out.
fn check(dir: &Path) -> Vec<String> {
    let plugin = match crate::plugins::discovery::read_plugin(dir) {
        Ok(plugin) => plugin,
        Err(refusal) => return vec![refusal],
    };
    let manifest = &plugin.manifest;
    let floor = crate::plugins::install::registry_client::enforce::outran_its_host(manifest).map(|refusal| refusal.sentence(manifest));
    floor.into_iter().chain(crate::plugins::discovery::missing_entry(dir, manifest)).collect()
}

fn hash(dir: &Path) -> Result<(String, String, String), String> {
    let manifest = crate::plugins::bundled::read_installed_manifest(dir)
        .ok_or_else(|| format!("{} has no readable manifest.json", dir.display()))?;
    // A plugin with no entry hashes its manifest alone, so only a declared
    // entry that cannot be read leaves no hash.
    let hash = crate::plugins::bundled::code_hash(dir, &manifest).ok_or_else(|| match &manifest.entry {
        Some(entry) => format!("{} cannot read its entry file {entry}", dir.display()),
        None => format!("{} cannot read its manifest.json", dir.display()),
    })?;
    Ok((manifest.name, manifest.version, hash))
}

#[cfg(test)]
mod tests {
    use super::check;

    fn plugin(manifest: &str, entry: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("manifest.json"), manifest).unwrap();
        if let Some(entry) = entry {
            std::fs::write(dir.path().join(entry), "window.P = {};").unwrap();
        }
        dir
    }

    const CHANNEL: &str = r#"{"name":"p","version":"1.0.0","entry":"main.js","contributes":{"channel":{"syndication":{"forms":["short"]}}}}"#;

    #[test]
    fn a_plugin_this_moss_loads_has_no_problems() {
        assert_eq!(check(plugin(CHANNEL, Some("main.js")).path()), Vec::<String>::new());
    }

    #[test]
    fn what_the_loader_refuses_check_refuses() {
        let bad_field = plugin(r#"{"name":"p","version":"1.0.0","entry":"main.js","contributes":{"deploy_target":{"setup":{"settings":[{"key":"k","type":"nope"}]}}}}"#, Some("main.js"));
        assert_eq!(check(bad_field.path()).len(), 1, "an unknown setting type");
        let floor = plugin(r#"{"name":"p","version":"1.0.0","entry":"main.js","min_moss_version":"999.0.0"}"#, Some("main.js"));
        assert!(check(floor.path())[0].contains("999.0.0"), "a floor above this moss");
        let unreadable_floor = plugin(r#"{"name":"p","version":"1.0.0","entry":"main.js","min_moss_version":"next"}"#, Some("main.js"));
        assert!(check(unreadable_floor.path()).first().is_some_and(|p| p.contains("next")), "a floor this moss cannot read");
        let no_entry = plugin(CHANNEL, None);
        assert!(check(no_entry.path())[0].contains("main.js"), "an entry that is not there");
        assert!(check(tempfile::tempdir().unwrap().path())[0].contains("manifest.json"));
        let host = CHANNEL.replace(r#""name":"p""#, &format!(r#""name":"{}""#, crate::config::deployment::MOSS_TARGET_ID));
        let problems = check(plugin(&host, Some("main.js")).path());
        assert!(problems.first().is_some_and(|p| p.contains("built into moss")), "a built-in host's name: {problems:?}");
    }
}
