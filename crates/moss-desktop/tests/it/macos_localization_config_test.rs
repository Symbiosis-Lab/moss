//! Guards the macOS localization *wiring* at the SOURCE level, on every CI run.
//!
//! The Chinese app name (青苔) and the localized Finder "Preview Website"
//! service item are delivered by shipping `<lang>.lproj/{InfoPlist,ServicesMenu}.strings`
//! into the `.app` via `bundle.resources` in `tauri.macos.conf.json`
//! (`bundle.macOS.files` is a silent no-op for them). Without them macOS falls
//! back to the base "moss" name + the English service label.
//!
//! It also guards the THREE-WAY agreement on the service label, whose failure
//! mode is equally silent: `ServicesMenu.strings` looks its label up by a KEY
//! that must be the `Info.plist` `NSMenuItem.default` text verbatim, and a
//! stale key doesn't error — macOS just shows the raw English key to Chinese
//! users. (The tray menu item is a separate action with its own label —
//! it is intentionally not part of this agreement.)
//!
//! This is the CHEAP half of the guard (runs in `cargo test`, catches a broken
//! map or drifted source strings). The release workflow additionally inspects
//! the BUILT `.app` via `scripts/check-macos-localization.mjs` — the only thing
//! that can catch the bundler silently dropping files.

