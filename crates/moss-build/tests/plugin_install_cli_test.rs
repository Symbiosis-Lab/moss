//! `moss plugin install` against a local, unsigned registry. One test: the app-data
//! directory comes from the environment and the verdicts are process-wide, so
//! scenarios that share them run in order rather than racing.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

use moss_build::plugins::install::install_cli::{install, update};
use moss_build::plugins::install::registry_client::{receipt, trust};
use sha2::{Digest, Sha256};

type Routes = Arc<Mutex<HashMap<&'static str, Vec<u8>>>>;

fn serve(routes: Routes) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() {
                continue;
            }
            let body = routes.lock().unwrap().iter().find(|(path, _)| line.contains(*path)).map(|(_, b)| b.clone());
            let head = match &body {
                Some(b) => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
            };
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body.unwrap_or_default());
        }
    });
    format!("http://127.0.0.1:{port}")
}

fn zip(id: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("manifest.json", opts).unwrap();
        write!(w, r#"{{"name":"{id}","version":"1.2.0","entry":"main.js"}}"#).unwrap();
        w.start_file("main.js", opts).unwrap();
        w.write_all(b"module.exports = {};").unwrap();
        w.finish().unwrap();
    }
    buf
}

/// An id ending in `-preview` is published as a preview plugin.
fn entry(origin: &str, id: &str) -> String {
    let sha = hex::encode(Sha256::digest(zip(id)));
    let preview = if id.ends_with("-preview") { r#","preview":true"# } else { "" };
    format!(
        r#"{{"type":"plugin","id":"{id}","display_name":"{id}","version":"1.2.0","download_url":"{origin}/{id}.zip","sha256":"{sha}"{preview}}}"#
    )
}

fn index(origin: &str, serial: u64, ids: &[&str]) -> Vec<u8> {
    let entries: Vec<String> = ids.iter().map(|id| entry(origin, id)).collect();
    format!(r#"{{"schema_version":1,"serial":{serial},"expires":"2099-01-01T00:00:00Z","entries":[{}]}}"#, entries.join(",")).into_bytes()
}

fn site(root: &Path) -> std::path::PathBuf {
    let site = root.join("site");
    std::fs::create_dir_all(site.join(".moss")).unwrap();
    site
}

#[test]
fn installing_checks_the_catalog_every_time_and_trusts_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("HOME", tmp.path());
    std::env::set_var("XDG_DATA_HOME", tmp.path().join("data"));
    let tooling_parent = tmp.path().join("tooling");
    let tooling = tooling_parent.join(".moss");
    std::fs::create_dir_all(&tooling).unwrap();
    std::env::set_var("MOSS_HOME", &tooling);
    moss_build::system::seed_app_version("0.0.0");
    let app_data = moss_build::infra::app_data::app_data_dir_early().unwrap();
    assert!(app_data.starts_with(tmp.path()), "{}", app_data.display());
    let site = site(tmp.path());

    let routes: Routes = Arc::default();
    let origin = serve(routes.clone());
    {
        let mut r = routes.lock().unwrap();
        r.insert("/index.json", index(&origin, 1, &["alpha"]));
        r.insert("/revoked.json", br#"{"schema_version":1,"serial":1,"expires":"2099-01-01T00:00:00Z","revocations":[]}"#.to_vec());
        r.insert("/alpha.zip", zip("alpha"));
        r.insert("/beta.zip", zip("beta"));
        r.insert("/gamma.zip", zip("gamma"));
    }

    // Invalid destinations must fail before app data or the registry is touched.
    let nested = site.join("posts");
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    for folder in [&nested, &outside, &tooling_parent] {
        let err = install("alpha", folder, &origin, &[]).err().expect("requires the exact site root");
        assert!(err.contains("not a moss site root") && err.contains(&folder.display().to_string()), "{err}");
        assert!(!app_data.exists(), "invalid destination touched app data");
        assert!(!site.join(".moss/plugins").exists());
    }

    #[cfg(unix)]
    {
        let alias = tmp.path().join("alias");
        std::fs::create_dir_all(&alias).unwrap();
        std::os::unix::fs::symlink(&tooling, alias.join(".moss")).unwrap();
        let err = install("alpha", &alias, &origin, &[]).err().expect("tooling alias is not a site");
        assert!(err.contains("not a moss site root") && err.contains(alias.to_str().unwrap()), "{err}");
        assert!(!app_data.exists());
    }

    // Online: installed, and the line says the folder is not trusted; the
    // command records no trust, in app data or in the site.
    let done = install("alpha", &site, &origin, &[]).unwrap();
    assert_eq!(
        done.line,
        format!("Installed alpha 1.2.0 into {}. This folder is not trusted, so its plugins stay off until you trust it in the moss app or build with --allow-plugins", site.display())
    );
    assert!(done.notice.is_none());
    assert!(site.join(".moss/plugins/alpha/main.js").exists());
    assert!(!app_data.join(trust::FILE).exists() && !app_data.join(trust::LEGACY_FILE).exists());
    let in_site: Vec<_> = walk(&site).into_iter().filter(|p| p.contains("trust") || p.contains("approval")).collect();
    assert!(in_site.is_empty(), "no trust is written into the site: {in_site:?}");

    // In a folder the app trusts, the line has no trust clause. A copy already
    // here is kept, and the line says so rather than claiming an install.
    let mut record = trust::TrustRecord::default();
    record.set(site.canonicalize().unwrap(), None, true);
    trust::save(&app_data, &record).unwrap();
    let done = install("alpha", &site, &origin, &[]).unwrap();
    assert_eq!(done.line, format!("alpha 1.2.0 is already installed in {}", site.display()));

    // The catalog moved since the last look: a plugin listed only now installs,
    // so the index was fetched again rather than read from the cache.
    routes.lock().unwrap().insert("/index.json", index(&origin, 2, &["alpha", "gamma"]));
    let done = install("gamma", &site, &origin, &[]).unwrap();
    assert!(done.notice.is_none() && site.join(".moss/plugins/gamma/main.js").exists());
    assert_eq!(done.line, format!("Installed gamma 1.2.0 into {}", site.display()));

    kept_copies_are_named(&site, &origin);

    // Unreachable: the cached catalog serves, and the notice says so.
    let dead = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://127.0.0.1:{}", l.local_addr().unwrap().port())
    };
    std::fs::remove_dir_all(site.join(".moss/plugins/gamma")).unwrap();
    let done = install("gamma", &site, &dead, &[]).unwrap();
    let notice = done.notice.expect("a stale catalog is named");
    assert!(notice.contains("cached") && notice.contains("within the last hour"), "{notice}");

    // Unreachable with nothing cached: fails, naming the network error.
    std::fs::remove_dir_all(app_data.join("registry")).unwrap();
    let err = install("beta", &site, &dead, &[]).err().expect("no catalog, no install");
    assert!(err.contains("none is cached") && err.contains("127.0.0.1"), "{err}");
    assert!(!site.join(".moss/plugins/beta").exists());

    // A preview plugin, from the registry or shipped in the binary, installs
    // only once the user has turned on Preview features, and the refusal says how.
    // Seeded once per process, so this stays in the file's one test.
    static BUNDLED: include_dir::Dir<'static> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/tests/fixtures/bundled-plugins");
    moss_build::plugins::discovery::seed_bundled_set(moss_build::plugins::discovery::BundledSet {
        names: &["github"],
        root: &BUNDLED,
        default_deployer: "",
    });
    routes.lock().unwrap().insert("/index.json", index(&origin, 3, &["alpha", "gamma", "delta-preview"]));
    routes.lock().unwrap().insert("/delta-preview.zip", zip("delta-preview"));
    for id in ["delta-preview", "github"] {
        let err = install(id, &site, &origin, &[]).err().unwrap_or_else(|| panic!("{id} installed with Preview features off"));
        assert!(err.contains("Preview features") && err.contains("preview_features"), "{err}");
        assert!(!site.join(".moss/plugins").join(id).exists(), "{id}");
    }
    let config = app_data.join("app-config.json");
    for off in [r#"{"experimental":{"preview_features":false}}"#, r#"{"experimental":{"preview_features":"true"}}"#, "not json"] {
        std::fs::write(&config, off).unwrap();
        assert!(install("delta-preview", &site, &origin, &[]).is_err(), "{off} is off");
    }
    std::fs::write(&config, r#"{"language":"en","experimental":{"preview_features":true}}"#).unwrap();
    for id in ["delta-preview", "github"] {
        install(id, &site, &origin, &[]).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(site.join(".moss/plugins").join(id).join("manifest.json").exists(), "{id}");
    }

    // Turning the switch off again refuses no copy already in the site.
    std::fs::write(&config, r#"{"experimental":{"preview_features":false}}"#).unwrap();
    for id in ["delta-preview", "github"] {
        install(id, &site, &origin, &[]).unwrap_or_else(|e| panic!("installed {id} refused: {e}"));
    }
}

/// Run inside the one test, with alpha installed at 1.2.0 and offered at 1.2.0.
fn kept_copies_are_named(site: &Path, origin: &str) {
    let alpha = site.join(".moss/plugins/alpha");
    let err = update("beta", site, origin, &[]).err().expect("nothing to update");
    assert!(err.contains("'beta' is not installed here"), "{err}");

    // An older copy stays, and the line names the newer published one and the verb that takes it.
    let old = r#"{"name":"alpha","version":"1.0.0","entry":"main.js"}"#;
    as_installed(&alpha, old, "1.0.0");
    let done = install("alpha", site, origin, &[]).unwrap();
    assert_eq!(
        done.line,
        format!("alpha 1.0.0 is already installed in {}; 1.2.0 is published, and `moss plugin update alpha` installs it", site.display())
    );
    assert_eq!(std::fs::read_to_string(alpha.join("manifest.json")).unwrap(), old);

    // The update takes it and keeps what the plugin wrote beside its code.
    std::fs::write(alpha.join("state.json"), "{}").unwrap();
    let done = update("alpha", site, origin, &[]).unwrap();
    assert_eq!(done.line, format!("Updated alpha to 1.2.0 in {}", site.display()));
    assert!(std::fs::read_to_string(alpha.join("manifest.json")).unwrap().contains("1.2.0"));
    assert!(alpha.join("state.json").exists());
    let err = update("alpha", site, origin, &[]).err().expect("nothing newer");
    assert!(err.contains("nothing newer"), "{err}");

    // A copy the loader refuses is named with the loader's reason, never as an
    // empty version, and the update replaces it.
    let refused = r#"{"name":"alpha","version":"1.0.0","contributes":{"newsletter_service":{}}}"#;
    as_installed(&alpha, refused, "1.0.0");
    let line = install("alpha", site, origin, &[]).unwrap().line;
    let head = format!("alpha 1.0.0 is already installed in {}, but this moss does not run it (", site.display());
    assert!(line.starts_with(&head) && line.ends_with("); `moss plugin update alpha` replaces it") && line.contains("needs an `entry`"), "{line}");
    update("alpha", site, origin, &[]).unwrap();
    assert!(moss_build::plugins::bundled::read_installed_manifest(&alpha).is_some() && alpha.join("state.json").exists());

    // With nothing newer to take, the way out is to install again.
    as_installed(&alpha, &refused.replace("1.0.0", "1.2.0"), "1.2.0");
    let line = install("alpha", site, origin, &[]).unwrap().line;
    assert!(line.ends_with(&format!("; remove {} and run this again", alpha.display())), "{line}");
    std::fs::remove_dir_all(&alpha).unwrap();
    let done = install("alpha", site, origin, &[]).unwrap();
    assert_eq!(done.line, format!("Installed alpha 1.2.0 into {}", site.display()));

    // A removed copy comes back as it was, and the line still names the newer one.
    as_installed(&alpha, old, "1.0.0");
    std::fs::create_dir_all(site.join(".moss/plugins-removed")).unwrap();
    std::fs::rename(&alpha, site.join(".moss/plugins-removed/alpha")).unwrap();
    let done = install("alpha", site, origin, &[]).unwrap();
    assert_eq!(
        done.line,
        format!("Installed alpha 1.0.0 into {}; 1.2.0 is published, and `moss plugin update alpha` installs it", site.display())
    );
}

/// The copy an install of `version` would have left: its manifest and its receipt.
fn as_installed(dir: &Path, manifest: &str, version: &str) {
    std::fs::write(dir.join("manifest.json"), manifest).unwrap();
    let mut r = receipt::read(dir).expect("installed from the registry");
    r.version = version.to_string();
    receipt::write_at(dir, receipt::RECEIPT, &r).unwrap();
}

fn walk(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        out.push(p.display().to_string());
        if p.is_dir() {
            out.extend(walk(&p));
        }
    }
    out
}
