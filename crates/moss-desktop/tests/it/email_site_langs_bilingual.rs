//! Integration: the 月影 bilingual structure resolves to two email audiences —
//! a Simplified-Chinese root and an English section — through the REAL build
//! pipeline, with NO `en/index.md` homepage.
//!
//! This pins the consolidated language judge: a top-level folder named a
//! language code IS that language (via `moss_core::home::lang_tree_prefix`, the
//! same function the build's `has_language_trees` uses), regardless of whether
//! the section's home is `en/index.md` or a translation-keyed `en/Mira Vale.md`.
//! `email_site_langs` mints `en` from the folder's mere presence (not from
//! `en/index.html`), and labels the root with the site's content-detected
//! primary language (简体中文) rather than "Default".

use std::fs;
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

/// Cleanup guard: removes the test dir on drop.
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A non-dot test dir under the repo's target/ (artifacts stay in-repo; a
/// leading-dot name like tempfile's `.tmp...` would be skipped by the scanner).
fn make_test_dir() -> (PathBuf, Cleanup) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-tmp")
        .join(format!("mira_vale_langs_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create test dir");
    (dir.clone(), Cleanup(dir))
}

#[test]
fn mira_vale_bilingual_audiences_are_chinese_root_plus_english() {
    let (project, _cleanup) = make_test_dir();

    // Root home: Simplified Chinese, translation-keyed `home`. site.lang is
    // pinned in config.toml below for a deterministic root label; the en/
    // scope is what this test exercises.
    fs::write(
        project.join("月影.md"),
        "---\ntranslationKey: home\n---\n\n\
         你好，欢迎来到我的网站。这里收录了我的文字、视频和交互作品。\
         我希望通过这些内容与你分享我的想法和创作过程。\n",
    )
    .expect("write 月影.md");

    // English section home: a translation-keyed, self-named home — NOT
    // `en/index.md`. This is the exact case that produced no language picker.
    fs::create_dir_all(project.join("en")).expect("create en/ dir");
    fs::write(
        project.join("en/Mira Vale.md"),
        "---\ntranslationKey: home\nlang: en\n---\n\n\
         Hello, and welcome to my website. Here you will find my writing, \
         videos, and interactive work. I hope to share my thoughts and \
         creative process with you.\n",
    )
    .expect("write en/Mira Vale.md");

    // `[channels.email]` enabled so the build persists site-languages.json.
    fs::create_dir_all(project.join(".moss")).expect("create .moss dir");
    fs::write(
        project.join(".moss/config.toml"),
        // Pin site.lang so the root label is deterministic. (Content-majority
        // auto-detection is moss's own concern and is ambiguous on a small
        // bilingual fixture where the English section outweighs the root.)
        "[site]\nlang = \"zh-hans\"\n\n[channels.email]\nenabled = true\n",
    )
    .expect("write config.toml");

    let project_path = project.to_string_lossy().into_owned();

    // Drive the REAL pipeline (in-process, no Tauri runtime).
    let result = moss::build_sync(&project_path, false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    // 1. The build writes the audiences: the root (its label = the site's own
    //    language) then exactly one named section — `en` — minted from the en/
    //    folder WITHOUT an en/index.md homepage. The root lives in the artifact
    //    rather than in config.toml; nothing reads `[site] lang`
    //    back any more.
    let langs_json = fs::read_to_string(MossPaths::new(&project).site_languages())
        .expect("build must persist .moss/build.nosync/site-languages.json");
    let sections: serde_json::Value =
        serde_json::from_str(&langs_json).expect("site-languages.json is [{scope,lang}]");
    assert_eq!(
        sections,
        serde_json::json!([
            { "scope": "", "lang": "zh-hans" },
            { "scope": "en", "lang": "en" },
        ]),
        "en/ (home = en/Mira Vale.md, no en/index.md) must mint the `en` section"
    );

    // 2. The command the email modal calls returns both audiences: the root
    //    (wire scope "" + detected Chinese label) and the English section.
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("current-thread runtime");
    let audiences = rt
        .block_on(moss::email::commands::email_site_langs(project_path))
        .expect("email_site_langs");

    assert_eq!(audiences.len(), 2, "root + English, got {audiences:?}");
    // Root first: wire scope stays empty; label carries the detected language.
    assert_eq!(audiences[0].scope, "", "root audience keeps empty wire scope");
    assert!(
        matches!(audiences[0].lang.as_str(), "zh-hans" | "zh"),
        "root labeled with detected Chinese, got {:?}",
        audiences[0].lang
    );
    // English section: scope and language are both its folder code.
    assert_eq!(audiences[1].scope, "en");
    assert_eq!(audiences[1].lang, "en");
}

/// The translation-key signal alone identifies a language section even when the
/// folder name is NOT a recognized language code. Here the English home lives in
/// `english/` (not in `KNOWN_LANG_SUFFIXES`), but its home shares the root home's
/// `translationKey`, so the build still mints the section — scope = the folder
/// name, label = the home's resolved language (English).
#[test]
fn translation_key_identifies_non_code_language_folder() {
    let (project, _cleanup) = make_test_dir();

    // Root home is `index.md` (an index-stem anchor) so the translation group
    // has an anchor and promotes `english/Home.md` to `english/index.html`.
    fs::write(
        project.join("index.md"),
        "---\ntranslationKey: home\n---\n\n\
         你好，欢迎来到我的网站。这里收录了我的文字、视频和交互作品。\
         我希望通过这些内容与你分享我的想法和创作过程。\n",
    )
    .expect("write index.md");

    // English home in a NON-code folder `english/`, translation-keyed to home.
    fs::create_dir_all(project.join("english")).expect("create english/ dir");
    fs::write(
        project.join("english/Home.md"),
        "---\ntranslationKey: home\nlang: en\n---\n\n\
         Hello, and welcome to my website. Here you will find my writing, \
         videos, and interactive work.\n",
    )
    .expect("write english/Home.md");

    fs::create_dir_all(project.join(".moss")).expect("create .moss dir");
    fs::write(
        project.join(".moss/config.toml"),
        // Pin site.lang so the root label is deterministic. (Content-majority
        // auto-detection is moss's own concern and is ambiguous on a small
        // bilingual fixture where the English section outweighs the root.)
        "[site]\nlang = \"zh-hans\"\n\n[channels.email]\nenabled = true\n",
    )
    .expect("write config.toml");

    let project_path = project.to_string_lossy().into_owned();
    let result = moss::build_sync(&project_path, false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    // `english/` is not a language code, so ONLY the translation-key signal can
    // mint it. Persisted section = the folder name, labeled with its language.
    let langs_json = fs::read_to_string(MossPaths::new(&project).site_languages())
        .expect("build must persist site-languages.json");
    let sections: serde_json::Value =
        serde_json::from_str(&langs_json).expect("site-languages.json is [{scope,lang}]");
    assert_eq!(
        sections,
        serde_json::json!([
            { "scope": "", "lang": "zh-hans" },
            { "scope": "english", "lang": "en" },
        ]),
        "translation-keyed english/ home must mint a section despite the non-code name"
    );

    // The picker returns the Chinese root + the English (english/) section.
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("current-thread runtime");
    let audiences = rt
        .block_on(moss::email::commands::email_site_langs(project_path))
        .expect("email_site_langs");
    assert_eq!(audiences.len(), 2, "root + english section, got {audiences:?}");
    assert_eq!(audiences[0].scope, "");
    assert!(matches!(audiences[0].lang.as_str(), "zh-hans" | "zh"));
    assert_eq!(audiences[1].scope, "english", "wire scope is the folder name");
    assert_eq!(audiences[1].lang, "en", "labeled English via the home's lang");
}