use std::collections::BTreeMap;
use std::path::PathBuf;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Tauri merges `tauri.macos.conf.json` over `tauri.conf.json` on macOS
/// builds only, so the `.lproj` resources reach the .app and no other package.
fn read_conf_file(name: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(crate_dir().join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {name}: {e}"))
}

fn read_conf() -> serde_json::Value {
    read_conf_file("tauri.macos.conf.json")
}

#[test]
fn lproj_resources_ship_only_in_the_macos_bundle() {
    let base = read_conf_file("tauri.conf.json");
    let shared = base["bundle"]["resources"].to_string();
    assert!(
        !shared.contains(".lproj"),
        "tauri.conf.json bundle.resources reaches the Linux and Windows packages; the .lproj strings belong in tauri.macos.conf.json, got {shared}"
    );
}

/// The `bundle.resources` map: source (relative to `crates/moss-desktop/`) → target dir.
fn resources_map(conf: &serde_json::Value) -> BTreeMap<String, String> {
    conf["bundle"]["resources"]
        .as_object()
        .expect("bundle.resources must be a {source: target} map (not an array/absent)")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
        .collect()
}

#[test]
fn lproj_localization_is_wired_and_sources_exist() {
    let conf = read_conf();
    let resources = resources_map(&conf);

    // Every `.lproj` strings file must be mapped into its `<lang>.lproj/` target
    // AND exist on disk (relative to `crates/moss-desktop/`).
    // The target must be the FULL destination path (with filename). A directory
    // target like "zh-Hans.lproj/" is NOT interpreted as a directory by the
    // Tauri bundler — it copies the file to a FILE named `zh-Hans.lproj`,
    // clobbering both strings into one. Verified against a real build.
    let expected: &[(&str, &str)] = &[
        ("macos/en.lproj/InfoPlist.strings", "en.lproj/InfoPlist.strings"),
        ("macos/en.lproj/ServicesMenu.strings", "en.lproj/ServicesMenu.strings"),
        ("macos/zh-Hans.lproj/InfoPlist.strings", "zh-Hans.lproj/InfoPlist.strings"),
        ("macos/zh-Hans.lproj/ServicesMenu.strings", "zh-Hans.lproj/ServicesMenu.strings"),
        ("macos/zh-Hant.lproj/InfoPlist.strings", "zh-Hant.lproj/InfoPlist.strings"),
        ("macos/zh-Hant.lproj/ServicesMenu.strings", "zh-Hant.lproj/ServicesMenu.strings"),
    ];
    for (src, target) in expected {
        assert_eq!(
            resources.get(*src).map(String::as_str),
            Some(*target),
            "bundle.resources must map {src} -> {target} (macOS localization delivery)"
        );
        let on_disk = crate_dir().join(src);
        assert!(on_disk.exists(), "resource source missing on disk: {}", on_disk.display());
    }

    // The Chinese strings must carry the calque / translation, not the latin
    // brand — this is the exact text users see in Finder/Dock/About.
    let contains = |rel: &str, needle: &str| -> bool {
        std::fs::read_to_string(crate_dir().join(rel))
            .unwrap_or_default()
            .contains(needle)
    };
    assert!(contains("macos/zh-Hans.lproj/InfoPlist.strings", "青苔"), "zh-Hans app name must be 青苔");
    assert!(contains("macos/zh-Hant.lproj/InfoPlist.strings", "青苔"), "zh-Hant app name must be 青苔");

    // The base Info.plist must keep the flag that lets macOS pick the override
    // even though the development region is `en`.
    let plist = std::fs::read_to_string(crate_dir().join("Info.plist")).expect("read Info.plist");
    assert!(
        plist.contains("CFBundleAllowMixedLocalizations"),
        "Info.plist must keep CFBundleAllowMixedLocalizations so macOS applies the zh .lproj"
    );
}

/// The Finder Services label declared in `Info.plist` (`NSMenuItem.default`).
fn services_label_from_plist(plist: &str) -> String {
    let after_item = plist
        .split_once("<key>NSMenuItem</key>")
        .expect("Info.plist must declare an NSServices NSMenuItem")
        .1;
    let after_default = after_item
        .split_once("<key>default</key>")
        .expect("NSMenuItem must carry a `default` key")
        .1;
    let open = after_default
        .find("<string>")
        .expect("NSMenuItem `default` must map to a <string>");
    let rest = &after_default[open + "<string>".len()..];
    let close = rest.find("</string>").expect("unterminated <string>");
    rest[..close].trim().to_string()
}

/// The single `"key" = "value";` pair in a one-entry `.strings` file.
///
/// Only the entry line starts with an ASCII double quote — the Chinese comments
/// above it use typographic quotes (“”/「」), so they can't be mistaken for it.
fn strings_entry(body: &str) -> (String, String) {
    let mut entries = body.lines().filter(|l| l.trim_start().starts_with('"'));
    let line = entries
        .next()
        .expect(".strings file must hold a quoted entry")
        .to_string();
    assert_eq!(
        entries.count(),
        0,
        "this helper reads only the FIRST entry; a second service needs the \
         caller to loop instead, or it ships unguarded"
    );
    let line = line.as_str();
    let mut quoted = line.split('"');
    quoted.next(); // before the opening quote
    let key = quoted.next().expect("entry must have a key").to_string();
    quoted.next(); // the ` = ` between the two quoted halves
    let value = quoted.next().expect("entry must have a value").to_string();
    (key, value)
}

/// Finder Services item and its three localizations must all name the same
/// action with the same words. The tray item is a separate action with its
/// own label (`tray_publish`, "Open Folder…") — it is not enforced
/// verbatim-equal to this one.
///
/// The remaining silent failure mode: `ServicesMenu.strings` keys off the
/// `Info.plist` label verbatim — rename one without the other and macOS shows
/// the raw English key instead of the translation, with no error anywhere.
#[test]
fn service_label_agrees_across_plist_and_strings() {
    use moss::infra::app_config::AppLanguage;
    use moss::infra::app_strings::app_t;

    let plist = std::fs::read_to_string(crate_dir().join("Info.plist")).expect("read Info.plist");
    let label = services_label_from_plist(&plist);

    assert_eq!(
        label,
        app_t(AppLanguage::En, "finder_services_preview"),
        "Finder Services label (Info.plist) must match the Rust-side source of truth"
    );

    for (dir, lang) in [
        ("en", AppLanguage::En),
        ("zh-Hans", AppLanguage::ZhHans),
        ("zh-Hant", AppLanguage::ZhHant),
    ] {
        let rel = format!("macos/{dir}.lproj/ServicesMenu.strings");
        let body = std::fs::read_to_string(crate_dir().join(&rel))
            .unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let (key, value) = strings_entry(&body);

        assert_eq!(
            key, label,
            "{rel} keys off the Info.plist NSMenuItem text; a stale key silently \
             shows the raw key instead of the translation"
        );
        assert_eq!(
            value,
            app_t(lang, "finder_services_preview"),
            "{rel} must show the same {dir} label as Info.plist"
        );
    }
}
